//! Whisper through whisper.cpp.

use std::{borrow::Cow, path::Path};

use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
};

use crate::audio::WHISPER_SAMPLE_RATE;

/// whisper.cpp skips input shorter than one second, so short clips are padded
/// with silence up to this length.
const MIN_SAMPLES: usize = WHISPER_SAMPLE_RATE as usize * 5 / 4;

pub struct Whisper {
    // Kept alive for the state, which borrows the model weights.
    _context: WhisperContext,
    /// Created once per model. With CoreML, creating a state loads the Neural
    /// Engine model, which is far too slow to repeat for every dictation.
    state: WhisperState,
}

impl Whisper {
    pub fn load(path: &Path) -> Result<Self, String> {
        let context = WhisperContext::new_with_params(path, WhisperContextParameters::default())
            .map_err(|e| format!("Couldn't load model: {e}"))?;
        let state = context
            .create_state()
            .map_err(|e| format!("Couldn't prepare model: {e}"))?;
        Ok(Self {
            _context: context,
            state,
        })
    }

    /// `language` is "no", "en" or "auto", which picks between those two.
    /// `prompt` primes the vocabulary, e.g. with technical terms.
    pub fn transcribe(
        &mut self,
        samples: &[f32],
        language: &str,
        prompt: &str,
    ) -> Result<String, String> {
        let audio = if samples.len() < MIN_SAMPLES {
            let mut padded = samples.to_vec();
            padded.resize(MIN_SAMPLES, 0.0);
            Cow::Owned(padded)
        } else {
            Cow::Borrowed(samples)
        };
        let language = match language {
            "no" | "en" => language,
            _ => self.detect_norwegian_or_english(&audio)?,
        };

        // Greedy decoding at temperature 0 with whisper.cpp's usual temperature
        // fallback, matching WhisperKit's defaults.
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(Some(language));
        params.set_initial_prompt(prompt);
        params.set_n_threads(thread_count());
        params.set_no_context(true);
        // Coughs, music and the like aren't words to write down.
        params.set_suppress_nst(true);
        params.set_no_timestamps(true);
        params.set_print_special(false);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        self.state.full(params, &audio).map_err(|e| e.to_string())?;

        Ok(self
            .state
            .as_iter()
            .filter_map(|segment| segment.to_str_lossy().ok().map(Cow::into_owned))
            .collect::<Vec<_>>()
            .join(" "))
    }
}

impl Whisper {
    /// Whisper's own detection can pick any of its 99 languages, and often
    /// hears Norwegian as Danish or Nynorsk. This compares only the two
    /// BM Speak supports, counting its close neighbours as Norwegian.
    fn detect_norwegian_or_english(&mut self, audio: &[f32]) -> Result<&'static str, String> {
        let threads = thread_count() as usize;
        self.state
            .pcm_to_mel(audio, threads)
            .map_err(|e| e.to_string())?;
        let (_, probabilities) = self
            .state
            .lang_detect(0, threads)
            .map_err(|e| e.to_string())?;
        let p = |code| {
            whisper_rs::get_lang_id(code)
                .and_then(|id| probabilities.get(id as usize).copied())
                .unwrap_or(0.0)
        };
        Ok(pick_language(p("en"), p("no") + p("nn") + p("da")))
    }
}

fn pick_language(english: f32, norwegian: f32) -> &'static str {
    if english > norwegian { "en" } else { "no" }
}

/// whisper.cpp gains little past 8 threads, and more would starve the rest of the system.
fn thread_count() -> i32 {
    std::thread::available_parallelism()
        .map(|n| n.get().min(8) as i32)
        .unwrap_or(4)
}

/// Routes whisper.cpp's verbose logging away from stderr.
pub fn silence_logs() {
    whisper_rs::install_logging_hooks();
}

#[cfg(test)]
mod tests {
    use super::pick_language;

    #[test]
    fn ties_go_to_norwegian() {
        assert_eq!(pick_language(0.6, 0.3), "en");
        assert_eq!(pick_language(0.2, 0.5), "no");
        assert_eq!(pick_language(0.0, 0.0), "no");
    }
}
