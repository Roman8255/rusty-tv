//! What is on the TV right now, as a small JPEG, for the live view in the remote.
//! Nothing is taken unless a paired device is looking.

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, RgbImage};

/// Widest picture sent: sharp enough to aim at, small enough for a Raspberry Pi.
const WIDTH: u32 = 960;
const QUALITY: u8 = 60;

pub enum Screen {
    #[cfg(target_os = "linux")]
    Wayland(Box<wayland::Capture>),
    #[cfg(target_os = "linux")]
    X11(Box<x11::Capture>),
    #[cfg(target_os = "macos")]
    Mac,
    /// A made-up picture, so that demos and tests never look at the real screen.
    Demo(u32),
}

impl Screen {
    /// `None` when this system gives no way to look, or has not allowed it.
    pub fn open() -> Option<Self> {
        if cfg!(test) || crate::model::demo() {
            return Some(Self::Demo(0));
        }
        Self::real()
    }

    #[cfg(target_os = "linux")]
    fn real() -> Option<Self> {
        let socket = crate::wayland::display().or_else(|| std::env::var("WAYLAND_DISPLAY").ok());
        match socket {
            // Under Wayland, X11 would only show black.
            Some(socket) => Some(Self::Wayland(Box::new(wayland::Capture::new(&socket)?))),
            None => Some(Self::X11(Box::new(x11::Capture::new()?))),
        }
    }

    #[cfg(target_os = "macos")]
    fn real() -> Option<Self> {
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            /// Only asks whether screen recording is allowed; never shows a prompt.
            fn CGPreflightScreenCaptureAccess() -> bool;
        }
        // SAFETY: takes no arguments and only reads the permission.
        unsafe { CGPreflightScreenCaptureAccess() }.then_some(Self::Mac)
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    fn real() -> Option<Self> {
        None
    }

    pub fn jpeg(&mut self) -> Option<Vec<u8>> {
        let picture = match self {
            #[cfg(target_os = "linux")]
            Self::Wayland(capture) => capture.grab()?,
            #[cfg(target_os = "linux")]
            Self::X11(capture) => capture.grab()?,
            #[cfg(target_os = "macos")]
            Self::Mac => mac_grab()?,
            Self::Demo(count) => {
                *count += 1;
                demo(*count)
            }
        };
        let mut out = Vec::new();
        JpegEncoder::new_with_quality(&mut out, QUALITY)
            .encode(
                picture.as_raw(),
                picture.width(),
                picture.height(),
                ExtendedColorType::Rgb8,
            )
            .ok()?;
        Some(out)
    }
}

/// Averages blocks of 4-byte pixels down to at most `WIDTH` wide.
/// `red` is where red sits in a pixel: 2 for BGRA, 0 for RGBA.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn shrink(
    pixels: &[u8],
    width: u32,
    height: u32,
    stride: u32,
    red: usize,
    flipped: bool,
) -> Option<RgbImage> {
    let step = width.div_ceil(WIDTH).max(1);
    let (w, h) = (width / step, height / step);
    if w == 0 || h == 0 || stride < width * 4 || pixels.len() < (stride * height) as usize {
        return None;
    }
    let mut out = RgbImage::new(w, h);
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let mut sum = [0u32; 3];
        for dy in 0..step {
            let row = y * step + dy;
            let row = if flipped { height - 1 - row } else { row };
            let start = (row * stride + x * step * 4) as usize;
            let block = &pixels[start..start + step as usize * 4];
            for p in block.as_chunks::<4>().0 {
                sum[0] += u32::from(p[red]);
                sum[1] += u32::from(p[1]);
                sum[2] += u32::from(p[2 - red]);
            }
        }
        *pixel = image::Rgb(sum.map(|v| (v / (step * step)) as u8));
    }
    Some(out)
}

fn demo(count: u32) -> RgbImage {
    RgbImage::from_fn(640, 360, |x, y| {
        let bar = (x + count * 8) % 640 < 40;
        let tile = y > 200 && y < 300 && (x % 160) > 16;
        image::Rgb(match (bar, tile) {
            (true, _) => [255, 149, 0],
            (_, true) => [44, 44, 46],
            _ => [12, 12, 16 + (y / 12) as u8],
        })
    })
}

