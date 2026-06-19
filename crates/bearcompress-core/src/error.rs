use std::fmt;

#[derive(Debug)]
pub enum ArchiveError {
    Io(std::io::Error),
    Message(String),
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiveError::Io(e) => write!(f, "{}", e),
            ArchiveError::Message(s) => write!(f, "{}", s),
        }
    }
}

impl std::error::Error for ArchiveError {}

impl From<std::io::Error> for ArchiveError {
    fn from(e: std::io::Error) -> Self {
        ArchiveError::Io(e)
    }
}

impl From<String> for ArchiveError {
    fn from(s: String) -> Self {
        ArchiveError::Message(s)
    }
}

pub type Result<T> = std::result::Result<T, ArchiveError>;

pub fn msg(s: impl Into<String>) -> ArchiveError {
    ArchiveError::Message(s.into())
}
