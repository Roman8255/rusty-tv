//! Finds newer releases on GitHub and puts them in the place of this program.
//!
//! The work is left to `curl` and `tar`, which Linux, macOS and Windows 10 ship,
//! so no TLS library is built in. An archive is only used when its SHA-256 is the
//! one listed in the release's `SHA256SUMS` and the program in it reports the
//! expected version.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// How often a running TV asks again.
const EVERY: Duration = Duration::from_secs(2 * 60 * 60);
/// Debug builds only: a stand-in for the repository, to try an update against a local server.
const TEST_URL: &str = "RUSTY_TV_UPDATE_URL";

/// The program to start again once this one has closed.
static RESTART: OnceLock<PathBuf> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Nothing newer than this program.
    Current,
    Available(String),
    CheckFailed,
    /// The new program is in place.
    Installed,
    InstallFailed(String),
}

enum Ask {
    Check,
    Install(String),
    Automatic(bool),
}

pub struct Updater {
    ask: Sender<Ask>,
    pub events: Receiver<Event>,
}

impl Updater {
    /// `None` in debug builds, which must not overwrite what was just compiled,
    /// unless a test server is named.
    pub fn start(automatic: bool, wake: Arc<dyn Fn() + Send + Sync>) -> Option<Self> {
        let base = base_url()?;
        // Read now: once replaced, Linux no longer knows the path.
        let program = std::env::current_exe().ok()?;
        // Left over from an update on Windows, where a running program cannot be removed.
        let _ = std::fs::remove_file(program.with_extension("old"));
        let (ask, asked) = mpsc::channel();
        let (tell, events) = mpsc::channel();
        std::thread::spawn(move || {
            let mut automatic = automatic;
            let mut next = automatic.then_some(Ask::Check);
            loop {
                let ask = match next.take() {
                    Some(ask) => ask,
                    None => match asked.recv_timeout(EVERY) {
                        Ok(ask) => ask,
                        Err(RecvTimeoutError::Timeout) if automatic => Ask::Check,
                        Err(RecvTimeoutError::Timeout) => continue,
                        Err(RecvTimeoutError::Disconnected) => return,
                    },
                };
                let event = match ask {
                    Ask::Automatic(on) => {
                        automatic = on;
                        continue;
                    }
                    Ask::Check => match latest(&base) {
                        Some(version) if newer(&version, CURRENT) => Event::Available(version),
                        Some(_) => Event::Current,
                        None => Event::CheckFailed,
                    },
                    Ask::Install(version) => match install(&base, &version, &program) {
                        Ok(()) => {
                            let _ = RESTART.set(program.clone());
                            Event::Installed
                        }
                        Err(why) => Event::InstallFailed(why),
                    },
                };
                if tell.send(event).is_err() {
                    return;
                }
                wake();
            }
        });
        Some(Self { ask, events })
    }

    pub fn check(&self) {
        let _ = self.ask.send(Ask::Check);
    }

    pub fn install(&self, version: &str) {
        let _ = self.ask.send(Ask::Install(version.to_string()));
    }

    pub fn set_automatic(&self, on: bool) {
        let _ = self.ask.send(Ask::Automatic(on));
    }
}

/// Starts the updated program if one was installed. Call after the window has closed.
pub fn restart() {
    let Some(program) = RESTART.get() else {
        return;
    };
    let mut command = Command::new(program);
    command.args(std::env::args_os().skip(1));
    // Replacing the process keeps its id, which the kiosk session waits on.
    #[cfg(unix)]
    let error = std::os::unix::process::CommandExt::exec(&mut command);
    #[cfg(not(unix))]
    let error = match command.spawn() {
        Ok(_) => return,
        Err(error) => error,
    };
    eprintln!("Could not restart {}: {error}", program.display());
}

fn base_url() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    if cfg!(debug_assertions) {
        return std::env::var(TEST_URL).ok();
    }
    Some(REPOSITORY.to_string())
}

fn curl() -> Command {
    let mut command = Command::new("curl");
    command.args(["-fsSL", "--retry", "2", "--connect-timeout", "15"]);
    // Release builds never follow anything but HTTPS.
    if !cfg!(debug_assertions) {
        command.args(["--proto", "=https", "--proto-redir", "=https"]);
    }
    quiet(&mut command);
    command
}

