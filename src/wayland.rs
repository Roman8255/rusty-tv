//! The Wayland kiosk: Rusty TV itself runs under XWayland, web apps run native.
//! So the phone's pointer and window switching have to speak to the compositor.
//! Active when the session sets `RUSTY_TV_WAYLAND` to the compositor's socket.

use std::io::Write;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_pointer::{Axis, AxisSource, ButtonState};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_region, wl_registry, wl_seat, wl_shm, wl_shm_pool, wl_surface,
};
use wayland_client::{event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle};
use wayland_protocols_misc::zwp_input_method_v2::client::{
    zwp_input_method_manager_v2::ZwpInputMethodManagerV2 as MethodManager,
    zwp_input_method_v2::{self as method, ZwpInputMethodV2 as Method},
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1 as KeyboardManager,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1 as VirtualKeyboard,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1 as Handle},
    zwlr_foreign_toplevel_manager_v1::{self as manager, ZwlrForeignToplevelManagerV1 as Manager},
};
use wayland_protocols_wlr::layer_shell::v1::client::{
    zwlr_layer_shell_v1::{Layer, ZwlrLayerShellV1 as LayerShell},
    zwlr_layer_surface_v1::{self as layer, Anchor, ZwlrLayerSurfaceV1 as LayerSurface},
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1 as PointerManager,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1 as Pointer,
};

/// Linux button codes.
pub const LEFT: u32 = 0x110;
pub const RIGHT: u32 = 0x111;

/// The compositor's socket name, if this is the Wayland kiosk.
pub fn display() -> Option<String> {
    std::env::var("RUSTY_TV_WAYLAND")
        .ok()
        .filter(|v| !v.is_empty())
}

#[derive(Default)]
struct State {
    windows: Vec<(Handle, String, String)>,
    /// The compositor has said how big the overlay may be.
    configured: bool,
    /// An app has a text field open; takes effect with the next "done".
    field: bool,
    /// What `watch_fields` has yet to pass on.
    fields: Vec<bool>,
}

struct Client {
    queue: EventQueue<State>,
    state: State,
    seat: wl_seat::WlSeat,
    handle: QueueHandle<State>,
    globals: wayland_client::globals::GlobalList,
}

fn connect() -> Option<Client> {
    let name = display()?;
    let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?);
    let stream = UnixStream::connect(dir.join(name)).ok()?;
    let connection = Connection::from_socket(stream).ok()?;
    let (globals, queue) = registry_queue_init::<State>(&connection).ok()?;
    let handle = queue.handle();
    let seat = globals.bind(&handle, 1..=5, ()).ok()?;
    Some(Client {
        queue,
        state: State::default(),
        seat,
        handle,
        globals,
    })
}

/// Brings the first window whose app id and title `wanted` accepts to the front.
pub fn activate(wanted: impl Fn(&str, &str) -> bool) -> std::io::Result<()> {
    let not_found = || std::io::Error::from(std::io::ErrorKind::NotFound);
    let mut client = connect().ok_or_else(not_found)?;
    let _: Manager = client
        .globals
        .bind(&client.handle, 1..=3, ())
        .map_err(std::io::Error::other)?;
    // One round for the windows, one for their names.
    for _ in 0..2 {
        client
            .queue
            .roundtrip(&mut client.state)
            .map_err(std::io::Error::other)?;
    }
    let (window, ..) = client
        .state
        .windows
        .iter()
        .find(|(_, app, title)| wanted(app, title))
        .ok_or_else(not_found)?;
    window.unset_minimized();
    window.activate(&client.seat);
    client
        .queue
        .roundtrip(&mut client.state)
        .map_err(std::io::Error::other)?;
    Ok(())
}

/// The phone's trackpad.
pub struct Mouse {
    client: Client,
    pointer: Pointer,
    time: u32,
}

impl Mouse {
    pub fn new() -> Option<Self> {
        let client = connect()?;
        let manager: PointerManager = client.globals.bind(&client.handle, 1..=2, ()).ok()?;
        let pointer = manager.create_virtual_pointer(Some(&client.seat), &client.handle, ());
        Some(Self {
            client,
            pointer,
            time: 0,
        })
    }

    fn now(&mut self) -> u32 {
        self.time = self.time.wrapping_add(8);
        self.time
    }

    fn send(&mut self) {
        self.pointer.frame();
        // Sent without waiting for an answer: a roundtrip for every step held the pointer back.
        let queue = &mut self.client.queue;
        let _ = queue.flush();
        if let Some(guard) = queue.prepare_read() {
            let _ = guard.read();
        }
        let _ = queue.dispatch_pending(&mut self.client.state);
    }

