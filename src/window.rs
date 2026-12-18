//! Pure Wayland windowing using wayland-client 0.31 (xdg-shell).
//!
//! Handles registry globals (wl_compositor, xdg_wm_base, wl_seat), creates the
//! toplevel surface, exposes raw `wl_display`/`wl_surface` pointers for wgpu's
//! Vulkan wayland surface, and translates pointer/keyboard events into the
//! UI's `InputEvent`s.

use crate::ui::{InputEvent, Key};
use raw_window_handle::{
    HasRawDisplayHandle, HasRawWindowHandle, RawDisplayHandle, RawWindowHandle, WaylandDisplayHandle,
    WaylandWindowHandle,
};
use std::ffi::c_void;
use std::os::fd::AsRawFd;
use wayland_client::protocol::{
    wl_compositor::WlCompositor,
    wl_keyboard::{self, KeyState, WlKeyboard},
    wl_pointer::{self, Axis, ButtonState, WlPointer},
    wl_registry::{self, WlRegistry},
    wl_seat::{self, Capability, WlSeat},
    wl_shm::WlShm,
    wl_surface::WlSurface,
    wl_touch::{self, WlTouch},
};
use wayland_client::{delegate_noop, Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{
    xdg_surface::{self, XdgSurface},
    xdg_toplevel::{self, XdgToplevel},
    xdg_wm_base::{self, XdgWmBase},
};

pub struct WlState {
    pub qh: Option<QueueHandle<WlState>>,
    pub compositor: Option<WlCompositor>,
    pub wm_base: Option<XdgWmBase>,
    #[allow(dead_code)]
    pub shm: Option<WlShm>,
    pub seat: Option<WlSeat>,
    pub pointer: Option<WlPointer>,
    pub keyboard: Option<WlKeyboard>,
    pub touch: Option<WlTouch>,
    /// Finger currently driving the UI (first finger down); others are ignored.
    pub touch_id: Option<i32>,
    pub last_touch: (f32, f32),
    pub surface: Option<WlSurface>,
    pub xdg_surface: Option<XdgSurface>,
    pub toplevel: Option<XdgToplevel>,
    pub configured: bool,
    /// Set when an xdg_surface configure arrived and needs a fresh buffer/frame
    pub dirty_configure: bool,
    pub width: u32,
    pub height: u32,
    pub close: bool,
    pub events: Vec<InputEvent>,
    pub mods: u32,
    pub last_pointer: (f32, f32),
}

impl Default for WlState {
    fn default() -> Self {
        WlState {
            qh: None,
            compositor: None,
            wm_base: None,
            shm: None,
            seat: None,
            pointer: None,
            keyboard: None,
            touch: None,
            touch_id: None,
            last_touch: (0.0, 0.0),
            surface: None,
            xdg_surface: None,
            toplevel: None,
            configured: false,
            dirty_configure: false,
            width: 0,
            height: 0,
            close: false,
            events: Vec::new(),
            mods: 0,
            last_pointer: (0.0, 0.0),
        }
    }
}

delegate_noop!(WlState: ignore WlCompositor);
delegate_noop!(WlState: ignore WlShm);
delegate_noop!(WlState: ignore WlSurface);

impl Dispatch<WlRegistry, ()> for WlState {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: <WlRegistry as Proxy>::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_compositor" => {
                    let c: WlCompositor = registry.bind(name, version.min(4), qh, ());
                    state.compositor = Some(c);
                }
                "wl_shm" => {
                    let s: WlShm = registry.bind(name, 1, qh, ());
                    state.shm = Some(s);
                }
                "xdg_wm_base" => {
                    let w: XdgWmBase = registry.bind(name, version.min(2), qh, ());
                    state.wm_base = Some(w);
                }
                "wl_seat" => {
                    if state.seat.is_none() {
                        let s: WlSeat = registry.bind(name, version.min(5), qh, ());
                        state.seat = Some(s);
                    }
                }
                _ => {}
            }
        }
    }
}

