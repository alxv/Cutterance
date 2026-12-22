use crate::audio::wav::{f32_to_i16, i16_to_f32};
use nnnoiseless::DenoiseState;

pub fn denoise_mono(samples: &[i16], strength: f32) -> Vec<i16> {
    if samples.is_empty() {
        return Vec::new();
    }
    let mix = strength.clamp(0.0, 1.0);
    if mix == 0.0 {
        return samples.to_vec();
    }

    let mut state = DenoiseState::new();
    let mut denoised = Vec::with_capacity(samples.len());
    let mut frame_out = [0.0f32; DenoiseState::FRAME_SIZE];

    for chunk in samples.chunks(DenoiseState::FRAME_SIZE) {
        let mut frame_in = [0.0f32; DenoiseState::FRAME_SIZE];
        for (index, sample) in chunk.iter().enumerate() {
            frame_in[index] = f32::from(*sample);
        }
        state.process_frame(&mut frame_out, &frame_in);
        denoised.extend(frame_out.iter().take(chunk.len()).copied());
    }

    mix_dry_and_wet(samples, &denoised, mix)
}

fn mix_dry_and_wet(original: &[i16], denoised: &[f32], mix: f32) -> Vec<i16> {
    original
        .iter()
        .enumerate()
        .map(|(index, sample)| {
            let dry = i16_to_f32(*sample);
            let wet_sample = denoised.get(index).copied().unwrap_or(f32::from(*sample));
            let wet = (wet_sample / f32::from(i16::MAX)).clamp(-1.0, 1.0);
            f32_to_i16(dry * (1.0 - mix) + wet * mix)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::denoise_mono;

    #[test]
    fn zero_strength_leaves_samples_unchanged() {
        let samples = vec![0, 100, -100, 50];
        assert_eq!(denoise_mono(&samples, 0.0), samples);
    }

    #[test]
    fn denoise_keeps_length_and_does_not_silence_the_opening() {
        let samples: Vec<i16> = (0..2_000)
            .map(|index| {
                let phase = index as f32 * 440.0 * 2.0 * std::f32::consts::PI / 48_000.0;
                (phase.sin() * 12_000.0) as i16
            })
            .collect();
        let cleaned = denoise_mono(&samples, 1.0);
        assert_eq!(cleaned.len(), samples.len());
        assert!(cleaned.iter().any(|sample| sample.abs() > 100));
    }
}
