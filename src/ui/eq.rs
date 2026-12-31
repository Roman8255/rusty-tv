//! The equalizer screen: left and right pick a slider, up and down move it.

use super::draw::{self, white, TEXT};
use super::{App, Layout, Overlay};
use crate::eq::{self, Settings, BANDS, LIMIT, PREAMP_MIN};
use crate::model::Key;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect};
use std::time::Duration;

/// Seconds without a change before the filter is restarted with it.
const SETTLE: f64 = 0.5;
/// On/off, the level before the bands, then the bands.
const COLUMNS: usize = BANDS.len() + 2;

pub struct Editing {
    column: usize,
    /// What Back goes back to.
    before: Settings,
    changed_at: Option<f64>,
}

impl App {
    pub(super) fn open_eq(&mut self) {
        self.eq_edit = Some(Editing {
            column: 0,
            before: self.config.eq.clone(),
            changed_at: None,
        });
        self.overlay = Some(Overlay::Eq);
    }

    pub(super) fn apply_eq(&mut self, ctx: &Context) {
        let eq = &mut self.config.eq;
        if eq.on && eq.output.is_empty() && eq::can_apply() && !crate::model::demo() {
            eq.output = eq::default_output().unwrap_or_default();
        }
        if let Err(error) = self.eq_filter.apply(&self.config.eq) {
            let now = ctx.input(|i| i.time);
            self.toast = Some((format!("Equalizer failed: {error}"), now + 5.0));
        }
    }

    pub(super) fn eq_key(&mut self, ctx: &Context, key: Key) {
        let now = ctx.input(|i| i.time);
        let Some(edit) = &mut self.eq_edit else {
            self.overlay = None;
            return;
        };
        let eq = &mut self.config.eq;
        let step = match key {
            Key::Left => {
                edit.column = edit.column.saturating_sub(1);
                return;
            }
            Key::Right => {
                edit.column = (edit.column + 1).min(COLUMNS - 1);
                return;
            }
            Key::Up => 1.0,
            Key::Down => -1.0,
            Key::Menu => {
                let fresh = Settings::default();
                eq.preamp = fresh.preamp;
                eq.gains = fresh.gains;
                edit.changed_at = Some(now);
                return;
            }
            Key::Ok | Key::Space => return self.close_eq(ctx, true),
            Key::Back | Key::Backspace | Key::Home => return self.close_eq(ctx, false),
            _ => return,
        };
        match edit.column {
            0 => eq.on = step > 0.0,
            1 => eq.preamp = (eq.preamp + step).clamp(PREAMP_MIN, 0.0),
            n => {
                let gain = &mut eq.gains[n - 2];
                *gain = (*gain + step).clamp(-LIMIT, LIMIT);
            }
        }
        edit.changed_at = Some(now);
    }

    fn close_eq(&mut self, ctx: &Context, keep: bool) {
        self.overlay = None;
        let Some(edit) = self.eq_edit.take() else {
            return;
        };
        if !keep {
            let output = std::mem::take(&mut self.config.eq.output);
            self.config.eq = Settings {
                output,
                ..edit.before.clone()
            };
        }
        // Restart only if something is not yet, or no longer, as it sounds.
        if edit.changed_at.is_some() || (!keep && self.config.eq != edit.before) {
            self.apply_eq(ctx);
        }
        self.save();
    }

    /// Lets a change be heard once the keys rest.
    pub(super) fn tick_eq(&mut self, ctx: &Context) {
        if self.overlay != Some(Overlay::Eq) {
            // Closed some other way: keep what is heard.
            if self.eq_edit.is_some() {
                self.close_eq(ctx, true);
            }
            return;
        }
        let now = ctx.input(|i| i.time);
        let due = self
            .eq_edit
            .as_ref()
            .and_then(|e| e.changed_at)
            .map(|at| at + SETTLE - now);
        match due {
            Some(left) if left <= 0.0 => {
                self.apply_eq(ctx);
                if let Some(edit) = &mut self.eq_edit {
                    edit.changed_at = None;
                }
            }
            Some(left) => ctx.request_repaint_after(Duration::from_secs_f64(left)),
            None => {}
        }
    }

    pub(super) fn paint_eq(&self, p: &egui::Painter, l: &Layout) {
        let Some(edit) = &self.eq_edit else {
            return;
        };
        let s = l.s;
        let eq = &self.config.eq;
        let panel = Rect::from_center_size(l.screen.center(), vec2(960.0, 500.0) * s);
        draw::shadow(p, panel, 28.0 * s, 60.0 * s, 160);
        let back = Color32::from_rgba_unmultiplied(34, 34, 48, 250);
        draw::fill(p, panel, 28.0 * s, back);
        draw::outline(p, panel, 28.0 * s, 1.0, white(34));
        let text = |x: f32, y: f32, content: &str, size: f32, color: Color32, width: f32| {
            let pos = pos2(x, panel.top() + y * s);
            draw::text(
                p,
                pos,
                Align2::CENTER_CENTER,
                content,
                size * s,
                color,
                width * s,
            );
        };
        text(panel.center().x, 42.0, "Equalizer", 28.0, TEXT, 600.0);

        let pitch = 78.0 * s;
        let first = panel.center().x - pitch * (COLUMNS - 1) as f32 / 2.0;
        let (top, bottom) = (panel.top() + 116.0 * s, panel.top() + 376.0 * s);
        for column in 0..COLUMNS {
            let x = first + pitch * column as f32;
            let picked = column == edit.column;
            if picked {
                let around = Rect::from_min_max(
                    pos2(x - 36.0 * s, top - 40.0 * s),
                    pos2(x + 36.0 * s, bottom + 44.0 * s),
                );
                draw::fill(p, around, 14.0 * s, white(22));
            }
            let color = if picked || eq.on { TEXT } else { white(130) };
            let (name, value, at) = match column {
                0 => {
                    let state = if eq.on { "On" } else { "Off" };
                    text(
                        x,
                        246.0,
                        state,
                        30.0,
                        if eq.on { self.accent() } else { color },
                        70.0,
                    );
                    text(x, 398.0, "Power", 15.0, white(170), 70.0);
                    continue;
                }
                1 => {
                    let at = (eq.preamp - PREAMP_MIN) / -PREAMP_MIN;
                    ("Level".to_string(), eq.preamp, at)
                }
                n => {
                    let freq = BANDS[n - 2];
                    let name = if freq >= 1000 {
                        format!("{}k", freq / 1000)
                    } else {
                        freq.to_string()
                    };
                    let gain = eq.gains[n - 2];
                    (name, gain, (gain + LIMIT) / (2.0 * LIMIT))
                }
            };
            let track = Rect::from_min_max(pos2(x - 3.0 * s, top), pos2(x + 3.0 * s, bottom));
            draw::fill(p, track, 3.0 * s, white(45));
            let knob = pos2(x, bottom - (bottom - top) * at.clamp(0.0, 1.0));
            let fill = if eq.on { self.accent() } else { white(110) };
            p.circle_filled(knob, if picked { 13.0 } else { 9.0 } * s, fill);
            text(x, 94.0, &format!("{value:+.1}"), 15.0, color, 70.0);
            text(x, 398.0, &name, 15.0, white(170), 70.0);
        }
        let help =
            "Left and right pick, up and down change. OK keeps, Back undoes, Options resets.";
        text(panel.center().x, 446.0, help, 15.0, white(170), 900.0);
        if !eq::can_apply() {
            let note = "This system has no PipeWire: the sound is not changed.";
            text(panel.center().x, 472.0, note, 14.0, white(140), 900.0);
        }
    }
}
