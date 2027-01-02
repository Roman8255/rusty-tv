//! Types shared by the TV UI, the web remote server and system input.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};

/// TCP port for the web remote. `RUSTY_TV_PORT` overrides it.
pub const DEFAULT_PORT: u16 = 6767;

/// Ports offered in Settings.
pub const PORTS: [u16; 4] = [DEFAULT_PORT, 8080, 8787, 9000];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
    Home,
    Backspace,
    Tab,
    Space,
    /// Open the search panel.
    Search,
    /// Open the list of running apps.
    Apps,
    /// Open the options of the selected app.
    Menu,
    VolumeUp,
    VolumeDown,
    Mute,
    PlayPause,
    NextTrack,
    PrevTrack,
}

impl Key {
    /// Volume and playback keys belong to the whole computer, not to the hub.
    pub fn is_media(self) -> bool {
        matches!(
            self,
            Key::VolumeUp
                | Key::VolumeDown
                | Key::Mute
                | Key::PlayPause
                | Key::NextTrack
                | Key::PrevTrack
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

/// One thing a phone asked the TV to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Remote {
    Key(Key),
    Text(String),
    /// Relative pointer movement in pixels.
    Move {
        dx: f32,
        dy: f32,
    },
    Click(Button),
    /// Put the pointer at this place on the screen (0..1 each way), and click.
    Tap {
        x: f32,
        y: f32,
        button: Option<Button>,
    },
    /// Scroll in pixels of finger travel; positive `dy` = finger moved down.
    Scroll {
        dx: f32,
        dy: f32,
    },
    ToggleFullscreen,
    AddApp {
        name: String,
        url: String,
    },
    /// Show a web page on the TV.
    OpenLink(String),
    /// Put text on the computer's clipboard.
    Clipboard(String),
    /// Show a note on the TV.
    Message(String),
    /// A file from the phone was saved here.
    File(PathBuf),
    /// A new wallpaper was uploaded and saved at this path.
    Wallpaper(PathBuf),
}

/// Ends a running server.
#[derive(Debug, Default)]
pub struct Stop {
    /// Set, followed by one connection to the port.
    pub asked: AtomicBool,
    /// Set by the server once the port is free again.
    pub done: AtomicBool,
}

/// Whether a text field is open on the TV, told to every connected phone.
#[derive(Debug, Default)]
pub struct Fields(Mutex<FieldState>);

#[derive(Debug, Default)]
struct FieldState {
    /// In a launched app.
    app: bool,
    /// On the home screen.
    home: bool,
    phones: Vec<(u64, crate::games::Outbox)>,
    last: u64,
}

impl Fields {
    fn state(&self) -> MutexGuard<'_, FieldState> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn change(&self, set: impl FnOnce(&mut FieldState)) {
        let mut state = self.state();
        let before = state.app || state.home;
        set(&mut state);
        let open = state.app || state.home;
        if open != before {
            for (_, phone) in &state.phones {
                let _ = phone.try_send(field_message(open));
            }
        }
    }

    /// Only the Wayland kiosk can tell.
    #[cfg(any(target_os = "linux", test))]
    pub fn app(&self, open: bool) {
        self.change(|s| s.app = open);
    }

    pub fn home(&self, open: bool) {
        self.change(|s| s.home = open);
    }

    /// A phone that was away may have missed a field closing. One that is still
    /// open is not news: whoever holds the phone chose the tab it shows.
    pub fn join(&self, phone: crate::games::Outbox) -> u64 {
        let mut state = self.state();
        if !state.app && !state.home {
            let _ = phone.try_send(field_message(false));
        }
        state.last += 1;
        let id = state.last;
        state.phones.push((id, phone));
        id
    }

    pub fn leave(&self, id: u64) {
        self.state().phones.retain(|(phone, _)| *phone != id);
    }
}

fn field_message(open: bool) -> String {
    format!(r#"{{"t":"field","open":{open}}}"#)
}

/// How a phone reaches this TV.
#[derive(Debug, Clone)]
pub struct ServerInfo {
    /// LAN IPv4 address, e.g. "192.168.0.10".
    pub ip: String,
    pub port: u16,
    pub stop: Arc<Stop>,
    /// Set to refuse the live view.
    pub live_off: Arc<AtomicBool>,
    pub fields: Arc<Fields>,
    /// Full URL including the pairing token; this goes into the QR code.
    pub pair_url: String,
    /// Code to type when the address is entered by hand.
    pub pin: String,
    /// The games board, for a browser on this computer only.
    pub games_url: String,
    /// Lets the home screen choose a game on the board.
    pub room: std::sync::Arc<std::sync::Mutex<crate::games::Room>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// App ids, most recent first.
    pub recent: Vec<String>,
    pub wallpaper: Option<PathBuf>,
    /// Index into the accent colours; 0 is orange.
    pub accent: usize,
    /// Interface size in percent; 0 means 100.
    pub scale: u32,
    pub clock_12h: bool,
    pub hide_recent: bool,
    /// Everything jumps instead of gliding.
    pub no_animations: bool,
    pub start_fullscreen: bool,
    /// No asking GitHub for newer releases.
    pub no_update_check: bool,
    /// Paired devices cannot see the screen.
    pub no_live_view: bool,
    /// Port of the web remote; 0 means `DEFAULT_PORT`.
    pub port: u16,
    /// App ids shown first, in this order.
    pub favorites: Vec<String>,
    /// App ids left off the home screen.
    pub hidden: Vec<String>,
    /// App ids opened as on a computer, though they have a television version.
    pub desktop_apps: Vec<String>,
    /// Web apps added from the phone.
    pub web_apps: Vec<WebApp>,
    /// Start with the computer.
    pub autostart: bool,
    /// Minutes until the screensaver; 0 is off.
    pub screensaver: u32,
    pub gamepad: bool,
    /// The TV's own remote, over HDMI.
    pub cec: bool,
    /// Which profile is in use; its lists are the ones above.
    pub profile: usize,
    /// The lists of the other profiles.
    pub others: Vec<Profile>,
    pub kids: bool,
    pub parent_pin: Option<String>,
    /// How much later than the picture the sound arrives, in milliseconds.
    pub audio_offset_ms: i32,
    pub eq: crate::eq::Settings,
    /// App ids that open only after the parent PIN, in every profile.
    pub locked: Vec<String>,
    pub theme: usize,
}

pub const PROFILES: usize = 3;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub favorites: Vec<String>,
    pub hidden: Vec<String>,
    pub recent: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebApp {
    pub name: String,
    pub url: String,
}

/// Interface sizes offered in Settings, in percent.
pub const SCALES: [u32; 6] = [80, 90, 100, 110, 120, 130];

impl Config {
    pub fn port(&self) -> u16 {
        if self.port == 0 {
            DEFAULT_PORT
        } else {
            self.port
        }
    }

    pub fn load() -> Self {
        std::fs::read(data_dir().join("config.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let dir = data_dir();
        if std::fs::create_dir_all(&dir).is_ok() {
            if let Ok(json) = serde_json::to_vec_pretty(self) {
                let _ = std::fs::write(dir.join("config.json"), json);
            }
        }
    }
}

/// Set `RUSTY_TV_DEMO=1` to show made-up apps and a made-up address, so pictures of
/// the app never contain anything about the computer they were drawn on.
pub fn demo() -> bool {
    cfg!(test) || std::env::var_os("RUSTY_TV_DEMO").is_some()
}

/// Where config and the uploaded wallpaper live.
pub fn data_dir() -> PathBuf {
    // Tests must never touch the real settings.
    if cfg!(test) {
        return std::env::temp_dir().join(format!("rusty-tv-test-{}", std::process::id()));
    }
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("rusty-tv")
}
