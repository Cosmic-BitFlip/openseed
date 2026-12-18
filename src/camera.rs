//! Android camera integration for OpenSeed, ported from the user's `rscam` app.
//!
//! Uses Android's libcamera2ndk / libmediandk NDK APIs loaded dynamically via
//! dlopen/dlsym (same technique as rscam):
//!  - ACameraManager / ACameraDevice / ACameraCaptureSession
//!  - AImageReader for YUV_420_888 preview frames and JPEG still captures
//!  - Full manual controls: ISO, shutter, focus, white balance, EV, zoom
//!  - Tap-to-focus on the preview
//!
//! On non-Android hosts everything degrades gracefully to `CameraError::Unavailable`.

use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr::null_mut;
use std::sync::OnceLock;

pub type P = *mut c_void;

/// Preview sensor dimensions (landscape); the UI rotates this to portrait.
pub const SENSOR_W: usize = 960;
pub const SENSOR_H: usize = 720;
/// Portrait preview dimensions after rotation (width x height).
pub const OUT_W: u32 = 720;
pub const OUT_H: u32 = 960;

/// Camera control names (matching rscam's NOMES, anglicised).
pub const CONTROL_NAMES: [&str; 6] = ["ISO", "SHUTTER", "FOCUS", "WB", "EV", "ZOOM"];

pub const CONTROL_OPTIONS: [&[&str]; 6] = [
    &["auto", "100", "200", "400", "800", "1600", "3200"],
    &["auto", "1/1000", "1/500", "1/250", "1/125", "1/60", "1/30", "1/15", "1/4", "1s", "2s", "8s", "32s"],
    &["auto", "far", "3m", "1m", "50cm", "25cm", "10cm"],
    &["auto", "lamp", "fluor", "sun", "cloudy", "shade"],
    &["0", "+1", "+2", "+3", "+4", "-4", "-3", "-2", "-1"],
    &["1x", "1.5x", "2x", "3x", "4x"],
];

#[derive(Debug, Clone)]
pub enum CameraError {
    Unavailable,
    OpenFailed(i32),
    SessionFailed(i32),
    NoCameraFound,
    NoSuitableOutput,
    NotOpen,
}

impl std::fmt::Display for CameraError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CameraError::Unavailable => write!(f, "Camera API unavailable on this platform"),
            CameraError::OpenFailed(code) => write!(f, "Failed to open camera (error {code})"),
            CameraError::SessionFailed(code) => write!(f, "Failed to create capture session (error {code})"),
            CameraError::NoCameraFound => write!(f, "No camera devices found"),
            CameraError::NoSuitableOutput => write!(f, "No suitable capture output size"),
            CameraError::NotOpen => write!(f, "Camera is not open"),
        }
    }
}

impl std::error::Error for CameraError {}

#[cfg(target_os = "android")]
mod android {
    use super::*;

    #[repr(C)]
    pub struct IdList {
        pub n: i32,
        pub ids: *const *const c_char,
    }

    #[repr(C)]
    pub struct DevCb {
        pub ctx: P,
        pub disc: extern "C" fn(P, P),
        pub err: extern "C" fn(P, P, i32),
    }

    #[repr(C)]
    pub struct SesCb {
        pub ctx: P,
        pub a: extern "C" fn(P, P),
        pub b: extern "C" fn(P, P),
        pub c: extern "C" fn(P, P),
    }

    #[repr(C)]
    pub struct Entrada {
        pub tag: u32,
        pub tipo: u8,
        pub n: u32,
        pub data: *const u8,
    }

    pub extern "C" fn nada(_: P, _: P) {}
    pub extern "C" fn dev_err(_: P, _: P, e: i32) {
        log::error!("camera device error: {e}");
    }

    extern "C" {
        fn dlopen(filename: *const c_char, flag: i32) -> P;
        fn dlsym(handle: P, symbol: *const c_char) -> P;
    }

    fn lib(n: &str) -> Option<P> {
        for p in [n.to_string(), format!("/system/lib64/{n}")] {
            if let Ok(c) = CString::new(p) {
                let h = unsafe { dlopen(c.as_ptr(), 2 | 0x100) };
                if !h.is_null() {
                    return Some(h);
                }
            }
        }
        None
    }

