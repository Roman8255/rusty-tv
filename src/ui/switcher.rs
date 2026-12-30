//! The open apps, side by side, like Command-Tab.
use super::draw::{self, white, Icon, TEXT};
use super::kids::PinFor;
use super::{App, Layout, Overlay, LINK};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect, ViewportCommand};

/// Cards visible at once.
const VISIBLE: usize = 4;
const CHOICES: [&str; 3] = ["Close app", "Go to desktop", "Cancel"];
const CANCEL: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Cards,
    CloseButton,
    /// Asking what to do; holds the selected choice.
    Confirm(usize),
}

#[derive(Default)]
pub struct Switcher {
    pick: usize,
    mode: Mode,
}

fn panel(l: &Layout) -> Rect {
    Rect::from_center_size(l.screen.center(), vec2(980.0, 340.0) * l.s)
}

fn card(l: &Layout, slot: usize, shown: usize) -> Rect {
    let size = vec2(210.0, 150.0) * l.s;
    let pitch = size.x + 24.0 * l.s;
    let left = l.screen.center().x - (shown as f32 * pitch - 24.0 * l.s) * 0.5;
    Rect::from_min_size(
        pos2(left + slot as f32 * pitch, panel(l).top() + 72.0 * l.s),
        size,
    )
}

fn button(l: &Layout, index: usize, count: usize) -> Rect {
    let size = vec2(220.0, 48.0) * l.s;
    let pitch = size.x + 20.0 * l.s;
    let left = l.screen.center().x - (count as f32 * pitch - 20.0 * l.s) * 0.5;
    Rect::from_min_size(
        pos2(left + index as f32 * pitch, panel(l).bottom() - 72.0 * l.s),
        size,
    )
}

fn first_visible(pick: usize) -> usize {
    pick.saturating_sub(VISIBLE - 1)
}

impl App {
    /// Forgets apps that have quit, then shows the rest.
    pub(super) fn open_switcher(&mut self) {
        self.running.retain_mut(|(_, process)| process.is_running());
        self.switcher = Switcher::default();
        self.overlay = Some(Overlay::Switcher);
    }

    pub(super) fn switcher_step(&mut self, forward: bool, vertical: bool) {
        let last = self.running.len().saturating_sub(1);
        let empty = self.running.is_empty();
        let s = &mut self.switcher;
        match s.mode {
            Mode::Cards if vertical => {
                if forward && !empty {
                    s.mode = Mode::CloseButton;
                }
            }
            Mode::Cards if forward => s.pick = (s.pick + 1).min(last),
            Mode::Cards => s.pick = s.pick.saturating_sub(1),
            Mode::CloseButton => {
                if vertical && !forward {
                    s.mode = Mode::Cards;
                }
            }
            Mode::Confirm(choice) if !vertical => {
                let next = if forward {
                    (choice + 1).min(CANCEL)
                } else {
                    choice.saturating_sub(1)
                };
                s.mode = Mode::Confirm(next);
            }
            Mode::Confirm(_) => {}
        }
    }

    /// Back leaves the question first, then the switcher.
    pub(super) fn switcher_back(&mut self) {
        match self.switcher.mode {
            Mode::Cards => self.overlay = None,
            _ => self.switcher.mode = Mode::Cards,
        }
    }

    pub(super) fn switcher_ask_close(&mut self) {
        if !self.running.is_empty() {
            self.switcher.mode = Mode::Confirm(CANCEL);
        }
    }

    pub(super) fn switcher_ok(&mut self, ctx: &Context) {
        let pick = self.switcher.pick;
        match self.switcher.mode {
            Mode::Cards => {
                let Some((id, _)) = self.running.get(pick) else {
                    self.overlay = None;
                    return;
                };
                let id = id.clone();
                self.overlay = None;
                if self.config.locked.contains(&id) {
                    self.ask_pin(PinFor::Open(id));
                } else {
                    self.raise(ctx, &id);
                }
            }
            Mode::CloseButton => self.switcher_ask_close(),
            Mode::Confirm(0) => {
                if pick < self.running.len() {
                    let (_, process) = self.running.remove(pick);
                    if let Err(error) = process.close() {
                        let now = ctx.input(|i| i.time);
                        self.toast = Some((format!("Could not close it: {error}"), now + 5.0));
                    }
                }
                self.switcher = Switcher::default();
                if self.running.is_empty() {
                    self.overlay = None;
                }
            }
            Mode::Confirm(1) => {
                // The app keeps running; the TV home comes to the front.
                ctx.send_viewport_cmd(ViewportCommand::Focus);
                self.go_home();
            }
            Mode::Confirm(_) => self.switcher.mode = Mode::Cards,
        }
    }

