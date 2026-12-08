//! Hands transcripts to the user: typed into herdr's focused pane when it's
//! wanted and herdr answers, or else copied to the clipboard for ⌘V. Neither
//! needs a permission.
//!
//! One thread owns the clipboard for the app's lifetime.

use std::{
    path::PathBuf,
    sync::mpsc::{self, Sender},
    thread,
};

use arboard::Clipboard;

use crate::herdr;

struct Job {
    text: String,
    /// herdr's socket, to try before the clipboard.
    herdr: Option<PathBuf>,
}

/// Where a transcript ended up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivered {
    Herdr,
    Copied,
}

/// Handle to the delivery thread. Cloning it is cheap; the thread exits once
/// every handle is gone.
#[derive(Clone)]
pub struct Delivery {
    tx: Sender<Job>,
}

impl Delivery {
    /// `on_delivered` hears where each transcript ended up. It runs on the
    /// delivery thread, and isn't called when the clipboard is unavailable.
    pub fn spawn(on_delivered: impl Fn(Delivered) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned = thread::Builder::new()
            .name("delivery".into())
            .spawn(move || {
                // Created on first use and retried if that fails.
                let mut clipboard = None;
                for job in rx {
                    if let Some(socket) = &job.herdr {
                        match herdr::send(socket, &job.text) {
                            Ok(_) => {
                                on_delivered(Delivered::Herdr);
                                continue;
                            }
                            Err(e) => eprintln!("[herdr] {e}, copying instead"),
                        }
                    }
                    if clipboard.is_none() {
                        clipboard = Clipboard::new()
                            .map_err(|e| eprintln!("[clipboard] unavailable: {e}"))
                            .ok();
                    }
                    let Some(clipboard) = clipboard.as_mut() else {
                        continue;
                    };
                    match clipboard.set_text(job.text) {
                        Ok(()) => on_delivered(Delivered::Copied),
                        Err(e) => eprintln!("[clipboard] couldn't copy: {e}"),
                    }
                }
            });
        // Without the thread, transcripts still reach History, the same as
        // when the clipboard is unavailable.
        if let Err(e) = spawned {
            eprintln!("[delivery] couldn't start the delivery thread: {e}");
        }
        Self { tx }
    }

    /// Queues `text` to be copied to the clipboard. Returns immediately.
    pub fn copy(&self, text: String) {
        let _ = self.tx.send(Job { text, herdr: None });
    }

    /// Queues `text` to be typed into herdr's focused pane, or copied if that
    /// fails. Returns immediately.
    pub fn send_to_herdr(&self, text: String, socket: PathBuf) {
        let _ = self.tx.send(Job {
            text,
            herdr: Some(socket),
        });
    }
}
