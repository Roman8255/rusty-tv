//! Which apps are on the home screen and in what order.
use super::kids::PinFor;
use super::menu::{Action, Menu};
use super::App;
use crate::apps::{self, AppEntry};
use eframe::egui::{Context, ViewportCommand};

/// Positions in `apps` of what is shown: favourites first, in their own order.
fn arrange(apps: &[AppEntry], favorites: &[String], hidden: &[String]) -> Vec<usize> {
    // The party games have a row of their own.
    let shown = |i: &usize| !hidden.contains(&apps[*i].id) && apps[*i].id != apps::GAMES;
    let first = favorites
        .iter()
        .filter_map(|id| apps.iter().position(|a| &a.id == id))
        .filter(shown);
    let rest = (0..apps.len())
        .filter(|&i| !favorites.contains(&apps[i].id))
        .filter(shown);
    first.chain(rest).collect()
}

impl App {
    /// Rebuilds what the rows show. Unknown ids are kept in the settings: the
    /// scan may still be running.
    pub(super) fn refresh_apps(&mut self) {
        self.listed = arrange(&self.apps, &self.config.favorites, &self.config.hidden);
        if self.config.kids {
            let listed = std::mem::take(&mut self.listed);
            self.listed = listed
                .into_iter()
                .filter(|&i| self.allowed(&self.apps[i].id))
                .collect();
        }
        self.recent.clear();
        if !self.config.hide_recent {
            let listed = &self.listed;
            let apps = &self.apps;
            self.recent = self
                .config
                .recent
                .iter()
                .filter_map(|id| apps.iter().position(|a| &a.id == id))
                .filter(|i| listed.contains(i))
                .take(super::SHOWN_RECENT)
                .collect();
        }
    }

    /// The menu of one app: favourite, move, hide, remove.
    pub(super) fn open_app_menu(&mut self, index: usize) {
        let Some(app) = self.apps.get(index) else {
            return;
        };
        let id = app.id.clone();
        let favorite = self.config.favorites.contains(&id);
        let mut menu = Menu::new(&app.name)
            .item("Open", Action::Open(id.clone()))
            .item(
                if favorite {
                    "Remove from favourites"
                } else {
                    "Add to favourites"
                },
                Action::Favorite(id.clone()),
            );
        if favorite {
            menu = menu
                .item("Move left", Action::MoveEarlier(id.clone()))
                .item("Move right", Action::MoveLater(id.clone()));
        }
        menu = menu.item("Hide", Action::Hide(id.clone()));
        menu = if self.config.locked.contains(&id) {
            menu.item("Remove the PIN lock", Action::Unlock(id.clone()))
        } else {
            menu.item("Lock with PIN", Action::Lock(id.clone()))
        };
        if id.starts_with(apps::CUSTOM) {
            menu = menu.item("Remove this web app", Action::Remove(id));
        }
        self.open_menu(menu.item("Cancel", Action::Close));
    }

    pub(super) fn open_library(&mut self) {
        let hidden = self.config.hidden.len();
        let mut menu = Menu::new("Apps")
            .info("Right-click an app, press M, or use Options on the phone")
            .info("to favourite, move or hide it. Add web apps in the phone's More tab.")
            .info("A version applies the next time the app is started.")
            .item(format!("Show hidden apps ({hidden})"), Action::ShowHidden);
        for &(id, name, ..) in apps::VERSIONS {
            let desktop = self.config.desktop_apps.iter().any(|d| d == id);
            let version = if desktop { "desktop" } else { "TV" };
            menu = menu.item(
                format!("{name}: {version} version"),
                Action::SwitchVersion(id.to_string()),
            );
        }
        let menu = menu.item("Close", Action::Close);
        self.open_menu(menu);
    }

