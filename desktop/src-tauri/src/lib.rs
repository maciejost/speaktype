mod audio;
mod commands;
mod dictation;
mod engine;
mod history;
mod models;
mod paste;
mod pill;
mod pipeline;
mod platform;
mod settings;
mod text;
mod tray;

use std::sync::{Mutex, MutexGuard, PoisonError, RwLock, TryLockError};

use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::{
    dictation::{Controller, Event},
    engine::Engine,
    history::History,
    models::{ModelInfo, ModelStore},
    settings::{Settings, SettingsStore},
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
    pub models: ModelStore,
    /// Held for the whole of a model load or transcription.
    pub engine: Mutex<Engine>,
    /// The model currently being loaded into memory, if any.
    pub engine_loading: Mutex<Option<String>>,
    pub history: Mutex<History>,
    pub controller: Controller,
    /// Set when the saved hotkey couldn't be registered at launch.
    pub hotkey_error: Mutex<Option<String>>,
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

    /// Loads `model` into `engine`, telling the UI while it happens.
    pub fn load_model(
        &self,
        app: &AppHandle,
        engine: &mut Engine,
        model: &ModelInfo,
    ) -> Result<(), String> {
        if engine.loaded_model() == Some(model.id) {
            return Ok(());
        }
        *self.engine_loading.lock_unpoisoned() = Some(model.id.to_string());
        let _ = app.emit("engine-changed", ());
        let result = engine.load(model, &self.models.path(model));
        *self.engine_loading.lock_unpoisoned() = None;
        let _ = app.emit("engine-changed", ());
        result
    }

    /// Loads a downloaded model in the background so the first dictation is fast.
    pub fn warm_up(&self, app: &AppHandle, id: &str) {
        let Some(model) = models::find(id) else {
            return;
        };
        if !self.models.is_downloaded(id) {
            return;
        }
        let app = app.clone();
        let spawned = std::thread::Builder::new()
            .name("warm-up".into())
            .spawn(move || {
                let state = app.state::<AppState>();
                let mut engine = state.engine.lock_unpoisoned();
                if let Err(e) = state.load_model(&app, &mut engine, model) {
                    eprintln!("[models] warm-up failed: {e}");
                }
            });
        if let Err(e) = spawned {
            eprintln!("[models] couldn't start warm-up: {e}");
        }
    }
}

/// How often to check whether Accessibility was granted while it's missing.
const PERMISSION_POLL: std::time::Duration = std::time::Duration::from_secs(2);

/// While simulated input isn't allowed, waits for it to be, then switches from
/// the fallback shortcut back to the saved single-modifier hotkey.
fn watch_simulated_input(app: &AppHandle) {
    if platform::can_simulate_input() {
        return;
    }
    while !platform::can_simulate_input() {
        std::thread::sleep(PERMISSION_POLL);
    }
    let state = app.state::<AppState>();
    match state
        .controller
        .refresh_hotkey(app, &state.settings().hotkey)
    {
        Ok(true) => *state.hotkey_error.lock_unpoisoned() = None,
        Ok(false) => {}
        Err(e) => {
            eprintln!("[hotkey] {e}");
            *state.hotkey_error.lock_unpoisoned() = Some(e);
        }
    }
    let _ = app.emit("status-changed", ());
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
            let mut settings = settings_store.load();
            let data_dir = app.path().app_data_dir()?;
            let history = History::load(&data_dir);
            let show_tray_icon = settings.show_tray_icon;

            let bundled_dir = app.path().resource_dir().ok().map(|dir| dir.join("models"));
            let model_store = ModelStore::new(data_dir.join("models"), bundled_dir);
            model_store.link_bundled();
            // With the model shipped in the app, there's no download to select it.
            if !model_store.is_downloaded(&settings.selected_model)
                && let Some(model) = models::CATALOG.iter().find(|m| model_store.is_downloaded(m.id))
            {
                settings.selected_model = model.id.to_string();
                if let Err(e) = settings_store.save(&settings) {
                    eprintln!("[settings] {e}");
                }
            }

            app.manage(AppState {
                settings: RwLock::new(settings),
                settings_store,
                models: model_store,
                engine: Mutex::default(),
                engine_loading: Mutex::new(None),
                history: Mutex::new(history),
                controller: Controller::spawn(app.handle().clone())?,
                hotkey_error: Mutex::new(None),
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
                    if let Err(e) = result {
                        eprintln!("[hotkey] {e}");
                        *state.hotkey_error.lock_unpoisoned() = Some(e);
                    }
                    state.controller.send(Event::RefreshPill);
                    state.warm_up(&handle, &settings.selected_model);
                    watch_simulated_input(&handle);
                })?;

            tray::build(app.handle(), show_tray_icon)?;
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
            commands::get_settings,
            commands::save_settings,
            commands::list_input_devices,
            commands::list_models,
            commands::get_engine_status,
            commands::download_model,
            commands::cancel_download,
            commands::delete_model,
            commands::get_history,
            commands::delete_history_item,
            commands::clear_history,
            commands::toggle_dictation,
            commands::get_permissions,
            commands::request_permission,
            commands::open_permission_settings,
            commands::open_main_window,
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
