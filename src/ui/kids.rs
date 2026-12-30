//! Profiles and kids mode.
//!
//! Kids mode shows only the favourite apps and no settings until a grown-up
//! enters their own PIN. It limits what Rusty TV offers; it does not lock the
//! computer underneath.
use super::draw::{self, white, TEXT};
use super::{App, Layout, Overlay, Tile, TILES};
use crate::model::PROFILES;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect};

const DIGITS: usize = 4;
/// Wrong PINs in a row before a wait, and the wait in seconds.
const TRIES: u32 = 5;
const WAIT: f64 = 60.0;

/// The PIN being entered, one digit at a time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Entry {
    pub digits: [u8; DIGITS],
    pub at: usize,
}

impl Entry {
    pub fn change(&mut self, up: bool) {
        let d = &mut self.digits[self.at];
        *d = (*d + if up { 1 } else { 9 }) % 10;
    }

    pub fn move_to(&mut self, right: bool) {
        self.at = if right {
            (self.at + 1).min(DIGITS - 1)
        } else {
            self.at.saturating_sub(1)
        };
    }

    pub fn type_text(&mut self, text: &str) {
        for digit in text.chars().filter_map(|c| c.to_digit(10)) {
            self.digits[self.at] = digit as u8;
            self.move_to(true);
        }
    }

    fn text(&self) -> String {
        self.digits.iter().map(|d| char::from(b'0' + d)).collect()
    }
}

/// What a right PIN leads to.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PinFor {
    /// Kids mode on or off.
    #[default]
    Kids,
    Open(String),
    Lock(String),
    Unlock(String),
}

#[derive(Default)]
pub struct Guard {
    wrong: u32,
    locked_until: f64,
}

impl App {
    /// Settings cards on screen, as positions in `TILES`.
    pub(super) fn tiles(&self) -> Vec<usize> {
        (0..TILES.len())
            .filter(|&i| !self.config.kids || TILES[i].0 == Tile::Kids)
            .collect()
    }

    pub(super) fn allowed(&self, id: &str) -> bool {
        !self.config.kids || self.config.favorites.iter().any(|f| f == id)
    }

    pub(super) fn kids_pressed(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        if !self.config.kids {
            if !self
                .apps
                .iter()
                .any(|a| self.config.favorites.contains(&a.id))
            {
                let hint = "First add the children's apps to favourites";
                self.toast = Some((hint.to_string(), now + 5.0));
                return;
            }
            if self.config.parent_pin.is_some() {
                return self.set_kids(true);
            }
        }
        self.ask_pin(PinFor::Kids);
    }

    pub(super) fn ask_pin(&mut self, purpose: PinFor) {
        self.pin_for = purpose;
        self.overlay = Some(Overlay::Pin(Entry::default()));
    }

    pub(super) fn lock_app(&mut self, ctx: &Context, id: String) {
        // The first lock is also where the PIN gets chosen.
        if self.config.parent_pin.is_none() {
            return self.ask_pin(PinFor::Lock(id));
        }
        self.config.locked.push(id);
        self.save();
        let now = ctx.input(|i| i.time);
        self.toast = Some(("Locked".to_string(), now + 3.0));
    }

    fn set_kids(&mut self, on: bool) {
        self.config.kids = on;
        let allowed: Vec<String> = self.config.favorites.clone();
        if on {
            self.running.retain(|(id, _)| allowed.contains(id));
        }
        self.save();
        self.refresh_apps();
        self.overlay = None;
        self.focus = self.home_focus();
        self.follow = true;
    }

    pub(super) fn pin_ok(&mut self, ctx: &Context, entry: Entry) {
        let now = ctx.input(|i| i.time);
        let purpose = std::mem::take(&mut self.pin_for);
        self.overlay = None;
        let Some(pin) = self.config.parent_pin.clone() else {
            self.config.parent_pin = Some(entry.text());
            match purpose {
                PinFor::Lock(id) => self.lock_app(ctx, id),
                _ => {
                    self.set_kids(true);
                    self.toast = Some(("Kids mode on".to_string(), now + 3.0));
                }
            }
            return;
        };
        if now < self.guard.locked_until {
            self.toast = Some(("Too many tries. Wait a minute.".to_string(), now + 4.0));
        } else if entry.text() == pin {
            self.guard = Guard::default();
            match purpose {
                PinFor::Kids => self.set_kids(false),
                PinFor::Open(id) => self.open_unlocked(ctx, &id),
                PinFor::Lock(id) => self.lock_app(ctx, id),
                PinFor::Unlock(id) => {
                    self.config.locked.retain(|l| l != &id);
                    self.save();
                    self.toast = Some(("Lock removed".to_string(), now + 3.0));
                }
            }
        } else {
            self.guard.wrong += 1;
            if self.guard.wrong >= TRIES {
                self.guard.wrong = 0;
                self.guard.locked_until = now + WAIT;
            }
            self.toast = Some(("Wrong PIN".to_string(), now + 3.0));
        }
    }

    /// Favourites, hidden apps and the recent row of the next profile.
    pub(super) fn next_profile(&mut self) {
        let c = &mut self.config;
        c.others.resize_with(PROFILES, Default::default);
        let now = c.profile % PROFILES;
        let next = (now + 1) % PROFILES;
        let kept = &mut c.others[now];
        std::mem::swap(&mut kept.favorites, &mut c.favorites);
        std::mem::swap(&mut kept.hidden, &mut c.hidden);
        std::mem::swap(&mut kept.recent, &mut c.recent);
        let taken = &mut c.others[next];
        std::mem::swap(&mut taken.favorites, &mut c.favorites);
        std::mem::swap(&mut taken.hidden, &mut c.hidden);
        std::mem::swap(&mut taken.recent, &mut c.recent);
        c.profile = next;
        self.refresh_apps();
    }

    pub(super) fn paint_pin(&self, p: &egui::Painter, l: &Layout, entry: Entry) {
        let s = l.s;
        let panel = Rect::from_center_size(l.screen.center(), vec2(520.0, 300.0) * s);
        draw::shadow(p, panel, 28.0 * s, 60.0 * s, 160);
        let back = Color32::from_rgba_unmultiplied(34, 34, 48, 248);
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
        let title = match (&self.config.parent_pin, self.config.kids) {
            (None, _) => "Choose a parent PIN",
            (Some(_), _) => "Parent PIN",
        };
        line(48.0, title, 28.0, TEXT);
        line(
            258.0,
            "Up and down change, left and right move, OK confirms",
            15.0,
            white(150),
        );
        for (i, digit) in entry.digits.iter().enumerate() {
            let x = panel.center().x + (i as f32 - 1.5) * 92.0 * s;
            let cell = Rect::from_center_size(pos2(x, panel.center().y), vec2(76.0, 96.0) * s);
            draw::fill(p, cell, 16.0 * s, white(22));
            if i == entry.at {
                draw::outline(p, cell, 16.0 * s, 3.0 * s, self.accent());
            }
            // Only the digit being chosen is readable from the sofa.
            let shown = if i == entry.at {
                digit.to_string()
            } else {
                "•".to_string()
            };
            draw::text(
                p,
                cell.center(),
                Align2::CENTER_CENTER,
                &shown,
                44.0 * s,
                TEXT,
                cell.width(),
            );
        }
    }
}
