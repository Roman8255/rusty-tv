//! The audio offset screen: a marker runs along a line and a click should sound
//! as it crosses the middle. Left and right move the click until it does.
use super::draw::{self, white, TEXT};
use super::{App, Layout, Overlay};
use crate::model::Key;
use crate::sync::{self, Beat, LIMIT_MS};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect};
use std::time::Instant;

pub struct Calibration {
    /// The value being tried; saved only on OK.
    pub offset: i32,
    beat: Option<Beat>,
    start: Instant,
}

impl App {
    pub(super) fn open_sync(&mut self, ctx: &Context) {
        let offset = self.config.audio_offset_ms;
        // The system would report the saved delay back to the click track and
        // it would be counted twice, so measure with it off.
        if offset != 0 {
            let _ = sync::apply(0);
        }
        // Tests and pictures stay silent.
        let beat = (!cfg!(test) && self.screenshot.is_none()).then(|| Beat::start(offset));
        let beat = match beat {
            Some(Err(error)) => {
                let now = ctx.input(|i| i.time);
                self.toast = Some((format!("No sound: {error}"), now + 5.0));
                None
            }
            other => other.and_then(Result::ok),
        };
        let start = beat.as_ref().map_or_else(Instant::now, |b| b.start);
        self.sync = Some(Calibration {
            offset,
            beat,
            start,
        });
        self.overlay = Some(Overlay::Sync);
    }

    pub(super) fn sync_key(&mut self, ctx: &Context, key: Key) {
        let step = match key {
            Key::Left => -10,
            Key::Right => 10,
            Key::Down => -1,
            Key::Up => 1,
            Key::Ok | Key::Space => return self.save_sync(ctx),
            Key::Back | Key::Backspace | Key::Home => {
                self.overlay = None;
                return;
            }
            _ => return,
        };
        if let Some(c) = &mut self.sync {
            c.offset = (c.offset + step).clamp(-LIMIT_MS, LIMIT_MS);
            if let Some(beat) = &c.beat {
                beat.set_offset(c.offset);
            }
        }
    }

    fn save_sync(&mut self, ctx: &Context) {
        self.overlay = None;
        // Taken, so that `tick_sync` does not also restore the old value.
        let Some(c) = self.sync.take() else {
            return;
        };
        self.config.audio_offset_ms = c.offset;
        self.save();
        let now = ctx.input(|i| i.time);
        let message = match sync::apply(self.config.audio_offset_ms) {
            Ok(()) if sync::can_apply() => "Audio offset applied to this output".to_string(),
            Ok(()) => "Saved. This system cannot delay other apps' sound.".to_string(),
            Err(error) => format!("Saved, but not applied: {error}"),
        };
        self.toast = Some((message, now + 6.0));
    }

    /// Ends the calibration once its screen is closed or hidden: the beat stops
    /// and the saved offset goes back on the output.
    pub(super) fn tick_sync(&mut self) {
        if self.overlay == Some(Overlay::Sync) {
            if self.hub_focused {
                return;
            }
            self.overlay = None;
        }
        if self.sync.take().is_some() && self.config.audio_offset_ms != 0 {
            let _ = sync::apply(self.config.audio_offset_ms);
        }
    }

    pub(super) fn paint_sync(&self, p: &egui::Painter, l: &Layout) {
        let Some(c) = &self.sync else {
            return;
        };
        let s = l.s;
        let panel = Rect::from_center_size(l.screen.center(), vec2(880.0, 400.0) * s);
        draw::shadow(p, panel, 28.0 * s, 60.0 * s, 160);
        let back = Color32::from_rgba_unmultiplied(34, 34, 48, 250);
        draw::fill(p, panel, 28.0 * s, back);
        draw::outline(p, panel, 28.0 * s, 1.0, white(34));
        let line = |y: f32, content: &str, size: f32, color: Color32| {
            let pos = pos2(panel.center().x, panel.top() + y * s);
            let width = panel.width() - 48.0 * s;
            draw::text(
                p,
                pos,
                Align2::CENTER_CENTER,
                content,
                size * s,
                color,
                width,
            );
        };
        line(46.0, "Audio offset", 28.0, TEXT);
        line(
            88.0,
            "Move the click until you hear it as the dot crosses the line.",
            17.0,
            white(190),
        );

        let at = sync::marker(c.start.elapsed().as_secs_f64()) as f32;
        let track = Rect::from_center_size(
            pos2(panel.center().x, panel.top() + 160.0 * s),
            vec2(760.0, 4.0) * s,
        );
        draw::fill(p, track, 2.0 * s, white(50));
        let middle = Rect::from_center_size(track.center(), vec2(5.0, 72.0) * s);
        draw::fill(p, middle, 2.0 * s, self.accent());
        // Flashes as the dot passes.
        let near = (1.0 - (at - 0.5).abs() * 14.0).max(0.0);
        let dot = pos2(track.left() + track.width() * at, track.center().y);
        p.circle_filled(dot, (13.0 + 9.0 * near) * s, TEXT);

        line(232.0, &format!("{:+} ms", c.offset), 46.0, TEXT);
        line(
            280.0,
            "Sound late: right. Sound early: left. Up and down: 1 ms.",
            16.0,
            white(170),
        );
        line(308.0, "OK saves, Back cancels", 16.0, white(170));
        let note = if sync::can_apply() {
            "Applied to this audio output. Players that follow it shift their picture."
        } else {
            "Saved only: this system has no way to delay other apps' sound."
        };
        line(356.0, note, 14.0, white(140));
    }
}
