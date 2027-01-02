//! Draws the home screen without a window and reads back what was written.
#![allow(dead_code)]
use super::*;
use crate::model::Stop;
use eframe::egui::{RawInput, Shape, TextureId};

const CUT: &str = " [cut off]";

pub(super) struct Tv {
    pub ctx: Context,
    pub app: App,
    pub remote: mpsc::Sender<Remote>,
    time: f64,
    painted: Vec<TextureId>,
}

impl Tv {
    pub fn new() -> Self {
        let ctx = Context::default();
        let (remote, rx) = mpsc::channel();
        let info = ServerInfo {
            live_off: Default::default(),
            fields: Default::default(),
            ip: "192.168.1.50".into(),
            port: 6767,
            stop: Arc::new(Stop::default()),
            pair_url: "http://192.168.1.50:6767/#demo".into(),
            pin: "123456".into(),
            games_url: String::new(),
            room: Default::default(),
        };
        let serve: Serve = Box::new(|_| Err(std::io::Error::other("no server in tests")));
        let mut app = App::new(&ctx, Config::default(), rx, info, serve);
        // The app scan runs on a thread of its own.
        for _ in 0..500 {
            app.poll_workers(&ctx);
            if app.scan.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        app.config.no_animations = true;
        Tv {
            ctx,
            app,
            remote,
            time: 0.0,
            painted: Vec::new(),
        }
    }

    /// Draws a frame and returns every piece of text on it.
    pub fn draw(&mut self) -> Vec<String> {
        self.draw_with(Vec::new())
    }

    pub fn draw_with(&mut self, events: Vec<eframe::egui::Event>) -> Vec<String> {
        fn read(shape: &Shape, out: &mut Vec<String>) {
            match shape {
                Shape::Text(text) => {
                    // Marked, so that tests can find text that did not fit.
                    let cut = if text.galley.elided { CUT } else { "" };
                    out.push(format!("{}{cut}", text.galley.text()));
                }
                Shape::Vec(shapes) => shapes.iter().for_each(|s| read(s, out)),
                _ => {}
            }
        }
        // Short enough that a press and a release make a click.
        self.time += 0.1;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            app.drain_remote(&ctx);
            app.frame(ui);
        });
        let mut texts = Vec::new();
        output
            .shapes
            .iter()
            .for_each(|s| read(&s.shape, &mut texts));
        // Nothing here uploads textures.
        output.textures_delta.clear();
        fn textures(shape: &Shape, out: &mut Vec<TextureId>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|s| textures(s, out)),
                Shape::Noop | Shape::Text(_) => {}
                other => out.push(other.texture_id()),
            }
        }
        self.painted.clear();
        for shape in &output.shapes {
            textures(&shape.shape, &mut self.painted);
        }
        texts
    }

    /// How many times a texture is painted in the next frame.
    pub fn pictures(&mut self, id: TextureId) -> usize {
        self.draw();
        self.painted.iter().filter(|&&t| t == id).count()
    }

    pub fn sees(&mut self, text: &str) -> bool {
        self.draw().iter().any(|t| t.contains(text))
    }

    /// Presses a settings card by the start of its label.
    pub fn press_setting(&mut self, name: &str) {
        let tiles = self.app.tiles();
        let col = (0..tiles.len())
            .find(|&i| self.app.setting_label(tiles[i]).starts_with(name))
            .unwrap_or_else(|| panic!("no setting called {name}"));
        self.app.overlay = None;
        self.app.focus.set(SETTINGS, col);
        self.app.follow = true;
        self.app.activate(&self.ctx.clone());
    }
}

#[test]
fn every_setting_is_drawn() {
    let mut tv = Tv::new();
    assert!(tv.sees("Rusty TV"));
    for col in 0..TILES.len() {
        tv.app.focus.set(SETTINGS, col);
        tv.app.follow = true;
        let label = tv.app.setting_label(col);
        tv.draw();
        assert!(tv.sees(&label), "{label} is not on screen");
    }
}

