//! Commands the UI calls through `invoke`.
//!
//! All are async so they run off the main thread: shortcut registration waits
//! on the main thread.
//! Work that can block for a while, like waiting for the engine, runs on the
//! blocking thread pool so it doesn't hold up other commands.

use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::{
    AppState, LockExt,
    audio::{self, InputDevice},
    dictation::Event,
    herdr,
    history::HistoryItem,
    platform::{self, Permission, PermissionKind},
    settings::Settings,
    speech, tray,
};

type CommandResult<T> = Result<T, String>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    version: String,
    hotkey_error: Option<String>,
}

#[tauri::command]
pub async fn get_status(app: AppHandle, state: State<'_, AppState>) -> CommandResult<Status> {
    Ok(Status {
        version: app.package_info().version.to_string(),
        hotkey_error: state.hotkey_error.lock_unpoisoned().clone(),
    })
}

/// Whether herdr answered at the last check. Changes arrive as `herdr-status`.
#[tauri::command]
pub async fn get_herdr_status(state: State<'_, AppState>) -> CommandResult<herdr::Status> {
    Ok(*state.herdr.lock_unpoisoned())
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
    let extra_changed = settings.extra_hotkey != previous.extra_hotkey;
    // Puts the old hotkeys back so dictation keeps working, and the
    // registered hotkeys stay in step with the saved settings.
    let restore = || {
        if hotkey_changed {
            let _ = state.controller.register_hotkey(&app, &previous.hotkey);
        }
        if extra_changed {
            let _ = state
                .controller
                .register_extra_hotkey(&app, &previous.extra_hotkey);
        }
    };

    let mut registered = Ok(());
    if hotkey_changed {
        registered = state.controller.register_hotkey(&app, &settings.hotkey);
    }
    if extra_changed && registered.is_ok() {
        registered = state
            .controller
            .register_extra_hotkey(&app, &settings.extra_hotkey);
    }
    if let Err(e) = registered.and_then(|()| state.replace_settings(settings.clone())) {
        restore();
        return Err(e);
    }
    if hotkey_changed || extra_changed {
        *state.hotkey_error.lock_unpoisoned() = None;
    }
    if settings.kitchen_mode != previous.kitchen_mode {
        crate::apply_kitchen_mode(&app, settings.kitchen_mode);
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

// ---- Kitchen mode ----

/// The Norwegian voices replies can be read in.
#[tauri::command]
pub async fn list_voices() -> CommandResult<Vec<String>> {
    Ok(speech::norwegian_voices())
}

/// Reads a sample sentence in `voice`, or the best Norwegian one when empty.
#[tauri::command]
pub async fn preview_voice(state: State<'_, AppState>, voice: String) -> CommandResult<()> {
    state
        .speaker
        .speak("Hei! Slik høres svarene fra Claude ut.", &voice, || {});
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