#[cfg(target_os = "macos")]
fn mac_grab() -> Option<RgbImage> {
    let path = std::env::temp_dir().join(format!("rusty-tv-live-{}.jpg", std::process::id()));
    let taken = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-C", "-m", "-t", "jpg"])
        .arg(&path)
        .status()
        .is_ok_and(|s| s.success());
    let picture = taken.then(|| image::open(&path).ok()).flatten();
    let _ = std::fs::remove_file(&path);
    let picture = picture?;
    let height = picture.height() * WIDTH / picture.width().max(1);
    Some(picture.thumbnail(WIDTH, height.max(1)).into_rgb8())
}

#[cfg(target_os = "linux")]
mod x11 {
    use image::RgbImage;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};
    use x11rb::rust_connection::RustConnection;

    pub struct Capture {
        connection: RustConnection,
        screen: usize,
    }

    impl Capture {
        pub fn new() -> Option<Self> {
            let (connection, screen) = x11rb::connect(None).ok()?;
            Some(Self { connection, screen })
        }

        pub fn grab(&mut self) -> Option<RgbImage> {
            let root = &self.connection.setup().roots[self.screen];
            let (w, h) = (root.width_in_pixels, root.height_in_pixels);
            let reply = self
                .connection
                .get_image(ImageFormat::Z_PIXMAP, root.root, 0, 0, w, h, !0)
                .ok()?
                .reply()
                .ok()?;
            let (w, h) = (u32::from(w), u32::from(h));
            super::shrink(&reply.data, w, h, w * 4, 2, false)
        }
    }
}

