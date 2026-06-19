use crate::i18n_message::{i18n1, I18nMessage};
use std::fmt;

#[derive(Debug)]
pub enum ArchiveError {
    Io(std::io::Error),
    I18n(I18nMessage),
}

impl ArchiveError {
    pub fn into_i18n(self) -> I18nMessage {
        match self {
            ArchiveError::Io(e) => i18n1("error.io", e.to_string()),
            ArchiveError::I18n(m) => m,
        }
    }

    pub fn i18n_message(&self) -> I18nMessage {
        match self {
            ArchiveError::Io(e) => i18n1("error.io", e.to_string()),
            ArchiveError::I18n(m) => m.clone(),
        }
    }
}

impl fmt::Display for ArchiveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArchiveError::Io(e) => write!(f, "{}", e),
            ArchiveError::I18n(m) => {
                if m.params.is_empty() {
                    write!(f, "{}", m.key)
                } else {
                    write!(f, "{} [{}]", m.key, m.params.join(", "))
                }
            }
        }
    }
}

impl std::error::Error for ArchiveError {}

impl From<std::io::Error> for ArchiveError {
    fn from(e: std::io::Error) -> Self {
        ArchiveError::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, ArchiveError>;

pub fn err(message: I18nMessage) -> ArchiveError {
    ArchiveError::I18n(message)
}
