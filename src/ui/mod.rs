//! TV home screen.
//!
//! Everything is painted by hand: no egui widgets, so egui's own keyboard
//! focus never competes with the TV-style selection.
mod ambient;
mod draw;
mod eq;
mod film;
mod focus;
mod games;
mod gpu;
mod grid;
mod inbox;
mod kids;
mod library;
mod menu;
mod power;
mod remotes;
mod saver;
mod search;
mod settings;
mod switcher;
mod sync;
mod system;
mod update;
mod wallpaper;

use crate::ambient::Scene;
use crate::apps::{self, AppEntry};
use crate::icons;
use crate::input::Injector;
use crate::model::{self, Config, Key, Remote, ServerInfo};
use crate::running::Process;
use chrono::Timelike;
use draw::{black, white, Icon, Qr, ACCENTS, TEXT};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, ColorImage, Context, Rect, TextureHandle, ViewportCommand,
};
use focus::{Dir, Focus, APPS, GAMES, RECENT, ROWS, SETTINGS, TOP};
use menu::Menu;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The shortest time between two frames where they are paced by hand.
#[cfg(target_os = "linux")]
const FRAME: Duration = Duration::from_millis(16);
/// The window of a link sent from the phone; it is no tile of its own.
const LINK: &str = "web:link";
const MAX_RECENT: usize = 10;
/// The row itself holds only the last ones; more are kept for when one is hidden.
const SHOWN_RECENT: usize = 2;
const SCREENSHOT_AFTER: u32 = 60;

/// One card of the Settings row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tile {
    /// Opens the window with all of them.
    All,
    PhoneRemote,
    Wallpaper,
    Accent,
    Size,
    Clock,
    RecentRow,
    StartFullscreen,
    Animations,
    Port,
    AudioOffset,
    Equalizer,
    Fullscreen,
    Theme,
    Screensaver,
    Apps,
    Profile,
    Kids,
    Gamepad,
    TvRemote,
    System,
    Autostart,
    SleepTimer,
    Power,
    Updates,
    LiveView,
}

