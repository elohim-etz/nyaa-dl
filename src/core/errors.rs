use thiserror::Error;

pub type Result<T> = std::result::Result<T, CoreError>;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("configuration error: {0}")]
    Config(String),
    #[error("{program} was not found. {hint}")]
    DependencyMissing { program: String, hint: String },
    #[error("unsupported URL: {0}")]
    UnsupportedUrl(String),
    #[error("no download provider available for {0}")]
    NoProvider(String),
    #[error("metadata extraction failed: {0}")]
    Extraction(String),
    #[error("download failed: {0}")]
    Download(String),
    #[error("operation not supported: {0}")]
    Unsupported(String),
    #[error("download cancelled")]
    Cancelled,
    #[error("storage error: {0}")]
    Storage(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("TOML parse error: {0}")]
    TomlDe(#[from] toml::de::Error),
    #[error("TOML serialize error: {0}")]
    TomlSer(#[from] toml::ser::Error),
    #[error("{program} failed (exit code {code:?}): {stderr}")]
    Process { program: String, code: Option<i32>, stderr: String },
}
