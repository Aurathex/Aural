//! Aural desktop app: tray, settings window, listening pill, and the dictation loop.

pub mod commands;
pub mod dictation;
pub mod engine;
pub mod hwtest;
pub mod io;
pub mod live;
pub mod pill;
pub mod rewrite_review;
pub mod shell;
pub mod sounds;
pub mod state;
pub mod text;
pub mod text_engine;
pub mod touchup;
pub mod tray;
pub mod update_check;

use crate::dictation::{Dictation, Input};
use crate::state::{lock, App, Control};
use aural_core::paths::AppPaths;
use aural_core::settings;
use aural_models::{Catalog, HardwareProfile, ModelStore};
use aural_platform::chord::Chord;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tauri::{Emitter, Manager, WindowEvent};

fn start(handle: &tauri::AppHandle) -> anyhow::Result<()> {
    let paths = AppPaths::from_env()?;
    paths.ensure()?;
    aural_core::diag::init(paths.logs_dir());
    aural_core::diag::event("start", &[("version", &env!("CARGO_PKG_VERSION"))]);
    let loaded = settings::load(&paths.settings_file())?;
    let mut s = loaded.settings;
    let mut notice = loaded.notice;

    let chord = match Chord::parse(&s.hotkey.keys) {
        Ok(c) => match touchup::check_dictation_chord(&c, &s) {
            Ok(()) => c,
            Err(why) => {
                notice = Some(format!("{why} Until then, dictation is on Ctrl + Win."));
                s.hotkey.keys = settings::Settings::default().hotkey.keys;
                Chord::parse(&s.hotkey.keys)?
            }
        },
        Err(e) => {
            notice = Some(format!(
                "Your hotkey could not be read ({e}); Ctrl + Win restored."
            ));
            s.hotkey.keys = settings::Settings::default().hotkey.keys;
            Chord::parse(&s.hotkey.keys)?
        }
    };

    // A lost or stale model choice (settings reset, model deleted by hand) must not hide a
    // model that is already installed.
    let store = ModelStore::new(&paths.models_dir());
    let catalog = Catalog::builtin();
    let hw = HardwareProfile::detect();
    let before = s.stt.clone();
    settings::migrate_active_variant(&mut s);
    let usable =
        aural_models::store::usable_variant(&catalog, &store, s.stt.active_variant.as_deref(), &hw);
    if usable.is_some() {
        s.stt.active_model = usable
            .as_deref()
            .and_then(aural_models::catalog::split_variant_id)
            .map(|(m, _)| m.to_owned());
        s.stt.active_variant = usable;
    }
    if s.stt != before {
        let _ = settings::save(&paths.settings_file(), &s);
    }

    let hardware_file = paths.hardware_file();
    let results = aural_models::ResultsStore::load(&hardware_file)
        .unwrap_or_else(|_| aural_models::ResultsStore::empty(&hardware_file));
    if notice.is_none() {
        notice.clone_from(&results.notice);
    }

    let paths_words = paths.dictionary_file();
    let paths_stats = paths.stats_file();
    // History keeps only as many days as chosen; older entries go at every start.
    let history = {
        let file = paths.history_file();
        let mut h = aural_text::history::History::load(&file)
            .unwrap_or_else(|_| aural_text::history::History::empty(&file));
        let _ = h.prune(s.history.keep_days, crate::text::now());
        h
    };
    let app = Arc::new(App {
        handle: handle.clone(),
        store,
        paths,
        catalog,
        hw,
        settings: Mutex::new(s.clone()),
        notice: Mutex::new(notice),
        downloads: Mutex::new(HashMap::new()),
        cancels: Mutex::new(HashMap::new()),
        engine: Default::default(),
        hook: Mutex::new(None),
        control: Mutex::new(None),
        mic_test: Mutex::new(None),
        last_transcript: Mutex::new(None),
        tray_paste: Mutex::new(None),
        tray_update: Mutex::new(None),
        update: Mutex::new(None),
        pill_hidden: AtomicBool::new(true),
        hwtest: hwtest::HwTest::new(results),
        words: Mutex::new(aural_text::Words::load(&paths_words).unwrap_or_default()),
        history: Mutex::new(history),
        stats: Mutex::new(aural_text::stats::Stats::load(&paths_stats).unwrap_or_default()),
        text_catalog: aural_models::text::TextCatalog::builtin(),
        text_engine: Default::default(),
        touchup: Default::default(),
        rewrites: Default::default(),
        text_downloads: Mutex::new(HashMap::new()),
    });
    handle.manage(app.clone());

    // Keep "start with Windows" pointing at this executable (e.g. after an update).
    if s.startup.launch_at_login {
        if let Ok(exe) = std::env::current_exe() {
            let _ = aural_platform::autostart::set_enabled(
                aural_platform::autostart::VALUE_NAME,
                &exe,
                true,
            );
        }
    }

    if let Some(pill) = handle.get_webview_window("pill") {
        pill::init(&pill);
    }
    tray::build(&app, &chord.display())?;

    // Dictation thread: hotkey events and timers in, effects out.
    let (tx, rx) = mpsc::channel::<Control>();
    *lock(&app.control) = Some(tx.clone());
    let io = io::AppIo::new(app.clone());
    let mode = s.hotkey.mode;
    std::thread::Builder::new()
        .name("aural-dictation".into())
        .spawn(move || {
            let mut d = Dictation::new(io, mode);
            while let Ok(msg) = rx.recv() {
                match msg {
                    Control::Input(input) => d.handle(input),
                    Control::SetMode(m) => d.set_mode(m),
                }
            }
        })?;

    // Hotkey hook → dictation thread, stamped with a monotonic clock.
    let (hk_tx, hk_rx) = mpsc::channel();
    let epoch = Instant::now();
    std::thread::Builder::new()
        .name("aural-hotkey-forward".into())
        .spawn(move || {
            while let Ok(event) = hk_rx.recv() {
                let t_ms = epoch.elapsed().as_millis() as u64;
                match event {
                    aural_platform::chord::HotkeyEvent::Cancel => aural_core::diag::event(
                        "hotkey_cancel",
                        &[
                            ("t_ms", &t_ms),
                            (
                                "key",
                                &format!("{:#04x}", aural_platform::hook::last_cancel_key()),
                            ),
                        ],
                    ),
                    other => aural_core::diag::event(
                        "hotkey",
                        &[("t_ms", &t_ms), ("event", &format!("{other:?}"))],
                    ),
                }
                if tx
                    .send(Control::Input(Input::Hotkey { event, t_ms }))
                    .is_err()
                {
                    break;
                }
            }
        })?;
    match aural_platform::hook::spawn(chord, hk_tx) {
        Ok(h) => *lock(&app.hook) = Some(h),
        Err(e) => app.set_notice(format!("The global hotkey could not be installed: {e}")),
    }

    touchup::start_shortcut(&app);
    rewrite_review::start_shortcut(&app);
    app.reload_engine();
    text::reload_text_engine(&app);
    hwtest::spawn_runner(&app);
    update_check::spawn(&app);
    spawn_idle_unloader(&app);

    let autostarted = std::env::args().any(|a| a == "--autostart");
    if !autostarted {
        tray::show_settings(handle);
    }
    Ok(())
}

