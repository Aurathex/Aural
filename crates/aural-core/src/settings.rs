//! User settings: one JSON file, written atomically, tolerant of missing fields and
//! recoverable when corrupt.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub hotkey: HotkeySettings,
    pub audio: AudioSettings,
    pub stt: SttSettings,
    pub startup: StartupSettings,
    pub ui: UiSettings,
    pub live: LiveSettings,
    pub text: TextSettings,
    pub apps: Vec<AppProfile>,
    pub history: HistorySettings,
    pub updates: UpdateSettings,
}

/// The opt-in new-version check (asked once; changeable in General).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UpdateSettings {
    /// `None`: not asked yet. `Some(true)`: check GitHub once a day.
    pub notify: Option<bool>,
    /// Unix seconds of the last check.
    pub last_check: Option<u64>,
    /// A version the user chose to skip, e.g. "0.4.0".
    pub skipped: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            hotkey: HotkeySettings::default(),
            audio: AudioSettings::default(),
            stt: SttSettings::default(),
            startup: StartupSettings::default(),
            ui: UiSettings::default(),
            live: LiveSettings::default(),
            text: TextSettings::default(),
            apps: Vec::new(),
            history: HistorySettings::default(),
            updates: UpdateSettings::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyMode {
    /// Hold to talk, release to transcribe.
    PushToTalk,
    /// Press to start, press again to stop.
    Toggle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeySettings {
    /// Key names as shown to the user, e.g. ["Ctrl", "Win"] or ["RightCtrl"].
    pub keys: Vec<String>,
    pub mode: HotkeyMode,
}

impl Default for HotkeySettings {
    fn default() -> Self {
        Self {
            keys: vec!["Ctrl".into(), "Win".into()],
            mode: HotkeyMode::PushToTalk,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// Input device name; `None` follows the Windows default microphone.
    pub device: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SttSettings {
    /// Catalog id of the model used for dictation (kept in step with `active_variant`).
    pub active_model: Option<String>,
    /// The model variant used for dictation: `<model id>@<backend>`.
    pub active_variant: Option<String>,
    /// Free the speech and writing models' memory after this many minutes without
    /// dictation (0: keep them loaded). They load again when the hotkey is pressed,
    /// while you speak.
    pub idle_unload_minutes: u32,
}

impl Default for SttSettings {
    fn default() -> Self {
        Self {
            active_model: None,
            active_variant: None,
            idle_unload_minutes: DEFAULT_IDLE_UNLOAD_MINUTES,
        }
    }
}

pub const DEFAULT_IDLE_UNLOAD_MINUTES: u32 = 10;

/// Whether loaded models should be freed now: idle long enough, not in use, and the
/// setting is on.
pub fn should_unload_idle(idle_secs: u64, minutes: u32, in_use: bool) -> bool {
    minutes > 0 && !in_use && idle_secs >= u64::from(minutes) * 60
}

/// v0.1 saved only a model and ran everything on the CPU: give such settings the
/// matching CPU variant. A variant that is already chosen is left alone.
pub fn migrate_active_variant(s: &mut Settings) {
    if s.stt.active_variant.is_none() {
        s.stt.active_variant = s.stt.active_model.as_ref().map(|m| format!("{m}@cpu"));
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartupSettings {
    pub launch_at_login: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PillPosition {
    Bottom,
    Top,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub pill_position: PillPosition,
    /// Short start/stop listening sounds.
    pub sounds: bool,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            pill_position: PillPosition::Bottom,
            sounds: true,
        }
    }
}

/// How dictated text is tidied before it is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CleanupMode {
    /// Exactly what the speech model wrote (plus your dictionary).
    #[default]
    Off,
    /// Remove "um"/"uh", fix spacing and the first capital. No model needed.
    Light,
    /// A local language model smooths the wording; checked so it can't change numbers,
    /// links, code or meaning, else the light result is used.
    Ai,
}

/// How AI tidy-up writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AiStyle {
    /// Keep your own words (the reword switches say what may change).
    #[default]
    Mine,
    /// Fix mistakes, stay relaxed.
    Casual,
    /// Professional: complete sentences, no slang.
    Formal,
    /// Short and clear.
    Concise,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextSettings {
    /// Review and intentionally apply selected-text corrections with Ctrl+Alt+T.
    pub touchup: bool,
    pub cleanup: CleanupMode,
    /// Apply the personal dictionary.
    pub dictionary: bool,
    /// Catalog id of the downloaded text model used by AI cleanup.
    pub ai_model: Option<String>,
    /// AI cleanup may improve grammar and wording (add, drop or change words).
    pub ai_reword_words: bool,
    /// AI cleanup may rewrite numbers ("one hundred and eighty dollars" → "$180").
    pub ai_reword_numbers: bool,
    /// How AI cleanup writes.
    pub ai_style: AiStyle,
    /// Show each AI rewrite for approval before it is typed.
    pub review_rewrite: bool,
}

impl Default for TextSettings {
    fn default() -> Self {
        Self {
            touchup: true,
            cleanup: CleanupMode::Off,
            dictionary: true,
            ai_model: None,
            ai_reword_words: false,
            ai_reword_numbers: false,
            ai_style: AiStyle::Mine,
            review_rewrite: false,
        }
    }
}

/// Settings for one app, by its program file name (e.g. "slack.exe"). Anything left
/// unset follows the general settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppProfile {
    pub app: String,
    /// Explicit paste shortcut for terminal hosts; unset uses automatic delivery.
    pub paste_shortcut: Option<PasteShortcut>,
    pub cleanup: Option<CleanupMode>,
    pub dictionary: Option<bool>,
    pub live: Option<bool>,
    /// Keep dictations in this app out of history (password managers, banking).
    pub history: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PasteShortcut {
    CtrlV,
    CtrlShiftV,
    ShiftInsert,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistorySettings {
    /// Keep a searchable list of what you dictated (text only, never audio).
    pub enabled: bool,
    /// Days to keep entries; 0 keeps them until you delete them.
    pub keep_days: u32,
    /// Count dictations, words and time for the statistics (no text).
    pub stats: bool,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            keep_days: 30,
            stats: true,
        }
    }
}

/// Words shown above the pill while you speak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveSettings {
    pub enabled: bool,
}

impl Default for LiveSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub settings: Settings,
    /// Set when the file was unreadable and has been replaced by defaults.
    pub notice: Option<String>,
}

pub fn load(path: &Path) -> Result<Loaded> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Loaded {
                settings: Settings::default(),
                notice: None,
            })
        }
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    match serde_json::from_str::<Settings>(&text) {
        Ok(settings) => Ok(Loaded {
            settings,
            notice: None,
        }),
        Err(parse_err) => {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let backup = path.with_file_name(format!("settings.corrupt-{stamp}.json"));
            std::fs::rename(path, &backup)
                .with_context(|| format!("backing up corrupt {}", path.display()))?;
            Ok(Loaded {
                settings: Settings::default(),
                notice: Some(format!(
                    "Settings were unreadable ({parse_err}); defaults restored. The old file was kept as {}.",
                    backup.display()
                )),
            })
        }
    }
}

