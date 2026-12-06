//! Cutout masks: a perforated sheet the app draws as one closed surface with
//! its holes left out by texture. The view sends one byte per pixel; the
//! files get a PNG, white and opaque on the sheet and clear in the holes,
//! that GLB reads as `alphaMode: MASK` and USDZ through an opacity threshold.

use super::{unbase64, usdz::crc32, SceneImage};
use crate::view;

/// The largest side of a mask: 8192 px is the texture limit of most phones.
const MAX_SIDE: u32 = 8192;

/// The solid's cutout as a PNG, `None` when it has none. An error drops the
/// cutout (the part is written solid) and names why.
pub fn cutout_png(solid: &view::Solid, vertices: usize) -> Result<Option<SceneImage>, String> {
    let Some(cutout) = &solid.cutout else {
        return Ok(None);
    };
    let uvs = solid.mesh.as_ref().map_or(0, |m| m.uvs.len());
    if uvs != vertices {
        return Err(format!("{uvs} uvs for {vertices} vertices"));
    }
    let (w, h) = (cutout.width, cutout.height);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return Err(format!("mask {w} × {h} is not 1..{MAX_SIDE} px a side"));
    }
    let mask = unbase64(&cutout.mask)?;
    if mask.len() != (w as usize) * (h as usize) {
        return Err(format!("mask has {} bytes for {w} × {h} px", mask.len()));
    }
    Ok(Some(SceneImage {
        mime: "image/png",
        data: grey_alpha_png(w, h, &mask),
    }))
}

/// White with alpha 0 where the mask byte is 0, else 255. Rows top first, as
/// PNG stores them; the mask's row 0 is v = 0, the image's bottom in glTF's
/// convention of v down from the top, so the rows are written as they come.
fn grey_alpha_png(w: u32, h: u32, mask: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w as usize * 2 + 1) * h as usize);
    for row in mask.chunks(w as usize) {
        raw.push(0);
        for &m in row {
            raw.extend_from_slice(&[255, if m == 0 { 0 } else { 255 }]);
        }
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 4, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(
        &mut out,
        b"IDAT",
        &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 9),
    );
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}