const TILES: &[(Tile, &str, Icon)] = &[
    (Tile::All, "All settings", Icon::Scale),
    (Tile::PhoneRemote, "Phone remote", Icon::Remote),
    (Tile::Wallpaper, "Wallpaper", Icon::Picture),
    (Tile::Accent, "Accent color", Icon::Color),
    (Tile::Size, "Size", Icon::Scale),
    (Tile::Clock, "Clock", Icon::Clock),
    (Tile::RecentRow, "Recent row", Icon::Recent),
    (Tile::StartFullscreen, "Start full screen", Icon::Start),
    (Tile::Animations, "Animations", Icon::Motion),
    (Tile::Port, "Port", Icon::Remote),
    (Tile::AudioOffset, "Audio offset", Icon::Motion),
    (Tile::Equalizer, "Equalizer", Icon::Motion),
    (Tile::Fullscreen, "Full screen", Icon::Fullscreen),
    (Tile::Theme, "Theme", Icon::Color),
    (Tile::Screensaver, "Screensaver", Icon::Picture),
    (Tile::Apps, "Apps", Icon::Recent),
    (Tile::Profile, "Profile", Icon::Recent),
    (Tile::Kids, "Kids mode", Icon::Start),
    (Tile::Gamepad, "Gamepad", Icon::Remote),
    (Tile::TvRemote, "TV remote (CEC)", Icon::Remote),
    (Tile::System, "System", Icon::Fullscreen),
    (Tile::Autostart, "Start with computer", Icon::Start),
    (Tile::SleepTimer, "Sleep timer", Icon::Clock),
    (Tile::Power, "Power", Icon::Power),
    (Tile::Updates, "Updates", Icon::Recent),
    (Tile::LiveView, "Live view", Icon::Remote),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Overlay {
    /// Every app in a window; `pick` is the selected one.
    AllApps {
        pick: usize,
    },
    /// All settings; `inside` tells that a setting is selected, not a section.
    Settings {
        pane: usize,
        row: usize,
        inside: bool,
    },
    /// `change` tells that "Change PIN" is selected rather than "Close".
    Pair {
        change: bool,
    },
    Search,
    Switcher,
    Menu,
    Pin(kids::Entry),
    Sync,
    Eq,
    /// The fireplace and friends, over the whole screen.
    Ambient(Scene),
    /// `yes` tells that the right button, the action, is selected.
    Update {
        yes: bool,
    },
    /// `reset` tells which of the two buttons is selected.
    Wallpaper {
        reset: bool,
    },
}

/// Starts the web remote on a port.
pub type Serve = Box<dyn Fn(u16) -> std::io::Result<ServerInfo>>;

/// A value that glides towards its target.
#[derive(Debug, Clone, Copy, Default)]
struct Glide {
    now: f32,
    target: f32,
}

impl Glide {
    /// Returns true while still moving.
    fn tick(&mut self, ease: f32, epsilon: f32) -> bool {
        self.now += (self.target - self.now) * ease;
        if (self.target - self.now).abs() < epsilon {
            self.now = self.target;
        }
        self.now != self.target
    }

    fn jump(&mut self, value: f32) {
        self.now = value;
        self.target = value;
    }
}

struct Screenshot {
    path: PathBuf,
    frames: u32,
    requested: bool,
    image: Arc<Mutex<Option<Arc<ColorImage>>>>,
}

/// Sizes derived from the window, in points.
#[derive(Clone, Copy)]
struct Layout {
    screen: Rect,
    s: f32,
    margin: f32,
    top: f32,
    tile: egui::Vec2,
    gap: f32,
    row: f32,
    /// Free space above the rows, set by `push_down`.
    lead: f32,
}

impl Layout {
    fn new(screen: Rect, percent: u32) -> Self {
        let percent = if percent == 0 {
            100
        } else {
            percent.clamp(50, 200)
        };
        let fit = (screen.width() / 1280.0).min(screen.height() / 720.0);
        let raw = fit * percent as f32 / 100.0;
        // Steps keep the number of distinct font sizes small while resizing.
        let s = (raw * 20.0).floor().max(4.0) / 20.0;
        Layout {
            screen,
            s,
            margin: 64.0 * s,
            top: 104.0 * s,
            tile: vec2(228.0, 128.0) * s,
            gap: 24.0 * s,
            row: 204.0 * s,
            lead: 0.0,
        }
    }

    /// Starts the rows lower, so that of the `rows`-th one only its title shows
    /// until the user scrolls down to it.
    fn push_down(&mut self, rows: usize) {
        let title = self.top + rows.saturating_sub(1) as f32 * self.row + 16.0 * self.s;
        self.lead = (self.screen.height() - 22.0 * self.s - title).max(0.0);
    }

    fn pitch(&self) -> f32 {
        self.tile.x + self.gap
    }
}

/// Seconds without mouse or trackpad use before the cursor hides.
const CURSOR_AFTER: f64 = 3.0;

/// Seconds without wheel movement before the view snaps.
const SNAP_AFTER: f64 = 0.12;

/// Vertical resting places: the top, each row with its title under the bar, the end.
fn snaps_y(l: &Layout, rows: usize, max_y: f32) -> impl Iterator<Item = f32> {
    let (lead, row) = (l.lead, l.row);
    std::iter::once(0.0)
        .chain((1..rows).map(move |slot| (lead + slot as f32 * row).min(max_y)))
        .chain(std::iter::once(max_y))
}

pub struct App {
    config: Config,
    remote: Receiver<Remote>,
    info: ServerInfo,
    serve: Serve,
    /// Icons of installed apps by app id, filled in as they load.
    icons: HashMap<String, TextureHandle>,
    icon_rx: Option<Receiver<(String, ColorImage)>>,
    /// When the wheel last moved, until the view has snapped into place.
    wheel: Option<(f64, Option<usize>)>,
    apps: Vec<AppEntry>,
    /// Indices into `apps` of the recently launched ones.
    recent: Vec<usize>,
    /// Positions in `apps` of the "All apps" row.
    listed: Vec<usize>,
    /// The window to reopen when what it opened is closed.
    back_to: Option<Overlay>,
    /// What has been typed into the settings window.
    settings_query: String,
    grid_query: String,
    menu: Menu,
    sync: Option<sync::Calibration>,
    controllers: remotes::Controllers,
    guard: kids::Guard,
    pin_for: kids::PinFor,
    casting: system::Casting,
    eq_filter: crate::eq::Filter,
    eq_edit: Option<eq::Editing>,
    /// When the computer goes to sleep, in egui time.
    sleep_at: Option<f64>,
    sleep_minutes: u32,
    saver: bool,
    /// The mouse button that woke the screen is still down.
    waking: bool,
    last_input: f64,
    scan: Option<Receiver<Vec<AppEntry>>>,

    focus: Focus,
    overlay: Option<Overlay>,
    /// Set when the selection moved, so that the view follows it.
    follow: bool,
    scroll_y: Glide,
    scroll_x: [Glide; ROWS],
    grow: Glide,
    last_focus: (usize, usize),
    fading: Option<((usize, usize), Glide)>,
    search: search::Search,
    switcher: switcher::Switcher,
    /// How far the panel on screen has opened, and which one it is; kept while
    /// it closes.
    popup: Glide,
    shown: Option<Overlay>,
    /// The highlight in search and in the switcher, in list positions.
    pick: Glide,
    /// Apps opened from here that may still be running, newest first.
    running: Vec<(String, Process)>,

    hub_focused: bool,
    updates: update::Updates,
    ambient: ambient::Ambient,
    /// When the last frame began, to pace frames where there is no vsync.
    #[cfg(target_os = "linux")]
    last_frame: std::time::Instant,
    injector: Option<Injector>,
    /// Where the open link window was sent, to find it again.
    #[cfg(target_os = "linux")]
    link_url: Option<String>,
    #[cfg(target_os = "linux")]
    volume: Option<std::sync::mpsc::Sender<Key>>,

    gradient: TextureHandle,
    wallpaper: Option<TextureHandle>,
    loading: Option<Receiver<Result<ColorImage, String>>>,
    qr: Option<Qr>,

    clock: (i64, String, String),
    /// When the mouse or trackpad was last used; `None` hides the cursor.
    mouse_at: Option<f64>,
    /// Width of the address button, measured when it is painted.
    address_width: f32,
    toast: Option<(String, f64)>,
    screenshot: Option<Screenshot>,
}

impl App {
    pub fn new(
        egui_ctx: &Context,
        config: Config,
        rx: Receiver<Remote>,
        info: ServerInfo,
        serve: Serve,
    ) -> Self {
        let ctx = egui_ctx.clone();
        let (tx, scan) = mpsc::channel();
        let (icon_tx, icon_rx) = mpsc::channel();
        {
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let found = if model::demo() {
                    apps::sample()
                } else {
                    let mut found = apps::addons(&apps::addons_dir());
                    found.extend(apps::installed());
                    found
                };
                // The list first; icons follow one by one.
                let _ = tx.send(found.clone());
                ctx.request_repaint();
                for app in &found {
                    if let Some(image) = icons::load(app) {
                        let _ = icon_tx.send((app.id.clone(), image));
                        ctx.request_repaint();
                    }
                }
                for &(key, url) in icons::LOGOS {
                    if let Some(image) = icons::logo(key, url, !model::demo()) {
                        let _ = icon_tx.send((format!("web:{key}"), image));
                        ctx.request_repaint();
                    }
                }
                drop(icon_tx);
                ctx.request_repaint();
            });
        }
        let screenshot = std::env::var_os("RUSTY_TV_SCREENSHOT").map(|path| Screenshot {
            path: path.into(),
            frames: 0,
            requested: false,
            image: Arc::default(),
        });
        let view = std::env::var("RUSTY_TV_SCREENSHOT_VIEW").unwrap_or_default();
        let show_settings = screenshot.is_some() && view == "settings";
        let overlay = match view.as_str() {
            "qr" if screenshot.is_some() => Some(Overlay::Pair { change: false }),
            "wallpaper" if screenshot.is_some() => Some(Overlay::Wallpaper { reset: false }),
            "allapps" if screenshot.is_some() => Some(Overlay::AllApps { pick: 1 }),
            "allsettings" if screenshot.is_some() => Some(Overlay::Settings {
                pane: 0,
                row: 1,
                inside: true,
            }),
            "update" if screenshot.is_some() => Some(Overlay::Update { yes: true }),
            scene if screenshot.is_some() => Scene::from_key(scene).map(Overlay::Ambient),
            _ => None,
        };
        let loading = config
            .wallpaper
            .clone()
            .map(|path| wallpaper::load(path, ctx.clone()));

        let mut app = App {
            remote: rx,
            apps: apps::builtin()
                .into_iter()
                .chain(config.web_apps.iter().map(|w| apps::web(&w.name, &w.url)))
                .collect(),
            recent: Vec::new(),
            listed: Vec::new(),
            menu: Menu::default(),
            back_to: None,
            settings_query: String::new(),
            grid_query: String::new(),
            sync: None,
            controllers: Default::default(),
            guard: Default::default(),
            pin_for: Default::default(),
            casting: Default::default(),
            eq_filter: Default::default(),
            eq_edit: None,
            sleep_at: None,
            sleep_minutes: 0,
            saver: false,
            waking: false,
            last_input: 0.0,
            scan: Some(scan),
            focus: Focus::new([1, 0, 1, 1, TILES.len()]),
            overlay,
            follow: true,
            scroll_y: Glide::default(),
            scroll_x: Default::default(),
            grow: Glide::default(),
            last_focus: (TOP, 0),
            fading: None,
            search: Default::default(),
            switcher: Default::default(),
            popup: Glide::default(),
            shown: None,
            pick: Glide::default(),
            running: Vec::new(),
            hub_focused: true,
            ambient: Default::default(),
            updates: if screenshot.is_some() && view.starts_with("update") {
                update::Updates::sample()
            } else {
                Default::default()
            },
            #[cfg(target_os = "linux")]
            last_frame: std::time::Instant::now(),
            injector: None,
            #[cfg(target_os = "linux")]
            link_url: None,
            #[cfg(target_os = "linux")]
            volume: crate::volume::start(),
            gradient: draw::gradient_texture(&ctx),
            wallpaper: None,
            loading,
            qr: Qr::new(&info.pair_url),
            clock: (-1, String::new(), String::new()),
            toast: None,
            mouse_at: None,
            address_width: 0.0,
            screenshot,
            config,
            info,
            serve,
            icons: HashMap::new(),
            icon_rx: Some(icon_rx),
            wheel: None,
        };
        if let Some(Overlay::Ambient(scene)) = app.overlay {
            app.open_ambient(&ctx, scene);
        }
        app.apply_controllers(&ctx);
        app.start_updates(&ctx);
        // The sound system forgets the offset when the computer restarts.
        if app.config.eq.on {
            if let Err(error) = app.eq_filter.apply(&app.config.eq) {
                eprintln!("equalizer: {error}");
            }
        }
        let offset = app.config.audio_offset_ms;
        if offset != 0 && !model::demo() {
            std::thread::spawn(move || crate::sync::apply(offset));
        }
        apps::choose_versions(&mut app.apps, &app.config.desktop_apps);
        app.refresh_apps();
        app.focus = app.home_focus();
        if app.screenshot.is_some() && view == "saver" {
            app.saver = true;
        }
        if app.screenshot.is_some() && view == "search" {
            app.open_search("s");
        }
        if app.screenshot.is_some() && view == "apps" {
            let made_up = ["web:youtube", "web:spotify", "web:voyo"];
            app.running = made_up.map(|id| (id.to_string(), Process::Demo)).into();
            app.overlay = Some(Overlay::Switcher);
        }
        if show_settings {
            app.focus.set(SETTINGS, 2);
        }
        app
    }

    fn lens(&self) -> [usize; ROWS] {
        // An empty recent row still holds its placeholder.
        let recent = if self.config.hide_recent {
            0
        } else {
            self.recent.len().max(1)
        };
        // The top bar holds the search and the address buttons, and the update card when there is one.
        [
            2 + usize::from(self.update_card()),
            recent,
            // The "All apps" card leads the row.
            self.listed.len() + 1,
            self.games().len(),
            self.tiles().len(),
        ]
    }

    /// The first real app: the placeholder is not where anyone wants to start.
    fn home_focus(&self) -> Focus {
        let mut focus = Focus::new(self.lens());
        if self.recent.is_empty() {
            focus.row = APPS;
            // The first app, not the card before it.
            focus.set(APPS, 1);
        }
        focus
    }

    fn launch(&mut self, ctx: &Context, index: usize) {
        self.back_to = None;
        let Some(app) = self.apps.get(index) else {
            return;
        };
        let id = app.id.clone();
        if !self.allowed(&id) {
            return;
        }
        if self.config.locked.contains(&id) {
            return self.ask_pin(kids::PinFor::Open(id));
        }
        self.open_unlocked(ctx, &id);
    }

    /// Opens an app, or brings it forward. The PIN has been asked for.
    fn open_unlocked(&mut self, ctx: &Context, id: &str) {
        let Some(app) = self.apps.iter().find(|a| a.id == id) else {
            return;
        };
        if !self.allowed(id) {
            return;
        }
        let now = ctx.input(|i| i.time);
        let id = app.id.clone();
        // Drawn by Rusty TV itself, so there is nothing to start.
        let scene = match &app.target {
            apps::Target::Web(url) => url.strip_prefix("ambient:").and_then(Scene::from_key),
            _ => None,
        };
        if let Some(scene) = scene {
            self.open_ambient(ctx, scene);
            return self.remember(id);
        }
        // An app that is already open comes forward instead of opening twice.
        self.running.retain_mut(|(_, process)| process.is_running());
        if self.running.iter().any(|(open, _)| *open == id) {
            self.raise(ctx, &id);
        } else {
            // Tests must never open anything.
            let opened = if cfg!(test) {
                Ok(Process::Demo)
            } else {
                let mut app = app.clone();
                if app.id == apps::GAMES {
                    app.target = apps::Target::Web(self.info.games_url.clone());
                }
                apps::launch(&app)
            };
            match opened {
                Ok(process) => {
                    self.toast = Some((format!("Opening {}", app.name), now + 3.0));
                    if !matches!(process, Process::Unknown) {
                        self.running.insert(0, (id.clone(), process));
                    }
                }
                Err(error) => {
                    self.toast = Some((format!("Could not open {}: {error}", app.name), now + 5.0));
                    return;
                }
            }
        }
        self.remember(id);
    }

    /// Puts an app first in the recent row.
    fn remember(&mut self, id: String) {
        self.config.recent.retain(|r| r != &id);
        self.config.recent.insert(0, id);
        self.config.recent.truncate(MAX_RECENT);
        self.save();
        self.refresh_apps();
        if self.focus.row == RECENT {
            self.focus.set(RECENT, 0);
        }
        self.follow = true;
    }

    /// A page sent from the phone, in a window of its own.
    fn open_link(&mut self, ctx: &Context, url: String) {
        let now = ctx.input(|i| i.time);
        if self.config.kids {
            self.toast = Some(("Not in kids mode".to_string(), now + 3.0));
            return;
        }
        let link = apps::AppEntry {
            id: LINK.into(),
            ..apps::web("Link", &url)
        };
        // Tests must never open anything.
        let opened = if cfg!(test) {
            Ok(Process::Demo)
        } else {
            apps::launch(&link)
        };
        #[cfg(target_os = "linux")]
        {
            self.link_url = Some(url.clone());
        }
        self.toast = Some(match opened {
            Ok(process) => {
                // While a link window is open, the browser hands the next one
                // to it and the new process ends: keep the one that can close it.
                self.running.retain_mut(|(_, process)| process.is_running());
                if self.running.iter().any(|(id, _)| id == LINK) {
                    reap(process);
                } else if !matches!(process, Process::Unknown) {
                    self.running.insert(0, (link.id, process));
                }
                ("Opening the link".to_string(), now + 3.0)
            }
            Err(error) => (format!("Could not open it: {error}"), now + 5.0),
        });
    }

    fn raise(&mut self, ctx: &Context, id: &str) {
        let Some((_, process)) = self.running.iter().find(|(open, _)| open == id) else {
            return;
        };
        // In the Wayland kiosk a web app's window is found by the name Chromium gives it.
        #[cfg(target_os = "linux")]
        let raised = if crate::wayland::display().is_some() {
            let url = if id == apps::GAMES {
                Some(self.info.games_url.clone())
            } else if id == LINK {
                self.link_url.clone()
            } else {
                self.apps
                    .iter()
                    .find(|a| a.id == id)
                    .and_then(|a| match &a.target {
                        apps::Target::Web(url) => Some(url.clone()),
                        _ => None,
                    })
            };
            match url.as_deref().and_then(apps::window_name) {
                Some(name) => crate::wayland::activate(|app, _| app.starts_with(&name)),
                // Other programs are X windows there, as in the X session.
                None => process.raise(),
            }
        } else {
            process.raise()
        };
        #[cfg(not(target_os = "linux"))]
        let raised = process.raise();
        if let Err(error) = raised {
            let now = ctx.input(|i| i.time);
            self.toast = Some((format!("Could not switch to it: {error}"), now + 5.0));
        }
    }

    fn toggle_fullscreen(&self, ctx: &Context) {
        let now = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(!now));
    }

    fn activate(&mut self, ctx: &Context) {
        match self.overlay {
            Some(Overlay::Search) => {
                self.search_open_pick(ctx);
                return;
            }
            Some(Overlay::AllApps { .. }) => {
                self.grid_open(ctx);
                return;
            }
            Some(Overlay::Settings { .. }) => {
                self.settings_ok(ctx);
                return;
            }
            Some(Overlay::Switcher) => {
                self.switcher_ok(ctx);
                return;
            }
            Some(Overlay::Menu) => {
                self.menu_ok(ctx);
                return;
            }
            Some(Overlay::Pin(entry)) => {
                self.pin_ok(ctx, entry);
                return;
            }
            Some(Overlay::Pair { change: true }) => {
                self.change_pin(ctx);
                return;
            }
            Some(Overlay::Ambient(scene)) => {
                self.toggle_ambient_sound(scene);
                return;
            }
            Some(Overlay::Update { yes }) => {
                self.update_ok(yes);
                return;
            }
            Some(Overlay::Wallpaper { reset: true }) => {
                self.loading = None;
                self.wallpaper = None;
                self.config.wallpaper = None;
                self.config.save();
                self.overlay = None;
                return;
            }
            Some(_) => {
                self.overlay = None;
                return;
            }
            None => {}
        }
        let col = self.focus.col();
        match self.focus.row {
            TOP if col == 0 => self.open_search(""),
            TOP if col == 1 => self.overlay = Some(Overlay::Pair { change: false }),
            TOP => self.open_update(),
            RECENT => {
                if let Some(&index) = self.recent.get(col) {
                    self.launch(ctx, index);
                } else {
                    self.focus.set(APPS, 0);
                    self.follow = true;
                }
            }
            APPS if col == 0 => self.open_grid(),
            APPS => {
                if let Some(&index) = self.listed.get(col - 1) {
                    self.launch(ctx, index);
                }
            }
            GAMES => self.open_game(ctx, col),
            SETTINGS => {
                if let Some(&tile) = self.tiles().get(col) {
                    self.open_tile(ctx, TILES[tile].0);
                }
            }
            _ => {}
        }
    }

    /// A settings card was pressed: most cycle through their values.
    fn open_tile(&mut self, ctx: &Context, tile: Tile) {
        let config = &mut self.config;
        match tile {
            Tile::All => return self.open_settings(),
            Tile::PhoneRemote => {
                self.overlay = Some(Overlay::Pair { change: false });
                return;
            }
            Tile::Wallpaper => {
                self.overlay = Some(Overlay::Wallpaper { reset: false });
                return;
            }
            Tile::Port => return self.change_port(ctx),
            Tile::AudioOffset => return self.open_sync(ctx),
            Tile::Equalizer => return self.open_eq(),
            Tile::Fullscreen => return self.toggle_fullscreen(ctx),
            Tile::Apps => return self.open_library(),
            Tile::System => return self.open_system(),
            Tile::Autostart => return self.toggle_autostart(ctx),
            Tile::SleepTimer => return self.open_sleep_timer(),
            Tile::Power => return self.open_power(),
            Tile::Updates => return self.open_update(),
            Tile::Accent => config.accent = (config.accent + 1) % ACCENTS.len(),
            Tile::Size => {
                let now = if config.scale == 0 { 100 } else { config.scale };
                let next = model::SCALES.iter().copied().find(|&s| s > now);
                config.scale = next.unwrap_or(model::SCALES[0]);
            }
            Tile::Clock => {
                config.clock_12h = !config.clock_12h;
                self.clock.0 = -1;
            }
            Tile::RecentRow => {
                config.hide_recent = !config.hide_recent;
                self.refresh_apps();
            }
            Tile::StartFullscreen => config.start_fullscreen = !config.start_fullscreen,
            Tile::Animations => config.no_animations = !config.no_animations,
            Tile::Profile => self.next_profile(),
            Tile::LiveView => config.no_live_view = !config.no_live_view,
            Tile::Kids => return self.kids_pressed(ctx),
            Tile::Gamepad => {
                config.gamepad = !config.gamepad;
                self.apply_controllers(ctx);
            }
            Tile::TvRemote => {
                config.cec = !config.cec;
                self.apply_controllers(ctx);
            }
            Tile::Theme => config.theme = (config.theme + 1) % saver::THEMES.len(),
            Tile::Screensaver => {
                let next = saver::AFTER.iter().find(|&&m| m > config.screensaver);
                config.screensaver = next.copied().unwrap_or(0);
            }
        }
        self.save();
        self.follow = true;
    }

    fn save(&self) {
        // Demo and test runs leave the real settings alone.
        if !model::demo() {
            self.config.save();
        }
    }

    /// The app under the selection, if one of the app rows has it.
    fn selected_app(&self) -> Option<usize> {
        let col = self.focus.col();
        match self.focus.row {
            RECENT => self.recent.get(col).copied(),
            APPS => col.checked_sub(1).and_then(|i| self.listed.get(i).copied()),
            _ => None,
        }
    }

    fn options(&mut self) {
        if self.overlay.is_none() && !self.config.kids {
            if let Some(index) = self.selected_app() {
                self.open_app_menu(index);
            }
        }
    }

    /// Moves the remote to the next offered port. A busy port falls through to a
    /// following one, and the top bar always shows the real number.
    fn change_port(&mut self, ctx: &Context) {
        let at = model::PORTS.iter().position(|&p| p == self.config.port());
        let next = model::PORTS[at.map_or(0, |i| (i + 1) % model::PORTS.len())];
        if model::demo() {
            return;
        }
        match (self.serve)(next) {
            Ok(info) => {
                crate::server::stop(&self.info);
                self.qr = Qr::new(&info.pair_url);
                self.info = info;
                self.config.port = next;
                self.config.save();
            }
            Err(error) => {
                let now = ctx.input(|i| i.time);
                self.toast = Some((format!("Port {next} failed: {error}"), now + 5.0));
            }
        }
    }

    /// New PIN and pairing token; paired phones are disconnected for good.
    fn change_pin(&mut self, ctx: &Context) {
        if model::demo() {
            return;
        }
        let port = self.info.port;
        crate::server::stop(&self.info);
        let started =
            crate::server::forget_pairing(&model::data_dir()).and_then(|()| (self.serve)(port));
        let now = ctx.input(|i| i.time);
        match started {
            Ok(info) => {
                self.qr = Qr::new(&info.pair_url);
                self.info = info;
                self.toast = Some(("New PIN. Pair your phones again.".to_string(), now + 4.0));
            }
            Err(error) => {
                // The old server is gone: bring one back so the remote still works.
                if let Ok(info) = (self.serve)(port) {
                    self.qr = Qr::new(&info.pair_url);
                    self.info = info;
                }
                self.toast = Some((format!("Could not change the PIN: {error}"), now + 5.0));
            }
        }
    }

    fn accent(&self) -> Color32 {
        ACCENTS[self.config.accent % ACCENTS.len()].1
    }

    fn setting_label(&self, index: usize) -> String {
        let (tile, name, _) = TILES[index];
        match self.setting_value(tile) {
            Some(value) => format!("{name}: {value}"),
            None => name.to_string(),
        }
    }

    /// What a setting is set to; `None` for those that only open something.
    fn setting_value(&self, tile: Tile) -> Option<String> {
        let c = &self.config;
        let on = |yes: bool| if yes { "On" } else { "Off" };
        let value = match tile {
            Tile::Accent => ACCENTS[c.accent % ACCENTS.len()].0.to_string(),
            Tile::Size => format!("{}%", if c.scale == 0 { 100 } else { c.scale }),
            Tile::Clock => (if c.clock_12h { "12 h" } else { "24 h" }).to_string(),
            Tile::RecentRow => on(!c.hide_recent).to_string(),
            Tile::StartFullscreen => on(c.start_fullscreen).to_string(),
            Tile::Animations => on(!c.no_animations).to_string(),
            Tile::Port => self.info.port.to_string(),
            Tile::AudioOffset => format!("{:+} ms", c.audio_offset_ms),
            Tile::Equalizer => on(c.eq.on).to_string(),
            Tile::Autostart => on(c.autostart).to_string(),
            Tile::Updates => self.update_label(),
            Tile::Gamepad => on(c.gamepad).to_string(),
            Tile::Profile => (c.profile + 1).to_string(),
            Tile::LiveView => on(!c.no_live_view).to_string(),
            Tile::Kids => on(c.kids).to_string(),
            Tile::TvRemote => on(c.cec).to_string(),
            Tile::Theme => saver::THEMES[c.theme % saver::THEMES.len()].0.to_string(),
            Tile::Screensaver if c.screensaver == 0 => "Off".to_string(),
            Tile::Screensaver => format!("{} min", c.screensaver),
            Tile::SleepTimer if self.sleep_minutes == 0 => "Off".to_string(),
            Tile::SleepTimer => format!("{} min", self.sleep_minutes),
            _ => return None,
        };
        Some(value)
    }

    fn step(&mut self, ctx: &Context, dir: Dir) {
        if let Some(Overlay::Ambient(scene)) = self.overlay {
            match dir {
                Dir::Left => self.step_ambient(ctx, scene, false),
                Dir::Right => self.step_ambient(ctx, scene, true),
                _ => {}
            }
            return;
        }
        if let Some(Overlay::AllApps { .. }) = self.overlay {
            return self.grid_direction(ctx, dir);
        }
        if let Some(Overlay::Settings { .. }) = self.overlay {
            return match dir {
                Dir::Left => self.settings_move(-1, 0),
                Dir::Right => self.settings_move(1, 0),
                Dir::Up => self.settings_move(0, -1),
                Dir::Down => self.settings_move(0, 1),
            };
        }
        match &mut self.overlay {
            Some(Overlay::Ambient(_)) => {}
            // Moved above.
            Some(Overlay::Settings { .. } | Overlay::AllApps { .. }) => {}
            Some(Overlay::Update { yes }) => match dir {
                Dir::Left => *yes = false,
                Dir::Right => *yes = true,
                _ => {}
            },
            Some(Overlay::Wallpaper { reset }) => match dir {
                Dir::Left => *reset = false,
                Dir::Right => *reset = true,
                _ => {}
            },
            Some(Overlay::Pair { change }) => match dir {
                Dir::Left => *change = false,
                Dir::Right => *change = true,
                _ => {}
            },
            Some(Overlay::Search) => self.search_move(matches!(dir, Dir::Down | Dir::Right)),
            Some(Overlay::Menu) => self.menu_move(matches!(dir, Dir::Down | Dir::Right)),
            Some(Overlay::Pin(entry)) => match dir {
                Dir::Up => entry.change(true),
                Dir::Down => entry.change(false),
                Dir::Left => entry.move_to(false),
                Dir::Right => entry.move_to(true),
            },
            // Take their keys in `sync_key` and `eq_key`.
            Some(Overlay::Sync | Overlay::Eq) => {}
            Some(Overlay::Switcher) => self.switcher_step(
                matches!(dir, Dir::Down | Dir::Right),
                matches!(dir, Dir::Up | Dir::Down),
            ),
            None => {
                self.focus.step(dir, self.lens());
                self.follow = true;
            }
        }
    }

    fn go_home(&mut self) {
        self.back_to = None;
        self.overlay = None;
        self.focus = self.home_focus();
        self.scroll_x.iter_mut().for_each(|x| x.target = 0.0);
        self.scroll_y.target = 0.0;
        self.follow = true;
    }

    fn handle_key(&mut self, ctx: &Context, key: Key) {
        if let Some(Overlay::AllApps { .. }) = self.overlay {
            self.grid_key(ctx, key);
            return self.reopen();
        }
        if self.overlay == Some(Overlay::Sync) {
            return self.sync_key(ctx, key);
        }
        if self.overlay == Some(Overlay::Eq) {
            return self.eq_key(ctx, key);
        }
        if self.overlay == Some(Overlay::Search) {
            match key {
                Key::Backspace => return self.search_erase(),
                Key::Space => return self.search_type(" "),
                _ => {}
            }
        }
        if let Some(Overlay::Settings { .. }) = self.overlay {
            match key {
                Key::Backspace => return self.settings_erase(),
                Key::Space => return self.settings_type(" "),
                _ => {}
            }
        }
        if self.overlay == Some(Overlay::Switcher) {
            match key {
                Key::Back => return self.switcher_back(),
                Key::Backspace => return self.switcher_ask_close(),
                _ => {}
            }
        }
        match key {
            Key::Search => self.open_search(""),
            Key::Apps => self.open_switcher(),
            Key::Menu => self.options(),
            Key::Up => self.step(ctx, Dir::Up),
            Key::Down => self.step(ctx, Dir::Down),
            Key::Left => self.step(ctx, Dir::Left),
            Key::Right => self.step(ctx, Dir::Right),
            Key::Ok | Key::Space => self.activate(ctx),
            Key::Back | Key::Backspace => self.settings_leave(),
            Key::Home => self.go_home(),
            Key::Tab => self.open_switcher(),
            // Sent straight to the system by `drain_remote`.
            Key::VolumeUp
            | Key::VolumeDown
            | Key::Mute
            | Key::PlayPause
            | Key::NextTrack
            | Key::PrevTrack => {}
        }
    }

    fn inject(&mut self, ctx: &Context, event: &Remote) {
        // Screenshot runs must never prompt for input permissions, and tests
        // must never move the real mouse or press real keys.
        if self.screenshot.is_some() || cfg!(test) {
            return;
        }
        // In the kiosk nothing else listens to the volume keys.
        #[cfg(target_os = "linux")]
        if let (Some(volume), &Remote::Key(key @ (Key::VolumeUp | Key::VolumeDown | Key::Mute))) =
            (&self.volume, event)
        {
            let _ = volume.send(key);
            return;
        }
        if self.injector.is_none() {
            self.injector = Injector::new();
        }
        match &mut self.injector {
            Some(injector) => injector.apply(event),
            None => {
                let now = ctx.input(|i| i.time);
                let hint = "Allow Rusty TV to control this computer (Accessibility settings)";
                self.toast = Some((hint.to_string(), now + 5.0));
                ctx.request_repaint();
            }
        }
    }

    /// Puts the home screen in front of whatever is running.
    pub(super) fn bring_home(&mut self, ctx: &Context) {
        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(ViewportCommand::Focus);
        // XWayland's own request is not always obeyed over a Wayland window.
        #[cfg(target_os = "linux")]
        if crate::wayland::display().is_some() {
            let _ = crate::wayland::activate(|_, title| title == "Rusty TV");
        }
        self.go_home();
    }

    fn drain_remote(&mut self, ctx: &Context) {
        self.take_remote(ctx);
        // The phone shows its keyboard while there is something to type into.
        let searching = self.hub_focused && self.overlay == Some(Overlay::Search);
        self.info.fields.home(searching);
    }

    fn take_remote(&mut self, ctx: &Context) {
        self.info.live_off.store(
            self.config.no_live_view,
            std::sync::atomic::Ordering::SeqCst,
        );
        while let Ok(event) = self.remote.try_recv() {
            // A first press or swipe only wakes the screen. Everything else the
            // phone sends wakes it too and still happens.
            let press = match &event {
                Remote::Key(key) => !key.is_media(),
                Remote::Text(_)
                | Remote::Move { .. }
                | Remote::Click(_)
                | Remote::Tap {
                    button: Some(_), ..
                }
                | Remote::Scroll { .. } => true,
                _ => false,
            };
            let media = matches!(&event, Remote::Key(key) if key.is_media());
            if !media && self.awake(ctx) && press {
                continue;
            }
            match event {
                // Volume and playback work wherever you are.
                Remote::Key(key) if key.is_media() => self.inject(ctx, &event),
                Remote::Move { .. }
                | Remote::Click(_)
                | Remote::Tap { .. }
                | Remote::Scroll { .. } => {
                    self.inject(ctx, &event);
                }
                // Home always brings the hub back, or there would be no way out of an app.
                Remote::Key(key @ (Key::Home | Key::Search | Key::Apps)) if !self.hub_focused => {
                    self.bring_home(ctx);
                    if key != Key::Home {
                        self.handle_key(ctx, key);
                    }
                }
                // A scene's video has the focus, but its keys are ours.
                Remote::Key(key) if self.ambient.film.is_some() => self.handle_key(ctx, key),
                Remote::Key(_) | Remote::Text(_) if !self.hub_focused => self.inject(ctx, &event),
                Remote::Key(key) => {
                    self.mouse_at = None;
                    self.handle_key(ctx, key);
                }
                // Typing on the phone searches right away.
                Remote::Text(text) => match self.overlay {
                    Some(Overlay::Search) => self.search_type(&text),
                    Some(Overlay::Pin(mut entry)) => {
                        entry.type_text(&text);
                        self.overlay = Some(Overlay::Pin(entry));
                    }
                    Some(Overlay::Settings { .. }) => self.settings_type(&text),
                    Some(Overlay::AllApps { .. }) => self.grid_type(&text),
                    None => self.open_search(&text),
                    Some(_) => {}
                },
                Remote::ToggleFullscreen => self.toggle_fullscreen(ctx),
                Remote::AddApp { name, url } => self.add_web_app(ctx, name, url),
                Remote::OpenLink(url) => self.open_link(ctx, url),
                Remote::Clipboard(text) => self.copy(ctx, text),
                Remote::Message(text) => self.show_note(ctx, text),
                Remote::File(path) => self.received(ctx, path),
                Remote::Wallpaper(path) => {
                    self.loading = Some(wallpaper::load(path.clone(), ctx.clone()));
                    self.config.wallpaper = Some(path);
                    self.config.save();
                }
            }
        }
    }

    fn poll_workers(&mut self, ctx: &Context) {
        while let Some(rx) = &self.icon_rx {
            match rx.try_recv() {
                Ok((id, image)) => {
                    let texture = ctx.load_texture(&id, image, egui::TextureOptions::LINEAR);
                    self.icons.insert(id, texture);
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => self.icon_rx = None,
            }
        }
        if let Some(found) = self.scan.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.scan = None;
            self.apps.extend(found);
            self.refresh_apps();
            // Start on the recent row if the scan is what made it appear.
            if self.focus.row == APPS && self.focus.col() <= 1 && !self.recent.is_empty() {
                self.focus.set(RECENT, 0);
            }
            self.follow = true;
        }
        if let Some(result) = self.loading.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.loading = None;
            match result {
                Ok(image) => {
                    self.wallpaper =
                        Some(ctx.load_texture("wallpaper", image, egui::TextureOptions::LINEAR));
                }
                Err(error) => {
                    let now = ctx.input(|i| i.time);
                    self.toast = Some((format!("Wallpaper failed: {error}"), now + 5.0));
                }
            }
        }
    }

    fn keyboard(&mut self, ctx: &Context) {
        use egui::Key as K;
        let searching = self.overlay == Some(Overlay::Search);
        let settings = matches!(self.overlay, Some(Overlay::Settings { .. }));
        let grid = matches!(self.overlay, Some(Overlay::AllApps { .. }));
        if searching || settings || grid || matches!(self.overlay, Some(Overlay::Pin(_))) {
            let typed: String = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(text) => Some(text.as_str()),
                        _ => None,
                    })
                    .collect()
            });
            if let Some(Overlay::Pin(mut entry)) = self.overlay {
                entry.type_text(&typed);
                self.overlay = Some(Overlay::Pin(entry));
            } else if !typed.is_empty() {
                if grid {
                    self.grid_type(&typed);
                } else if settings {
                    self.settings_type(&typed);
                } else {
                    self.search_type(&typed);
                }
            }
        }
        let pressed: Vec<(K, bool)> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } if !modifiers.command && !modifiers.alt => Some((*key, *repeat)),
                    _ => None,
                })
                .collect()
        });
        if !pressed.is_empty() {
            self.mouse_at = None;
            if self.awake(ctx) {
                return;
            }
        }
        for (key, repeat) in pressed {
            if self.overlay == Some(Overlay::Sync) {
                let key = match key {
                    K::ArrowLeft => Key::Left,
                    K::ArrowRight => Key::Right,
                    K::ArrowUp => Key::Up,
                    K::ArrowDown => Key::Down,
                    K::Enter if !repeat => Key::Ok,
                    K::Escape | K::Backspace => Key::Back,
                    _ => continue,
                };
                self.sync_key(ctx, key);
                continue;
            }
            if self.overlay == Some(Overlay::Eq) {
                let key = match key {
                    K::ArrowLeft => Key::Left,
                    K::ArrowRight => Key::Right,
                    K::ArrowUp => Key::Up,
                    K::ArrowDown => Key::Down,
                    K::M if !repeat => Key::Menu,
                    K::Enter if !repeat => Key::Ok,
                    K::Escape | K::Backspace => Key::Back,
                    _ => continue,
                };
                self.eq_key(ctx, key);
                continue;
            }
            // Letters and Space are text here, not shortcuts.
            if let Some(Overlay::AllApps { .. }) = self.overlay {
                let key = match key {
                    K::ArrowUp => Key::Up,
                    K::ArrowDown => Key::Down,
                    K::ArrowLeft => Key::Left,
                    K::ArrowRight => Key::Right,
                    K::Enter if !repeat => Key::Ok,
                    K::Backspace => Key::Backspace,
                    K::Escape => Key::Back,
                    K::Tab if !repeat => Key::Tab,
                    _ => continue,
                };
                self.handle_key(ctx, key);
                continue;
            }
            if let Some(Overlay::Settings { .. }) = self.overlay {
                match key {
                    K::ArrowUp => self.step(ctx, Dir::Up),
                    K::ArrowDown => self.step(ctx, Dir::Down),
                    K::ArrowLeft => self.step(ctx, Dir::Left),
                    K::ArrowRight => self.step(ctx, Dir::Right),
                    K::Enter if !repeat => self.activate(ctx),
                    K::Backspace => self.settings_erase(),
                    K::Escape => self.settings_leave(),
                    K::F11 if !repeat => self.toggle_fullscreen(ctx),
                    _ => {}
                }
                continue;
            }
            if searching {
                match key {
                    K::ArrowUp => self.search_move(false),
                    K::ArrowDown => self.search_move(true),
                    K::Enter if !repeat => self.search_open_pick(ctx),
                    K::Backspace => self.search_erase(),
                    K::Escape => self.overlay = None,
                    K::F11 if !repeat => self.toggle_fullscreen(ctx),
                    _ => {}
                }
                continue;
            }
            match key {
                K::ArrowUp => self.step(ctx, Dir::Up),
                K::ArrowDown => self.step(ctx, Dir::Down),
                K::ArrowLeft => self.step(ctx, Dir::Left),
                K::ArrowRight => self.step(ctx, Dir::Right),
                K::Enter | K::Space if !repeat => self.activate(ctx),
                K::Tab if !repeat => self.open_switcher(),
                K::M if !repeat => self.options(),
                K::Escape if self.overlay == Some(Overlay::Switcher) => self.switcher_back(),
                K::Backspace if self.overlay == Some(Overlay::Switcher) => {
                    self.switcher_ask_close()
                }
                K::Escape | K::Backspace => self.overlay = None,
                K::F11 | K::F if !repeat => self.toggle_fullscreen(ctx),
                _ => {}
            }
        }
    }

    /// Screen rectangle of a tile before focus scaling.
    fn tile_rect(&self, l: &Layout, row: usize, slot: usize, col: usize) -> Rect {
        let y = l.top + l.lead + slot as f32 * l.row + 40.0 * l.s - self.scroll_y.now;
        let x = l.margin + col as f32 * l.pitch() - self.scroll_x[row].now;
        Rect::from_min_size(l.screen.min + vec2(x, y), l.tile)
    }

    fn address_rect(&self, l: &Layout) -> Rect {
        let right = l.screen.right() - l.margin - 220.0 * l.s;
        Rect::from_min_size(
            pos2(right - self.address_width, l.screen.top() + 30.0 * l.s),
            vec2(self.address_width, 48.0 * l.s),
        )
    }

    /// The search button, left of the address.
    fn search_rect(&self, l: &Layout) -> Rect {
        let address = self.address_rect(l);
        let width = 136.0 * l.s;
        Rect::from_min_size(
            pos2(address.left() - 14.0 * l.s - width, address.top()),
            vec2(width, address.height()),
        )
    }

    /// The picture of one app in the search list.
    fn paint_mark(&self, p: &egui::Painter, l: &Layout, at: egui::Pos2, index: usize) {
        let s = l.s;
        let app = &self.apps[index];
        if let Some(brand) = brand(&app.id) {
            let size = if brand == Icon::Voyo { 18.0 } else { 30.0 };
            if brand == Icon::Voyo {
                let back = Rect::from_center_size(at, vec2(44.0, 30.0) * s);
                draw::fill(p, back, 8.0 * s, Color32::from_rgb(122, 60, 230));
            }
            draw::icon(p, at, size * s, brand);
        } else if let Some(picture) = self.icons.get(&app.id) {
            let area = Rect::from_center_size(at, vec2(40.0, 40.0) * s);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(picture.id(), area, uv, Color32::WHITE);
        } else {
            let back = Rect::from_center_size(at, vec2(36.0, 36.0) * s);
            let color = match apps::service_color(&app.id) {
                Some([r, g, b]) => Color32::from_rgb(r, g, b),
                None => tile_color(&app.name),
            };
            draw::fill(p, back, 9.0 * s, color);
            let initial: String = app.name.chars().take(1).collect();
            draw::text(
                p,
                at,
                Align2::CENTER_CENTER,
                &initial,
                18.0 * s,
                TEXT,
                36.0 * s,
            );
        }
    }

    /// Moves the view to the selection and keeps scrolling within bounds.
    fn scroll(&mut self, ctx: &Context, l: &Layout, rows: &[usize]) {
        let height = l.top + l.lead + rows.len() as f32 * l.row + 16.0 * l.s;
        let max_y = (height - l.screen.height()).max(0.0);
        let lens = self.lens();
        let view = l.screen.width() - 2.0 * l.margin;
        let max_x = |row: usize| (lens[row] as f32 * l.pitch() - l.gap - view).max(0.0);

        if std::mem::take(&mut self.follow) {
            let (row, col) = (self.focus.row, self.focus.col());
            if row == TOP {
                self.scroll_y.target = 0.0;
            } else if let Some(slot) = rows.iter().position(|&r| r == row) {
                // The first row keeps the free space above it.
                let top = if slot == 0 {
                    0.0
                } else {
                    l.lead + slot as f32 * l.row
                };
                let bottom =
                    l.top + l.lead + (slot + 1) as f32 * l.row + 16.0 * l.s - l.screen.height();
                let lowest = if bottom <= 0.0 {
                    0.0
                } else {
                    snaps_y(l, rows.len(), max_y)
                        .find(|&y| y >= bottom - 0.5)
                        .unwrap_or(max_y)
                };
                self.scroll_y.target = self.scroll_y.target.max(lowest).min(top);
                let left = col as f32 * l.pitch();
                let first = ((left + l.tile.x - view) / l.pitch()).ceil().max(0.0) * l.pitch();
                let x = &mut self.scroll_x[row].target;
                *x = x.max(first).min(left);
            }
        }

        // Wheel and trackpad move the view directly, without moving the selection.
        let now = ctx.input(|i| i.time);
        let (delta, pointer) = ctx.input(|i| (i.smooth_scroll_delta, i.pointer.hover_pos()));
        if self.overlay.is_none() && delta != egui::Vec2::ZERO {
            if delta.x.abs() > delta.y.abs() {
                let hovered = pointer.and_then(|p| {
                    let y = p.y - l.screen.top() - l.top - l.lead + self.scroll_y.now;
                    (y >= 0.0).then(|| rows.get((y / l.row) as usize)).flatten()
                });
                if let Some(&row) = hovered {
                    let x = (self.scroll_x[row].now - delta.x).clamp(0.0, max_x(row));
                    self.scroll_x[row].jump(x);
                    self.wheel = Some((now, Some(row)));
                }
            } else {
                let y = (self.scroll_y.now - delta.y).clamp(0.0, max_y);
                self.scroll_y.jump(y);
                self.wheel = Some((now, None));
            }
            ctx.request_repaint_after(Duration::from_secs_f64(SNAP_AFTER));
        } else if let Some((at, row)) = self.wheel {
            // The wheel rests: glide to the nearest whole row or card.
            if now - at >= SNAP_AFTER {
                self.wheel = None;
                match row {
                    Some(row) => {
                        let x = &mut self.scroll_x[row];
                        let card = (x.now / l.pitch()).round() * l.pitch();
                        x.target = card.min(max_x(row));
                    }
                    None => {
                        let at = self.scroll_y.now;
                        self.scroll_y.target = snaps_y(l, rows.len(), max_y)
                            .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
                            .unwrap_or(0.0);
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(SNAP_AFTER));
            }
        }

        self.scroll_y.target = self.scroll_y.target.clamp(0.0, max_y);
        for &row in rows {
            let limit = max_x(row);
            self.scroll_x[row].target = self.scroll_x[row].target.clamp(0.0, limit);
        }
    }

    fn animate(&mut self, ctx: &Context) {
        let current = (self.focus.row, self.focus.col());
        if current != self.last_focus {
            self.fading = Some((
                self.last_focus,
                Glide {
                    now: self.grow.now,
                    target: 0.0,
                },
            ));
            self.grow = Glide {
                now: 0.0,
                target: 1.0,
            };
            self.last_focus = current;
        }
        // Capped so that the first frame after idling does not jump.
        let dt = ctx.input(|i| i.stable_dt).min(1.0 / 30.0);
        // With animations off every glide arrives at once.
        let off = self.config.no_animations;
        let ease = if off { 1.0 } else { 1.0 - (-dt * 16.0).exp() };
        // A screenshot must not catch a panel half open.
        let popup_ease = if self.screenshot.is_some() { 1.0 } else { ease };
        if let Some(overlay) = self.overlay {
            let same =
                |shown: Overlay| std::mem::discriminant(&shown) == std::mem::discriminant(&overlay);
            let opened = !self.shown.is_some_and(same);
            self.shown = Some(overlay);
            if opened {
                self.popup.now = 0.0;
                self.pick.jump(self.picked());
            }
        }
        self.popup.target = if self.overlay.is_some() { 1.0 } else { 0.0 };
        self.pick.target = self.picked();
        let mut moving = self.scroll_y.tick(ease, 0.5);
        for x in &mut self.scroll_x {
            moving |= x.tick(ease, 0.5);
        }
        moving |= self.grow.tick(ease, 0.01);
        moving |= self.popup.tick(popup_ease, 0.01);
        moving |= self.pick.tick(ease, 0.01);
        if self.overlay.is_none() && self.popup.now == 0.0 {
            self.shown = None;
        }
        if let Some((_, glide)) = &mut self.fading {
            if glide.tick(ease, 0.01) {
                moving = true;
            } else {
                self.fading = None;
            }
        }
        if moving {
            ctx.request_repaint();
        }
    }

    /// Where the highlight of the open list belongs.
    fn picked(&self) -> f32 {
        match self.overlay {
            Some(Overlay::Search) => self.search_slot() as f32,
            Some(Overlay::Switcher) => self.switcher_slot() as f32,
            Some(Overlay::Menu) => self.menu_slot() as f32,
            _ => self.pick.now,
        }
    }

    /// The open (or closing) panel: it fades in while rising a little. Only the
    /// opacity and position change, so this costs no more than drawing it still.
    fn paint_popup(&self, p: &egui::Painter, l: &Layout) {
        let Some(overlay) = self.shown else {
            return;
        };
        let t = self.popup.now;
        if let Overlay::Ambient(scene) = overlay {
            return self.paint_ambient(p, l, scene, t);
        }
        draw::fill(p, l.screen, 0.0, black((170.0 * t) as u8));
        let mut p = p.clone();
        p.multiply_opacity(t);
        let mut l = *l;
        l.screen = l.screen.translate(vec2(0.0, (1.0 - t) * 28.0 * l.s));
        match overlay {
            Overlay::Search => self.paint_search(&p, &l),
            Overlay::Switcher => self.paint_switcher(&p, &l),
            Overlay::Menu => self.paint_menu(&p, &l),
            Overlay::AllApps { pick } => self.paint_grid(&p, &l, pick),
            Overlay::Settings { pane, row, inside } => {
                self.paint_settings(&p, &l, pane, row, inside)
            }
            Overlay::Pin(entry) => self.paint_pin(&p, &l, entry),
            Overlay::Sync => self.paint_sync(&p, &l),
            Overlay::Eq => self.paint_eq(&p, &l),
            Overlay::Ambient(_) => {}
            Overlay::Update { yes } => self.paint_update_panel(&p, &l, yes),
            other => self.paint_overlay(&p, &l, other),
        }
    }

    /// Keeps the cursor out of the way while it is not being used.
    fn cursor(&mut self, ctx: &Context) {
        let (now, used) = ctx.input(|i| {
            let used = i.pointer.delta() != egui::Vec2::ZERO
                || i.pointer.any_down()
                || i.smooth_scroll_delta != egui::Vec2::ZERO;
            (i.time, used)
        });
        if used {
            self.awake(ctx);
            self.mouse_at = Some(now);
        }
        match self.mouse_at.map(|at| CURSOR_AFTER - (now - at)) {
            Some(left) if left > 0.0 => {
                ctx.request_repaint_after(Duration::from_secs_f64(left));
            }
            _ => {
                self.mouse_at = None;
                ctx.set_cursor_icon(egui::CursorIcon::None);
            }
        }
    }

    /// Mouse hover selects, click activates.
    fn pointer(&mut self, ctx: &Context, l: &Layout, rows: &[usize]) {
        if self.screenshot.is_some() {
            return;
        }
        // The click that wakes the screen must not open what is underneath. It
        // counts only on release, which comes after the screen is awake.
        if self.saver {
            self.waking = true;
            return;
        }
        if self.waking {
            self.waking = ctx.input(|i| i.pointer.any_down());
            return;
        }
        let (pos, moved, clicked) = ctx.input(|i| {
            (
                i.pointer.interact_pos(),
                i.pointer.delta() != egui::Vec2::ZERO,
                i.pointer.primary_clicked(),
            )
        });
        let Some(pos) = pos else {
            return;
        };
        let right = ctx.input(|i| i.pointer.secondary_clicked());
        if !moved && !clicked && !right {
            return;
        }

        if self.overlay == Some(Overlay::Search) {
            return self.search_pointer(ctx, l, pos, clicked);
        }
        if self.overlay == Some(Overlay::Switcher) {
            return self.switcher_pointer(ctx, l, pos, clicked);
        }
        if let Some(Overlay::AllApps { .. }) = self.overlay {
            return self.grid_pointer(ctx, l, pos, clicked, right);
        }
        if let Some(Overlay::Settings { .. }) = self.overlay {
            return self.settings_pointer(ctx, l, pos, clicked);
        }
        if self.overlay == Some(Overlay::Menu) {
            return self.menu_pointer(ctx, l, pos, clicked);
        }
        // Entered with keys or the phone only.
        if let Some(Overlay::Pin(_) | Overlay::Sync | Overlay::Eq) = self.overlay {
            return;
        }
        // A click leaves the fireplace.
        if let Some(Overlay::Ambient(_)) = self.overlay {
            if clicked {
                self.overlay = None;
            }
            return;
        }
        if let Some(overlay) = self.overlay {
            let [close, other] = overlay_buttons(l);
            if close.contains(pos) || other.contains(pos) {
                let on = other.contains(pos);
                self.overlay = Some(match overlay {
                    Overlay::Wallpaper { .. } => Overlay::Wallpaper { reset: on },
                    Overlay::Update { .. } => Overlay::Update { yes: on },
                    _ => Overlay::Pair { change: on },
                });
                if clicked {
                    self.activate(ctx);
                }
            } else if clicked && !overlay_panel(l).contains(pos) {
                self.overlay = None;
            }
            return;
        }

        let lens = self.lens();
        let hit = if self.search_rect(l).contains(pos) {
            Some((TOP, 0))
        } else if self.address_rect(l).contains(pos) {
            Some((TOP, 1))
        } else if self.update_card() && self.update_card_rect(l).contains(pos) {
            Some((TOP, 2))
        } else if pos.y < l.screen.top() + l.top {
            None
        } else {
            rows.iter().enumerate().find_map(|(slot, &row)| {
                let first = self.tile_rect(l, row, slot, 0);
                if pos.y < first.top() || pos.y > first.bottom() + 36.0 * l.s {
                    return None;
                }
                let offset = pos.x - first.left();
                let col = (offset / l.pitch()).floor();
                let inside = offset >= 0.0 && offset - col * l.pitch() <= l.tile.x;
                (inside && (col as usize) < lens[row]).then_some((row, col as usize))
            })
        };
        if let Some((row, col)) = hit {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            self.focus.set(row, col);
            if right {
                self.options();
            } else if clicked {
                self.follow = true;
                self.activate(ctx);
            }
        }
    }

    fn paint_background(&self, p: &egui::Painter, screen: Rect) {
        let Some(texture) = &self.wallpaper else {
            match saver::THEMES[self.config.theme % saver::THEMES.len()].1 {
                Some(color) => draw::fill(p, screen, 0.0, color),
                None => draw::backdrop(p, screen, self.accent()),
            }
            return;
        };
        cover(p, screen, texture, Color32::WHITE);
        draw::fill(p, screen, 0.0, black(120));
    }

    fn paint_top_bar(&mut self, ctx: &Context, p: &egui::Painter, l: &Layout) {
        let now = chrono::Local::now();
        let minute = now.timestamp().div_euclid(60);
        if minute != self.clock.0 {
            self.clock = (
                minute,
                now.format(if self.config.clock_12h {
                    "%-I:%M %p"
                } else {
                    "%H:%M"
                })
                .to_string(),
                now.format("%A, %-d %B").to_string(),
            );
        }
        let wait = 60.0 - f64::from(now.second()) - f64::from(now.nanosecond()) * 1e-9;
        ctx.request_repaint_after(Duration::from_secs_f64(wait.max(0.05)));

        let s = l.s;
        let right = l.screen.right() - l.margin;
        let y = l.screen.top() + 54.0 * s;
        // The one bundled font is light, so the name is emboldened by drawing it
        // a few times, a fraction of a point apart.
        for (dx, dy) in [(0.0, 0.0), (0.7, 0.0), (1.4, 0.0), (0.35, 0.4), (1.05, 0.4)] {
            draw::text(
                p,
                pos2(l.screen.left() + l.margin, y) + vec2(dx, dy) * s,
                Align2::LEFT_CENTER,
                "Rusty TV",
                31.0 * s,
                TEXT,
                300.0 * s,
            );
        }
        draw::text(
            p,
            pos2(right, y - 10.0 * s),
            Align2::RIGHT_CENTER,
            &self.clock.1,
            36.0 * s,
            TEXT,
            200.0 * s,
        );
        draw::text(
            p,
            pos2(right, y + 20.0 * s),
            Align2::RIGHT_CENTER,
            &self.clock.2,
            15.0 * s,
            white(170),
            200.0 * s,
        );

        // As wide as its text, with the same space on both sides.
        let address = format!("{}:{} - {}", self.info.ip, self.info.port, self.info.pin);
        let font = egui::FontId::proportional(19.0 * s);
        let text = p.layout_no_wrap(address.clone(), font, TEXT).size().x;
        self.address_width = text + (52.0 + 22.0) * s;

        let top = self.focus.row == TOP && self.overlay.is_none();
        let chosen = top && self.focus.col() == 0;
        let mut search = self.search_rect(l);
        if chosen {
            search = search.expand(3.0 * s);
            draw::shadow(p, search, search.height() * 0.5, 24.0 * s, 110);
        }
        let (back, front) = if chosen {
            (self.accent(), Color32::from_rgb(20, 20, 30))
        } else {
            (white(26), TEXT)
        };
        draw::fill(p, search, search.height() * 0.5, back);
        draw::icon_in(
            p,
            search.left_center() + vec2(30.0 * s, 0.0),
            18.0 * s,
            Icon::Search,
            front,
        );
        draw::text(
            p,
            search.left_center() + vec2(48.0 * s, 0.0),
            Align2::LEFT_CENTER,
            "Search",
            19.0 * s,
            front,
            search.width() - 56.0 * s,
        );

        let selected = top && self.focus.col() == 1;
        let mut pill = self.address_rect(l);
        if selected {
            pill = pill.expand(3.0 * s);
            draw::shadow(p, pill, pill.height() * 0.5, 24.0 * s, 110);
        }
        let (back, front) = if selected {
            (self.accent(), Color32::from_rgb(20, 20, 30))
        } else {
            (white(26), TEXT)
        };
        draw::fill(p, pill, pill.height() * 0.5, back);
        // Small QR glyph.
        let glyph = pill.left_center() + vec2(30.0 * s, 0.0);
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
            let at = glyph + vec2(x, y) * 5.0 * s;
            draw::outline(
                p,
                Rect::from_center_size(at, vec2(6.0, 6.0) * s),
                1.0,
                1.5 * s,
                front,
            );
        }
        draw::fill(
            p,
            Rect::from_center_size(glyph + vec2(5.0, 5.0) * s, vec2(5.0, 5.0) * s),
            1.0,
            front,
        );
        draw::text(
            p,
            pill.left_center() + vec2(52.0 * s, 0.0),
            Align2::LEFT_CENTER,
            &address,
            19.0 * s,
            front,
            text + 4.0 * s,
        );
    }

    /// `grow` is 0 for an idle tile and 1 for a fully selected one.
    fn paint_tile(
        &self,
        p: &egui::Painter,
        l: &Layout,
        rect: Rect,
        row: usize,
        col: usize,
        grow: f32,
    ) {
        let s = l.s;
        if row == RECENT && self.recent.is_empty() {
            self.paint_placeholder(p, l, rect, grow);
            return;
        }
        let rect = rect.expand2(rect.size() * 0.045 * grow);
        let corner = 18.0 * s;
        if grow > 0.0 {
            draw::shadow(p, rect, corner, 28.0 * s, (105.0 * grow) as u8);
        }
        let label = if row == GAMES {
            self.paint_game(p, l, rect, col, grow)
        } else if row == SETTINGS {
            let tile = self.tiles()[col];
            let icon = TILES[tile].2;
            let lift = (36.0 * grow) as u8;
            let back = Color32::from_rgb(52 + lift, 53 + lift, 70 + lift);
            draw::fill(p, rect, corner, back);
            draw::icon(p, rect.center(), 46.0 * s, icon);
            if icon == Icon::Color {
                p.circle_filled(rect.center(), 15.0 * s, self.accent());
            }
            self.setting_label(tile)
        } else if row == APPS && col == 0 {
            let lift = (36.0 * grow) as u8;
            let back = Color32::from_rgb(52 + lift, 53 + lift, 70 + lift);
            draw::fill(p, rect, corner, back);
            for i in 0..9 {
                let at = vec2((i % 3) as f32 - 1.0, (i / 3) as f32 - 1.0) * 24.0 * s;
                let square = Rect::from_center_size(rect.center() + at, vec2(16.0, 16.0) * s);
                draw::fill(p, square, 4.0 * s, white(225));
            }
            "All apps".to_string()
        } else {
            let index = if row == RECENT {
                self.recent[col]
            } else {
                self.listed[col - 1]
            };
            self.paint_face(p, rect, s, index, grow);
            self.apps[index].name.clone()
        };
        draw::outline(p, rect, corner, 1.0, white(28));
        if grow > 0.0 {
            let ring = self.accent().gamma_multiply(grow.min(1.0));
            draw::outline(p, rect, corner, 4.0 * s, ring);
        }
        draw::text(
            p,
            pos2(rect.center().x, rect.bottom() + 16.0 * s),
            Align2::CENTER_CENTER,
            &label,
            16.0 * s,
            if grow > 0.5 { TEXT } else { white(175) },
            l.tile.x,
        );
    }

    /// The coloured card of an app with its logo; `s` scales what is on it.
    fn paint_face(&self, p: &egui::Painter, rect: Rect, s: f32, index: usize, grow: f32) {
        let corner = 18.0 * s;
        let app = &self.apps[index];
        let brand = brand(&app.id);
        let picture = self.icons.get(&app.id);
        let service = apps::service_color(&app.id);
        let color = match brand {
            Some(Icon::Voyo) => Color32::from_rgb(122, 60, 230),
            Some(Icon::Fire) => Color32::from_rgb(120, 48, 24),
            Some(Icon::Rain) => Color32::from_rgb(44, 62, 104),
            Some(Icon::Waterfall) => Color32::from_rgb(28, 104, 120),
            Some(_) => Color32::from_rgb(38, 38, 44),
            None if service.is_some() => {
                let [r, g, b] = service.unwrap_or_default();
                Color32::from_rgb(r, g, b)
            }
            None if picture.is_some() => Color32::from_rgb(62, 64, 82),
            None => tile_color(&app.name),
        };
        draw::gradient(p, rect, corner, self.gradient.id(), color);
        let initial = app
            .name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string());
        // A service's own logo, once it is here, instead of its name.
        let own = picture.filter(|_| service.is_some() || brand == Some(Icon::Voyo));
        if let Some(picture) = own {
            let side = rect.height() * 0.74;
            let area = Rect::from_center_size(rect.center(), vec2(side, side));
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            let shape = egui::epaint::RectShape::filled(area, side * 0.22, Color32::WHITE);
            p.add(shape.with_texture(picture.id(), uv));
        } else if let Some(brand) = brand {
            draw::icon(p, rect.center(), 80.0 * s * (1.0 + 0.09 * grow), brand);
        } else if service.is_some() {
            draw::text(
                p,
                rect.center(),
                Align2::CENTER_CENTER,
                &app.name,
                30.0 * s * (1.0 + 0.09 * grow),
                white(240),
                rect.width() - 16.0 * s,
            );
        } else if let Some(picture) = picture {
            let side = rect.height() * 0.74;
            let area = Rect::from_center_size(rect.center(), vec2(side, side));
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            p.image(picture.id(), area, uv, Color32::WHITE);
        } else {
            draw::text(
                p,
                rect.center(),
                Align2::CENTER_CENTER,
                initial.as_deref().unwrap_or("?"),
                56.0 * s,
                white(235),
                rect.width(),
            );
        }
        if self.config.favorites.contains(&app.id) {
            let at = rect.right_top() + vec2(-18.0, 18.0) * s;
            p.circle_filled(at, 7.0 * s, self.accent());
        }
    }

    /// Stands in the recent row until something has been opened.
    fn paint_placeholder(&self, p: &egui::Painter, l: &Layout, tile: Rect, grow: f32) {
        let s = l.s;
        let rect = Rect::from_min_size(tile.min, vec2(l.tile.x * 2.0 + l.gap, l.tile.y));
        let corner = 18.0 * s;
        draw::fill(p, rect, corner, white(14 + (14.0 * grow) as u8));
        draw::outline(p, rect, corner, 1.0, white(40));
        if grow > 0.0 {
            let ring = self.accent().gamma_multiply(grow.min(1.0));
            draw::outline(p, rect, corner, 4.0 * s, ring);
        }
        let line = |dy: f32, content: &str, size: f32, color: Color32| {
            draw::text(
                p,
                rect.center() + vec2(0.0, dy * s),
                Align2::CENTER_CENTER,
                content,
                size * s,
                color,
                rect.width() - 32.0 * s,
            );
        };
        line(-14.0, "Nothing here yet", 22.0, TEXT);
        line(18.0, "Open your first app to get started", 16.0, white(160));
    }

    fn paint_rows(&self, p: &egui::Painter, l: &Layout, rows: &[usize]) {
        let below_bar = Rect::from_min_max(
            pos2(l.screen.left(), l.screen.top() + l.top - 8.0),
            l.screen.max,
        );
        let p = p.with_clip_rect(below_bar);
        let lens = self.lens();
        let selected = (self.focus.row, self.focus.col());
        let mut focused = None;
        for (slot, &row) in rows.iter().enumerate() {
            let first = self.tile_rect(l, row, slot, 0);
            if first.bottom() + 60.0 * l.s < l.screen.top() + l.top
                || first.top() - 60.0 * l.s > l.screen.bottom()
            {
                continue;
            }
            let title = match row {
                RECENT => "Recent",
                APPS => "Apps",
                GAMES => "Games",
                _ => "Settings",
            };
            draw::text(
                &p,
                pos2(l.screen.left() + l.margin, first.top() - 24.0 * l.s),
                Align2::LEFT_CENTER,
                title,
                21.0 * l.s,
                white(220),
                l.screen.width(),
            );
            // Only the columns that can be seen.
            let start = (self.scroll_x[row].now - l.margin) / l.pitch();
            let start = start.floor().max(0.0) as usize;
            let end = ((self.scroll_x[row].now + l.screen.width()) / l.pitch()).ceil() as usize;
            // Shadows first, so none falls on a neighbouring card.
            for col in start..end.min(lens[row]) {
                if row == RECENT && self.recent.is_empty() {
                    break;
                }
                let rect = self.tile_rect(l, row, slot, col);
                draw::shadow(&p, rect, 18.0 * l.s, 22.0 * l.s, 170);
            }
            for col in start..end.min(lens[row]) {
                let rect = self.tile_rect(l, row, slot, col);
                if (row, col) == selected && self.overlay.is_none() {
                    focused = Some(rect);
                    continue;
                }
                let grow = match &self.fading {
                    Some((at, glide)) if *at == (row, col) => glide.now,
                    _ => 0.0,
                };
                self.paint_tile(&p, l, rect, row, col, grow);
            }
        }
        // Painted last so that it overlaps its neighbours.
        if let Some(rect) = focused {
            self.paint_tile(&p, l, rect, selected.0, selected.1, self.grow.now);
        }
    }

    fn paint_overlay(&self, p: &egui::Painter, l: &Layout, overlay: Overlay) {
        let s = l.s;
        let panel = overlay_panel(l);
        draw::shadow(p, panel, 28.0 * s, 60.0 * s, 160);
        draw::fill(
            p,
            panel,
            28.0 * s,
            Color32::from_rgba_unmultiplied(34, 34, 48, 244),
        );
        draw::outline(p, panel, 28.0 * s, 1.0, white(34));

        let qr_center = pos2(panel.left() + 220.0 * s, panel.center().y);
        match &self.qr {
            Some(qr) => qr.paint(p, qr_center, 360.0 * s),
            None => {
                draw::text(
                    p,
                    qr_center,
                    Align2::CENTER_CENTER,
                    "QR unavailable",
                    18.0 * s,
                    TEXT,
                    360.0 * s,
                );
            }
        }

        let x = panel.left() + 440.0 * s;
        let width = panel.right() - x - 32.0 * s;
        let line = |y: f32, content: &str, size: f32, color: Color32| {
            draw::text(
                p,
                pos2(x, panel.top() + y * s),
                Align2::LEFT_CENTER,
                content,
                size * s,
                color,
                width,
            );
        };
        let [close, reset] = overlay_buttons(l);
        let button = |rect: Rect, label: &str, selected: bool| {
            let (back, front) = if selected {
                (self.accent(), Color32::from_rgb(20, 20, 30))
            } else {
                (white(28), TEXT)
            };
            draw::fill(p, rect, rect.height() * 0.5, back);
            draw::text(
                p,
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                17.0 * s,
                front,
                rect.width(),
            );
        };
        let address = format!("http://{}:{}", self.info.ip, self.info.port);
        match overlay {
            Overlay::Search
            | Overlay::Switcher
            | Overlay::Menu
            | Overlay::Settings { .. }
            | Overlay::AllApps { .. }
            | Overlay::Pin(_)
            | Overlay::Sync
            | Overlay::Eq
            | Overlay::Update { .. }
            | Overlay::Ambient(_) => {}
            Overlay::Pair { change } => {
                line(72.0, "Phone remote", 34.0, TEXT);
                line(
                    124.0,
                    "Scan the code with your phone camera,",
                    18.0,
                    white(190),
                );
                line(
                    150.0,
                    "or type this address into a browser:",
                    18.0,
                    white(190),
                );
                line(204.0, &address, 26.0, TEXT);
                line(254.0, "PIN", 16.0, white(150));
                line(294.0, &self.info.pin, 46.0, TEXT);
                button(close, "Close", !change);
                button(reset, "Change PIN", change);
            }
            Overlay::Wallpaper { reset: selected } => {
                line(72.0, "Wallpaper", 34.0, TEXT);
                line(
                    124.0,
                    "Scan the code and upload a picture",
                    18.0,
                    white(190),
                );
                line(150.0, "from your phone.", 18.0, white(190));
                line(204.0, &address, 26.0, TEXT);
                line(254.0, "PIN", 16.0, white(150));
                line(294.0, &self.info.pin, 46.0, TEXT);
                button(close, "Close", !selected);
                button(reset, "Reset to default", selected);
            }
        }
    }

    fn paint_toast(&mut self, ctx: &Context, p: &egui::Painter, l: &Layout) {
        let now = ctx.input(|i| i.time);
        if self.toast.as_ref().is_some_and(|t| t.1 <= now) {
            self.toast = None;
        }
        let Some((message, until)) = &self.toast else {
            return;
        };
        ctx.request_repaint_after(Duration::from_secs_f64(until - now));
        let center = pos2(l.screen.center().x, l.screen.bottom() - 40.0 * l.s);
        // Sized to the message, within the screen.
        let width = l.screen.width() - 2.0 * l.margin;
        let galley = draw::line(p, message, 17.0 * l.s, TEXT, width - 40.0 * l.s);
        let pill = Rect::from_center_size(center, vec2(galley.size().x + 40.0 * l.s, 44.0 * l.s));
        draw::fill(
            p,
            pill,
            pill.height() * 0.5,
            Color32::from_rgba_unmultiplied(20, 20, 30, 235),
        );
        let at = Align2::CENTER_CENTER.anchor_size(center, galley.size());
        p.galley(at.min, galley, TEXT);
    }

    fn take_screenshot(&mut self, ctx: &Context) {
        let ready = self.scan.is_none()
            && self.icon_rx.is_none()
            && self.loading.is_none()
            && self.grow.now == self.grow.target;
        let Some(shot) = &mut self.screenshot else {
            return;
        };
        let image = shot.image.lock().ok().and_then(|mut i| i.take());
        if let Some(image) = image {
            let bytes: Vec<u8> = image.pixels().iter().flat_map(|p| p.to_array()).collect();
            let [w, h] = image.resolution().map(|v| v as u32);
            if let Err(error) =
                image::save_buffer(&shot.path, &bytes, w, h, image::ExtendedColorType::Rgba8)
            {
                eprintln!("screenshot failed: {error}");
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        shot.frames += 1;
        if !shot.requested && shot.frames >= SCREENSHOT_AFTER && ready {
            shot.requested = true;
            let slot = shot.image.clone();
            let repaint = ctx.clone();
            ctx.request_screenshot(move |image| {
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(image);
                }
                repaint.request_repaint();
            });
        }
        ctx.request_repaint();
    }
}