impl Dispatch<XdgWmBase, ()> for WlState {
    fn event(
        _state: &mut Self,
        wm_base: &XdgWmBase,
        event: <XdgWmBase as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<XdgSurface, ()> for WlState {
    fn event(
        state: &mut Self,
        _xdg_surface: &XdgSurface,
        event: <XdgSurface as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            if let Some(xs) = &state.xdg_surface {
                xs.ack_configure(serial);
            }
            state.configured = true;
            state.dirty_configure = true;
        }
    }
}

impl Dispatch<XdgToplevel, ()> for WlState {
    fn event(
        state: &mut Self,
        _toplevel: &XdgToplevel,
        event: <XdgToplevel as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                if width > 0 && height > 0 {
                    state.width = width as u32;
                    state.height = height as u32;
                    state.dirty_configure = true;
                }
            }
            xdg_toplevel::Event::Close => {
                state.close = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for WlState {
    fn event(
        state: &mut Self,
        seat: &WlSeat,
        event: <WlSeat as Proxy>::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities } = event {
            let caps = match capabilities {
                WEnum::Value(c) => c,
                _ => Capability::empty(),
            };
            if caps.contains(Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if caps.contains(Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            if caps.contains(Capability::Touch) && state.touch.is_none() {
                state.touch = Some(seat.get_touch(qh, ()));
            }
            if !caps.contains(Capability::Touch) {
                if let Some(t) = state.touch.take() {
                    if t.version() >= 3 {
                        t.release();
                    }
                }
                state.touch_id = None;
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for WlState {
    fn event(
        state: &mut Self,
        _pointer: &WlPointer,
        event: <WlPointer as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter { surface_x, surface_y, .. }
            | wl_pointer::Event::Motion { surface_x, surface_y, .. } => {
                let x = surface_x as f32;
                let y = surface_y as f32;
                state.last_pointer = (x, y);
                state.events.push(InputEvent::Motion { x, y });
            }
            wl_pointer::Event::Leave { .. } => {
                // Park the pointer off-screen so stale hover states clear.
                state.last_pointer = (-1000.0, -1000.0);
                state.events.push(InputEvent::Park);
            }
            wl_pointer::Event::Button { button, state: bstate, .. } => {
                // BTN_LEFT = 0x110, BTN_TOUCH = 0x14a
                if button == 0x110 || button == 0x14a {
                    let pressed = matches!(bstate, WEnum::Value(ButtonState::Pressed));
                    let (x, y) = state.last_pointer;
                    state.events.push(InputEvent::Button { pressed, x, y });
                }
            }
            wl_pointer::Event::Axis { axis, value, .. } => {
                if matches!(axis, WEnum::Value(Axis::VerticalScroll)) {
                    state.events.push(InputEvent::Scroll { delta: (value / 10.0) as f32 });
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlTouch, ()> for WlState {
    fn event(
        state: &mut Self,
        _touch: &WlTouch,
        event: <WlTouch as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down { id, x, y, .. } => {
                if state.touch_id.is_none() {
                    let (x, y) = (x as f32, y as f32);
                    state.touch_id = Some(id);
                    state.last_touch = (x, y);
                    state.last_pointer = (x, y);
                    state.events.push(InputEvent::Button { pressed: true, x, y });
                }
            }
            wl_touch::Event::Motion { id, x, y, .. } => {
                if state.touch_id == Some(id) {
                    let (x, y) = (x as f32, y as f32);
                    state.last_touch = (x, y);
                    state.last_pointer = (x, y);
                    state.events.push(InputEvent::Motion { x, y });
                }
            }
            wl_touch::Event::Up { id, .. } => {
                if state.touch_id == Some(id) {
                    state.touch_id = None;
                    let (x, y) = state.last_touch;
                    state.events.push(InputEvent::Button { pressed: false, x, y });
                    // A finger leaves no hover behind.
                    state.events.push(InputEvent::Park);
                }
            }
            wl_touch::Event::Cancel => {
                if state.touch_id.take().is_some() {
                    let (x, y) = state.last_touch;
                    state.events.push(InputEvent::Cancel { x, y });
                    state.events.push(InputEvent::Park);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<WlKeyboard, ()> for WlState {
    fn event(
        state: &mut Self,
        _keyboard: &WlKeyboard,
        event: <WlKeyboard as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { fd, .. } => {
                drop(fd);
            }
            wl_keyboard::Event::Modifiers { mods_depressed, mods_latched, mods_locked, .. } => {
                state.mods = mods_depressed | mods_latched | mods_locked;
            }
            wl_keyboard::Event::Key { key, state: kstate, .. } => {
                let pressed = matches!(kstate, WEnum::Value(KeyState::Pressed));
                if pressed {
                    if let Some(k) = evdev_to_key(key, state.mods) {
                        state.events.push(InputEvent::Key(k));
                    }
                }
            }
            _ => {}
        }
    }
}

/// Translate a Linux evdev keycode (as sent by wl_keyboard, no +8 offset) into a Key.
fn evdev_to_key(code: u32, mods: u32) -> Option<Key> {
    let shift = mods & 1 != 0;
    let caps = mods & 2 != 0;
    let ctrl = mods & 4 != 0;
    if ctrl {
        match code {
            44 => return Some(if shift { Key::Redo } else { Key::Undo }), // Ctrl(+Shift)+Z
            21 => return Some(Key::Redo),                                  // Ctrl+Y
            _ => {}
        }
    }
    let letter = |c: char| -> Key {
        if shift ^ caps {
            Key::Char(c.to_ascii_uppercase())
        } else {
            Key::Char(c)
        }
    };
    let sym = |a: char, b: char| -> Key { Key::Char(if shift { b } else { a }) };
    let k = match code {
        1 => Key::Escape,
        2 => sym('1', '!'),
        3 => sym('2', '@'),
        4 => sym('3', '#'),
        5 => sym('4', '$'),
        6 => sym('5', '%'),
        7 => sym('6', '^'),
        8 => sym('7', '&'),
        9 => sym('8', '*'),
        10 => sym('9', '('),
        11 => sym('0', ')'),
        12 => sym('-', '_'),
        13 => sym('=', '+'),
        14 => Key::Backspace,
        15 => Key::Tab,
        16 => letter('q'),
        17 => letter('w'),
        18 => letter('e'),
        19 => letter('r'),
        20 => letter('t'),
        21 => letter('y'),
        22 => letter('u'),
        23 => letter('i'),
        24 => letter('o'),
        25 => letter('p'),
        26 => sym('[', '{'),
        27 => sym(']', '}'),
        28 | 96 => Key::Enter,
        30 => letter('a'),
        31 => letter('s'),
        32 => letter('d'),
        33 => letter('f'),
        34 => letter('g'),
        35 => letter('h'),
        36 => letter('j'),
        37 => letter('k'),
        38 => letter('l'),
        39 => sym(';', ':'),
        40 => sym('\'', '"'),
        41 => sym('`', '~'),
        43 => sym('\\', '|'),
        44 => letter('z'),
        45 => letter('x'),
        46 => letter('c'),
        47 => letter('v'),
        48 => letter('b'),
        49 => letter('n'),
        50 => letter('m'),
        51 => sym(',', '<'),
        52 => sym('.', '>'),
        53 => sym('/', '?'),
        57 => Key::Char(' '),
        102 => Key::Home,
        103 => Key::Up,
        104 => Key::Home,
        105 => Key::Left,
        106 => Key::Right,
        107 => Key::End,
        108 => Key::Down,
        109 => Key::End,
        111 => Key::Delete,
        119 => Key::Delete,
        _ => return None,
    };
    Some(k)
}

#[derive(Clone, Copy)]
pub struct RawHandles {
    pub surface: *mut c_void,
    pub display: *mut c_void,
}
unsafe impl Send for RawHandles {}
unsafe impl Sync for RawHandles {}

unsafe impl HasRawWindowHandle for RawHandles {
    fn raw_window_handle(&self) -> RawWindowHandle {
        let mut h = WaylandWindowHandle::empty();
        h.surface = self.surface;
        RawWindowHandle::Wayland(h)
    }
}

unsafe impl HasRawDisplayHandle for RawHandles {
    fn raw_display_handle(&self) -> RawDisplayHandle {
        let mut h = WaylandDisplayHandle::empty();
        h.display = self.display;
        RawDisplayHandle::Wayland(h)
    }
}

pub struct Window {
    pub conn: Connection,
    pub queue: EventQueue<WlState>,
    pub state: WlState,
    pub handles: RawHandles,
    pub qh: QueueHandle<WlState>,
}

impl Window {
    pub fn new(title: &str, app_id: &str, maximize: bool) -> Result<Window, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("wayland connect failed: {e}"))?;
        let mut queue = conn.new_event_queue::<WlState>();
        let qh = queue.handle();
        let display = conn.display();
        let _registry = display.get_registry(&qh, ());
        let mut state = WlState::default();
        state.qh = Some(qh.clone());
        queue
            .roundtrip(&mut state)
            .map_err(|e| format!("wayland roundtrip failed: {e}"))?;

        let compositor = state.compositor.clone().ok_or("compositor lacks wl_compositor")?;
        let wm_base = state.wm_base.clone().ok_or("compositor lacks xdg_wm_base")?;

        let surface = compositor.create_surface(&qh, ());
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let toplevel = xdg_surface.get_toplevel(&qh, ());
        toplevel.set_title(title.to_string());
        toplevel.set_app_id(app_id.to_string());
        toplevel.set_min_size(480, 360);
        if maximize {
            toplevel.set_maximized();
        }
        surface.commit();

        state.surface = Some(surface.clone());
        state.xdg_surface = Some(xdg_surface);
        state.toplevel = Some(toplevel);

        let surface_ptr = surface.id().as_ptr() as *mut c_void;
        let display_ptr = conn.backend().display_ptr() as *mut c_void;
        let handles = RawHandles {
            surface: surface_ptr,
            display: display_ptr,
        };

        // Wait for the first configure so we know the surface size.
        queue
            .roundtrip(&mut state)
            .map_err(|e| format!("wayland initial configure failed: {e}"))?;
        if state.width == 0 || state.height == 0 {
            state.width = 1024;
            state.height = 720;
        }
        log::info!(
            "wayland window created: {}x{} (configured={})",
            state.width,
            state.height,
            state.configured
        );

        Ok(Window {
            conn,
            queue,
            state,
            handles,
            qh,
        })
    }

    pub fn drain_events(&mut self) -> Vec<InputEvent> {
        std::mem::take(&mut self.state.events)
    }

    pub fn width(&self) -> u32 {
        self.state.width
    }
    pub fn height(&self) -> u32 {
        self.state.height
    }
    pub fn should_close(&self) -> bool {
        self.state.close
    }

    /// Apply a pending configure (resize) and return Some((w,h)) if changed.
    pub fn take_resize(&mut self) -> Option<(u32, u32)> {
        if self.state.dirty_configure {
            self.state.dirty_configure = false;
            Some((self.state.width, self.state.height))
        } else {
            None
        }
    }

    /// Dispatch already-received events and flush outgoing requests.
    pub fn dispatch(&mut self) -> Result<(), String> {
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| format!("wayland dispatch: {e}"))?;
        let _ = self.conn.flush();
        Ok(())
    }

    /// Poll the Wayland fd up to `timeout_ms`, read and dispatch events.
    /// Returns true if events were read.
    pub fn pump(&mut self, timeout_ms: i32) -> Result<bool, String> {
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| format!("wayland dispatch: {e}"))?;
        let _ = self.conn.flush();

        if let Some(guard) = self.conn.prepare_read() {
            let fd = guard.connection_fd();
            let mut pfd = libc::pollfd {
                fd: fd.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let r = unsafe { libc::poll(&mut pfd, 1, timeout_ms.max(0)) };
            if r > 0 && (pfd.revents & libc::POLLIN) != 0 {
                guard.read().map_err(|e| format!("wayland read: {e}"))?;
                self.queue
                    .dispatch_pending(&mut self.state)
                    .map_err(|e| format!("wayland dispatch: {e}"))?;
                let _ = self.conn.flush();
                return Ok(true);
            } else if r > 0 && (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                drop(guard);
                return Err("wayland connection closed".into());
            } else {
                drop(guard);
            }
        }
        Ok(false)
    }
}
