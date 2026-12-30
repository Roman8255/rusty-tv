//! Switching gamepads and the TV remote on and off.
use super::App;
use crate::controllers::{self, Waker};
use crate::model::Key;
use eframe::egui::Context;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

pub struct Controllers {
    tx: Sender<Key>,
    rx: Receiver<Key>,
    gamepad: Option<Arc<AtomicBool>>,
    cec: Option<Arc<AtomicBool>>,
}

impl Default for Controllers {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Controllers {
            tx,
            rx,
            gamepad: None,
            cec: None,
        }
    }
}

fn waker(ctx: &Context) -> Waker {
    let ctx = ctx.clone();
    Arc::new(move || ctx.request_repaint())
}

fn end(running: &mut Option<Arc<AtomicBool>>) {
    if let Some(stop) = running.take() {
        stop.store(true, Ordering::Relaxed);
    }
}

impl App {
    /// Starts or stops the readers to match the settings.
    pub(super) fn apply_controllers(&mut self, ctx: &Context) {
        // Tests and pictures must not touch devices.
        if cfg!(test) || self.screenshot.is_some() {
            return;
        }
        let c = &mut self.controllers;
        if !self.config.gamepad {
            end(&mut c.gamepad);
        } else if c.gamepad.is_none() {
            let stop = Arc::new(AtomicBool::new(false));
            controllers::start_gamepads(c.tx.clone(), waker(ctx), stop.clone());
            c.gamepad = Some(stop);
        }
        if !self.config.cec {
            end(&mut c.cec);
        } else if c.cec.is_none() {
            let stop = Arc::new(AtomicBool::new(false));
            match controllers::start_cec(c.tx.clone(), waker(ctx), stop.clone()) {
                Ok(()) => c.cec = Some(stop),
                Err(_) => {
                    // The card must not say "On" for something that is not running.
                    self.config.cec = false;
                    self.save();
                    let now = ctx.input(|i| i.time);
                    let hint = "TV remote needs cec-client (libCEC) to be installed";
                    self.toast = Some((hint.to_string(), now + 5.0));
                }
            }
        }
    }

    pub(super) fn drain_controllers(&mut self, ctx: &Context) {
        while let Ok(key) = self.controllers.rx.try_recv() {
            self.controller_key(ctx, key);
        }
    }

    /// Unlike the phone, a pad is often in use by the game or film in front, so
    /// nothing is passed on to it: only Home brings the hub back.
    pub(super) fn controller_key(&mut self, ctx: &Context, key: Key) {
        if key.is_media() {
            self.inject(ctx, &crate::model::Remote::Key(key));
            return;
        }
        if !self.hub_focused {
            if key == Key::Home {
                self.bring_home(ctx);
            }
            return;
        }
        if !self.awake(ctx) {
            self.mouse_at = None;
            self.handle_key(ctx, key);
        }
    }
}