    macro_rules! api {
        ($($l:ident $n:ident($($a:ty),*) -> $r:ty;)*) => {
            pub struct Api {
                $(pub $n: unsafe extern "C" fn($($a),*) -> $r,)*
            }
            impl Api {
                pub unsafe fn load(b: P, c: P, m: P, lb: P) -> Option<Api> {
                    Some(Api { $($n: {
                        let l = match stringify!($l) { "bn" => b, "cam" => c, "med" => m, _ => lb };
                        let p = dlsym(l, concat!(stringify!($n), "\0").as_ptr() as *const c_char);
                        if p.is_null() {
                            log::warn!("missing camera symbol: {}", stringify!($n));
                            return None;
                        }
                        std::mem::transmute(p)
                    },)* })
                }
            }
        };
    }

    api! {
        bn ABinderProcess_setThreadPoolMaxThreadCount(u32) -> bool;
        bn ABinderProcess_startThreadPool() -> ();
        cam ACameraManager_create() -> P;
        cam ACameraManager_getCameraIdList(P, *mut *mut IdList) -> i32;
        cam ACameraManager_openCamera(P, *const c_char, *const DevCb, *mut P) -> i32;
        cam ACameraDevice_createCaptureRequest(P, i32, *mut P) -> i32;
        cam ACameraOutputTarget_create(P, *mut P) -> i32;
        cam ACaptureRequest_addTarget(P, P) -> i32;
        cam ACaptureSessionOutputContainer_create(*mut P) -> i32;
        cam ACaptureSessionOutput_create(P, *mut P) -> i32;
        cam ACaptureSessionOutputContainer_add(P, P) -> i32;
        cam ACameraDevice_createCaptureSession(P, P, *const SesCb, *mut P) -> i32;
        cam ACameraCaptureSession_setRepeatingRequest(P, P, i32, *mut P, *mut i32) -> i32;
        cam ACameraCaptureSession_close(P) -> ();
        cam ACameraDevice_close(P) -> i32;
        med AImageReader_new(i32, i32, i32, i32, *mut P) -> i32;
        med AImageReader_getWindow(P, *mut P) -> i32;
        med AImageReader_acquireLatestImage(P, *mut P) -> i32;
        med AImageReader_delete(P) -> ();
        med AImage_getPlaneData(P, i32, *mut *const u8, *mut i32) -> i32;
        med AImage_getPlaneRowStride(P, i32, *mut i32) -> i32;
        med AImage_getPlanePixelStride(P, i32, *mut i32) -> i32;
        med AImage_delete(P) -> ();
        cam ACameraManager_getCameraCharacteristics(P, *const c_char, *mut P) -> i32;
        cam ACameraMetadata_getConstEntry(P, u32, *mut Entrada) -> i32;
        cam ACameraCaptureSession_capture(P, P, i32, *mut P, *mut i32) -> i32;
        cam ACaptureRequest_setEntry_u8(P, u32, u32, *const u8) -> i32;
        cam ACaptureRequest_setEntry_i32(P, u32, u32, *const i32) -> i32;
        cam ACaptureRequest_setEntry_i64(P, u32, u32, *const i64) -> i32;
        cam ACaptureRequest_setEntry_float(P, u32, u32, *const f32) -> i32;
    }

    pub struct Session {
        pub dev: P,
        pub ses: P,
        pub reader: P,
        pub jpg: P,
        pub req: P,
        pub foto: P,
        pub aw: i32,
        pub ah: i32,
        pub zmax: f32,
        pub ids_raw: Vec<*const c_char>,
        pub frontal: bool,
        pub server: P,
    }

    static API: OnceLock<Option<Api>> = OnceLock::new();

