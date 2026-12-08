//! The menu bar icon. Left-clicking it opens the main window; right-clicking
//! shows a short native menu.

use tauri::{
    AppHandle, Emitter, Manager,
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::{
    AppState,
    dictation::{DictationState, Event},
};

pub const TRAY_ID: &str = "main";
// Template images: macOS tints them to match the menu bar.
const ICON_IDLE: &[u8] = include_bytes!("../icons/tray/idle.png");
const ICON_RECORDING: &[u8] = include_bytes!("../icons/tray/recording.png");
const ICON_BUSY: &[u8] = include_bytes!("../icons/tray/busy.png");

pub fn build(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Åpne BM Speak", true, None::<&str>)?;
    let dictate = MenuItem::with_id(app, "dictate", "Start diktering", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Innstillinger…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Avslutt BM Speak", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[&dictate, &separator, &open, &settings, &separator, &quit],
    )?;

    TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("BM Speak")
        .icon(Image::from_bytes(ICON_IDLE)?)
        .icon_as_template(true)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => open_main_window(app, None),
            "settings" => open_main_window(app, Some("settings")),
            "dictate" => app.state::<AppState>().controller.send(Event::Toggle),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                open_main_window(tray.app_handle(), None);
            }
        })
        .build(app)?
        .set_visible(visible)?;
    Ok(())
}

/// Swaps the icon to show whether BM Speak is idle, recording or transcribing.
pub fn show_state(app: &AppHandle, state: DictationState) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let bytes = match state {
        DictationState::Idle => ICON_IDLE,
        DictationState::Recording => ICON_RECORDING,
        DictationState::Transcribing => ICON_BUSY,
    };
    if let Ok(icon) = Image::from_bytes(bytes) {
        let _ = tray.set_icon_with_as_template(Some(icon), true);
    }
}

/// Shows the main window, optionally on a specific screen ("settings", "history"…).
pub fn open_main_window(app: &AppHandle, route: Option<&str>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        if let Some(route) = route {
            let _ = app.emit_to("main", "navigate", route);
        }
    }
}
