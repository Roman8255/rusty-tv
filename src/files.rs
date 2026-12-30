//! Files sent from a phone: where they go and what they may be called.
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

/// Kinds Rusty TV offers to open. Anything else is only saved.
const OPENABLE: [&str; 13] = [
    "mp4", "mkv", "mov", "webm", "avi", "mp3", "m4a", "flac", "wav", "jpg", "jpeg", "png", "gif",
];

/// The folder received files are saved in.
pub fn inbox() -> PathBuf {
    if cfg!(test) {
        return crate::model::data_dir().join("inbox");
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    home.map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Downloads")
        .join("Rusty TV")
}

/// A bare file name that is safe on every system, whatever was asked for.
pub fn safe_name(wanted: &str) -> String {
    let last = wanted.rsplit(['/', '\\']).next().unwrap_or_default();
    let clean: String = last
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"|?*".contains(*c))
        .collect();
    let clean = clean.trim().trim_start_matches('.').trim_end_matches('.');
    // Keeps the ending when a long name has to be cut.
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((stem, ext)) if ext.len() <= 10 => (stem, format!(".{ext}")),
        _ => (clean, String::new()),
    };
    let stem: String = stem.chars().take(80).collect();
    // Names Windows reserves for devices.
    let upper = stem.to_ascii_uppercase();
    let device = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4 && (upper.starts_with("COM") || upper.starts_with("LPT")));
    match (stem.is_empty(), device) {
        (true, _) => format!("file{ext}"),
        (_, true) => format!("_{stem}{ext}"),
        _ => format!("{stem}{ext}"),
    }
}

/// A new file in `dir`; an existing one is never written over.
pub fn create_new(dir: &Path, name: &str) -> io::Result<(PathBuf, File)> {
    std::fs::create_dir_all(dir)?;
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) => (stem.to_string(), format!(".{ext}")),
        None => (name.to_string(), String::new()),
    };
    for n in 1..1000 {
        let path = match n {
            1 => dir.join(name),
            n => dir.join(format!("{stem} ({n}){ext}")),
        };
        match File::options().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("too many files with that name"))
}

pub fn openable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OPENABLE.iter().any(|o| e.eq_ignore_ascii_case(o)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_leave_the_folder() {
        for (wanted, got) in [
            ("../../.ssh/id_rsa", "id_rsa"),
            ("C:\\x\\film.mp4", "film.mp4"),
            (".bashrc", "bashrc"),
            ("", "file"),
            ("..", "file"),
            ("con.txt", "_con.txt"),
            ("a<b>:c?.png", "abc.png"),
        ] {
            assert_eq!(safe_name(wanted), got, "{wanted}");
        }
        let long = format!("{}.mkv", "x".repeat(300));
        assert_eq!(safe_name(&long).len(), 84);
    }

    #[test]
    fn nothing_is_overwritten() {
        let dir = crate::model::data_dir().join("overwrite");
        let (first, _) = create_new(&dir, "a.txt").unwrap();
        let (second, _) = create_new(&dir, "a.txt").unwrap();
        assert_ne!(first, second);
        assert!(second.ends_with("a (2).txt"));
        assert!(openable(Path::new("x.MP4")) && !openable(Path::new("x.sh")));
    }
}
