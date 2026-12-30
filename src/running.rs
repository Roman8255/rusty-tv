//! Apps opened from Rusty TV: whether they still run, bringing one forward and
//! closing it. External tools are used, never a shell.
use crate::apps::escape_regex;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

pub enum Process {
    /// Started by us directly, so it can be watched and ended.
    Child(Child),
    /// A macOS app, which `open` starts on our behalf.
    Bundle(PathBuf),
    /// A made-up entry for the README pictures.
    Demo,
    /// Handed to something we cannot follow, such as the default browser.
    Unknown,
}

fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Runs a helper in the background and reaps it.
fn run(mut command: Command) -> std::io::Result<()> {
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn bundle_pattern(bundle: &Path) -> String {
    format!(
        "^{}/Contents/MacOS/",
        escape_regex(&bundle.to_string_lossy())
    )
}

impl Process {
    pub fn is_running(&mut self) -> bool {
        match self {
            Process::Child(child) => matches!(child.try_wait(), Ok(None)),
            Process::Bundle(bundle) => quiet("pgrep")
                .arg("-f")
                .arg(bundle_pattern(bundle))
                .status()
                .is_ok_and(|s| s.success()),
            Process::Demo => true,
            Process::Unknown => false,
        }
    }

    /// Brings the app's window to the front.
    pub fn raise(&self) -> std::io::Result<()> {
        match self {
            Process::Bundle(bundle) => {
                let mut c = quiet("open");
                c.arg(bundle);
                run(c)
            }
            Process::Child(child) if cfg!(target_os = "macos") => {
                let mut c = quiet("osascript");
                c.arg("-e").arg(format!(
                    "tell application \"System Events\" to set frontmost of \
                     (first process whose unix id is {}) to true",
                    child.id()
                ));
                run(c)
            }
            Process::Child(child) if !cfg!(windows) => {
                let mut c = quiet("xdotool");
                c.args(["search", "--onlyvisible", "--pid"])
                    .arg(child.id().to_string())
                    .arg("windowactivate");
                run(c)
            }
            _ => Err(std::io::ErrorKind::Unsupported.into()),
        }
    }

    /// Asks the app to quit, the polite way, so that it can still save.
    pub fn close(&self) -> std::io::Result<()> {
        match self {
            Process::Bundle(bundle) => {
                // The path reaches the script as an argument, not as source.
                let mut c = quiet("osascript");
                c.args([
                    "-e",
                    "on run argv",
                    "-e",
                    "tell application (item 1 of argv) to quit",
                    "-e",
                    "end run",
                ])
                .arg(bundle);
                run(c)
            }
            Process::Child(child) => {
                let id = child.id().to_string();
                let c = if cfg!(windows) {
                    let mut c = quiet("taskkill");
                    c.args(["/T", "/PID", &id]);
                    c
                } else {
                    let mut c = quiet("kill");
                    c.args(["-TERM", &id]);
                    c
                };
                run(c)
            }
            _ => Ok(()),
        }
    }
}
