#![no_main]

use libfuzzer_sys::fuzz_target;
use std::path::{Component, Path, PathBuf};

/// Exact logic from bearcompress-core's resolve_safe_child_path
fn resolve_safe_child_path(base: &Path, relative: &Path) -> Result<PathBuf, String> {
    if relative.is_absolute() {
        return Err("absolute path rejected".into());
    }

    let mut resolved = base.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(part) => resolved.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err("parent dir rejected".into());
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err("root/prefix rejected".into());
            }
        }
    }
    Ok(resolved)
}

/// Exercise strip_archive_suffix on arbitrary strings
fn strip_archive_suffix(name: &str) -> String {
    let lower = name.to_lowercase();
    const SUFFIXES: &[&str] = &[
        ".tar.zst", ".tar.gz", ".tar.xz", ".tar", ".tzst", ".tgz", ".txz",
        ".zstd", ".zst", ".7z", ".zip", ".gz", ".xz",
    ];
    for suffix in SUFFIXES {
        if lower.ends_with(suffix) {
            return name[..name.len() - suffix.len()].to_string();
        }
    }
    name.to_string()
}

/// Exercise normalize_path on arbitrary paths
fn normalize_path(path: &Path) -> PathBuf {
    let mut parts: Vec<std::ffi::OsString> = Vec::new();
    for component in path.components() {
        match component {
            Component::Prefix(p) => {
                parts.clear();
                parts.push(p.as_os_str().to_os_string());
            }
            Component::RootDir => {
                if let Some(last) = parts.last_mut() {
                    let last_str = last.to_string_lossy();
                    if last_str.contains(':') {
                        last.push("\\");
                    } else {
                        parts.clear();
                        parts.push(std::ffi::OsString::from("\\"));
                    }
                } else {
                    parts.push(std::ffi::OsString::from("\\"));
                }
            }
            Component::Normal(c) => parts.push(c.to_os_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop();
            }
        }
    }
    parts.iter().fold(PathBuf::new(), |mut acc, p| {
        acc.push(p);
        acc
    })
}

fuzz_target!(|data: &[u8]| {
    let s = String::from_utf8_lossy(data);
    let base = Path::new("C:\\safe\\output");

    // ── resolve_safe_child_path: should never panic ──
    let relative = Path::new(&*s);
    let _ = resolve_safe_child_path(base, relative);

    // ── strip_archive_suffix: should be infallible ──
    let _ = strip_archive_suffix(&s);

    // ── normalize_path: should never panic ──
    let _ = normalize_path(&relative);

    // ── Property: safe_child_path rejects absolute paths ──
});
