//! Pictures we draw ourselves: sample clips, text, stickers, and colour adjustment.
//! The same pixels are used by the preview and by the export, so both look alike.
use crate::cutline::model::{Adjust, StickerShape, TextStyle};
use ab_glyph::{Font, FontArc, PxScale, ScaleFont};
use std::sync::OnceLock;

pub struct Rgba {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Rgba {
    pub fn new(w: usize, h: usize) -> Rgba {
        Rgba { w, h, px: vec![0; w * h * 4] }
    }
    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        image::save_buffer(path, &self.px, self.w as u32, self.h as u32, image::ColorType::Rgba8)
            .map_err(|e| e.to_string())
    }
}

/// Gegnsæi maska fyrir mynd sem er `w` × `h` dílar: 255 = sést, 0 = hverfur.
/// `feather_px` = mjúk brún í dílum þessarar myndar; `flip_x` speglar maskann (fyrir
/// mynd sem er spegluð við teikningu). None ef maskinn er ekki lokaður.
pub fn mask_alpha(mask: &crate::cutline::model::Mask, w: usize, h: usize, feather_px: f32, flip_x: bool) -> Option<Vec<u8>> {
    if !mask.active() || w == 0 || h == 0 {
        return None;
    }
    let pts: Vec<(f32, f32)> = mask
        .flatten(32)
        .into_iter()
        .map(|p| {
            let x = if flip_x { 1.0 - p[0] } else { p[0] };
            (x * w as f32, p[1] * h as f32)
        })
        .collect();
    const SS: usize = 5;
    let mut cov = vec![0.0f32; w * h];
    let n = pts.len();
    let mut xs: Vec<(f32, i32)> = Vec::with_capacity(16);
    for row in 0..h {
        for k in 0..SS {
            let y = row as f32 + (k as f32 + 0.5) / SS as f32;
            xs.clear();
            for i in 0..n {
                let (x0, y0) = pts[i];
                let (x1, y1) = pts[(i + 1) % n];
                if (y0 <= y && y1 > y) || (y1 <= y && y0 > y) {
                    let t = (y - y0) / (y1 - y0);
                    xs.push((x0 + t * (x1 - x0), if y1 > y0 { 1 } else { -1 }));
                }
            }
            if xs.len() < 2 {
                continue;
            }
            xs.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut wind = 0;
            let line = &mut cov[row * w..(row + 1) * w];
            for j in 0..xs.len() - 1 {
                wind += xs[j].1;
                if wind == 0 {
                    continue;
                }
                let xa = xs[j].0.clamp(0.0, w as f32);
                let xb = xs[j + 1].0.clamp(0.0, w as f32);
                if xb <= xa {
                    continue;
                }
                let add = 1.0 / SS as f32;
                let (i0, i1) = (xa.floor() as usize, xb.floor() as usize);
                if i0 == i1 {
                    if i0 < w {
                        line[i0] += (xb - xa) * add;
                    }
                } else {
                    line[i0] += (i0 as f32 + 1.0 - xa) * add;
                    for v in &mut line[i0 + 1..i1.min(w)] {
                        *v += add;
                    }
                    if i1 < w {
                        line[i1] += (xb - i1 as f32) * add;
                    }
                }
            }
        }
    }
    // mjúk brún: þrisvar kassaþoka í hvora átt (nálgun við Gauss)
    let r = (feather_px / 3.0).round() as usize;
    if r > 0 {
        let mut tmp = vec![0.0f32; w * h];
        for _ in 0..3 {
            box_blur_rows(&cov, &mut tmp, w, h, r);
            box_blur_cols(&tmp, &mut cov, w, h, r);
        }
    }
    Some(
        cov.into_iter()
            .map(|c| {
                let a = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
                if mask.invert { 255 - a } else { a }
            })
            .collect(),
    )
}

fn box_blur_rows(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let norm = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        let s = &src[y * w..(y + 1) * w];
        let d = &mut dst[y * w..(y + 1) * w];
        let at = |i: isize| s[i.clamp(0, w as isize - 1) as usize];
        let mut sum: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for x in 0..w {
            d[x] = sum * norm;
            sum += at(x as isize + r as isize + 1) - at(x as isize - r as isize);
        }
    }
}

