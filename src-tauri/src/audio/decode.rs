use crate::audio::resample::resample_linear;
use crate::audio::wav::{f32_to_i16, write_wav_mono_i16};
use crate::error::{EngineError, EngineResult};
use crate::models::PROJECT_SAMPLE_RATE_HZ;
use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

const SUPPORTED_EXTENSIONS: [&str; 4] = ["wav", "mp3", "m4a", "flac"];

pub fn decode_to_working_wav(source_path: &Path, working_wav_path: &Path) -> EngineResult<u32> {
    validate_extension(source_path)?;
    let (sample_rate_hz, mono) = decode_mono_f32(source_path)?;
    if mono.is_empty() {
        return Err(EngineError::DamagedFile {
            path: source_path.to_path_buf(),
            reason: "The file contains no audio samples.".to_string(),
        });
    }
    let resampled = resample_linear(&mono, sample_rate_hz, PROJECT_SAMPLE_RATE_HZ);
    let pcm: Vec<i16> = resampled.into_iter().map(f32_to_i16).collect();
    write_wav_mono_i16(working_wav_path, PROJECT_SAMPLE_RATE_HZ, &pcm)?;
    Ok(crate::audio::wav::duration_ms(
        pcm.len(),
        PROJECT_SAMPLE_RATE_HZ,
    ))
}

fn validate_extension(path: &Path) -> EngineResult<()> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if SUPPORTED_EXTENSIONS.contains(&extension.as_str()) {
        return Ok(());
    }
    Err(EngineError::DamagedFile {
        path: path.to_path_buf(),
        reason: "Use a WAV, MP3, M4A, or FLAC file.".to_string(),
    })
}

fn decode_mono_f32(path: &Path) -> EngineResult<(u32, Vec<f32>)> {
    let file = File::open(path).map_err(|error| EngineError::DamagedFile {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
        hint.with_extension(extension);
    }

    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| damaged(path, error))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| EngineError::DamagedFile {
            path: path.to_path_buf(),
            reason: "No audio track was found.".to_string(),
        })?;
    let track_id = track.id;
    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| EngineError::DamagedFile {
            path: path.to_path_buf(),
            reason: "The audio codec parameters are missing.".to_string(),
        })?
        .clone();

    let sample_rate_hz = codec_params.sample_rate.ok_or_else(|| EngineError::DamagedFile {
        path: path.to_path_buf(),
        reason: "The sample rate is missing.".to_string(),
    })?;

    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())
        .map_err(|error| damaged(path, error))?;

    let mut mono = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(SymphoniaError::ResetRequired) => {
                return Err(EngineError::DamagedFile {
                    path: path.to_path_buf(),
                    reason: "The audio stream reset unexpectedly.".to_string(),
                });
            }
            Err(error) => return Err(damaged(path, error)),
        };

        if packet.track_id != track_id {
            continue;
        }

        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymphoniaError::DecodeError(_)) | Err(SymphoniaError::IoError(_)) => continue,
            Err(error) => return Err(damaged(path, error)),
        };

        let mut samples = vec![0.0f32; decoded.samples_interleaved()];
        decoded.copy_to_slice_interleaved(&mut samples);
        let channels = decoded.spec().channels().count().max(1);
        for frame in samples.chunks(channels) {
            let sum: f32 = frame.iter().copied().sum();
            mono.push(sum / channels as f32);
        }
    }

    Ok((sample_rate_hz, mono))
}

fn damaged(path: &Path, error: SymphoniaError) -> EngineError {
    EngineError::DamagedFile {
        path: path.to_path_buf(),
        reason: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::decode_to_working_wav;
    use crate::audio::wav::{read_wav_mono, write_wav_mono_i16};
    use std::fs;

    #[test]
    fn converts_a_wav_file_into_working_audio() {
        let dir = std::env::temp_dir().join("cutterance-decode-test");
        fs::create_dir_all(&dir).expect("temp dir");
        let source = dir.join("tone.wav");
        let working = dir.join("working.wav");
        let samples = vec![0i16, 1200, -1200, 400];
        write_wav_mono_i16(&source, 48_000, &samples).expect("write source");

        let duration_ms = decode_to_working_wav(&source, &working).expect("decode");
        let (sample_rate_hz, decoded) = read_wav_mono(&working).expect("read working");

        assert_eq!(sample_rate_hz, 48_000);
        assert_eq!(decoded.len(), samples.len());
        assert!(duration_ms < 10);
    }

    #[test]
    fn rejects_a_damaged_file_without_writing_output() {
        let dir = std::env::temp_dir().join("cutterance-decode-bad");
        fs::create_dir_all(&dir).expect("temp dir");
        let source = dir.join("broken.wav");
        let working = dir.join("working.wav");
        fs::write(&source, b"not audio").expect("write broken");
        let _ = fs::remove_file(&working);

        let result = decode_to_working_wav(&source, &working);
        assert!(result.is_err());
        assert!(!working.exists());
    }
}
