//! OS-wide input for apps launched from the TV.
//!
//! Nothing here runs unless the system already allows it: `Injector::new` never
//! opens a permission dialog, and calling it again later is cheap.

use crate::model::{Button, Key, Remote};
use enigo::{Axis, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};

/// Finger travel that makes one scroll unit. macOS scrolls in lines, other
/// systems in wheel notches, which are several lines each.
const PIXELS_PER_STEP: f32 = if cfg!(target_os = "macos") { 8.0 } else { 30.0 };

/// How events reach other apps: through enigo, or in the Wayland kiosk through
/// a virtual keyboard and a virtual pointer of our own.
enum Out {
    Enigo(Box<Enigo>),
    #[cfg(target_os = "linux")]
    Wayland(Box<(crate::wayland::Mouse, crate::wayland::Keyboard)>),
}

pub struct Injector {
    out: Out,
    moved: (Remainder, Remainder),
    scrolled: (Remainder, Remainder),
}

impl Injector {
    /// `None` when the system does not let us send input.
    pub fn new() -> Option<Self> {
        Some(Self {
            out: Out::new()?,
            moved: Default::default(),
            scrolled: Default::default(),
        })
    }

    /// Failures are ignored: a lost event is better than a crashed TV.
    pub fn apply(&mut self, event: &Remote) {
        match event {
            Remote::Key(key) => self.out.key(*key),
            Remote::Text(text) => self.out.text(text),
            Remote::Move { dx, dy } => {
                let x = self.moved.0.take(*dx, 1.0);
                let y = self.moved.1.take(*dy, 1.0);
                if x != 0 || y != 0 {
                    self.out.motion(x, y);
                }
            }
            Remote::Click(button) => self.out.click(*button),
            Remote::Tap { x, y, button } => {
                self.out.place(*x, *y);
                if let Some(button) = button {
                    self.out.click(*button);
                }
            }
            Remote::Scroll { dx, dy } => {
                // Content follows the finger, while wheels count down/right as
                // positive, hence the negation.
                let x = self.scrolled.0.take(-*dx, PIXELS_PER_STEP);
                let y = self.scrolled.1.take(-*dy, PIXELS_PER_STEP);
                if x != 0 || y != 0 {
                    self.out.scroll(x, y);
                }
            }
            // Handled by the TV UI itself.
            Remote::ToggleFullscreen
            | Remote::AddApp { .. }
            | Remote::OpenLink(_)
            | Remote::Clipboard(_)
            | Remote::Message(_)
            | Remote::File(_)
            | Remote::Wallpaper(_) => {}
        }
    }
}

impl Out {
    fn new() -> Option<Self> {
        #[cfg(target_os = "linux")]
        if crate::wayland::display().is_some() {
            let devices = (
                crate::wayland::Mouse::new()?,
                crate::wayland::Keyboard::new()?,
            );
            return Some(Out::Wayland(Box::new(devices)));
        }
        let settings = Settings {
            open_prompt_to_get_permissions: false,
            ..Settings::default()
        };
        Some(Out::Enigo(Box::new(Enigo::new(&settings).ok()?)))
    }

    fn key(&mut self, key: Key) {
        match self {
            Out::Enigo(enigo) => {
                if let Some(key) = system_key(key) {
                    let _ = enigo.key(key, Direction::Click);
                }
            }
            #[cfg(target_os = "linux")]
            Out::Wayland(devices) => {
                if let Some((code, name)) = wayland_key(key) {
                    devices.1.tap(code, name);
                }
            }
        }
    }

    fn text(&mut self, text: &str) {
        match self {
            Out::Enigo(enigo) => {
                let _ = enigo.text(text);
            }
            #[cfg(target_os = "linux")]
            Out::Wayland(devices) => {
                for c in text.chars() {
                    devices
                        .1
                        .tap(position(c), &format!("U{:04X}", u32::from(c)));
                }
            }
        }
    }

    fn motion(&mut self, x: i32, y: i32) {
        match self {
            Out::Enigo(enigo) => {
                let _ = enigo.move_mouse(x, y, Coordinate::Rel);
            }
            #[cfg(target_os = "linux")]
            Out::Wayland(devices) => devices.0.motion(x, y),
        }
    }

    fn place(&mut self, x: f32, y: f32) {
        match self {
            Out::Enigo(enigo) => {
                if let Ok((width, height)) = enigo.main_display() {
                    let at = |v: f32, size: i32| (v * (size - 1).max(0) as f32).round() as i32;
                    let _ = enigo.move_mouse(at(x, width), at(y, height), Coordinate::Abs);
                }
            }
            #[cfg(target_os = "linux")]
            Out::Wayland(devices) => devices.0.place(x, y),
        }
    }

    fn click(&mut self, button: Button) {
        match self {
            Out::Enigo(enigo) => {
                let button = match button {
                    Button::Left => enigo::Button::Left,
                    Button::Right => enigo::Button::Right,
                };
                let _ = enigo.button(button, Direction::Click);
            }
            #[cfg(target_os = "linux")]
            Out::Wayland(devices) => devices.0.click(match button {
                Button::Left => crate::wayland::LEFT,
                Button::Right => crate::wayland::RIGHT,
            }),
        }
    }

