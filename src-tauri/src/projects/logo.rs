use std::fs;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

/// Maximum size read from a logo file. Anything bigger is almost never an icon.
const MAX_LOGO_BYTES: u64 = 256 * 1024;

/// A hand-picked icon can be a normal image, so it allows a bit more room.
pub const MAX_CUSTOM_ICON_BYTES: u64 = 1024 * 1024;

/// Files checked in order. Explicit logos win over generated icons and
/// favicons, so a project can override whatever the framework produces.
const CANDIDATES: &[&str] = &[
    "logo.svg",
    "logo.png",
    "logo.webp",
    "logo.jpg",
    "logo.jpeg",
    "public/logo.svg",
    "public/logo.png",
    "public/logo.webp",
    "public/logo.jpg",
    "public/logo.jpeg",
    "static/logo.svg",
    "static/logo.png",
    "assets/logo.svg",
    "assets/logo.png",
    "assets/logo.webp",
    "src/assets/logo.svg",
    "src/assets/logo.png",
    "app/icon.png",
    "app/icon.svg",
    "src/app/icon.png",
    "src/app/icon.svg",
    "icon.svg",
    "icon.png",
    "public/icon.png",
    "public/icon.svg",
    "src-tauri/icons/128x128.png",
    "src-tauri/icons/icon.png",
    "src-tauri/icons/32x32.png",
    "build/icon.png",
    "electron/icon.png",
    "resources/icon.png",
    "public/apple-touch-icon.png",
    "public/favicon.png",
    "public/favicon.ico",
    "public/favicon.svg",
    "android/app/src/main/res/mipmap-xxxhdpi/ic_launcher.png",
];

fn mime_for(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "svg" => Some("image/svg+xml"),
        "ico" => Some("image/x-icon"),
        _ => None,
    }
}

/// Returns the first plausible logo inside `root`, skipping missing, empty or
/// oversized files so a broken candidate never hides a later valid one.
pub fn find_project_logo(root: &Path) -> Option<PathBuf> {
    CANDIDATES.iter().find_map(|relative| {
        let path = root.join(relative);
        let metadata = fs::metadata(&path).ok()?;
        if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_LOGO_BYTES {
            return None;
        }
        mime_for(&path).map(|_| path)
    })
}

/// Reads the project logo and encodes it as a `data:` URL the webview can show
/// without enabling the asset protocol or exposing the filesystem.
pub fn logo_data_url(root: &Path) -> Option<String> {
    let path = find_project_logo(root)?;
    let mime = mime_for(&path)?;
    let bytes = fs::read(&path).ok()?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_LOGO_BYTES {
        return None;
    }
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

/// Supported image format for a hand-picked icon, from its extension.
pub fn icon_mime(path: &Path) -> Option<&'static str> {
    mime_for(path)
}

/// Reads an explicitly chosen icon file and encodes it as a `data:` URL.
/// Returns `None` when the file disappeared, is empty, too large or is not a
/// supported image, so callers can fall back to the detected logo.
pub fn icon_file_data_url(path: &Path) -> Option<String> {
    let mime = mime_for(path)?;
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_CUSTOM_ICON_BYTES {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_CUSTOM_ICON_BYTES {
        return None;
    }
    Some(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_bytes() -> Vec<u8> {
        // 1x1 PNG transparente.
        STANDARD
            .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
            .unwrap()
    }

    #[test]
    fn finds_logo_at_project_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("logo.png"), png_bytes()).unwrap();

        let logo = logo_data_url(dir.path()).unwrap();
        assert!(logo.starts_with("data:image/png;base64,"));
    }

    #[test]
    fn prefers_explicit_logo_over_favicon() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("public")).unwrap();
        std::fs::write(dir.path().join("public/favicon.png"), png_bytes()).unwrap();
        std::fs::write(
            dir.path().join("public/logo.svg"),
            "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>",
        )
        .unwrap();

        let path = find_project_logo(dir.path()).unwrap();
        assert!(path.ends_with("public/logo.svg"));
        assert!(logo_data_url(dir.path()).unwrap().starts_with("data:image/svg+xml;base64,"));
    }

    #[test]
    fn skips_oversized_and_empty_candidates() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("logo.png"),
            vec![0u8; MAX_LOGO_BYTES as usize + 1],
        )
        .unwrap();
        std::fs::write(dir.path().join("icon.png"), b"").unwrap();
        std::fs::create_dir_all(dir.path().join("public")).unwrap();
        std::fs::write(dir.path().join("public/favicon.svg"), "<svg/>").unwrap();

        let path = find_project_logo(dir.path()).unwrap();
        assert!(path.ends_with("public/favicon.svg"));
    }

    #[test]
    fn returns_none_without_candidates() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("README.md"), "hola").unwrap();
        assert!(logo_data_url(dir.path()).is_none());
    }

    #[test]
    fn encodes_a_custom_icon_and_rejects_invalid_files() {
        let dir = tempfile::tempdir().unwrap();
        let icon = dir.path().join("mi-icono.webp");
        std::fs::write(&icon, png_bytes()).unwrap();

        let url = icon_file_data_url(&icon).unwrap();
        assert!(url.starts_with("data:image/webp;base64,"));

        let text = dir.path().join("notas.txt");
        std::fs::write(&text, "hola").unwrap();
        assert!(icon_file_data_url(&text).is_none());

        let big = dir.path().join("grande.png");
        std::fs::write(&big, vec![0u8; MAX_CUSTOM_ICON_BYTES as usize + 1]).unwrap();
        assert!(icon_file_data_url(&big).is_none());

        assert!(icon_file_data_url(&dir.path().join("no-existe.png")).is_none());
    }
}
