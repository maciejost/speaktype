mod audio;
mod commands;
mod delivery;
mod dictation;
mod engine;
mod herdr;
mod history;
mod inbox;
mod kitchen;
mod models;
mod pill;
mod pipeline;
mod platform;
mod settings;
mod speech;
mod text;
mod tray;
mod vad;

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError, RwLock, TryLockError},
};

use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::{
    dictation::{Controller, Event},
    engine::Engine,
    history::History,
    settings::{Settings, SettingsStore},
    speech::Speaker,
};

/// Locking that ignores poisoning. The data behind these locks stays usable
/// after a panic interrupted an update, and one failed dictation shouldn't make
/// every later command panic too.
pub(crate) trait LockExt<T> {
    fn lock_unpoisoned(&self) -> MutexGuard<'_, T>;
    /// `None` only when another thread holds the lock.
    fn try_lock_unpoisoned(&self) -> Option<MutexGuard<'_, T>>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_unpoisoned(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn try_lock_unpoisoned(&self) -> Option<MutexGuard<'_, T>> {
        match self.try_lock() {
            Ok(guard) => Some(guard),
            Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        }
    }
}

pub(crate) struct AppState {
    settings: RwLock<Settings>,
    settings_store: SettingsStore,
    /// The speech model inside the app.
    pub model_path: PathBuf,
    /// Held for the whole of a model load or transcription.
    pub engine: Mutex<Engine>,
    pub history: Mutex<History>,
    pub controller: Controller,
    /// Set when the saved hotkey couldn't be registered at launch.
    pub hotkey_error: Mutex<Option<String>>,
    /// Reads replies aloud in kitchen mode.
    pub speaker: Speaker,
    /// Whether herdr answered at the last check.
    pub herdr: Mutex<herdr::Status>,
}

impl AppState {
    pub fn settings(&self) -> Settings {
        self.settings
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn replace_settings(&self, settings: Settings) -> Result<(), String> {
        self.settings_store.save(&settings)?;
        *self
            .settings
            .write()
            .unwrap_or_else(PoisonError::into_inner) = settings;
        Ok(())
    }

    /// Loads the model into `engine` unless it's already there.
    pub fn load_model(&self, engine: &mut Engine) -> Result<(), String> {
        engine.load(&self.model_path)
    }

    /// Loads the model in the background so the first dictation is fast.
    pub fn warm_up(&self, app: &AppHandle) {
        let app = app.clone();
        let spawned = std::thread::Builder::new()
            .name("warm-up".into())
            .spawn(move || {
                let state = app.state::<AppState>();
                let mut engine = state.engine.lock_unpoisoned();
                if let Err(e) = state.load_model(&mut engine) {
                    eprintln!("[model] warm-up failed: {e}");
                }
            });
        if let Err(e) = spawned {
            eprintln!("[model] couldn't start warm-up: {e}");
        }
    }
}

/// Puts kitchen mode into effect: tells the Claude hook whether to pass
/// replies on, ticks the menu bar item, and stops reading when it's turned off.
pub fn apply_kitchen_mode(app: &AppHandle, on: bool) {
    if !on {
        app.state::<AppState>().speaker.stop();
    }
    match app.path().home_dir() {
        Ok(home) => {
            if let Err(e) = inbox::set_kitchen(&home, on) {
                eprintln!("[kitchen] couldn't update the marker file: {e}");
            }
        }
        Err(e) => eprintln!("[kitchen] no home folder: {e}"),
    }
    tray::show_kitchen(app, on);
}

/// Turns kitchen mode on or off from the menu bar, and saves it.
pub fn toggle_kitchen_mode(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut settings = state.settings();
    settings.kitchen_mode = !settings.kitchen_mode;
    let on = settings.kitchen_mode;
    if let Err(e) = state.replace_settings(settings) {
        eprintln!("[kitchen] couldn't save the setting: {e}");
        return tray::show_kitchen(app, !on);
    }
    apply_kitchen_mode(app, on);
    // Starts or stops the wake word listener.
    state.controller.send(Event::RefreshPill);
    let _ = app.emit("settings-changed", ());
}

pub fn run() {
    let app = tauri::Builder::default()
        // Launching BM Speak again brings the running app forward instead of
        // starting a second copy with its own tray icon and hotkey.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::open_main_window(app, None);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            engine::silence_logs();
            let settings_store = SettingsStore::new(app.path().app_config_dir()?);
            let settings = settings_store.load();
            let data_dir = app.path().app_data_dir()?;
            let history = History::load(&data_dir);
            let show_tray_icon = settings.show_tray_icon;

            let model_path = models::path(&app.path().resource_dir()?);

            app.manage(AppState {
                settings: RwLock::new(settings),
                settings_store,
                model_path,
                engine: Mutex::default(),
                history: Mutex::new(history),
                controller: Controller::spawn(app.handle().clone())?,
                hotkey_error: Mutex::new(None),
                speaker: Speaker::default(),
                herdr: Mutex::default(),
            });

            if let Some(main) = app.get_webview_window("main") {
                platform::style_main_window(&main);
            }

            // Shortcut registration waits on the main thread, so it can't run
            // here before the event loop starts.
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("startup".into())
                .spawn(move || {
                    let state = handle.state::<AppState>();
                    // Read now rather than captured above, in case the UI has
                    // already saved a change.
                    let settings = state.settings();
                    let result = state.controller.register_hotkey(&handle, &settings.hotkey);
                    let extra = state
                        .controller
                        .register_extra_hotkey(&handle, &settings.extra_hotkey);
                    if let Err(e) = result.and(extra) {
                        eprintln!("[hotkey] {e}");
                        *state.hotkey_error.lock_unpoisoned() = Some(e);
                    }
                    state.controller.send(Event::RefreshPill);
                    state.warm_up(&handle);
                })?;

            let kitchen_mode = app.state::<AppState>().settings().kitchen_mode;
            tray::build(app.handle(), show_tray_icon, kitchen_mode)?;
            apply_kitchen_mode(app.handle(), kitchen_mode);
            let handle = app.handle().clone();
            herdr::watch_status(app.path().home_dir()?, move |status| {
                *handle.state::<AppState>().herdr.lock_unpoisoned() = status;
                tray::show_herdr(&handle, status);
                let _ = handle.emit("herdr-status", status);
            })?;
            let controller = app.state::<AppState>().controller.clone();
            inbox::watch(&app.path().home_dir()?, move |reply| {
                controller.send(Event::Reply(reply));
            })?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the main window keeps BM Speak running in the menu bar.
            if let ("main", WindowEvent::CloseRequested { api, .. }) = (window.label(), event) {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_herdr_status,
            commands::get_settings,
            commands::save_settings,
            commands::list_input_devices,
            commands::get_history,
            commands::delete_history_item,
            commands::clear_history,
            commands::toggle_dictation,
            commands::get_permissions,
            commands::request_permission,
            commands::open_permission_settings,
            commands::open_main_window,
            commands::list_voices,
            commands::preview_voice,
        ])
        .build(tauri::generate_context!())
        .expect("error while building BM Speak");

    app.run(|app, event| {
        // Clicking the Dock icon brings the hidden window back.
        if let tauri::RunEvent::Reopen { .. } = event {
            tray::open_main_window(app, None);
        }
    });
}
