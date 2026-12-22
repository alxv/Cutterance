use crate::error::{EngineError, EngineResult};
use std::path::Path;

pub fn write_wav_mono_i16(path: &Path, sample_rate_hz: u32, samples: &[i16]) -> EngineResult<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: sample_rate_hz,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .map_err(|error| EngineError::message(format!("Could not write WAV: {error}")))?;
    for sample in samples {
        writer
            .write_sample(*sample)
            .map_err(|error| EngineError::message(format!("Could not write WAV sample: {error}")))?;
    }
    writer
        .finalize()
        .map_err(|error| EngineError::message(format!("Could not finish WAV: {error}")))?;
    Ok(())
}

pub fn read_wav_mono(path: &Path) -> EngineResult<(u32, Vec<i16>)> {
    let mut reader = hound::WavReader::open(path).map_err(|error| EngineError::DamagedFile {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    let spec = reader.spec();
    if spec.channels != 1 {
        return Err(EngineError::message(
            "Working audio must be mono. Re-import the recording.",
        ));
    }
    let samples = reader
        .samples::<i16>()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| EngineError::DamagedFile {
            path: path.to_path_buf(),
            reason: error.to_string(),
        })?;
    Ok((spec.sample_rate, samples))
}

pub fn duration_ms(sample_count: usize, sample_rate_hz: u32) -> u32 {
    if sample_rate_hz == 0 {
        return 0;
    }
    ((sample_count as u64) * 1000 / u64::from(sample_rate_hz)) as u32
}

pub fn ms_to_samples(time_ms: u32, sample_rate_hz: u32) -> usize {
    ((u64::from(time_ms) * u64::from(sample_rate_hz)) / 1000) as usize
}

pub fn f32_to_i16(sample: f32) -> i16 {
    let clipped = sample.clamp(-1.0, 1.0);
    (clipped * f32::from(i16::MAX)) as i16
}

pub fn i16_to_f32(sample: i16) -> f32 {
    f32::from(sample) / f32::from(i16::MAX)
}
