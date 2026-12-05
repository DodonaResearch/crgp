use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("configuration: {0}")]
    Config(String),
    #[error("path {0}")]
    Path(String),
    #[error("patch: {0}")]
    Patch(String),
    #[error("{0}")]
    Proposal(String),
    #[error("{0}")]
    Refused(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("{0}")]
    Exists(String),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn io_at(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io {
        path: path.to_path_buf(),
        source,
    }
}