    pub(super) fn run_action(&mut self, ctx: &Context, action: Action) {
        let config = &mut self.config;
        match action {
            Action::Close => return,
            Action::Lock(id) => return self.lock_app(ctx, id),
            Action::Unlock(id) => return self.ask_pin(PinFor::Unlock(id)),
            Action::AskPower(what) => return self.ask_power(what),
            Action::Power(what) => return self.do_power(ctx, what),
            Action::SleepTimer(minutes) => return self.set_sleep_timer(ctx, minutes),
            Action::OpenFile(path) => return self.open_file(ctx, &path),
            Action::Panel(panel) => return self.open_panel(ctx, panel),
            Action::ShowMac => return self.show_mac(),
            Action::Casting => return self.toggle_casting(ctx),
            Action::AddonsFolder => return self.open_addons(ctx),
            Action::Quit => return ctx.send_viewport_cmd(ViewportCommand::Close),
            Action::SwitchVersion(id) => {
                if config.desktop_apps.contains(&id) {
                    config.desktop_apps.retain(|d| d != &id);
                } else {
                    config.desktop_apps.push(id);
                }
                apps::choose_versions(&mut self.apps, &config.desktop_apps);
                self.save();
                return self.open_library();
            }
            Action::Open(id) => {
                if let Some(index) = self.apps.iter().position(|a| a.id == id) {
                    self.launch(ctx, index);
                }
                return;
            }
            Action::Favorite(id) => {
                if config.favorites.contains(&id) {
                    config.favorites.retain(|f| f != &id);
                } else {
                    config.favorites.push(id);
                }
            }
            Action::MoveEarlier(id) | Action::MoveLater(id) if !config.favorites.contains(&id) => {}
            Action::MoveEarlier(id) => {
                if let Some(at) = config.favorites.iter().position(|f| f == &id) {
                    config.favorites.swap(at, at.saturating_sub(1));
                }
            }
            Action::MoveLater(id) => {
                if let Some(at) = config.favorites.iter().position(|f| f == &id) {
                    let last = config.favorites.len() - 1;
                    config.favorites.swap(at, (at + 1).min(last));
                }
            }
            Action::Hide(id) => config.hidden.push(id),
            Action::ShowHidden => config.hidden.clear(),
            Action::Remove(id) => {
                config.web_apps.retain(|w| apps::custom_id(&w.url) != id);
                config.favorites.retain(|f| f != &id);
                config.hidden.retain(|f| f != &id);
                config.recent.retain(|f| f != &id);
                self.apps.retain(|a| a.id != id);
            }
        }
        self.save();
        self.refresh_apps();
        self.follow = true;
    }

    /// An app added from the phone. The server has checked name and address.
    pub(super) fn add_web_app(&mut self, ctx: &Context, name: String, url: String) {
        let id = apps::custom_id(&url);
        let now = ctx.input(|i| i.time);
        if self.config.kids {
            self.toast = Some(("Not in kids mode".to_string(), now + 3.0));
            return;
        }
        if self.apps.iter().any(|a| a.id == id) {
            self.toast = Some(("That app is already there".to_string(), now + 3.0));
            return;
        }
        let app = apps::web(&name, &url);
        // After the built-in and the earlier added web apps.
        let at = self
            .apps
            .iter()
            .take_while(|a| a.id.starts_with("web:") || a.id.starts_with(apps::CUSTOM))
            .count();
        self.apps.insert(at, app);
        self.config.web_apps.push(crate::model::WebApp {
            name: name.clone(),
            url,
        });
        self.save();
        self.refresh_apps();
        self.toast = Some((format!("Added {name}"), now + 3.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favourites_lead_and_hidden_apps_are_left_out() {
        let apps = apps::builtin();
        let ids = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let order = arrange(&apps, &ids(&["web:voyo", "gone"]), &ids(&["web:spotify"]));
        let names: Vec<&str> = order.iter().map(|&i| apps[i].name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Voyo",
                "YouTube",
                "Netflix",
                "Orange TV",
                "Magio GO",
                "JOJ Play",
                "STVR",
                "Antik TV",
                "O2 TV",
                "Disney+",
                "HBO Max",
                "Prime Video",
                "Twitch",
                "Fireplace",
                "Rain",
                "Waterfall"
            ]
        );
    }
}