    pub(super) fn switcher_pointer(
        &mut self,
        ctx: &Context,
        l: &Layout,
        pos: egui::Pos2,
        clicked: bool,
    ) {
        let first = first_visible(self.switcher.pick);
        let shown = self.running.len().saturating_sub(first).min(VISIBLE);
        let confirm = matches!(self.switcher.mode, Mode::Confirm(_));
        let hit = if confirm {
            (0..CHOICES.len())
                .find(|&i| button(l, i, CHOICES.len()).contains(pos))
                .map(Mode::Confirm)
        } else if shown > 0 && button(l, 0, 1).contains(pos) {
            Some(Mode::CloseButton)
        } else {
            (0..shown)
                .find(|&slot| card(l, slot, shown).contains(pos))
                .map(|slot| {
                    self.switcher.pick = first + slot;
                    Mode::Cards
                })
        };
        if let Some(mode) = hit {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            self.switcher.mode = mode;
            if clicked {
                self.switcher_ok(ctx);
            }
        } else if clicked && !panel(l).contains(pos) {
            self.overlay = None;
        }
    }

    /// The place of the picked card among those shown.
    pub(super) fn switcher_slot(&self) -> usize {
        self.switcher.pick - first_visible(self.switcher.pick)
    }

    pub(super) fn paint_switcher(&self, p: &egui::Painter, l: &Layout) {
        let s = l.s;
        let panel = panel(l);
        draw::shadow(p, panel, 28.0 * s, 60.0 * s, 160);
        draw::fill(
            p,
            panel,
            28.0 * s,
            Color32::from_rgba_unmultiplied(34, 34, 48, 248),
        );
        draw::outline(p, panel, 28.0 * s, 1.0, white(34));
        let label = |at: egui::Pos2, content: &str, size: f32, color: Color32, width: f32| {
            draw::text(
                p,
                at,
                Align2::CENTER_CENTER,
                content,
                size * s,
                color,
                width,
            );
        };
        let title_at = pos2(panel.center().x, panel.top() + 36.0 * s);
        if self.running.is_empty() {
            label(title_at, "Open apps", 21.0, TEXT, panel.width());
            label(
                panel.center(),
                "No apps are open",
                19.0,
                white(160),
                panel.width(),
            );
            return;
        }

        let pick = self.switcher.pick.min(self.running.len() - 1);
        let first = first_visible(pick);
        let shown = (self.running.len() - first).min(VISIBLE);
        let asking = match self.switcher.mode {
            Mode::Confirm(choice) => Some(choice),
            _ => None,
        };
        // A link, or an app removed while open, has no tile to take a name from.
        let name = |id: &str| match self.apps.iter().find(|a| a.id == id) {
            Some(app) => app.name.clone(),
            None if id == LINK => "Link".to_string(),
            None => "Removed app".to_string(),
        };
        let title = match asking {
            Some(_) => format!("Close {}?", name(&self.running[pick].0)),
            None => "Open apps".to_string(),
        };
        label(title_at, &title, 21.0, TEXT, panel.width());

        for slot in 0..shown {
            let (id, _) = &self.running[first + slot];
            let rect = card(l, slot, shown);
            draw::fill(p, rect, 16.0 * s, white(18));
            if let Some(index) = self.apps.iter().position(|a| &a.id == id) {
                self.paint_mark(p, l, rect.center() - vec2(0.0, 18.0 * s), index);
            } else {
                let at = rect.center() - vec2(0.0, 18.0 * s);
                draw::icon(p, at, 30.0 * s, Icon::Fullscreen);
            }
            label(
                rect.center_bottom() - vec2(0.0, 28.0 * s),
                &name(id),
                17.0,
                TEXT,
                rect.width() - 16.0 * s,
            );
        }

        // One ring that glides from card to card.
        let ring = card(l, 0, shown).translate(vec2(self.pick.now * 234.0 * s, 0.0));
        let width = if self.switcher.mode == Mode::Cards {
            4.0
        } else {
            1.5
        };
        draw::outline(p, ring, 16.0 * s, width * s, self.accent());

        let draw_button = |rect: Rect, content: &str, selected: bool| {
            let (back, front) = if selected {
                (self.accent(), Color32::from_rgb(20, 20, 30))
            } else {
                (white(28), TEXT)
            };
            draw::fill(p, rect, rect.height() * 0.5, back);
            label(rect.center(), content, 17.0, front, rect.width());
        };
        match asking {
            Some(choice) => {
                for (i, content) in CHOICES.iter().enumerate() {
                    draw_button(button(l, i, CHOICES.len()), content, i == choice);
                }
            }
            None => draw_button(
                button(l, 0, 1),
                "Close",
                self.switcher.mode == Mode::CloseButton,
            ),
        }
    }
}
