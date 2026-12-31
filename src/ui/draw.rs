//! Painting helpers.
use eframe::egui::epaint::{Mesh, QuadraticBezierShape, RectShape, Shadow};
use eframe::egui::text::{LayoutJob, TextWrapping};
use eframe::egui::{
    pos2, vec2, Align2, Color32, ColorImage, Context, CornerRadius, FontId, Galley, Painter, Pos2,
    Rect, Shape, Stroke, StrokeKind, TextureHandle, TextureId, TextureOptions,
};
use std::sync::Arc;

pub const TEXT: Color32 = Color32::from_rgb(245, 245, 250);

/// Accent colours offered in Settings. The first one is the default.
pub const ACCENTS: [(&str, Color32); 6] = [
    ("Orange", Color32::from_rgb(255, 149, 0)),
    ("Blue", Color32::from_rgb(10, 132, 255)),
    ("Purple", Color32::from_rgb(175, 82, 222)),
    ("Green", Color32::from_rgb(48, 209, 88)),
    ("Red", Color32::from_rgb(255, 69, 58)),
    ("Graphite", Color32::from_rgb(152, 152, 157)),
];

pub fn white(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

pub fn black(alpha: u8) -> Color32 {
    Color32::from_black_alpha(alpha)
}

fn radius(r: f32) -> CornerRadius {
    CornerRadius::same(r.round().clamp(0.0, 255.0) as u8)
}

/// Vertical white-to-grey ramp; tinting it gives any tile a soft gradient.
pub fn gradient_texture(ctx: &Context) -> TextureHandle {
    let pixels = (0..64)
        .map(|i| Color32::from_gray(255 - (i * 110 / 63) as u8))
        .collect();
    ctx.load_texture(
        "gradient",
        ColorImage::new([1, 64], pixels),
        TextureOptions::LINEAR,
    )
}

pub fn fill(p: &Painter, rect: Rect, r: f32, color: Color32) {
    p.rect_filled(rect, radius(r), color);
}

pub fn outline(p: &Painter, rect: Rect, r: f32, width: f32, color: Color32) {
    p.rect_stroke(
        rect,
        radius(r),
        Stroke::new(width, color),
        StrokeKind::Outside,
    );
}

pub fn gradient(p: &Painter, rect: Rect, r: f32, texture: TextureId, color: Color32) {
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    p.add(RectShape::filled(rect, radius(r), color).with_texture(texture, uv));
}

pub fn shadow(p: &Painter, rect: Rect, r: f32, blur: f32, alpha: u8) {
    let shadow = Shadow {
        offset: [0, (blur * 0.35).min(127.0) as i8],
        blur: blur.min(255.0) as u8,
        spread: 0,
        color: black(alpha),
    };
    p.add(shadow.as_shape(rect, radius(r)));
}

/// Lays out one line of text, cut with an ellipsis when wider than `width`.
pub fn line(p: &Painter, content: &str, size: f32, color: Color32, width: f32) -> Arc<Galley> {
    let font = FontId::proportional(size);
    let mut job = LayoutJob::simple_singleline(content.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width);
    p.layout_job(job)
}

/// One line of text, cut with an ellipsis when wider than `width`.
pub fn text(
    p: &Painter,
    pos: Pos2,
    anchor: Align2,
    content: &str,
    size: f32,
    color: Color32,
    width: f32,
) -> Rect {
    let galley = line(p, content, size, color, width);
    let rect = anchor.anchor_size(pos, galley.size());
    p.galley(rect.min, galley, color);
    rect
}

/// Default backdrop: a smooth 3x3 colour mesh.
pub fn backdrop(p: &Painter, rect: Rect, accent: Color32) {
    let rgb = Color32::from_rgb;
    // Dark everywhere, warmed by the accent in two corners.
    let tint = |base: [u8; 3], amount: f32| {
        let mix = |b: u8, a: u8| (f32::from(b) + (f32::from(a) - f32::from(b)) * amount) as u8;
        rgb(
            mix(base[0], accent.r()),
            mix(base[1], accent.g()),
            mix(base[2], accent.b()),
        )
    };
    let colors = [
        [tint([22, 22, 32], 0.16), rgb(20, 20, 30), rgb(16, 18, 30)],
        [rgb(18, 18, 26), rgb(20, 19, 28), rgb(14, 16, 26)],
        [tint([18, 14, 20], 0.24), rgb(14, 13, 20), rgb(9, 10, 16)],
    ];
    let mut mesh = Mesh::default();
    for (y, row) in colors.iter().enumerate() {
        for (x, color) in row.iter().enumerate() {
            let at = rect.min + vec2(rect.width() * x as f32, rect.height() * y as f32) * 0.5;
            mesh.colored_vertex(at, *color);
        }
    }
    for y in 0..2u32 {
        for x in 0..2u32 {
            let i = y * 3 + x;
            mesh.add_triangle(i, i + 1, i + 3);
            mesh.add_triangle(i + 1, i + 4, i + 3);
        }
    }
    p.add(Shape::mesh(mesh));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Remote,
    Picture,
    Fullscreen,
    Power,
    Color,
    Scale,
    Clock,
    Recent,
    Start,
    Search,
    Motion,
    // Brand marks for the built-in web apps.
    YouTube,
    Spotify,
    Netflix,
    Voyo,
    Fire,
    Rain,
    Waterfall,
}

/// Icons are drawn as shapes so they never depend on font glyphs.
pub fn icon(p: &Painter, c: Pos2, size: f32, kind: Icon) {
    icon_in(p, c, size, kind, TEXT);
}

/// Like `icon`, with the line colour of the simple symbols.
pub fn icon_in(p: &Painter, c: Pos2, size: f32, kind: Icon, color: Color32) {
    let h = size * 0.5;
    let width = (size * 0.075).max(1.5);
    let stroke = Stroke::new(width, color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([c + vec2(a.0, a.1) * h, c + vec2(b.0, b.1) * h], stroke);
    };
    let at = |x: f32, y: f32| c + vec2(x, y) * h;
    match kind {
        Icon::Fire => {
            let flame = |scale: f32, dy: f32, color: Color32| {
                let outline = [
                    (0.0, -1.0),
                    (0.45, -0.3),
                    (0.62, 0.3),
                    (0.35, 0.8),
                    (-0.35, 0.8),
                    (-0.62, 0.3),
                    (-0.3, -0.35),
                ];
                let points = outline.map(|(x, y)| at(x * scale, y * scale + dy)).to_vec();
                p.add(Shape::convex_polygon(points, color, Stroke::NONE));
            };
            flame(1.0, 0.0, Color32::from_rgb(255, 120, 30));
            flame(0.55, 0.36, Color32::from_rgb(255, 214, 90));
        }
        Icon::Rain => {
            let cloud = Color32::from_rgb(226, 232, 244);
            for (x, y, r) in [(-0.42, -0.25, 0.32), (0.05, -0.45, 0.46), (0.5, -0.22, 0.3)] {
                p.circle_filled(at(x, y), r * h, cloud);
            }
            fill(
                p,
                Rect::from_min_max(at(-0.72, -0.28), at(0.78, 0.08)),
                0.18 * h,
                cloud,
            );
            for x in [-0.4, 0.05, 0.5] {
                line((x, 0.3), (x - 0.18, 0.78));
            }
        }
        Icon::Waterfall => {
            for (x, top) in [(-0.45, -0.75), (-0.1, -0.85), (0.25, -0.8), (0.55, -0.65)] {
                line((x, top), (x, 0.4));
            }
            line((-0.9, -0.8), (-0.6, -0.8));
            line((0.7, -0.7), (0.95, -0.7));
            line((-0.8, 0.62), (-0.2, 0.75));
            line((-0.2, 0.75), (0.35, 0.6));
            line((0.35, 0.6), (0.85, 0.72));
        }
        Icon::Motion => {
            p.circle_stroke(c + vec2(h * 0.35, 0.0), h * 0.55, stroke);
            line((-1.0, -0.35), (-0.45, -0.35));
            line((-1.15, 0.0), (-0.45, 0.0));
            line((-1.0, 0.35), (-0.45, 0.35));
        }
        Icon::Search => {
            p.circle_stroke(c - vec2(h, h) * 0.18, h * 0.66, stroke);
            line((0.3, 0.3), (0.85, 0.85));
        }
        Icon::YouTube => {
            let body = Rect::from_center_size(c, vec2(size * 1.14, size * 0.8));
            fill(p, body, size * 0.22, Color32::from_rgb(255, 0, 0));
            let at = |x: f32, y: f32| c + vec2(x, y) * size;
            p.add(Shape::convex_polygon(
                vec![at(-0.14, -0.2), at(0.23, 0.0), at(-0.14, 0.2)],
                Color32::WHITE,
                Stroke::NONE,
            ));
        }
        Icon::Spotify => {
            p.circle_filled(c, h, Color32::from_rgb(30, 215, 96));
            // Three arcs, each shorter and thinner than the one above.
            for (y, half, rise, width) in [
                (-0.15, 0.32, 0.13, 0.095),
                (0.03, 0.27, 0.11, 0.078),
                (0.2, 0.22, 0.09, 0.064),
            ] {
                let at = |x: f32, y: f32| c + vec2(x, y) * size;
                let ends = [at(-half, y), at(half, y + 0.05)];
                let stroke = Stroke::new(size * width, Color32::from_rgb(12, 12, 14));
                p.add(QuadraticBezierShape::from_points_stroke(
                    [ends[0], at(0.0, y - rise), ends[1]],
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                ));
                for end in ends {
                    p.circle_filled(end, size * width * 0.5, stroke.color);
                }
            }
        }
        Icon::Netflix => {
            let at = |x: f32, y: f32| c + vec2(x, y) * size;
            let quad = |points: [(f32, f32); 4], color: Color32| {
                p.add(Shape::convex_polygon(
                    points.map(|(x, y)| at(x, y)).to_vec(),
                    color,
                    Stroke::NONE,
                ));
            };
            let side = Color32::from_rgb(177, 6, 15);
            for x in [-0.32, 0.12] {
                quad([(x, -0.5), (x + 0.2, -0.5), (x + 0.2, 0.5), (x, 0.5)], side);
            }
            quad(
                [(-0.32, -0.5), (-0.12, -0.5), (0.32, 0.5), (0.12, 0.5)],
                Color32::from_rgb(229, 9, 20),
            );
        }
        // A plain wordmark, not the official logo.
        Icon::Voyo => {
            text(
                p,
                c,
                Align2::CENTER_CENTER,
                "VOYO",
                size * 0.62,
                Color32::WHITE,
                size * 2.4,
            );
        }
        Icon::Remote => {
            let body = Rect::from_center_size(c, vec2(size * 0.52, size));
            outline(p, body, size * 0.14, width, TEXT);
            p.circle_stroke(c - vec2(0.0, size * 0.2), size * 0.12, stroke);
            for y in [0.12, 0.3] {
                for x in [-0.09, 0.09] {
                    p.circle_filled(c + vec2(x, y) * size, size * 0.045, TEXT);
                }
            }
        }
        Icon::Picture => {
            let frame = Rect::from_center_size(c, vec2(size * 1.2, size * 0.9));
            outline(p, frame, size * 0.12, width, TEXT);
            p.circle_filled(c + vec2(-0.22, -0.14) * size, size * 0.09, TEXT);
            line((-0.95, 0.65), (-0.25, 0.05));
            line((-0.25, 0.05), (0.15, 0.4));
            line((0.15, 0.4), (0.55, -0.05));
            line((0.55, -0.05), (1.1, 0.5));
        }
        Icon::Fullscreen => {
            for x in [-1.0, 1.0] {
                for y in [-1.0, 1.0] {
                    line((x, y * 0.8), (x * 0.45, y * 0.8));
                    line((x, y * 0.8), (x, y * 0.3));
                }
            }
        }
        Icon::Power => {
            let points = (0..=32)
                .map(|i| {
                    let a = (-55.0 + 290.0 * i as f32 / 32.0_f32).to_radians();
                    c + vec2(a.cos(), a.sin()) * h * 0.85
                })
                .collect();
            p.add(Shape::line(points, stroke));
            line((0.0, -1.05), (0.0, -0.15));
        }
        Icon::Color => {
            p.circle_stroke(c, h * 0.95, stroke);
        }
        Icon::Scale => {
            line((-0.9, 0.9), (0.9, -0.9));
            line((0.25, -0.9), (0.9, -0.9));
            line((0.9, -0.9), (0.9, -0.25));
            line((-0.9, 0.9), (-0.25, 0.9));
            line((-0.9, 0.9), (-0.9, 0.25));
        }
        Icon::Clock => {
            p.circle_stroke(c, h * 0.95, stroke);
            line((0.0, -0.55), (0.0, 0.0));
            line((0.0, 0.0), (0.4, 0.25));
        }
        Icon::Recent => {
            for y in [-0.55, 0.0, 0.55] {
                line((-0.9, y), (0.9, y));
            }
        }
        Icon::Start => {
            outline(
                p,
                Rect::from_center_size(c, vec2(size * 1.2, size * 0.9)),
                size * 0.12,
                width,
                TEXT,
            );
            line((-0.2, -0.45), (0.45, 0.0));
            line((0.45, 0.0), (-0.2, 0.45));
            line((-0.2, 0.45), (-0.2, -0.45));
        }
    }
}

pub struct Qr {
    width: usize,
    dark: Vec<bool>,
}

impl Qr {
    pub fn new(data: &str) -> Option<Self> {
        let code = qrcode::QrCode::new(data.as_bytes()).ok()?;
        Some(Qr {
            width: code.width(),
            dark: code
                .to_colors()
                .into_iter()
                .map(|c| c == qrcode::Color::Dark)
                .collect(),
        })
    }

    /// Draws on a white card with a four module quiet zone. Modules are
    /// snapped to whole physical pixels so that scanners see crisp edges.
    pub fn paint(&self, p: &Painter, center: Pos2, side: f32) {
        let ppp = p.ctx().pixels_per_point();
        let modules = self.width + 8;
        let module = (side * ppp / modules as f32).floor().max(1.0) / ppp;
        let size = module * modules as f32;
        let min = center - vec2(size, size) * 0.5;
        let min = pos2((min.x * ppp).round() / ppp, (min.y * ppp).round() / ppp);
        fill(
            p,
            Rect::from_min_size(min, vec2(size, size)),
            module * 3.0,
            Color32::WHITE,
        );
        let origin = min + vec2(module, module) * 4.0;
        let mut mesh = Mesh::default();
        for (y, row) in self.dark.chunks(self.width).enumerate() {
            let mut x = 0;
            while x < row.len() {
                let start = x;
                while x < row.len() && row[x] {
                    x += 1;
                }
                if x > start {
                    let at = origin + vec2(start as f32, y as f32) * module;
                    let run = vec2((x - start) as f32 * module, module);
                    mesh.add_colored_rect(Rect::from_min_size(at, run), Color32::BLACK);
                } else {
                    x += 1;
                }
            }
        }
        p.add(Shape::mesh(mesh));
    }
}
