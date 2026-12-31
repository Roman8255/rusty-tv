//! Every app at once in a window, as on a Mac: arrows or the mouse pick one,
//! typing narrows the list.
use super::draw::{self, white, TEXT};
use super::focus::Dir;
use super::search::matches;
use super::{App, Layout, Overlay};
use crate::model::Key;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect};

const COLUMNS: usize = 6;
/// Rows of apps in the window at once.
const VISIBLE: usize = 4;

impl App {
    /// The apps in the window, as indices into `apps`.
    pub(super) fn grid(&self) -> Vec<usize> {
        self.listed
            .iter()
            .copied()
            .filter(|&i| matches(&self.apps[i].name, &self.grid_query))
            .collect()
    }

    pub(super) fn open_grid(&mut self) {
        self.grid_query.clear();
        self.overlay = Some(Overlay::AllApps { pick: 0 });
    }

    fn pick_app(&mut self, pick: usize) {
        let last = self.grid().len().saturating_sub(1);
        self.overlay = Some(Overlay::AllApps {
            pick: pick.min(last),
        });
    }

    pub(super) fn grid_type(&mut self, text: &str) {
        let typed = text.chars().filter(|c| !c.is_control());
        self.grid_query.extend(typed.take(40));
        self.pick_app(0);
    }

    pub(super) fn grid_key(&mut self, ctx: &Context, key: Key) {
        let Some(Overlay::AllApps { pick }) = self.overlay else {
            return;
        };
        match key {
            Key::Left => self.pick_app(pick.saturating_sub(1)),
            Key::Right => self.pick_app(pick + 1),
            Key::Up if pick >= COLUMNS => self.pick_app(pick - COLUMNS),
            Key::Down => self.pick_app(pick + COLUMNS),
            Key::Ok => self.grid_open(ctx),
            Key::Space => self.grid_type(" "),
            Key::Menu => {
                if let Some(&index) = self.grid().get(pick) {
                    if !self.config.kids {
                        // Closing the app's menu comes back here.
                        self.back_to = self.overlay.take();
                        self.open_app_menu(index);
                    }
                }
            }
            Key::Backspace if self.grid_query.pop().is_some() => self.pick_app(0),
            Key::Back if !self.grid_query.is_empty() => {
                self.grid_query.clear();
                self.pick_app(0);
            }
            Key::Back | Key::Backspace => self.overlay = None,
            Key::Home => self.go_home(),
            Key::Search => self.open_search(""),
            Key::Apps | Key::Tab => self.open_switcher(),
            _ => {}
        }
    }

    pub(super) fn grid_direction(&mut self, ctx: &Context, dir: Dir) {
        self.grid_key(
            ctx,
            match dir {
                Dir::Left => Key::Left,
                Dir::Right => Key::Right,
                Dir::Up => Key::Up,
                Dir::Down => Key::Down,
            },
        );
    }

    pub(super) fn grid_open(&mut self, ctx: &Context) {
        let Some(Overlay::AllApps { pick }) = self.overlay else {
            return;
        };
        if let Some(&index) = self.grid().get(pick) {
            self.overlay = None;
            self.launch(ctx, index);
        }
    }

    pub(super) fn grid_pointer(
        &mut self,
        ctx: &Context,
        l: &Layout,
        pos: egui::Pos2,
        clicked: bool,
        right: bool,
    ) {
        let Some(Overlay::AllApps { pick }) = self.overlay else {
            return;
        };
        let first = first_shown(pick);
        let count = self.grid().len().saturating_sub(first);
        let shown = count.min(COLUMNS * VISIBLE);
        if let Some(slot) = (0..shown).find(|&i| cell(l, i).contains(pos)) {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            self.pick_app(first + slot);
            if clicked {
                self.grid_open(ctx);
            } else if right {
                self.grid_key(ctx, Key::Menu);
            }
        } else if clicked && !panel(l).contains(pos) {
            self.overlay = None;
        }
    }

    pub(super) fn paint_grid(&self, p: &egui::Painter, l: &Layout, pick: usize) {
        let s = l.s;
        let window = panel(l);
        draw::shadow(p, window, 24.0 * s, 60.0 * s, 160);
        let back = Color32::from_rgba_unmultiplied(34, 34, 48, 250);
        draw::fill(p, window, 24.0 * s, back);
        draw::outline(p, window, 24.0 * s, 1.0, white(34));
        draw::text(
            p,
            window.min + vec2(36.0, 44.0) * s,
            Align2::LEFT_CENTER,
            "All apps",
            26.0 * s,
            TEXT,
            300.0 * s,
        );
        let field = Rect::from_min_size(
            pos2(window.right() - 316.0 * s, window.top() + 24.0 * s),
            vec2(280.0, 40.0) * s,
        );
        draw::fill(p, field, 10.0 * s, white(18));
        let typing = !self.grid_query.is_empty();
        draw::text(
            p,
            field.left_center() + vec2(16.0 * s, 0.0),
            Align2::LEFT_CENTER,
            if typing {
                &self.grid_query
            } else {
                "Type to search"
            },
            17.0 * s,
            if typing { TEXT } else { white(120) },
            field.width() - 24.0 * s,
        );
        let first = first_shown(pick);
        let apps = self.grid();
        if apps.is_empty() {
            draw::text(
                p,
                window.center(),
                Align2::CENTER_CENTER,
                "Nothing found",
                20.0 * s,
                white(160),
                window.width(),
            );
        }
        let shown = apps.into_iter().enumerate().skip(first);
        for (i, index) in shown.take(COLUMNS * VISIBLE) {
            let mut rect = cell(l, i - first);
            rect.max.y -= 28.0 * s;
            let lit = i == pick;
            self.paint_face(p, rect, rect.width() / l.tile.x * s, index, 0.0);
            let corner = 18.0 * s;
            if lit {
                draw::outline(p, rect, corner, 4.0 * s, self.accent());
            } else {
                draw::outline(p, rect, corner, 1.0, white(28));
            }
            draw::text(
                p,
                pos2(rect.center().x, rect.bottom() + 15.0 * s),
                Align2::CENTER_CENTER,
                &self.apps[index].name,
                15.0 * s,
                if lit { TEXT } else { white(175) },
                rect.width(),
            );
        }
    }
}

/// The window scrolls by whole rows to keep the pick in it.
fn first_shown(pick: usize) -> usize {
    (pick / COLUMNS).saturating_sub(VISIBLE - 1) * COLUMNS
}

fn panel(l: &Layout) -> Rect {
    Rect::from_center_size(l.screen.center(), vec2(1100.0, 640.0) * l.s)
}

fn cell(l: &Layout, slot: usize) -> Rect {
    let at = vec2(
        36.0 + (slot % COLUMNS) as f32 * 174.0,
        88.0 + (slot / COLUMNS) as f32 * 134.0,
    );
    Rect::from_min_size(panel(l).min + at * l.s, vec2(158.0, 122.0) * l.s)
}
