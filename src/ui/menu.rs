//! A titled list of choices, used by everything that needs more than one button.
use super::draw::{self, white, TEXT};
use super::{App, Layout, Overlay};
use crate::system::{Panel, Power};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect};
use std::path::PathBuf;

/// Choices visible at once.
const VISIBLE: usize = 6;

/// What a choice does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Close,
    Open(String),
    Favorite(String),
    MoveEarlier(String),
    MoveLater(String),
    Hide(String),
    Lock(String),
    Unlock(String),
    Remove(String),
    ShowHidden,
    /// Between the television and the computer version of an app.
    SwitchVersion(String),
    /// Asks before doing it.
    AskPower(Power),
    Power(Power),
    SleepTimer(u32),
    Quit,
    OpenFile(PathBuf),
    Panel(Panel),
    ShowMac,
    Casting,
    AddonsFolder,
}

#[derive(Default)]
pub struct Menu {
    pub title: String,
    /// Lines of explanation under the title.
    pub info: Vec<String>,
    pub items: Vec<(String, Action)>,
    pub pick: usize,
}

impl Menu {
    pub fn new(title: &str) -> Self {
        Menu {
            title: title.to_string(),
            ..Menu::default()
        }
    }

    pub fn info(mut self, line: impl Into<String>) -> Self {
        self.info.push(line.into());
        self
    }

    pub fn item(mut self, label: impl Into<String>, action: Action) -> Self {
        self.items.push((label.into(), action));
        self
    }

    fn first_visible(&self) -> usize {
        self.pick.saturating_sub(VISIBLE - 1)
    }
}

/// Height of the title and the explanation, in unscaled points.
fn head(menu: &Menu) -> f32 {
    84.0 + menu.info.len() as f32 * 28.0
}

fn panel(l: &Layout, menu: &Menu) -> Rect {
    let rows = menu.items.len().min(VISIBLE) as f32;
    let size = vec2(640.0, head(menu) + rows * 58.0 + 16.0) * l.s;
    Rect::from_center_size(l.screen.center(), size)
}

fn item_rect(l: &Layout, menu: &Menu, slot: usize) -> Rect {
    let panel = panel(l, menu);
    Rect::from_min_size(
        panel.min + vec2(16.0, head(menu) + slot as f32 * 58.0) * l.s,
        vec2(panel.width() - 32.0 * l.s, 52.0 * l.s),
    )
}

impl App {
    pub(super) fn open_menu(&mut self, menu: Menu) {
        self.menu = menu;
        self.overlay = Some(Overlay::Menu);
    }

    pub(super) fn menu_move(&mut self, forward: bool) {
        let last = self.menu.items.len().saturating_sub(1);
        self.menu.pick = if forward {
            (self.menu.pick + 1).min(last)
        } else {
            self.menu.pick.saturating_sub(1)
        };
    }

    /// The row of the picked choice, counted from the first one shown.
    pub(super) fn menu_slot(&self) -> usize {
        self.menu.pick - self.menu.first_visible()
    }

    pub(super) fn menu_ok(&mut self, ctx: &Context) {
        let Some((_, action)) = self.menu.items.get(self.menu.pick) else {
            self.overlay = None;
            return;
        };
        let action = action.clone();
        self.overlay = None;
        self.run_action(ctx, action);
    }

    pub(super) fn menu_pointer(
        &mut self,
        ctx: &Context,
        l: &Layout,
        pos: egui::Pos2,
        clicked: bool,
    ) {
        let first = self.menu.first_visible();
        let shown = self.menu.items.len().saturating_sub(first).min(VISIBLE);
        let slot = (0..shown).find(|&slot| item_rect(l, &self.menu, slot).contains(pos));
        if let Some(slot) = slot {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            if clicked {
                self.menu.pick = first + slot;
                self.menu_ok(ctx);
            }
        } else if clicked && !panel(l, &self.menu).contains(pos) {
            self.overlay = None;
        }
    }

    pub(super) fn paint_menu(&self, p: &egui::Painter, l: &Layout) {
        let s = l.s;
        let menu = &self.menu;
        let panel = panel(l, menu);
        draw::shadow(p, panel, 28.0 * s, 60.0 * s, 160);
        let back = Color32::from_rgba_unmultiplied(34, 34, 48, 248);
        draw::fill(p, panel, 28.0 * s, back);
        draw::outline(p, panel, 28.0 * s, 1.0, white(34));
        let line = |y: f32, content: &str, size: f32, color: Color32| {
            draw::text(
                p,
                pos2(panel.left() + 32.0 * s, panel.top() + y * s),
                Align2::LEFT_CENTER,
                content,
                size * s,
                color,
                panel.width() - 64.0 * s,
            );
        };
        line(46.0, &menu.title, 28.0, TEXT);
        for (i, info) in menu.info.iter().enumerate() {
            line(86.0 + i as f32 * 28.0, info, 17.0, white(180));
        }
        if menu.items.is_empty() {
            return;
        }
        let lit = item_rect(l, menu, 0).translate(vec2(0.0, self.pick.now * 58.0 * s));
        draw::fill(p, lit, 14.0 * s, white(30));
        draw::outline(p, lit, 14.0 * s, 2.0 * s, self.accent());
        let shown = menu.items.iter().skip(menu.first_visible()).take(VISIBLE);
        for (slot, (label, _)) in shown.enumerate() {
            let row = item_rect(l, menu, slot);
            draw::text(
                p,
                row.left_center() + vec2(18.0 * s, 0.0),
                Align2::LEFT_CENTER,
                label,
                19.0 * s,
                TEXT,
                row.width() - 36.0 * s,
            );
        }
    }
}
