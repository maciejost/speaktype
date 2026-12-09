//! Hands transcripts to the user: typed into herdr's focused pane when it's
//! wanted and herdr answers, or else copied to the clipboard for ⌘V. Neither
//! needs a permission. In kitchen mode it also submits prompts to an agent,
//! presses keys and looks agents up, so herdr's socket never blocks dictation.
//!
//! One thread owns the clipboard for the app's lifetime.

use std::{
    path::PathBuf,
    sync::mpsc::{self, Sender},
    thread,
};

use arboard::Clipboard;

use crate::herdr;

enum Job {
    Copy {
        text: String,
    },
    /// Type into herdr's focused pane, or copy if that fails.
    Type {
        text: String,
        socket: PathBuf,
    },
    /// Submit a prompt to `pane_id`, or the focused pane. Copies the text if that fails.
    Submit {
        text: String,
        socket: PathBuf,
        pane_id: Option<String>,
    },
    /// Press keys in `pane_id`, or the focused pane.
    Press {
        socket: PathBuf,
        pane_id: Option<String>,
        keys: &'static [&'static str],
    },
    FindAgent {
        socket: PathBuf,
        spoken: String,
    },
}

/// What became of a job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivered {
    /// Typed into herdr's focused pane.
    Herdr,
    Copied,
    /// Submitted as a prompt to the agent in this pane.
    Submitted {
        pane_id: String,
    },
    Pressed,
    /// The pane of the agent the user asked for, if one matched.
    Found {
        pane_id: Option<String>,
    },
    /// herdr couldn't do what was asked. A prompt is copied instead.
    Failed {
        error: String,
    },
}

/// Handle to the delivery thread. Cloning it is cheap; the thread exits once
/// every handle is gone.
#[derive(Clone)]
pub struct Delivery {
    tx: Sender<Job>,
}

impl Delivery {
    /// `on_delivered` hears what became of each job. It runs on the delivery
    /// thread, and isn't called when the clipboard is unavailable.
    pub fn spawn(on_delivered: impl Fn(Delivered) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned = thread::Builder::new()
            .name("delivery".into())
            .spawn(move || {
                // Created on first use and retried if that fails.
                let mut clipboard = None;
                let mut copy = |text: String| -> Option<Delivered> {
                    if clipboard.is_none() {
                        clipboard = Clipboard::new()
                            .map_err(|e| eprintln!("[clipboard] unavailable: {e}"))
                            .ok();
                    }
                    match clipboard.as_mut()?.set_text(text) {
                        Ok(()) => Some(Delivered::Copied),
                        Err(e) => {
                            eprintln!("[clipboard] couldn't copy: {e}");
                            None
                        }
                    }
                };
                for job in rx {
                    let delivered = match job {
                        Job::Copy { text } => copy(text),
                        Job::Type { text, socket } => match herdr::send(&socket, &text) {
                            Ok(_) => Some(Delivered::Herdr),
                            Err(e) => {
                                eprintln!("[herdr] {e}, copying instead");
                                copy(text)
                            }
                        },
                        Job::Submit {
                            text,
                            socket,
                            pane_id,
                        } => {
                            let submitted = pane_id
                                .map_or_else(|| herdr::focused_pane(&socket), Ok)
                                .and_then(|pane_id| {
                                    herdr::submit(&socket, &pane_id, &text).map(|()| pane_id)
                                });
                            match submitted {
                                Ok(pane_id) => Some(Delivered::Submitted { pane_id }),
                                Err(error) => {
                                    eprintln!("[herdr] {error}, copying instead");
                                    copy(text);
                                    Some(Delivered::Failed { error })
                                }
                            }
                        }
                        Job::Press {
                            socket,
                            pane_id,
                            keys,
                        } => {
                            let pressed = pane_id
                                .map_or_else(|| herdr::focused_pane(&socket), Ok)
                                .and_then(|pane_id| herdr::press(&socket, &pane_id, keys));
                            Some(match pressed {
                                Ok(()) => Delivered::Pressed,
                                Err(error) => Delivered::Failed { error },
                            })
                        }
                        Job::FindAgent { socket, spoken } => Some(match herdr::agents(&socket) {
                            Ok(agents) => Delivered::Found {
                                pane_id: herdr::find_agent(&agents, &spoken)
                                    .map(|agent| agent.pane_id.clone()),
                            },
                            Err(error) => Delivered::Failed { error },
                        }),
                    };
                    if let Some(delivered) = delivered {
                        on_delivered(delivered);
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

    /// Queues `text` to be copied to the clipboard. Returns immediately, as do the rest.
    pub fn copy(&self, text: String) {
        let _ = self.tx.send(Job::Copy { text });
    }

    /// Queues `text` to be typed into herdr's focused pane, or copied if that fails.
    pub fn send_to_herdr(&self, text: String, socket: PathBuf) {
        let _ = self.tx.send(Job::Type { text, socket });
    }

    /// Queues `text` to be submitted to the agent in `pane_id`, or in the focused pane.
    pub fn submit(&self, text: String, socket: PathBuf, pane_id: Option<String>) {
        let _ = self.tx.send(Job::Submit {
            text,
            socket,
            pane_id,
        });
    }

    /// Queues `keys` to be pressed in `pane_id`, or the focused pane.
    pub fn press(&self, socket: PathBuf, pane_id: Option<String>, keys: &'static [&'static str]) {
        let _ = self.tx.send(Job::Press {
            socket,
            pane_id,
            keys,
        });
    }

    /// Queues a lookup of the agent `spoken` names.
    pub fn find_agent(&self, socket: PathBuf, spoken: String) {
        let _ = self.tx.send(Job::FindAgent { socket, spoken });
    }
}
