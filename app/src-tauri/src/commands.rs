//! Commands the settings window can invoke. The webview has no other access to the
//! system: every action goes through one of these, and each re-validates its input.

use crate::state::{lock, App, AppStateDto, Control};
use aural_core::settings::Settings;
use aural_core::uninstall;
use aural_models::DownloadError;
use aural_platform::chord::{validate, Chord, Verdict};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tauri::{Emitter, State};

type Res<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub fn get_state(app: State<'_, Arc<App>>) -> AppStateDto {
    app.snapshot()
}

#[tauri::command]
pub fn dismiss_notice(app: State<'_, Arc<App>>) -> AppStateDto {
    *lock(&app.notice) = None;
    app.snapshot()
}

#[derive(Serialize)]
pub struct HotkeyCheck {
    display: String,
    verdict: Verdict,
}

#[tauri::command]
pub fn check_hotkey(keys: Vec<String>) -> Res<HotkeyCheck> {
    let chord = Chord::parse(&keys).map_err(err)?;
    Ok(HotkeyCheck {
        display: chord.display(),
        verdict: validate(&chord),
    })
}

/// While the hotkey recorder is open the current hotkey must not trigger dictation.
#[tauri::command]
pub fn pause_hotkey(app: State<'_, Arc<App>>, paused: bool) {
    if let Some(h) = lock(&app.hook).as_ref() {
        h.set_paused(paused);
    }
}

/// Take what the settings window sent, except the speech model choice.
fn apply_window_save(current: &mut Settings, incoming: Settings) {
    let mut stt = current.stt.clone();
    stt.idle_unload_minutes = incoming.stt.idle_unload_minutes;
    *current = incoming;
    current.stt = stt;
}

#[tauri::command]
pub fn save_settings(app: State<'_, Arc<App>>, settings: Settings) -> Res<AppStateDto> {
    let chord = Chord::parse(&settings.hotkey.keys).map_err(err)?;
    if let Verdict::Reject(why) = validate(&chord) {
        return Err(why);
    }
    crate::touchup::check_dictation_chord(&chord, &settings)?;
    let old = app.settings();
    if old.startup.launch_at_login != settings.startup.launch_at_login {
        let exe = std::env::current_exe().map_err(err)?;
        aural_platform::autostart::set_enabled(
            aural_platform::autostart::VALUE_NAME,
            &exe,
            settings.startup.launch_at_login,
        )
        .map_err(err)?;
    }
    if old.hotkey.keys != settings.hotkey.keys {
        if let Some(h) = lock(&app.hook).as_ref() {
            h.set_chord(chord);
        }
    }
    if old.hotkey.mode != settings.hotkey.mode {
        app.send(Control::SetMode(settings.hotkey.mode));
    }
    // The model is chosen with use_variant (or switched automatically); a settings save
    // from the window may carry an older choice, so it never changes the model.
    let keep_days = settings.history.keep_days;
    app.update_settings(|s| apply_window_save(s, settings))
        .map_err(err)?;
    if old.history.keep_days != keep_days {
        let _ = lock(&app.history).prune(keep_days, crate::text::now());
    }
    crate::touchup::update_shortcut(&app);
    crate::text::reload_text_engine(&app);
    Ok(app.snapshot())
}

#[derive(Clone, Serialize)]
struct ProgressEvent {
    id: String,
    downloaded: u64,
    total: u64,
}

#[tauri::command]
pub fn download_model(app: State<'_, Arc<App>>, id: String) -> Res<AppStateDto> {
    start_download(&app, id, None)
}

/// Test My PC's "Download and use": download the model, then switch to `variant`
/// (`<model id>@<backend>`) once it is installed. Nothing switches without this click.
#[tauri::command]
pub fn download_and_use(app: State<'_, Arc<App>>, variant: String) -> Res<AppStateDto> {
    let (id, _) = aural_models::catalog::split_variant_id(&variant)
        .ok_or_else(|| format!("unknown model {variant}"))?;
    start_download(&app, id.to_owned(), Some(variant))
}

