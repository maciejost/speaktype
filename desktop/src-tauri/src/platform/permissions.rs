//! The microphone permission, the only one BM Speak needs.

use objc2::{class, msg_send, runtime::Bool};
use objc2_foundation::NSString;

use crate::platform::{Permission, PermissionKind};

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeAudio: &'static NSString;
}

/// AVAuthorizationStatus values.
const NOT_DETERMINED: isize = 0;
const AUTHORIZED: isize = 3;

fn microphone_status() -> isize {
    // SAFETY: +[AVCaptureDevice authorizationStatusForMediaType:] takes an
    // AVMediaType and returns an AVAuthorizationStatus (NSInteger).
    unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: AVMediaTypeAudio] }
}

pub fn permissions() -> Vec<Permission> {
    vec![Permission {
        kind: PermissionKind::Microphone,
        granted: microphone_status() == AUTHORIZED,
    }]
}

/// Shows the system prompt when macOS still allows one. Otherwise the caller
/// should open System Settings. Must run on the main thread.
pub fn request_permission(kind: PermissionKind) {
    match kind {
        PermissionKind::Microphone => {
            if microphone_status() != NOT_DETERMINED {
                return;
            }
            let handler = block2::RcBlock::new(|_granted: Bool| {});
            // SAFETY: +[AVCaptureDevice requestAccessForMediaType:completionHandler:]
            // takes an AVMediaType and a `void (^)(BOOL)` block, which it copies.
            let _: () = unsafe {
                msg_send![
                    class!(AVCaptureDevice),
                    requestAccessForMediaType: AVMediaTypeAudio,
                    completionHandler: &*handler
                ]
            };
        }
    }
}

pub fn permission_settings_url(kind: PermissionKind) -> &'static str {
    match kind {
        PermissionKind::Microphone => {
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
        }
    }
}
