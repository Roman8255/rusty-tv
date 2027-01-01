//! Built-in web apps and installed native apps.
//!
//! Platform differences use `cfg!` rather than `#[cfg]` so every branch is
//! type-checked everywhere. Nothing is ever launched through a shell.
use crate::running::Process;
use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[derive(Debug, Clone)]
pub struct AppEntry {
    /// Stable id, stored in `Config::recent`.
    pub id: String,
    pub name: String,
    pub target: Target,
    /// `Icon=` of a Linux `.desktop` file.
    pub icon: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Target {
    Web(String),
    /// A macOS `.app` bundle or a Windows `.lnk` shortcut.
    Path(PathBuf),
    /// Program and arguments from a Linux `.desktop` file.
    Exec(Vec<String>),
}

/// Id prefix of add-ons.
const ADDON: &str = "addon:";

/// Where add-ons are read from. Only someone with access to this computer can
/// put one there: the phone cannot.
pub fn addons_dir() -> PathBuf {
    crate::model::data_dir().join("addons")
}

/// `{"name": "...", "url": "https://..."}` or `{"name": "...", "command": ["prog", "arg"]}`
#[derive(serde::Deserialize)]
struct Addon {
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    command: Vec<String>,
}

fn parse_addon(file: &str, text: &str) -> Option<AppEntry> {
    let addon: Addon = serde_json::from_str(text).ok()?;
    let target = match addon.url {
        Some(url) if url.starts_with("https://") || url.starts_with("http://") => Target::Web(url),
        None if !addon.command.is_empty() => Target::Exec(addon.command),
        _ => return None,
    };
    Some(AppEntry {
        id: format!("{ADDON}{file}"),
        name: addon.name,
        target,
        icon: None,
    })
}

/// Every readable add-on, by file name.
pub fn addons(dir: &Path) -> Vec<AppEntry> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    files.sort();
    files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter_map(|p| {
            let file = p.file_stem()?.to_string_lossy();
            let safe: String = file.chars().filter(|c| c.is_alphanumeric()).collect();
            parse_addon(&safe, &std::fs::read_to_string(p).ok()?)
        })
        .collect()
}

/// Id prefix of web apps the user added.
pub const CUSTOM: &str = "custom:";

/// Stable for an address and safe as a folder name.
pub fn custom_id(url: &str) -> String {
    // FNV-1a.
    let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{CUSTOM}{hash:016x}")
}

pub fn web(name: &str, url: &str) -> AppEntry {
    AppEntry {
        id: custom_id(url),
        name: name.to_string(),
        target: Target::Web(url.to_string()),
        icon: None,
    }
}

/// The party games; its address comes from the running server.
pub const GAMES: &str = "web:games";

/// YouTube made for a sofa: large tiles, driven with arrows, OK and Back.
const YOUTUBE_TV: &str = "https://www.youtube.com/tv";
/// The page sends ordinary computers back to the desktop site, so it is told
/// that a television is asking. An Android TV, because for most others it moves
/// through its rows in jumps, without animation.
const TV_BROWSER: &str = "Mozilla/5.0 (Linux; Android 12; SHIELD Android TV) \
                          Cobalt/23.lts.7.309996-gold (unlike Gecko) v8/8.8.278.8-jit gles \
                          Starboard/14, Android TV";

/// TV and streaming services without a drawn logo: their tile is their name on
/// their colour. Key, name, address, colour.
const SERVICES: &[(&str, &str, &str, [u8; 3])] = &[
    (
        "orangetv",
        "Orange TV",
        "https://tv.orange.sk",
        [222, 100, 0],
    ),
    ("magio", "Magio GO", "https://www.magiogo.sk", [206, 0, 110]),
    ("jojplay", "JOJ Play", "https://play.joj.sk", [196, 30, 44]),
    (
        "stvr",
        "STVR",
        "https://www.stvr.sk/televizia/archiv",
        [20, 80, 160],
    ),
    ("antiktv", "Antik TV", "https://web.antik.sk", [0, 122, 92]),
    ("o2tv", "O2 TV", "https://www.o2tv.sk", [0, 40, 130]),
    (
        "disneyplus",
        "Disney+",
        "https://www.disneyplus.com",
        [17, 60, 207],
    ),
    ("hbomax", "HBO Max", "https://www.hbomax.com", [86, 30, 170]),
    (
        "primevideo",
        "Prime Video",
        "https://www.primevideo.com",
        [0, 120, 170],
    ),
    ("twitch", "Twitch", "https://www.twitch.tv", [145, 70, 255]),
];

