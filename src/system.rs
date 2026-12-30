//! Things asked of the operating system. Each command is built by a function of
//! its own, so that tests can read it without ever running it.
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub type Line = Vec<String>;

fn line(parts: &[&str]) -> Line {
    parts.iter().map(|p| p.to_string()).collect()
}

/// Starts a command and forgets it. Never does anything in tests.
pub fn run(command: &[String]) -> io::Result<()> {
    if cfg!(test) {
        return Ok(());
    }
    let (program, args) = command
        .split_first()
        .ok_or_else(|| io::Error::other("nothing to run"))?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Opens a file or a settings page with whatever the system uses for it.
pub fn open(what: &str) -> Line {
    if cfg!(target_os = "macos") {
        line(&["open", what])
    } else if cfg!(windows) {
        line(&["explorer", what])
    } else {
        line(&["xdg-open", what])
    }
}

/// A desktop notification, for when Rusty TV is behind another window.
pub fn notify(text: &str) -> Option<Line> {
    if cfg!(target_os = "macos") {
        // The text is an argument, never part of the script.
        Some(line(&[
            "osascript",
            "-e",
            "on run argv",
            "-e",
            "display notification (item 1 of argv) with title \"Rusty TV\"",
            "-e",
            "end run",
            text,
        ]))
    } else if cfg!(windows) {
        None
    } else {
        Some(line(&["notify-send", "--", "Rusty TV", text]))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Network,
    Display,
}

/// The system's own settings page; Rusty TV does not change these itself.
pub fn settings_panel(panel: Panel) -> Line {
    let network = panel == Panel::Network;
    if cfg!(target_os = "macos") {
        open(if network {
            "x-apple.systempreferences:com.apple.Network-Settings.extension"
        } else {
            "x-apple.systempreferences:com.apple.Displays-Settings.extension"
        })
    } else if cfg!(windows) {
        open(if network {
            "ms-settings:network"
        } else {
            "ms-settings:display"
        })
    } else {
        let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE"));
        match (kde, network) {
            (true, true) => line(&["systemsettings", "kcm_networkmanagement"]),
            (true, false) => line(&["systemsettings", "kcm_kscreen"]),
            (false, true) => line(&["gnome-control-center", "network"]),
            (false, false) => line(&["gnome-control-center", "display"]),
        }
    }
}

/// The hardware address of the interface that has `ip`, from `ifconfig` or
/// `ip -o addr` followed by `ip -o link` output.
fn mac_from_ifconfig(text: &str, ip: &str) -> Option<String> {
    let mut mac = None;
    for row in text.lines() {
        if !row.starts_with(char::is_whitespace) {
            mac = None;
        }
        let mut words = row.split_whitespace();
        match (words.next(), words.next()) {
            (Some("ether"), Some(address)) => mac = Some(address.to_string()),
            (Some("inet"), Some(address)) if address == ip => return mac,
            _ => {}
        }
    }
    None
}

/// What a Wake-on-LAN app needs to know about this computer.
pub fn mac_address(ip: &str) -> Option<String> {
    if crate::model::demo() {
        return Some("02:00:00:00:00:00".to_string());
    }
    let output = |program: &str, args: &[&str]| {
        let out = Command::new(program).args(args).output().ok()?;
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    };
    if cfg!(target_os = "macos") {
        mac_from_ifconfig(&output("ifconfig", &[])?, ip)
    } else if cfg!(windows) {
        let text = output("getmac", &["/fo", "csv", "/nh"])?;
        let first = text.lines().find(|l| !l.contains("disconnected"))?;
        Some(first.split(',').next()?.trim_matches('"').replace('-', ":"))
    } else {
        let addresses = output("ip", &["-o", "-4", "addr"])?;
        let name = addresses
            .lines()
            .find(|l| l.contains(&format!(" {ip}/")))?
            .split_whitespace()
            .nth(1)?;
        let mac = std::fs::read_to_string(format!("/sys/class/net/{name}/address")).ok()?;
        Some(mac.trim().to_string())
    }
}

/// Receivers that take video or music sent from a phone, if installed:
/// UxPlay for AirPlay and gmediarender for DLNA.
pub fn receivers() -> [Line; 2] {
    [
        line(&["uxplay", "-n", "Rusty TV", "-fs"]),
        line(&["gmediarender", "-f", "Rusty TV"]),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Sleep,
    Restart,
    ShutDown,
}

impl Power {
    pub fn name(self) -> &'static str {
        match self {
            Power::Sleep => "Sleep",
            Power::Restart => "Restart",
            Power::ShutDown => "Shut down",
        }
    }
}

pub fn power(what: Power) -> Line {
    if cfg!(target_os = "macos") {
        let verb = match what {
            Power::Sleep => "sleep",
            Power::Restart => "restart",
            Power::ShutDown => "shut down",
        };
        let script = format!("tell application \"System Events\" to {verb}");
        line(&["osascript", "-e", &script])
    } else if cfg!(windows) {
        match what {
            Power::Sleep => line(&["rundll32", "powrprof.dll,SetSuspendState", "0,1,0"]),
            Power::Restart => line(&["shutdown", "/r", "/t", "0"]),
            Power::ShutDown => line(&["shutdown", "/s", "/t", "0"]),
        }
    } else {
        let verb = match what {
            Power::Sleep => "suspend",
            Power::Restart => "reboot",
            Power::ShutDown => "poweroff",
        };
        line(&["systemctl", verb])
    }
}

/// The file that makes the desktop start Rusty TV after logging in.
/// Windows keeps this in the registry instead.
pub fn autostart_file() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(test) {
        return Some(crate::model::data_dir().join("autostart-entry"));
    }
    if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/LaunchAgents/tv.rusty.plist"))
    } else if cfg!(windows) {
        None
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|h| h.join(".config")))
            .map(|c| c.join("autostart/rusty-tv.desktop"))
    }
}

