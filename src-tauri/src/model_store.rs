use crate::error::{EngineError, EngineResult};
use crate::models::ModelStatus;
use directories::ProjectDirs;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::PathBuf;

pub const MODEL_FILE_NAME: &str = "ggml-base.en.bin";
pub const MODEL_DOWNLOAD_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin";

pub fn model_status() -> EngineResult<ModelStatus> {
    let path = model_path()?;
    Ok(ModelStatus {
        is_installed: path.exists(),
        model_path: path.to_string_lossy().to_string(),
        download_url: MODEL_DOWNLOAD_URL.to_string(),
    })
}

pub fn model_path() -> EngineResult<PathBuf> {
    Ok(models_dir()?.join(MODEL_FILE_NAME))
}

pub fn download_model<F>(mut on_progress: F) -> EngineResult<PathBuf>
where
    F: FnMut(u64, Option<u64>),
{
    let destination = model_path()?;
    if destination.exists() {
        return Ok(destination);
    }
    fs::create_dir_all(models_dir()?)?;
    let temporary = destination.with_extension("bin.part");

    let response = ureq::get(MODEL_DOWNLOAD_URL)
        .call()
        .map_err(|error| EngineError::message(format!("Model download failed: {error}")))?;
    let total = response
        .headers()
        .get("Content-Length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());

    let mut reader = response.into_body().into_reader();
    let mut file = File::create(&temporary)?;
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])?;
        downloaded += read as u64;
        on_progress(downloaded, total);
    }
    file.flush()?;
    fs::rename(&temporary, &destination)?;
    Ok(destination)
}

fn models_dir() -> EngineResult<PathBuf> {
    let dirs = ProjectDirs::from("app", "Cutterance", "Cutterance").ok_or_else(|| {
        EngineError::message("Could not find a local folder for the speech model.")
    })?;
    Ok(dirs.data_dir().join("models"))
}
