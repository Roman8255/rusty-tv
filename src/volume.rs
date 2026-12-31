//! Volume for the kiosk session, where no desktop listens to the volume keys:
//! change it ourselves and show the level on the left edge, above any app.

use crate::model::Key;
use std::process::Command;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ConfigureWindowAux, ConnectionExt, CreateWindowAux, ImageFormat, StackMode, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;

const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const WIDTH: u16 = 84;
const HEIGHT: u16 = 440;
const LEFT: i16 = 40;
const SHOWN: Duration = Duration::from_millis(1800);

/// Starts the worker when the kiosk session asked for it.
pub fn start() -> Option<Sender<Key>> {
    std::env::var_os("RUSTY_TV_KIOSK")?;
    let (tx, rx) = channel::<Key>();
    std::thread::Builder::new()
        .name("volume".into())
        .spawn(move || {
            let mut bar = Screen::new();
            let mut visible = false;
            loop {
                let key = if visible {
                    match rx.recv_timeout(SHOWN) {
                        Ok(key) => key,
                        Err(RecvTimeoutError::Timeout) => {
                            visible = false;
                            if let Some(bar) = &mut bar {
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

/// Digits and the percent sign as strokes in a box 10 wide and 18 high.
fn strokes(c: char) -> &'static [&'static [(f32, f32)]] {
    match c {
        '0' => &[&[
            (3., 0.),
            (7., 0.),
            (10., 4.),
            (10., 14.),
            (7., 18.),
            (3., 18.),
            (0., 14.),
            (0., 4.),
            (3., 0.),
        ]],
        '1' => &[&[(2., 4.), (6., 0.), (6., 18.)]],
        '2' => &[&[
            (0., 4.),
            (3., 0.),
            (7., 0.),
            (10., 3.),
            (10., 6.),
            (0., 18.),
            (10., 18.),
        ]],
        '3' => &[
            &[
                (0., 2.),
                (3., 0.),
                (7., 0.),
                (10., 3.),
                (10., 6.),
                (7., 9.),
                (3., 9.),
            ],
            &[
                (7., 9.),
                (10., 12.),
                (10., 15.),
                (7., 18.),
                (3., 18.),
                (0., 16.),
            ],
        ],
        '4' => &[&[(7., 18.), (7., 0.), (0., 12.), (10., 12.)]],
        '5' => &[&[
            (9., 0.),
            (1., 0.),
            (0., 8.),
            (7., 8.),
            (10., 11.),
            (10., 15.),
            (7., 18.),
            (3., 18.),
            (0., 16.),
        ]],
        '6' => &[&[
            (8., 0.),
            (4., 0.),
            (0., 6.),
            (0., 15.),
            (3., 18.),
            (7., 18.),
            (10., 15.),
            (10., 11.),
            (7., 8.),
            (0., 9.),
        ]],
        '7' => &[&[(0., 0.), (10., 0.), (4., 18.)]],
        '8' => &[
            &[
                (3., 0.),
                (7., 0.),
                (10., 3.),
                (10., 6.),
                (7., 9.),
                (3., 9.),
                (0., 6.),
                (0., 3.),
                (3., 0.),
            ],
            &[
                (3., 9.),
                (0., 12.),
                (0., 15.),
                (3., 18.),
                (7., 18.),
                (10., 15.),
                (10., 12.),
                (7., 9.),
            ],
        ],
        '9' => &[&[
            (10., 9.),
            (3., 10.),
            (0., 7.),
            (0., 3.),
            (3., 0.),
            (7., 0.),
            (10., 3.),
            (10., 12.),
            (6., 18.),
            (2., 18.),
        ]],
        '%' => &[
            &[(10., 1.), (0., 17.)],
            &[(1., 2.), (3., 2.), (3., 5.), (1., 5.), (1., 2.)],
            &[(7., 13.), (9., 13.), (9., 16.), (7., 16.), (7., 13.)],
        ],
        _ => &[],
    }
}

/// How much of a pixel lies inside a capsule-like shape, from its signed distance.
fn cover(distance: f32) -> f32 {
    (0.5 - distance).clamp(0.0, 1.0)
}

/// Distance to the edge of a rounded rectangle; negative inside.
fn rounded(px: f32, py: f32, (x, y, w, h): (f32, f32, f32, f32), r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0);
    let dx = (px - (x + w / 2.0)).abs() - (w / 2.0 - r);
    let dy = (py - (y + h / 2.0)).abs() - (h / 2.0 - r);
    dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
}

fn to_segment(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * vx + (py - a.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
    (px - a.0 - t * vx).hypot(py - a.1 - t * vy)
}

fn blend(under: [f32; 3], over: [f32; 3], alpha: f32) -> [f32; 3] {
    std::array::from_fn(|i| under[i] + (over[i] - under[i]) * alpha)
}

/// The whole bar as BGRX pixels, smoothed against what lies below it.
fn render(level: f32, muted: bool, under: &[u8]) -> Vec<u8> {
    let (width, height) = (f32::from(WIDTH), f32::from(HEIGHT));
    let track = (28.0, 24.0, width - 56.0, height - 104.0);
    let filled = (track.3 * level).max(if level > 0.0 { track.2 } else { 0.0 });
    let fill = (track.0, track.1 + track.3 - filled, track.2, filled);

    let text = format!("{}%", (level * 100.0).round() as u32);
    let (size, advance) = (1.0, 15.0);
    let left = (width - (text.len() as f32 * advance - 5.0)) / 2.0;
    let mut lines = Vec::new();
    for (i, c) in text.chars().enumerate() {
        let origin = (left + i as f32 * advance, height - 56.0);
        for stroke in strokes(c) {
            for pair in stroke.windows(2) {
                let at = |p: (f32, f32)| (origin.0 + p.0 * size, origin.1 + p.1 * size);
                lines.push((at(pair[0]), at(pair[1])));
            }
        }
    }

    let mut out = Vec::with_capacity(usize::from(WIDTH) * usize::from(HEIGHT) * 4);
    for row in 0..HEIGHT {
        for column in 0..WIDTH {
            let (px, py) = (f32::from(column) + 0.5, f32::from(row) + 0.5);
            let at = (usize::from(row) * usize::from(WIDTH) + usize::from(column)) * 4;
            let below = under
                .get(at..at + 3)
                .map_or([0.0; 3], |p| [p[2].into(), p[1].into(), p[0].into()]);
            let card = cover(rounded(px, py, (0.0, 0.0, width, height), width / 2.0));
            let mut color = blend(below, [28.0, 28.0, 30.0], card * 0.96);
            color = blend(
                color,
                [58.0, 58.0, 62.0],
                cover(rounded(px, py, track, 99.0)),
            );
            if filled > 0.0 {
                // Lighter towards the top of the level.
                let t = ((py - fill.1) / fill.3).clamp(0.0, 1.0);
                let tint = if muted {
                    [142.0, 142.0, 147.0]
                } else {
                    blend([255.0, 184.0, 64.0], [255.0, 128.0, 0.0], t)
                };
                color = blend(color, tint, cover(rounded(px, py, fill, 99.0)));
            }
            if py > height - 62.0 && py < height - 32.0 {
                let nearest = lines
                    .iter()
                    .map(|&(a, b)| to_segment(px, py, a, b))
                    .fold(f32::MAX, f32::min);
                let ink = if muted {
                    [142.0; 3]
                } else {
                    [245.0, 245.0, 247.0]
                };
                color = blend(color, ink, cover(nearest - 1.4));
            }
            out.extend([color[2] as u8, color[1] as u8, color[0] as u8, 0]);
        }
    }
    out
}

/// Where the bar is drawn: a layer above everything in the Wayland kiosk,
/// else an X window of our own.
enum Screen {
    X11(Box<Bar>),
    Wayland(Box<crate::wayland::Overlay>),
}

impl Screen {
    fn new() -> Option<Self> {
        if crate::wayland::display().is_some() {
            let overlay = crate::wayland::Overlay::new(WIDTH, HEIGHT, LEFT)?;
            return Some(Self::Wayland(Box::new(overlay)));
        }
        Bar::new().map(|bar| Self::X11(Box::new(bar)))
    }

    fn show(&mut self, level: f32, muted: bool) {
        match self {
            Self::X11(bar) => bar.show(level, muted),
            Self::Wayland(overlay) => {
                let _ = overlay.show(&translucent(level, muted));
            }
        }
    }

    fn hide(&mut self) {
        match self {
            Self::X11(bar) => bar.hide(),
            Self::Wayland(overlay) => overlay.hide(),
        }
    }
}

/// The bar with real transparency: drawn over black it is already premultiplied,
/// so only the coverage of the card has to be added.
fn translucent(level: f32, muted: bool) -> Vec<u8> {
    let mut pixels = render(level, muted, &[]);
    let (width, height) = (f32::from(WIDTH), f32::from(HEIGHT));
    for (i, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let px = (i % usize::from(WIDTH)) as f32 + 0.5;
        let py = (i / usize::from(WIDTH)) as f32 + 0.5;
        let card = cover(rounded(px, py, (0.0, 0.0, width, height), width / 2.0));
        pixel[3] = (card * 0.96 * 255.0) as u8;
    }
    pixels
}

/// A window the window manager leaves alone, so it stays above fullscreen apps.
struct Bar {
    x: RustConnection,
    root: Window,
    window: Window,
    paint: u32,
    depth: u8,
    top: i16,
    /// What was on the screen around the rounded ends before the bar appeared.
    under: Vec<u8>,
}

impl Bar {
    fn new() -> Option<Self> {
        let (x, screen) = x11rb::connect(None).ok()?;
        let screen = &x.setup().roots[screen];
        let (root, depth) = (screen.root, screen.root_depth);
        let top = (screen.height_in_pixels.saturating_sub(HEIGHT) / 2) as i16;
        let window = x.generate_id().ok()?;
        x.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            root,
            LEFT,
            top,
            WIDTH,
            HEIGHT,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new().override_redirect(1),
        )
        .ok()?;
        let paint = x.generate_id().ok()?;
        x.create_gc(paint, window, &Default::default()).ok()?;
        Some(Self {
            x,
            root,
            window,
            paint,
            depth,
            top,
            under: Vec::new(),
        })
    }

    fn show(&mut self, level: f32, muted: bool) {
        if self.under.is_empty() {
            let grabbed = self
                .x
                .get_image(
                    ImageFormat::Z_PIXMAP,
                    self.root,
                    LEFT,
                    self.top,
                    WIDTH,
                    HEIGHT,
                    !0,
                )
                .ok()
                .and_then(|cookie| cookie.reply().ok());
            self.under = grabbed.map(|image| image.data).unwrap_or_default();
        }
        let pixels = render(level, muted, &self.under);
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        let _ = self.x.map_window(self.window);
        let _ = self.x.configure_window(self.window, &above);
        let _ = self.x.put_image(
            ImageFormat::Z_PIXMAP,
            self.window,
            self.paint,
            WIDTH,
            HEIGHT,
            0,
            0,
            0,
            self.depth,
            &pixels,
        );
        let _ = self.x.flush();
    }

    fn hide(&mut self) {
        self.under.clear();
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
