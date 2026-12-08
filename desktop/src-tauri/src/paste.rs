//! Inserts text into the focused app by putting it on the clipboard and
//! simulating the paste shortcut, then puts the user's clipboard back. When
//! simulated keys aren't allowed (macOS without Accessibility), the text is
//! only copied, for the user to paste themselves.
//!
//! One thread owns the clipboard for the app's lifetime.

use std::{
    sync::mpsc::{self, Sender},
    thread,
    time::Duration,
};

use arboard::{Clipboard, ImageData};
use enigo::{Enigo, Settings};

use crate::platform;

/// Gives the user time to let go of the hotkey's modifier keys, which would
/// otherwise combine with the simulated paste shortcut.
const BEFORE_PASTE: Duration = Duration::from_millis(250);
/// How long the target app gets to read the clipboard before it is restored.
const BEFORE_RESTORE: Duration = Duration::from_millis(350);

struct Job {
    text: String,
    restore_clipboard: bool,
    /// Press the paste shortcut. Without it the text is only copied.
    simulate: bool,
}

/// Handle to the paste thread. Cloning it is cheap; the thread exits once every
/// handle is gone.
#[derive(Clone)]
pub struct Paster {
    tx: Sender<Job>,
}

enum Saved {
    Text(String),
    Image(ImageData<'static>),
    Empty,
}

impl Paster {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned = thread::Builder::new().name("paste".into()).spawn(move || {
            // Both are created on first use and retried if that fails. Enigo
            // never shows the macOS Accessibility prompt itself: copy-only
            // jobs don't create it, and permission is requested from the UI.
            let mut clipboard = None;
            let mut enigo = None;
            for job in rx {
                if clipboard.is_none() {
                    clipboard = Clipboard::new()
                        .map_err(|e| eprintln!("[paste] clipboard unavailable: {e}"))
                        .ok();
                }
                let Some(clipboard) = clipboard.as_mut() else {
                    continue;
                };
                if job.simulate && enigo.is_none() {
                    let settings = Settings {
                        open_prompt_to_get_permissions: false,
                        ..Settings::default()
                    };
                    enigo = Enigo::new(&settings)
                        .map_err(|e| eprintln!("[paste] keyboard simulation unavailable: {e}"))
                        .ok();
                }
                if let Err(e) = paste(clipboard, enigo.as_mut(), &job) {
                    eprintln!("[paste] {e}");
                }
            }
        });
        // Without the thread, jobs are dropped but transcripts still reach
        // History, the same as when the clipboard is unavailable.
        if let Err(e) = spawned {
            eprintln!("[paste] couldn't start the paste thread: {e}");
        }
        Self { tx }
    }

    /// Queues `text` to be pasted into the focused app. Returns immediately.
    pub fn paste(&self, text: String, restore_clipboard: bool) {
        let _ = self.tx.send(Job {
            text,
            restore_clipboard,
            simulate: true,
        });
    }

    /// Queues `text` to be put on the clipboard and left there. Returns immediately.
    pub fn copy(&self, text: String) {
        let _ = self.tx.send(Job {
            text,
            restore_clipboard: false,
            simulate: false,
        });
    }
}

fn paste(clipboard: &mut Clipboard, enigo: Option<&mut Enigo>, job: &Job) -> Result<(), String> {
    let saved = job.restore_clipboard.then(|| save(clipboard));
    clipboard
        .set_text(job.text.as_str())
        .map_err(|e| format!("Couldn't set clipboard: {e}"))?;
    if !job.simulate {
        return Ok(());
    }

    thread::sleep(BEFORE_PASTE);
    // If this fails the text stays on the clipboard for the user to paste by hand.
    platform::send_paste_shortcut(enigo)?;

    let Some(saved) = saved else {
        return Ok(());
    };
    thread::sleep(BEFORE_RESTORE);
    // If the user copied something else in the meantime, keep that instead.
    if clipboard.get_text().ok().as_deref() != Some(job.text.as_str()) {
        return Ok(());
    }
    match saved {
        Saved::Text(text) => clipboard.set_text(text),
        Saved::Image(image) => clipboard.set_image(image),
        Saved::Empty => clipboard.clear(),
    }
    .map_err(|e| format!("Couldn't restore clipboard: {e}"))
}

fn save(clipboard: &mut Clipboard) -> Saved {
    if let Ok(text) = clipboard.get_text() {
        return Saved::Text(text);
    }
    if let Ok(image) = clipboard.get_image() {
        return Saved::Image(image);
    }
    Saved::Empty
}
