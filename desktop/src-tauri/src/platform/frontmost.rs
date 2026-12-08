//! Which app is in front. Reading it needs no permissions.

use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
use objc2_foundation::NSString;

/// Terminal emulators, where a terminal multiplexer like herdr can run.
const TERMINAL_APPS: &[&str] = &[
    "com.apple.Terminal",
    "com.googlecode.iterm2",
    "com.mitchellh.ghostty",
    "io.alacritty",
    "org.alacritty",
    "net.kovidgoyal.kitty",
    "com.github.wez.wezterm",
    "dev.warp.Warp-Stable",
    "dev.warp.Warp",
    "co.zeit.hyper",
    "org.tabby",
];

/// Editors with a built-in terminal: VS Code, VSCodium and Cursor.
const EDITORS_WITH_TERMINAL: &[&str] = &[
    "com.microsoft.VSCode",
    "com.vscodium",
    "com.todesktop.230313mzl4w4u92",
];

/// A terminal emulator is in front.
pub fn terminal_app_in_front() -> bool {
    frontmost_bundle_id().is_some_and(|id| TERMINAL_APPS.contains(&id.as_str()))
}

/// A terminal emulator, or an editor that may have its terminal focused, is in front.
pub fn any_terminal_in_front() -> bool {
    frontmost_bundle_id().is_some_and(|id| {
        TERMINAL_APPS.contains(&id.as_str()) || EDITORS_WITH_TERMINAL.contains(&id.as_str())
    })
}

fn frontmost_bundle_id() -> Option<String> {
    // Callers may run on short-lived threads with no autorelease pool of their own.
    objc2::rc::autoreleasepool(|_| {
        // SAFETY: +[NSWorkspace sharedWorkspace] returns NSWorkspace *,
        // frontmostApplication returns a nullable NSRunningApplication *, and
        // bundleIdentifier returns a nullable NSString *. Retained handles the
        // reference counts, and nil becomes None rather than a panic.
        unsafe {
            let workspace: Option<Retained<AnyObject>> =
                msg_send![class!(NSWorkspace), sharedWorkspace];
            let app: Option<Retained<AnyObject>> = msg_send![&*workspace?, frontmostApplication];
            let id: Option<Retained<NSString>> = msg_send![&*app?, bundleIdentifier];
            id.map(|id| id.to_string())
        }
    })
}
