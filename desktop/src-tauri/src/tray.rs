//! The menu bar icon. Left-clicking it opens the main window; right-clicking
//! shows a short native menu.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};

use tauri::{
    AppHandle, Emitter, Manager, Wry,
    image::Image,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

use crate::{
    AppState, LockExt,
    dictation::{DictationState, Event},
    herdr,
};

pub const TRAY_ID: &str = "main";
// Template images: macOS tints them to match the menu bar.
const ICON_IDLE: &[u8] = include_bytes!("../icons/tray/idle.png");
const ICON_RECORDING: &[u8] = include_bytes!("../icons/tray/recording.png");
const ICON_BUSY: &[u8] = include_bytes!("../icons/tray/busy.png");

/// The menu items and icon parts that follow the app's state.
struct Live {
    /// Ticked while kitchen mode is on.
    kitchen: CheckMenuItem<Wry>,
    /// Says whether herdr answers.
    herdr: MenuItem<Wry>,
    kitchen_on: AtomicBool,
    dictation: Mutex<DictationState>,
}

pub fn build(app: &AppHandle, visible: bool, kitchen_mode: bool) -> tauri::Result<()> {
    let herdr = MenuItem::with_id(
        app,
        "herdr",
        herdr_text(herdr::Status::default()),
        false,
        None::<&str>,
    )?;
    let open = MenuItem::with_id(app, "open", "Åpne BM Speak", true, None::<&str>)?;
    let dictate = MenuItem::with_id(app, "dictate", "Start diktering", true, None::<&str>)?;
    let kitchen = CheckMenuItem::with_id(
        app,
        "kitchen",
        "Kjøkkenmodus",
        true,
        kitchen_mode,
        None::<&str>,
    )?;
    let settings = MenuItem::with_id(app, "settings", "Innstillinger…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Avslutt BM Speak", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(
        app,
        &[
            &dictate, &kitchen, &herdr, &separator, &open, &settings, &separator, &quit,
        ],
    )?;
    app.manage(Live {
        kitchen,
        herdr,
        kitchen_on: AtomicBool::new(kitchen_mode),
        dictation: Mutex::new(DictationState::Idle),
    });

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
            "kitchen" => crate::toggle_kitchen_mode(app),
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
    refresh_icon(app);
    Ok(())
}

/// Swaps the icon to show whether BM Speak is idle, recording or transcribing.
pub fn show_state(app: &AppHandle, state: DictationState) {
    if let Some(live) = app.try_state::<Live>() {
        *live.dictation.lock_unpoisoned() = state;
    }
    refresh_icon(app);
}

/// Ticks the kitchen mode item and badges the icon while kitchen mode is on.
pub fn show_kitchen(app: &AppHandle, on: bool) {
    if let Some(live) = app.try_state::<Live>() {
        let _ = live.kitchen.set_checked(on);
        live.kitchen_on.store(on, Ordering::Relaxed);
    }
    refresh_icon(app);
}

/// Says in the menu whether herdr answers.
pub fn show_herdr(app: &AppHandle, status: herdr::Status) {
    if let Some(live) = app.try_state::<Live>() {
        let _ = live.herdr.set_text(herdr_text(status));
    }
}

fn herdr_text(status: herdr::Status) -> String {
    match status {
        herdr::Status {
            connected: false, ..
        } => "herdr: ikke tilkoblet".into(),
        herdr::Status { agents: 1, .. } => "herdr: tilkoblet, 1 agent".into(),
        herdr::Status { agents, .. } => format!("herdr: tilkoblet, {agents} agenter"),
    }
}

fn refresh_icon(app: &AppHandle) {
    let (Some(tray), Some(live)) = (app.tray_by_id(TRAY_ID), app.try_state::<Live>()) else {
        return;
    };
    let kitchen = live.kitchen_on.load(Ordering::Relaxed);
    let bytes = match *live.dictation.lock_unpoisoned() {
        DictationState::Idle => ICON_IDLE,
        DictationState::Recording => ICON_RECORDING,
        DictationState::Transcribing => ICON_BUSY,
    };
    let Ok(icon) = Image::from_bytes(bytes) else {
        return;
    };
    let icon = if kitchen { with_badge(&icon) } else { icon };
    let _ = tray.set_icon_with_as_template(Some(icon), true);
    let _ = tray.set_tooltip(Some(if kitchen {
        "BM Speak – kjøkkenmodus er på"
    } else {
        "BM Speak"
    }));
}

/// `icon` with a dot in its bottom-right corner, cut out from the icon with
/// a gap so it stays readable. Template images are drawn from alpha alone.
fn with_badge(icon: &Image<'_>) -> Image<'static> {
    let (width, height) = (icon.width(), icon.height());
    let mut rgba = icon.rgba().to_vec();
    let size = width.min(height) as f32;
    let radius = size * 0.17;
    let gap = size * 0.08;
    let (cx, cy) = (width as f32 - radius - 0.5, height as f32 - radius - 0.5);
    for y in 0..height {
        for x in 0..width {
            let distance = (x as f32 - cx).hypot(y as f32 - cy);
            let alpha = if distance <= radius {
                255
            } else if distance <= radius + gap {
                0
            } else {
                continue;
            };
            let i = ((y * width + x) * 4) as usize;
            rgba[i..i + 4].copy_from_slice(&[0, 0, 0, alpha]);
        }
    }
    Image::new_owned(rgba, width, height)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_the_bottom_right_corner_and_leaves_the_rest() {
        let icon = Image::from_bytes(ICON_IDLE).unwrap();
        let badged = with_badge(&icon);
        let (w, h) = (badged.width(), badged.height());
        let alpha =
            |image: &Image<'_>, x: u32, y: u32| image.rgba()[((y * w + x) * 4 + 3) as usize];

        // 36px: a 6px dot at (29.5, 29.5), and a 3px gap around it.
        assert_eq!(alpha(&badged, 30, 30), 255);
        assert_eq!(alpha(&badged, 30, 21), 0, "the gap above the dot");
        assert_eq!(alpha(&badged, 0, 0), alpha(&icon, 0, 0));
        assert_eq!(alpha(&badged, w / 2, h / 2), alpha(&icon, w / 2, h / 2));
    }
}
