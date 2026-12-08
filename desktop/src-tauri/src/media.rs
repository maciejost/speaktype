//! Saving recordings as WAV.

use std::{
    fs::{self, File},
    io::BufWriter,
    path::{Path, PathBuf},
};

use crate::audio::WHISPER_SAMPLE_RATE;

/// Saves 16 kHz mono audio as a 16-bit WAV file.
///
/// Writes to a temporary file and renames it into place, so a failed or
/// interrupted write never leaves a truncated recording under `path`.
pub fn write_wav(path: &Path, samples: &[f32]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = temp_path(path);
    let result = write_wav_file(&tmp, samples)
        .and_then(|()| fs::rename(&tmp, path).map_err(|e| e.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn write_wav_file(path: &Path, samples: &[f32]) -> Result<(), String> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: WHISPER_SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let file = File::create(path).map_err(|e| e.to_string())?;
    let mut writer =
        hound::WavWriter::new(BufWriter::new(&file), spec).map_err(|e| e.to_string())?;
    for sample in samples {
        // NaN clamps to NaN, which the cast turns into silence.
        let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        writer.write_sample(value).map_err(|e| e.to_string())?;
    }
    writer.finalize().map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}

fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_out_of_range_samples_write_valid_files() {
        let dir = std::env::temp_dir().join(format!("speaktype-test-{}", uuid::Uuid::new_v4()));
        let path = dir.join("nested").join("clipped.wav");
        write_wav(&path, &[2.0, -2.0, f32::NAN]).unwrap();
        let reader = hound::WavReader::open(&path).unwrap();
        let values: Vec<i16> = reader.into_samples().map(Result::unwrap).collect();
        assert_eq!(values, [i16::MAX, -i16::MAX, 0]);
        fs::remove_dir_all(dir).unwrap();
    }
}