/// The tile colour of one of `SERVICES`.
pub fn service_color(id: &str) -> Option<[u8; 3]> {
    let key = id.strip_prefix("web:")?;
    SERVICES.iter().find(|s| s.0 == key).map(|s| s.3)
}

/// Apps with a second face: id, name, address for a television, address for a
/// computer. The television one is used unless the settings say otherwise.
pub const VERSIONS: &[(&str, &str, &str, &str)] = &[(
    "web:youtube",
    "YouTube",
    YOUTUBE_TV,
    "https://www.youtube.com",
)];

/// Points every app with two versions at the chosen one.
pub fn choose_versions(apps: &mut [AppEntry], desktop: &[String]) {
    for app in apps {
        if let Some(&(id, _, tv, computer)) = VERSIONS.iter().find(|v| v.0 == app.id) {
            let url = if desktop.iter().any(|d| d == id) {
                computer
            } else {
                tv
            };
            app.target = Target::Web(url.to_string());
        }
    }
}

pub fn builtin() -> Vec<AppEntry> {
    [
        ("games", "Hry", "games:"),
        ("youtube", "YouTube", YOUTUBE_TV),
        ("spotify", "Spotify", "https://open.spotify.com"),
        ("voyo", "Voyo", "https://voyo.markiza.sk"),
        ("netflix", "Netflix", "https://www.netflix.com"),
    ]
    .into_iter()
    .chain(SERVICES.iter().map(|&(id, name, url, _)| (id, name, url)))
    .map(|(id, name, url)| AppEntry {
        id: format!("web:{id}"),
        name: name.to_string(),
        target: Target::Web(url.to_string()),
        icon: None,
    })
    .chain(crate::ambient::Scene::all().map(|(_, key, name)| AppEntry {
        id: format!("web:{key}"),
        name: name.to_string(),
        target: Target::Web(format!("ambient:{key}")),
        icon: None,
    }))
    .collect()
}

/// Stand-ins for installed apps in demo mode.
pub fn sample() -> Vec<AppEntry> {
    [
        "Calculator",
        "Files",
        "Music",
        "Photos",
        "Settings",
        "Weather",
    ]
    .into_iter()
    .map(|name| AppEntry {
        id: format!("demo:{name}"),
        name: name.to_string(),
        target: Target::Exec(Vec::new()),
        icon: None,
    })
    .collect()
}

/// Installed native apps, sorted by name. Touches the disk: call off the UI thread.
pub fn installed() -> Vec<AppEntry> {
    let mut apps = if cfg!(target_os = "macos") {
        scan_macos()
    } else if cfg!(windows) {
        scan_windows()
    } else {
        scan_linux()
    };
    apps.sort_by_cached_key(|a| (a.name.to_lowercase(), a.id.clone()));
    let mut seen = HashSet::new();
    apps.retain(|a| a.name != "Rusty TV" && seen.insert(a.id.clone()));
    apps
}

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Collects files (or bundles) with extension `ext` below `dir`.
fn walk(dir: &Path, ext: &str, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.extension() == Some(OsStr::new(ext)) {
            out.push(path);
        } else if depth > 0 && path.is_dir() {
            walk(&path, ext, depth - 1, out);
        }
    }
}

fn path_app(prefix: &str, path: PathBuf) -> Option<AppEntry> {
    let name = path.file_stem()?.to_string_lossy().into_owned();
    Some(AppEntry {
        id: format!("{prefix}:{name}"),
        name,
        target: Target::Path(path),
        icon: None,
    })
}

fn scan_macos() -> Vec<AppEntry> {
    let mut dirs = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
    ];
    dirs.extend(env_path("HOME").map(|h| h.join("Applications")));
    let mut found = Vec::new();
    for dir in dirs {
        walk(&dir, "app", 1, &mut found);
    }
    found
        .into_iter()
        .filter_map(|p| path_app("mac", p))
        .collect()
}

fn scan_windows() -> Vec<AppEntry> {
    let mut found = Vec::new();
    for key in ["ProgramData", "APPDATA"] {
        if let Some(base) = env_path(key) {
            // One component at a time: explorer does not accept forward slashes.
            let menu = ["Microsoft", "Windows", "Start Menu", "Programs"]
                .iter()
                .fold(base, |path, part| path.join(part));
            walk(&menu, "lnk", 4, &mut found);
        }
    }
    found
        .into_iter()
        .filter_map(|p| path_app("win", p))
        .filter(|a| !a.name.to_lowercase().contains("uninstall"))
        .collect()
}

