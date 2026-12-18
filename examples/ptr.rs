//! Tiny virtual-pointer helper for end-to-end UI testing under wlroots/mango.
//!
//! Commands:
//!   ptr move <x> <y>
//!   ptr click <x> <y>
//!   ptr down <x> <y>
//!   ptr up
//!   ptr drag <x1> <y1> <x2> <y2> [steps]
//!   ptr scroll <x> <y> <dy> [clicks]
//!   ptr sleep <ms>

use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1;
use wayland_client::protocol::wl_pointer::{Axis, ButtonState};
use wayland_protocols_wlr::virtual_pointer::v1::client::zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1;

const EXTENT_X: u32 = 720;
const EXTENT_Y: u32 = 1640;
const BTN_LEFT: u32 = 0x110;

struct State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(State: ignore ZwlrVirtualPointerManagerV1);
delegate_noop!(State: ignore ZwlrVirtualPointerV1);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: ptr <move|click|down|up|drag|scroll|sleep> ...");
        std::process::exit(2);
    }
    let conn = Connection::connect_to_env().expect("connect wayland");
    let (globals, mut queue) = registry_queue_init::<State>(&conn).expect("registry init");
    let qh = queue.handle();
    let manager = globals
        .bind::<ZwlrVirtualPointerManagerV1, _, _>(&qh, 1..=1, ())
        .expect("zwlr_virtual_pointer_manager_v1 not supported");
    queue.roundtrip(&mut State).expect("roundtrip");
    let ptr = manager.create_virtual_pointer(None, &qh, ());
    queue.roundtrip(&mut State).expect("roundtrip");

    let t0 = Instant::now();
    let mut now = || t0.elapsed().as_millis() as u32;
    let num = |i: usize| -> f64 { args.get(i).and_then(|s| s.parse().ok()).unwrap_or(0.0) };
    let mut flush = |conn: &Connection, queue: &mut wayland_client::EventQueue<State>, wait_ms: u64| {
        conn.flush().ok();
        std::thread::sleep(Duration::from_millis(wait_ms));
        queue.roundtrip(&mut State).ok();
    };

    match args[1].as_str() {
        "move" => {
            ptr.motion_absolute(now(), num(2) as u32, num(3) as u32, EXTENT_X, EXTENT_Y);
            ptr.frame();
            flush(&conn, &mut queue, 60);
        }
        "click" | "down" => {
            ptr.motion_absolute(now(), num(2) as u32, num(3) as u32, EXTENT_X, EXTENT_Y);
            ptr.frame();
            flush(&conn, &mut queue, 120);
            ptr.button(now(), BTN_LEFT, ButtonState::Pressed);
            ptr.frame();
            flush(&conn, &mut queue, 80);
            if args[1] == "click" {
                ptr.button(now(), BTN_LEFT, ButtonState::Released);
                ptr.frame();
                flush(&conn, &mut queue, 80);
            }
        }
        "up" => {
            ptr.button(now(), BTN_LEFT, ButtonState::Released);
            ptr.frame();
            flush(&conn, &mut queue, 80);
        }
        "drag" => {
            let (x1, y1, x2, y2) = (num(2), num(3), num(4), num(5));
            let steps = args.get(6).and_then(|s| s.parse().ok()).unwrap_or(12u32);
            ptr.motion_absolute(now(), x1 as u32, y1 as u32, EXTENT_X, EXTENT_Y);
            ptr.frame();
            flush(&conn, &mut queue, 120);
            ptr.button(now(), BTN_LEFT, ButtonState::Pressed);
            ptr.frame();
            flush(&conn, &mut queue, 80);
            for i in 1..=steps {
                let t = i as f64 / steps as f64;
                let x = x1 + (x2 - x1) * t;
                let y = y1 + (y2 - y1) * t;
                ptr.motion_absolute(now(), x as u32, y as u32, EXTENT_X, EXTENT_Y);
                ptr.frame();
                flush(&conn, &mut queue, 30);
            }
            ptr.button(now(), BTN_LEFT, ButtonState::Released);
            ptr.frame();
            flush(&conn, &mut queue, 80);
        }
        "scroll" => {
            let (x, y, dy) = (num(2), num(3), num(4));
            let clicks = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(1i32);
            ptr.motion_absolute(now(), x as u32, y as u32, EXTENT_X, EXTENT_Y);
            ptr.frame();
            flush(&conn, &mut queue, 100);
            for _ in 0..clicks {
                ptr.axis(now(), Axis::VerticalScroll, dy);
                ptr.frame();
                flush(&conn, &mut queue, 40);
            }
            flush(&conn, &mut queue, 60);
        }
        "sleep" => {
            flush(&conn, &mut queue, num(2) as u64);
        }
        other => {
            eprintln!("unknown command: {other}");
            std::process::exit(2);
        }
    }
    ptr.destroy();
    manager.destroy();
    conn.flush().ok();
    std::thread::sleep(Duration::from_millis(30));
}