#[test]
fn web_apps_can_be_added_favourited_hidden_and_removed() {
    let mut tv = Tv::new();
    let add = Remote::AddApp {
        name: "Stream".into(),
        url: "https://stream.example".into(),
    };
    tv.remote.send(add).unwrap();
    assert!(tv.sees("Stream"));
    let id = crate::apps::custom_id("https://stream.example");
    let index = tv.app.apps.iter().position(|a| a.id == id).unwrap();

    tv.app.open_app_menu(index);
    assert!(tv.sees("Add to favourites"));
    tv.app.menu.pick = 1;
    tv.app.activate(&tv.ctx.clone());
    assert_eq!(tv.app.listed[0], index);

    let ctx = tv.ctx.clone();
    tv.app.run_action(&ctx, menu::Action::Hide(id.clone()));
    assert!(!tv.app.listed.contains(&index));
    tv.press_setting("Apps");
    assert!(tv.sees("Show hidden apps (1)"));
    tv.app.activate(&ctx);
    assert!(tv.app.listed.contains(&index));

    tv.app.run_action(&ctx, menu::Action::Remove(id.clone()));
    assert!(tv.app.apps.iter().all(|a| a.id != id));
}

#[test]
fn power_asks_first_and_the_timer_and_autostart_toggle() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    tv.press_setting("Power");
    assert!(tv.sees("Shut down the computer"));
    tv.app.menu.pick = 3;
    tv.app.activate(&ctx);
    assert!(tv.sees("Shut down the computer?"));
    assert_eq!(tv.app.menu.items[tv.app.menu.pick].1, menu::Action::Close);

    tv.press_setting("Sleep timer");
    tv.app.menu.pick = 1;
    tv.app.activate(&ctx);
    tv.draw();
    assert!(tv.sees("Sleep timer: 15 min"));

    tv.press_setting("Start with computer");
    assert!(tv.app.config.autostart);
    assert!(crate::system::autostart_file().unwrap().is_file() || cfg!(windows));
    tv.press_setting("Start with computer");
    assert!(!tv.app.config.autostart);
}

#[test]
fn the_screensaver_starts_when_idle_and_the_first_press_only_wakes() {
    let mut tv = Tv::new();
    tv.press_setting("Theme");
    tv.press_setting("Screensaver");
    assert_eq!((tv.app.config.theme, tv.app.config.screensaver), (1, 2));
    tv.draw();
    tv.app.last_input -= 121.0;
    let ctx = tv.ctx.clone();
    tv.app.tick_saver(&ctx);
    assert!(tv.app.saver);
    let focus = tv.app.focus;
    tv.remote.send(Remote::Key(Key::Down)).unwrap();
    tv.draw();
    assert!(!tv.app.saver);
    assert_eq!(tv.app.focus, focus);
}

#[test]
fn a_pad_moves_the_hub_but_never_types_into_another_app() {
    let mut tv = Tv::new();
    tv.press_setting("Gamepad");
    tv.press_setting("TV remote");
    assert!(tv.app.config.gamepad && tv.app.config.cec);
    tv.app.overlay = None;
    tv.draw();
    let ctx = tv.ctx.clone();
    tv.app.go_home();
    let start = tv.app.focus;
    tv.app.controller_key(&ctx, Key::Down);
    assert_ne!(tv.app.focus, start);
    tv.app.hub_focused = false;
    let held = tv.app.focus;
    tv.app.controller_key(&ctx, Key::Down);
    assert_eq!(tv.app.focus, held);
}

