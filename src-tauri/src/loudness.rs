use crate::audio::wav::{f32_to_i16, i16_to_f32};
use crate::error::{EngineError, EngineResult};
use ebur128::{EbuR128, Mode};

pub fn normalize_to_target(samples: &[i16], sample_rate_hz: u32, target_lufs: f32) -> EngineResult<Vec<i16>> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let measured = measure_lufs(samples, sample_rate_hz)?;
    if !measured.is_finite() {
        return Ok(samples.to_vec());
    }
    let gain_db = target_lufs - measured;
    let gain = 10f32.powf(gain_db / 20.0);
    let mut normalized: Vec<i16> = samples
        .iter()
        .map(|sample| f32_to_i16(i16_to_f32(*sample) * gain))
        .collect();
    prevent_clipping(&mut normalized);
    Ok(normalized)
}

pub fn measure_lufs(samples: &[i16], sample_rate_hz: u32) -> EngineResult<f32> {
    let mut meter = EbuR128::new(1, sample_rate_hz, Mode::I | Mode::TRUE_PEAK)
        .map_err(|error| EngineError::message(format!("Loudness meter failed: {error}")))?;
    let floats: Vec<f32> = samples.iter().copied().map(i16_to_f32).collect();
    meter
        .add_frames_f32(&floats)
        .map_err(|error| EngineError::message(format!("Loudness measure failed: {error}")))?;
    meter
        .loudness_global()
        .map(|value| value as f32)
        .map_err(|error| EngineError::message(format!("Loudness result failed: {error}")))
}

fn prevent_clipping(samples: &mut [i16]) {
    let peak = samples
        .iter()
        .map(|sample| sample.unsigned_abs())
        .max()
        .unwrap_or(0);
    if peak < i16::MAX as u16 {
        return;
    }
    let scale = f32::from(i16::MAX) / f32::from(peak);
    for sample in samples.iter_mut() {
        *sample = ((*sample as f32) * scale) as i16;
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_to_target;

    #[test]
    fn empty_audio_stays_empty() {
        let output = normalize_to_target(&[], 48_000, -16.0).expect("normalize");
        assert!(output.is_empty());
    }

    #[test]
    fn normalized_tone_lands_within_one_lu_of_the_target() {
        let samples: Vec<i16> = (0..48_000 * 3)
            .map(|index| {
                let phase = index as f32 * 440.0 * 2.0 * std::f32::consts::PI / 48_000.0;
                (phase.sin() * 8_000.0) as i16
            })
            .collect();
        let output = normalize_to_target(&samples, 48_000, -16.0).expect("normalize");
        let measured = super::measure_lufs(&output, 48_000).expect("measure");
        assert!(
            (measured + 16.0).abs() <= 1.0,
            "measured {measured} LUFS, target -16"
        );
        assert!(output.iter().all(|sample| sample.unsigned_abs() < i16::MAX as u16));
    }
}
