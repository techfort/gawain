use thiserror::Error;

#[derive(Debug, Error)]
pub enum CliError {
    #[error("SDK not found — run `gawain install` first, or set GAWAIN_SDK_PATH")]
    SdkNotFound,

    #[error("No gawain.toml found in current directory")]
    ManifestNotFound,

    #[error("Failed to parse gawain.toml: {0}")]
    ManifestParse(#[from] toml::de::Error),

    #[error("Gawain script error: {0}")]
    Script(#[from] gawain_compiler::error::GawainError),

    #[error("Build failed — see cargo output above")]
    BuildFailed,

    #[error("Directory '{0}' already exists")]
    AlreadyExists(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("WAV error: {0}")]
    Wav(#[from] hound::Error),

    #[error("{0}")]
    Other(String),
}