impl eframe::App for App {
    /// Also runs while the window is hidden behind a launched app, which is
    /// exactly when the phone remote is needed most.
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // At most 60 a second in the Wayland kiosk, which draws without vsync (see `main`).
        #[cfg(target_os = "linux")]
        if crate::wayland::display().is_some() {
            std::thread::sleep(FRAME.saturating_sub(self.last_frame.elapsed()));
            self.last_frame = std::time::Instant::now();
        }
        self.hub_focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        self.poll_workers(ctx);
        self.poll_updates(ctx);
        self.drain_remote(ctx);
        self.drain_controllers(ctx);
        self.reopen();
        self.sleep_timer(ctx);
        self.tick_saver(ctx);
        self.tick_ambient(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frame(ui);
    }
}

impl App {
    /// Everything on screen. Apart from `ui` so that tests can draw without a window.
    fn frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut layout = Layout::new(ui.max_rect(), self.config.scale);
        self.keyboard(&ctx);

        let rows: &[usize] = if self.config.hide_recent {
            &[APPS, GAMES, SETTINGS]
        } else {
            &[RECENT, APPS, GAMES, SETTINGS]
        };
        // The apps fill the first view; the games and settings come by scrolling.
        layout.push_down(rows.len() - 1);
        self.focus.clamp(self.lens());
        self.scroll(&ctx, &layout, rows);
        self.pointer(&ctx, &layout, rows);
        // After `pointer`, which may ask for the hand.
        self.cursor(&ctx);
        self.animate(&ctx);
        self.tick_sync();
        self.tick_eq(&ctx);
        if self.overlay == Some(Overlay::Sync) {
            // The dot moves all the time.
            ctx.request_repaint();
        }