fn autostart_text(exe: &Path, mac: bool) -> String {
    let exe = exe.to_string_lossy();
    if mac {
        let exe = exe
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
             \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\"><dict>\n\
             <key>Label</key><string>tv.rusty</string>\n\
             <key>ProgramArguments</key><array><string>{exe}</string>\
             <string>--fullscreen</string></array>\n\
             <key>RunAtLoad</key><true/>\n\
             </dict></plist>\n"
        )
    } else {
        let exe = exe.replace('\\', "\\\\").replace('"', "\\\"");
        format!(
            "[Desktop Entry]\nType=Application\nName=Rusty TV\n\
             Exec=\"{exe}\" --fullscreen\nX-GNOME-Autostart-enabled=true\n"
        )
    }
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

fn autostart_registry(exe: &Path, on: bool) -> Line {
    if on {
        let value = format!("\"{}\" --fullscreen", exe.display());
        line(&["reg", "add", RUN_KEY, "/v", "RustyTV", "/d", &value, "/f"])
    } else {
        line(&["reg", "delete", RUN_KEY, "/v", "RustyTV", "/f"])
    }
}

/// Turns starting with the computer on or off.
pub fn set_autostart(on: bool) -> io::Result<()> {
    let exe = std::env::current_exe()?;
    let Some(file) = autostart_file() else {
        return run(&autostart_registry(&exe, on));
    };
    if !on {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(file, autostart_text(&exe, cfg!(target_os = "macos")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hardware_address_belongs_to_the_right_interface() {
        let text = "lo0: flags\n\tinet 127.0.0.1\nen0: flags\n\tether aa:bb:cc:dd:ee:ff\n\
                    \tinet 192.168.1.50 netmask\n";
        assert_eq!(
            mac_from_ifconfig(text, "192.168.1.50").as_deref(),
            Some("aa:bb:cc:dd:ee:ff")
        );
        assert_eq!(mac_from_ifconfig(text, "127.0.0.1"), None);
    }

    #[test]
    fn power_commands_differ_and_name_a_program() {
        let all = [Power::Sleep, Power::Restart, Power::ShutDown].map(power);
        assert!(all.iter().all(|c| c.len() >= 2));
        assert!(all[0] != all[1] && all[1] != all[2]);
    }

    #[test]
    fn autostart_entries_quote_the_program() {
        let exe = Path::new("/opt/My TV & co/rusty-tv");
        assert!(autostart_text(exe, true).contains("My TV &amp; co/rusty-tv</string>"));
        assert!(autostart_text(exe, false).contains("Exec=\"/opt/My TV & co/rusty-tv\""));
        assert_eq!(autostart_registry(exe, false)[1], "delete");
    }
}