    pub fn load_api() -> Option<&'static Api> {
        API.get_or_init(|| unsafe {
            let b = lib("libbinder_ndk.so")?;
            let c = lib("libcamera2ndk.so")?;
            let m = lib("libmediandk.so")?;
            let lb = lib("libbinder.so")?;
            let api = Api::load(b, c, m, lb)?;
            // Binder thread pool is required for camera callbacks and frames.
            // Mirrors rscam: android::ProcessState::self()->startThreadPool()
            let pega = dlsym(lb, b"_ZN7android12ProcessState4selfEv\0".as_ptr() as *const c_char);
            let inicia = dlsym(lb, b"_ZN7android12ProcessState15startThreadPoolEv\0".as_ptr() as *const c_char);
            if !pega.is_null() && !inicia.is_null() {
                let pega: unsafe extern "C" fn() -> [usize; 3] = std::mem::transmute(pega);
                let inicia: unsafe extern "C" fn(usize) = std::mem::transmute(inicia);
                inicia(pega()[0]);
            }
            (api.ABinderProcess_setThreadPoolMaxThreadCount)(4);
            (api.ABinderProcess_startThreadPool)();
            Some(api)
        })
        .as_ref()
    }

    pub fn enumerate_ids() -> Vec<String> {
        let Some(a) = load_api() else { return Vec::new() };
        unsafe {
            let mgr = (a.ACameraManager_create)();
            let mut l: *mut IdList = null_mut();
            if (a.ACameraManager_getCameraIdList)(mgr, &mut l) != 0 || l.is_null() {
                return Vec::new();
            }
            (0..(*l).n as usize)
                .filter_map(|i| {
                    let p = *(*l).ids.add(i);
                    if p.is_null() {
                        None
                    } else {
                        Some(CStr::from_ptr(p).to_string_lossy().to_string())
                    }
                })
                .collect()
        }
    }

    unsafe fn ler(a: &Api, m: P, tag: u32) -> Vec<f64> {
        let mut e = Entrada { tag: 0, tipo: 0, n: 0, data: std::ptr::null() };
        if (a.ACameraMetadata_getConstEntry)(m, tag, &mut e) != 0 {
            return vec![];
        }
        (0..e.n as usize)
            .map(|i| match e.tipo {
                1 => *(e.data as *const i32).add(i) as f64,
                2 => *(e.data as *const f32).add(i) as f64,
                _ => *e.data.add(i) as f64,
            })
            .collect()
    }

    pub unsafe fn open_session(id: *const c_char, frontal: bool, razao: f64) -> Result<Session, CameraError> {
        let a = load_api().ok_or(CameraError::Unavailable)?;
        let mgr = (a.ACameraManager_create)();
        if mgr.is_null() {
            return Err(CameraError::Unavailable);
        }
        let dcb = Box::leak(Box::new(DevCb { ctx: null_mut(), disc: nada, err: dev_err }));
        let scb = Box::leak(Box::new(SesCb { ctx: null_mut(), a: nada, b: nada, c: nada }));
        let (mut dev, mut reader, mut win) = (null_mut(), null_mut(), null_mut());
        let r = (a.ACameraManager_openCamera)(mgr, id, dcb, &mut dev);
        if r != 0 || dev.is_null() {
            return Err(CameraError::OpenFailed(r));
        }
        if (a.AImageReader_new)(SENSOR_W as i32, SENSOR_H as i32, 0x23, 4, &mut reader) != 0 || reader.is_null() {
            return Err(CameraError::SessionFailed(-1));
        }
        (a.AImageReader_getWindow)(reader, &mut win);

        let (mut req, mut tgt, mut cont, mut out, mut ses) =
            (null_mut(), null_mut(), null_mut(), null_mut(), null_mut());
        (a.ACameraDevice_createCaptureRequest)(dev, 1, &mut req);
        (a.ACameraOutputTarget_create)(win, &mut tgt);
        (a.ACaptureRequest_addTarget)(req, tgt);
        (a.ACaptureSessionOutputContainer_create)(&mut cont);
        (a.ACaptureSessionOutput_create)(win, &mut out);
        (a.ACaptureSessionOutputContainer_add)(cont, out);

        let mut m = null_mut();
        (a.ACameraManager_getCameraCharacteristics)(mgr, id, &mut m);
        let (jw, jh) = ler(a, m, 0xD000A)
            .chunks(4)
            .filter(|c| c[0] == 256.0 && c[3] == 0.0)
            .map(|c| (c[1] as i32, c[2] as i32))
            .filter(|t| t.1 > 0 && (t.0 as f64 / t.1 as f64 - razao).abs() < 0.03)
            .max_by_key(|t| t.0 as i64 * t.1 as i64)
            .ok_or(CameraError::NoSuitableOutput)?;
        let area = ler(a, m, 0xF0000);
        let (aw, ah) = if area.len() >= 4 {
            (area[2] as i32, area[3] as i32)
        } else {
            (SENSOR_W as i32, SENSOR_H as i32)
        };
        let zmax = ler(a, m, 0xD0004).first().map_or(1.0, |&z| z as f32);
        let gira = ler(a, m, 0xE000E).first().map_or(90, |&g| g as i32);

        let (mut jpg, mut jwin, mut jtgt, mut jout, mut foto) =
            (null_mut(), null_mut(), null_mut(), null_mut(), null_mut());
        if (a.AImageReader_new)(jw, jh, 0x100, 2, &mut jpg) != 0 || jpg.is_null() {
            return Err(CameraError::SessionFailed(-2));
        }
        (a.AImageReader_getWindow)(jpg, &mut jwin);
        (a.ACameraDevice_createCaptureRequest)(dev, 2, &mut foto);
        (a.ACameraOutputTarget_create)(jwin, &mut jtgt);
        (a.ACaptureRequest_addTarget)(foto, jtgt);
        (a.ACaptureSessionOutput_create)(jwin, &mut jout);
        (a.ACaptureSessionOutputContainer_add)(cont, jout);
        (a.ACaptureRequest_setEntry_i32)(foto, 0x70003, 1, &gira);
        let quality: u8 = 97;
        (a.ACaptureRequest_setEntry_u8)(foto, 0x70004, 1, &quality);

        let r = (a.ACameraDevice_createCaptureSession)(dev, cont, scb, &mut ses);
        if r != 0 || ses.is_null() {
            return Err(CameraError::SessionFailed(r));
        }
        (a.ACameraCaptureSession_setRepeatingRequest)(ses, null_mut(), 1, &mut req, null_mut());
        log::info!("camera opened: jpeg {}x{} sensor {}x{} zoom-max {:.1}", jw, jh, aw, ah, zmax);
        Ok(Session {
            dev,
            ses,
            reader,
            jpg,
            req,
            foto,
            aw,
            ah,
            zmax,
            ids_raw: Vec::new(),
            frontal,
            server: mgr,
        })
    }

    pub unsafe fn close_session(s: &Session) {
        let Some(a) = load_api() else { return };
        (a.ACameraCaptureSession_close)(s.ses);
        (a.ACameraDevice_close)(s.dev);
        (a.AImageReader_delete)(s.reader);
        (a.AImageReader_delete)(s.jpg);
        let _ = (a, s.server);
    }

    pub unsafe fn apply_controls(a: &Api, c: &Session, v: &[usize; 6], torch: bool) {
        for r in [c.req, c.foto] {
            let manual = v[0] > 0 || v[1] > 0;
            // CONTROL_AE_MODE: OFF when manual exposure, else ON
            (a.ACaptureRequest_setEntry_u8)(r, 0x10003, 1, &(!manual as u8));
            // FLASH_MODE: 2 = TORCH
            (a.ACaptureRequest_setEntry_u8)(r, 0x40002, 1, &(if torch { 2 } else { 0 }));
            if manual {
                let iso = [400, 100, 200, 400, 800, 1600, 3200][v[0].min(6)];
                let s = 1_000_000_000i64;
                let full = [s / 60, s / 1000, s / 500, s / 250, s / 125, s / 60, s / 30, s / 15, s / 4, s, 2 * s, 8 * s, 32 * s]
                    [v[1].min(12)];
                let t = if r == c.req { full.min(s / 4) } else { full };
                (a.ACaptureRequest_setEntry_i32)(r, 0xE0002, 1, &iso); // SENSOR_SENSITIVITY
                (a.ACaptureRequest_setEntry_i64)(r, 0xE0000, 1, &t); // SENSOR_EXPOSURE_TIME
                (a.ACaptureRequest_setEntry_i64)(r, 0xE0001, 1, &t.max(33_333_333)); // SENSOR_FRAME_DURATION
            }
            // CONTROL_AF_MODE: 4 = CONTINUOUS_PICTURE, 0 = OFF
            (a.ACaptureRequest_setEntry_u8)(r, 0x10007, 1, &(if v[2] == 0 { 4 } else { 0 }));
            if v[2] > 0 {
                let d = [0.0f32, 0.0, 0.33, 1.0, 2.0, 4.0, 10.0][v[2].min(6)];
                (a.ACaptureRequest_setEntry_float)(r, 0x80003, 1, &d); // LENS_FOCUS_DISTANCE (diopters)
            }
            // CONTROL_AWB_MODE
            (a.ACaptureRequest_setEntry_u8)(r, 0x1000B, 1, &[1u8, 2, 3, 5, 6, 8][v[3].min(5)]);
            // CONTROL_AE_EXPOSURE_COMPENSATION
            let ev = [0, 1, 2, 3, 4, -4, -3, -2, -1][v[4].min(8)];
            (a.ACaptureRequest_setEntry_i32)(r, 0x10001, 1, &ev);
            // SCALER_CROP_REGION for digital zoom
            let z = [1.0f32, 1.5, 2.0, 3.0, 4.0][v[5].min(4)].min(c.zmax.max(1.0));
            let (aw, ah) = (c.aw, c.ah);
            let (zw, zh) = ((aw as f32 / z) as i32, (ah as f32 / z) as i32);
            let crop = [(aw - zw) / 2, (ah - zh) / 2, zw.max(1), zh.max(1)];
            (a.ACaptureRequest_setEntry_i32)(r, 0xD0000, 4, crop.as_ptr());
        }
        let mut req = c.req;
        (a.ACameraCaptureSession_setRepeatingRequest)(c.ses, null_mut(), 1, &mut req, null_mut());
    }

    /// Tap-to-focus: u, t are 0..1 across the sensor frame.
    pub unsafe fn focus(a: &Api, c: &Session, u: f32, t: f32, zoom: f32) {
        let (aw, ah) = (c.aw as f32, c.ah as f32);
        let (cw, ch) = (aw / zoom, ah / zoom);
        let x = ((aw - cw) / 2.0 + t * cw) as i32;
        let y = ((ah - ch) / 2.0 + (1.0 - u) * ch) as i32;
        let m = c.aw / 20;
        let area = [
            (x - m).max(0),
            (y - m).max(0),
            (x + m).min(c.aw - 1),
            (y + m).min(c.ah - 1),
            1000,
        ];
        let mut req = c.req;
        for r in [c.req, c.foto] {
            (a.ACaptureRequest_setEntry_i32)(r, 0x10008, 5, area.as_ptr()); // CONTROL_AF_REGIONS
            (a.ACaptureRequest_setEntry_u8)(r, 0x10007, 1, &1); // AF_MODE AUTO
        }
        (a.ACaptureRequest_setEntry_u8)(req, 0x10009, 1, &1); // AF_TRIGGER START
        (a.ACameraCaptureSession_capture)(c.ses, null_mut(), 1, &mut req, null_mut());
        (a.ACaptureRequest_setEntry_u8)(req, 0x10009, 1, &0);
        (a.ACameraCaptureSession_setRepeatingRequest)(c.ses, null_mut(), 1, &mut req, null_mut());
    }

    /// Pull the latest preview frame and write RGBA8 (OUT_W x OUT_H portrait) into `out`.
    pub unsafe fn grab_frame(a: &Api, c: &Session, out: &mut [u8]) -> bool {
        let mut img = null_mut();
        if (a.AImageReader_acquireLatestImage)(c.reader, &mut img) != 0 || img.is_null() {
            return false;
        }
        let plane = |i: i32| -> (*const u8, usize, usize) {
            let mut p: *const u8 = std::ptr::null();
            let (mut len, mut row, mut px) = (0i32, 0i32, 0i32);
            (a.AImage_getPlaneData)(img, i, &mut p as *mut *const u8, &mut len);
            (a.AImage_getPlaneRowStride)(img, i, &mut row);
            (a.AImage_getPlanePixelStride)(img, i, &mut px);
            (p, row as usize, px as usize)
        };
        let (y, u, v) = (plane(0), plane(1), plane(2));
        if y.0.is_null() || u.0.is_null() || v.0.is_null() {
            (a.AImage_delete)(img);
            return false;
        }
        let out_w = (OUT_W as usize).min(SENSOR_H);
        let out_h = (OUT_H as usize).min(SENSOR_W);
        for dy in 0..out_h {
            for dx in 0..out_w {
                let (sx, sy) = if c.frontal {
                    (SENSOR_W - 1 - dy.min(SENSOR_W - 1), dx)
                } else {
                    (dy.min(SENSOR_W - 1), SENSOR_H - 1 - dx)
                };
                let l = *y.0.add(sy * y.1 + sx * y.2) as i32;
                let cb = *u.0.add(sy / 2 * u.1 + sx / 2 * u.2) as i32 - 128;
                let cr = *v.0.add(sy / 2 * v.1 + sx / 2 * v.2) as i32 - 128;
                let o = (dy * out_w + dx) * 4;
                out[o] = (l + ((359 * cr) >> 8)).clamp(0, 255) as u8;
                out[o + 1] = (l - ((88 * cb + 183 * cr) >> 8)).clamp(0, 255) as u8;
                out[o + 2] = (l + ((454 * cb) >> 8)).clamp(0, 255) as u8;
                out[o + 3] = 255;
            }
        }
        (a.AImage_delete)(img);
        true
    }

    pub unsafe fn trigger_capture(a: &Api, c: &Session) {
        let mut r = c.foto;
        (a.ACameraCaptureSession_capture)(c.ses, null_mut(), 1, &mut r, null_mut());
    }

    /// Poll for a finished JPEG capture; returns the encoded bytes when ready.
    pub unsafe fn poll_jpeg(a: &Api, c: &Session) -> Option<Vec<u8>> {
        let mut img = null_mut();
        if (a.AImageReader_acquireLatestImage)(c.jpg, &mut img) != 0 || img.is_null() {
            return None;
        }
        let mut p: *const u8 = std::ptr::null();
        let mut n: i32 = 0;
        (a.AImage_getPlaneData)(img, 0, &mut p as *mut *const u8, &mut n);
        let out = if !p.is_null() && n > 0 {
            Some(std::slice::from_raw_parts(p, n as usize).to_vec())
        } else {
            None
        };
        (a.AImage_delete)(img);
        out
    }
}

