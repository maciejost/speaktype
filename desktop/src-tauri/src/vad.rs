//! Voice activity from the microphone level: when speech starts, and when it
//! has ended. The noise floor adapts, so steady noise like running water
//! doesn't count as speech.

/// How far above the noise floor a level must be to count as speech.
const SPEECH_MARGIN: f32 = 0.15;
/// Speech must last this long to count, so a clatter doesn't.
const MIN_SPEECH_MS: u32 = 250;
/// Silence after speech that ends an utterance.
const END_SILENCE_MS: u32 = 1500;
/// Giving up when nothing is said.
const NO_SPEECH_MS: u32 = 8000;
/// The longest utterance, in case the noise never settles.
const MAX_MS: u32 = 60_000;
/// How fast the noise floor follows a rising level. It drops at once.
const NOISE_RISE: f32 = 0.01;
/// The highest starting noise floor, so speaking right away isn't taken for noise.
const MAX_FIRST_NOISE: f32 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    /// Nothing worth acting on yet.
    Listening,
    /// Speech started (reported once).
    SpeechStarted,
    /// Speech was followed by enough silence, or went on too long.
    SpeechEnded,
    /// Nobody spoke in time.
    NoSpeech,
}

#[derive(Debug)]
pub struct Vad {
    noise: Option<f32>,
    elapsed_ms: u32,
    loud_ms: u32,
    quiet_ms: u32,
    speaking: bool,
    /// `NoSpeech` is only reported when this is set; the wake word listener
    /// waits for speech for as long as it takes.
    give_up: bool,
}

impl Vad {
    /// `give_up` ends with `NoSpeech` when nothing is said for a while.
    pub fn new(give_up: bool) -> Self {
        Self {
            noise: None,
            elapsed_ms: 0,
            loud_ms: 0,
            quiet_ms: 0,
            speaking: false,
            give_up,
        }
    }

    /// Feeds a level (0..1) that covers `ms` of audio.
    pub fn push(&mut self, level: f32, ms: u32) -> Heard {
        self.elapsed_ms += ms;
        let noise = *self.noise.get_or_insert(level.min(MAX_FIRST_NOISE));
        let loud = level > noise + SPEECH_MARGIN;
        if !loud {
            // Only quiet moments move the floor, so speech doesn't raise it.
            self.noise = Some(if level < noise {
                level
            } else {
                noise + (level - noise) * NOISE_RISE
            });
        }

        if self.speaking {
            self.quiet_ms = if loud { 0 } else { self.quiet_ms + ms };
            if self.quiet_ms >= END_SILENCE_MS || self.elapsed_ms >= MAX_MS {
                self.speaking = false;
                self.loud_ms = 0;
                return Heard::SpeechEnded;
            }
            return Heard::Listening;
        }

        self.loud_ms = if loud { self.loud_ms + ms } else { 0 };
        if self.loud_ms >= MIN_SPEECH_MS {
            self.speaking = true;
            self.quiet_ms = 0;
            return Heard::SpeechStarted;
        }
        if self.give_up && self.elapsed_ms >= NO_SPEECH_MS {
            return Heard::NoSpeech;
        }
        Heard::Listening
    }

    /// Starts over for the next utterance, keeping what it learned about the noise.
    #[allow(dead_code, reason = "the wake word listener starts using it next")]
    pub fn next_utterance(&mut self) {
        self.elapsed_ms = 0;
        self.loud_ms = 0;
        self.quiet_ms = 0;
        self.speaking = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TICK: u32 = 33;

    /// Feeds `level` for `ms`, returning everything but `Listening`.
    fn feed(vad: &mut Vad, level: f32, ms: u32) -> Vec<Heard> {
        (0..ms / TICK)
            .map(|_| vad.push(level, TICK))
            .filter(|h| *h != Heard::Listening)
            .collect()
    }

    #[test]
    fn speech_then_silence_ends_an_utterance() {
        let mut vad = Vad::new(true);
        assert!(feed(&mut vad, 0.0, 1000).is_empty());
        assert_eq!(feed(&mut vad, 0.6, 2000), [Heard::SpeechStarted]);
        // A short pause between words doesn't end it.
        assert!(feed(&mut vad, 0.0, 600).is_empty());
        assert!(feed(&mut vad, 0.6, 1000).is_empty());
        assert_eq!(feed(&mut vad, 0.0, 2000), [Heard::SpeechEnded]);
    }

    #[test]
    fn steady_noise_is_not_speech_but_speech_over_it_is() {
        let mut vad = Vad::new(true);
        // Running water from the start.
        assert!(feed(&mut vad, 0.45, 3000).is_empty());
        assert_eq!(feed(&mut vad, 0.75, 1000), [Heard::SpeechStarted]);
        assert_eq!(feed(&mut vad, 0.45, 2000), [Heard::SpeechEnded]);
    }

    #[test]
    fn a_clatter_is_not_speech() {
        let mut vad = Vad::new(true);
        feed(&mut vad, 0.0, 500);
        assert!(feed(&mut vad, 0.9, 100).is_empty());
        assert!(feed(&mut vad, 0.0, 500).is_empty());
    }

    #[test]
    fn gives_up_without_speech_only_when_asked() {
        let mut vad = Vad::new(true);
        assert_eq!(feed(&mut vad, 0.0, 8100).last(), Some(&Heard::NoSpeech));
        let mut vad = Vad::new(false);
        assert!(feed(&mut vad, 0.0, 20_000).is_empty());
    }

    #[test]
    fn endless_speech_is_cut_off() {
        let mut vad = Vad::new(true);
        let heard = feed(&mut vad, 0.6, MAX_MS + 1000);
        assert_eq!(heard[..2], [Heard::SpeechStarted, Heard::SpeechEnded]);
    }
}
