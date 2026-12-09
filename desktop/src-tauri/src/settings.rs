//! User settings, stored as JSON in the app's config directory.
//!
//! Every field falls back to its default when missing, so settings files from
//! older versions keep loading as fields are added.

use std::{
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::text::DictionaryEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecordingMode {
    /// Record while the hotkey is held, transcribe on release.
    Hold,
    /// Press once to start, again to stop.
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: Theme,
    /// Global shortcut in Tauri accelerator syntax, e.g. "Ctrl+Shift+Space".
    pub hotkey: String,
    /// A second shortcut that works like `hotkey`, e.g. F18 on an external
    /// keyboard. Empty when unused. Never a single modifier key.
    pub extra_hotkey: String,
    pub recording_mode: RecordingMode,
    /// "no", "en", or "auto" to pick between them for each dictation.
    pub language: String,
    /// Input device id from cpal, or empty for the system default.
    pub input_device: String,
    /// Type into herdr's focused pane when a terminal is in front, instead of pasting.
    pub send_to_herdr: bool,
    /// Prompts are submitted to herdr, and Claude's replies are read aloud.
    pub kitchen_mode: bool,
    /// In kitchen mode, listen all the time for utterances that start with "Claude".
    pub wake_word: bool,
    /// The voice replies are read in, as `say -v` names it. Empty for the best Norwegian one.
    pub voice: String,
    pub always_show_pill: bool,
    pub show_tray_icon: bool,
    pub dictionary: Vec<DictionaryEntry>,
    pub has_completed_onboarding: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::System,
            hotkey: crate::platform::DEFAULT_HOTKEY.to_string(),
            extra_hotkey: String::new(),
            recording_mode: RecordingMode::Hold,
            language: "auto".to_string(),
            input_device: String::new(),
            send_to_herdr: true,
            kitchen_mode: false,
            wake_word: false,
            voice: String::new(),
            always_show_pill: false,
            show_tray_icon: true,
            dictionary: Vec::new(),
            has_completed_onboarding: false,
        }
    }
}

/// Single modifier keys, which needed Accessibility before BM Speak stopped
/// asking for it. A saved one is replaced by the default.
const RETIRED_HOTKEYS: &[&str] = &[
    "Fn",
    "RightCommand",
    "LeftCommand",
    "RightOption",
    "LeftOption",
    "RightControl",
    "LeftControl",
];

impl Settings {
    fn upgraded(mut self) -> Self {
        if RETIRED_HOTKEYS.contains(&self.hotkey.as_str()) {
            self.hotkey = crate::platform::DEFAULT_HOTKEY.to_string();
        }
        self
    }
}

pub struct SettingsStore {
    path: PathBuf,
}

impl SettingsStore {
    pub fn new(config_dir: PathBuf) -> Self {
        Self {
            path: config_dir.join("settings.json"),
        }
    }

    /// Reads settings, falling back to defaults if the file is missing or unreadable.
    ///
    /// An unreadable file is moved aside to `settings.json.corrupt` and logged,
    /// so the next save doesn't silently overwrite the user's settings.
    pub fn load(&self) -> Settings {
        let parsed = match fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Settings::upgraded)
                .map_err(|e| e.to_string()),
            Err(e) if e.kind() == ErrorKind::NotFound => return Settings::default(),
            Err(e) => Err(e.to_string()),
        };
        parsed.unwrap_or_else(|e| {
            let backup = self.path.with_extension("json.corrupt");
            eprintln!(
                "[settings] couldn't read {}: {e}; moving it to {}",
                self.path.display(),
                backup.display()
            );
            if let Err(e) = fs::rename(&self.path, &backup) {
                eprintln!("[settings] couldn't move it aside: {e}");
            }
            Settings::default()
        })
    }

    /// Saves settings. Writes to a temporary file, flushes it to disk and renames
    /// it into place, so a crash mid-write can't leave a truncated file.
    pub fn save(&self, settings: &Settings) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        let result = write_synced(&tmp, &json).and_then(|()| fs::rename(&tmp, &self.path));
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result.map_err(|e| e.to_string())
    }
}

fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> (SettingsStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("bm-speak-test-{}", uuid::Uuid::new_v4()));
        (SettingsStore::new(dir.join("config")), dir)
    }

    #[test]
    fn missing_file_loads_defaults() {
        let (store, dir) = temp_store();
        let settings = store.load();
        assert_eq!(settings.theme, Theme::System);
        assert_eq!(settings.language, "auto");
        assert!(!dir.exists(), "loading doesn't create anything");
    }

    #[test]
    fn save_and_load_round_trip() {
        let (store, dir) = temp_store();
        let mut settings = Settings {
            recording_mode: RecordingMode::Toggle,
            ..Settings::default()
        };
        store.save(&settings).unwrap();
        settings.theme = Theme::Dark;
        store.save(&settings).unwrap();

        let loaded = store.load();
        assert_eq!(loaded.theme, Theme::Dark);
        assert_eq!(loaded.recording_mode, RecordingMode::Toggle);
        assert!(!dir.join("config/settings.json.tmp").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn older_files_missing_fields_keep_what_they_have() {
        let json = r#"{
            "theme": "light",
            "recordingMode": "toggle",
            "dictionary": [{"id": "1", "trigger": "bm speak", "replacement": "BM Speak"}]
        }"#;
        let settings: Settings = serde_json::from_str(json).unwrap();
        assert_eq!(settings.theme, Theme::Light);
        assert_eq!(settings.recording_mode, RecordingMode::Toggle);
        assert_eq!(settings.hotkey, crate::platform::DEFAULT_HOTKEY);
        assert!(settings.show_tray_icon);
        let entry = &settings.dictionary[0];
        assert!(entry.is_enabled && entry.match_whole_word);
    }

    #[test]
    fn a_saved_fn_hotkey_becomes_the_default() {
        let (store, dir) = temp_store();
        fs::create_dir_all(dir.join("config")).unwrap();
        fs::write(
            dir.join("config/settings.json"),
            r#"{"hotkey": "Fn", "extraHotkey": "F18"}"#,
        )
        .unwrap();

        let settings = store.load();
        assert_eq!(settings.hotkey, crate::platform::DEFAULT_HOTKEY);
        assert_eq!(settings.extra_hotkey, "F18");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn serializes_with_the_field_names_the_frontend_expects() {
        let value = serde_json::to_value(Settings::default()).unwrap();
        for key in [
            "theme",
            "hotkey",
            "extraHotkey",
            "recordingMode",
            "language",
            "inputDevice",
            "sendToHerdr",
            "alwaysShowPill",
            "showTrayIcon",
            "kitchenMode",
            "wakeWord",
            "voice",
            "dictionary",
            "hasCompletedOnboarding",
        ] {
            assert!(value.get(key).is_some(), "missing {key}");
        }
        assert_eq!(value["recordingMode"], "hold");
    }

    #[test]
    fn unreadable_file_is_set_aside_and_defaults_load() {
        let (store, dir) = temp_store();
        fs::create_dir_all(dir.join("config")).unwrap();
        fs::write(dir.join("config/settings.json"), r#"{"theme": "sepia"}"#).unwrap();

        assert_eq!(store.load().theme, Theme::System);
        assert!(dir.join("config/settings.json.corrupt").is_file());
        assert!(!dir.join("config/settings.json").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