// ============================================================
// Public camera handle
// ============================================================

pub struct Camera {
    pub ids: Vec<String>,
    pub active: usize,
    /// Selected option index per control: ISO, SHUTTER, FOCUS, WB, EV, ZOOM
    pub controls: [usize; 6],
    pub torch: bool,
    pub open: bool,
    pub last_error: Option<String>,
    #[cfg(target_os = "android")]
    session: Option<android::Session>,
    #[cfg(target_os = "android")]
    ids_raw: Vec<*const c_char>,
}

impl Camera {
    pub fn new() -> Self {
        Camera {
            ids: Vec::new(),
            active: 0,
            controls: [0; 6],
            torch: false,
            open: false,
            last_error: None,
            #[cfg(target_os = "android")]
            session: None,
            #[cfg(target_os = "android")]
            ids_raw: Vec::new(),
        }
    }

    /// Enumerate camera IDs ("0" rear, "1" front typically).
    pub fn enumerate(&mut self) -> Vec<String> {
        #[cfg(target_os = "android")]
        {
            self.ids = android::enumerate_ids();
        }
        #[cfg(not(target_os = "android"))]
        {
            self.ids.clear();
        }
        self.ids.clone()
    }

    pub fn zmax(&self) -> f32 {
        #[cfg(target_os = "android")]
        {
            self.session.as_ref().map_or(1.0, |s| s.zmax)
        }
        #[cfg(not(target_os = "android"))]
        {
            1.0
        }
    }

