//! Whisper through whisper.cpp, on Metal with the encoder on the Neural Engine.

mod whisper;

use std::path::Path;

pub use whisper::silence_logs;

/// The model, once it's in memory.
#[derive(Default)]
pub struct Engine {
    loaded: Option<whisper::Whisper>,
}

impl Engine {
    pub fn is_loaded(&self) -> bool {
        self.loaded.is_some()
    }

    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        if self.loaded.is_none() {
            self.loaded = Some(whisper::Whisper::load(path)?);
        }
        Ok(())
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
            Some(model) => model.transcribe(samples, language, prompt),
            None => Err("No model loaded".into()),
        }
    }
}
