//! The screensaver and the background themes.
use super::draw::{self, white, TEXT};
use super::{App, Layout};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect};
use std::time::Duration;

/// Minutes offered before the screensaver starts; 0 is off.
pub const AFTER: [u32; 4] = [0, 2, 5, 15];

/// Background themes: name and colour. The first one follows the accent.
pub const THEMES: [(&str, Option<Color32>); 4] = [
    ("Glow", None),
    ("Black", Some(Color32::BLACK)),
    ("Graphite", Some(Color32::from_rgb(34, 34, 38))),
    ("Ocean", Some(Color32::from_rgb(10, 30, 52))),
];

/// Seconds the clock stays in one place, so nothing burns into the screen.
const MOVE_EVERY: f64 = 20.0;

impl App {
    /// Notes that someone is there. True when this only woke the screen, in
    /// which case the input must do nothing else.
    pub(super) fn awake(&mut self, ctx: &Context) -> bool {
        self.last_input = ctx.input(|i| i.time);
        std::mem::take(&mut self.saver)
    }

    pub(super) fn tick_saver(&mut self, ctx: &Context) {
        let after = f64::from(self.config.screensaver) * 60.0;
        let now = ctx.input(|i| i.time);
        // Never over another app.
        // Nor over the audio calibration, where one mostly just listens.
        if after == 0.0
            || !self.hub_focused
            || matches!(
                self.overlay,
                Some(super::Overlay::Sync | super::Overlay::Ambient(_))
            )
        {
            self.saver = false;
            self.last_input = now;
            return;
        }
        let left = after - (now - self.last_input);
        if left <= 0.0 {
            self.saver = true;
        } else {
            ctx.request_repaint_after(Duration::from_secs_f64(left));
        }
    }

    pub(super) fn paint_saver(&self, ctx: &Context, p: &egui::Painter, l: &Layout) {
        if !self.saver {
            return;
        }
        ctx.set_cursor_icon(egui::CursorIcon::None);
        ctx.request_repaint_after(Duration::from_secs_f64(MOVE_EVERY));
        draw::fill(p, l.screen, 0.0, Color32::BLACK);
        // The wallpaper photo, dim enough to go easy on the screen.
        if let Some(photo) = &self.wallpaper {
            super::cover(p, l.screen, photo, Color32::from_gray(80));
        }
        // A walk over the screen that does not quickly repeat.
        let step = (ctx.input(|i| i.time) / MOVE_EVERY).floor() as f32;
        let room = Rect::from_min_max(l.screen.min, l.screen.max).shrink2(vec2(180.0, 90.0) * l.s);
        let at = pos2(
            room.left() + room.width() * (step * 0.381_966).fract(),
            room.top() + room.height() * (step * 0.618_034).fract(),
        );
        let line = |dy: f32, content: &str, size: f32, color: Color32| {
            // One left edge for both lines, around the middle of the block.
            let pos = at + vec2(-110.0, dy) * l.s;
            draw::text(
                p,
                pos,
                Align2::LEFT_CENTER,
                content,
                size * l.s,
                color,
                360.0 * l.s,
            );
        };
        line(-14.0, &self.clock.1, 64.0, TEXT);
        line(40.0, &self.clock.2, 18.0, white(150));
    }
}
