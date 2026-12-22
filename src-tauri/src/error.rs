use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("{0}")]
    Message(String),
    #[error("The file {path} could not be opened. {reason}")]
    DamagedFile { path: PathBuf, reason: String },
    #[error("Cutterance can edit one to four speaker files. {count} were selected.")]
    TrackCount { count: usize },
    #[error("The original recording is never changed. {0}")]
    OriginalProtected(String),
    #[error("No project is open.")]
    NoProject,
    #[error("The speech model is not installed yet.")]
    ModelMissing,
    #[error("Transcription was cancelled. Finished parts were kept.")]
    Cancelled,
    #[error("Export failed: {0}")]
    Export(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl EngineError {
    pub fn message(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }
}

impl From<EngineError> for String {
    fn from(error: EngineError) -> Self {
        error.to_string()
    }
}

pub type EngineResult<T> = Result<T, EngineError>;
