//! What a phone sends over: files, text for the clipboard and notes.
use super::menu::{Action, Menu};
use super::App;
use crate::{files, system};
use eframe::egui::Context;
use std::path::{Path, PathBuf};

impl App {
    /// Never opened by itself: it is offered, and only for films, music and pictures.
    pub(super) fn received(&mut self, ctx: &Context, path: PathBuf) {
        let now = ctx.input(|i| i.time);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.toast = Some((
            format!("Received {name} (in Downloads/Rusty TV)"),
            now + 6.0,
        ));
        if self.overlay.is_none() && !self.config.kids && files::openable(&path) {
            let menu = Menu::new("File received")
                .info(name)
                .item("Not now", Action::Close)
                .item("Open", Action::OpenFile(path));
            self.open_menu(menu);
        }
    }

    pub(super) fn open_file(&mut self, ctx: &Context, path: &Path) {
        if let Err(error) = system::run(&system::open(&path.to_string_lossy())) {
            let now = ctx.input(|i| i.time);
            self.toast = Some((format!("Could not open it: {error}"), now + 5.0));
        }
    }

    pub(super) fn copy(&mut self, ctx: &Context, text: String) {
        ctx.copy_text(text);
        let now = ctx.input(|i| i.time);
        self.toast = Some(("Copied to the clipboard".to_string(), now + 3.0));
    }

    pub(super) fn show_note(&mut self, ctx: &Context, text: String) {
        let one_line = text.replace('\n', " ");
        if !self.hub_focused {
            if let Some(command) = system::notify(&one_line) {
                let _ = system::run(&command);
            }
        }
        let now = ctx.input(|i| i.time);
        self.toast = Some((one_line, now + 10.0));
    }
}
