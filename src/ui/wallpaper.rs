//! Decodes a wallpaper off the UI thread.
use eframe::egui::{Color32, ColorImage, Context};
use image::{imageops::FilterType, DynamicImage, ImageDecoder, ImageReader};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

const MAX_SIDE: u32 = 2560;

/// Dropping the receiver discards a stale result, so replacing a pending
/// load is all it takes to cancel it.
pub fn load(path: PathBuf, ctx: Context) -> Receiver<Result<ColorImage, String>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        if tx.send(decode(&path).map_err(|e| e.to_string())).is_ok() {
            ctx.request_repaint();
        }
    });
    rx
}

fn decode(path: &Path) -> image::ImageResult<ColorImage> {
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    // Phone photos are often stored sideways with an EXIF rotation tag.
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    if picture.width() > MAX_SIDE || picture.height() > MAX_SIDE {
        picture = picture.resize(MAX_SIDE, MAX_SIDE, FilterType::Triangle);
    }
    picture.apply_orientation(orientation);
    let rgb = picture.into_rgb8();
    let size = [rgb.width() as usize, rgb.height() as usize];
    let pixels = rgb
        .pixels()
        .map(|p| Color32::from_rgb(p[0], p[1], p[2]))
        .collect();
    Ok(ColorImage::new(size, pixels))
}
