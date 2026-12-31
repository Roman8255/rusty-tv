//! All settings in one window, sorted into sections, as on a computer.
use super::draw::{self, white, TEXT};
use super::search::matches;
use super::{App, Layout, Overlay, Tile, TILES};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, Rect};

const PANES: &[(&str, &[Tile])] = &[
    (
        "Appearance",
        &[
            Tile::Wallpaper,
            Tile::Accent,
            Tile::Theme,
            Tile::Size,
            Tile::Clock,
            Tile::Animations,
            Tile::RecentRow,
            Tile::Screensaver,
            Tile::StartFullscreen,
            Tile::Fullscreen,
        ],
    ),
    ("Apps", &[Tile::Apps, Tile::Profile, Tile::Kids]),
    (
        "Remote",
        &[
            Tile::PhoneRemote,
            Tile::LiveView,
            Tile::Port,
            Tile::Gamepad,
            Tile::TvRemote,
        ],
    ),
    ("Sound", &[Tile::AudioOffset, Tile::Equalizer]),
    (
        "System",
        &[
            Tile::System,
            Tile::Autostart,
            Tile::SleepTimer,
            Tile::Updates,
            Tile::Power,
        ],
    ),
];

impl App {
    /// The settings of one section, as indices into `TILES`.
    fn pane(&self, pane: usize) -> Vec<usize> {
        let shown = self.tiles();
        PANES[pane]
            .1
            .iter()
            .filter_map(|&tile| shown.iter().copied().find(|&i| TILES[i].0 == tile))
            .collect()
    }

    /// What the right side lists: the section, or every setting that matches
    /// what was typed.
    fn rows(&self, pane: usize) -> Vec<usize> {
        let query = &self.settings_query;
        if query.is_empty() {
            return self.pane(pane);
        }
        (0..PANES.len())
            .flat_map(|at| {
                self.pane(at).into_iter().filter(move |&i| {
                    let text = format!("{} {}", PANES[at].0, self.setting_label(i));
                    matches(&text, query)
                })
            })
            .collect()
    }

    pub(super) fn settings_type(&mut self, text: &str) {
        let typed = text.chars().filter(|c| !c.is_control());
        self.settings_query.extend(typed.take(40));
        self.select_first();
    }

    /// Deletes a character; with nothing typed it goes back.
    pub(super) fn settings_erase(&mut self) {
        if self.settings_query.pop().is_none() {
            return self.settings_leave();
        }
        self.select_first();
    }

    fn select_first(&mut self) {
        if let Some(Overlay::Settings { pane, .. }) = self.overlay {
            self.overlay = Some(Overlay::Settings {
                pane,
                row: 0,
                inside: !self.settings_query.is_empty(),
            });
        }
    }

    pub(super) fn open_settings(&mut self) {
        self.settings_query.clear();
        self.overlay = Some(Overlay::Settings {
            pane: 0,
            row: 0,
            inside: false,
        });
    }

    /// Up and down move in a list, left and right between the two.
    pub(super) fn settings_move(&mut self, dx: i8, dy: i8) {
        let Some(Overlay::Settings { pane, row, inside }) = self.overlay else {
            return;
        };
        let step = |at: usize, len: usize| match dy {
            -1 => at.saturating_sub(1),
            1 => (at + 1).min(len.saturating_sub(1)),
            _ => at,
        };
        self.overlay = Some(if inside {
            Overlay::Settings {
                pane,
                row: step(row, self.rows(pane).len()),
                // There are no sections to go to among search results.
                inside: dx >= 0 || !self.settings_query.is_empty(),
            }
        } else {
            Overlay::Settings {
                pane: step(pane, PANES.len()),
                row: 0,
                inside: dx > 0,
            }
        });
    }

    pub(super) fn settings_ok(&mut self, ctx: &Context) {
        let Some(Overlay::Settings { pane, row, inside }) = self.overlay else {
            return;
        };
        if !inside {
            return self.settings_move(1, 0);
        }
        let Some(&tile) = self.rows(pane).get(row) else {
            return;
        };
        // Whatever the setting opens, closing it comes back here.
        self.settings_back = self.overlay.take();
        self.open_tile(ctx, TILES[tile].0);
        self.return_to_settings();
    }

    /// Back from a list to the sections, and from the sections out.
    pub(super) fn settings_leave(&mut self) {
        if matches!(self.overlay, Some(Overlay::Settings { .. })) && !self.settings_query.is_empty()
        {
            self.settings_query.clear();
            return self.select_first();
        }
        match self.overlay {
            Some(Overlay::Settings {
                pane, inside: true, ..
            }) => {
                self.overlay = Some(Overlay::Settings {
                    pane,
                    row: 0,
                    inside: false,
                });
            }
            _ => {
                self.overlay = None;
                self.return_to_settings();
            }
        }
    }

    pub(super) fn return_to_settings(&mut self) {
        if self.overlay.is_none() {
            if let Some(back) = self.settings_back.take() {
                if !self.config.kids {
                    self.overlay = Some(back);
                }
            }
        }
    }

