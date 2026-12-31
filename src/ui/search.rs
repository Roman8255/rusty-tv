//! The search panel: apps and settings by name.
use super::draw::{self, white, Icon, TEXT};
use super::focus::SETTINGS;
use super::{App, Layout, Overlay, TILES};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect};

/// Results visible at once.
const VISIBLE: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    App(usize),
    Setting(usize),
}

#[derive(Default)]
pub struct Search {
    query: String,
    pick: usize,
}

/// Every word of the query must appear somewhere in the name.
pub(super) fn matches(name: &str, query: &str) -> bool {
    let name = name.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| name.contains(word))
}

fn panel(l: &Layout) -> Rect {
    let size = vec2(760.0, 96.0 + VISIBLE as f32 * 62.0) * l.s;
    Rect::from_min_size(
        pos2(
            l.screen.center().x - size.x * 0.5,
            l.screen.top() + 96.0 * l.s,
        ),
        size,
    )
}

fn result_rect(l: &Layout, slot: usize) -> Rect {
    let panel = panel(l);
    Rect::from_min_size(
        panel.min + vec2(16.0, 84.0 + slot as f32 * 62.0) * l.s,
        vec2(panel.width() - 32.0 * l.s, 56.0 * l.s),
    )
}

/// The first result shown, so that the picked one is always in view.
fn first_visible(pick: usize) -> usize {
    pick.saturating_sub(VISIBLE - 1)
}

impl App {
    pub(super) fn open_search(&mut self, query: &str) {
        self.search = Search {
            query: query.to_string(),
            pick: 0,
        };
        self.overlay = Some(Overlay::Search);
    }

    /// Apps first, then settings. An empty query lists everything.
    pub(super) fn hits(&self) -> Vec<Hit> {
        let query = &self.search.query;
        let apps = self.listed.iter().map(|&i| (i, &self.apps[i]));
        let apps = apps
            .filter(|(_, app)| matches(&app.name, query))
            .map(|(i, _)| Hit::App(i));
        let settings = self
            .tiles()
            .into_iter()
            .filter(|&i| matches(&format!("{} settings", self.setting_label(i)), query))
            .map(Hit::Setting);
        apps.chain(settings).collect()
    }

    pub(super) fn search_type(&mut self, text: &str) {
        let typed = text.chars().filter(|c| !c.is_control());
        self.search.query.extend(typed);
        let excess = self.search.query.chars().count().saturating_sub(60);
        for _ in 0..excess {
            self.search.query.pop();
        }
        self.search.pick = 0;
    }

    /// Deletes a character; on an empty field it leaves the search.
    pub(super) fn search_erase(&mut self) {
        if self.search.query.pop().is_none() {
            self.overlay = None;
        }
        self.search.pick = 0;
    }

    pub(super) fn search_move(&mut self, forward: bool) {
        let last = self.hits().len().saturating_sub(1);
        self.search.pick = if forward {
            (self.search.pick + 1).min(last)
        } else {
            self.search.pick.saturating_sub(1)
        };
    }

    pub(super) fn search_open_pick(&mut self, ctx: &Context) {
        let Some(&hit) = self.hits().get(self.search.pick) else {
            return;
        };
        self.overlay = None;
        match hit {
            Hit::App(index) => self.launch(ctx, index),
            Hit::Setting(tile) => {
                let col = self.tiles().iter().position(|&t| t == tile);
                self.focus.set(SETTINGS, col.unwrap_or(0));
                self.follow = true;
                self.activate(ctx);
            }
        }
    }

    /// Hover picks, click opens, a click outside closes.
    pub(super) fn search_pointer(
        &mut self,
        ctx: &Context,
        l: &Layout,
        pos: egui::Pos2,
        clicked: bool,
    ) {
        let first = first_visible(self.search.pick);
        let shown = self.hits().len().saturating_sub(first).min(VISIBLE);
        let slot = (0..shown).find(|&slot| result_rect(l, slot).contains(pos));
        if let Some(slot) = slot {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            // Hovering must not scroll the list under the pointer.
            if clicked {
                self.search.pick = first + slot;
                self.search_open_pick(ctx);
            }
        } else if clicked && !panel(l).contains(pos) {
            self.overlay = None;
        }
    }

    /// The row of the picked result, counted from the top of the panel.
    pub(super) fn search_slot(&self) -> usize {
        self.search.pick - first_visible(self.search.pick)
    }

    pub(super) fn paint_search(&self, p: &egui::Painter, l: &Layout) {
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

        let field = Rect::from_min_size(
            panel.min + vec2(16.0, 16.0) * s,
            vec2(panel.width() - 32.0 * s, 56.0 * s),
        );
        draw::fill(p, field, 16.0 * s, white(22));
        draw::outline(p, field, 16.0 * s, 2.0 * s, self.accent());
        draw::icon(
            p,
            field.left_center() + vec2(30.0 * s, 0.0),
            22.0 * s,
            Icon::Search,
        );
        let (content, color) = if self.search.query.is_empty() {
            ("Search apps and settings", white(120))
        } else {
            (self.search.query.as_str(), TEXT)
        };
        draw::text(
            p,
            field.left_center() + vec2(58.0 * s, 0.0),
            Align2::LEFT_CENTER,
            content,
            21.0 * s,
            color,
            field.width() - 72.0 * s,
        );

        let hits = self.hits();
        if hits.is_empty() {
            draw::text(
                p,
                result_rect(l, 1).center(),
                Align2::CENTER_CENTER,
                "Nothing found",
                19.0 * s,
                white(160),
                panel.width(),
            );
            return;
        }
        let first = first_visible(self.search.pick);
        // One highlight that glides from row to row.
        let lit = result_rect(l, 0).translate(vec2(0.0, self.pick.now * 62.0 * s));
        draw::fill(p, lit, 14.0 * s, white(30));
        draw::outline(p, lit, 14.0 * s, 2.0 * s, self.accent());
        for (slot, &hit) in hits.iter().skip(first).take(VISIBLE).enumerate() {
            let row = result_rect(l, slot);
            let mark = row.left_center() + vec2(34.0 * s, 0.0);
            let (name, kind) = match hit {
                Hit::App(app) => {
                    self.paint_mark(p, l, mark, app);
                    (self.apps[app].name.clone(), "App")
                }
                Hit::Setting(tile) => {
                    draw::icon(p, mark, 26.0 * s, TILES[tile].2);
                    (self.setting_label(tile), "Setting")
                }
            };
            draw::text(
                p,
                row.left_center() + vec2(72.0 * s, 0.0),
                Align2::LEFT_CENTER,
                &name,
                19.0 * s,
                TEXT,
                row.width() - 180.0 * s,
            );
            draw::text(
                p,
                row.right_center() - vec2(18.0 * s, 0.0),
                Align2::RIGHT_CENTER,
                kind,
                14.0 * s,
                white(130),
                90.0 * s,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_every_word_in_any_case() {
        assert!(matches("Activity Monitor", "mon act"));
        assert!(matches("YouTube", ""));
        assert!(!matches("YouTube", "you netflix"));
    }

    #[test]
    fn the_picked_result_stays_visible() {
        assert_eq!(first_visible(0), 0);
        assert_eq!(first_visible(VISIBLE - 1), 0);
        assert_eq!(first_visible(VISIBLE + 2), 3);
    }
}
