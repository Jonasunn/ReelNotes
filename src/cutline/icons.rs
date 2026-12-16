//! Simple line icons drawn with the painter (original drawings).
use eframe::egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::PI;

fn arc(c: Pos2, r: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n).map(|i| {
        let a = a0 + (a1 - a0) * i as f32 / n as f32;
        c + vec2(a.cos() * r, a.sin() * r)
    }).collect()
}

fn arrow_head(p: &Painter, tip: Pos2, dir: eframe::egui::Vec2, s: f32, col: Color32) {
    let d = dir.normalized();
    let n = vec2(-d.y, d.x);
    p.add(Shape::convex_polygon(vec![tip, tip - d * s + n * s * 0.6, tip - d * s - n * s * 0.6], col, Stroke::NONE));
}

pub fn draw(p: &Painter, r: Rect, name: &str, col: Color32) {
    let c = r.center();
    let s = r.width().min(r.height()) / 2.0;
    let st = Stroke::new(1.4, col);
    match name {
        "undo" | "redo" => {
            let flip = if name == "redo" { -1.0 } else { 1.0 };
            let pts: Vec<Pos2> = arc(c + vec2(0.0, 1.0), s * 0.55, PI, 2.0 * PI + 0.6, 14)
                .into_iter()
                .map(|q| pos2(c.x + (q.x - c.x) * -flip, q.y))
                .collect();
            p.add(Shape::line(pts.clone(), st));
            let tip = pts[0] + vec2(0.0, s * 0.25);
            arrow_head(p, tip, vec2(0.0, 1.0), s * 0.35, col);
        }
        "split" => {
            p.rect_stroke(Rect::from_min_max(c + vec2(-s * 0.8, -s * 0.45), c + vec2(-s * 0.15, s * 0.45)), 1.5, st, eframe::egui::StrokeKind::Inside);
            p.rect_stroke(Rect::from_min_max(c + vec2(s * 0.15, -s * 0.45), c + vec2(s * 0.8, s * 0.45)), 1.5, st, eframe::egui::StrokeKind::Inside);
            p.line_segment([c + vec2(0.0, -s * 0.85), c + vec2(0.0, s * 0.85)], st);
        }
        "delete" => {
            p.rect_stroke(Rect::from_min_max(c + vec2(-s * 0.5, -s * 0.4), c + vec2(s * 0.5, s * 0.75)), 1.5, st, eframe::egui::StrokeKind::Inside);
            p.line_segment([c + vec2(-s * 0.75, -s * 0.45), c + vec2(s * 0.75, -s * 0.45)], st);
            p.line_segment([c + vec2(-s * 0.25, -s * 0.7), c + vec2(s * 0.25, -s * 0.7)], st);
            p.line_segment([c + vec2(-s * 0.15, -s * 0.15), c + vec2(-s * 0.15, s * 0.5)], st);
            p.line_segment([c + vec2(s * 0.15, -s * 0.15), c + vec2(s * 0.15, s * 0.5)], st);
        }
        "freeze" => {
            for k in 0..3 {
                let a = k as f32 * PI / 3.0 + PI / 2.0;
                let d = vec2(a.cos(), a.sin()) * s * 0.8;
                p.line_segment([c - d, c + d], st);
            }
        }
        "reverse" => {
            p.line_segment([c + vec2(-s * 0.7, -s * 0.3), c + vec2(s * 0.5, -s * 0.3)], st);
            arrow_head(p, c + vec2(s * 0.8, -s * 0.3), vec2(1.0, 0.0), s * 0.35, col);
            p.line_segment([c + vec2(s * 0.7, s * 0.3), c + vec2(-s * 0.5, s * 0.3)], st);
            arrow_head(p, c + vec2(-s * 0.8, s * 0.3), vec2(-1.0, 0.0), s * 0.35, col);
        }
        "mirror" => {
            p.add(Shape::convex_polygon(vec![c + vec2(-s * 0.15, -s * 0.7), c + vec2(-s * 0.15, s * 0.7), c + vec2(-s * 0.85, s * 0.7)], col, Stroke::NONE));
            p.add(Shape::closed_line(vec![c + vec2(s * 0.15, -s * 0.7), c + vec2(s * 0.15, s * 0.7), c + vec2(s * 0.85, s * 0.7)], st));
        }
        "rotate" => {
            let pts = arc(c, s * 0.6, -PI * 0.4, PI * 1.3, 18);
            p.add(Shape::line(pts.clone(), st));
            arrow_head(p, pts[0] + vec2(s * 0.2, s * 0.05), vec2(1.0, 0.6), s * 0.35, col);
        }
        "magnet" => {
            let pts = arc(c + vec2(0.0, 0.0), s * 0.5, 0.0, PI, 12);
            let mut all = vec![c + vec2(s * 0.5, -s * 0.7)];
            all.extend(pts);
            all.push(c + vec2(-s * 0.5, -s * 0.7));
            p.add(Shape::line(all, Stroke::new(2.4, col)));
        }
        "snap" => {
            p.line_segment([c + vec2(0.0, -s * 0.8), c + vec2(0.0, s * 0.8)], st);
            arrow_head(p, c + vec2(-s * 0.15, 0.0), vec2(1.0, 0.0), s * 0.45, col);
            arrow_head(p, c + vec2(s * 0.15, 0.0), vec2(-1.0, 0.0), s * 0.45, col);
        }
        "zoom_in" | "zoom_out" => {
            p.circle_stroke(c + vec2(-s * 0.15, -s * 0.15), s * 0.5, st);
            p.line_segment([c + vec2(s * 0.22, s * 0.22), c + vec2(s * 0.7, s * 0.7)], st);
            p.line_segment([c + vec2(-s * 0.4, -s * 0.15), c + vec2(s * 0.1, -s * 0.15)], st);
            if name == "zoom_in" {
                p.line_segment([c + vec2(-s * 0.15, -s * 0.4), c + vec2(-s * 0.15, s * 0.1)], st);
            }
        }
        "fit" => {
            p.rect_stroke(Rect::from_center_size(c, vec2(s * 1.5, s * 1.0)), 1.5, st, eframe::egui::StrokeKind::Inside);
            p.line_segment([c + vec2(-s * 0.4, 0.0), c + vec2(s * 0.4, 0.0)], st);
        }
        "eye" | "eye_off" => {
            let mut top = arc(c + vec2(0.0, s * 0.55), s * 0.95, -PI * 0.78, -PI * 0.22, 10);
            let bot = arc(c - vec2(0.0, s * 0.55), s * 0.95, PI * 0.22, PI * 0.78, 10);
            top.extend(bot);
            p.add(Shape::closed_line(top, st));
            p.circle_filled(c, s * 0.2, col);
            if name == "eye_off" {
                p.line_segment([c + vec2(-s * 0.7, s * 0.6), c + vec2(s * 0.7, -s * 0.6)], Stroke::new(1.6, col));
            }
        }
        "sound" | "sound_off" => {
            p.add(Shape::convex_polygon(
                vec![c + vec2(-s * 0.7, -s * 0.25), c + vec2(-s * 0.35, -s * 0.25), c + vec2(0.0, -s * 0.6), c + vec2(0.0, s * 0.6), c + vec2(-s * 0.35, s * 0.25), c + vec2(-s * 0.7, s * 0.25)],
                col,
                Stroke::NONE,
            ));
            if name == "sound" {
                p.add(Shape::line(arc(c, s * 0.35, -PI * 0.3, PI * 0.3, 6), st));
                p.add(Shape::line(arc(c, s * 0.65, -PI * 0.3, PI * 0.3, 8), st));
            } else {
                p.line_segment([c + vec2(s * 0.25, -s * 0.3), c + vec2(s * 0.75, s * 0.3)], st);
                p.line_segment([c + vec2(s * 0.75, -s * 0.3), c + vec2(s * 0.25, s * 0.3)], st);
            }
        }
        // left panel categories
        "media" => {
            p.rect_stroke(Rect::from_center_size(c, vec2(s * 1.6, s * 1.3)), 2.0, st, eframe::egui::StrokeKind::Inside);
            p.add(Shape::line(vec![c + vec2(-s * 0.7, s * 0.5), c + vec2(-s * 0.2, -s * 0.05), c + vec2(s * 0.15, s * 0.3), c + vec2(s * 0.35, s * 0.1), c + vec2(s * 0.75, s * 0.5)], st));
            p.circle_filled(c + vec2(s * 0.35, -s * 0.3), s * 0.13, col);
        }
        "audio" => {
            p.circle_filled(c + vec2(-s * 0.35, s * 0.45), s * 0.25, col);
            p.circle_filled(c + vec2(s * 0.45, s * 0.3), s * 0.25, col);
            p.line_segment([c + vec2(-s * 0.13, s * 0.45), c + vec2(-s * 0.13, -s * 0.6)], st);
            p.line_segment([c + vec2(s * 0.67, s * 0.3), c + vec2(s * 0.67, -s * 0.75)], st);
            p.line_segment([c + vec2(-s * 0.13, -s * 0.6), c + vec2(s * 0.67, -s * 0.75)], Stroke::new(2.4, col));
        }
        "text" => {
            p.line_segment([c + vec2(-s * 0.7, -s * 0.65), c + vec2(s * 0.7, -s * 0.65)], Stroke::new(2.0, col));
            p.line_segment([c + vec2(0.0, -s * 0.65), c + vec2(0.0, s * 0.75)], Stroke::new(2.0, col));
        }
        "stickers" => {
            p.circle_stroke(c, s * 0.75, st);
            p.circle_filled(c + vec2(-s * 0.28, -s * 0.2), s * 0.1, col);
            p.circle_filled(c + vec2(s * 0.28, -s * 0.2), s * 0.1, col);
            p.add(Shape::line(arc(c + vec2(0.0, s * 0.05), s * 0.38, PI * 0.15, PI * 0.85, 8), st));
        }
        "effects" => {
            let pts: Vec<Pos2> = (0..8).map(|i| {
                let a = -PI / 2.0 + i as f32 * PI / 4.0;
                let rr = if i % 2 == 0 { s * 0.85 } else { s * 0.3 };
                c + vec2(a.cos() * rr, a.sin() * rr)
            }).collect();
            p.add(Shape::closed_line(pts, st));
        }
        "transitions" => {
            p.rect_stroke(Rect::from_min_size(c + vec2(-s * 0.85, -s * 0.6), vec2(s * 1.0, s * 1.0)), 2.0, st, eframe::egui::StrokeKind::Inside);
            p.rect_filled(Rect::from_min_size(c + vec2(-s * 0.15, -s * 0.4), vec2(s * 1.0, s * 1.0)), 2.0, col);
        }
        "filters" => {
            p.circle_stroke(c + vec2(0.0, -s * 0.3), s * 0.45, st);
            p.circle_stroke(c + vec2(-s * 0.32, s * 0.25), s * 0.45, st);
            p.circle_stroke(c + vec2(s * 0.32, s * 0.25), s * 0.45, st);
        }
        "adjust" => {
            for (k, x) in [-0.45f32, 0.0, 0.45].iter().enumerate() {
                p.line_segment([c + vec2(s * x, -s * 0.75), c + vec2(s * x, s * 0.75)], st);
                let y = [-0.3f32, 0.35, -0.05][k];
                p.circle_filled(c + vec2(s * x, s * y), s * 0.18, col);
            }
        }
        // Vefmyndbönd: hnöttur með ör niður
        "web" => {
            let g = c + vec2(-s * 0.15, -s * 0.15);
            let gr = s * 0.65;
            p.circle_stroke(g, gr, st);
            p.line_segment([g + vec2(-gr, 0.0), g + vec2(gr, 0.0)], st);
            let mut mer = arc(g, gr, -PI / 2.0, PI / 2.0, 10);
            for q in mer.iter_mut() {
                q.x = g.x + (q.x - g.x) * 0.45;
            }
            p.add(Shape::line(mer.clone(), st));
            p.add(Shape::line(mer.iter().map(|q| pos2(2.0 * g.x - q.x, q.y)).collect(), st));
            let a = c + vec2(s * 0.6, s * 0.25);
            p.circle_filled(a + vec2(0.0, s * 0.15), s * 0.48, Color32::from_rgb(0x12, 0x13, 0x16));
            p.line_segment([a + vec2(0.0, -s * 0.2), a + vec2(0.0, s * 0.2)], Stroke::new(1.8, col));
            arrow_head(p, a + vec2(0.0, s * 0.5), vec2(0.0, 1.0), s * 0.32, col);
        }
        "plus" => {
            p.line_segment([c + vec2(-s * 0.6, 0.0), c + vec2(s * 0.6, 0.0)], Stroke::new(1.8, col));
            p.line_segment([c + vec2(0.0, -s * 0.6), c + vec2(0.0, s * 0.6)], Stroke::new(1.8, col));
        }
        "import" => {
            p.line_segment([c + vec2(0.0, -s * 0.7), c + vec2(0.0, s * 0.25)], Stroke::new(1.8, col));
            arrow_head(p, c + vec2(0.0, s * 0.4), vec2(0.0, 1.0), s * 0.4, col);
            p.add(Shape::line(vec![c + vec2(-s * 0.75, s * 0.2), c + vec2(-s * 0.75, s * 0.75), c + vec2(s * 0.75, s * 0.75), c + vec2(s * 0.75, s * 0.2)], st));
        }
        _ => {}
    }
}