#[cfg(target_os = "linux")]
mod wayland {
    use image::RgbImage;
    use std::io::{Read, Seek, SeekFrom};
    use std::os::fd::AsFd;
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};
    use wayland_client::globals::{registry_queue_init, GlobalListContents};
    use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
    use wayland_protocols_wlr::screencopy::v1::client::{
        zwlr_screencopy_frame_v1::{self as frame, ZwlrScreencopyFrameV1 as Frame},
        zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1 as Manager,
    };

    #[derive(Default)]
    struct State {
        /// Format, width, height and stride the compositor wants.
        wanted: Option<(wl_shm::Format, u32, u32, u32)>,
        described: bool,
        flipped: bool,
        done: Option<bool>,
    }

    pub struct Capture {
        queue: EventQueue<State>,
        manager: Manager,
        output: wl_output::WlOutput,
        shm: wl_shm::WlShm,
    }

    impl Capture {
        pub fn new(socket: &str) -> Option<Self> {
            // An absolute socket path replaces the folder, as Wayland has it.
            let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
            let stream = UnixStream::connect(dir.join(socket)).ok()?;
            let connection = Connection::from_socket(stream).ok()?;
            let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
            let handle = queue.handle();
            Some(Self {
                manager: globals.bind(&handle, 1..=3, ()).ok()?,
                output: globals.bind(&handle, 1..=1, ()).ok()?,
                shm: globals.bind(&handle, 1..=1, ()).ok()?,
                queue,
            })
        }

        /// Handles events until `ready`, giving up after a second: a screen that
        /// is switched off never answers.
        fn wait(&mut self, state: &mut State, ready: impl Fn(&State) -> bool) -> Option<()> {
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                self.queue.dispatch_pending(state).ok()?;
                if ready(state) {
                    return Some(());
                }
                if Instant::now() > deadline {
                    return None;
                }
                self.queue.flush().ok()?;
                if let Some(guard) = self.queue.prepare_read() {
                    if guard.read().is_err() {
                        std::thread::sleep(Duration::from_millis(3));
                    }
                }
            }
        }

        pub fn grab(&mut self) -> Option<RgbImage> {
            let handle = self.queue.handle();
            let mut state = State::default();
            // With the pointer, or there would be nothing to aim with.
            let frame = self.manager.capture_output(1, &self.output, &handle, ());
            let picture = self.copy(&mut state, &frame, &handle);
            frame.destroy();
            let _ = self.queue.flush();
            picture
        }

        fn copy(
            &mut self,
            state: &mut State,
            frame: &Frame,
            handle: &QueueHandle<State>,
        ) -> Option<RgbImage> {
            self.wait(state, |s| s.described || s.done.is_some())?;
            let (format, width, height, stride) = state.wanted?;
            let red = match format {
                wl_shm::Format::Argb8888 | wl_shm::Format::Xrgb8888 => 2,
                wl_shm::Format::Abgr8888 | wl_shm::Format::Xbgr8888 => 0,
                _ => return None,
            };
            let size = stride.checked_mul(height).filter(|&n| n < 1 << 28)?;
            let mut file = scratch_file()?;
            file.set_len(size.into()).ok()?;
            let pool = self.shm.create_pool(file.as_fd(), size as i32, handle, ());
            let buffer = pool.create_buffer(
                0,
                width as i32,
                height as i32,
                stride as i32,
                format,
                handle,
                (),
            );
            pool.destroy();
            frame.copy(&buffer);
            let finished = self.wait(state, |s| s.done.is_some());
            buffer.destroy();
            finished?;
            if state.done != Some(true) {
                return None;
            }
            let mut pixels = vec![0; size as usize];
            file.seek(SeekFrom::Start(0)).ok()?;
            file.read_exact(&mut pixels).ok()?;
            super::shrink(&pixels, width, height, stride, red, state.flipped)
        }
    }

    /// A file that is gone from the disk as soon as it is open, to share pixels through.
    fn scratch_file() -> Option<std::fs::File> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?)
            .join(format!("rusty-tv-live-{}-{n}", std::process::id()));
        let file = std::fs::File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .open(&path)
            .ok()?;
        let _ = std::fs::remove_file(path);
        Some(file)
    }

    impl Dispatch<Frame, ()> for State {
        fn event(
            state: &mut Self,
            proxy: &Frame,
            event: frame::Event,
            _: &(),
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            use wayland_client::Proxy;
            match event {
                frame::Event::Buffer {
                    format: WEnum::Value(format),
                    width,
                    height,
                    stride,
                } => {
                    state.wanted = Some((format, width, height, stride));
                    // Before version 3 nothing else follows.
                    state.described |= proxy.version() < 3;
                }
                frame::Event::BufferDone => state.described = true,
                frame::Event::Flags {
                    flags: WEnum::Value(flags),
                } => state.flipped = flags.contains(frame::Flags::YInvert),
                frame::Event::Ready { .. } => state.done = Some(true),
                frame::Event::Failed => state.done = Some(false),
                _ => {}
            }
        }
    }

    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    /// Objects whose events are of no interest.
    macro_rules! silent {
        ($($kind:ty),*) => {$(
            impl Dispatch<$kind, ()> for State {
                fn event(
                    _: &mut Self,
                    _: &$kind,
                    _: <$kind as wayland_client::Proxy>::Event,
                    _: &(),
                    _: &Connection,
                    _: &QueueHandle<Self>,
                ) {
                }
            }
        )*};
    }
    silent!(
        Manager,
        wl_output::WlOutput,
        wl_shm::WlShm,
        wl_shm_pool::WlShmPool,
        wl_buffer::WlBuffer
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_and_orders_colours() {
        // Two by two BGRA pixels, the lower row red: flipped, it comes out on top.
        let pixels = [255, 0, 0, 0, 255, 0, 0, 0, 0, 0, 255, 0, 0, 0, 255, 0];
        let picture = shrink(&pixels, 2, 2, 8, 2, true).unwrap();
        assert_eq!(picture.get_pixel(0, 0).0, [255, 0, 0]);
        assert_eq!(picture.get_pixel(0, 1).0, [0, 0, 255]);
        let wide = vec![8; 1920 * 2 * 4];
        assert_eq!(
            shrink(&wide, 1920, 2, 1920 * 4, 2, false)
                .unwrap()
                .dimensions(),
            (960, 1)
        );
        assert!(shrink(&pixels, 4, 4, 16, 2, false).is_none());
    }

    #[test]
    fn a_demo_picture_is_a_jpeg() {
        assert!(Screen::open()
            .unwrap()
            .jpeg()
            .unwrap()
            .starts_with(&[0xFF, 0xD8]));
    }
}
