//! A fireplace, rain on a window and a waterfall. Drawn and heard without any files,
//! or shown from a video where there is one.
use super::film::Film;
use super::{draw, gpu, App, Layout, Overlay};
use crate::ambient::{Scene, Sound};
use eframe::egui::{pos2, Align2, Context, Painter};
use std::sync::Arc;
use std::time::Duration;

/// Frames a second: enough for flames, and half the work of 60 on a Raspberry Pi.
const FRAME: Duration = Duration::from_millis(33);
/// How long the name of the scene stays.
const HINT: f64 = 4.0;

#[derive(Default)]
pub struct Ambient {
    sound: Option<Sound>,
    muted: bool,
    /// No audio device: not worth trying at every frame.
    silent: bool,
    gpu: Arc<gpu::Gpu>,
    /// The video playing over this window, if the scene has one.
    pub(super) film: Option<Film>,
    /// When the scene last changed.
    since: f64,
}

impl App {
    pub(super) fn open_ambient(&mut self, ctx: &Context, scene: Scene) {
        self.ambient.since = ctx.input(|i| i.time);
        self.overlay = Some(Overlay::Ambient(scene));
        self.play_ambient(scene);
    }

    fn play_ambient(&mut self, scene: Scene) {
        // Tests and pictures stay quiet.
        if cfg!(test) || self.screenshot.is_some() || self.ambient.muted || self.ambient.silent {
            return;
        }
        match &self.ambient.sound {
            Some(sound) => sound.set(scene),
            // A TV without sound still has the picture.
            None => {
                self.ambient.sound = Sound::start(scene).ok();
                self.ambient.silent = self.ambient.sound.is_none();
            }
        }
    }

    /// Left and right go through the scenes.
    pub(super) fn step_ambient(&mut self, ctx: &Context, scene: Scene, forward: bool) {
        self.open_ambient(ctx, scene.next(forward));
    }

    pub(super) fn toggle_ambient_sound(&mut self, scene: Scene) {
        self.ambient.muted = !self.ambient.muted;
        if self.ambient.muted {
            self.ambient.sound = None;
        } else {
            self.play_ambient(scene);
        }
    }

    /// The sound ends with the picture, however that was left, and waits behind other apps.
    pub(super) fn tick_ambient(&mut self, ctx: &Context) {
        if let Some(Overlay::Ambient(scene)) = self.overlay {
            if gpu::broken(&self.ambient.gpu, scene) {
                self.overlay = None;
                let now = ctx.input(|i| i.time);
                self.toast = Some(("This screen cannot draw that scene.".to_string(), now + 5.0));
            }
        }
        let Some(Overlay::Ambient(scene)) = self.overlay else {
            self.ambient.sound = None;
            self.ambient.film = None;
            return;
        };
        if self.ambient.film.as_mut().is_some_and(Film::ended) {
            self.ambient.film = None;
            self.ambient.sound = None;
            return self.bring_home(ctx);
        }
        // A change of scene replaces the video, though its window has the focus.
        let other = self.ambient.film.as_ref().is_some_and(|f| f.scene != scene);
        let fresh = self.ambient.film.is_none() && self.hub_focused;
        if (other || fresh) && self.screenshot.is_none() {
            self.ambient.film = None;
            // Only at the start and at a change: a missing video is not looked for
            // at every frame.
            if other || ctx.input(|i| i.time) - self.ambient.since < 0.5 {
                self.ambient.film = Film::play(scene);
            }
        }
        let playing = self.ambient.film.is_some();
        if playing || self.hub_focused {
            if self.ambient.sound.is_none() {
                self.play_ambient(scene);
            }
            // Under a video there is nothing to draw, only its end to notice.
            ctx.request_repaint_after(if playing { FRAME * 10 } else { FRAME });
        } else {
            self.ambient.sound = None;
        }
    }

    pub(super) fn paint_ambient(&self, p: &Painter, l: &Layout, scene: Scene, fade: f32) {
        let now = p.ctx().input(|i| i.time);
        // Pictures are taken in the first moments, when nothing has moved yet.
        let later = std::env::var("RUSTY_TV_SCENE_TIME").ok();
        let later = later.and_then(|v| v.parse().ok()).unwrap_or(7.3);
        let t = now
            + if self.screenshot.is_some() {
                later
            } else {
                0.0
            };
        let screen = l.screen;
        if self.ambient.film.is_some() {
            return draw::fill(p, screen, 0.0, eframe::egui::Color32::BLACK);
        }
        // A Raspberry Pi works on fewer pixels and lets the screen stretch them.
        // Rain has nearly everything moving, so its moving parts are the picture.
        let (size, detail) = if cfg!(target_os = "linux") && cfg!(not(target_arch = "x86_64")) {
            match scene {
                Scene::Fire => (720, 320),
                Scene::Rain => (540, 360),
                Scene::Waterfall => (540, 270),
            }
        } else {
            (2160, 1080)
        };
        let shot = gpu::Shot {
            scene,
            time: (t % 3600.0) as f32,
            fade,
            detail,
            size,
        };
        p.add(gpu::paint(self.ambient.gpu.clone(), screen, shot));
        if now - self.ambient.since < HINT && self.screenshot.is_none() {
            let sound = if self.ambient.muted { "off" } else { "on" };
            let hint = format!(
                "{}  -  left and right: change  -  OK: sound {sound}  -  Back: leave",
                scene.name()
            );
            draw::text(
                p,
                pos2(screen.center().x, screen.bottom() - 40.0 * l.s),
                Align2::CENTER_CENTER,
                &hint,
                19.0 * l.s,
                draw::white(190),
                screen.width() - 40.0,
            );
        }
    }
}
