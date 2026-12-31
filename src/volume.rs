//! Volume for the kiosk session, where no desktop listens to the volume keys:
//! change it ourselves and show the level on the left edge, above any app.

use crate::model::Key;
use std::process::Command;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{ConnectionExt, CreateWindowAux, Rectangle, Window, WindowClass};
use x11rb::rust_connection::RustConnection;

const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const WIDTH: u16 = 56;
const HEIGHT: u16 = 420;
const SHOWN: Duration = Duration::from_millis(1800);

/// Starts the worker when the kiosk session asked for it.
pub fn start() -> Option<Sender<Key>> {
    std::env::var_os("RUSTY_TV_KIOSK")?;
    let (tx, rx) = channel::<Key>();
    std::thread::Builder::new()
        .name("volume".into())
        .spawn(move || {
            let mut bar = Bar::new();
            let mut visible = false;
            loop {
                let key = if visible {
                    match rx.recv_timeout(SHOWN) {
                        Ok(key) => key,
                        Err(RecvTimeoutError::Timeout) => {
                            visible = false;
                            if let Some(bar) = &bar {
                                bar.hide();
                            }
                            continue;
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                } else {
                    match rx.recv() {
                        Ok(key) => key,
                        Err(_) => return,
                    }
                };
                change(key);
                if let (Some(bar), Some((level, muted))) = (&mut bar, read()) {
                    bar.show(level, muted);
                    visible = true;
                }
            }
        })
        .ok()?;
    Some(tx)
}

fn change(key: Key) {
    let args: &[&str] = match key {
        Key::VolumeUp => &["set-volume", "-l", "1.0", SINK, "5%+"],
        Key::VolumeDown => &["set-volume", SINK, "5%-"],
        Key::Mute => &["set-mute", SINK, "toggle"],
        _ => return,
    };
    let _ = Command::new("wpctl").args(args).status();
    // Turning it up or down means wanting to hear it.
    if key != Key::Mute {
        let _ = Command::new("wpctl").args(["set-mute", SINK, "0"]).status();
    }
}

fn read() -> Option<(f32, bool)> {
    let out = Command::new("wpctl")
        .args(["get-volume", SINK])
        .output()
        .ok()?;
    parse(&String::from_utf8_lossy(&out.stdout))
}

/// `Volume: 0.45` or `Volume: 0.45 [MUTED]`.
fn parse(text: &str) -> Option<(f32, bool)> {
    let level = text.split_whitespace().nth(1)?.parse::<f32>().ok()?;
    Some((level.clamp(0.0, 1.0), text.contains("[MUTED]")))
}

/// A window the window manager leaves alone, so it stays above fullscreen apps.
struct Bar {
    x: RustConnection,
    window: Window,
    paint: u32,
}

impl Bar {
    fn new() -> Option<Self> {
        let (x, screen) = x11rb::connect(None).ok()?;
        let screen = &x.setup().roots[screen];
        let top = (screen.height_in_pixels.saturating_sub(HEIGHT) / 2) as i16;
        let window = x.generate_id().ok()?;
        x.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            screen.root,
            48,
            top,
            WIDTH,
            HEIGHT,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new()
                .override_redirect(1)
                .background_pixel(0x1c1c1e),
        )
        .ok()?;
        let paint = x.generate_id().ok()?;
        x.create_gc(paint, window, &Default::default()).ok()?;
        Some(Self { x, window, paint })
    }

    fn fill(&self, color: u32, y: i16, height: u16) {
        let values = x11rb::protocol::xproto::ChangeGCAux::new().foreground(color);
        let _ = self.x.change_gc(self.paint, &values);
        let area = Rectangle {
            x: 14,
            y,
            width: WIDTH - 28,
            height,
        };
        let _ = self.x.poly_fill_rectangle(self.window, self.paint, &[area]);
    }

    fn show(&self, level: f32, muted: bool) {
        use x11rb::protocol::xproto::{ConfigureWindowAux, StackMode};
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        let _ = self.x.map_window(self.window);
        let _ = self.x.configure_window(self.window, &above);
        let track = HEIGHT - 28;
        let filled = (f32::from(track) * level).round() as u16;
        let _ = self.x.clear_area(false, self.window, 0, 0, 0, 0);
        self.fill(0x3a3a3c, 14, track);
        let color = if muted { 0x8e8e93 } else { 0xff9500 };
        if filled > 0 {
            self.fill(color, 14 + (track - filled) as i16, filled);
        }
        let _ = self.x.flush();
    }

    fn hide(&self) {
        let _ = self.x.unmap_window(self.window);
        let _ = self.x.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_wpctl_prints() {
        assert_eq!(parse("Volume: 0.45\n"), Some((0.45, false)));
        assert_eq!(parse("Volume: 1.20 [MUTED]\n"), Some((1.0, true)));
        assert_eq!(parse("nothing"), None);
    }
}