#[test]
fn kids_mode_shows_only_favourites_until_the_parent_pin() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    tv.press_setting("Kids mode");
    assert!(!tv.app.config.kids, "needs a favourite first");
    tv.app
        .run_action(&ctx, menu::Action::Favorite("web:youtube".into()));

    tv.press_setting("Kids mode");
    assert!(tv.sees("Choose a parent PIN"));
    tv.remote.send(Remote::Text("2580".into())).unwrap();
    tv.draw();
    tv.app.activate(&ctx);
    assert!(tv.app.config.kids);
    assert_eq!(tv.app.listed.len(), 1);
    assert_eq!(tv.app.tiles().len(), 1);
    assert!(!tv.sees("Spotify") && !tv.sees("Port"));

    let spotify = tv.app.apps.iter().position(|a| a.id == "web:spotify");
    tv.app.launch(&ctx, spotify.unwrap());
    assert!(tv.app.running.is_empty());

    tv.press_setting("Kids mode");
    tv.app.activate(&ctx);
    assert!(tv.app.config.kids, "0000 is the wrong PIN");
    tv.press_setting("Kids mode");
    tv.remote.send(Remote::Text("2580".into())).unwrap();
    tv.draw();
    tv.app.activate(&ctx);
    assert!(!tv.app.config.kids);
}

#[test]
fn every_profile_has_its_own_favourites() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    tv.app
        .run_action(&ctx, menu::Action::Favorite("web:voyo".into()));
    tv.press_setting("Profile");
    assert!(tv.app.config.favorites.is_empty());
    tv.press_setting("Profile");
    tv.press_setting("Profile");
    assert_eq!(tv.app.config.favorites, ["web:voyo"]);
}

#[test]
fn a_received_film_is_offered_but_not_opened_and_notes_are_shown() {
    let mut tv = Tv::new();
    tv.remote
        .send(Remote::File("/tmp/x/film.mp4".into()))
        .unwrap();
    assert!(tv.sees("File received"));
    assert_eq!(tv.app.menu.items[tv.app.menu.pick].1, menu::Action::Close);
    tv.app.overlay = None;
    tv.remote
        .send(Remote::Message("Dinner is ready".into()))
        .unwrap();
    assert!(tv.sees("Dinner is ready"));
}

#[test]
fn the_system_card_offers_settings_casting_and_addons() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    tv.press_setting("System");
    assert!(tv.sees("Network and Wi-Fi settings"));
    tv.app.menu.pick = 2;
    tv.app.activate(&ctx);
    assert!(tv.sees("Hardware address"));
    tv.app.run_action(&ctx, menu::Action::Casting);
    assert!(!tv.app.casting.on());
}

#[test]
fn no_text_is_cut_off() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    let mut cut = Vec::new();
    let mut check = |tv: &mut Tv| {
        tv.draw();
        cut.extend(tv.draw().into_iter().filter(|t| t.ends_with(CUT)));
    };
    for col in 0..tv.app.tiles().len() {
        tv.app.focus.set(SETTINGS, col);
        tv.app.follow = true;
        check(&mut tv);
    }
    for name in ["Apps", "Power", "Sleep timer", "System"] {
        tv.press_setting(name);
        check(&mut tv);
    }
    tv.app.show_mac();
    check(&mut tv);
    tv.app.ask_power(crate::system::Power::ShutDown);
    check(&mut tv);
    tv.app.open_app_menu(0);
    check(&mut tv);
    tv.app.overlay = Some(Overlay::Pin(Default::default()));
    check(&mut tv);
    tv.app.received(&ctx, "/tmp/film.mp4".into());
    check(&mut tv);
    tv.app.open_sync(&ctx);
    check(&mut tv);
    assert!(cut.is_empty(), "{cut:?}");
}

#[test]
fn a_note_wakes_the_screensaver_and_is_still_shown() {
    let mut tv = Tv::new();
    tv.app.saver = true;
    tv.remote
        .send(Remote::Message("Dinner is ready".into()))
        .unwrap();
    assert!(tv.sees("Dinner is ready"));
    assert!(!tv.app.saver);
}