fn box_blur_cols(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let norm = 1.0 / (2 * r + 1) as f32;
    for x in 0..w {
        let at = |i: isize| src[i.clamp(0, h as isize - 1) as usize * w + x];
        let mut sum: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for y in 0..h {
            dst[y * w + x] = sum * norm;
            sum += at(y as isize + r as isize + 1) - at(y as isize - r as isize);
        }
    }
}

/// Margfaldar gegnsæi myndarinnar með maskanum.
pub fn apply_mask(img: &mut Rgba, alpha: &[u8]) {
    for (px, a) in img.px.chunks_exact_mut(4).zip(alpha) {
        px[3] = ((px[3] as u16 * *a as u16 + 127) / 255) as u8;
    }
}

/// Built-in sample pictures (original gradients), index 0..3.
pub const SAMPLE_NAMES: [&str; 4] = ["Sunset.png", "Ocean.png", "Forest.png", "Night city.png"];

pub fn sample_picture(idx: u8, w: usize, h: usize) -> Rgba {
    let mut img = Rgba::new(w, h);
    let (top, bottom, sun): ([f32; 3], [f32; 3], [f32; 3]) = match idx % 4 {
        0 => ([0.98, 0.55, 0.30], [0.35, 0.12, 0.40], [1.0, 0.9, 0.6]),
        1 => ([0.30, 0.75, 0.95], [0.02, 0.18, 0.40], [0.9, 1.0, 1.0]),
        2 => ([0.70, 0.88, 0.60], [0.06, 0.28, 0.14], [1.0, 1.0, 0.8]),
        _ => ([0.10, 0.08, 0.25], [0.02, 0.02, 0.06], [0.95, 0.85, 1.0]),
    };
    for y in 0..h {
        let fy = y as f32 / h as f32;
        for x in 0..w {
            let fx = x as f32 / w as f32;
            let mut c = [0.0f32; 3];
            for k in 0..3 {
                c[k] = top[k] * (1.0 - fy) + bottom[k] * fy;
            }
            // a soft round light
            let (cx, cy) = (0.68, 0.42);
            let d = ((fx - cx) * (w as f32 / h as f32)).hypot(fy - cy);
            let glow = (1.0 - d / 0.16).clamp(0.0, 1.0).powf(1.5);
            for k in 0..3 {
                c[k] = c[k] * (1.0 - glow) + sun[k] * glow;
            }
            // hills / waves / skyline at the bottom
            let ridge = match idx % 4 {
                0 => 0.78 + 0.05 * (fx * 7.0).sin() + 0.03 * (fx * 17.0).cos(),
                1 => 0.72 + 0.02 * (fx * 25.0).sin(),
                2 => 0.66 + 0.08 * (fx * 4.0).sin().abs() + 0.02 * (fx * 31.0).sin(),
                _ => 0.62 + 0.18 * (((fx * 14.0).floor() * 7.3).sin() * 0.5 + 0.5),
            };
            if fy > ridge {
                let shade = match idx % 4 {
                    0 => [0.18, 0.06, 0.16],
                    1 => [0.02, 0.25, 0.45],
                    2 => [0.04, 0.18, 0.08],
                    _ => {
                        let win = ((x / 5) % 3 == 0 && (y / 7) % 2 == 0 && fy > ridge + 0.02) as u8 as f32;
                        [0.05 + win * 0.8, 0.05 + win * 0.7, 0.10 + win * 0.3]
                    }
                };
                c = shade;
            }
            let i = (y * w + x) * 4;
            img.px[i] = (c[0] * 255.0) as u8;
            img.px[i + 1] = (c[1] * 255.0) as u8;
            img.px[i + 2] = (c[2] * 255.0) as u8;
            img.px[i + 3] = 255;
        }
    }
    img
}