        let painter = ui.painter().clone();
        // Nothing of the home screen shows under a fully open scene, so it is not drawn.
        let covered = matches!(self.overlay, Some(Overlay::Ambient(_))) && self.popup.now >= 1.0;
        if !covered {
            self.paint_background(&painter, layout.screen);
            self.paint_rows(&painter, &layout, rows);
            self.paint_top_bar(&ctx, &painter, &layout);
            self.paint_update_card(&painter, &layout);
        }
        self.paint_popup(&painter, &layout);
        self.paint_saver(&ctx, &painter, &layout);
        // Above the screensaver: the sleep timer's warning must be seen.
        self.paint_toast(&ctx, &painter, &layout);
        self.take_screenshot(&ctx);
    }
}

/// Collects a child that nothing follows any more, so it leaves no zombie.
fn reap(process: Process) {
    if let Process::Child(mut child) = process {
        std::thread::spawn(move || child.wait());
    }
}

/// Fills the screen with a picture, cropping it and never stretching it.
fn cover(p: &egui::Painter, screen: Rect, texture: &TextureHandle, tint: Color32) {
    let size = texture.resolution_vec2();
    let scale = (screen.width() / size.x).max(screen.height() / size.y);
    let part = screen.size() / (size * scale);
    let uv = Rect::from_center_size(pos2(0.5, 0.5), part);
    p.image(texture.id(), screen, uv, tint);
}