    pub fn motion(&mut self, dx: i32, dy: i32) {
        let time = self.now();
        self.pointer.motion(time, dx.into(), dy.into());
        self.send();
    }

    /// Both from 0 to 1, across the screen.
    pub fn place(&mut self, x: f32, y: f32) {
        const GRID: u32 = 10_000;
        let at = |v: f32| (v.clamp(0.0, 1.0) * GRID as f32) as u32;
        let time = self.now();
        self.pointer.motion_absolute(time, at(x), at(y), GRID, GRID);
        self.send();
    }

    pub fn click(&mut self, button: u32) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            let time = self.now();
            self.pointer.button(time, button, state);
            self.send();
        }
    }

    /// Wheel notches; positive is down and right.
    pub fn scroll(&mut self, x: i32, y: i32) {
        for (axis, steps) in [(Axis::VerticalScroll, y), (Axis::HorizontalScroll, x)] {
            if steps != 0 {
                let time = self.now();
                self.pointer.axis_source(AxisSource::Wheel);
                self.pointer
                    .axis_discrete(time, axis, f64::from(steps) * 15.0, steps);
                self.send();
            }
        }
    }
}

/// The phone's keys and typing. Each press brings its own one-key layout, so any
/// character can be typed, from the key code the caller chooses.
pub struct Keyboard {
    client: Client,
    keyboard: VirtualKeyboard,
    time: u32,
}

impl Keyboard {
    pub fn new() -> Option<Self> {
        let client = connect()?;
        let manager: KeyboardManager = client.globals.bind(&client.handle, 1..=1, ()).ok()?;
        let keyboard = manager.create_virtual_keyboard(&client.seat, &client.handle, ());
        Some(Self {
            client,
            keyboard,
            time: 0,
        })
    }

    /// Presses and releases one key: its Linux code and the keysym it gives.
    pub fn tap(&mut self, code: u32, keysym: &str) -> Option<()> {
        const XKB_V1: u32 = 1;
        let xkb = code + 8;
        let keymap = format!(
            "xkb_keymap {{\n\
             xkb_keycodes \"k\" {{ minimum = 8; maximum = 255; <K> = {xkb}; }};\n\
             xkb_types \"t\" {{ include \"complete\" }};\n\
             xkb_compatibility \"c\" {{ include \"complete\" }};\n\
             xkb_symbols \"s\" {{ key <K> {{[ {keysym} ]}}; }};\n\
             }};\n\0"
        );
        let mut file = scratch_file("keys")?;
        file.write_all(keymap.as_bytes()).ok()?;
        self.keyboard
            .keymap(XKB_V1, file.as_fd(), keymap.len() as u32);
        for state in [1, 0] {
            self.time = self.time.wrapping_add(8);
            self.keyboard.key(self.time, code, state);
            self.client.queue.roundtrip(&mut self.client.state).ok()?;
        }
        Some(())
    }
}

/// Calls `changed` whenever an app's text field opens or closes. Runs until the
/// compositor goes away. It listens as an input method but never types as one:
/// keys reach the apps as before.
pub fn watch_fields(changed: impl Fn(bool)) -> Option<()> {
    let mut client = connect()?;
    let manager: MethodManager = client.globals.bind(&client.handle, 1..=1, ()).ok()?;
    let _method = manager.get_input_method(&client.seat, &client.handle, ());
    loop {
        let served = client.queue.blocking_dispatch(&mut client.state);
        for open in client.state.fields.drain(..) {
            changed(open);
        }
        if served.is_err() {
            changed(false);
            return None;
        }
    }
}

/// A picture above everything, fullscreen apps included: the volume bar.
pub struct Overlay {
    client: Client,
    compositor: wl_compositor::WlCompositor,
    shm: wl_shm::WlShm,
    shell: LayerShell,
    shown: Option<(wl_surface::WlSurface, LayerSurface)>,
    width: i32,
    height: i32,
    left: i32,
}

impl Overlay {
    pub fn new(width: u16, height: u16, left: i16) -> Option<Self> {
        let client = connect()?;
        let compositor = client.globals.bind(&client.handle, 1..=4, ()).ok()?;
        let shm = client.globals.bind(&client.handle, 1..=1, ()).ok()?;
        let shell = client.globals.bind(&client.handle, 1..=4, ()).ok()?;
        Some(Self {
            client,
            compositor,
            shm,
            shell,
            shown: None,
            width: width.into(),
            height: height.into(),
            left: left.into(),
        })
    }