#[test]
fn the_click_that_wakes_the_screen_opens_nothing() {
    use eframe::egui::{Event, PointerButton};
    let mut tv = Tv::new();
    tv.draw();
    // The address button in the top bar, which opens the pairing window.
    let l = Layout::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0)), 0);
    let pos = tv.app.address_rect(&l).center();
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    tv.app.saver = true;
    tv.draw_with(vec![Event::PointerMoved(pos), button(true)]);
    tv.draw_with(vec![button(false)]);
    assert!(!tv.app.saver);
    assert_eq!(tv.app.overlay, None);
    // The next click works as usual.
    tv.draw_with(vec![button(true)]);
    tv.draw_with(vec![button(false)]);
    assert!(matches!(tv.app.overlay, Some(Overlay::Pair { .. })));
}

#[test]
fn a_sent_link_is_listed_and_can_be_closed() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    for url in ["https://a.example", "https://b.example"] {
        tv.remote.send(Remote::OpenLink(url.into())).unwrap();
        tv.draw();
    }
    assert_eq!(tv.app.running.len(), 1);
    tv.app.open_switcher();
    tv.draw();
    assert!(tv.sees("Link"));
    tv.app.switcher_ask_close();
    assert!(tv.sees("Close Link?"));
    tv.app.switcher_step(false, false);
    tv.app.switcher_step(false, false);
    tv.app.activate(&ctx);
    assert!(tv.app.running.is_empty());
}

#[test]
fn a_locked_app_opens_only_with_the_parent_pin() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    let pin = |tv: &mut Tv, digits: &str| {
        tv.remote.send(Remote::Text(digits.into())).unwrap();
        tv.draw();
        tv.app.activate(&tv.ctx.clone());
    };
    let id = "web:youtube".to_string();
    tv.app.run_action(&ctx, menu::Action::Lock(id.clone()));
    assert!(tv.sees("Choose a parent PIN"));
    pin(&mut tv, "1470");
    assert_eq!(tv.app.config.locked, std::slice::from_ref(&id));
    assert!(!tv.app.config.kids);

    tv.app.run_action(&ctx, menu::Action::Open(id.clone()));
    assert!(tv.app.running.is_empty() && tv.sees("Parent PIN"));
    pin(&mut tv, "0000");
    assert!(tv.app.running.is_empty());
    tv.app.run_action(&ctx, menu::Action::Open(id.clone()));
    pin(&mut tv, "1470");
    assert_eq!(tv.app.running.len(), 1);

    // Switching back to it asks again.
    tv.app.open_switcher();
    tv.app.activate(&ctx);
    assert!(matches!(tv.app.overlay, Some(Overlay::Pin(_))));

    tv.app.run_action(&ctx, menu::Action::Unlock(id));
    pin(&mut tv, "1470");
    assert!(tv.app.config.locked.is_empty());
}

#[test]
fn the_screensaver_shows_the_wallpaper_photo() {
    let mut tv = Tv::new();
    let photo = ColorImage::filled([4, 4], Color32::RED);
    let texture = tv.ctx.load_texture("photo", photo, Default::default());
    let id = texture.id();
    tv.app.wallpaper = Some(texture);
    assert_eq!(tv.pictures(id), 1);
    // Once behind the home screen, once more over it for the screensaver.
    tv.app.saver = true;
    assert_eq!(tv.pictures(id), 2);
}

#[test]
fn the_audio_offset_is_tried_with_arrows_and_saved_with_ok() {
    let mut tv = Tv::new();
    tv.press_setting("Audio offset");
    assert!(tv.sees("+0 ms"));
    let press = |tv: &mut Tv, key| {
        tv.remote.send(Remote::Key(key)).unwrap();
        tv.draw();
    };
    press(&mut tv, Key::Right);
    press(&mut tv, Key::Right);
    press(&mut tv, Key::Down);
    assert!(tv.sees("+19 ms"));
    assert_eq!(tv.app.config.audio_offset_ms, 0);
    press(&mut tv, Key::Ok);
    assert_eq!(tv.app.config.audio_offset_ms, 19);
    assert_eq!(tv.app.overlay, None);

    tv.press_setting("Audio offset");
    press(&mut tv, Key::Left);
    press(&mut tv, Key::Back);
    assert_eq!(tv.app.config.audio_offset_ms, 19);
}