    pub(super) fn settings_pointer(
        &mut self,
        ctx: &Context,
        l: &Layout,
        pos: egui::Pos2,
        clicked: bool,
    ) {
        let Some(Overlay::Settings { pane, .. }) = self.overlay else {
            return;
        };
        if let Some(at) = (0..PANES.len()).find(|&i| side_rect(l, i).contains(pos)) {
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            if clicked {
                self.settings_query.clear();
                self.overlay = Some(Overlay::Settings {
                    pane: at,
                    row: 0,
                    inside: false,
                });
            }
        } else if let Some(slot) = (0..ROWS).find(|&i| row_rect(l, i).contains(pos)) {
            let Some(Overlay::Settings { row, .. }) = self.overlay else {
                return;
            };
            let row = slot + first_shown(row);
            if row >= self.rows(pane).len() {
                return;
            }
            ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            self.overlay = Some(Overlay::Settings {
                pane,
                row,
                inside: true,
            });
            if clicked {
                self.settings_ok(ctx);
            }
        } else if clicked && !panel(l).contains(pos) {
            self.overlay = None;
        }
    }

    pub(super) fn paint_settings(
        &self,
        p: &egui::Painter,
        l: &Layout,
        pane: usize,
        row: usize,
        inside: bool,
    ) {
        let s = l.s;
        let window = panel(l);
        draw::shadow(p, window, 24.0 * s, 60.0 * s, 160);
        let back = Color32::from_rgba_unmultiplied(34, 34, 48, 250);
        draw::fill(p, window, 24.0 * s, back);
        let side = Rect::from_min_size(window.min, vec2(250.0 * s, window.height()));
        draw::fill(p, side.shrink(10.0 * s), 18.0 * s, white(10));
        draw::outline(p, window, 24.0 * s, 1.0, white(34));
        let text = |at: egui::Pos2, anchor: Align2, content: &str, size: f32, color, width| {
            draw::text(p, at, anchor, content, size * s, color, width);
        };
        text(
            window.min + vec2(32.0, 42.0) * s,
            Align2::LEFT_CENTER,
            "Settings",
            24.0,
            TEXT,
            200.0 * s,
        );
        let field = Rect::from_min_size(window.min + vec2(20.0, 72.0) * s, vec2(230.0, 40.0) * s);
        draw::fill(p, field, 10.0 * s, white(18));
        let typing = !self.settings_query.is_empty();
        if typing {
            draw::outline(p, field, 10.0 * s, 1.5 * s, self.accent());
        }
        text(
            field.left_center() + vec2(16.0 * s, 0.0),
            Align2::LEFT_CENTER,
            if typing {
                &self.settings_query
            } else {
                "Type to search"
            },
            17.0,
            if typing { TEXT } else { white(120) },
            field.width() - 24.0 * s,
        );
        for (i, (name, _)) in PANES.iter().enumerate() {
            let rect = side_rect(l, i);
            if i == pane && self.settings_query.is_empty() {
                draw::fill(p, rect, 10.0 * s, white(30));
                if !inside {
                    draw::outline(p, rect, 10.0 * s, 2.0 * s, self.accent());
                }
            }
            text(
                rect.left_center() + vec2(16.0 * s, 0.0),
                Align2::LEFT_CENTER,
                name,
                18.0,
                TEXT,
                rect.width() - 24.0 * s,
            );
        }
        text(
            pos2(window.left() + 280.0 * s, window.top() + 42.0 * s),
            Align2::LEFT_CENTER,
            if !typing {
                PANES[pane].0
            } else if self.rows(pane).is_empty() {
                "Nothing found"
            } else {
                "Results"
            },
            24.0,
            TEXT,
            400.0 * s,
        );
        let first = first_shown(row);
        let shown = self
            .rows(pane)
            .into_iter()
            .enumerate()
            .skip(first)
            .take(ROWS);
        for (i, tile) in shown {
            let rect = row_rect(l, i - first);
            draw::fill(
                p,
                rect,
                10.0 * s,
                white(if inside && i == row { 30 } else { 12 }),
            );
            if inside && i == row {
                draw::outline(p, rect, 10.0 * s, 2.0 * s, self.accent());
            }
            text(
                rect.left_center() + vec2(18.0 * s, 0.0),
                Align2::LEFT_CENTER,
                TILES[tile].1,
                17.0,
                TEXT,
                rect.width() * 0.6,
            );
            let value = self.setting_value(TILES[tile].0);
            text(
                rect.right_center() - vec2(18.0 * s, 0.0),
                Align2::RIGHT_CENTER,
                value.as_deref().unwrap_or(">"),
                17.0,
                white(160),
                rect.width() * 0.35,
            );
        }
    }
}

/// Settings that fit in the window at once.
const ROWS: usize = 10;

/// The list scrolls just enough to keep the selection in it.
fn first_shown(row: usize) -> usize {
    row.saturating_sub(ROWS - 1)
}

fn panel(l: &Layout) -> Rect {
    Rect::from_center_size(l.screen.center(), vec2(960.0, 580.0) * l.s)
}

fn side_rect(l: &Layout, i: usize) -> Rect {
    let min = panel(l).min + vec2(20.0, 126.0 + i as f32 * 46.0) * l.s;
    Rect::from_min_size(min, vec2(230.0, 40.0) * l.s)
}

fn row_rect(l: &Layout, i: usize) -> Rect {
    let min = panel(l).min + vec2(270.0, 78.0 + i as f32 * 48.0) * l.s;
    Rect::from_min_size(min, vec2(666.0, 42.0) * l.s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_one_place_in_the_window() {
        for &(tile, name, _) in TILES {
            let found = PANES
                .iter()
                .flat_map(|p| p.1)
                .filter(|&&t| t == tile)
                .count();
            assert_eq!(found, usize::from(tile != Tile::All), "{name}");
        }
    }
}
