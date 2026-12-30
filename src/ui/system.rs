//! The System card: the computer's own settings, casting and add-ons.
use super::menu::{Action, Menu};
use super::App;
use crate::system::{self, Panel};
use crate::{apps, model};
use eframe::egui::Context;
use std::process::{Child, Command, Stdio};

/// Running casting receivers; they end with Rusty TV.
#[derive(Default)]
pub struct Casting(Vec<Child>);

impl Casting {
    pub fn on(&self) -> bool {
        !self.0.is_empty()
    }

    fn stop(&mut self) {
        for mut child in self.0.drain(..) {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// Starts whichever receivers are installed.
    fn start(&mut self) {
        // Tests must not open network receivers.
        if cfg!(test) {
            return;
        }
        for command in system::receivers() {
            let started = Command::new(&command[0])
                .args(&command[1..])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
            self.0.extend(started);
        }
    }
}

impl Drop for Casting {
    fn drop(&mut self) {
        self.stop();
    }
}

impl App {
    pub(super) fn open_system(&mut self) {
        let casting = if self.casting.on() {
            "Stop casting receivers"
        } else {
            "Start casting receivers (AirPlay, DLNA)"
        };
        let menu = Menu::new("System")
            .item("Network and Wi-Fi settings", Action::Panel(Panel::Network))
            .item("Display settings", Action::Panel(Panel::Display))
            .item("Wake-on-LAN address", Action::ShowMac)
            .item(casting, Action::Casting)
            .item("Open the add-ons folder", Action::AddonsFolder)
            .item("Close", Action::Close);
        self.open_menu(menu);
    }

    pub(super) fn show_mac(&mut self) {
        let menu = Menu::new("Wake-on-LAN");
        let menu = match system::mac_address(&self.info.ip) {
            Some(mac) => menu
                .info(format!("Hardware address: {mac}"))
                .info("Enter it in a Wake-on-LAN app on your phone, and allow")
                .info("waking over the network in this computer's settings."),
            None => menu.info("The hardware address could not be read."),
        };
        self.open_menu(menu.item("Close", Action::Close));
    }

    pub(super) fn toggle_casting(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        let message = if self.casting.on() {
            self.casting.stop();
            "Casting stopped"
        } else {
            self.casting.start();
            if self.casting.on() {
                "Casting to \"Rusty TV\" is on"
            } else if cfg!(target_os = "macos") {
                "Install uxplay, or use AirPlay Receiver in System Settings"
            } else {
                "Install uxplay (AirPlay) or gmediarender (DLNA) first"
            }
        };
        self.toast = Some((message.to_string(), now + 6.0));
    }

    pub(super) fn open_panel(&mut self, ctx: &Context, panel: Panel) {
        self.run_command(ctx, &system::settings_panel(panel));
    }

    pub(super) fn open_addons(&mut self, ctx: &Context) {
        let dir = apps::addons_dir();
        if std::fs::create_dir_all(&dir).is_ok() {
            self.run_command(ctx, &system::open(&dir.to_string_lossy()));
        }
        let now = ctx.input(|i| i.time);
        if model::demo() || self.toast.is_none() {
            let hint = "Put .json files there, then restart Rusty TV";
            self.toast = Some((hint.to_string(), now + 6.0));
        }
    }

    fn run_command(&mut self, ctx: &Context, command: &[String]) {
        if let Err(error) = system::run(command) {
            let now = ctx.input(|i| i.time);
            self.toast = Some((format!("Could not open it: {error}"), now + 5.0));
        }
    }
}
