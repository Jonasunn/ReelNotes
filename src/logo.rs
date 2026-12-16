//! Lógó ReelNotes (Themes/Reelnotes icon.svg): dökkgrænn ávalur ferhyrningur (#003018) með
//! hvítum spilunarþríhyrningi og hvítu skáhöllu striki. Teiknað hér í hvaða stærð sem er
//! (gluggatákn, .ico-skráin, Mac-táknið), svo það sé alltaf skarpt.
//! Notað líka af examples/make_icon.rs (með `#[path]`), svo hér má bara nota std og eframe.

/// Græni liturinn í lógóinu.
pub const LOGO_GREEN: [u8; 3] = [0x00, 0x30, 0x18];

// Hnit úr SVG-skránni (viewBox 499.85 × 382.66).
const VW: f32 = 499.85;
const VH: f32 = 382.66;
const RADIUS: f32 = 56.55;
const TRI: [(f32, f32); 3] = [(355.06, 172.21), (144.79, 50.81), (144.79, 293.61)];
// Strikið: ferhyrningur með hálfhring neðst, snúið um -29,94° og hliðrað (-102,8, 176,04).
const PILL_X: (f32, f32) = (248.17, 307.37);
const PILL_TOP: f32 = 225.27;
const PILL_BOTTOM: f32 = 305.63; // þar byrjar hálfhringurinn
const PILL_R: f32 = 29.6;
const PILL_ROT_DEG: f32 = -29.94;
const PILL_T: (f32, f32) = (-102.8, 176.04);

fn in_rrect(x: f32, y: f32) -> bool {
    if !(0.0..=VW).contains(&x) || !(0.0..=VH).contains(&y) {
        return false;
    }
    let cx = x.clamp(RADIUS, VW - RADIUS);
    let cy = y.clamp(RADIUS, VH - RADIUS);
    (x - cx).powi(2) + (y - cy).powi(2) <= RADIUS * RADIUS
}

fn in_tri(x: f32, y: f32) -> bool {
    let s = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
    let (d1, d2, d3) = (s(TRI[0], TRI[1]), s(TRI[1], TRI[2]), s(TRI[2], TRI[0]));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(neg && pos)
}

fn in_pill(x: f32, y: f32) -> bool {
    // til baka í hnit striksins sjálfs: l = R(-a)·(v - T)
    let a = -PILL_ROT_DEG.to_radians();
    let (dx, dy) = (x - PILL_T.0, y - PILL_T.1);
    let lx = dx * a.cos() - dy * a.sin();
    let ly = dx * a.sin() + dy * a.cos();
    if lx < PILL_X.0 || lx > PILL_X.1 || ly < PILL_TOP {
        return false;
    }
    if ly <= PILL_BOTTOM {
        return true;
    }
    let cx = (PILL_X.0 + PILL_X.1) / 2.0;
    (lx - cx).powi(2) + (ly - PILL_BOTTOM).powi(2) <= PILL_R * PILL_R
}

/// Lógóið sem RGBA-mynd, `size` × `size` dílar: lógóið fyrir miðju með `margin` (hlutfall
/// af breiddinni, t.d. 0.1 fyrir Mac-tákn) gegnsætt í kring.
pub fn render(size: u32, margin: f32) -> Vec<u8> {
    let s = size as f32;
    let inner = s * (1.0 - 2.0 * margin);
    let scale = inner / VW;
    let ox = s * margin;
    let oy = (s - VH * scale) / 2.0;
    let ss = 4usize;
    let mut out = vec![0u8; (size * size * 4) as usize];
    for py in 0..size {
        for px in 0..size {
            let (mut bg, mut white) = (0u32, 0u32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let x = (px as f32 + (sx as f32 + 0.5) / ss as f32 - ox) / scale;
                    let y = (py as f32 + (sy as f32 + 0.5) / ss as f32 - oy) / scale;
                    if in_rrect(x, y) {
                        bg += 1;
                        if in_tri(x, y) || in_pill(x, y) {
                            white += 1;
                        }
                    }
                }
            }
            if bg == 0 {
                continue;
            }
            let n = (ss * ss) as f32;
            let a = bg as f32 / n;
            let t = white as f32 / bg as f32;
            let i = ((py * size + px) * 4) as usize;
            for c in 0..3 {
                out[i + c] = (LOGO_GREEN[c] as f32 * (1.0 - t) + 255.0 * t).round() as u8;
            }
            out[i + 3] = (a * 255.0).round() as u8;
        }
    }
    out
}

/// Gluggatákn (titilstika, verkstika).
pub fn icon_data() -> eframe::egui::IconData {
    let size = 128;
    eframe::egui::IconData { rgba: render(size, 0.02), width: size, height: size }
}

/// Lítið lógó teiknað í egui (efst til vinstri í glugganum).
#[allow(dead_code)]
pub fn paint(p: &eframe::egui::Painter, rect: eframe::egui::Rect) {
    use eframe::egui::{pos2, Color32, CornerRadius, Rect, Shape, Stroke};
    let scale = (rect.width() / VW).min(rect.height() / VH);
    let o = rect.center() - eframe::egui::vec2(VW * scale / 2.0, VH * scale / 2.0);
    let at = |x: f32, y: f32| pos2(o.x + x * scale, o.y + y * scale);
    p.rect_filled(Rect::from_min_max(at(0.0, 0.0), at(VW, VH)), CornerRadius::same((RADIUS * scale).round().clamp(0.0, 255.0) as u8), Color32::from_rgb(LOGO_GREEN[0], LOGO_GREEN[1], LOGO_GREEN[2]));
    p.add(Shape::convex_polygon(TRI.iter().map(|(x, y)| at(*x, *y)).collect(), Color32::WHITE, Stroke::NONE));
    // strikið: hringur neðst og þykk lína upp að efri brún
    let a = PILL_ROT_DEG.to_radians();
    let tr = |lx: f32, ly: f32| at(PILL_T.0 + lx * a.cos() - ly * a.sin(), PILL_T.1 + lx * a.sin() + ly * a.cos());
    let cx = (PILL_X.0 + PILL_X.1) / 2.0;
    let w = (PILL_X.1 - PILL_X.0) * scale;
    p.line_segment([tr(cx, PILL_TOP), tr(cx, PILL_BOTTOM)], Stroke::new(w, Color32::WHITE));
    p.circle_filled(tr(cx, PILL_BOTTOM), PILL_R * scale, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    #[test]
    fn logo_has_green_and_white() {
        let img = super::render(64, 0.0);
        let px = |x: u32, y: u32| {
            let i = ((y * 64 + x) * 4) as usize;
            [img[i], img[i + 1], img[i + 2], img[i + 3]]
        };
        // horn utan við ávala ferhyrninginn: gegnsætt
        assert_eq!(px(0, 0)[3], 0);
        // vinstra megin fyrir miðju: grænt
        assert_eq!(px(4, 32), [0x00, 0x30, 0x18, 255]);
        // inni í þríhyrningnum: hvítt
        assert_eq!(px(26, 24), [255, 255, 255, 255]);
    }
}
