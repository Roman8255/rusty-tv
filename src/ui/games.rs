//! The row of party games under the apps.

use super::draw::{self, white};
use super::{App, Layout};
use crate::apps;
use eframe::egui::{Align2, Color32, Context, Painter, Rect};

/// The same ids, names and order as in `web/games/`.
const LIST: [(&str, &str, [u8; 3]); 12] = [
    ("ludo", "Človeče", [190, 52, 46]),
    ("ladders", "Hady a rebríky", [36, 128, 72]),
    ("cards", "Farby", [146, 64, 172]),
    ("ships", "Lode", [24, 98, 170]),
    ("quiz", "Kvíz", [188, 108, 12]),
    ("draw", "Kresli a hádaj", [20, 132, 132]),
    ("bluff", "Bluf", [92, 80, 190]),
    ("who", "Kto z nás", [178, 50, 110]),
    ("snakes", "Hadíky", [86, 130, 30]),
    ("pong", "Pong pre 4", [62, 66, 84]),
    ("bombs", "Bomby", [130, 72, 40]),
    ("reflex", "Reflex", [170, 138, 16]),
];

impl App {
    /// Indices into `LIST`; empty where games may not be opened.
    pub(super) fn games(&self) -> std::ops::Range<usize> {
        let hidden = self.config.hidden.iter().any(|id| id == apps::GAMES);
        if hidden || !self.allowed(apps::GAMES) {
            0..0
        } else {
            0..LIST.len()
        }
    }

    pub(super) fn open_game(&mut self, ctx: &Context, col: usize) {
        let Some(&(id, ..)) = LIST.get(col) else {
            return;
        };
        let Some(board) = self.apps.iter().position(|a| a.id == apps::GAMES) else {
            return;
        };
        crate::games::lock(&self.info.room).pick(id);
        self.launch(ctx, board);
    }

    /// Returns the name to write under the tile.
    pub(super) fn paint_game(
        &self,
        p: &Painter,
        l: &Layout,
        rect: Rect,
        col: usize,
        grow: f32,
    ) -> String {
        let (_, name, [r, g, b]) = LIST[col];
        let color = Color32::from_rgb(r, g, b);
        draw::gradient(p, rect, 18.0 * l.s, self.gradient.id(), color);
        draw::text(
            p,
            rect.center(),
            Align2::CENTER_CENTER,
            name,
            (30.0 + 2.0 * grow) * l.s,
            white(240),
            rect.width() - 16.0 * l.s,
        );
        name.to_string()
    }
}
