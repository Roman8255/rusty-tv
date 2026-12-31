//! A fireplace, rain and a waterfall, drawn and heard without any files.
//!
//! Every particle is a function of the time alone, so nothing is kept between frames.
use super::{draw, App, Layout, Overlay};
use crate::ambient::{Scene, Sound};
use eframe::egui::{
    pos2, vec2, Align2, Color32, ColorImage, Context, Mesh, Painter, Pos2, Rect, Shape, Stroke,
    TextureHandle, TextureOptions,
};
use std::time::Duration;

/// Frames a second: enough for flames, and half the work of 60 on a Raspberry Pi.
const FRAME: Duration = Duration::from_millis(33);
/// How long the name of the scene stays.
const HINT: f64 = 4.0;

#[derive(Default)]
pub struct Ambient {
    sound: Option<Sound>,
    muted: bool,
    /// A soft round dot; flames, mist and glow are all made of it.
    dot: Option<TextureHandle>,
    /// When the scene last changed.
    since: f64,
}

impl App {
    pub(super) fn open_ambient(&mut self, ctx: &Context, scene: Scene) {
        self.ambient.dot.get_or_insert_with(|| dot_texture(ctx));
        self.ambient.since = ctx.input(|i| i.time);
        self.overlay = Some(Overlay::Ambient(scene));
        self.play_ambient(scene);
    }

