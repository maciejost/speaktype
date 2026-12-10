//! The dictation state machine: hotkey, record, transcribe, then send to herdr or copy.
//!
//! All events go through one controller thread, so the session state has a
//! single owner and events are handled in the order they were sent, including
//! progress from transcription workers. This also keeps shortcut registration
//! out of the global shortcut plugin's event handler, which holds a lock while
//! it runs.
//!
//! What user input does is decided by [`decide`], a pure function, so it can be
//! tested without a microphone or windows.

use std::{
    collections::VecDeque,
    mem,
    panic::{self, AssertUnwindSafe},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{
    AppState, LockExt,
    audio::{Captured, Recording},
    delivery::{Delivered, Delivery},
    herdr,
    history::now_ms,
    inbox::Reply,
    kitchen::{self, Command, Kitchen},
    pill::{self, PillState},
    pipeline, platform,
    settings::RecordingMode,
    vad::{Heard, Vad},
};

const CANCEL_KEY: &str = "Escape";

const TRANSCRIBING: &str = "Transkriberer…";
const STOPPING: &str = "Stopper transkribering…";
const COPIED: &str = "Kopiert – trykk ⌘V for å lime inn";
const SENDING_TO_HERDR: &str = "Sender til herdr…";
const SENT_TO_HERDR: &str = "Sendt til herdr";
const SENDING_TO_CLAUDE: &str = "Sender til Claude…";
const SENT_TO_CLAUDE: &str = "Sendt til Claude";
const NO_HERDR: &str = "Fant ikke herdr. Teksten er kopiert.";
const NOT_SENT: &str = "Fikk ikke sendt til Claude. Teksten er kopiert.";
const NOTHING_TO_REPEAT: &str = "Det er ingenting å gjenta.";

/// How long status messages stay in the pill.
const ERROR_MESSAGE: Duration = Duration::from_millis(2000);
const NO_SPEECH_MESSAGE: Duration = Duration::from_millis(1500);
const STOPPING_MESSAGE: Duration = Duration::from_millis(800);
const COPIED_MESSAGE: Duration = Duration::from_millis(2500);
const SENT_MESSAGE: Duration = Duration::from_millis(1200);
/// Longer than herdr gets to answer, so the result usually replaces it.
const SENDING_MESSAGE: Duration = Duration::from_millis(3000);

/// What the menu bar icon shows.
#[derive(Debug, Clone, Copy)]
pub enum DictationState {
    Idle,
    Recording,
    Transcribing,
}

pub enum Event {
    HotkeyDown,
    HotkeyUp,
    /// Start or stop from the UI or tray, regardless of recording mode.
    Toggle,
    Escape,
    /// A transcription worker started or finished waiting for the model.
    Warming {
        session: u64,
        warming: bool,
    },
    Transcribed {
        session: u64,
        outcome: Outcome,
    },
    MessageExpired {
        generation: u64,
    },
    /// Settings changed: the pill may need to appear, hide or move.
    RefreshPill,
    /// A transcript reached herdr or the clipboard, or a herdr job finished.
    Delivered(Delivered),
    /// Claude Code replied, through the hook's inbox.
    Reply(Reply),
    /// Kitchen mode heard the end of speech, or no speech, in a recording
    /// or the wake word listener.
    Heard {
        recording: u64,
        heard: Heard,
    },
    /// The wake word listener's utterance was transcribed.
    Listened {
        outcome: Outcome,
        duration_secs: f64,
    },
    /// A reading aloud ended.
    SpeechDone,
}

type Outcome = Result<String, pipeline::Error>;

/// Input from the user, as opposed to progress from the app itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Input {
    HotkeyDown,
    HotkeyUp,
    Toggle,
    Escape,
}

