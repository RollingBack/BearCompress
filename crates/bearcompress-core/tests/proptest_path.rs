/// Property-based tests for bearcompress-core path & format functions.
/// Run with: cargo test -p bearcompress-core --test proptest_path

use bearcompress_core::{resolve_safe_child_path, strip_archive_suffix, ArchiveFormat};
use proptest::prelude::*;
use std::path::Path;

/// strip_archive_suffix is deterministic and never panics.
/// Calling it twice is a no-op on the second call only if the result has no remaining suffix.
proptest! {
    #[test]
    fn strip_suffix_no_panic(s in "\\PC*") {
        let _ = strip_archive_suffix(&s);
    }

    #[test]
    fn strip_suffix_twice_no_panic(s in "\\PC*") {
        let once = strip_archive_suffix(&s);
        let _ = strip_archive_suffix(&once);
    }

    #[test]
    fn strip_then_length_check(s in "[a-zA-Z0-9_ -]+") {
        // For clean names: stripping should never make the name longer
        let stripped = strip_archive_suffix(&s);
        assert!(stripped.len() <= s.len(),
            "strip_archive_suffix made name longer: {s:?} -> {stripped:?}");
    }

    #[test]
    fn resolve_safe_child_path_rejects_absolute(s in "/.*") {
        let base = Path::new("/safe/base");
        let child = Path::new(&s);
        let result = resolve_safe_child_path(base, child);
        // Absolute paths should be rejected
        if child.is_absolute() {
            assert!(result.is_err(), "should reject absolute path: {s:?}");
        }
    }

    #[test]
    fn resolve_safe_child_path_rejects_parent_traversal(
        s in "[.]{2}[/\\\\].*"
    ) {
        let base = Path::new("/safe/base");
        let child = Path::new(&s);
        // Only paths where ".." is a standalone path component should be rejected
        // Skip if the path starts with ... (3+ dots, not a parent dir)
        if !s.starts_with("...") {
            let result = resolve_safe_child_path(base, child);
            assert!(result.is_err(),
                "should reject parent traversal: {s:?}, got {result:?}");
        }
    }

    #[test]
    fn archive_format_from_str_no_panic(s in "\\PC*") {
        let _ = ArchiveFormat::from_str(&s);
    }

    #[test]
    fn archive_format_from_str_roundtrip(s in "(zst|zstd|zip|7z|tar|tar\\.gz|tar\\.xz|tgz|txz)") {
        let result = ArchiveFormat::from_str(&s);
        assert!(result.is_some(), "known format should parse: {s:?}");
    }
}

#[test]
fn format_default_is_zstd() {
    assert_eq!(ArchiveFormat::default_format(), ArchiveFormat::Zstd);
}

#[test]
fn format_label_never_empty() {
    let formats = ["zst", "zip", "7z", "tar"];
    for s in formats {
        if let Some(fmt) = ArchiveFormat::from_str(s) {
            assert!(!fmt.label().is_empty(), "label should not be empty");
        }
    }
}

#[test]
fn format_output_suffix_no_leading_dot() {
    let formats = ["zst", "zip", "7z", "tar"];
    for s in formats {
        if let Some(fmt) = ArchiveFormat::from_str(s) {
            let suffix = fmt.output_suffix(true);
            assert!(!suffix.starts_with('.'), "suffix {suffix:?} should not start with dot");
        }
    }
}
