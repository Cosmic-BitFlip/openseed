//! Tiny wlr-screencopy screenshot helper used to verify the UI during development.
//! Usage: cargo run --example shot -- /path/out.png [output-index]

use std::fs::File;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::{
    self as frame, ZwlrScreencopyFrameV1,
};
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_manager_v1::ZwlrScreencopyManagerV1;

struct State {
    shm: wl_shm::WlShm,
    mmap: Option<(*mut u8, usize)>,
    keep_file: Option<File>,
    pool: Option<wl_shm_pool::WlShmPool>,
    buffer: Option<wl_buffer::WlBuffer>,
    info: Option<(u32, u32, u32, wl_shm::Format)>,
    y_invert: bool,
    pixels: Option<(Vec<u8>, u32, u32)>,
    done: bool,
    failed: bool,
}

fn alloc_shm(size: usize) -> (OwnedFd, *mut u8) {
    let name = b"openseed-shot\0";
    let fd = unsafe { libc::syscall(libc::SYS_memfd_create, name.as_ptr(), 0) } as i32;
    assert!(fd >= 0, "memfd_create failed");
    let r = unsafe { libc::ftruncate(fd, size as i64) };
    assert_eq!(r, 0, "ftruncate failed");
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            size,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };
    assert!(ptr != libc::MAP_FAILED, "mmap failed");
    (unsafe { OwnedFd::from_raw_fd(fd) }, ptr as *mut u8)
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: <wl_registry::WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrScreencopyFrameV1, ()> for State {
    fn event(
        state: &mut Self,
        proxy: &ZwlrScreencopyFrameV1,
        event: frame::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            frame::Event::Buffer {
                format,
                width,
                height,
                stride,
            } => {
                let format = match format {
                    WEnum::Value(f) => f,
                    _ => {
                        state.failed = true;
                        return;
                    }
                };
                let size = stride as usize * height as usize;
                let (fd, ptr) = alloc_shm(size);
                let pool = state.shm.create_pool(fd.as_fd(), size as i32, qh, ());
                let buffer = pool.create_buffer(
                    0,
                    width as i32,
                    height as i32,
                    stride as i32,
                    format,
                    qh,
                    (),
                );
                proxy.copy(&buffer);
                state.mmap = Some((ptr, size));
                state.keep_file = Some(File::from(fd));
                state.pool = Some(pool);
                state.buffer = Some(buffer);
                state.info = Some((width, height, stride, format));
            }
            frame::Event::Flags { flags } => {
                state.y_invert = matches!(flags, WEnum::Value(f) if f.contains(frame::Flags::YInvert));
            }
            frame::Event::Ready { .. } => {
                if let (Some((ptr, size)), Some((w, h, stride, format))) =
                    (state.mmap.take(), state.info.take())
                {
                    let data = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
                    unsafe {
                        libc::munmap(ptr as *mut libc::c_void, size);
                    }
                    let mut rgba = vec![0u8; (w * h * 4) as usize];
                    for y in 0..h {
                        let sy = if state.y_invert { h - 1 - y } else { y };
                        for x in 0..w {
                            let o = sy as usize * stride as usize + x as usize * 4;
                            let d = (y as usize * w as usize + x as usize) * 4;
                            let (b, g, r, a) = (data[o], data[o + 1], data[o + 2], data[o + 3]);
                            let a = if matches!(format, wl_shm::Format::Xrgb8888) {
                                255
                            } else {
                                a
                            };
                            rgba[d] = r;
                            rgba[d + 1] = g;
                            rgba[d + 2] = b;
                            rgba[d + 3] = a;
                        }
                    }
                    state.pixels = Some((rgba, w, h));
                }
                state.done = true;
            }
            frame::Event::Failed => {
                state.failed = true;
                state.done = true;
            }
            _ => {}
        }
    }
}

wayland_client::delegate_noop!(State: ignore wl_shm::WlShm);
wayland_client::delegate_noop!(State: ignore wl_shm_pool::WlShmPool);
wayland_client::delegate_noop!(State: ignore wl_buffer::WlBuffer);
wayland_client::delegate_noop!(State: ignore wl_output::WlOutput);
wayland_client::delegate_noop!(State: ignore ZwlrScreencopyManagerV1);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out_path = args.get(1).cloned().unwrap_or_else(|| "shot.png".into());
    let out_idx: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);

    let conn = Connection::connect_to_env().expect("connect wayland");
    let (globals, mut queue) = registry_queue_init::<State>(&conn).expect("registry init");
    let qh = queue.handle();
    let shm = globals
        .bind::<wl_shm::WlShm, _, _>(&qh, 1..=1, ())
        .expect("wl_shm");
    let manager = globals
        .bind::<ZwlrScreencopyManagerV1, _, _>(&qh, 1..=2, ())
        .expect("wlr_screencopy_manager_v1 not supported by compositor");
    let output = globals
        .bind::<wl_output::WlOutput, _, _>(&qh, 1..=1, ())
        .expect("no wl_output");
    let _ = out_idx;
    let frame = manager.capture_output(0, &output, &qh, ());
    let mut state = State {
        shm,
        mmap: None,
        keep_file: None,
        pool: None,
        buffer: None,
        info: None,
        y_invert: false,
        pixels: None,
        done: false,
        failed: false,
    };
    while !state.done {
        queue.blocking_dispatch(&mut state).expect("dispatch");
    }
    frame.destroy();
    manager.destroy();
    if state.failed {
        eprintln!("screencopy failed");
        std::process::exit(1);
    }
    let (rgba, w, h) = state.pixels.expect("no pixels");
    let img = image::RgbaImage::from_raw(w, h, rgba).expect("image");
    img.save(&out_path).expect("save png");
    println!("saved {out_path} {w}x{h} y_invert={}", state.y_invert);
}