/// Apply brightness / contrast / saturation / temperature in place.
pub fn apply_adjust(img: &mut Rgba, a: &Adjust) {
    if a.is_neutral() {
        return;
    }
    let f = a.factors();
    for p in img.px.chunks_exact_mut(4) {
        let mut c = [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0];
        for v in c.iter_mut() {
            *v = (*v - 0.5) * f.contrast + 0.5 + f.brightness;
        }
        let l = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        for v in c.iter_mut() {
            *v = l + (*v - l) * f.saturation;
        }
        c[0] *= 1.0 + f.warm;
        c[2] *= 1.0 - f.warm;
        for k in 0..3 {
            p[k] = (c[k].clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
}

/// Fonts offered for text: (name, regular files, bold files). The first file found is used
/// (Windows names first, then macOS / Linux names).
pub const FONTS: [(&str, &[&str], &[&str]); 11] = [
    ("Default", &["segoeui.ttf", "arial.ttf", "Arial.ttf", "DejaVuSans.ttf"], &["segoeuib.ttf", "arialbd.ttf", "Arial Bold.ttf", "DejaVuSans-Bold.ttf"]),
    ("Arial", &["arial.ttf", "Arial.ttf"], &["arialbd.ttf", "Arial Bold.ttf"]),
    ("Verdana", &["verdana.ttf", "Verdana.ttf"], &["verdanab.ttf", "Verdana Bold.ttf"]),
    ("Tahoma", &["tahoma.ttf", "Tahoma.ttf"], &["tahomabd.ttf", "Tahoma Bold.ttf"]),
    ("Trebuchet MS", &["trebuc.ttf", "Trebuchet MS.ttf"], &["trebucbd.ttf", "Trebuchet MS Bold.ttf"]),
    ("Georgia", &["georgia.ttf", "Georgia.ttf"], &["georgiab.ttf", "Georgia Bold.ttf"]),
    ("Times New Roman", &["times.ttf", "Times New Roman.ttf"], &["timesbd.ttf", "Times New Roman Bold.ttf"]),
    ("Courier New", &["cour.ttf", "Courier New.ttf"], &["courbd.ttf", "Courier New Bold.ttf"]),
    ("Impact", &["impact.ttf", "Impact.ttf"], &["impact.ttf", "Impact.ttf"]),
    ("Comic Sans MS", &["comic.ttf", "Comic Sans MS.ttf"], &["comicbd.ttf", "Comic Sans MS Bold.ttf"]),
    ("Calibri", &["calibri.ttf"], &["calibrib.ttf"]),
];

fn font_dirs() -> Vec<std::path::PathBuf> {
    let mut v = vec![];
    if let Ok(w) = std::env::var("WINDIR") {
        v.push(std::path::PathBuf::from(w).join("Fonts"));
    }
    if let Ok(l) = std::env::var("LOCALAPPDATA") {
        v.push(std::path::PathBuf::from(l).join("Microsoft").join("Windows").join("Fonts"));
    }
    for d in ["/System/Library/Fonts/Supplemental", "/Library/Fonts", "/System/Library/Fonts", "/usr/share/fonts/truetype/dejavu", "/usr/share/fonts/truetype/msttcorefonts"] {
        v.push(d.into());
    }
    if let Ok(h) = std::env::var("HOME") {
        v.push(std::path::PathBuf::from(h).join("Library").join("Fonts"));
    }
    v
}

fn find_font_file(names: &[&str]) -> Option<std::path::PathBuf> {
    let dirs = font_dirs();
    names.iter().flat_map(|n| dirs.iter().map(move |d| d.join(n))).find(|p| p.is_file())
}

/// Font names from `FONTS` that are on this computer.
pub fn available_fonts() -> Vec<&'static str> {
    static LIST: OnceLock<Vec<&'static str>> = OnceLock::new();
    LIST.get_or_init(|| FONTS.iter().filter(|(_, r, _)| find_font_file(r).is_some()).map(|(n, _, _)| *n).collect()).clone()
}

/// What to show for a style's font in a list.
pub fn font_label(font: &str) -> String {
    if font.is_empty() {
        "Default".into()
    } else if FONTS.iter().any(|(n, _, _)| *n == font) {
        font.into()
    } else {
        std::path::Path::new(font).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| font.into())
    }
}

/// The font for a style: a name from `FONTS`, a font file, or the default.
fn font(name: &str, bold: bool) -> Option<FontArc> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    static CACHE: OnceLock<Mutex<HashMap<(String, bool), Option<FontArc>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (name.to_string(), bold);
    if let Some(f) = cache.lock().unwrap().get(&key) {
        return f.clone();
    }
    let load = |p: &std::path::Path| std::fs::read(p).ok().and_then(|b| FontArc::try_from_vec(b).ok());
    let entry = FONTS.iter().find(|(n, _, _)| *n == name);
    let mut f = match entry {
        Some((_, r, b)) => find_font_file(if bold { b } else { r }).or_else(|| find_font_file(r)).and_then(|p| load(&p)),
        None if !name.is_empty() => load(std::path::Path::new(name)),
        None => None,
    };
    if f.is_none() {
        let (_, r, b) = FONTS[0];
        f = find_font_file(if bold { b } else { r }).and_then(|p| load(&p));
    }
    cache.lock().unwrap().insert(key, f.clone());
    f
}

