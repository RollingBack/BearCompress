//! Build script: copies bundled 7-Zip console binaries alongside the output executable.
//!
//! 7z.exe + 7z.dll (~2.5 MB) are shipped inside the app so users never need to
//! install 7-Zip separately.  This gives BearCompress Win11-compatible .7z output
//! on every machine — no external dependency.

use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Workspace root is two levels up: crates/bearcompress-egui → workspace
    let workspace_root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root");

    let src_dir = workspace_root.join("assets").join("7z");
    if !src_dir.is_dir() {
        println!("cargo:warning=assets/7z/ not found — skipping bundled 7-Zip");
        return;
    }

    // Determine the target profile directory (debug / release)
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| "debug".into());
    let target_dir = std::env::var("CARGO_TARGET_DIR")
        .ok()
        .map(|s| PathBuf::from(s))
        .unwrap_or_else(|| workspace_root.join("target"));

    let dest_dir = target_dir.join(&profile).join("7z");
    std::fs::create_dir_all(&dest_dir).ok();

    for file in &["7z.exe", "7z.dll"] {
        let src = src_dir.join(file);
        let dst = dest_dir.join(file);
        if src.is_file() {
            if let Err(e) = std::fs::copy(&src, &dst) {
                println!("cargo:warning=failed to copy {}: {e}", file);
            } else {
                println!("cargo:rerun-if-changed=assets/7z/{}", file);
            }
        }
    }
}