/// No console window flashing up on Windows, and nothing read from ours.
fn quiet(command: &mut Command) {
    command.stdin(Stdio::null());
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, 0x0800_0000);
}

/// The version `releases/latest` redirects to. No API, so no rate limit to share.
fn latest(base: &str) -> Option<String> {
    let nowhere = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let out = curl()
        .args(["--max-time", "30", "-o", nowhere, "-w", "%{url_effective}"])
        .arg(format!("{base}/releases/latest"))
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| tagged(&String::from_utf8_lossy(&out.stdout)))?
}

/// `…/releases/tag/v1.2.3` is version 1.2.3.
fn tagged(url: &str) -> Option<String> {
    let version = url.trim().rsplit_once("/releases/tag/v")?.1;
    numbers(version).map(|_| version.to_string())
}

/// Plain `major.minor.patch`; anything else, pre-releases included, is left alone.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.').map(|p| p.parse().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

fn newer(version: &str, than: &str) -> bool {
    matches!((numbers(version), numbers(than)), (Some(a), Some(b)) if a > b)
}

/// The name release.yml gives the build for this computer.
fn build_name() -> Option<String> {
    let arch = match std::env::consts::ARCH {
        "arm" => "armv7",
        arch @ ("x86_64" | "aarch64") => arch,
        _ => return None,
    };
    let os = match std::env::consts::OS {
        os @ ("linux" | "macos" | "windows") => os,
        _ => return None,
    };
    Some(format!("rusty-tv-{os}-{arch}"))
}

/// The checksum `SHA256SUMS` lists for a file.
fn listed<'a>(sums: &'a str, file: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (sum, name) = line.split_once(char::is_whitespace)?;
        (name.trim_start().trim_start_matches('*') == file).then_some(sum)
    })
}

fn download(url: &str, to: &Path) -> Result<(), String> {
    let done = curl()
        .args(["--max-time", "600", "-o"])
        .arg(to)
        .arg(url)
        .status()
        .map_err(|_| "curl is not installed")?;
    done.success()
        .then_some(())
        .ok_or_else(|| "The download failed".to_string())
}

/// Puts release `version` where `program` is. The old one stays until the new one has proved itself.
fn install(base: &str, version: &str, program: &Path) -> Result<(), String> {
    let name = build_name().ok_or("There is no build for this computer")?;
    let dir = program.parent().ok_or("The program has no folder")?;
    let staging = dir.join(".rusty-tv-update");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir(&staging)
        .map_err(|_| "No permission to write here. Run the installer again".to_string())?;
    let result = fetch_and_swap(base, version, &name, &staging, program);
    let _ = std::fs::remove_dir_all(&staging);
    result
}

fn fetch_and_swap(
    base: &str,
    version: &str,
    name: &str,
    staging: &Path,
    program: &Path,
) -> Result<(), String> {
    let archive = if cfg!(windows) {
        format!("{name}.zip")
    } else {
        format!("{name}.tar.gz")
    };
    let release = format!("{base}/releases/download/v{version}");
    let packed = staging.join(&archive);
    let sums = staging.join("SHA256SUMS");
    download(&format!("{release}/{archive}"), &packed)?;
    download(&format!("{release}/SHA256SUMS"), &sums)?;

    let sums = std::fs::read_to_string(sums).map_err(|_| "No checksums")?;
    let wanted = listed(&sums, &archive).ok_or("No checksum for this download")?;
    let bytes = std::fs::read(&packed).map_err(|_| "The download is unreadable")?;
    let found: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !found.eq_ignore_ascii_case(wanted) {
        return Err("The download is damaged (checksum differs)".to_string());
    }

    // The tar of Windows, not one that Git or MSYS put first on the path: only it reads zip.
    let tar = match std::env::var_os("SystemRoot") {
        Some(root) if cfg!(windows) => PathBuf::from(root).join("System32\\tar.exe"),
        _ => PathBuf::from("tar"),
    };
    let mut unpack = Command::new(tar);
    quiet(&mut unpack);
    let unpacked = unpack
        .arg("-xf")
        .arg(&packed)
        .arg("-C")
        .arg(staging)
        .status()
        .is_ok_and(|s| s.success());
    if !unpacked {
        return Err("Could not unpack the download".to_string());
    }

    let file = if cfg!(windows) {
        "rusty-tv.exe"
    } else {
        "rusty-tv"
    };
    let new = staging.join(name).join(file);
    // A wrong architecture or a missing library shows here, before anything is replaced.
    let mut ask = Command::new(&new);
    quiet(&mut ask);
    let out = ask
        .arg("--version")
        .output()
        .map_err(|_| "The new version does not run on this computer")?;
    if String::from_utf8_lossy(&out.stdout).trim() != format!("rusty-tv {version}") {
        return Err("The new version does not run on this computer".to_string());
    }
    swap(&new, program).map_err(|_| "Could not replace the program".to_string())
}