/// Share of the picture's width that text may use (the rest is a safe margin at the sides).
pub const TEXT_SAFE_WIDTH: f32 = 0.9;

/// How wide (in px of a picture drawn by `text_picture`) text may be so that, placed with `tf`
/// on a canvas `canvas_w` px wide, it stays inside the frame.
pub fn text_max_width(canvas_w: f32, tf: &crate::cutline::model::Transform) -> f32 {
    let room = (TEXT_SAFE_WIDTH - 2.0 * tf.x.abs()).max(0.3);
    canvas_w * room / (tf.scale * tf.sx).max(0.05)
}

/// Break `text` into lines no wider than `max_w` (words move to the next line; a word that is
/// too long on its own is split). Line breaks the person typed are kept.
pub fn wrap_lines(text: &str, max_w: f32, width_of: impl Fn(&str) -> f32) -> Vec<String> {
    let mut out = vec![];
    for para in text.lines() {
        let mut line = String::new();
        for word in para.split_whitespace() {
            let cand = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if width_of(&cand) <= max_w || line.is_empty() && width_of(word) <= max_w {
                line = cand;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            if width_of(word) <= max_w {
                line = word.to_string();
            } else {
                // a single word wider than the frame: split it
                for ch in word.chars() {
                    let c = format!("{line}{ch}");
                    if width_of(&c) > max_w && !line.is_empty() {
                        out.push(std::mem::take(&mut line));
                        line.push(ch);
                    } else {
                        line = c;
                    }
                }
            }
        }
        out.push(line);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// Text as a picture, for a canvas `canvas_h` pixels high, wrapped so no line is wider than
/// `max_w` pixels (pass `f32::INFINITY` for no limit).
pub fn text_picture(style: &TextStyle, canvas_h: f32, max_w: f32) -> Rgba {
    let px = (style.size as f32 * canvas_h / 270.0).max(4.0);
    let Some(font) = font(&style.font, style.bold) else { return Rgba::new(1, 1) };
    let font = &font;
    let sf = font.as_scaled(PxScale::from(px));
    let line_h = sf.height() + sf.line_gap();
    let pad = (px * 0.15).ceil() as usize + if style.outline { (px * 0.08).ceil() as usize } else { 0 };
    let measure = |l: &str| -> f32 {
        let mut w = 0.0;
        let mut prev = None;
        for ch in l.chars() {
            let g = sf.glyph_id(ch);
            if let Some(p) = prev {
                w += sf.kern(p, g);
            }
            w += sf.h_advance(g);
            prev = Some(g);
        }
        w
    };
    let text_room = (max_w - pad as f32 * 2.0).max(px * 2.0);
    let text = if style.uppercase { style.text.to_uppercase() } else { style.text.clone() };
    let owned: Vec<String> = if text.trim().is_empty() { vec![" ".into()] } else { wrap_lines(&text, text_room, measure) };
    let lines: Vec<&str> = owned.iter().map(|s| s.as_str()).collect();
    let widths: Vec<f32> = lines.iter().map(|l| measure(l)).collect();
    let maxw = widths.iter().cloned().fold(1.0, f32::max);
    let w = maxw.ceil() as usize + pad * 2;
    let h = (line_h * lines.len() as f32).ceil() as usize + pad * 2;
    // Orð fyrir orð: kassinn undir orðinu sem er sagt (x0, y0, x1, y1).
    let mut hl_box: Option<(f32, f32, f32, f32)> = None;
    if let (true, Some(target)) = (style.highlight, style.render_word) {
        let mut n = 0usize;
        'lines: for (li, l) in lines.iter().enumerate() {
            let left = pad as f32 + (maxw - widths[li]) / 2.0;
            let top = pad as f32 + li as f32 * line_h;
            let mut from = 0usize;
            for word in l.split_whitespace() {
                let at = l[from..].find(word).map(|i| i + from).unwrap_or(from);
                from = at + word.len();
                if n == target {
                    let x0 = left + measure(&l[..at]);
                    let x1 = x0 + measure(word);
                    let padx = px * 0.12;
                    hl_box = Some((x0 - padx, top + line_h * 0.04, x1 + padx, top + line_h * 0.96));
                    break 'lines;
                }
                n += 1;
            }
        }
    }
    let mut cov = vec![0f32; w * h];
    for (li, l) in lines.iter().enumerate() {
        let mut x = pad as f32 + (maxw - widths[li]) / 2.0;
        let base = pad as f32 + sf.ascent() + li as f32 * line_h;
        let mut prev = None;
        for ch in l.chars() {
            let gid = sf.glyph_id(ch);
            if let Some(p) = prev {
                x += sf.kern(p, gid);
            }
            let g = gid.with_scale_and_position(PxScale::from(px), ab_glyph::point(x, base));
            x += sf.h_advance(gid);
            prev = Some(gid);
            if let Some(o) = font.outline_glyph(g) {
                let b = o.px_bounds();
                o.draw(|gx, gy, c| {
                    let xx = gx as i32 + b.min.x as i32;
                    let yy = gy as i32 + b.min.y as i32;
                    if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h {
                        let i = yy as usize * w + xx as usize;
                        cov[i] = (cov[i] + c).min(1.0);
                    }
                });
            }
        }
    }
    let mut img = Rgba::new(w, h);
    let col = style.color;
    let stroke = if style.outline { (px * 0.07).max(1.0) as i32 } else { 0 };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let a = cov[i];
            let mut out = [col[0] as f32, col[1] as f32, col[2] as f32, a * col[3] as f32];
            if stroke > 0 && a < 1.0 {
                // black outline: max coverage nearby
                let mut m = 0.0f32;
                for dy in -stroke..=stroke {
                    for dx in -stroke..=stroke {
                        let (xx, yy) = (x as i32 + dx, y as i32 + dy);
                        if xx >= 0 && yy >= 0 && (xx as usize) < w && (yy as usize) < h && dx * dx + dy * dy <= stroke * stroke {
                            m = m.max(cov[yy as usize * w + xx as usize]);
                        }
                    }
                }
                let oa = m * 255.0;
                let ta = a * col[3] as f32;
                let total = ta + oa * (1.0 - a);
                if total > 0.0 {
                    for k in 0..3 {
                        out[k] = (col[k] as f32 * ta) / total;
                    }
                }
                out[3] = total;
            }
            if let Some((x0, y0, x1, y1)) = hl_box {
                // rúnnaður kassi undir orðinu, með ljósari brún (eins og í Reels/TikTok)
                let r = (y1 - y0) * 0.22;
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let qx = (cx - (x0 + x1) / 2.0).abs() - ((x1 - x0) / 2.0 - r);
                let qy = (cy - (y0 + y1) / 2.0).abs() - ((y1 - y0) / 2.0 - r);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r;
                let ha = (0.5 - outside).clamp(0.0, 1.0);
                if ha > 0.0 {
                    let edge = (px * 0.05).max(1.0);
                    let rim = (outside + edge).clamp(0.0, 1.0); // 1 á brúninni, 0 inni í kassanum
                    let hc = style.highlight_color;
                    let mut hcol = [hc[0] as f32, hc[1] as f32, hc[2] as f32];
                    for v in hcol.iter_mut() {
                        *v += (255.0 - *v) * 0.55 * rim;
                    }
                    let ta = out[3] / 255.0;
                    let ba = ha * (hc[3] as f32 / 255.0) * (1.0 - ta);
                    let a = ta + ba;
                    for k in 0..3 {
                        out[k] = if a > 0.0 { (out[k] * ta + hcol[k] * ba) / a } else { 0.0 };
                    }
                    out[3] = a * 255.0;
                }
            }
            if style.background {
                // text over a 60% black box
                let ta = out[3] / 255.0;
                let ba = 0.6 * (1.0 - ta);
                let a = ta + ba;
                for k in 0..3 {
                    out[k] = if a > 0.0 { out[k] * ta / a } else { 0.0 };
                }
                out[3] = a * 255.0;
            }
            let p = i * 4;
            img.px[p] = out[0] as u8;
            img.px[p + 1] = out[1] as u8;
            img.px[p + 2] = out[2] as u8;
            img.px[p + 3] = out[3].min(255.0) as u8;
        }
    }
    img
}