/// Atomic write: temp file in the same directory, then rename over the target.
pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    let dir = path.parent().context("settings path has no parent")?;
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(settings)?)
        .with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_push_to_talk_ctrl_win_and_no_autostart() {
        let s = Settings::default();
        assert_eq!(s.hotkey.keys, vec!["Ctrl".to_string(), "Win".to_string()]);
        assert_eq!(s.hotkey.mode, HotkeyMode::PushToTalk);
        assert!(!s.startup.launch_at_login);
        assert_eq!(s.audio.device, None);
        assert_eq!(s.stt.active_model, None);
        assert_eq!(s.schema_version, SCHEMA_VERSION);
    }

    #[test]
    fn touchup_is_ready_by_default_but_respects_an_explicit_disable() {
        assert!(Settings::default().text.touchup);
        let old: Settings = serde_json::from_str(r#"{"text":{"cleanup":"off"}}"#).unwrap();
        assert!(old.text.touchup);
        let disabled: Settings = serde_json::from_str(r#"{"text":{"touchup":false}}"#).unwrap();
        assert!(!disabled.text.touchup);
    }

    #[test]
    fn style_and_review_are_off_for_new_and_older_settings_files() {
        let old: TextSettings = serde_json::from_str(r#"{"cleanup":"ai"}"#).unwrap();
        for s in [Settings::default().text, old] {
            assert_eq!(s.ai_style, AiStyle::Mine);
            assert!(!s.review_rewrite);
        }
        let on: TextSettings = serde_json::from_str(r#"{"ai_style":"formal"}"#).unwrap();
        assert_eq!(on.ai_style, AiStyle::Formal);
    }

    #[test]
    fn ai_rewording_is_off_unless_chosen_also_for_older_settings_files() {
        let s = Settings::default();
        assert!(!s.text.ai_reword_words && !s.text.ai_reword_numbers);
        let old: TextSettings = serde_json::from_str(r#"{"cleanup":"ai"}"#).unwrap();
        assert!(!old.ai_reword_words && !old.ai_reword_numbers);
        let on: TextSettings =
            serde_json::from_str(r#"{"ai_reword_words":true,"ai_reword_numbers":true}"#).unwrap();
        assert!(on.ai_reword_words && on.ai_reword_numbers);
    }

    #[test]
    fn v01_settings_get_a_cpu_variant() {
        let mut s: Settings = serde_json::from_str(
            r#"{"schema_version":1,"stt":{"active_model":"parakeet-tdt-0.6b-v2-int8"}}"#,
        )
        .unwrap();
        migrate_active_variant(&mut s);
        assert_eq!(
            s.stt.active_variant.as_deref(),
            Some("parakeet-tdt-0.6b-v2-int8@cpu")
        );
    }

    #[test]
    fn an_existing_variant_choice_is_left_alone() {
        let mut s = Settings::default();
        s.stt.active_model = Some("whisper-small.en-q8".into());
        s.stt.active_variant = Some("whisper-small.en-q8@vulkan".into());
        migrate_active_variant(&mut s);
        assert_eq!(
            s.stt.active_variant.as_deref(),
            Some("whisper-small.en-q8@vulkan")
        );
    }

    #[test]
    fn no_model_means_no_variant() {
        let mut s = Settings::default();
        migrate_active_variant(&mut s);
        assert_eq!(s.stt.active_variant, None);
    }

    #[test]
    fn new_text_features_keep_v02_output_unless_turned_on() {
        let old: Settings = serde_json::from_str(r#"{"schema_version":1}"#).unwrap();
        assert_eq!(old.text.cleanup, CleanupMode::Off);
        assert!(old.text.dictionary);
        assert!(old.apps.is_empty());
        assert!(old.history.enabled);
        assert_eq!(old.history.keep_days, 30);
        let p: AppProfile = serde_json::from_str(r#"{"app":"slack.exe","cleanup":"ai"}"#).unwrap();
        assert_eq!(p.cleanup, Some(CleanupMode::Ai));
        assert_eq!(p.history, None);
        assert_eq!(p.paste_shortcut, None);
    }

    #[test]
    fn terminal_paste_override_survives_settings_round_trip() {
        let mut s: Settings = serde_json::from_str(
            r#"{"apps":[{"app":"code.exe","paste_shortcut":"ctrl_shift_v","cleanup":"off"}]}"#,
        )
        .unwrap();
        assert_eq!(s.apps[0].paste_shortcut, Some(PasteShortcut::CtrlShiftV));
        assert_eq!(s.apps[0].cleanup, Some(CleanupMode::Off));
        assert_eq!(s.apps[0].dictionary, None);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        save(&path, &s).unwrap();
        assert_eq!(load(&path).unwrap().settings, s);
        s.apps[0].paste_shortcut = None;
        save(&path, &s).unwrap();
        assert_eq!(load(&path).unwrap().settings.apps[0].paste_shortcut, None);
    }

    #[test]
    fn live_text_is_on_by_default_including_for_older_settings_files() {
        assert!(Settings::default().live.enabled);
        let old: Settings = serde_json::from_str(r#"{"schema_version":1}"#).unwrap();
        assert!(old.live.enabled);
        let off: Settings = serde_json::from_str(r#"{"live":{"enabled":false}}"#).unwrap();
        assert!(!off.live.enabled);
    }

    #[test]
    fn listening_sounds_are_on_by_default_including_for_older_settings_files() {
        assert!(Settings::default().ui.sounds);
        let old: Settings =
            serde_json::from_str(r#"{"schema_version":1,"ui":{"pill_position":"top"}}"#).unwrap();
        assert!(old.ui.sounds);
        assert_eq!(old.ui.pill_position, PillPosition::Top);
    }

    #[test]
    fn missing_file_loads_defaults_without_notice() {
        let dir = tempfile::tempdir().unwrap();
        let loaded = load(&dir.path().join("settings.json")).unwrap();
        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.notice, None);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("settings.json");
        let mut s = Settings::default();
        s.hotkey.mode = HotkeyMode::Toggle;
        s.audio.device = Some("Microphone (USB)".into());
        s.startup.launch_at_login = true;
        save(&path, &s).unwrap();
        assert_eq!(load(&path).unwrap().settings, s);
    }

    #[test]
    fn partial_file_fills_missing_fields_with_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, r#"{"hotkey":{"mode":"toggle"}}"#).unwrap();
        let s = load(&path).unwrap().settings;
        assert_eq!(s.hotkey.mode, HotkeyMode::Toggle);
        assert_eq!(s.hotkey.keys, Settings::default().hotkey.keys);
    }

    #[test]
    fn corrupt_file_is_backed_up_and_defaults_loaded_with_notice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{ not json").unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.settings, Settings::default());
        assert!(loaded.notice.is_some());
        let backups: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("settings.corrupt-")
            })
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(
            std::fs::read_to_string(backups[0].path()).unwrap(),
            "{ not json"
        );
    }

    #[test]
    fn save_leaves_no_temp_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        save(&path, &Settings::default()).unwrap();
        save(&path, &Settings::default()).unwrap();
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["settings.json".to_string()]);
    }

    #[test]
    fn models_are_freed_only_after_the_idle_time_and_never_mid_dictation() {
        assert!(!should_unload_idle(599, 10, false));
        assert!(should_unload_idle(600, 10, false));
        assert!(!should_unload_idle(3_600, 10, true));
        assert!(
            !should_unload_idle(86_400, 0, false),
            "0 keeps models loaded"
        );
    }

    #[test]
    fn settings_from_before_idle_unload_get_the_default() {
        let s: Settings = serde_json::from_str(r#"{"stt":{"active_model":"m"}}"#).unwrap();
        assert_eq!(s.stt.idle_unload_minutes, DEFAULT_IDLE_UNLOAD_MINUTES);
        assert_eq!(s.stt.active_model.as_deref(), Some("m"));
    }
}