fn start_download(app: &Arc<App>, id: String, use_variant: Option<String>) -> Res<AppStateDto> {
    let entry = app
        .catalog
        .get(&id)
        .cloned()
        .ok_or_else(|| format!("unknown model {id}"))?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut downloads = lock(&app.downloads);
        if downloads.contains_key(&id) {
            return Ok(app.snapshot());
        }
        downloads.insert(id.clone(), (0, entry.total_size()));
        lock(&app.cancels).insert(id.clone(), cancel.clone());
    }
    let app2 = Arc::clone(app);
    std::thread::spawn(move || {
        let mut last = Instant::now();
        let result = aural_models::download(&entry, &app2.store, &cancel, &mut |p| {
            lock(&app2.downloads).insert(entry.id.clone(), (p.downloaded, p.total));
            if last.elapsed().as_millis() >= 200 || p.downloaded == p.total {
                last = Instant::now();
                let _ = app2.handle.emit_to(
                    "main",
                    "model-progress",
                    ProgressEvent {
                        id: entry.id.clone(),
                        downloaded: p.downloaded,
                        total: p.total,
                    },
                );
            }
        });
        lock(&app2.downloads).remove(&entry.id);
        lock(&app2.cancels).remove(&entry.id);
        match result {
            Ok(()) => {
                crate::hwtest::measure_download(&app2, &entry);
                let mut s = app2.settings();
                if let Some(variant) = use_variant {
                    s.stt.active_model = Some(entry.id.clone());
                    s.stt.active_variant = Some(variant);
                    if app2.save_settings(s).is_ok() {
                        app2.reload_engine();
                    }
                    app2.broadcast();
                    return;
                }
                // The first installed model becomes the active one.
                let active_ok = s
                    .stt
                    .active_model
                    .as_ref()
                    .and_then(|a| app2.catalog.get(a))
                    .is_some_and(|m| app2.store.is_installed(m));
                if !active_ok {
                    // The variant that suits this PC best, not always the processor.
                    let e = crate::hwtest::evaluation(&app2);
                    s.stt.active_model = Some(entry.id.clone());
                    s.stt.active_variant = Some(crate::hwtest::variant_to_activate(
                        &entry, &e.labels, &e.results,
                    ));
                    if app2.save_settings(s).is_ok() {
                        app2.reload_engine();
                    }
                }
            }
            Err(DownloadError::Cancelled) => {}
            Err(_) => app2.set_notice(format!(
                "{} couldn't be downloaded. Check your internet connection and free disk space, then try again.",
                entry.name
            )),
        }
        app2.broadcast();
    });
    Ok(app.snapshot())
}

