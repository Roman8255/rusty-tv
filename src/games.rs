//! Party games: a relay between the board shown on the TV and the players' phones.
//!
//! The rules live in the TV page. Nothing a player sends here can reach the
//! computer: it is only handed on to the board.

use serde_json::{json, Value};
use std::sync::mpsc::SyncSender;

pub const MAX_PLAYERS: usize = 12;

pub fn lock(room: &std::sync::Mutex<Room>) -> std::sync::MutexGuard<'_, Room> {
    room.lock().unwrap_or_else(|e| e.into_inner())
}
const MAX_NAME: usize = 14;

/// Text waiting to be written to one socket.
pub type Outbox = SyncSender<String>;

#[derive(Debug)]
struct Player {
    no: u32,
    /// Lets the same phone take its seat again.
    key: String,
    name: String,
    link: Option<(u64, Outbox)>,
}

#[derive(Debug, Default)]
pub struct Room {
    /// A game picked on the home screen before the board was open.
    wanted: Option<&'static str>,
    board: Option<(u64, Outbox)>,
    players: Vec<Player>,
    last_no: u32,
    last_link: u64,
}

impl Room {
    /// Tells the board which game was chosen, now or when it opens.
    pub fn pick(&mut self, game: &'static str) {
        self.wanted = self.board.is_none().then_some(game);
        self.tell_board(json!({ "t": "pick", "game": game }));
    }

    pub fn take_wanted(&mut self) -> Option<&'static str> {
        self.wanted.take()
    }

    pub fn link(&mut self) -> u64 {
        self.last_link += 1;
        self.last_link
    }

    /// A full outbox means a stuck socket; the message is dropped, not waited for.
    fn tell_board(&self, value: Value) {
        if let Some((_, tx)) = &self.board {
            let _ = tx.try_send(value.to_string());
        }
    }

    /// Returns the players already seated, for the newly opened board.
    pub fn open_board(&mut self, link: u64, tx: Outbox) -> Vec<Value> {
        self.board = Some((link, tx));
        self.players
            .iter()
            .map(|p| json!({ "p": p.no, "name": p.name, "online": p.link.is_some() }))
            .collect()
    }

    pub fn close_board(&mut self, link: u64) {
        if self.board.as_ref().is_some_and(|(l, _)| *l == link) {
            self.board = None;
        }
    }

    /// Seats a player, or gives back the seat that belongs to `key`. `None` when
    /// the room is full.
    pub fn join(
        &mut self,
        link: u64,
        tx: Outbox,
        key: &str,
        name: &str,
        new_key: String,
    ) -> Option<u32> {
        let name: String = name
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_NAME)
            .collect::<String>()
            .trim()
            .to_string();
        let index = match self.players.iter().position(|p| p.key == key) {
            Some(i) => i,
            None => {
                if self.players.len() >= MAX_PLAYERS {
                    let gone = self.players.iter().position(|p| p.link.is_none())?;
                    let no = self.players.remove(gone).no;
                    self.tell_board(json!({ "t": "gone", "p": no }));
                }
                self.last_no += 1;
                self.players.push(Player {
                    no: self.last_no,
                    key: new_key,
                    name: format!("Hráč {}", self.last_no),
                    link: None,
                });
                self.players.len() - 1
            }
        };
        let player = &mut self.players[index];
        if !name.is_empty() {
            player.name = name;
        }
        let welcome =
            json!({ "t": "joined", "p": player.no, "key": player.key, "name": player.name });
        let _ = tx.try_send(welcome.to_string());
        player.link = Some((link, tx));
        let (no, name) = (player.no, player.name.clone());
        self.tell_board(json!({ "t": "join", "p": no, "name": name }));
        Some(no)
    }

    pub fn leave(&mut self, no: u32, link: u64) {
        let Some(player) = self.players.iter_mut().find(|p| p.no == no) else {
            return;
        };
        // A newer socket of the same player may already have taken over.
        if player.link.as_ref().is_some_and(|(l, _)| *l == link) {
            player.link = None;
            self.tell_board(json!({ "t": "leave", "p": no }));
        }
    }

    pub fn player_said(&self, no: u32, data: Value) {
        self.tell_board(json!({ "t": "in", "p": no, "d": data }));
    }

    /// `p` missing means everybody.
    pub fn board_said(&self, message: &Value) {
        if message["t"] != "ui" {
            return;
        }
        let to = message["p"].as_u64();
        let text = json!({ "t": "ui", "d": message["d"] }).to_string();
        for player in &self.players {
            if to.is_some_and(|p| p != u64::from(player.no)) {
                continue;
            }
            if let Some((_, tx)) = &player.link {
                let _ = tx.try_send(text.clone());
            }
        }
    }
}
