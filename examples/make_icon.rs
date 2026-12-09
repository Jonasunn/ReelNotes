//! Teiknar tákn Rýnis (dökkur ferningur með bláum spilunarþríhyrningi) í hvaða stærð sem er.
//! Notað af packaging/build-mac.sh:  cargo run --release --example make_icon -- <stærð> <skrá.png>

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let size: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let out = args.get(2).cloned().unwrap_or_else(|| "icon.png".into());
    let s = size as f32;
    // macOS-tákn: myndflöturinn er ~80 % af striganum með mjúkum hornum.
    let margin = s * 0.098;
    let side = s - 2.0 * margin;
    let radius = side * 0.225;
    let bg = [32.0f32, 33.0, 37.0];
    let blue = [61.0f32, 167.0, 235.0];
    // Þríhyrningur (hlutföll úr Windows-tákninu: 92,64 → 200,128 → 92,192 af 256).
    let tri = [(0.36f32, 0.25f32), (0.78, 0.5), (0.36, 0.75)];
    let tri: Vec<(f32, f32)> = tri.iter().map(|(x, y)| (margin + x * side, margin + y * side)).collect();
    let ss = 4; // yfirsýni fyrir mjúkar brúnir
    let mut img = image::RgbaImage::new(size, size);
    for py in 0..size {
        for px in 0..size {
            let (mut cov_bg, mut cov_tri) = (0.0f32, 0.0f32);
            for sy in 0..ss {
                for sx in 0..ss {
                    let x = px as f32 + (sx as f32 + 0.5) / ss as f32;
                    let y = py as f32 + (sy as f32 + 0.5) / ss as f32;
                    if in_rrect(x, y, margin, side, radius) {
                        cov_bg += 1.0;
                        if in_tri(x, y, &tri) {
                            cov_tri += 1.0;
                        }
                    }
                }
            }
            let n = (ss * ss) as f32;
            let a = cov_bg / n;
            if a <= 0.0 {
                continue;
            }
            let t = cov_tri / cov_bg.max(1.0);
            let c: Vec<u8> = (0..3).map(|i| (bg[i] * (1.0 - t) + blue[i] * t).round() as u8).collect();
            img.put_pixel(px, py, image::Rgba([c[0], c[1], c[2], (a * 255.0).round() as u8]));
        }
    }
    img.save(&out).expect("gat ekki vistað táknið");
}

fn in_rrect(x: f32, y: f32, m: f32, side: f32, r: f32) -> bool {
    let (x0, y0, x1, y1) = (m, m, m + side, m + side);
    if x < x0 || y < y0 || x > x1 || y > y1 {
        return false;
    }
    let cx = x.clamp(x0 + r, x1 - r);
    let cy = y.clamp(y0 + r, y1 - r);
    (x - cx).powi(2) + (y - cy).powi(2) <= r * r
}

fn in_tri(x: f32, y: f32, t: &[(f32, f32)]) -> bool {
    let sign = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
    let d1 = sign(t[0], t[1]);
    let d2 = sign(t[1], t[2]);
    let d3 = sign(t[2], t[0]);
    !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
}