fn scan_linux() -> Vec<AppEntry> {
    let home_data =
        env_path("XDG_DATA_HOME").or_else(|| env_path("HOME").map(|h| h.join(".local/share")));
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_string());
    let dirs = home_data
        .into_iter()
        .chain(system.split(':').map(PathBuf::from));

    // The first file with a given desktop id wins, even when it hides the app.
    let mut ids = HashSet::new();
    let mut apps = Vec::new();
    for dir in dirs {
        let root = dir.join("applications");
        let mut files = Vec::new();
        walk(&root, "desktop", 3, &mut files);
        for file in files {
            let Ok(relative) = file.strip_prefix(&root) else {
                continue;
            };
            let id = relative.to_string_lossy().replace('/', "-");
            if !ids.insert(id.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            if let Some((name, argv)) = parse_desktop(&text) {
                apps.push(AppEntry {
                    id: format!("desktop:{id}"),
                    name,
                    target: Target::Exec(argv),
                    icon: desktop_icon(&text),
                });
            }
        }
    }
    apps
}

/// The `Icon=` value of the main section.
fn desktop_icon(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix("Icon="))
        .map(|value| value.trim().to_string())
}

/// Returns name and command line of a launchable `.desktop` file.
fn parse_desktop(text: &str) -> Option<(String, Vec<String>)> {
    let (mut name, mut exec, mut kind) = (None, None, None);
    let mut in_entry = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Name" => name = Some(value.to_string()),
            "Exec" => exec = Some(value),
            "Type" => kind = Some(value),
            "NoDisplay" | "Hidden" | "Terminal" if value == "true" => return None,
            _ => {}
        }
    }
    if kind != Some("Application") {
        return None;
    }
    let argv = parse_exec(exec?);
    if argv.is_empty() {
        return None;
    }
    Some((name?, argv))
}

/// Splits an `Exec` value into arguments, honouring quotes and dropping field codes.
fn parse_exec(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut started) = (false, false);
    let mut chars = exec.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    current.push(next);
                    started = true;
                }
            }
            '%' => {
                // `%%` is a literal percent; other codes stand for files we do not pass.
                if chars.next() == Some('%') {
                    current.push('%');
                    started = true;
                }
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args
}

/// How Chromium names an `--app=url` window on Wayland: `chrome-` and the host,
/// then the path with its slashes turned into underscores.
#[cfg(any(target_os = "linux", test))]
pub fn window_name(url: &str) -> Option<String> {
    let rest = url.split_once("//")?.1;
    let rest = rest.split(['?', '#']).next()?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.split(':').next()?;
    Some(format!("chrome-{host}__{}-", path.replace('/', "_")))
}

/// A Chromium-based browser that supports `--app`. Chrome and Edge come first
/// because Chromium usually lacks the DRM that Netflix and Spotify need.
fn chromium() -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = if cfg!(target_os = "macos") {
        let roots = [
            Some(PathBuf::from("/Applications")),
            env_path("HOME").map(|h| h.join("Applications")),
        ];
        ["Google Chrome", "Microsoft Edge", "Chromium"]
            .iter()
            .flat_map(|n| {
                roots
                    .iter()
                    .flatten()
                    .map(move |r| r.join(format!("{n}.app/Contents/MacOS/{n}")))
            })
            .collect()
    } else if cfg!(windows) {
        let roots = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"].map(env_path);
        [
            "Google/Chrome/Application/chrome.exe",
            "Microsoft/Edge/Application/msedge.exe",
            "Chromium/Application/chrome.exe",
        ]
        .iter()
        .flat_map(|exe| roots.iter().flatten().map(move |r| r.join(exe)))
        .collect()
    } else {
        let path = std::env::var_os("PATH").unwrap_or_default();
        [
            "google-chrome",
            "google-chrome-stable",
            "microsoft-edge",
            "chromium",
            "chromium-browser",
        ]
        .iter()
        .flat_map(|exe| std::env::split_paths(&path).map(move |d| d.join(exe)))
        .collect()
    };
    candidates.into_iter().find(|p| p.is_file())
}

fn spawn(mut command: Command) -> std::io::Result<Child> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// For a helper that only passes the request on: reap it and forget it.
fn hand_over(command: Command) -> std::io::Result<()> {
    let mut child = spawn(command)?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Makes a path usable as a literal in a `pgrep` pattern.
pub fn escape_regex(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            let special = "\\.^$|?*+()[]{}".contains(c);
            special.then_some('\\').into_iter().chain([c])
        })
        .collect()
}