/// The part of [`Phase`] that decides what input does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Activity {
    /// Idle, or showing a status message.
    Idle,
    Recording,
    Transcribing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Nothing,
    Start,
    /// Stops recording and transcribes. `cancelled` keeps the result from being delivered.
    Stop {
        cancelled: bool,
    },
    /// Leaves the running transcription to finish in the background.
    CancelTranscription,
}

/// Decides what `input` does. `hotkey_down` tracks whether the hotkey is held,
/// so key repeat is ignored.
fn decide(input: Input, activity: Activity, mode: RecordingMode, hotkey_down: &mut bool) -> Action {
    let recording = activity == Activity::Recording;
    match input {
        Input::HotkeyDown => {
            if mem::replace(hotkey_down, true) {
                return Action::Nothing;
            }
            match activity {
                Activity::Idle => Action::Start,
                Activity::Recording if mode == RecordingMode::Toggle => {
                    Action::Stop { cancelled: false }
                }
                _ => Action::Nothing,
            }
        }
        Input::HotkeyUp => {
            let was_down = mem::replace(hotkey_down, false);
            if was_down && recording && mode == RecordingMode::Hold {
                Action::Stop { cancelled: false }
            } else {
                Action::Nothing
            }
        }
        Input::Toggle => match activity {
            Activity::Idle => Action::Start,
            Activity::Recording => Action::Stop { cancelled: false },
            Activity::Transcribing => Action::Nothing,
        },
        Input::Escape => match activity {
            // Still transcribed and saved to history, but not delivered.
            Activity::Recording => Action::Stop { cancelled: true },
            // The transcription finishes in the background and lands in history.
            Activity::Transcribing => Action::CancelTranscription,
            Activity::Idle => Action::Nothing,
        },
    }
}

enum Phase {
    Idle,
    Recording(Recording, u64),
    Transcribing {
        session: u64,
        /// Escape was pressed while recording.
        cancelled: bool,
    },
    /// A short status message before returning to idle.
    Message {
        generation: u64,
    },
}

impl Phase {
    fn activity(&self) -> Activity {
        match self {
            Phase::Idle | Phase::Message { .. } => Activity::Idle,
            Phase::Recording(..) => Activity::Recording,
            Phase::Transcribing { .. } => Activity::Transcribing,
        }
    }
}

#[derive(Clone)]
pub struct Controller {
    tx: Sender<Event>,
    /// The hotkey registered right now. Held while registering, so changes don't interleave.
    registered: Arc<Mutex<Option<String>>>,
    /// The extra hotkey, if one is registered.
    extra: Arc<Mutex<Option<String>>>,
}

