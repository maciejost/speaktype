//! Commands the UI calls through `invoke`.
//!
//! All are async so they run off the main thread: shortcut registration waits
//! on the main thread.
//! Work that can block for a while, like waiting for the engine, runs on the
//! blocking thread pool so it doesn't hold up other commands.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::{
    AppState, LockExt,
    audio::{self, InputDevice},
    device::{self, DeviceInfo, Recommendation},
    dictation::Event,
    history::HistoryItem,
    models::ModelStatus,
    platform::{self, Permission, PermissionKind},
    settings::Settings,
    tray,
};

type CommandResult<T> = Result<T, String>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    version: String,
    hotkey_error: Option<String>,
    /// Single-modifier hotkeys this OS supports, e.g. "Fn".
    modifier_hotkeys: &'static [&'static str],
    /// The hotkey listened for right now. Differs from the saved one while a
    /// single-modifier hotkey falls back to a regular shortcut.
    active_hotkey: Option<String>,
    /// Whether dictation can paste and use single-modifier hotkeys
    /// (macOS Accessibility). Without it text is only copied.
    can_simulate_input: bool,
}

#[tauri::command]
pub async fn get_status(app: AppHandle, state: State<'_, AppState>) -> CommandResult<Status> {
    Ok(Status {
        version: app.package_info().version.to_string(),
        hotkey_error: state.hotkey_error.lock_unpoisoned().clone(),
        modifier_hotkeys: platform::MODIFIER_HOTKEYS,
        active_hotkey: state.controller.active_hotkey(),
        can_simulate_input: platform::can_simulate_input(),
    })
}

// ---- Settings ----

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CommandResult<Settings> {
    Ok(state.settings())
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> CommandResult<Settings> {
    let previous = state.settings();
    let hotkey_changed = settings.hotkey != previous.hotkey;

    if hotkey_changed && let Err(e) = state.controller.register_hotkey(&app, &settings.hotkey) {
        // Put the old hotkey back so dictation keeps working.
        let _ = state.controller.register_hotkey(&app, &previous.hotkey);
        return Err(e);
    }
    if let Err(e) = state.replace_settings(settings.clone()) {
        // Keep the registered hotkey in step with the saved settings.
        if hotkey_changed {
            let _ = state.controller.register_hotkey(&app, &previous.hotkey);
        }
        return Err(e);
    }
    if hotkey_changed {
        *state.hotkey_error.lock_unpoisoned() = None;
    }
    if settings.selected_model != previous.selected_model {
        state.warm_up(&app, &settings.selected_model);
    }
    if settings.show_tray_icon != previous.show_tray_icon
        && let Some(tray) = app.tray_by_id(tray::TRAY_ID)
    {
        let _ = tray.set_visible(settings.show_tray_icon);
    }
    state.controller.send(Event::RefreshPill);
    let _ = app.emit("settings-changed", ());
    Ok(settings)
}

#[tauri::command]
pub async fn list_input_devices() -> CommandResult<Vec<InputDevice>> {
    Ok(audio::list_input_devices())
}

// ---- Models ----

#[tauri::command]
pub async fn list_models(state: State<'_, AppState>) -> CommandResult<Vec<ModelStatus>> {
    Ok(state.models.statuses())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineStatus {
    loaded: Option<String>,
    loading: Option<String>,
}

#[tauri::command]
pub async fn get_engine_status(state: State<'_, AppState>) -> CommandResult<EngineStatus> {
    let loading = state.engine_loading.lock_unpoisoned().clone();
    // While a model loads the engine is locked, and nothing is usable yet anyway.
    let loaded = state
        .engine
        .try_lock_unpoisoned()
        .and_then(|engine| engine.loaded_model().map(str::to_string));
    Ok(EngineStatus { loaded, loading })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceReport {
    device: DeviceInfo,
    recommendation: Recommendation,
}

#[tauri::command]
pub async fn get_device_info(state: State<'_, AppState>) -> CommandResult<DeviceReport> {
    let device = state.device().clone();
    let language = state.settings().language;
    Ok(DeviceReport {
        recommendation: device::recommend(&device, &language),
        device,
    })
}

#[tauri::command]
pub async fn download_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    accelerator: Option<bool>,
) -> CommandResult<()> {
    let _ = app.emit("models-changed", ());
    let result = state
        .models
        .download(&id, accelerator, |progress| {
            let _ = app.emit("model-progress", progress);
        })
        .await;
    let _ = app.emit("models-changed", ());
    result?;

    // The first downloaded model becomes the selected one.
    let mut settings = state.settings();
    if settings.selected_model.is_empty() {
        settings.selected_model = id.clone();
        state.replace_settings(settings)?;
        let _ = app.emit("settings-changed", ());
    }
    if state.settings().selected_model == id {
        state.warm_up(&app, &id);
    }
    Ok(())
}

#[tauri::command]
pub async fn cancel_download(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    state.models.cancel(&id);
    Ok(())
}

#[tauri::command]
pub async fn delete_model(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<()> {
    // Waits for any transcription using the model to finish.
    let unload_app = app.clone();
    let unload_id = id.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = unload_app.state::<AppState>();
        let mut engine = state.engine.lock_unpoisoned();
        if engine.loaded_model() == Some(unload_id.as_str()) {
            engine.unload();
        }
    })
    .await
    .map_err(|e| e.to_string())?;
    state.models.delete(&id)?;
    let mut settings = state.settings();
    if settings.selected_model == id {
        settings.selected_model.clear();
        state.replace_settings(settings)?;
        let _ = app.emit("settings-changed", ());
    }
    let _ = app.emit("models-changed", ());
    let _ = app.emit("engine-changed", ());
    Ok(())
}

// ---- History ----

#[tauri::command]
pub async fn get_history(state: State<'_, AppState>) -> CommandResult<Vec<HistoryItem>> {
    Ok(state.history.lock_unpoisoned().items().to_vec())
}

#[tauri::command]
pub async fn delete_history_item(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CommandResult<()> {
    state.history.lock_unpoisoned().delete(&id)?;
    let _ = app.emit("history-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn clear_history(app: AppHandle, state: State<'_, AppState>) -> CommandResult<()> {
    state.history.lock_unpoisoned().clear()?;
    let _ = app.emit("history-changed", ());
    Ok(())
}

// ---- Dictation ----

/// Starts or stops recording, as if the hotkey was pressed in toggle mode.
#[tauri::command]
pub async fn toggle_dictation(state: State<'_, AppState>) -> CommandResult<()> {
    state.controller.send(Event::Toggle);
    Ok(())
}

// ---- Permissions ----

#[tauri::command]
pub async fn get_permissions() -> CommandResult<Vec<Permission>> {
    Ok(platform::permissions())
}

#[tauri::command]
pub async fn request_permission(app: AppHandle, kind: PermissionKind) -> CommandResult<()> {
    // The macOS prompts must be shown from the main thread.
    app.run_on_main_thread(move || platform::request_permission(kind))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn open_permission_settings(app: AppHandle, kind: PermissionKind) -> CommandResult<()> {
    let url = platform::permission_settings_url(kind);
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

// ---- App windows ----

/// Opens the main window, optionally on a screen such as "settings" or "history".
#[tauri::command]
pub async fn open_main_window(app: AppHandle, route: Option<String>) -> CommandResult<()> {
    tray::open_main_window(&app, route.as_deref());
    Ok(())
}
