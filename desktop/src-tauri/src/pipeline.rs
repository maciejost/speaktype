//! Audio in, cleaned-up text out.

use std::{fmt, sync::MutexGuard};

use tauri::{AppHandle, Emitter, Manager};

use crate::{
    AppState, LockExt, audio,
    engine::Engine,
    history::{self, HistoryItem},
    models, text,
};

#[derive(Debug)]
pub enum Error {
    NoModel,
    ModelLoad(String),
    Transcribe(String),
    NoSpeech,
}

impl Error {
    /// Short message for the pill and the UI.
    pub fn message(&self) -> &'static str {
        match self {
            Error::NoModel => "Talemodellen mangler",
            Error::ModelLoad(_) => "Kunne ikke laste modellen",
            Error::Transcribe(_) => "Transkriberingen feilet",
            Error::NoSpeech => "Hørte ingen tale",
        }
    }

    /// The underlying engine error, for logs and the Transcribe Audio screen.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Error::ModelLoad(e) | Error::Transcribe(e) => Some(e),
            Error::NoModel | Error::NoSpeech => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.detail() {
            Some(detail) => write!(f, "{}: {detail}", self.message()),
            None => f.write_str(self.message()),
        }
    }
}

impl std::error::Error for Error {}

/// Transcribes 16 kHz mono audio with the selected model, saves the recording
/// and the result to history, and returns the history item.
///
/// `on_warming` is called with `true` before the model starts loading and
/// `false` once it is done, whether or not loading succeeded.
pub fn run(
    app: &AppHandle,
    samples: &[f32],
    duration_secs: f64,
    on_warming: impl Fn(bool),
) -> Result<HistoryItem, Error> {
    let text = transcribe(app, samples, on_warming)?;
    Ok(save(app, text, duration_secs))
}

/// Transcribes 16 kHz mono audio with the selected model and cleans it up,
/// without saving it. `on_warming` is as for [`run`].
pub fn transcribe(
    app: &AppHandle,
    samples: &[f32],
    on_warming: impl Fn(bool),
) -> Result<String, Error> {
    let state = app.state::<AppState>();
    let settings = state.settings();
    if !state.model_path.is_file() {
        return Err(Error::NoModel);
    }
    // Whisper makes things up from silence, so silence never reaches it.
    if !audio::has_speech(samples) {
        return Err(Error::NoSpeech);
    }

    let mut engine = lock_engine(&state, &on_warming);
    if !engine.is_loaded() {
        on_warming(true);
        let loaded = state.load_model(&mut engine);
        on_warming(false);
        loaded.map_err(Error::ModelLoad)?;
    }
    let prompt = text::vocabulary_prompt(&settings.dictionary);
    let raw = engine
        .transcribe(samples, &settings.language, &prompt)
        .map_err(Error::Transcribe)?;
    drop(engine);

    let text = text::process(&raw, &settings.dictionary);
    if text.is_empty() || text::is_hallucination(&text) {
        return Err(Error::NoSpeech);
    }
    Ok(text)
}

/// Saves a transcript to history and returns the history item.
pub fn save(app: &AppHandle, text: String, duration_secs: f64) -> HistoryItem {
    let state = app.state::<AppState>();
    let added = state
        .history
        .lock_unpoisoned()
        .add(&text, duration_secs, models::NAME);
    let _ = app.emit("history-changed", ());

    // Saving is best effort: the text is still returned if the disk write failed.
    let item = match added {
        Ok(item) => item,
        Err(e) => {
            eprintln!("[history] couldn't save transcript: {e}");
            None
        }
    };
    item.unwrap_or_else(|| HistoryItem {
        id: String::new(),
        created_at: history::now_ms(),
        word_count: text.split_whitespace().count(),
        transcript: text,
        duration_secs,
        model: models::NAME.into(),
    })
}

/// If a warm-up holds the engine, the model is still loading, so report that while waiting.
fn lock_engine<'a>(state: &'a AppState, on_warming: &impl Fn(bool)) -> MutexGuard<'a, Engine> {
    if let Some(engine) = state.engine.try_lock_unpoisoned() {
        return engine;
    }
    on_warming(true);
    let engine = state.engine.lock_unpoisoned();
    on_warming(false);
    engine
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn errors_show_their_detail_when_they_have_one() {
        assert_eq!(Error::NoModel.to_string(), "Talemodellen mangler");
        assert_eq!(Error::NoSpeech.to_string(), "Hørte ingen tale");
        assert_eq!(
            Error::ModelLoad("file is corrupt".into()).to_string(),
            "Kunne ikke laste modellen: file is corrupt"
        );
        assert_eq!(
            Error::Transcribe("out of memory".into()).to_string(),
            "Transkriberingen feilet: out of memory"
        );
    }

    #[test]
    fn short_messages_leave_out_the_detail() {
        let error = Error::Transcribe("out of memory".into());
        assert_eq!(error.message(), "Transkriberingen feilet");
        assert_eq!(error.detail(), Some("out of memory"));
        assert_eq!(Error::NoSpeech.detail(), None);
    }
}