#[tauri::command]
pub fn cancel_download(app: State<'_, Arc<App>>, id: String) {
    if let Some(flag) = lock(&app.cancels).get(&id) {
        flag.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn remove_model(app: State<'_, Arc<App>>, id: String) -> Res<AppStateDto> {
    let entry = app
        .catalog
        .get(&id)
        .ok_or_else(|| format!("unknown model {id}"))?;
    let active = app.settings().stt.active_model;
    {
        // Held across the check and the delete so a download can't start in between.
        let downloads = lock(&app.downloads);
        app.store
            .remove(entry, active.as_deref(), downloads.contains_key(&id))
            .map_err(err)?;
    }
    Ok(app.snapshot())
}

/// Use a model variant (`<model id>@<backend>`) for dictation.
#[tauri::command]
pub fn use_variant(app: State<'_, Arc<App>>, id: String) -> Res<AppStateDto> {
    let (entry, _) = app
        .catalog
        .variant(&id)
        .ok_or_else(|| format!("unknown model variant {id}"))?;
    if !app.store.is_installed(entry) {
        return Err(format!("{} is not downloaded yet", entry.name));
    }
    let mut s = app.settings();
    s.stt.active_model = Some(entry.id.clone());
    s.stt.active_variant = Some(id);
    app.save_settings(s).map_err(err)?;
    app.reload_engine();
    Ok(app.snapshot())
}

#[derive(Serialize)]
pub struct HardwareState {
    hardware: aural_models::HardwareProfile,
    results: Vec<aural_models::VariantResult>,
    labels: std::collections::BTreeMap<String, Vec<aural_models::Label>>,
    hardware_test: crate::hwtest::HwTestStatus,
}

#[tauri::command]
pub fn hardware_state(app: State<'_, Arc<App>>) -> HardwareState {
    let e = crate::hwtest::evaluation(&app);
    HardwareState {
        hardware: app.hw.clone(),
        results: e.results,
        labels: e.labels,
        hardware_test: crate::hwtest::status(&app),
    }
}

/// Runs the Hardware Test in the background; `allow_probe_download` is the user's answer
/// to "download two small test models (about 80 MB)?".
#[tauri::command]
pub fn start_hardware_test(app: State<'_, Arc<App>>, allow_probe_download: bool) -> AppStateDto {
    crate::hwtest::start(&app, allow_probe_download);
    app.snapshot()
}

#[tauri::command]
pub fn cancel_hardware_test(app: State<'_, Arc<App>>) {
    crate::hwtest::cancel(&app);
}

#[tauri::command]
pub fn mic_test_start(app: State<'_, Arc<App>>) -> Res<()> {
    let mut slot = lock(&app.mic_test);
    if slot.is_some() {
        return Ok(());
    }
    let device = app.settings().audio.device;
    let handle = app.handle.clone();
    let cap = aural_audio::capture::start(
        device.as_deref(),
        Box::new(move |frame| {
            let _ = handle.emit_to("main", "mic-levels", frame.bands);
        }),
    )
    .map_err(err)?;
    *slot = Some(cap);
    Ok(())
}

#[tauri::command]
pub fn mic_test_stop(app: State<'_, Arc<App>>) {
    if let Some(cap) = lock(&app.mic_test).take() {
        let _ = cap.stop();
    }
}

#[tauri::command]
pub fn open_mic_privacy() {
    crate::shell::open(aural_platform::consent::PRIVACY_SETTINGS_URI);
}

#[tauri::command]
pub fn open_data_folder(app: State<'_, Arc<App>>) {
    let _ = std::fs::create_dir_all(&app.paths.data_dir);
    crate::shell::open(&app.paths.data_dir.display().to_string());
}

/// The one-time question and the General toggle: check GitHub for new versions.
#[tauri::command]
pub fn set_update_notify(app: State<'_, Arc<App>>, on: bool) -> Res<AppStateDto> {
    let mut s = app.settings();
    s.updates.notify = Some(on);
    app.save_settings(s).map_err(err)?;
    if on {
        let app2 = Arc::clone(&app);
        std::thread::spawn(move || crate::update_check::check_now(&app2, true));
    } else {
        *lock(&app.update) = None;
        crate::tray::show_update(&app);
    }
    app.broadcast();
    Ok(app.snapshot())
}

#[tauri::command]
pub fn skip_update(app: State<'_, Arc<App>>) -> Res<AppStateDto> {
    if let Some(a) = lock(&app.update).take() {
        let mut s = app.settings();
        s.updates.skipped = Some(a.version);
        app.save_settings(s).map_err(err)?;
    }
    crate::tray::show_update(&app);
    Ok(app.snapshot())
}

#[tauri::command]
pub fn open_releases() {
    crate::shell::open(crate::update_check::RELEASES_PAGE);
}

#[tauri::command]
pub fn open_log_folder(app: State<'_, Arc<App>>) {
    let dir = app.paths.logs_dir();
    let _ = std::fs::create_dir_all(&dir);
    crate::shell::open(&dir.display().to_string());
}

/// "Delete Aural". Refuses unless the exact confirmation phrase was typed (the window
/// checks too; this is the authoritative check). Removes the startup entry, quits, and
/// leaves a cleanup step that deletes models, logs and settings once Aural's files are
/// released and then runs the installer's uninstaller silently.
#[tauri::command]
pub fn delete_aural(app: State<'_, Arc<App>>, confirmation: String) -> Res<()> {
    if !uninstall::is_confirmed(&confirmation) {
        return Err(format!(
            "Type {} exactly to delete Aural.",
            uninstall::CONFIRMATION_PHRASE
        ));
    }
    let install_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let registered = aural_platform::install::registered_uninstaller();
    let plan = uninstall::plan(&app.paths, install_dir.as_deref(), registered.as_deref());
    // Validate before touching anything: a refused plan leaves Aural fully working.
    let cleanup = plan.after_exit_command().map_err(err)?;

    // Nothing may be written to history once it is being deleted.
    app.rewrites.drain();

    // Stop everything that holds files open.
    *lock(&app.hook) = None;
    if let Some(cap) = lock(&app.mic_test).take() {
        let _ = cap.stop();
    }
    app.engine.unload();

    if plan.remove_autostart {
        if let Ok(exe) = std::env::current_exe() {
            let _ = aural_platform::autostart::set_enabled(
                aural_platform::autostart::VALUE_NAME,
                &exe,
                false,
            );
        }
    }
    crate::shell::run_detached(&cleanup).map_err(err)?;
    let _ = app.handle.emit_to("main", "deleted", ());
    let handle = app.handle.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        handle.exit(0);
    });
    Ok(())
}