impl Controller {
    pub fn spawn(app: AppHandle) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let controller = Self {
            tx,
            registered: Arc::new(Mutex::new(None)),
            extra: Arc::new(Mutex::new(None)),
        };
        let mut session = Session {
            app,
            controller: controller.clone(),
            delivery: Delivery::spawn({
                let controller = controller.clone();
                move |delivered| controller.send(Event::Delivered(delivered))
            }),
            phase: Phase::Idle,
            hotkey_down: false,
            owns_cancel_key: false,
            next_id: 0,
            kitchen: Kitchen::default(),
            listening: None,
            checking: false,
            to_read: VecDeque::new(),
        };
        thread::Builder::new()
            .name("dictation".into())
            .spawn(move || {
                for event in rx {
                    // A bug in one event shouldn't end dictation for the rest of the run.
                    let handled = panic::catch_unwind(AssertUnwindSafe(|| {
                        session.handle(event);
                        session.read_next();
                        session.refresh_listening();
                    }));
                    if handled.is_err() {
                        eprintln!("[dictation] event handler panicked");
                    }
                }
            })?;
        Ok(controller)
    }

    pub fn send(&self, event: Event) {
        let _ = self.tx.send(event);
    }

    /// Registers the user's hotkey in place of whatever is registered now.
    ///
    /// Waits on the main thread, and must not be called from a shortcut
    /// handler: the plugin holds its lock while handlers run.
    pub fn register_hotkey(&self, app: &AppHandle, hotkey: &str) -> Result<(), String> {
        let mut registered = self.registered.lock_unpoisoned();
        if let Some(previous) = registered.take() {
            let _ = app.global_shortcut().unregister(previous.as_str());
        }
        self.listen_for_shortcut(app, hotkey)?;
        *registered = Some(hotkey.to_string());
        Ok(())
    }

    /// Registers a second, regular shortcut that works like the hotkey, in
    /// place of the previous one. An empty `hotkey` turns it off.
    pub fn register_extra_hotkey(&self, app: &AppHandle, hotkey: &str) -> Result<(), String> {
        let mut registered = self.extra.lock_unpoisoned();
        if let Some(previous) = registered.take() {
            let _ = app.global_shortcut().unregister(previous.as_str());
        }
        if hotkey.is_empty() {
            return Ok(());
        }
        if self.registered.lock_unpoisoned().as_deref() == Some(hotkey) {
            return Err(format!("{hotkey} er allerede hurtigtasten"));
        }
        self.listen_for_shortcut(app, hotkey)?;
        *registered = Some(hotkey.to_string());
        Ok(())
    }

    fn listen_for_shortcut(&self, app: &AppHandle, hotkey: &str) -> Result<(), String> {
        let controller = self.clone();
        app.global_shortcut()
            .on_shortcut(hotkey, move |_, _, event| {
                controller.send(match event.state {
                    ShortcutState::Pressed => Event::HotkeyDown,
                    ShortcutState::Released => Event::HotkeyUp,
                });
            })
            .map_err(|e| format!("Kunne ikke registrere {hotkey}: {e}"))
    }
}

struct Session {
    app: AppHandle,
    controller: Controller,
    delivery: Delivery,
    phase: Phase,
    hotkey_down: bool,
    /// Whether this session registered Escape, as opposed to the user's hotkey being Escape.
    owns_cancel_key: bool,
    next_id: u64,
    kitchen: Kitchen,
    /// The wake word listener's open microphone, and its id.
    listening: Option<(Recording, u64)>,
    /// The listener's last utterance is being transcribed.
    checking: bool,
    /// Replies waiting to be read aloud, after the dictation or reading in progress.
    to_read: VecDeque<String>,
}