fn shape_points(shape: StickerShape) -> Vec<(f32, f32)> {
    use std::f32::consts::PI;
    let star = |n: usize, inner: f32| -> Vec<(f32, f32)> {
        (0..n * 2)
            .map(|i| {
                let a = -PI / 2.0 + i as f32 * PI / n as f32;
                let r = if i % 2 == 0 { 1.0 } else { inner };
                (r * a.cos(), r * a.sin())
            })
            .collect()
    };
    match shape {
        StickerShape::Heart => (0..96)
            .map(|i| {
                let t = i as f32 / 96.0 * 2.0 * PI;
                let x = 16.0 * t.sin().powi(3);
                let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
                (x / 17.0, -y / 17.0 + 0.1)
            })
            .collect(),
        StickerShape::Star => star(5, 0.45),
        StickerShape::Circle => (0..72).map(|i| {
            let a = i as f32 / 72.0 * 2.0 * PI;
            (a.cos() * 0.9, a.sin() * 0.9)
        }).collect(),
        StickerShape::Arrow => vec![(-0.9, -0.25), (0.2, -0.25), (0.2, -0.6), (0.95, 0.0), (0.2, 0.6), (0.2, 0.25), (-0.9, 0.25)],
        StickerShape::Sparkle => star(4, 0.25),
        StickerShape::Burst => star(12, 0.7),
    }
}

