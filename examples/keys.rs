//! Virtual-keyboard helper for end-to-end UI testing under wlroots/mango.
//! Sends raw evdev keycodes via zwp_virtual_keyboard_v1 so tests don't depend
//! on wtype's xkb keymap lookup.
//!
//! Commands:
//!   keys type <text>          type literal text (supports letters, digits, common punctuation)
//!   keys key <name> [...]     press keys: Escape, Return, Backspace, Tab, Delete,
//!                             Left/Right/Up/Down/Home/End, ctrl+z, ctrl+shift+z, shift+a, ...
//!   keys enter                press Return
//!   keys esc                  press Escape

use std::time::{Duration, Instant};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{delegate_noop, Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1;
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1;

const MOD_SHIFT: u32 = 1;
const MOD_CTRL: u32 = 4;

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

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ignore ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ignore ZwpVirtualKeyboardV1);

fn char_evdev(c: char) -> Option<(u32, bool)> {
    let code = match c {
        '1' => 2, '2' => 3, '3' => 4, '4' => 5, '5' => 6, '6' => 7, '7' => 8, '8' => 9,
        '9' => 10, '0' => 11,
        '-' => 12, '=' => 13,
        'q' => 16, 'w' => 17, 'e' => 18, 'r' => 19, 't' => 20, 'y' => 21, 'u' => 22,
        'i' => 23, 'o' => 24, 'p' => 25,
        '[' => 26, ']' => 27,
        'a' => 30, 's' => 31, 'd' => 32, 'f' => 33, 'g' => 34, 'h' => 35, 'j' => 36,
        'k' => 37, 'l' => 38,
        ';' => 39, '\'' => 40, '`' => 41, '\\' => 43,
        'z' => 44, 'x' => 45, 'c' => 46, 'v' => 47, 'b' => 48, 'n' => 49, 'm' => 50,
        ',' => 51, '.' => 52, '/' => 53, ' ' => 57,
        // shifted pairs
        '!' => return Some((2, true)), '@' => return Some((3, true)),
        '#' => return Some((4, true)), '$' => return Some((5, true)),
        '%' => return Some((6, true)), '^' => return Some((7, true)),
        '&' => return Some((8, true)), '*' => return Some((9, true)),
        '(' => return Some((10, true)), ')' => return Some((11, true)),
        '_' => return Some((12, true)), '+' => return Some((13, true)),
        '{' => return Some((26, true)), '}' => return Some((27, true)),
        ':' => return Some((39, true)), '"' => return Some((40, true)),
        '~' => return Some((41, true)), '|' => return Some((43, true)),
        '<' => return Some((51, true)), '>' => return Some((52, true)),
        '?' => return Some((53, true)),
        c if c.is_ascii_uppercase() => {
            let lower = c.to_ascii_lowercase();
            let (code, _) = char_evdev(lower)?;
            return Some((code, true));
        }
        c if c.is_ascii_lowercase() => {
            let (code, _) = char_evdev(c)?;
            return Some((code, false));
        }
        _ => return None,
    };
    Some((code, false))
}