impl Session {
    fn state(&self) -> tauri::State<'_, AppState> {
        self.app.state::<AppState>()
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::HotkeyDown => self.input(Input::HotkeyDown),
            Event::HotkeyUp => self.input(Input::HotkeyUp),
            Event::Toggle => self.input(Input::Toggle),
            Event::Escape => self.input(Input::Escape),
            Event::Warming { session, warming } => self.warming(session, warming),
            Event::Transcribed { session, outcome } => self.transcribed(session, outcome),
            Event::MessageExpired { generation } => {
                if matches!(self.phase, Phase::Message { generation: g } if g == generation) {
                    self.go_idle();
                }
            }
            Event::Delivered(delivered) => self.delivered(delivered),
            Event::Heard { recording, heard } => {
                if matches!(&self.listening, Some((_, id)) if *id == recording) {
                    if heard == Heard::SpeechEnded {
                        self.check_utterance();
                    }
                } else if matches!(self.phase, Phase::Recording(_, id) if id == recording) {
                    match heard {
                        Heard::SpeechEnded => self.stop(false),
                        // Dropping the recording discards it.
                        Heard::NoSpeech => self.go_idle(),
                        Heard::Listening | Heard::SpeechStarted => {}
                    }
                }
            }
            Event::Listened {
                outcome,
                duration_secs,
            } => self.listened(outcome, duration_secs),
            Event::SpeechDone => {}
            Event::Reply(reply) => {
                if self.state().settings().kitchen_mode
                    && let Some(text) = self.kitchen.reply(&reply)
                {
                    self.to_read.push_back(text);
                }
            }
            Event::RefreshPill => {
                if matches!(self.phase, Phase::Idle) {
                    pill::place(&self.app);
                    self.go_idle();
                }
            }
        }
    }

    fn input(&mut self, input: Input) {
        // Pressing the hotkey cuts a reading short, and starts the next dictation.
        if matches!(input, Input::HotkeyDown | Input::Toggle) && self.state().speaker.is_speaking()
        {
            self.state().speaker.stop();
        }
        let settings = self.state().settings();
        // One press starts a kitchen dictation, and silence ends it.
        let mode = if settings.kitchen_mode {
            RecordingMode::Toggle
        } else {
            settings.recording_mode
        };
        match decide(input, self.phase.activity(), mode, &mut self.hotkey_down) {
            Action::Nothing => {}
            Action::Start => self.start(),
            Action::Stop { cancelled } => self.stop(cancelled),
            Action::CancelTranscription => self.flash(STOPPING, STOPPING_MESSAGE),
        }
    }

    fn start(&mut self) {
        // The listener lets go of the microphone first.
        self.listening = None;
        let settings = self.state().settings();
        if !self.state().model_path.is_file() {
            return self.flash("Talemodellen mangler", ERROR_MESSAGE);
        }

        self.next_id += 1;
        let id = self.next_id;
        let app = self.app.clone();
        let controller = self.controller.clone();
        // Kitchen mode stops by itself once you've finished speaking.
        let vad = settings
            .kitchen_mode
            .then(|| Mutex::new((Vad::new(true), Instant::now())));
        let recording = Recording::start(&settings.input_device, move |level| {
            let _ = app.emit_to(pill::LABEL, "pill-level", level);
            if let Some(vad) = &vad {
                let mut vad = vad.lock_unpoisoned();
                let (vad, last) = &mut *vad;
                let ms = last.elapsed().as_millis() as u32;
                *last = Instant::now();
                let heard = vad.push(level, ms);
                if matches!(heard, Heard::SpeechEnded | Heard::NoSpeech) {
                    controller.send(Event::Heard {
                        recording: id,
                        heard,
                    });
                }
            }
        });
        match recording {
            Ok(recording) => {
                let started_at_ms = now_ms();
                self.phase = Phase::Recording(recording, id);
                self.set_cancel_key(true);
                self.show(PillState::Recording { started_at_ms });
                self.broadcast(DictationState::Recording);
                // Load the model while the user speaks, so it's ready on release.
                self.state().warm_up(&self.app);
            }
            Err(e) => {
                eprintln!("[dictation] {e}");
                self.flash("Mikrofonen er utilgjengelig", ERROR_MESSAGE);
            }
        }
    }

    fn stop(&mut self, cancelled: bool) {
        let Phase::Recording(recording, _) = mem::replace(&mut self.phase, Phase::Idle) else {
            return;
        };
        let captured = match recording.finish() {
            Ok(captured) => captured,
            Err(e) => {
                eprintln!("[dictation] {e}");
                return self.flash("Opptaket feilet", ERROR_MESSAGE);
            }
        };

        self.next_id += 1;
        let session = self.next_id;
        self.phase = Phase::Transcribing { session, cancelled };
        let message = if cancelled { STOPPING } else { TRANSCRIBING };
        self.show(PillState::Processing {
            message: message.into(),
        });
        self.broadcast(DictationState::Transcribing);

        let app = self.app.clone();
        let controller = self.controller.clone();
        let worker = thread::Builder::new()
            .name("transcription".into())
            .spawn(move || {
                let outcome = transcribe(&app, &controller, session, &captured);
                controller.send(Event::Transcribed { session, outcome });
            });
        if let Err(e) = worker {
            let error = pipeline::Error::Transcribe(format!("Couldn't start transcription: {e}"));
            self.transcribed(session, Err(error));
        }
    }

    fn warming(&mut self, session: u64, warming: bool) {
        // After Escape or a newer dictation the pill has moved on.
        let current = matches!(
            self.phase,
            Phase::Transcribing { session: s, cancelled: false, .. } if s == session
        );
        if !current {
            return;
        }
        self.show(if warming {
            PillState::Warming
        } else {
            PillState::Processing {
                message: TRANSCRIBING.into(),
            }
        });
    }

    fn transcribed(&mut self, session: u64, outcome: Outcome) {
        let Phase::Transcribing {
            session: current,
            cancelled,
        } = self.phase
        else {
            return;
        };
        if current != session {
            return;
        }

        match outcome {
            Ok(_) if cancelled => self.go_idle(),
            Ok(text) => self.deliver(text),
            Err(e) => {
                if let Some(detail) = e.detail() {
                    eprintln!("[dictation] {detail}");
                }
                let duration = match e {
                    pipeline::Error::NoSpeech => NO_SPEECH_MESSAGE,
                    _ => ERROR_MESSAGE,
                };
                self.flash(e.message(), duration);
            }
        }
    }

    /// Sends a transcript to herdr when a terminal is in front and herdr is
    /// running, and otherwise copies it.
    fn deliver(&mut self, text: String) {
        if self.state().settings().kitchen_mode {
            return self.submit(text);
        }
        if let Some(socket) = self.herdr_socket() {
            self.flash(SENDING_TO_HERDR, SENDING_MESSAGE);
            self.delivery.send_to_herdr(text, socket);
        } else {
            self.flash(COPIED, COPIED_MESSAGE);
            self.delivery.copy(text);
        }
    }

    /// Kitchen mode: runs `text` as a command, or submits it to the current
    /// agent, or herdr's focused pane.
    fn submit(&mut self, text: String) {
        let command = kitchen::command(&text, self.kitchen.permission.is_some());
        if let Some(command) = command {
            return self.run(command);
        }
        let Some(socket) = self.any_herdr_socket() else {
            self.delivery.copy(text);
            self.flash(NO_HERDR, ERROR_MESSAGE);
            return self.speak(NO_HERDR);
        };
        self.flash(SENDING_TO_CLAUDE, SENDING_MESSAGE);
        self.delivery
            .submit(text, socket, self.kitchen.current.clone());
    }

    fn run(&mut self, command: Command) {
        self.go_idle();
        self.state().speaker.stop();
        let answers_permission =
            matches!(command, Command::Allow | Command::Deny | Command::Choose(_));
        let keys: &'static [&'static str] = match command {
            Command::Stop => return self.to_read.clear(),
            Command::Repeat => {
                let text = self.kitchen.last_spoken.clone();
                return self.speak(text.as_deref().unwrap_or(NOTHING_TO_REPEAT));
            }
            Command::SwitchTo(name) => {
                let Some(socket) = self.any_herdr_socket() else {
                    return self.speak(NO_HERDR);
                };
                self.kitchen.switching_to = Some(name.clone());
                return self.delivery.find_agent(socket, name);
            }
            Command::Interrupt => &["esc"],
            Command::Allow => &["enter"],
            Command::Deny => &["esc"],
            Command::Choose(1) => &["1"],
            Command::Choose(2) => &["2"],
            Command::Choose(_) => &["3"],
        };
        let Some(socket) = self.any_herdr_socket() else {
            return self.speak(NO_HERDR);
        };
        let permission = if answers_permission {
            self.kitchen.permission.take()
        } else {
            None
        };
        let pane = permission.or_else(|| self.kitchen.current.clone());
        self.delivery.press(socket, pane, keys);
    }

    fn any_herdr_socket(&self) -> Option<PathBuf> {
        herdr::find_socket(&self.app.path().home_dir().ok()?)
    }

    fn speak(&mut self, text: &str) {
        // The listener would hear the reading, so it pauses until it's done.
        self.listening = None;
        let voice = self.state().settings().voice;
        let controller = self.controller.clone();
        self.state()
            .speaker
            .speak(text, &voice, move || controller.send(Event::SpeechDone));
    }

    /// Reads the next waiting reply, unless something is being dictated or read.
    fn read_next(&mut self) {
        if !self.state().settings().kitchen_mode {
            return self.to_read.clear();
        }
        let idle = matches!(self.phase, Phase::Idle | Phase::Message { .. });
        if !idle || self.checking || self.state().speaker.is_speaking() {
            return;
        }
        if let Some(text) = self.to_read.pop_front() {
            self.speak(&text);
        }
    }

    /// Keeps the wake word listener running while it's wanted: kitchen mode
    /// with the wake word on, nothing being dictated, checked or read aloud.
    fn refresh_listening(&mut self) {
        let settings = self.state().settings();
        let wanted = settings.kitchen_mode
            && settings.wake_word
            && matches!(self.phase, Phase::Idle | Phase::Message { .. })
            && !self.checking
            && !self.state().speaker.is_speaking();
        if !wanted {
            self.listening = None;
            return;
        }
        if self.listening.is_some() {
            return;
        }
        self.next_id += 1;
        let id = self.next_id;
        let controller = self.controller.clone();
        let vad = Mutex::new((Vad::new(false), Instant::now()));
        let recording = Recording::start(&settings.input_device, move |level| {
            let mut vad = vad.lock_unpoisoned();
            let (vad, last) = &mut *vad;
            let ms = last.elapsed().as_millis() as u32;
            *last = Instant::now();
            if vad.push(level, ms) == Heard::SpeechEnded {
                vad.next_utterance();
                controller.send(Event::Heard {
                    recording: id,
                    heard: Heard::SpeechEnded,
                });
            }
        });
        match recording {
            Ok(recording) => self.listening = Some((recording, id)),
            Err(e) => eprintln!("[kitchen] couldn't listen: {e}"),
        }
    }

    /// Transcribes what the listener heard, without saving it, to look for the wake word.
    fn check_utterance(&mut self) {
        let Some((recording, _)) = self.listening.take() else {
            return;
        };
        let captured = match recording.finish() {
            Ok(captured) => captured,
            Err(e) => return eprintln!("[kitchen] {e}"),
        };
        self.checking = true;
        let app = self.app.clone();
        let controller = self.controller.clone();
        let worker = thread::Builder::new()
            .name("wake-word".into())
            .spawn(move || {
                let outcome = panic::catch_unwind(AssertUnwindSafe(|| {
                    pipeline::transcribe(&app, &captured.samples, |_| {})
                }))
                .unwrap_or_else(|_| Err(pipeline::Error::Transcribe("The engine crashed".into())));
                controller.send(Event::Listened {
                    outcome,
                    duration_secs: captured.duration_secs,
                });
            });
        if let Err(e) = worker {
            eprintln!("[kitchen] {e}");
            self.checking = false;
        }
    }

    /// Acts on an utterance that starts with the wake word, and ignores the rest.
    fn listened(&mut self, outcome: Outcome, duration_secs: f64) {
        self.checking = false;
        let Some(rest) = outcome.ok().as_deref().and_then(kitchen::after_wake_word) else {
            return;
        };
        // A newer dictation has started; the user is already talking to it.
        if !matches!(self.phase, Phase::Idle | Phase::Message { .. }) {
            return;
        }
        if rest.is_empty() {
            // Just "Claude": listen for the prompt like a press of the hotkey.
            return self.start();
        }
        pipeline::save(&self.app, rest.clone(), duration_secs);
        self.deliver(rest);
    }

    fn herdr_socket(&self) -> Option<PathBuf> {
        if !self.state().settings().send_to_herdr || !platform::terminal_app_in_front() {
            return None;
        }
        herdr::find_socket(&self.app.path().home_dir().ok()?)
    }

    fn delivered(&mut self, delivered: Delivered) {
        match &delivered {
            Delivered::Submitted { pane_id } => self.kitchen.submitted(pane_id.clone()),
            Delivered::Found { pane_id } => {
                let name = self.kitchen.switching_to.take().unwrap_or_default();
                match pane_id {
                    Some(pane_id) => {
                        self.kitchen.submitted(pane_id.clone());
                        self.speak(&format!("Byttet til {name}."));
                    }
                    None => self.speak(&format!("Fant ingen agent som heter {name}.")),
                }
            }
            Delivered::Failed { error } if self.state().settings().kitchen_mode => {
                eprintln!("[kitchen] {error}");
                self.speak(NOT_SENT);
            }
            _ => {}
        }

        let showing_message = matches!(self.phase, Phase::Message { .. });
        // A newer dictation has the pill.
        if !showing_message && !matches!(self.phase, Phase::Idle) {
            return;
        }
        match delivered {
            Delivered::Herdr if showing_message => self.flash(SENT_TO_HERDR, SENT_MESSAGE),
            Delivered::Submitted { .. } if showing_message => {
                self.flash(SENT_TO_CLAUDE, SENT_MESSAGE);
            }
            // The user needs to know to paste, even after "Sending" timed out.
            Delivered::Copied => self.flash(COPIED, COPIED_MESSAGE),
            Delivered::Failed { .. } => self.flash(NOT_SENT, ERROR_MESSAGE),
            Delivered::Herdr
            | Delivered::Submitted { .. }
            | Delivered::Pressed
            | Delivered::Found { .. } => {}
        }
    }

    /// Shows a status message in the pill, then returns to idle.
    fn flash(&mut self, message: &str, duration: Duration) {
        self.next_id += 1;
        let generation = self.next_id;
        self.phase = Phase::Message { generation };
        self.set_cancel_key(false);
        self.show(PillState::Processing {
            message: message.into(),
        });
        self.broadcast(DictationState::Idle);
        let controller = self.controller.clone();
        let timer = thread::Builder::new()
            .name("pill-message".into())
            .spawn(move || {
                thread::sleep(duration);
                controller.send(Event::MessageExpired { generation });
            });
        if let Err(e) = timer {
            eprintln!("[dictation] {e}");
            self.go_idle();
        }
    }

    /// Returns to idle. Dropping a recording stops the microphone and discards its audio.
    fn go_idle(&mut self) {
        self.phase = Phase::Idle;
        self.set_cancel_key(false);
        self.show(PillState::Idle);
        self.broadcast(DictationState::Idle);
    }

    fn show(&self, state: PillState) {
        let settings = self.state().settings();
        // Kitchen mode keeps the pill up, so it's plain to see that it's on.
        let always_show = settings.always_show_pill || settings.kitchen_mode;
        pill::update(&self.app, state, always_show);
        // The pill takes clicks only while recording, so its controls work.
        pill::set_interactive(&self.app, matches!(self.phase, Phase::Recording(..)));
    }

    fn broadcast(&self, state: DictationState) {
        crate::tray::show_state(&self.app, state);
    }

    /// Escape is only claimed while a dictation is active, so other apps keep it otherwise.
    fn set_cancel_key(&mut self, active: bool) {
        if active == self.owns_cancel_key {
            return;
        }
        let shortcuts = self.app.global_shortcut();
        if !active {
            let _ = shortcuts.unregister(CANCEL_KEY);
            self.owns_cancel_key = false;
            return;
        }
        // Escape is the user's hotkey, which must stay registered.
        if shortcuts.is_registered(CANCEL_KEY) {
            return;
        }
        let controller = self.controller.clone();
        let result = shortcuts.on_shortcut(CANCEL_KEY, move |_, _, event| {
            if event.state == ShortcutState::Pressed {
                controller.send(Event::Escape);
            }
        });
        match result {
            Ok(()) => self.owns_cancel_key = true,
            Err(e) => eprintln!("[dictation] couldn't register Escape: {e}"),
        }
    }
}