/// Frees the speech and writing models' memory after the chosen idle time (Models page); the
/// next hotkey press loads it again while you speak.
fn spawn_idle_unloader(app: &Arc<state::App>) {
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("aural-idle".into())
        .spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            let minutes = app.settings().stt.idle_unload_minutes;
            let in_use = !app.pill_hidden.load(std::sync::atomic::Ordering::SeqCst);
            if aural_core::settings::should_unload_idle(app.engine.idle_secs(), minutes, in_use)
                && app.engine.sleep()
            {
                aural_core::diag::event("engine_sleep", &[("idle_min", &minutes)]);
                app.broadcast();
            }
            if app.text_engine.loaded_model().is_some()
                && aural_core::settings::should_unload_idle(
                    app.text_engine.idle_secs(),
                    minutes,
                    in_use,
                )
            {
                app.text_engine.unload();
                app.broadcast();
            }
        });
}

pub fn run() {
    let mut app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_settings(app);
        }))
        .setup(|app| {
            start(app.handle()).map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the settings window keeps Aural running in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                    if let Some(app) = window.try_state::<Arc<App>>() {
                        if let Some(cap) = lock(&app.mic_test).take() {
                            let _ = cap.stop();
                        }
                        // The window only hides, so the hotkey recorder's own cleanup
                        // never runs; never leave dictation paused behind a hidden window.
                        if let Some(h) = lock(&app.hook).as_ref() {
                            h.set_paused(false);
                        }
                        let _ = window.emit("window-hidden", ());
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            touchup::get_touchup,
            touchup::apply_touchup,
            touchup::cancel_touchup,
            commands::dismiss_notice,
            commands::check_hotkey,
            commands::pause_hotkey,
            commands::save_settings,
            commands::download_model,
            commands::download_and_use,
            commands::cancel_download,
            commands::remove_model,
            commands::use_variant,
            commands::hardware_state,
            commands::start_hardware_test,
            commands::cancel_hardware_test,
            commands::mic_test_start,
            commands::mic_test_stop,
            commands::open_mic_privacy,
            commands::open_data_folder,
            commands::open_log_folder,
            commands::set_update_notify,
            commands::skip_update,
            commands::open_releases,
            commands::delete_aural,
            commands::set_dictionary,
            commands::accept_suggestion,
            commands::dismiss_suggestion,
            commands::reset_learning,
            commands::download_text_model,
            commands::remove_text_model,
            commands::use_text_model,
            rewrite_review::resolve_review,
            commands::history_search,
            commands::history_delete,
            commands::history_clear,
            commands::history_correct,
            commands::stats_summary,
            commands::stats_reset,
            commands::quit,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Aural");
    // Raw keyboard input registered by this process silences the hotkey hook while an
    // Aural window is in front (see aural_platform::hook), and the framework registers
    // its own then. Aural doesn't use it.
    app.set_device_event_filter(tauri::DeviceEventFilter::Always);
    app.run(|handle, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(app) = handle.try_state::<Arc<App>>() {
                rewrite_review::keep_held(&app);
            }
        }
    });
}