#[tauri::command]
pub fn quit(app: State<'_, Arc<App>>) {
    app.handle.exit(0);
}

// ---- Writing: dictionary, learning, AI cleanup model ----

fn save_words(app: &App) -> Res<()> {
    lock(&app.words)
        .save(&app.paths.dictionary_file())
        .map_err(err)
}

/// Replace the dictionary (the settings window edits the whole list).
#[tauri::command]
pub fn set_dictionary(
    app: State<'_, Arc<App>>,
    entries: Vec<aural_text::dictionary::Entry>,
) -> Res<AppStateDto> {
    let entries = entries
        .into_iter()
        .filter(|e| !e.write.trim().is_empty())
        .map(|e| aural_text::dictionary::Entry {
            write: e.write.trim().to_owned(),
            heard: e
                .heard
                .into_iter()
                .map(|h| h.trim().to_owned())
                .filter(|h| !h.is_empty())
                .collect(),
        })
        .collect();
    lock(&app.words).entries = entries;
    save_words(&app)?;
    Ok(app.snapshot())
}

#[tauri::command]
pub fn accept_suggestion(app: State<'_, Arc<App>>, index: usize) -> Res<AppStateDto> {
    {
        let mut w = lock(&app.words);
        let aural_text::Words { entries, learned } = &mut *w;
        learned.accept(index, entries);
    }
    save_words(&app)?;
    Ok(app.snapshot())
}

#[tauri::command]
pub fn dismiss_suggestion(app: State<'_, Arc<App>>, index: usize) -> Res<AppStateDto> {
    lock(&app.words).learned.dismiss(index);
    save_words(&app)?;
    Ok(app.snapshot())
}

/// Forget everything learned from corrections (the dictionary itself stays).
#[tauri::command]
pub fn reset_learning(app: State<'_, Arc<App>>) -> Res<AppStateDto> {
    lock(&app.words).learned = Default::default();
    save_words(&app)?;
    Ok(app.snapshot())
}

#[tauri::command]
pub fn download_text_model(app: State<'_, Arc<App>>, id: String) -> Res<AppStateDto> {
    let entry = app
        .text_catalog
        .get(&id)
        .cloned()
        .ok_or_else(|| format!("unknown text model {id}"))?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut downloads = lock(&app.text_downloads);
        if downloads.contains_key(&id) {
            return Ok(app.snapshot());
        }
        downloads.insert(id.clone(), (0, entry.total_size()));
        lock(&app.cancels).insert(id.clone(), cancel.clone());
    }
    let app2 = Arc::clone(&app);
    std::thread::spawn(move || {
        let root = app2.paths.text_models_dir();
        let mut last = Instant::now();
        let result = aural_models::text::download(&entry, &root, &cancel, &mut |p| {
            lock(&app2.text_downloads).insert(entry.id.clone(), (p.downloaded, p.total));
            if last.elapsed().as_millis() >= 200 || p.downloaded == p.total {
                last = Instant::now();
                let _ = app2.handle.emit_to(
                    "main",
                    "text-model-progress",
                    ProgressEvent {
                        id: entry.id.clone(),
                        downloaded: p.downloaded,
                        total: p.total,
                    },
                );
            }
        });
        lock(&app2.text_downloads).remove(&entry.id);
        lock(&app2.cancels).remove(&entry.id);
        match result {
            Ok(()) => {
                // Downloading a writing helper is choosing it.
                let _ = app2.update_settings(|s| s.text.ai_model = Some(entry.id.clone()));
                crate::text::reload_text_engine(&app2);
            }
            Err(DownloadError::Cancelled) => {}
            Err(_) => app2.set_notice(format!(
                "{} couldn't be downloaded. Check your internet connection and free disk space, then try again.",
                entry.name
            )),
        }
        app2.broadcast();
    });
    Ok(app.snapshot())
}