/// A browser of its own for each web app. Only a fresh browser process obeys
/// `--start-fullscreen`, and owning it lets Rusty TV close the app again.
fn web_window(browser: PathBuf, id: &str, url: &str) -> Command {
    let profile = crate::model::data_dir()
        .join("browser")
        .join(id.replace(':', "-"));
    let mut data = OsString::from("--user-data-dir=");
    data.push(profile);
    let mut command = Command::new(browser);
    command
        .arg(data)
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .arg("--start-fullscreen")
        .arg(format!("--app={url}"));
    if url == YOUTUBE_TV {
        command.arg(format!("--user-agent={TV_BROWSER}"));
    }
    // Thin scrollbars that fade away, as on a Mac, which has them by itself.
    if cfg!(target_os = "linux") {
        command.arg("--enable-features=OverlayScrollbar");
    }
    // Native Wayland in the Wayland kiosk: video is much smoother than through X.
    #[cfg(target_os = "linux")]
    if let Some(display) = crate::wayland::display() {
        command
            .env("WAYLAND_DISPLAY", display)
            .arg("--ozone-platform=wayland");
    }
    command
}

pub fn launch(app: &AppEntry) -> std::io::Result<Process> {
    match &app.target {
        Target::Web(url) => match chromium() {
            Some(browser) => spawn(web_window(browser, &app.id, url)).map(Process::Child),
            None => {
                let mut c = if cfg!(target_os = "macos") {
                    Command::new("open")
                } else if cfg!(windows) {
                    let mut c = Command::new("rundll32");
                    c.arg("url.dll,FileProtocolHandler");
                    c
                } else {
                    Command::new("xdg-open")
                };
                c.arg(url);
                hand_over(c).map(|()| Process::Unknown)
            }
        },
        Target::Path(path) => {
            let mac = !cfg!(windows);
            let mut c = Command::new(if mac { "open" } else { "explorer" });
            c.arg(path);
            hand_over(c)?;
            Ok(if mac {
                Process::Bundle(path.clone())
            } else {
                Process::Unknown
            })
        }
        Target::Exec(argv) => {
            let Some((program, args)) = argv.split_first() else {
                return Err(std::io::ErrorKind::InvalidInput.into());
            };
            let mut c = Command::new(program);
            c.args(args);
            spawn(c).map(Process::Child)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_windows_as_chromium_does() {
        let name = |url| window_name(url).unwrap();
        assert_eq!(name("https://www.youtube.com"), "chrome-www.youtube.com__-");
        assert_eq!(name(YOUTUBE_TV), "chrome-www.youtube.com__tv-");
        assert_eq!(name("http://127.0.0.1:6767/tv#1"), "chrome-127.0.0.1__tv-");
        assert_eq!(name("https://a.sk/x/y?q=1"), "chrome-a.sk__x_y-");
        assert_eq!(window_name("nothing"), None);
    }

    #[test]
    fn exec_strips_field_codes_and_keeps_quotes() {
        assert_eq!(
            parse_exec(r#""/opt/My App/run" --new %U --x="a b" 100%% %f"#),
            ["/opt/My App/run", "--new", "--x=a b", "100%"]
        );
    }

    #[test]
    fn desktop_entry_is_parsed_from_its_own_group() {
        let text = "[Desktop Entry]\nType=Application\nName=Player\nName[sk]=Prehravac\n\
                    Exec=player %F\n[Desktop Action new]\nName=Other\nExec=other\n";
        let (name, argv) = parse_desktop(text).unwrap();
        assert_eq!(name, "Player");
        assert_eq!(argv, ["player"]);
    }

    #[test]
    fn hidden_and_terminal_entries_are_skipped() {
        for flag in ["NoDisplay", "Hidden", "Terminal"] {
            let text = format!("[Desktop Entry]\nType=Application\nName=A\nExec=a\n{flag}=true\n");
            assert!(parse_desktop(&text).is_none(), "{flag}");
        }
        assert!(parse_desktop("[Desktop Entry]\nType=Link\nName=A\nExec=a\n").is_none());
    }

    #[test]
    fn addons_are_web_pages_or_programs() {
        let web = parse_addon("a", r#"{"name":"A","url":"https://a.test"}"#).unwrap();
        assert_eq!(web.id, "addon:a");
        assert!(parse_addon("b", r#"{"name":"B","command":["kodi"]}"#).is_some());
        assert!(parse_addon("c", r#"{"name":"C","url":"file:///etc"}"#).is_none());
        assert!(parse_addon("d", "nonsense").is_none());
    }

    #[test]
    fn regex_characters_in_paths_are_escaped() {
        assert_eq!(escape_regex("/A (1).app"), "/A \\(1\\)\\.app");
    }
}