    /// Shows premultiplied BGRA pixels, vertically centred on the left edge.
    pub fn show(&mut self, pixels: &[u8]) -> Option<()> {
        if self.shown.is_none() {
            let handle = &self.client.handle;
            let surface = self.compositor.create_surface(handle, ());
            let card = self.shell.get_layer_surface(
                &surface,
                None,
                Layer::Overlay,
                "rusty-tv-volume".into(),
                handle,
                (),
            );
            card.set_size(self.width as u32, self.height as u32);
            card.set_anchor(Anchor::Left);
            card.set_margin(0, 0, 0, self.left);
            card.set_exclusive_zone(-1);
            // Clicks go to whatever is underneath.
            let nowhere = self.compositor.create_region(handle, ());
            surface.set_input_region(Some(&nowhere));
            nowhere.destroy();
            surface.commit();
            self.client.state.configured = false;
            self.shown = Some((surface, card));
        }
        // The size arrives when the compositor gets to it, not always at once.
        for _ in 0..20 {
            self.client.queue.roundtrip(&mut self.client.state).ok()?;
            if self.client.state.configured {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if !self.client.state.configured {
            return None;
        }
        let mut file = scratch_file("overlay")?;
        file.write_all(pixels).ok()?;
        let handle = &self.client.handle;
        let size = self.width * self.height * 4;
        let pool = self.shm.create_pool(file.as_fd(), size, handle, ());
        let buffer = pool.create_buffer(
            0,
            self.width,
            self.height,
            self.width * 4,
            wl_shm::Format::Argb8888,
            handle,
            (),
        );
        pool.destroy();
        let (surface, _) = self.shown.as_ref()?;
        surface.attach(Some(&buffer), 0, 0);
        surface.damage(0, 0, self.width, self.height);
        surface.commit();
        self.client.queue.roundtrip(&mut self.client.state).ok()?;
        Some(())
    }

    pub fn hide(&mut self) {
        if let Some((surface, card)) = self.shown.take() {
            card.destroy();
            surface.destroy();
            let _ = self.client.queue.roundtrip(&mut self.client.state);
        }
    }
}

/// A file that is gone from the disk as soon as it is open, to share pixels or a key layout through.
fn scratch_file(what: &str) -> Option<std::fs::File> {
    let path = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?)
        .join(format!("rusty-tv-{what}-{}", std::process::id()));
    let file = std::fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(&path)
        .ok()?;
    let _ = std::fs::remove_file(path);
    Some(file)
}

impl Dispatch<LayerSurface, ()> for State {
    fn event(
        state: &mut Self,
        card: &LayerSurface,
        event: layer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let layer::Event::Configure { serial, .. } = event {
            card.ack_configure(serial);
            state.configured = true;
        }
    }
}

impl Dispatch<Method, ()> for State {
    fn event(
        state: &mut Self,
        _: &Method,
        event: method::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            method::Event::Activate => state.field = true,
            method::Event::Deactivate => state.field = false,
            method::Event::Done => state.fields.push(state.field),
            // Another input method is in charge, so nothing more will come.
            method::Event::Unavailable => state.fields.push(false),
            _ => {}
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for State {
    fn event(
        _: &mut Self,
        buffer: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            buffer.destroy();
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
                _: <$kind as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    )*};
}
silent!(
    wl_seat::WlSeat,
    PointerManager,
    Pointer,
    wl_compositor::WlCompositor,
    wl_surface::WlSurface,
    wl_region::WlRegion,
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    LayerShell,
    KeyboardManager,
    VirtualKeyboard,
    MethodManager
);

impl Dispatch<Manager, ()> for State {
    fn event(
        state: &mut Self,
        _: &Manager,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            state.windows.push((toplevel, String::new(), String::new()));
        }
    }

    event_created_child!(State, Manager, [
        manager::EVT_TOPLEVEL_OPCODE => (Handle, ()),
    ]);
}

impl Dispatch<Handle, ()> for State {
    fn event(
        state: &mut Self,
        window: &Handle,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let Some(entry) = state.windows.iter_mut().find(|(w, ..)| w == window) else {
            return;
        };
        match event {
            handle::Event::AppId { app_id } => entry.1 = app_id,
            handle::Event::Title { title } => entry.2 = title,
            _ => {}
        }
    }
}
