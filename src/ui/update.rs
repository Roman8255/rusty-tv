//! What the TV shows about new releases: a card at the top right and a panel.
use super::{draw, overlay_buttons, overlay_panel, App, Layout, Overlay, TOP};
use crate::update::{Event, Updater, CURRENT};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect, ViewportCommand};
use std::sync::Arc;

use draw::{white, TEXT};

#[derive(Default)]
pub struct Updates {
    updater: Option<Updater>,
    /// The newer version that was found.
    pub(super) available: Option<String>,
    /// "Later" hides the card until another version or the next start.
    dismissed: bool,
    installing: bool,
    checking: bool,
    /// The last thing worth telling in the panel.
    note: String,
}

impl Updates {
    /// Pictures of a found update, for the screenshots.
    pub(super) fn sample() -> Self {
        Updates {
            available: Some("9.9.9".to_string()),
            ..Default::default()
        }
    }
}

impl App {
    pub(super) fn start_updates(&mut self, ctx: &Context) {
        if cfg!(test) || crate::model::demo() || self.screenshot.is_some() {
            return;
        }
        let ctx = ctx.clone();
        let wake = Arc::new(move || ctx.request_repaint());
        self.updates.updater = Updater::start(!self.config.no_update_check, wake);
    }

    pub(super) fn poll_updates(&mut self, ctx: &Context) {
        while let Some(event) = self
            .updates
            .updater
            .as_ref()
            .and_then(|u| u.events.try_recv().ok())
        {
            let u = &mut self.updates;
            u.checking = false;
            match event {
                Event::Available(version) => {
                    u.dismissed &= u.available.as_ref() == Some(&version);
                    u.available = Some(version);
                    u.note.clear();
                }
                Event::Current => {
                    u.available = None;
                    u.note = "You have the newest version.".to_string();
                }
                Event::CheckFailed => {
                    u.note = "Could not reach GitHub. Check the network.".to_string();
                }
                Event::Installed => {
                    u.note = "Restarting…".to_string();
                    // `main` starts the new program once the window is gone.
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                Event::InstallFailed(why) => {
                    u.installing = false;
                    u.note = why;
                }
            }
        }
    }

    /// Whether the card is on screen, and so can be selected.
    pub(super) fn update_card(&self) -> bool {
        self.updates.available.is_some() && !self.updates.dismissed && !self.config.kids
    }

    pub(super) fn open_update(&mut self) {
        // The action is preselected only when there is something to install.
        let yes = self.updates.available.is_some();
        self.overlay = Some(Overlay::Update { yes });
    }

    /// One of the two buttons of the panel was pressed.
    pub(super) fn update_ok(&mut self, yes: bool) {
        let u = &mut self.updates;
        if u.installing {
            return;
        }
        match (&u.available, yes) {
            (Some(version), true) => {
                if let Some(updater) = &u.updater {
                    updater.install(version);
                    u.installing = true;
                    u.note = "Downloading…".to_string();
                }
            }
            (Some(_), false) => {
                u.dismissed = true;
                self.overlay = None;
                // The card under the selection is gone.
                self.focus.clamp(self.lens());
            }
            (None, true) => {
                if let Some(updater) = &u.updater {
                    updater.check();
                    u.checking = true;
                    u.note = "Checking…".to_string();
                } else {
                    u.note = "Updates are off in this build.".to_string();
                }
            }
            (None, false) => {
                self.config.no_update_check = !self.config.no_update_check;
                self.save();
                if let Some(updater) = &self.updates.updater {
                    updater.set_automatic(!self.config.no_update_check);
                }
            }
        }
    }

    pub(super) fn update_label(&self) -> String {
        match &self.updates.available {
            Some(version) => format!("Update to {version}"),
            None => format!("Updates - {CURRENT}"),
        }
    }

    /// Under the clock, so it covers nothing in the top bar.
    pub(super) fn update_card_rect(&self, l: &Layout) -> Rect {
        let size = vec2(330.0, 76.0) * l.s;
        let right = l.screen.right() - l.margin;
        Rect::from_min_size(pos2(right - size.x, l.screen.top() + 96.0 * l.s), size)
    }

    pub(super) fn paint_update_card(&self, p: &egui::Painter, l: &Layout) {
        let Some(version) = self.updates.available.as_ref() else {
            return;
        };
        if !self.update_card() {
            return;
        }
        let s = l.s;
        let chosen = self.overlay.is_none() && self.focus.row == TOP && self.focus.col() == 2;
        let mut card = self.update_card_rect(l);
        if chosen {
            card = card.expand(3.0 * s);
        }
        draw::shadow(p, card, 18.0 * s, 28.0 * s, 140);
        let (back, front, dim) = if chosen {
            let ink = Color32::from_rgb(20, 20, 30);
            (self.accent(), ink, ink)
        } else {
            (Color32::from_rgb(44, 45, 60), TEXT, white(170))
        };
        draw::fill(p, card, 18.0 * s, back);
        if !chosen {
            draw::outline(p, card, 18.0 * s, 1.5 * s, self.accent());
        }
        let dot = card.left_center() + vec2(30.0 * s, 0.0);
        let arrow = if chosen { front } else { self.accent() };
        // A downward arrow onto a line.
        let line = egui::Stroke::new(3.0 * s, arrow);
        p.line_segment([dot + vec2(0.0, -11.0) * s, dot + vec2(0.0, 5.0) * s], line);
        p.line_segment([dot + vec2(-7.0, -2.0) * s, dot + vec2(0.0, 5.0) * s], line);
        p.line_segment([dot + vec2(7.0, -2.0) * s, dot + vec2(0.0, 5.0) * s], line);
        p.line_segment(
            [dot + vec2(-9.0, 11.0) * s, dot + vec2(9.0, 11.0) * s],
            line,
        );
        let at = |dy: f32| card.left_center() + vec2(58.0, dy) * s;
        let width = card.width() - 70.0 * s;
        let title = format!("Rusty TV {version} is out");
        draw::text(
            p,
            at(-12.0),
            Align2::LEFT_CENTER,
            &title,
            19.0 * s,
            front,
            width,
        );
        let hint = "Select to update";
        draw::text(p, at(14.0), Align2::LEFT_CENTER, hint, 15.0 * s, dim, width);
    }

    pub(super) fn paint_update_panel(&self, p: &egui::Painter, l: &Layout, yes: bool) {
        let s = l.s;
        let panel = overlay_panel(l);
        draw::shadow(p, panel, 24.0 * s, 40.0 * s, 160);
        draw::fill(p, panel, 24.0 * s, Color32::from_rgb(34, 35, 48));
        let line = |y: f32, content: &str, size: f32, color: Color32| {
            draw::text(
                p,
                pos2(panel.center().x, panel.top() + y * s),
                Align2::CENTER_CENTER,
                content,
                size * s,
                color,
                panel.width() - 60.0 * s,
            );
        };
        let u = &self.updates;
        match &u.available {
            Some(version) => {
                line(80.0, "Update available", 34.0, TEXT);
                line(150.0, &format!("{version} replaces {CURRENT}"), 26.0, TEXT);
                line(
                    195.0,
                    "Rusty TV downloads it, checks it and restarts itself.",
                    18.0,
                    white(170),
                );
            }
            None => {
                line(80.0, "Updates", 34.0, TEXT);
                line(150.0, &format!("Rusty TV {CURRENT}"), 26.0, TEXT);
                line(
                    195.0,
                    "Automatic checks ask GitHub at start and every two hours.",
                    18.0,
                    white(170),
                );
            }
        }
        line(250.0, &u.note, 19.0, self.accent());

        let auto = if self.config.no_update_check {
            "Auto check: Off"
        } else {
            "Auto check: On"
        };
        let (first, second) = match (&u.available, u.installing) {
            (Some(_), false) => ("Later", "Update now"),
            (Some(_), true) => ("Please wait", "Updating…"),
            (None, _) if u.checking => (auto, "Checking…"),
            (None, _) => (auto, "Check now"),
        };
        for (rect, (label, selected)) in overlay_buttons(l)
            .into_iter()
            .zip([(first, !yes), (second, yes)])
        {
            let (back, front) = if selected {
                (self.accent(), Color32::from_rgb(20, 20, 30))
            } else {
                (white(26), TEXT)
            };
            draw::fill(p, rect, rect.height() * 0.5, back);
            draw::text(
                p,
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                17.0 * s,
                front,
                rect.width() - 16.0 * s,
            );
        }
    }
}