#[cfg(unix)]
fn swap(new: &Path, program: &Path) -> std::io::Result<()> {
    std::fs::rename(new, program)
}

/// A running program can be renamed here, but not overwritten.
#[cfg(not(unix))]
fn swap(new: &Path, program: &Path) -> std::io::Result<()> {
    let old = program.with_extension("old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(program, &old)?;
    std::fs::rename(new, program).inspect_err(|_| {
        let _ = std::fs::rename(&old, program);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0.0", "0.99.0"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.0.9", "0.1.0"));
        assert!(!newer("2.0.0-rc.1", "1.0.0"));
        assert!(!newer("2.0", "1.0.0"));
    }

    #[test]
    fn reads_the_version_from_where_latest_leads() {
        let url = "https://github.com/a/b/releases/tag/v1.2.3\n";
        assert_eq!(tagged(url).as_deref(), Some("1.2.3"));
        // A repository without releases.
        assert_eq!(tagged("https://github.com/a/b/releases"), None);
        assert_eq!(tagged("https://github.com/a/b/releases/tag/v1/../x"), None);
    }

    #[test]
    fn finds_the_checksum_of_one_file() {
        let sums = "aa  one.tar.gz\nbb *two.zip\n";
        assert_eq!(listed(sums, "one.tar.gz"), Some("aa"));
        assert_eq!(listed(sums, "two.zip"), Some("bb"));
        assert_eq!(listed(sums, "three"), None);
    }

    /// A whole update from a folder that stands in for the releases; curl reads `file:` too.
    #[cfg(unix)]
    #[test]
    fn installs_only_what_checks_out() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("rusty-tv-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let name = build_name().unwrap();
        let release = root.join("releases/download/v9.0.0");
        let packed = root.join("pack").join(&name);
        let bin = root.join("bin");
        for dir in [&release, &packed, &bin] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let next = "#!/bin/sh\necho rusty-tv 9.0.0\n";
        let file = packed.join("rusty-tv");
        std::fs::write(&file, next).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        let archive = release.join(format!("{name}.tar.gz"));
        let tarred = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(root.join("pack"))
            .arg(&name)
            .status()
            .unwrap();
        assert!(tarred.success());

        let program = bin.join("rusty-tv");
        std::fs::write(&program, "old").unwrap();
        let base = format!("file://{}", root.display());
        let sums = release.join("SHA256SUMS");
        let listing = |sum: &str| std::fs::write(&sums, format!("{sum}  {name}.tar.gz\n")).unwrap();
        let read = || std::fs::read_to_string(&program).unwrap();

        // Damaged, and missing altogether: the old program stays.
        listing(&"0".repeat(64));
        assert!(install(&base, "9.0.0", &program).is_err());
        assert!(install(&base, "9.9.9", &program).is_err());
        assert_eq!(read(), "old");

        let good: String = Sha256::digest(std::fs::read(&archive).unwrap())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        listing(&good);
        assert_eq!(install(&base, "9.0.0", &program), Ok(()));
        assert_eq!(read(), next);
        // Nothing is left beside it.
        assert_eq!(std::fs::read_dir(&bin).unwrap().count(), 1);

        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o555)).unwrap();
        assert!(install(&base, "9.0.0", &program).is_err());
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
}
