#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod ambient;
mod apps;
mod controllers;
mod eq;
mod files;
mod games;
mod icons;
mod input;
mod model;
mod running;
mod screen;
mod server;
mod sync;
mod system;
mod ui;
mod update;
#[cfg(target_os = "linux")]
mod volume;
#[cfg(target_os = "linux")]
mod wayland;

use eframe::egui;
use std::sync::{mpsc, Arc};

fn icon() -> egui::IconData {
    let png = include_bytes!("../assets/icon.png");
    image::load_from_memory(png)
        .map(|image| {
            let image = image.into_rgba8();
            let (width, height) = image.dimensions();
            egui::IconData {
                rgba: image.into_raw(),
                width,
                height,
            }
        })
        .unwrap_or_default()
}

/// When the X server goes away under a window that is drawing, as it does when a
/// TV session is stopped, winit panics. A core dump then takes long enough to keep
/// the remote's port from the next start, so just leave.
#[cfg(target_os = "linux")]
fn leave_quietly_when_the_display_goes() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        report(info);
        let from_winit = info.location().is_some_and(|l| l.file().contains("winit-"));
        let message = info.payload().downcast_ref::<String>();
        if from_winit && message.is_some_and(|m| m.contains("Connection(")) {
            std::process::exit(1);
        }
    }));
}

fn main() -> eframe::Result {
    #[cfg(target_os = "linux")]
    leave_quietly_when_the_display_goes();
    // Also how an update checks that a downloaded program runs at all.
    if std::env::args().any(|a| a == "--version") {
        println!("rusty-tv {}", update::CURRENT);
        return Ok(());
    }
    let fullscreen = std::env::args().any(|a| a == "--fullscreen")
        || (!model::demo() && model::Config::load().start_fullscreen);
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("rusty-tv")
            .with_icon(icon())
            .with_title("Rusty TV")
            .with_inner_size([1280.0, 720.0])
            .with_min_inner_size([800.0, 450.0])
            .with_fullscreen(fullscreen),
        ..Default::default()
    };
    // Behind a Wayland app, XWayland shows our hidden window once a second, and waiting for that
    // holds up everything the phone sends. No vsync there; `App::logic` paces the frames.
    #[cfg(target_os = "linux")]
    if wayland::display().is_some() {
        options.glow_options.vsync = false;
    }
    let result = eframe::run_native(
        "Rusty TV",
        options,
        Box::new(|cc| {
            let (tx, rx) = mpsc::channel();
            let ctx = cc.egui_ctx.clone();
            let fields = Arc::<model::Fields>::default();
            #[cfg(target_os = "linux")]
            {
                let fields = fields.clone();
                std::thread::Builder::new()
                    .name("fields".into())
                    .spawn(move || wayland::watch_fields(|open| fields.app(open)))?;
            }
            // Kept so that Settings can move the remote to another port.
            let serve: ui::Serve = Box::new(move |port| {
                let ctx = ctx.clone();
                server::start(
                    port,
                    tx.clone(),
                    Arc::new(move || ctx.request_repaint()),
                    fields.clone(),
                )
            });
            let mut config = model::Config::load();
            let port = std::env::var("RUSTY_TV_PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(config.port());
            let mut info = serve(port)?;
            if model::demo() {
                info.ip = "192.168.1.50".into();
                info.pair_url = format!("http://{}:{}/#demo", info.ip, info.port);
                info.pin = "123456".into();
                config = model::Config {
                    recent: ["web:youtube", "web:spotify", "web:voyo"]
                        .map(String::from)
                        .to_vec(),
                    ..Default::default()
                };
            }
            Ok(Box::new(ui::App::new(
                &cc.egui_ctx,
                config,
                rx,
                info,
                serve,
            )))
        }),
    );
    update::restart();
    result
}