#[tauri::command]
pub fn use_text_model(app: State<'_, Arc<App>>, id: String) -> Res<AppStateDto> {
    if app.text_catalog.get(&id).is_none() {
        return Err(format!("unknown text model {id}"));
    }
    app.update_settings(|s| s.text.ai_model = Some(id))
        .map_err(err)?;
    crate::text::reload_text_engine(&app);
    Ok(app.snapshot())
}

#[tauri::command]
pub fn remove_text_model(app: State<'_, Arc<App>>, id: String) -> Res<AppStateDto> {
    let entry = app
        .text_catalog
        .get(&id)
        .ok_or_else(|| format!("unknown text model {id}"))?;
    if lock(&app.text_downloads).contains_key(&id) {
        return Err("Cancel the download before removing the model.".into());
    }
    if app.text_engine.loaded_model().as_deref() == Some(id.as_str()) {
        app.text_engine.unload();
    }
    aural_models::text::remove(&app.paths.text_models_dir(), entry).map_err(err)?;
    Ok(app.snapshot())
}

// ---- History and statistics ----

#[tauri::command]
pub fn history_search(
    app: State<'_, Arc<App>>,
    query: String,
    limit: usize,
) -> Vec<aural_text::history::Entry> {
    lock(&app.history)
        .search(&query, limit.min(500))
        .into_iter()
        .cloned()
        .collect()
}

#[tauri::command]
pub fn history_delete(app: State<'_, Arc<App>>, id: u64) -> Res<()> {
    lock(&app.history).delete(id).map(|_| ()).map_err(err)
}

#[tauri::command]
pub fn history_clear(app: State<'_, Arc<App>>) -> Res<()> {
    lock(&app.history).clear().map_err(err)
}

/// Your fix of a dictation: kept with it, and compared with what Aural wrote so small
/// replacements can be suggested for your dictionary (nothing changes on its own).
#[tauri::command]
pub fn history_correct(app: State<'_, Arc<App>>, id: u64, text: String) -> Res<AppStateDto> {
    let before = lock(&app.history).correct(id, &text).map_err(err)?;
    if let Some(before) = before {
        lock(&app.words).learned.observe(&before, text.trim());
        save_words(&app)?;
    }
    Ok(app.snapshot())
}

#[tauri::command]
pub fn stats_summary(app: State<'_, Arc<App>>) -> aural_text::stats::Summary {
    lock(&app.stats).summary(crate::text::now())
}

#[tauri::command]
pub fn stats_reset(app: State<'_, Arc<App>>) -> Res<()> {
    let mut s = lock(&app.stats);
    *s = Default::default();
    s.save(&app.paths.stats_file()).map_err(err)
}

#[cfg(test)]
mod window_save_tests {
    use super::*;

    #[test]
    fn the_idle_time_is_saved_but_an_older_model_choice_is_not() {
        let mut current = Settings::default();
        current.stt.active_model = Some("chosen".into());
        let mut incoming = Settings::default();
        incoming.stt.active_model = Some("stale".into());
        incoming.stt.idle_unload_minutes = 1;
        incoming.text.touchup = false;
        apply_window_save(&mut current, incoming);
        assert_eq!(current.stt.active_model.as_deref(), Some("chosen"));
        assert_eq!(current.stt.idle_unload_minutes, 1);
        assert!(!current.text.touchup);
    }
}