fn named_evdev(name: &str) -> Option<u32> {
    Some(match name {
        "Escape" | "esc" => 1,
        "Return" | "Enter" | "enter" => 28,
        "Backspace" | "BackSpace" | "backspace" => 14,
        "Tab" | "tab" => 15,
        "Delete" | "delete" | "del" => 111,
        "Left" | "left" => 105,
        "Right" | "right" => 106,
        "Up" | "up" => 103,
        "Down" | "down" => 108,
        "Home" | "home" => 102,
        "End" | "end" => 107,
        _ => return None,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: keys <type TEXT | key NAME... | enter | esc>");
        std::process::exit(2);
    }
    let conn = Connection::connect_to_env().expect("connect wayland");
    let (globals, mut queue) = registry_queue_init::<State>(&conn).expect("registry init");
    let qh = queue.handle();
    let seat: WlSeat = globals
        .bind(&qh, 1..=7, ())
        .expect("wl_seat not available");
    let manager = globals
        .bind::<ZwpVirtualKeyboardManagerV1, _, _>(&qh, 1..=1, ())
        .expect("zwp_virtual_keyboard_manager_v1 not supported");
    queue.roundtrip(&mut State).expect("roundtrip");
    let kb = manager.create_virtual_keyboard(&seat, &qh, ());
    queue.roundtrip(&mut State).expect("roundtrip");

    // Upload a keymap (wlroots requires one before accepting key events).
    let keymap = std::process::Command::new("xkbcli")
        .arg("compile-keymap")
        .env("XKB_CONFIG_ROOT", "/data/data/com.termux/files/usr/share/X11/xkb")
        .output()
        .expect("run xkbcli compile-keymap");
    if !keymap.status.success() {
        eprintln!("xkbcli failed: {}", String::from_utf8_lossy(&keymap.stderr));
        std::process::exit(1);
    }
    let map = keymap.stdout;
    let name = b"openseed-keys\0";
    let fd = unsafe { libc::syscall(libc::SYS_memfd_create, name.as_ptr(), 0) } as i32;
    assert!(fd >= 0, "memfd_create failed");
    let mut off = 0usize;
    while off < map.len() {
        let n = unsafe {
            libc::write(fd, map[off..].as_ptr() as *const libc::c_void, map.len() - off)
        };
        if n <= 0 {
            panic!("write keymap failed");
        }
        off += n as usize;
    }
    unsafe { libc::lseek(fd, 0, libc::SEEK_SET) };
    kb.keymap(1, unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) }, map.len() as u32);
    conn.flush().ok();
    queue.roundtrip(&mut State).expect("roundtrip");
    unsafe { libc::close(fd) };

    let t0 = Instant::now();
    let mut now = || t0.elapsed().as_millis() as u32;
    let mut flush = |conn: &Connection, queue: &mut wayland_client::EventQueue<State>, wait_ms: u64| {
        conn.flush().ok();
        std::thread::sleep(Duration::from_millis(wait_ms));
        queue.roundtrip(&mut State).ok();
    };
    let tap = |kb: &ZwpVirtualKeyboardV1, code: u32, mods: u32, conn: &Connection, queue: &mut wayland_client::EventQueue<State>| {
        if mods != 0 {
            kb.modifiers(mods, 0, 0, 0);
            kb.frame_dummy();
        }
        kb.key(now(), code, 1);
        flush(conn, queue, 30);
        kb.key(now(), code, 0);
        if mods != 0 {
            kb.modifiers(0, 0, 0, 0);
        }
        flush(conn, queue, 30);
    };

    match args[1].as_str() {
        "type" => {
            for arg in &args[2..] {
                for ch in arg.chars() {
                    if let Some((code, shift)) = char_evdev(ch) {
                        tap(&kb, code, if shift { MOD_SHIFT } else { 0 }, &conn, &mut queue);
                    } else {
                        eprintln!("keys: unsupported char {ch:?}");
                    }
                }
            }
        }
        "enter" => tap(&kb, 28, 0, &conn, &mut queue),
        "esc" => tap(&kb, 1, 0, &conn, &mut queue),
        "key" => {
            for spec in &args[2..] {
                let parts: Vec<&str> = spec.split('+').collect();
                let mut mods = 0u32;
                for p in &parts[..parts.len() - 1] {
                    match p.to_ascii_lowercase().as_str() {
                        "ctrl" | "control" => mods |= MOD_CTRL,
                        "shift" => mods |= MOD_SHIFT,
                        other => eprintln!("keys: unknown modifier {other}"),
                    }
                }
                let last = parts[parts.len() - 1];
                let code = if last.chars().count() == 1 {
                    char_evdev(last.chars().next().unwrap()).map(|(c, sh)| {
                        if sh {
                            mods |= MOD_SHIFT;
                        }
                        c
                    })
                } else {
                    named_evdev(last)
                };
                match code {
                    Some(c) => tap(&kb, c, mods, &conn, &mut queue),
                    None => eprintln!("keys: unknown key {last}"),
                }
            }
        }
        other => {
            eprintln!("unknown command: {other}");
            std::process::exit(2);
        }
    }
    kb.destroy();
    let _ = manager;
    flush(&conn, &mut queue, 30);
}

trait FrameDummy {
    fn frame_dummy(&self) {}
}
impl FrameDummy for ZwpVirtualKeyboardV1 {}
