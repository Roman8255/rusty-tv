//! Quitting, sleeping, the sleep timer and starting with the computer.
use super::menu::{Action, Menu};
use super::App;
use crate::system::{self, Power};
use eframe::egui::Context;
use std::time::Duration;

/// Seconds of warning before the sleep timer runs out.
const WARNING: f64 = 60.0;

const TIMERS: [u32; 4] = [15, 30, 60, 90];

impl App {
    pub(super) fn open_power(&mut self) {
        let menu = Menu::new("Power")
            .item("Quit Rusty TV", Action::Quit)
            .item(
                format!("{} the computer", Power::Sleep.name()),
                Action::AskPower(Power::Sleep),
            )
            .item("Restart the computer", Action::AskPower(Power::Restart))
            .item("Shut down the computer", Action::AskPower(Power::ShutDown))
            .item("Cancel", Action::Close);
        self.open_menu(menu);
    }

    /// Cancel is selected, so that pressing OK twice does nothing drastic.
    pub(super) fn ask_power(&mut self, what: Power) {
        let menu = Menu::new(&format!("{} the computer?", what.name()))
            .item("Cancel", Action::Close)
            .item(what.name(), Action::Power(what));
        self.open_menu(menu);
    }

    pub(super) fn do_power(&mut self, ctx: &Context, what: Power) {
        if let Err(error) = system::run(&system::power(what)) {
            let now = ctx.input(|i| i.time);
            let message = format!("{} failed: {error}", what.name());
            self.toast = Some((message, now + 5.0));
        }
    }

    pub(super) fn open_sleep_timer(&mut self) {
        let mut menu = Menu::new("Sleep timer")
            .info("Puts the computer to sleep when the time is up.")
            .item("Off", Action::SleepTimer(0));
        for minutes in TIMERS {
            menu = menu.item(format!("{minutes} minutes"), Action::SleepTimer(minutes));
        }
        self.open_menu(menu);
    }

    pub(super) fn set_sleep_timer(&mut self, ctx: &Context, minutes: u32) {
        let now = ctx.input(|i| i.time);
        self.sleep_at = (minutes > 0).then(|| now + f64::from(minutes) * 60.0);
        self.sleep_minutes = minutes;
        let message = match minutes {
            0 => "Sleep timer off".to_string(),
            m => format!("Sleeping in {m} minutes"),
        };
        self.toast = Some((message, now + 3.0));
        // Wakes the app even while it is hidden behind a film.
        if minutes > 0 && !cfg!(test) {
            let ctx = ctx.clone();
            let total = u64::from(minutes) * 60;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(total.saturating_sub(WARNING as u64)));
                ctx.request_repaint();
                std::thread::sleep(Duration::from_secs(WARNING as u64 + 1));
                ctx.request_repaint();
            });
        }
    }

    /// Called every frame and whenever the timer thread wakes the app.
    pub(super) fn sleep_timer(&mut self, ctx: &Context) {
        let Some(at) = self.sleep_at else {
            return;
        };
        let now = ctx.input(|i| i.time);
        if now >= at {
            self.sleep_at = None;
            self.sleep_minutes = 0;
            self.do_power(ctx, Power::Sleep);
        } else if at - now <= WARNING && self.toast.is_none() {
            let message = "Sleeping in a minute. Set the sleep timer to Off to stay up.";
            self.toast = Some((message.to_string(), at));
        }
    }

    pub(super) fn toggle_autostart(&mut self, ctx: &Context) {
        let on = !self.config.autostart;
        let now = ctx.input(|i| i.time);
        match system::set_autostart(on) {
            Ok(()) => {
                self.config.autostart = on;
                self.save();
            }
            Err(error) => {
                self.toast = Some((format!("Could not change it: {error}"), now + 5.0));
            }
        }
    }
}
