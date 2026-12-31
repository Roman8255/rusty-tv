//! Icons of installed apps, read from disk. Every step returns `Option`: release
//! builds abort on panic, so a broken icon file must only cost that one icon.
//!
//! macOS reads the PNG inside an `.icns`, Linux a themed PNG. Windows shortcuts
//! and SVG-only icons keep the letter tile.
use crate::apps::{AppEntry, Target};
use eframe::egui::ColorImage;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 24 * 1024 * 1024;
const SIZE: u32 = 192;

/// Where each service keeps the icon of its own website. The logos belong to the
/// services, so none ships with Rusty TV: every device asks the service itself,
/// as a browser does for a bookmark, and keeps the answer.
pub const LOGOS: &[(&str, &str)] = &[
    (
        "voyo",
        "https://cmesk-ott-images-svod.ssl.cdn.cra.cz/r152x152/1bd1563c-ddee-41a4-a11e-9421034b48ca.png",
    ),
    ("orangetv", "https://tv.orange.sk/favicon.png"),
    ("magio", "https://www.magiogo.sk/apple-touch-icon-152x152.png"),
    ("jojplay", "https://play.joj.sk/joj/favicons/apple-touch-icon.png"),
    ("stvr", "https://www.stvr.sk/apple-touch-icon.png"),
    (
        "antiktv",
        "https://web.antik.sk/cdn/shop/files/favicon2.jpg?crop=center&height=180&v=1763112365&width=180",
    ),
    (
        "disneyplus",
        "https://static-assets.bamgrid.com/product/disneyplus/favicons/disPlus-favicon-180x180.7d56f648dc95f59172193519.png",
    ),
    ("hbomax", "https://www.hbomax.com/dotcom/img/hbomax/apple-touch-icon.png"),
    (
        "primevideo",
        "https://m.media-amazon.com/images/G/01/digital/video/DVUI/favicons/apple-touch-icon-144x144.png",
    ),
    ("twitch", "https://www.twitch.tv/apple-touch-icon.png"),
];

/// The kept logo of a service, fetched first if `ask` and there is none yet.
pub fn logo(key: &str, url: &str, ask: bool) -> Option<ColorImage> {
    if cfg!(test) {
        return None;
    }
    let folder = crate::model::data_dir().join("logos");
    let kept = folder.join(key);
    if ask && !kept.is_file() {
        std::fs::create_dir_all(&folder).ok()?;
        // Under another name until it is whole.
        let part = folder.join(format!("{key}.part"));
        let done = std::process::Command::new("curl")
            .args(["-fsSL", "--proto", "=https", "--proto-redir", "=https"])
            .args(["--max-time", "20", "--max-filesize", "1000000", "-o"])
            .arg(&part)
            .arg(url)
            .stdin(std::process::Stdio::null())
            .status()
            .ok()?;
        if !done.success() || read(&part).and_then(|b| decode(&b)).is_none() {
            let _ = std::fs::remove_file(&part);
            return None;
        }
        std::fs::rename(&part, &kept).ok()?;
    }
    decode(&read(&kept)?)
}

/// PNG or JPEG.
fn decode(bytes: &[u8]) -> Option<ColorImage> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = image.thumbnail(SIZE, SIZE).into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

pub fn load(app: &AppEntry) -> Option<ColorImage> {
    let bytes = if cfg!(target_os = "macos") {
        let Target::Path(bundle) = &app.target else {
            return None;
        };
        let file = read(&bundle_icns(bundle)?)?;
        png_in_icns(&file)?.to_vec()
    } else {
        read(&themed_png(app.icon.as_deref()?)?)?
    };
    let image = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).ok()?;
    let image = image.thumbnail(SIZE, SIZE).into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, image.as_raw()))
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    std::fs::read(path).ok()
}

/// The bundle's own icon: the usual names first, else its largest `.icns`.
fn bundle_icns(bundle: &Path) -> Option<PathBuf> {
    let resources = bundle.join("Contents/Resources");
    let own = format!("{}.icns", bundle.file_stem()?.to_string_lossy());
    for name in ["AppIcon.icns", "app.icns", "electron.icns", own.as_str()] {
        let path = resources.join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    std::fs::read_dir(resources)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "icns"))
        .max_by_key(|path| std::fs::metadata(path).map_or(0, |m| m.len()))
}

/// The smallest embedded PNG that is at least `SIZE` wide, else the largest one.
fn png_in_icns(data: &[u8]) -> Option<&[u8]> {
    let be = |at: usize| {
        let bytes = data.get(at..at.checked_add(4)?)?;
        Some(u32::from_be_bytes(bytes.try_into().ok()?))
    };
    if data.get(..4)? != b"icns" {
        return None;
    }
    let mut at = 8;
    let mut found: Vec<(u32, &[u8])> = Vec::new();
    while let Some(length) = be(at + 4) {
        let length = length as usize;
        if length < 8 {
            break;
        }
        let Some(body) = data.get(at + 8..at.saturating_add(length)) else {
            break;
        };
        if body.starts_with(b"\x89PNG") {
            if let Some(width) = body.get(16..20).and_then(|w| w.try_into().ok()) {
                found.push((u32::from_be_bytes(width), body));
            }
        }
        at += length;
    }
    found.sort_by_key(|(width, _)| (*width < SIZE, width.abs_diff(SIZE)));
    found.first().map(|(_, body)| *body)
}

/// Resolves a `.desktop` `Icon=` value: an absolute path or a theme name.
fn themed_png(icon: &str) -> Option<PathBuf> {
    if icon.starts_with('/') {
        return icon.ends_with(".png").then(|| PathBuf::from(icon));
    }
    if icon.contains("..") {
        return None;
    }
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share"));
    let shares = home
        .into_iter()
        .chain(["/usr/local/share", "/usr/share"].iter().map(PathBuf::from));
    for share in shares {
        for size in ["256x256", "192x192", "128x128", "96x96", "64x64", "48x48"] {
            let path = share.join(format!("icons/hicolor/{size}/apps/{icon}.png"));
            if path.is_file() {
                return Some(path);
            }
        }
        let path = share.join(format!("pixmaps/{icon}.png"));
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icns(entries: &[&[u8]]) -> Vec<u8> {
        let mut out = b"icns\0\0\0\0".to_vec();
        for body in entries {
            out.extend(b"ic08");
            out.extend((body.len() as u32 + 8).to_be_bytes());
            out.extend(*body);
        }
        out
    }

    fn png(width: u32) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        out.extend(width.to_be_bytes());
        out
    }

    #[test]
    fn picks_the_png_closest_above_the_wanted_size() {
        let (small, right, big) = (png(32), png(256), png(1024));
        let file = icns(&[&small, &big, b"not a png", &right]);
        assert_eq!(png_in_icns(&file), Some(right.as_slice()));
    }

    #[test]
    fn broken_files_are_ignored() {
        assert_eq!(png_in_icns(b""), None);
        assert_eq!(png_in_icns(b"icns\0\0\0\0ic08\xff\xff\xff\xff"), None);
        assert_eq!(png_in_icns(b"icns\0\0\0\0ic08\0\0\0\0"), None);
    }
}