/// A sticker as a picture `size` pixels square.
pub fn sticker_picture(shape: StickerShape, color: [u8; 4], size: usize) -> Rgba {
    let size = size.max(8);
    let pts: Vec<(f32, f32)> = shape_points(shape)
        .into_iter()
        .map(|(x, y)| ((x * 0.46 + 0.5) * size as f32, (y * 0.46 + 0.5) * size as f32))
        .collect();
    let inside = |px: f32, py: f32| -> bool {
        let mut c = false;
        let n = pts.len();
        let mut j = n - 1;
        for i in 0..n {
            let (xi, yi) = pts[i];
            let (xj, yj) = pts[j];
            if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                c = !c;
            }
            j = i;
        }
        c
    };
    let mut img = Rgba::new(size, size);
    let subs = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)];
    for y in 0..size {
        for x in 0..size {
            let n = subs.iter().filter(|(sx, sy)| inside(x as f32 + sx, y as f32 + sy)).count();
            if n > 0 {
                let i = (y * size + x) * 4;
                // light shading towards the bottom
                let shade = 1.0 - 0.25 * (y as f32 / size as f32);
                img.px[i] = (color[0] as f32 * shade) as u8;
                img.px[i + 1] = (color[1] as f32 * shade) as u8;
                img.px[i + 2] = (color[2] as f32 * shade) as u8;
                img.px[i + 3] = (color[3] as f32 * n as f32 / 4.0) as u8;
            }
        }
    }
    img
}