#[test]
fn leaving_the_audio_calibration_cancels_it() {
    let mut tv = Tv::new();
    tv.press_setting("Audio offset");
    tv.remote.send(Remote::Key(Key::Right)).unwrap();
    tv.draw();
    // What `logic` sets when another window is in front.
    tv.app.hub_focused = false;
    tv.draw();
    assert_eq!(tv.app.overlay, None);
    assert!(tv.app.sync.is_none());
    assert_eq!(tv.app.config.audio_offset_ms, 0);
}

#[test]
fn a_tap_that_moves_presses_and_releases_at_once_clicks() {
    use eframe::egui::{Event, PointerButton};
    let mut tv = Tv::new();
    tv.draw();
    let l = Layout::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0)), 0);
    let pos = tv.app.address_rect(&l).center();
    let button = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    tv.draw_with(vec![Event::PointerMoved(pos), button(true), button(false)]);
    assert!(matches!(tv.app.overlay, Some(Overlay::Pair { .. })));
}

#[test]
fn youtube_can_be_switched_to_its_computer_version() {
    let mut tv = Tv::new();
    let address = |tv: &Tv| {
        let app = tv.app.apps.iter().find(|a| a.id == "web:youtube").unwrap();
        match &app.target {
            apps::Target::Web(url) => url.clone(),
            _ => unreachable!(),
        }
    };
    assert!(address(&tv).ends_with("/tv"));
    let ctx = eframe::egui::Context::default();
    let switch = super::menu::Action::SwitchVersion("web:youtube".to_string());
    tv.app.run_action(&ctx, switch.clone());
    assert!(!address(&tv).ends_with("/tv"));
    tv.app.run_action(&ctx, switch);
    assert!(address(&tv).ends_with("/tv"));
}

#[test]
fn all_settings_window_toggles_and_comes_back() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    tv.press_setting("All settings");
    assert!(tv.sees("Appearance"));
    // Into the first section, down to the accent colour, and change it.
    tv.app.handle_key(&ctx, Key::Right);
    tv.app.handle_key(&ctx, Key::Down);
    let accent = tv.app.config.accent;
    tv.app.handle_key(&ctx, Key::Ok);
    assert_ne!(tv.app.config.accent, accent);
    assert!(matches!(tv.app.overlay, Some(Overlay::Settings { .. })));
    // What a row opens closes back into the window.
    tv.app.handle_key(&ctx, Key::Up);
    tv.app.handle_key(&ctx, Key::Ok);
    assert!(matches!(tv.app.overlay, Some(Overlay::Wallpaper { .. })));
    tv.app.handle_key(&ctx, Key::Back);
    tv.draw();
    assert!(matches!(tv.app.overlay, Some(Overlay::Settings { .. })));
    tv.app.handle_key(&ctx, Key::Back);
    tv.app.handle_key(&ctx, Key::Back);
    assert_eq!(tv.app.overlay, None);
}

#[test]
fn typing_in_the_settings_window_finds_a_setting() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    tv.press_setting("All settings");
    tv.remote.send(Remote::Text("clock".into())).unwrap();
    assert!(tv.sees("Results"));
    let was = tv.app.config.clock_12h;
    tv.app.handle_key(&ctx, Key::Ok);
    assert_ne!(tv.app.config.clock_12h, was);
    // Back first forgets what was typed, and only then closes.
    tv.app.handle_key(&ctx, Key::Back);
    tv.app.handle_key(&ctx, Key::Back);
    assert_eq!(tv.app.overlay, None);
}

