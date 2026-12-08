//! macOS specifics: the microphone permission, which app is in front, and window chrome.

mod frontmost;
mod permissions;

use serde::{Deserialize, Serialize};
use tauri::{TitleBarStyle, WebviewWindow};

pub use frontmost::terminal_app_in_front;
pub use permissions::{permission_settings_url, permissions, request_permission};

/// The shortcut used until the user picks one.
pub const DEFAULT_HOTKEY: &str = "Ctrl+Shift+Space";

/// Hides the title bar and lets content run under the traffic lights.
pub fn style_main_window(window: &WebviewWindow) {
    let _ = window.set_title_bar_style(TitleBarStyle::Overlay);
    let _ = window.set_title("");
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionKind {
    Microphone,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Permission {
    pub kind: PermissionKind,
    pub granted: bool,
}
