//! Real footage for a scene: a video you put there yourself, looped by mpv over
//! Rusty TV. The drawn scene is what is shown without one.
use crate::ambient::Scene;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// A click or Escape at the TV itself leaves; the remote is handled by Rusty TV.
const BINDINGS: &str = "MBTN_LEFT quit\nMBTN_RIGHT quit\nESC quit\nBS quit\n";

pub struct Film {
    pub scene: Scene,
    player: Child,
}

/// `scenes/fire.mp4`, `rain.mp4` or `waterfall.mp4` in the data folder.
fn footage(dir: &std::path::Path, scene: Scene) -> PathBuf {
    let name = match scene {
        Scene::Fire => "fire.mp4",
        Scene::Rain => "rain.mp4",
        Scene::Waterfall => "waterfall.mp4",
    };
    dir.join("scenes").join(name)
}

impl Film {
    /// `None` without a video for this scene, or without mpv.
    pub fn play(scene: Scene) -> Option<Self> {
        let dir = crate::model::data_dir();
        let video = footage(&dir, scene);
        if cfg!(test) || !video.is_file() {
            return None;
        }
        let bindings = dir.join("scenes").join("input.conf");
        std::fs::write(&bindings, BINDINGS).ok()?;
        let mut mpv = Command::new("mpv");
        mpv.args([
            "--fullscreen",
            "--loop-file=inf",
            // The app makes the sound, and these clips are short.
            "--no-audio",
            "--hwdec=auto-safe",
            "--panscan=1.0",
            "--no-osc",
            "--cursor-autohide=always",
            "--input-default-bindings=no",
            "--really-quiet",
            "--osd-duration=4000",
        ])
        .arg(format!("--input-conf={}", bindings.display()))
        .arg(format!(
            "--osd-playing-msg={}  -  left and right: change  -  OK: sound  -  Back: leave",
            scene.name()
        ))
        .arg("--")
        .arg(video)
        .stdin(Stdio::null());
        #[cfg(target_os = "linux")]
        if let Some(display) = crate::wayland::display() {
            mpv.env("WAYLAND_DISPLAY", display);
        }
        Some(Self {
            scene,
            player: mpv.spawn().ok()?,
        })
    }

    /// Closed at the TV, or it could not play.
    pub fn ended(&mut self) -> bool {
        !matches!(self.player.try_wait(), Ok(None))
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        let _ = self.player.kill();
        let _ = self.player.wait();
    }
}