    fn scroll(&mut self, x: i32, y: i32) {
        match self {
            Out::Enigo(enigo) => {
                if y != 0 {
                    let _ = enigo.scroll(y, Axis::Vertical);
                }
                if x != 0 {
                    let _ = enigo.scroll(x, Axis::Horizontal);
                }
            }
            #[cfg(target_os = "linux")]
            Out::Wayland(devices) => devices.0.scroll(x, y),
        }
    }
}

/// Where a US keyboard has the key for a character. A browser tells pages which
/// physical key went down, so a letter must never arrive as Escape or Enter,
/// which pages answer by clearing or sending a field. Characters that are not on
/// it come from the Q key.
#[cfg(any(target_os = "linux", test))]
fn position(c: char) -> u32 {
    const ROWS: [(u32, &str); 4] = [
        (2, "1234567890-="),
        (16, "qwertyuiop[]"),
        (30, "asdfghjkl;'"),
        (44, "zxcvbnm,./"),
    ];
    if c == ' ' {
        return 57;
    }
    let c = c.to_ascii_lowercase();
    ROWS.iter()
        .find_map(|(first, keys)| Some(first + keys.find(c)? as u32))
        .unwrap_or(16)
}

/// The key code and the XKB name of the key that `system_key` would press.
#[cfg(any(target_os = "linux", test))]
fn wayland_key(key: Key) -> Option<(u32, &'static str)> {
    Some(match key {
        Key::Up => (103, "Up"),
        Key::Down => (108, "Down"),
        Key::Left => (105, "Left"),
        Key::Right => (106, "Right"),
        Key::Ok => (28, "Return"),
        Key::Back => (1, "Escape"),
        Key::Backspace => (14, "BackSpace"),
        Key::Tab => (15, "Tab"),
        Key::Space => (57, "space"),
        Key::VolumeUp => (115, "XF86AudioRaiseVolume"),
        Key::VolumeDown => (114, "XF86AudioLowerVolume"),
        Key::Mute => (113, "XF86AudioMute"),
        Key::PlayPause => (164, "XF86AudioPlay"),
        Key::NextTrack => (163, "XF86AudioNext"),
        Key::PrevTrack => (165, "XF86AudioPrev"),
        Key::Home | Key::Search | Key::Apps | Key::Menu => return None,
    })
}

fn system_key(key: Key) -> Option<enigo::Key> {
    Some(match key {
        Key::Up => enigo::Key::UpArrow,
        Key::Down => enigo::Key::DownArrow,
        Key::Left => enigo::Key::LeftArrow,
        Key::Right => enigo::Key::RightArrow,
        Key::Ok => enigo::Key::Return,
        Key::Back => enigo::Key::Escape,
        Key::Backspace => enigo::Key::Backspace,
        Key::Tab => enigo::Key::Tab,
        Key::Space => enigo::Key::Space,
        Key::VolumeUp => enigo::Key::VolumeUp,
        Key::VolumeDown => enigo::Key::VolumeDown,
        Key::Mute => enigo::Key::VolumeMute,
        Key::PlayPause => enigo::Key::MediaPlayPause,
        Key::NextTrack => enigo::Key::MediaNextTrack,
        Key::PrevTrack => enigo::Key::MediaPrevTrack,
        // "Home" means the TV home screen, not the text-cursor key.
        Key::Home | Key::Search | Key::Apps | Key::Menu => return None,
    })
}

/// Turns a stream of fractional distances into whole steps without losing any.
#[derive(Default)]
struct Remainder(f32);

impl Remainder {
    fn take(&mut self, delta: f32, unit: f32) -> i32 {
        if !delta.is_finite() {
            return 0;
        }
        self.0 += delta / unit;
        let whole = self.0.trunc();
        self.0 -= whole;
        whole as i32
    }
}

#[cfg(test)]
mod tests {
    // No test creates an `Injector`: it would move the real mouse.
    use super::*;

    #[test]
    fn remainders_are_kept() {
        let mut r = Remainder::default();
        assert_eq!(
            (0..8).map(|_| r.take(3.0, 8.0)).sum::<i32>(),
            3,
            "24 px is 3 steps"
        );
        assert_eq!(r.take(-20.0, 8.0), -2);
        assert_eq!(r.take(f32::NAN, 8.0), 0);
    }

    #[test]
    fn media_keys_reach_the_system() {
        for key in [
            Key::VolumeUp,
            Key::VolumeDown,
            Key::Mute,
            Key::PlayPause,
            Key::NextTrack,
            Key::PrevTrack,
        ] {
            assert!(key.is_media() && system_key(key).is_some());
        }
    }

    #[test]
    fn typing_never_looks_like_escape_or_enter() {
        for c in (' '..='~').chain("\u{e1}\u{10d}\u{17e}\u{20ac}".chars()) {
            assert!(![1, 14, 15, 28].contains(&position(c)), "{c}");
        }
        assert_eq!((position('a'), position('A'), position('q')), (30, 30, 16));
        assert_eq!(wayland_key(Key::Backspace), Some((14, "BackSpace")));
    }

    #[test]
    fn home_is_not_injected() {
        assert_eq!(system_key(Key::Home), None);
        assert_eq!(system_key(Key::Back), Some(enigo::Key::Escape));
    }
}
