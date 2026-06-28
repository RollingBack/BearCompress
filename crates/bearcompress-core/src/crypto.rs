//! Archive encryption: standard password (ZIP/7Z compatible) plus optional key file.

use crate::error::{err, Result};
use crate::i18n_message::i18n1;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Credentials for encrypting or decrypting ZIP / 7Z archives.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ArchiveCrypto {
    /// User-entered password (optional when a key file is set).
    pub password: Option<String>,
    /// Image, audio, or any file whose raw bytes participate in key derivation.
    pub key_file: Option<PathBuf>,
    /// When true, encrypt the 7z header in addition to file data.
    /// Only meaningful for 7-Zip CLI backend; ignored by Rust libs.
    #[serde(default)]
    pub encrypt_header: bool,
}

impl ArchiveCrypto {
    pub fn is_enabled(&self) -> bool {
        self.password.as_ref().is_some_and(|p| !p.is_empty()) || self.key_file.is_some()
    }

    /// Resolved secret bytes passed to ZIP/7Z APIs.
    ///
    /// - Password only → raw UTF-8 bytes (compatible with 7-Zip / WinRAR).
    /// - Key file with or without password → SHA-256 hex of `password\0? || key_bytes`.
    pub fn effective_password_bytes(&self) -> Result<Option<Vec<u8>>> {
        let has_password = self.password.as_ref().is_some_and(|p| !p.is_empty());
        let has_key = self.key_file.is_some();

        if !has_password && !has_key {
            return Ok(None);
        }

        if has_password && !has_key {
            return Ok(Some(
                self.password
                    .as_ref()
                    .unwrap()
                    .as_bytes()
                    .to_vec(),
            ));
        }

        let mut hasher = Sha256::new();
        if has_password {
            hasher.update(self.password.as_ref().unwrap().as_bytes());
            hasher.update([0u8]);
        }
        if let Some(ref path) = self.key_file {
            let bytes = std::fs::read(path).map_err(|e| {
                err(i18n1(
                    "error.key_file_read",
                    format!("{}: {e}", path.display()),
                ))
            })?;
            hasher.update(&bytes);
        }
        let hash = hasher.finalize();
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        Ok(Some(hex.into_bytes()))
    }

    pub fn effective_password_str(&self) -> Result<Option<String>> {
        Ok(self
            .effective_password_bytes()?
            .map(|b| String::from_utf8_lossy(&b).into_owned()))
    }
}

/// Whether this path is a ZIP or 7Z archive that can accept an optional password.
pub fn archive_supports_password(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase());

    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();

    if name.ends_with(".tar.zst") || name.ends_with(".tar.gz") || name.ends_with(".tar.xz") {
        return false;
    }

    matches!(ext.as_deref(), Some("zip") | Some("7z"))
}

/// Returns `true` when the archive appears to require a password (ZIP / 7Z only).
pub fn detect_archive_encryption(path: &Path) -> Result<bool> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase());

    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();

    if name.ends_with(".tar.zst") || name.ends_with(".tar.gz") || name.ends_with(".tar.xz") {
        return Ok(false);
    }

    match ext.as_deref() {
        Some("zip") => detect_zip_encryption(path),
        Some("7z") => detect_sevenz_encryption(path),
        _ => Ok(false),
    }
}

fn detect_zip_encryption(path: &Path) -> Result<bool> {
    use std::fs::File;
    use std::io::BufReader;
    use zip::read::ZipArchive;

    let file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let reader = BufReader::new(file);
    let mut archive =
        ZipArchive::new(reader).map_err(|e| err(i18n1("error.zip_invalid", e.to_string())))?;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| err(i18n1("error.zip_read", e.to_string())))?;
        if entry.encrypted() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn detect_sevenz_encryption(path: &Path) -> Result<bool> {
    use sevenz_rust::{Password, SevenZReader};
    use std::fs::File;
    use std::io::Read;

    let mut file = File::open(path).map_err(|e| err(i18n1("error.file_open", e.to_string())))?;
    let len = file
        .metadata()
        .map_err(|e| err(i18n1("error.metadata_read", e.to_string())))?
        .len();
    let mut reader = match SevenZReader::new(&mut file, len, Password::empty()) {
        Err(sevenz_rust::Error::PasswordRequired) | Err(sevenz_rust::Error::MaybeBadPassword(_)) => {
            return Ok(true);
        }
        Err(_) => return Ok(false),
        Ok(reader) => reader,
    };

    match reader.for_each_entries(|entry, stream| {
        if entry.is_directory {
            return Ok(true);
        }
        let mut buf = [0u8; 1];
        Read::read(stream, &mut buf)?;
        Ok(false)
    }) {
        Err(sevenz_rust::Error::PasswordRequired) | Err(sevenz_rust::Error::MaybeBadPassword(_)) => {
            Ok(true)
        }
        Ok(()) | Err(_) => Ok(false),
    }
}
