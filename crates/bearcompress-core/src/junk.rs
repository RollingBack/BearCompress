//! System junk exclusion — skip known temp / cache / IDE files during compression.
//!
//! Covers Windows signature files (`Thumbs.db`, `desktop.ini`), macOS metadata
//! (`.DS_Store`, `._*` resource forks), common build caches (`__pycache__`,
//! `node_modules`, `target`, `.git`), and general temp/bak files.

use std::path::Path;

/// `true` when this path (file or directory) matches a known junk pattern.
pub fn is_junk(path: &Path) -> bool {
    let is_dir = path.is_dir();

    // ── Filename exact match ──────────────────────────────────────────────
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if JUNK_NAMES.contains(&name) {
            return true;
        }
        // Suffix-based (e.g. `*.tmp`, `*.bak`)
        for suffix in JUNK_SUFFIXES {
            if name.len() > suffix.len() && name.ends_with(suffix) {
                return true;
            }
        }
        // Prefix-based (e.g. `~$*` Office lock files)
        for prefix in JUNK_PREFIXES {
            if name.starts_with(prefix) {
                return true;
            }
        }
        // Directories that are always junk (cache/build dirs)
        if is_dir && JUNK_DIRS.contains(&name) {
            return true;
        }
    }

    false
}

/// Walk a directory and return all non-junk entry paths, or all entries
/// if `exclude_junk` is false. Junk *directories* are pruned with their
/// contents (the root itself is never pruned, even if junk-named).
pub fn collect_entries_filtered(root: &Path, exclude_junk: bool) -> Vec<std::path::PathBuf> {
    if !exclude_junk {
        return crate::analysis::collect_entries(root);
    }
    walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(move |e| e.depth() == 0 || !is_junk(e.path()))
        .filter_map(|e| e.ok().map(|entry| entry.path().to_path_buf()))
        .collect()
}

// ════════════════════════════════════════════════════════════════════════════
// Pattern tables
// ════════════════════════════════════════════════════════════════════════════

/// Files/directories excluded by exact name match.
const JUNK_NAMES: &[&str] = &[
    // Windows
    "Thumbs.db",
    "desktop.ini",
    "$RECYCLE.BIN",
    "System Volume Information",
    // macOS
    ".DS_Store",
    ".AppleDouble",
    ".LSOverride",
    "__MACOSX",
    // Linux KDE
    ".directory",
];

/// Files excluded by suffix (case-sensitive).
const JUNK_SUFFIXES: &[&str] = &[".tmp", ".bak"];

/// Files excluded by prefix.
const JUNK_PREFIXES: &[&str] = &[
    "~$", // MS Office lock files
    "._", // macOS AppleDouble resource forks
];

/// Directories that are *always* excluded when seen — regardless of depth.
const JUNK_DIRS: &[&str] = &[
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    "node_modules",
    ".git",
    ".svn",
    "target",       // Rust
    ".idea",        // JetBrains
    ".vscode",      // VS Code
    ".vs",          // Visual Studio
    ".eggs",        // Python
    ".tox",
    "venv",
    ".venv",
    "env",
    ".env",
    "build",
    "dist",
    ".next",        // Next.js
    ".nuxt",        // Nuxt
    "vendor",       // PHP Composer
    "bower_components",
    ".cache",       // general
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn tmp() -> TempDir {
        TempDir::new().unwrap()
    }

    #[test]
    fn windows_junk() {
        let d = tmp();
        let f = d.path().join("Thumbs.db");
        fs::write(&f, b"").unwrap();
        assert!(is_junk(&f));
    }

    #[test]
    fn macos_junk() {
        let d = tmp();
        let f = d.path().join(".DS_Store");
        fs::write(&f, b"").unwrap();
        assert!(is_junk(&f));
    }

    #[test]
    fn office_lock_file() {
        let d = tmp();
        let f = d.path().join("~$report.docx");
        fs::write(&f, b"").unwrap();
        assert!(is_junk(&f));
    }

    #[test]
    fn pycache_dir() {
        let d = tmp();
        let pyc = d.path().join("__pycache__");
        fs::create_dir(&pyc).unwrap();
        assert!(is_junk(&pyc));
    }

    #[test]
    fn node_modules_dir() {
        let d = tmp();
        let nm = d.path().join("node_modules");
        fs::create_dir(&nm).unwrap();
        assert!(is_junk(&nm));
    }

    #[test]
    fn git_dir() {
        let d = tmp();
        let git = d.path().join(".git");
        fs::create_dir(&git).unwrap();
        assert!(is_junk(&git));
    }

    #[test]
    fn normal_file_not_junk() {
        let d = tmp();
        let f = d.path().join("important.docx");
        fs::write(&f, b"data").unwrap();
        assert!(!is_junk(&f));
    }

    #[test]
    fn normal_dir_not_junk() {
        let d = tmp();
        let sub = d.path().join("src");
        fs::create_dir(&sub).unwrap();
        assert!(!is_junk(&sub));
    }

    #[test]
    fn collect_filtered_excludes_junk() {
        let d = tmp();
        fs::create_dir(d.path().join("src")).unwrap();
        fs::create_dir(d.path().join("__pycache__")).unwrap();
        fs::write(d.path().join("src/main.rs"), b"fn main(){}").unwrap();
        fs::write(d.path().join(".DS_Store"), b"").unwrap();
        // A file *inside* a junk dir must be pruned with its parent.
        fs::write(d.path().join("__pycache__/mod.pyc"), b"x").unwrap();

        let all = collect_entries_filtered(d.path(), false);
        let filtered = collect_entries_filtered(d.path(), true);

        assert!(filtered.len() < all.len());
        assert!(all.iter().any(|p| p.file_name().unwrap() == ".DS_Store"));
        assert!(!filtered.iter().any(|p| p.file_name().unwrap() == ".DS_Store"));
        assert!(!filtered.iter().any(|p| p.file_name().unwrap() == "__pycache__"));
        assert!(!filtered.iter().any(|p| p.file_name().unwrap() == "mod.pyc"));
        // The root itself survives even when junk-named.
        let junk_named_root = tmp();
        fs::create_dir(junk_named_root.path().join("build")).unwrap();
        fs::write(junk_named_root.path().join("build/a.txt"), b"a").unwrap();
        let entries = collect_entries_filtered(&junk_named_root.path().join("build"), true);
        assert!(entries.iter().any(|p| p.file_name().unwrap() == "a.txt"));
    }
}