    /// Open the camera at index `index` (0-based into `ids`).
    pub fn open_index(&mut self, index: usize) -> Result<(), CameraError> {
        #[cfg(target_os = "android")]
        {
            self.close();
            if self.ids.is_empty() {
                self.enumerate();
            }
            let Some(id_str) = self.ids.get(index).cloned() else {
                self.last_error = Some(CameraError::NoCameraFound.to_string());
                return Err(CameraError::NoCameraFound);
            };
            let c_id = CString::new(id_str).unwrap();
            self.active = index;
            let frontal = index == 1;
            match unsafe { android::open_session(c_id.as_ptr(), frontal, 4.0 / 3.0) } {
                Ok(s) => {
                    self.session = Some(s);
                    self.open = true;
                    self.controls = [0; 6];
                    self.torch = false;
                    self.last_error = None;
                    Ok(())
                }
                Err(e) => {
                    self.last_error = Some(e.to_string());
                    Err(e)
                }
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            self.last_error = Some(CameraError::Unavailable.to_string());
            Err(CameraError::Unavailable)
        }
    }

    pub fn close(&mut self) {
        #[cfg(target_os = "android")]
        {
            if let Some(s) = self.session.take() {
                unsafe { android::close_session(&s) };
            }
        }
        self.open = false;
    }

    /// Apply the current manual control selections to the capture requests.
    pub fn apply_controls(&mut self) {
        #[cfg(target_os = "android")]
        {
            if let (Some(s), Some(a)) = (self.session.as_ref(), android::load_api()) {
                unsafe { android::apply_controls(a, s, &self.controls, self.torch) };
            }
        }
    }

    pub fn focus_at(&mut self, u: f32, t: f32) {
        #[cfg(target_os = "android")]
        {
            if let (Some(s), Some(a)) = (self.session.as_ref(), android::load_api()) {
                let zoom = [1.0f32, 1.5, 2.0, 3.0, 4.0][self.controls[5].min(4)];
                unsafe { android::focus(a, s, u, t, zoom) };
            }
        }
    }

    /// Grab the latest preview frame into `out` (RGBA8, OUT_W x OUT_H).
    /// Returns true if a new frame was written.
    pub fn grab_preview(&mut self, out: &mut Vec<u8>) -> bool {
        let need = (OUT_W * OUT_H * 4) as usize;
        if out.len() != need {
            out.resize(need, 0);
        }
        #[cfg(target_os = "android")]
        {
            if let (Some(s), Some(a)) = (self.session.as_ref(), android::load_api()) {
                return unsafe { android::grab_frame(a, s, out) };
            }
        }
        false
    }

    pub fn capture(&mut self) {
        #[cfg(target_os = "android")]
        {
            if let (Some(s), Some(a)) = (self.session.as_ref(), android::load_api()) {
                unsafe { android::trigger_capture(a, s) };
            }
        }
    }

    /// Poll for a finished JPEG capture.
    pub fn poll_photo(&mut self) -> Option<Vec<u8>> {
        #[cfg(target_os = "android")]
        {
            if let (Some(s), Some(a)) = (self.session.as_ref(), android::load_api()) {
                return unsafe { android::poll_jpeg(a, s) };
            }
        }
        None
    }
}

impl Default for Camera {
    fn default() -> Self {
        Camera::new()
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        self.close();
    }
}

/// YUV420 planar conversion helper (kept for tests / non-Android fallback).
pub fn yuv420_to_rgba(
    y_plane: &[u8],
    u_plane: &[u8],
    v_plane: &[u8],
    width: u32,
    height: u32,
    y_stride: usize,
    uv_stride: usize,
    uv_pixel_stride: usize,
) -> Vec<u8> {
    let mut out = vec![0u8; (width * height * 4) as usize];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let yv = y_plane[y * y_stride + x] as f32;
            let uv_x = x / 2;
            let uv_y = y / 2;
            let u = u_plane[uv_y * uv_stride + uv_x * uv_pixel_stride] as f32 - 128.0;
            let v = v_plane[uv_y * uv_stride + uv_x * uv_pixel_stride] as f32 - 128.0;
            let c = yv - 16.0;
            let r = (1.164 * c + 1.596 * v).clamp(0.0, 255.0) as u8;
            let g = (1.164 * c - 0.392 * u - 0.813 * v).clamp(0.0, 255.0) as u8;
            let b = (1.164 * c + 2.017 * u).clamp(0.0, 255.0) as u8;
            let idx = (y * width as usize + x) * 4;
            out[idx] = r;
            out[idx + 1] = g;
            out[idx + 2] = b;
            out[idx + 3] = 255;
        }
    }
    out
}
