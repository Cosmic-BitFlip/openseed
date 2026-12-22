//! Orientacao EXIF na abertura e EXIF preservado no JPEG exportado.
use image::DynamicImage;
use std::path::Path;

fn app1(d: &[u8]) -> Option<&[u8]> {
    if !d.starts_with(&[0xFF, 0xD8]) { return None; }
    let mut i = 2;
    while i + 4 <= d.len() && d[i] == 0xFF && d[i + 1] != 0xDA {
        let end = i + 2 + u16::from_be_bytes([d[i + 2], d[i + 3]]) as usize;
        let seg = d.get(i..end)?;
        if seg.len() > 18 && seg[1] == 0xE1 && &seg[4..10] == b"Exif\0\0" { return Some(seg); }
        i = end;
    }
    None
}

/// Le a orientacao; com `reset`, grava 1 e remove a miniatura antiga (IFD1).
fn orient(seg: &mut [u8], reset: bool) -> u16 {
    let t = &mut seg[10..];
    let le = t[0] == b'I';
    let u16_at = |t: &[u8], o: usize| t.get(o..o + 2).map(|b| {
        let b = [b[0], b[1]];
        if le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) }
    });
    let (Some(a), Some(b)) = (u16_at(t, 4), u16_at(t, 6)) else { return 1 };
    let ifd = if le { (a as usize) | ((b as usize) << 16) } else { ((a as usize) << 16) | b as usize };
    let Some(n) = u16_at(t, ifd) else { return 1 };
    let mut found = 1;
    for k in 0..n as usize {
        let e = ifd + 2 + k * 12;
        if u16_at(t, e) == Some(0x0112) && e + 10 <= t.len() {
            found = u16_at(t, e + 8).unwrap_or(1);
            if reset { t[e + 8..e + 10].copy_from_slice(&if le { [1, 0] } else { [0, 1] }); }
        }
    }
    let next = ifd + 2 + n as usize * 12;
    if reset && next + 4 <= t.len() { t[next..next + 4].fill(0); }
    found
}

pub fn open(path: &Path) -> image::ImageResult<DynamicImage> {
    let img = image::open(path)?;
    let data = std::fs::read(path).unwrap_or_default();
    let o = app1(&data).map_or(1, |s| orient(&mut s.to_vec(), false));
    Ok(match o {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    })
}

/// Copia o EXIF do original para o JPEG ja codificado.
pub fn keep(source: Option<&Path>, jpeg: &mut Vec<u8>) {
    let Some(data) = source.and_then(|p| std::fs::read(p).ok()) else { return };
    let Some(seg) = app1(&data) else { return };
    let mut seg = seg.to_vec();
    orient(&mut seg, true);
    jpeg.splice(2..2, seg);
}
