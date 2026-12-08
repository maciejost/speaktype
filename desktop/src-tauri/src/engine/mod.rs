//! Whisper through whisper.cpp. It runs on Metal, and on the Neural Engine
//! for the encoder when the model's CoreML companion is downloaded.

mod whisper;

use std::path::Path;

pub use whisper::silence_logs;

use crate::models::ModelInfo;

/// At most one model in memory, with the id it was loaded as.
#[derive(Default)]
pub struct Engine {
    loaded: Option<(&'static str, whisper::Whisper)>,
}

impl Engine {
    pub fn loaded_model(&self) -> Option<&'static str> {
        self.loaded.as_ref().map(|(id, _)| *id)
    }

    /// Loads a model unless it is already the loaded one. The previous model is
    /// freed first so two large models are never in memory together.
    pub fn load(&mut self, model: &ModelInfo, path: &Path) -> Result<(), String> {
        if self.loaded_model() == Some(model.id) {
            return Ok(());
        }
        self.loaded = None;
        self.loaded = Some((model.id, whisper::Whisper::load(path)?));
        Ok(())
    }

    pub fn unload(&mut self) {
        self.loaded = None;
    }

    /// Transcribes 16 kHz mono audio. `language` is "no", "en" or "auto", and
    /// `prompt` primes the vocabulary.
    pub fn transcribe(
        &mut self,
        samples: &[f32],
        language: &str,
        prompt: &str,
    ) -> Result<String, String> {
        match &mut self.loaded {
            Some((_, model)) => model.transcribe(samples, language, prompt),
            None => Err("No model loaded".into()),
        }
    }
}