fn overlay_panel(l: &Layout) -> Rect {
    Rect::from_center_size(l.screen.center(), vec2(880.0, 440.0) * l.s)
}

/// Close and reset buttons of the wallpaper overlay.
fn overlay_buttons(l: &Layout) -> [Rect; 2] {
    let panel = overlay_panel(l);
    let at = |x: f32, w: f32| {
        Rect::from_min_size(
            pos2(panel.left() + x * l.s, panel.bottom() - 90.0 * l.s),
            vec2(w, 46.0) * l.s,
        )
    };
    [at(440.0, 140.0), at(596.0, 210.0)]
}

/// The drawn logo of a built-in web app.
fn brand(id: &str) -> Option<Icon> {
    match id {
        "web:youtube" => Some(Icon::YouTube),
        "web:spotify" => Some(Icon::Spotify),
        "web:netflix" => Some(Icon::Netflix),
        "web:fire" => Some(Icon::Fire),
        "web:rain" => Some(Icon::Rain),
        "web:waterfall" => Some(Icon::Waterfall),
        "web:voyo" => Some(Icon::Voyo),
        _ => None,
    }
}

/// Brand colours for the web apps, otherwise a hue derived from the name.
fn tile_color(name: &str) -> Color32 {
    match name {
        "YouTube" => return Color32::from_rgb(232, 40, 45),
        "Spotify" => return Color32::from_rgb(30, 200, 90),
        "Voyo" => return Color32::from_rgb(125, 70, 235),
        "Netflix" => return Color32::from_rgb(170, 12, 20),
        _ => {}
    }
    // FNV-1a.
    let hash = name.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    egui::ecolor::Hsva::new((hash % 360) as f32 / 360.0, 0.8, 0.25, 1.0).into()
}

#[cfg(test)]
mod tests;