    fn play_ambient(&mut self, scene: Scene) {
        // Tests and pictures stay quiet.
        if cfg!(test) || self.screenshot.is_some() || self.ambient.muted {
            return;
        }
        match &self.ambient.sound {
            Some(sound) => sound.set(scene),
            // A TV without sound still has the picture.
            None => self.ambient.sound = Sound::start(scene).ok(),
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

    /// The sound ends with the picture, however that was left.
    pub(super) fn tick_ambient(&mut self, ctx: &Context) {
        if matches!(self.overlay, Some(Overlay::Ambient(_))) {
            ctx.request_repaint_after(FRAME);
        } else {
            self.ambient.sound = None;
        }
    }

    pub(super) fn paint_ambient(&self, p: &Painter, l: &Layout, scene: Scene) {
        let Some(dot) = &self.ambient.dot else {
            return;
        };
        let now = p.ctx().input(|i| i.time);
        // Pictures are taken in the first moments, when nothing has moved yet.
        let t = now as f32 + if self.screenshot.is_some() { 7.3 } else { 0.0 };
        let screen = l.screen;
        let mut glow = Glow {
            mesh: Mesh::with_texture(dot.id()),
        };
        match scene {
            Scene::Fire => fire(p, screen, t, &mut glow),
            Scene::Rain => rain(p, screen, t, &mut glow),
            Scene::Waterfall => waterfall(p, screen, t, &mut glow),
        }
        p.add(Shape::mesh(glow.mesh));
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

fn dot_texture(ctx: &Context) -> TextureHandle {
    const SIDE: usize = 64;
    let pixels = (0..SIDE * SIDE)
        .map(|i| {
            let at = |v: usize| (v as f32 + 0.5) / SIDE as f32 * 2.0 - 1.0;
            let d = (at(i % SIDE).powi(2) + at(i / SIDE).powi(2)).sqrt();
            let v = ((1.0 - d).clamp(0.0, 1.0).powf(1.6) * 255.0) as u8;
            Color32::from_rgba_premultiplied(v, v, v, v)
        })
        .collect();
    let image = ColorImage::new([SIDE, SIDE], pixels);
    ctx.load_texture("ambient-dot", image, TextureOptions::LINEAR)
}

/// Soft dots gathered into one draw call.
struct Glow {
    mesh: Mesh,
}

impl Glow {
    /// Adds light: overlapping dots brighten each other, like fire.
    fn light(&mut self, at: Pos2, size: eframe::egui::Vec2, color: [f32; 3], strength: f32) {
        let c = |v: f32| (v * strength.clamp(0.0, 1.0)) as u8;
        let tint = Color32::from_rgba_premultiplied(c(color[0]), c(color[1]), c(color[2]), 0);
        self.add(at, size, tint);
    }

    /// Covers what is behind, like mist and smoke.
    fn haze(&mut self, at: Pos2, size: eframe::egui::Vec2, color: [u8; 3], opacity: f32) {
        let tint = Color32::from_rgba_unmultiplied(
            color[0],
            color[1],
            color[2],
            (255.0 * opacity.clamp(0.0, 1.0)) as u8,
        );
        self.add(at, size, tint);
    }

    fn add(&mut self, at: Pos2, size: eframe::egui::Vec2, tint: Color32) {
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        self.mesh
            .add_rect_with_uv(Rect::from_center_size(at, size), uv, tint);
    }
}

/// A number from 0 to 1 that is always the same for the same particle.
fn hash(i: u32, salt: u32) -> f32 {
    let mut x = i.wrapping_mul(0x9E37_79B9) ^ salt.wrapping_mul(0x85EB_CA6B);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    (x & 0xFFFF) as f32 / 65535.0
}

/// A background that changes from `top` to `bottom`.
fn sky(p: &Painter, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    for (point, color) in [
        (rect.left_top(), top),
        (rect.right_top(), top),
        (rect.right_bottom(), bottom),
        (rect.left_bottom(), bottom),
    ] {
        mesh.colored_vertex(point, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    p.add(Shape::mesh(mesh));
}

fn shape(p: &Painter, screen: Rect, points: &[(f32, f32)], color: Color32) {
    let points = points
        .iter()
        .map(|&(x, y)| screen.min + vec2(x * screen.width(), y * screen.height()))
        .collect();
    // Only convex outlines are asked for.
    p.add(Shape::convex_polygon(points, color, Stroke::NONE));
}

fn fire(p: &Painter, screen: Rect, t: f32, glow: &mut Glow) {
    let (w, h) = (screen.width(), screen.height());
    let at = |x: f32, y: f32| screen.min + vec2(x * w, y * h);
    sky(
        p,
        screen,
        Color32::from_rgb(22, 12, 10),
        Color32::from_rgb(40, 20, 12),
    );
    // Brickwork, each brick a little different.
    let brick = vec2(w / 14.0, h / 16.0);
    for row in 0..16u32 {
        for col in 0..15u32 {
            let shift = if row % 2 == 0 { 0.0 } else { 0.5 };
            let min = screen.min + vec2((col as f32 - shift) * brick.x, row as f32 * brick.y);
            let shade = hash(row * 31 + col, 1);
            let color = Color32::from_rgb(
                (56.0 + 30.0 * shade) as u8,
                (26.0 + 12.0 * shade) as u8,
                (20.0 + 8.0 * shade) as u8,
            );
            draw::fill(p, Rect::from_min_size(min, brick).shrink(2.0), 3.0, color);
        }
    }
    // The opening and the mantel.
    let hearth = Rect::from_min_max(at(0.24, 0.3), at(0.76, 0.9));
    draw::fill(
        p,
        hearth.expand(0.018 * h),
        0.03 * h,
        Color32::from_rgb(70, 62, 58),
    );
    draw::fill(p, hearth, 0.02 * h, Color32::from_rgb(10, 6, 5));
    let mantel = Rect::from_min_max(at(0.19, 0.22), at(0.81, 0.29));
    draw::fill(p, mantel, 0.012 * h, Color32::from_rgb(92, 56, 34));
    draw::fill(
        p,
        Rect::from_min_max(at(0.19, 0.9), at(0.81, 0.95)),
        0.008 * h,
        Color32::from_rgb(78, 70, 66),
    );
    let flicker = 0.82 + 0.1 * (t * 7.3).sin() + 0.08 * (t * 12.7).sin() * (t * 3.1).sin();
    glow.light(
        at(0.5, 0.74),
        vec2(1.1 * w, 1.2 * h),
        [120.0, 48.0, 8.0],
        0.5 * flicker,
    );
    // Logs, crossed.
    for (from, to, color) in [
        ((0.34, 0.86), (0.64, 0.79), Color32::from_rgb(70, 38, 22)),
        ((0.37, 0.79), (0.67, 0.86), Color32::from_rgb(56, 30, 18)),
        ((0.36, 0.87), (0.65, 0.87), Color32::from_rgb(84, 46, 26)),
    ] {
        let ends = [at(from.0, from.1), at(to.0, to.1)];
        p.line_segment(ends, Stroke::new(0.045 * h, color));
        for end in ends {
            p.circle_filled(end, 0.0225 * h, color);
        }
    }
    glow.light(
        at(0.5, 0.85),
        vec2(0.34 * w, 0.14 * h),
        [255.0, 90.0, 10.0],
        0.7 * flicker,
    );
    // Flames: born at the logs, narrowing and reddening as they rise.
    for i in 0..230 {
        let life = (t * (0.55 + 0.75 * hash(i, 2)) + hash(i, 3)).fract();
        let side = hash(i, 4) + hash(i, 5) - 1.0;
        let sway = (t * 2.4 + 9.0 * hash(i, 6) + life * 5.0).sin() * 0.018 * life;
        let x = 0.5 + side * 0.15 * (1.0 - 0.7 * life) + sway;
        let tall = 0.2 + 0.24 * (1.0 - side.abs()) * (0.6 + 0.4 * hash(i, 7));
        let y = 0.84 - life * tall;
        let size = (0.085 - 0.06 * life) * h;
        let color = [
            255.0,
            (190.0 - 160.0 * life).max(20.0),
            (60.0 - 120.0 * life).max(0.0),
        ];
        let strength = 0.33 * (1.0 - life) * (life * 6.0).min(1.0);
        glow.light(at(x, y), vec2(size, size * 1.9), color, strength);
    }
    // Sparks.
    for i in 0..45 {
        let life = (t * (0.18 + 0.3 * hash(i, 8)) + hash(i, 9)).fract();
        let x =
            0.5 + (hash(i, 10) - 0.5) * 0.22 + (t * 1.7 + 20.0 * hash(i, 11)).sin() * 0.03 * life;
        let y = 0.82 - life * 0.5;
        let size = 0.008 * h;
        glow.light(at(x, y), vec2(size, size), [255.0, 190.0, 90.0], 1.0 - life);
    }
}

fn rain(p: &Painter, screen: Rect, t: f32, glow: &mut Glow) {
    let (w, h) = (screen.width(), screen.height());
    let at = |x: f32, y: f32| screen.min + vec2(x * w, y * h);
    // Lightning, now and then: two quick flashes.
    let beat = (t / 19.0).fract() * 19.0;
    let flash = [11.0f32, 11.25]
        .iter()
        .map(|&s| (1.0 - (beat - s).abs() * 9.0).max(0.0))
        .sum::<f32>()
        .min(1.0);
    let lit = |base: f32, add: f32| (base + add * flash) as u8;
    sky(
        p,
        screen,
        Color32::from_rgb(lit(12.0, 90.0), lit(17.0, 95.0), lit(32.0, 120.0)),
        Color32::from_rgb(lit(38.0, 70.0), lit(50.0, 75.0), lit(74.0, 90.0)),
    );
    for i in 0..9 {
        let x = (hash(i, 20) + t * 0.004 * (1.0 + hash(i, 21))).fract() * 1.3 - 0.15;
        let y = 0.04 + 0.2 * hash(i, 22);
        glow.haze(at(x, y), vec2(0.45 * w, 0.22 * h), [52, 62, 84], 0.75);
    }
    let far = Color32::from_rgb(20, 28, 44);
    let near = Color32::from_rgb(9, 13, 22);
    shape(
        p,
        screen,
        &[
            (0.0, 0.7),
            (0.28, 0.6),
            (0.62, 0.78),
            (0.62, 1.0),
            (0.0, 1.0),
        ],
        far,
    );
    shape(
        p,
        screen,
        &[
            (0.4, 0.8),
            (0.76, 0.63),
            (1.0, 0.72),
            (1.0, 1.0),
            (0.4, 1.0),
        ],
        far,
    );
    shape(
        p,
        screen,
        &[(0.0, 0.83), (1.0, 0.8), (1.0, 1.0), (0.0, 1.0)],
        near,
    );
    // Three depths of drops, the nearer the longer and faster.
    for i in 0..620 {
        let depth = (i % 3) as f32;
        let speed = 0.85 + 0.35 * depth + 0.2 * hash(i, 23);
        let fall = (t * speed + hash(i, 24)).fract();
        let y = fall * 1.15 - 0.1;
        let x = (hash(i, 25) * 1.12 - fall * 0.07).fract();
        let length = 0.025 + 0.018 * depth;
        let alpha = (50.0 + 40.0 * depth + 90.0 * flash).min(255.0) as u8;
        p.line_segment(
            [at(x, y), at(x - length * 0.06, y + length)],
            Stroke::new(
                1.0 + 0.6 * depth,
                Color32::from_rgba_unmultiplied(170, 195, 235, alpha),
            ),
        );
    }
    // Splashes on the ground.
    for i in 0..60 {
        let cycle = t * 2.2 + hash(i, 26) * 7.0;
        let life = cycle.fract();
        // Somewhere else each time.
        let again = i + 101 * cycle as u32;
        let centre = at(hash(again, 27), 0.84 + 0.15 * hash(again, 28));
        let radius = life * 0.014 * h;
        let alpha = ((1.0 - life) * 120.0) as u8;
        p.add(Shape::ellipse_stroke(
            centre,
            vec2(radius * 2.2, radius * 0.6),
            Stroke::new(1.2, Color32::from_rgba_unmultiplied(170, 200, 240, alpha)),
        ));
    }
}

fn waterfall(p: &Painter, screen: Rect, t: f32, glow: &mut Glow) {
    let (w, h) = (screen.width(), screen.height());
    let at = |x: f32, y: f32| screen.min + vec2(x * w, y * h);
    sky(
        p,
        screen,
        Color32::from_rgb(96, 150, 178),
        Color32::from_rgb(20, 52, 60),
    );
    // The far wall of the gorge.
    shape(
        p,
        screen,
        &[(0.2, 0.16), (0.8, 0.14), (0.86, 0.8), (0.14, 0.8)],
        Color32::from_rgb(38, 56, 52),
    );
    // The pool.
    sky(
        p,
        Rect::from_min_max(at(0.0, 0.78), at(1.0, 1.0)),
        Color32::from_rgb(40, 110, 120),
        Color32::from_rgb(10, 38, 48),
    );
    // The fall itself.
    sky(
        p,
        Rect::from_min_max(at(0.4, 0.14), at(0.6, 0.8)),
        Color32::from_rgb(120, 180, 196),
        Color32::from_rgb(176, 220, 228),
    );
    for i in 0..520 {
        // Falling water speeds up.
        let fall = (t * (0.55 + 0.25 * hash(i, 30)) + hash(i, 31)).fract();
        let y = 0.14 + fall * fall * 0.66;
        let wide = 0.2 + 0.035 * fall;
        let x = 0.5 + (hash(i, 32) - 0.5) * wide + (t * 3.0 + 30.0 * hash(i, 33)).sin() * 0.002;
        let length = 0.012 + 0.07 * fall;
        let alpha = (60.0 + 150.0 * hash(i, 34)) as u8;
        p.line_segment(
            [at(x, y), at(x, (y + length).min(0.81))],
            Stroke::new(
                1.5 + 2.5 * hash(i, 35),
                Color32::from_rgba_unmultiplied(235, 248, 255, alpha),
            ),
        );
    }
    // Ripples spreading over the pool.
    for i in 0..14 {
        let life = (t * 0.22 + i as f32 / 14.0).fract();
        let alpha = ((1.0 - life) * 90.0) as u8;
        p.add(Shape::ellipse_stroke(
            at(0.5, 0.82 + 0.06 * life),
            vec2((0.11 + 0.3 * life) * w, (0.012 + 0.1 * life) * h),
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(200, 235, 240, alpha)),
        ));
    }
    // Rocks on both sides, over the edges of the water.
    let rock = Color32::from_rgb(34, 40, 38);
    let dark = Color32::from_rgb(24, 29, 28);
    shape(
        p,
        screen,
        &[
            (0.0, 0.06),
            (0.3, 0.12),
            (0.4, 0.3),
            (0.36, 0.84),
            (0.0, 0.92),
        ],
        rock,
    );
    shape(
        p,
        screen,
        &[(0.0, 0.34), (0.2, 0.42), (0.31, 0.88), (0.0, 1.0)],
        dark,
    );
    shape(
        p,
        screen,
        &[
            (1.0, 0.04),
            (0.7, 0.11),
            (0.6, 0.27),
            (0.64, 0.85),
            (1.0, 0.9),
        ],
        rock,
    );
    shape(
        p,
        screen,
        &[(1.0, 0.3), (0.8, 0.44), (0.69, 0.89), (1.0, 1.0)],
        dark,
    );
    // Moss on the ledges.
    for i in 0..70 {
        let left = i % 2 == 0;
        let along = hash(i, 36);
        let x = if left { 0.3 * along } else { 1.0 - 0.3 * along };
        let y = 0.08 + 0.06 * along + 0.03 * hash(i, 37);
        glow.haze(at(x, y), vec2(0.07 * w, 0.05 * h), [46, 96, 56], 0.85);
    }
    // Mist where the water lands.
    for i in 0..55 {
        let life = (t * (0.18 + 0.2 * hash(i, 38)) + hash(i, 39)).fract();
        let side = hash(i, 40) - 0.5;
        let x = 0.5 + side * (0.22 + 0.2 * life);
        let y = 0.8 - life * 0.11 * (0.4 + hash(i, 41));
        let size = (0.07 + 0.13 * life) * h;
        glow.haze(
            at(x, y),
            vec2(size * 1.6, size),
            [225, 240, 245],
            0.4 * (1.0 - life),
        );
    }
}
