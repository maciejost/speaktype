//! The speech model: Whisper Large v3 Turbo, the best balance of speed and
//! accuracy for dictating Norwegian and English. It ships inside the app with
//! its CoreML encoder, which whisper.cpp finds next to the model file by name
//! and runs on the Neural Engine.

use std::path::{Path, PathBuf};

pub const NAME: &str = "Whisper Large v3 Turbo";
const FILE: &str = "ggml-large-v3-turbo-q5_0.bin";

/// The model file inside the app's resources.
pub fn path(resource_dir: &Path) -> PathBuf {
    resource_dir.join("models").join(FILE)
}