#[cfg(test)]
mod mask_tests {
    use super::mask_alpha;
    use crate::cutline::model::{Mask, MaskPoint};

    #[test]
    fn rectangle_mask_inside_and_outside() {
        let m = Mask::rectangle();
        let a = mask_alpha(&m, 100, 50, 0.0, false).unwrap();
        assert_eq!(a[25 * 100 + 50], 255, "middle is shown");
        assert_eq!(a[0], 0, "corner is hidden");
        assert_eq!(a[25 * 100 + 5], 0, "left edge is hidden");
    }

    #[test]
    fn split_mask_shows_one_side() {
        let m = Mask::split();
        let a = mask_alpha(&m, 100, 40, 0.0, false).unwrap();
        // lína fyrir miðju: vinstri helmingur hverfur, hægri sést
        assert_eq!(a[20 * 100 + 10], 0);
        assert_eq!(a[20 * 100 + 90], 255);
        let mut moved = Mask::split();
        moved.split.as_mut().unwrap().pos = [0.8, 0.5];
        moved.invert = true;
        moved.sync_split();
        let b = mask_alpha(&moved, 100, 40, 0.0, false).unwrap();
        assert_eq!(b[20 * 100 + 70], 255, "swapped: left of the line shows");
        assert_eq!(b[20 * 100 + 95], 0);
        // lárétt lína: neðri hlutinn sést (90°)
        let mut level = Mask::split();
        level.split.as_mut().unwrap().angle = 90.0;
        level.sync_split();
        let c = mask_alpha(&level, 40, 100, 0.0, false).unwrap();
        assert_ne!(c[10 * 40 + 20], c[90 * 40 + 20]);
    }

    #[test]
    fn open_mask_does_nothing() {
        let m = Mask { points: vec![MaskPoint::corner(0.1, 0.1), MaskPoint::corner(0.9, 0.1), MaskPoint::corner(0.5, 0.9)], closed: false, ..Default::default() };
        assert!(mask_alpha(&m, 10, 10, 0.0, false).is_none());
    }

    #[test]
    fn feather_softens_the_edge() {
        let m = Mask::rectangle();
        let hard = mask_alpha(&m, 200, 200, 0.0, false).unwrap();
        let soft = mask_alpha(&m, 200, 200, 30.0, false).unwrap();
        // just inside the edge (x = 32, edge at 30): hard is full, soft is part way
        let i = 100 * 200 + 32;
        assert_eq!(hard[i], 255);
        assert!(soft[i] > 40 && soft[i] < 230, "soft edge value {}", soft[i]);
        // far inside both are full
        assert_eq!(soft[100 * 200 + 100], 255);
    }

    #[test]
    fn ellipse_curve_and_invert() {
        let m = Mask { invert: true, ..Mask::ellipse() };
        let a = mask_alpha(&m, 100, 100, 0.0, false).unwrap();
        assert_eq!(a[50 * 100 + 50], 0, "inverted: middle hidden");
        // (0.2, 0.2) is inside the square box but outside the circle of radius 0.35
        assert_eq!(a[20 * 100 + 20], 255, "inverted: outside the curve shown");
    }

    #[test]
    fn flip_mirrors_the_mask() {
        let m = Mask { points: vec![MaskPoint::corner(0.0, 0.0), MaskPoint::corner(0.3, 0.0), MaskPoint::corner(0.3, 1.0), MaskPoint::corner(0.0, 1.0)], closed: true, ..Default::default() };
        let a = mask_alpha(&m, 100, 10, 0.0, false).unwrap();
        let b = mask_alpha(&m, 100, 10, 0.0, true).unwrap();
        assert_eq!(a[5 * 100 + 10], 255);
        assert_eq!(b[5 * 100 + 10], 0);
        assert_eq!(b[5 * 100 + 90], 255);
    }
}