/// Runs on a worker thread. Warming changes go through the controller, which
/// drops them once the session has moved on.
fn transcribe(
    app: &AppHandle,
    controller: &Controller,
    session: u64,
    captured: &Captured,
) -> Outcome {
    let on_warming = |warming| controller.send(Event::Warming { session, warming });
    // Without an outcome the session would stay transcribing until Escape.
    panic::catch_unwind(AssertUnwindSafe(|| {
        pipeline::run(app, &captured.samples, captured.duration_secs, on_warming)
    }))
    .unwrap_or_else(|_| Err(pipeline::Error::Transcribe("The engine crashed".into())))
    .map(|item| item.transcript)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `inputs` from `activity`, returning each action.
    fn run(activity: Activity, mode: RecordingMode, inputs: &[Input]) -> Vec<Action> {
        let mut hotkey_down = false;
        inputs
            .iter()
            .map(|&input| decide(input, activity, mode, &mut hotkey_down))
            .collect()
    }

    #[test]
    fn hold_mode_records_while_the_hotkey_is_held() {
        let mut down = false;
        let mode = RecordingMode::Hold;
        assert_eq!(
            decide(Input::HotkeyDown, Activity::Idle, mode, &mut down),
            Action::Start
        );
        let recording = Activity::Recording;
        // Key repeat while held does nothing.
        assert_eq!(
            decide(Input::HotkeyDown, recording, mode, &mut down),
            Action::Nothing
        );
        assert_eq!(
            decide(Input::HotkeyUp, recording, mode, &mut down),
            Action::Stop { cancelled: false }
        );
        assert!(!down);
    }

    #[test]
    fn toggle_mode_stops_on_the_next_press() {
        let mode = RecordingMode::Toggle;
        let recording = Activity::Recording;
        assert_eq!(
            run(recording, mode, &[Input::HotkeyDown, Input::HotkeyUp]),
            [Action::Stop { cancelled: false }, Action::Nothing]
        );
        assert_eq!(
            run(Activity::Idle, mode, &[Input::HotkeyDown, Input::HotkeyUp])[1],
            Action::Nothing
        );
    }

    #[test]
    fn a_release_without_a_press_is_ignored() {
        let recording = Activity::Recording;
        assert_eq!(
            run(recording, RecordingMode::Hold, &[Input::HotkeyUp]),
            [Action::Nothing]
        );
    }

    #[test]
    fn the_hotkey_does_nothing_while_transcribing() {
        for mode in [RecordingMode::Hold, RecordingMode::Toggle] {
            assert_eq!(
                run(
                    Activity::Transcribing,
                    mode,
                    &[Input::HotkeyDown, Input::HotkeyUp]
                ),
                [Action::Nothing, Action::Nothing]
            );
        }
    }

    #[test]
    fn toggle_starts_stops_and_waits_for_transcription() {
        let mode = RecordingMode::Hold;
        assert_eq!(run(Activity::Idle, mode, &[Input::Toggle]), [Action::Start]);
        assert_eq!(
            run(Activity::Recording, mode, &[Input::Toggle]),
            [Action::Stop { cancelled: false }]
        );
        assert_eq!(
            run(Activity::Transcribing, mode, &[Input::Toggle]),
            [Action::Nothing]
        );
    }

    #[test]
    fn escape_cancels_whatever_is_running() {
        let mode = RecordingMode::Hold;
        assert_eq!(
            run(Activity::Recording, mode, &[Input::Escape]),
            [Action::Stop { cancelled: true }]
        );
        assert_eq!(
            run(Activity::Transcribing, mode, &[Input::Escape]),
            [Action::CancelTranscription]
        );
        assert_eq!(
            run(Activity::Idle, mode, &[Input::Escape]),
            [Action::Nothing]
        );
    }
}