#[test]
fn the_all_apps_card_opens_a_window_that_can_be_searched() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    tv.app.focus.set(APPS, 0);
    tv.app.handle_key(&ctx, Key::Ok);
    assert_eq!(tv.app.overlay, Some(Overlay::AllApps { pick: 0 }));
    tv.remote.send(Remote::Text("spot".into())).unwrap();
    assert!(tv.sees("Spotify"));
    assert_eq!(tv.app.grid().len(), 1);
    tv.app.handle_key(&ctx, Key::Back);
    assert!(tv.app.grid().len() > 1);
    tv.app.handle_key(&ctx, Key::Back);
    assert_eq!(tv.app.overlay, None);
}

#[test]
fn every_logo_belongs_to_an_app() {
    let tv = Tv::new();
    for (key, url) in crate::icons::LOGOS {
        let id = format!("web:{key}");
        assert!(tv.app.apps.iter().any(|a| a.id == id), "{key}");
        assert!(url.starts_with("https://"), "{url}");
    }
}

#[test]
fn recent_shows_only_the_last_two() {
    let mut tv = Tv::new();
    let ids: Vec<String> = tv.app.apps.iter().take(4).map(|a| a.id.clone()).collect();
    for id in &ids {
        tv.app.remember(id.clone());
    }
    let shown: Vec<&str> = tv
        .app
        .recent
        .iter()
        .map(|&i| tv.app.apps[i].id.as_str())
        .collect();
    assert_eq!(shown, [&ids[3], &ids[2]]);
}

#[test]
fn a_screen_scaled_up_threefold_still_fits() {
    // 1920x1080 at the factor a TV with a made-up physical size leads to.
    let small = Layout::new(Rect::from_min_size(pos2(0.0, 0.0), vec2(604.0, 340.0)), 100);
    let normal = Layout::new(
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1280.0, 720.0)),
        100,
    );
    assert!(small.tile.x / small.screen.width() <= normal.tile.x / normal.screen.width());
}

#[test]
fn an_update_is_offered_at_the_top_right() {
    let mut tv = Tv::new();
    tv.app.updates = super::update::Updates::sample();
    let title = "Rusty TV 9.9.9 is out".to_string();
    assert!(tv.draw().contains(&title));
    // It waits to be selected: the focus has not moved.
    assert_ne!(tv.app.focus.row, TOP);
    let ctx = tv.ctx.clone();
    tv.app.focus.set(TOP, 0);
    for key in [Key::Right, Key::Right, Key::Ok] {
        tv.app.handle_key(&ctx, key);
    }
    assert_eq!(tv.app.overlay, Some(Overlay::Update { yes: true }));
    assert!(tv.draw().iter().any(|t| t == "Update now"));
    // Later takes the card away and leaves the selection on something that exists.
    tv.app.handle_key(&ctx, Key::Left);
    tv.app.handle_key(&ctx, Key::Ok);
    assert_eq!(tv.app.overlay, None);
    assert!(!tv.draw().contains(&title));
    assert_eq!((tv.app.focus.row, tv.app.focus.col()), (TOP, 1));
}

#[test]
fn the_fireplace_opens_changes_and_closes() {
    let mut tv = Tv::new();
    let ctx = tv.ctx.clone();
    let fire = tv.app.apps.iter().position(|a| a.id == "web:fire").unwrap();
    tv.app.launch(&ctx, fire);
    assert_eq!(tv.app.overlay, Some(Overlay::Ambient(Scene::Fire)));
    assert_eq!(tv.app.config.recent.first().unwrap(), "web:fire");
    assert!(tv.draw().iter().any(|t| t.starts_with("Fireplace")));
    tv.app.handle_key(&ctx, Key::Right);
    assert_eq!(tv.app.overlay, Some(Overlay::Ambient(Scene::Rain)));
    tv.app.handle_key(&ctx, Key::Left);
    tv.app.handle_key(&ctx, Key::Left);
    assert_eq!(tv.app.overlay, Some(Overlay::Ambient(Scene::Waterfall)));
    tv.draw();
    tv.app.handle_key(&ctx, Key::Back);
    assert_eq!(tv.app.overlay, None);
}
