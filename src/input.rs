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
/// `wtype` for keys and a virtual pointer for the trackpad.
enum Out {
    Enigo(Box<Enigo>),
    #[cfg(target_os = "linux")]
    Wayland(Box<crate::wayland::Mouse>),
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
            return Some(Out::Wayland(Box::new(crate::wayland::Mouse::new()?)));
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
            Out::Wayland(_) => {
                if let Some(name) = keysym(key) {
                    wtype(&["-k", name]);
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
            Out::Wayland(_) => wtype(&["--", text]),
        }
    }

    fn motion(&mut self, x: i32, y: i32) {
        match self {
            Out::Enigo(enigo) => {
                let _ = enigo.move_mouse(x, y, Coordinate::Rel);
            }
            #[cfg(target_os = "linux")]
            Out::Wayland(mouse) => mouse.motion(x, y),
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
            Out::Wayland(mouse) => mouse.place(x, y),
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
            Out::Wayland(mouse) => mouse.click(match button {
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
            Out::Wayland(mouse) => mouse.scroll(x, y),
        }
    }
}

/// Runs to the end, so that what is typed arrives in order.
#[cfg(target_os = "linux")]
fn wtype(args: &[&str]) {
    let _ = std::process::Command::new("wtype")
        .env(
            "WAYLAND_DISPLAY",
            crate::wayland::display().unwrap_or_default(),
        )
        .args(args)
        .status();
}

/// The XKB name of the key that `system_key` would press.
#[cfg(target_os = "linux")]
fn keysym(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Up => "Up",
        Key::Down => "Down",
        Key::Left => "Left",
        Key::Right => "Right",
        Key::Ok => "Return",
        Key::Back => "Escape",
        Key::Backspace => "BackSpace",
        Key::Tab => "Tab",
        Key::Space => "space",
        Key::VolumeUp => "XF86AudioRaiseVolume",
        Key::VolumeDown => "XF86AudioLowerVolume",
        Key::Mute => "XF86AudioMute",
        Key::PlayPause => "XF86AudioPlay",
        Key::NextTrack => "XF86AudioNext",
        Key::PrevTrack => "XF86AudioPrev",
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
    fn home_is_not_injected() {
        assert_eq!(system_key(Key::Home), None);
        assert_eq!(system_key(Key::Back), Some(enigo::Key::Escape));
    }
}
