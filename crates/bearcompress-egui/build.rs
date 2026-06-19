fn main() {
    #[cfg(windows)]
    {
        let icon = std::path::Path::new("../../src-tauri/icons/icon.ico");
        if icon.exists() {
            let mut res = winres::WindowsResource::new();
            res.set_icon(icon.to_str().expect("icon path utf8"));
            if let Err(e) = res.compile() {
                eprintln!("winres: {e}");
            }
        }
    }
}
