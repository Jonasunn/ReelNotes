//! The player: the canvas showing the frame at the playhead, with play controls.
use crate::cutline::app::{App, Drag, MaskUse};
use crate::cutline::export::fit_size;
use crate::cutline::model::*;
use crate::cutline::theme;
use eframe::egui::{self, pos2, vec2, Color32, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Vec2};
use crate::cutline::tt::tt;

pub fn timecode(t: f64) -> String {
    let t = t.max(0.0);
    let frames = (t * 30.0).round() as i64;
    let f = frames % 30;
    let s = frames / 30;
    format!("{:02}:{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60, f)
}

struct Layer {
    clip: u64,
    tex: egui::TextureId,
    size: Vec2,
    tf: Transform,
    alpha: f32,
}

fn quad(rect_center: Pos2, size: Vec2, rot_deg: f32) -> [Pos2; 4] {
    let (s, c) = rot_deg.to_radians().sin_cos();
    let hw = size.x / 2.0;
    let hh = size.y / 2.0;
    let pts = [(-hw, -hh), (hw, -hh), (hw, hh), (-hw, hh)];
    pts.map(|(x, y)| pos2(rect_center.x + x * c - y * s, rect_center.y + x * s + y * c))
}

fn point_in_quad(p: Pos2, q: &[Pos2; 4]) -> bool {
    let mut sign = 0.0f32;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let cross = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        if cross.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = cross.signum();
        } else if cross.signum() != sign {
            return false;
        }
    }
    true
}

/// Every picture to draw at time t, bottom to top.
fn collect_layers(app: &mut App, ctx: &egui::Context, t: f64, canvas: Rect) -> (Vec<Layer>, Vec<(EffectKind, f32, f64)>) {
    let mut layers = vec![];
    let mut effects = vec![];
    let project = app.project.clone();
    for tr in project.tracks.iter().filter(|tr| tr.kind == TrackKind::Effect && !tr.hidden) {
        for c in tr.clips.iter().filter(|c| c.contains(t)) {
            if let Content::Effect { kind, intensity } = c.content {
                effects.push((kind, intensity / 100.0, t - c.start));
            }
        }
    }
    let mono: f32 = effects.iter().filter(|e| e.0 == EffectKind::Mono).map(|e| e.1).fold(0.0, f32::max);
    let order = [TrackKind::Main, TrackKind::Overlay, TrackKind::Sticker, TrackKind::Text];
    for kind in order {
        for tr in project.tracks.iter().filter(|tr| tr.kind == kind && !tr.hidden) {
            for (ci, c) in tr.clips.iter().enumerate() {
                let next = tr.clips.get(ci + 1);
                let mut alpha = 1.0f32;
                let mut at = t;
                let mut visible = c.contains(t);
                if kind == TrackKind::Main {
                    // hold the last frame under a dissolve into the next clip
                    if let Some(n) = next {
                        if let Some(tr_in) = n.transition_in {
                            if tr_in.kind == TransitionKind::Dissolve && t >= c.end() && t < c.end() + tr_in.duration && (n.start - c.end()).abs() < 1e-3 {
                                visible = true;
                                at = c.end() - 0.001;
                            }
                            if tr_in.kind == TransitionKind::BlackFade && c.contains(t) {
                                let d = tr_in.duration / 2.0;
                                if t > c.end() - d {
                                    alpha *= ((c.end() - t) / d) as f32;
                                }
                            }
                        }
                    }
                    if let Some(tr_in) = c.transition_in {
                        if c.contains(t) {
                            let d = if tr_in.kind == TransitionKind::BlackFade { tr_in.duration / 2.0 } else { tr_in.duration };
                            if t < c.start + d {
                                alpha *= ((t - c.start) / d) as f32;
                            }
                        }
                    }
                }
                if !visible {
                    continue;
                }
                let alpha = alpha.clamp(0.0, 1.0) * c.tf.opacity;
                match &c.content {
                    Content::Media { media } => {
                        let Some(m) = project.media(*media).cloned() else { continue };
                        if m.kind == MediaKind::Audio {
                            continue;
                        }
                        let mut adj = c.effective_adjust();
                        if mono > 0.0 {
                            adj = adj.add(Adjust { saturation: -50.0, ..Default::default() }, mono);
                        }
                        let src = c.src_time(at);
                        let (w, h) = fit_size(m.width.max(1) as f32, m.height.max(1) as f32, canvas.width(), canvas.height());
                        let disp_w = (w * c.tf.sx * c.tf.scale).max(1.0);
                        let mask = c.mask.as_ref().filter(|mk| mk.active()).map(|mk| MaskUse { mask: mk, feather_frac: mk.feather * canvas.height() / 1080.0 / disp_w, flip: c.tf.mirror });
                        if let Some(tex) = app.media_texture(ctx, c, &m, src, &adj, mask) {
                            layers.push(Layer { clip: c.id, tex, size: vec2(w * c.tf.sx, h * c.tf.sy) * c.tf.scale, tf: c.tf.clone(), alpha });
                        }
                    }
                    Content::Text(_) | Content::Sticker { .. } => {
                        if let Some((tex, sz)) = app.item_texture(ctx, c, canvas.width(), canvas.height()) {
                            let bucket = ((canvas.height() / 8.0).round() * 8.0).max(8.0);
                            let k = canvas.height() / bucket;
                            layers.push(Layer { clip: c.id, tex, size: vec2(sz[0] as f32 * c.tf.sx, sz[1] as f32 * c.tf.sy) * k * c.tf.scale, tf: c.tf.clone(), alpha });
                        }
                    }
                    Content::Effect { .. } => {}
                }
            }
        }
    }
    (layers, effects)
}

pub fn player_panel(app: &mut App, ui: &mut egui::Ui) {
    let ctx = &ui.ctx().clone();
    egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::GAP).inner_margin(egui::Margin::same(0))).show_inside(ui, |ui| {
        let full = ui.max_rect();
        let inner = full.shrink2(vec2(0.0, 0.0));
        let painter = ui.painter_at(inner);
        painter.rect_filled(inner, 0.0, theme::VIEWER);
        // header
        let head = Rect::from_min_size(inner.min, vec2(inner.width(), 36.0));
        painter.text(head.left_center() + vec2(14.0, 0.0), egui::Align2::LEFT_CENTER, tt("Player"), egui::FontId::proportional(13.0), theme::TEXT);
        painter.line_segment([head.left_bottom(), head.right_bottom()], Stroke::new(1.0, theme::LINE));
        // controls bar
        let bar = Rect::from_min_max(pos2(inner.left(), inner.bottom() - 40.0), inner.max);
        let area = Rect::from_min_max(pos2(inner.left() + 12.0, head.bottom() + 12.0), pos2(inner.right() - 12.0, bar.top() - 8.0));
        let aspect = app.project.aspect();
        let mut cw = area.width();
        let mut ch = cw / aspect;
        if ch > area.height() {
            ch = area.height();
            cw = ch * aspect;
        }
        let canvas = Rect::from_center_size(area.center(), vec2(cw.max(1.0), ch.max(1.0)));
        let bg = app.project.background;
        painter.rect_filled(canvas, 0.0, Color32::from_rgb(bg[0], bg[1], bg[2]));
        let t = app.playhead;
        let (layers, effects) = collect_layers(app, ctx, t, canvas);
        let cp = painter.with_clip_rect(canvas);
        let mut quads = vec![];
        for l in &layers {
            let center = canvas.center() + vec2(l.tf.x * canvas.width(), l.tf.y * canvas.height());
            let q = quad(center, l.size, l.tf.rotation);
            let mut mesh = Mesh::with_texture(l.tex);
            let (u0, u1) = if l.tf.mirror { (1.0, 0.0) } else { (0.0, 1.0) };
            let uvs = [pos2(u0, 0.0), pos2(u1, 0.0), pos2(u1, 1.0), pos2(u0, 1.0)];
            let col = Color32::from_white_alpha((l.alpha.clamp(0.0, 1.0) * 255.0) as u8);
            for i in 0..4 {
                mesh.vertices.push(egui::epaint::Vertex { pos: q[i], uv: uvs[i], color: col });
            }
            mesh.indices.extend([0, 1, 2, 0, 2, 3]);
            cp.add(Shape::mesh(mesh));
            quads.push((l.clip, q, l.size, l.tf.rotation));
        }
        for (kind, k, local) in &effects {
            match kind {
                EffectKind::Vignette => {
                    let mut mesh = Mesh::default();
                    let c = canvas.center();
                    let edge = Color32::from_black_alpha((k * 0.85 * 255.0).min(255.0) as u8);
                    mesh.colored_vertex(c, Color32::TRANSPARENT);
                    let n = 48;
                    for i in 0..=n {
                        let a = i as f32 / n as f32 * std::f32::consts::TAU;
                        let p = c + vec2(a.cos() * canvas.width() * 0.75, a.sin() * canvas.height() * 0.75);
                        mesh.colored_vertex(p, edge);
                    }
                    // inner clear ring
                    let base = mesh.vertices.len() as u32;
                    for i in 0..=n {
                        let a = i as f32 / n as f32 * std::f32::consts::TAU;
                        let p = c + vec2(a.cos() * canvas.width() * 0.33, a.sin() * canvas.height() * 0.33);
                        mesh.colored_vertex(p, Color32::TRANSPARENT);
                    }
                    for i in 0..n as u32 {
                        let o0 = 1 + i;
                        let o1 = 2 + i;
                        let i0 = base + i;
                        let i1 = base + i + 1;
                        mesh.add_triangle(o0, o1, i1);
                        mesh.add_triangle(o0, i1, i0);
                    }
                    cp.add(Shape::mesh(mesh));
                }
                EffectKind::Flash => {
                    let a = 0.45 * k * ((*local as f32) * 5.0).sin().abs();
                    cp.rect_filled(canvas, 0.0, Color32::from_white_alpha((a * 255.0) as u8));
                }
                EffectKind::Mono => {}
            }
        }
        if layers.is_empty() && app.project.duration() <= 0.0 {
            painter.text(canvas.center(), egui::Align2::CENTER_CENTER, tt("Add media to the timeline to start editing"), egui::FontId::proportional(14.0), theme::TEXT_FAINT);
        }
        // Maskaflipinn er opinn: smellir í myndinni teikna maskann í stað þess að færa hana.
        let mask_target = if app.playing { None } else { app.mask_edit.filter(|id| app.selected == Some(*id)).and_then(|id| quads.iter().find(|(i, ..)| *i == id).copied()) };
        // selection box
        if !app.playing {
            if let Some(sel) = app.selected {
                if let Some((_, q, _, _)) = quads.iter().find(|(id, ..)| *id == sel) {
                    let pts = q.to_vec();
                    let col = if mask_target.is_some() { Color32::from_white_alpha(70) } else { Color32::WHITE };
                    cp.add(Shape::closed_line(pts, Stroke::new(1.5, col)));
                    if mask_target.is_none() {
                        for p in q {
                            painter.circle(*p, 5.0, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(120)));
                        }
                    }
                }
            }
        }
        // canvas interaction: pick and move
        let resp = ui.interact(area, ui.id().with("canvas"), Sense::click_and_drag());
        if let Some((id, q, size, rot)) = mask_target {
            mask_editor(app, ctx, &resp, &painter, id, q, size, rot);
        }
        let quads = if mask_target.is_some() { vec![] } else { quads };
        // corner handles of the selected item: drag to resize (Shift keeps proportions)
        let corner_at = |p: Pos2| -> Option<(u64, usize, [Pos2; 4], Vec2, f32)> {
            let sel = app.selected?;
            let (id, q, size, rot) = quads.iter().find(|(id, ..)| *id == sel)?;
            let i = (0..4).find(|&i| q[i].distance(p) <= 9.0)?;
            Some((*id, i, *q, *size, *rot))
        };
        if !app.playing && matches!(app.drag, Drag::None) {
            if let Some(hp) = ctx.pointer_hover_pos() {
                if let Some((_, i, ..)) = corner_at(hp) {
                    ctx.set_cursor_icon(if i % 2 == 0 { egui::CursorIcon::ResizeNwSe } else { egui::CursorIcon::ResizeNeSw });
                }
            }
        }
        let press_corner = if resp.drag_started() && !app.playing { ctx.input(|i| i.pointer.press_origin()).and_then(|p| corner_at(p)) } else { None };
        if let Some((id, i, q, size, rot)) = press_corner {
            if let Some(c) = app.project.clip(id) {
                let signs = [vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(1.0, 1.0), vec2(-1.0, 1.0)];
                let (scale0, sx0, sy0) = (c.tf.scale, c.tf.sx, c.tf.sy);
                app.begin_gesture();
                app.drag = Drag::PreviewScale { clip: id, anchor: q[(i + 2) % 4], dir: signs[i], w0: size.x.max(1.0), h0: size.y.max(1.0), scale0, sx0, sy0, rot };
            }
        } else if (resp.clicked() || resp.drag_started()) && mask_target.is_none() {
            if let Some(p) = resp.interact_pointer_pos() {
                let hit = quads.iter().rev().find(|(_, q, ..)| point_in_quad(p, q)).map(|(id, ..)| *id);
                if resp.clicked() && corner_at(p).is_none() {
                    app.selected = hit;
                    app.insp_tab = 0;
                }
                if resp.drag_started() {
                    if let Some(id) = hit.or(app.selected.filter(|s| quads.iter().any(|(i, ..)| i == s))) {
                        app.selected = Some(id);
                        if let Some(c) = app.project.clip(id) {
                            let (x, y) = (c.tf.x, c.tf.y);
                            app.begin_gesture();
                            app.drag = Drag::PreviewMove { clip: id, start_x: x, start_y: y, origin: p };
                        }
                    }
                }
            }
        }
        if let Drag::PreviewScale { clip, anchor, dir, w0, h0, scale0, sx0, sy0, rot } = app.drag {
            if let Some(p) = ctx.pointer_latest_pos() {
                let (s, c) = rot.to_radians().sin_cos();
                let d = p - anchor;
                // pointer in the item's own (unrotated) axes
                let lx = d.x * c + d.y * s;
                let ly = -d.x * s + d.y * c;
                let mut w = (lx * dir.x).max(6.0);
                let mut h = (ly * dir.y).max(6.0);
                let keep = ctx.input(|i| i.modifiers.shift);
                let mut k = 1.0;
                if keep {
                    k = ((w * w0 + h * h0) / (w0 * w0 + h0 * h0)).max(0.02);
                    w = w0 * k;
                    h = h0 * k;
                }
                let (cx, cy) = (dir.x * w / 2.0, dir.y * h / 2.0);
                let center = anchor + vec2(cx * c - cy * s, cx * s + cy * c);
                if let Some(cl) = app.project.clip_mut(clip) {
                    if keep {
                        cl.tf.scale = (scale0 * k).clamp(0.02, 20.0);
                        cl.tf.sx = sx0;
                        cl.tf.sy = sy0;
                    } else {
                        cl.tf.scale = scale0;
                        cl.tf.sx = (sx0 * w / w0).clamp(0.02, 20.0);
                        cl.tf.sy = (sy0 * h / h0).clamp(0.02, 20.0);
                    }
                    cl.tf.x = (center.x - canvas.center().x) / canvas.width();
                    cl.tf.y = (center.y - canvas.center().y) / canvas.height();
                }
            }
            if !ctx.input(|i| i.pointer.primary_down()) {
                app.drag = Drag::None;
                app.end_gesture();
            }
        }
        if let Drag::PreviewMove { clip, start_x, start_y, origin } = app.drag {
            if let Some(p) = ctx.pointer_latest_pos() {
                let d = p - origin;
                let mut nx = start_x + d.x / canvas.width();
                let mut ny = start_y + d.y / canvas.height();
                // snap to the centre lines
                if nx.abs() * canvas.width() < 6.0 {
                    nx = 0.0;
                }
                if ny.abs() * canvas.height() < 6.0 {
                    ny = 0.0;
                }
                if let Some(c) = app.project.clip_mut(clip) {
                    c.tf.x = nx;
                    c.tf.y = ny;
                }
                if nx == 0.0 {
                    cp.line_segment([canvas.center_top(), canvas.center_bottom()], Stroke::new(1.0, theme::ACCENT));
                }
                if ny == 0.0 {
                    cp.line_segment([canvas.left_center(), canvas.right_center()], Stroke::new(1.0, theme::ACCENT));
                }
            }
            if !ctx.input(|i| i.pointer.primary_down()) {
                app.drag = Drag::None;
                app.end_gesture();
            }
        }

        // ---- control bar
        painter.line_segment([bar.left_top(), bar.right_top()], Stroke::new(1.0, theme::LINE));
        let total = app.project.duration();
        let tc = timecode(app.playhead);
        let galley_x = bar.left() + 14.0;
        painter.text(pos2(galley_x, bar.center().y), egui::Align2::LEFT_CENTER, &tc, egui::FontId::monospace(12.0), theme::ACCENT);
        painter.text(pos2(galley_x + 96.0, bar.center().y), egui::Align2::LEFT_CENTER, format!("/ {}", timecode(total)), egui::FontId::monospace(12.0), theme::TEXT_FAINT);
        let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(10.0, 6.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
        let fs = if app.full_preview { tt("Exit full screen") } else { tt("Full screen") };
        if bar_ui.add(egui::Button::new(RichText::new("⛶").size(15.0)).frame(false)).on_hover_text(fs).clicked() {
            app.full_preview = !app.full_preview;
        }
        let ratio_label = match app.project.custom_size {
            Some([w, h]) => format!("{w}×{h}"),
            None => tt(RATIOS[app.project.ratio].0).to_string(),
        };
        egui::ComboBox::from_id_salt("ratio").width(88.0).height(420.0).selected_text(crate::tf!("Snið {ratio_label}", "Ratio {ratio_label}")).show_ui(&mut bar_ui, |ui| {
            for (i, (name, _)) in RATIOS.iter().enumerate() {
                let custom = app.project.custom_size.is_some();
                if ui.selectable_label(!custom && app.project.ratio == i, tt(name)).clicked() && (custom || app.project.ratio != i) {
                    app.checkpoint();
                    app.project.ratio = i;
                    app.project.custom_size = None;
                    app.item_tex.clear();
                }
            }
        });
        // play button in the middle
        let pb = Rect::from_center_size(bar.center(), vec2(30.0, 30.0));
        let presp = ui.interact(pb, ui.id().with("play"), Sense::click());
        let col = if presp.hovered() { Color32::WHITE } else { theme::TEXT };
        if app.playing {
            painter.rect_filled(Rect::from_center_size(pb.center() - vec2(4.0, 0.0), vec2(4.0, 14.0)), 1.0, col);
            painter.rect_filled(Rect::from_center_size(pb.center() + vec2(4.0, 0.0), vec2(4.0, 14.0)), 1.0, col);
        } else {
            let c = pb.center();
            painter.add(Shape::convex_polygon(vec![c + vec2(-5.0, -8.0), c + vec2(8.0, 0.0), c + vec2(-5.0, 8.0)], col, Stroke::NONE));
        }
        if presp.on_hover_text(tt("Play / pause (Space)")).clicked() {
            app.toggle_play();
        }
        if app.full_preview {
            ui.painter().rect_stroke(inner, 6.0, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        }
    });
}

/// Hnit innan myndar (0..1) ↔ skjáhnit, eftir ferhyrningi myndarinnar í spilaranum.
#[derive(Clone, Copy)]
struct Frame {
    center: Pos2,
    size: Vec2,
    sin: f32,
    cos: f32,
}

impl Frame {
    fn new(q: [Pos2; 4], size: Vec2, rot: f32) -> Frame {
        let (sin, cos) = rot.to_radians().sin_cos();
        Frame { center: q[0] + (q[2] - q[0]) / 2.0, size: vec2(size.x.max(1.0), size.y.max(1.0)), sin, cos }
    }
    fn to_screen(&self, l: [f32; 2]) -> Pos2 {
        let x = (l[0] - 0.5) * self.size.x;
        let y = (l[1] - 0.5) * self.size.y;
        self.center + vec2(x * self.cos - y * self.sin, x * self.sin + y * self.cos)
    }
    fn to_local(&self, p: Pos2) -> [f32; 2] {
        let d = p - self.center;
        let x = d.x * self.cos + d.y * self.sin;
        let y = -d.x * self.sin + d.y * self.cos;
        [x / self.size.x + 0.5, y / self.size.y + 0.5]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum MaskHit {
    Point(usize),
    Handle(usize, bool),
}

/// Stýripunktar Bezier-bútsins frá punkti `i` að næsta punkti.
fn seg_ctrl(m: &Mask, i: usize) -> ([f32; 2], [f32; 2], [f32; 2], [f32; 2]) {
    let n = m.points.len();
    let a = m.points[i];
    let b = m.points[(i + 1) % n];
    (a.p, add2(a.p, a.h_out), add2(b.p, b.h_in), b.p)
}

/// Skiptir bút `i` við `t` (de Casteljau) og setur nýjan punkt þar; skilar sæti hans.
/// Handföngin eru reiknuð svo línan liggi nákvæmlega eins og áður.
fn split_segment(m: &mut Mask, i: usize, t: f32) -> usize {
    let n = m.points.len();
    let (p0, p1, p2, p3) = seg_ctrl(m, i);
    let lerp = |a: [f32; 2], b: [f32; 2]| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let (p01, p12, p23) = (lerp(p0, p1), lerp(p1, p2), lerp(p2, p3));
    let (p012, p123) = (lerp(p01, p12), lerp(p12, p23));
    let mid = lerp(p012, p123);
    let j = (i + 1) % n;
    let straight = m.points[i].h_out == [0.0, 0.0] && m.points[j].h_in == [0.0, 0.0];
    let new = if straight {
        // bein lína: nýi punkturinn er skarpt horn og línan helst bein
        MaskPoint::corner(mid[0], mid[1])
    } else {
        m.points[i].h_out = sub2(p01, p0);
        m.points[j].h_in = sub2(p23, p3);
        MaskPoint { p: mid, h_in: sub2(p012, mid), h_out: sub2(p123, mid) }
    };
    m.points.insert(i + 1, new);
    i + 1
}

fn add2(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

fn sub2(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

/// Bezier-penninn: teiknar maskann ofan á myndina og tekur við smellum og drætti.
/// Smella = nýr punktur, smella og draga = bogi (handföng), smella á fyrsta punktinn = loka.
fn mask_editor(app: &mut App, ctx: &egui::Context, resp: &egui::Response, painter: &egui::Painter, id: u64, q: [Pos2; 4], size: Vec2, rot: f32) {
    let fr = Frame::new(q, size, rot);
    let mask = app.project.clip(id).and_then(|c| c.mask.clone()).unwrap_or_default();
    if let Some(s) = mask.split {
        split_editor(app, ctx, resp, painter, id, &fr, s);
        return;
    }
    let n = mask.points.len();
    let pointer = ctx.pointer_latest_pos();
    app.mask_sel.retain(|&i| i < n);
    let shift = ctx.input(|i| i.modifiers.shift);

    // ---- teikna
    let line: Vec<Pos2> = mask.flatten(24).into_iter().map(|p| fr.to_screen(p)).collect();
    let dark = Stroke::new(3.5, Color32::from_black_alpha(150));
    let bright = Stroke::new(1.5, theme::ACCENT);
    if line.len() >= 2 {
        if mask.closed {
            painter.add(Shape::closed_line(line.clone(), dark));
            painter.add(Shape::closed_line(line, bright));
        } else {
            painter.add(Shape::line(line.clone(), dark));
            painter.add(Shape::line(line, bright));
        }
    }
    // lína frá síðasta punkti að músinni meðan maskinn er opinn
    if !mask.closed && n > 0 && matches!(app.drag, Drag::None) {
        if let Some(p) = ctx.pointer_hover_pos().filter(|p| resp.rect.contains(*p)) {
            let last = mask.points[n - 1];
            let a = fr.to_screen(last.p);
            painter.line_segment([a, p], Stroke::new(1.0, Color32::from_white_alpha(110)));
        }
    }
    let hit_at = |p: Pos2| -> Option<MaskHit> {
        for (i, mp) in mask.points.iter().enumerate() {
            if fr.to_screen(mp.p).distance(p) <= 7.0 {
                return Some(MaskHit::Point(i));
            }
        }
        for (i, mp) in mask.points.iter().enumerate() {
            for (h, out) in [(mp.h_in, false), (mp.h_out, true)] {
                if h != [0.0, 0.0] && fr.to_screen(add2(mp.p, h)).distance(p) <= 6.0 {
                    return Some(MaskHit::Handle(i, out));
                }
            }
        }
        None
    };
    let hover = ctx.pointer_hover_pos().filter(|p| resp.rect.contains(*p)).and_then(|p| hit_at(p));
    // Næsti staður á línu maskans: (bútur, t, staður á skjá), ef músin er nálægt línunni.
    let seg_at = |p: Pos2| -> Option<(usize, f32, Pos2)> {
        let segs = if mask.closed { n } else { n.saturating_sub(1) };
        let mut best: Option<(usize, f32, Pos2, f32)> = None;
        for i in 0..segs {
            let (p0, p1, p2, p3) = seg_ctrl(&mask, i);
            let steps = 48;
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let sp = fr.to_screen(bezier(p0, p1, p2, p3, t));
                let d = sp.distance(p);
                if best.map(|b| d < b.3).unwrap_or(true) {
                    best = Some((i, t, sp, d));
                }
            }
        }
        best.filter(|b| b.3 <= 6.0 && b.1 > 0.02 && b.1 < 0.98).map(|b| (b.0, b.1, b.2))
    };
    let hover_seg = if hover.is_none() && matches!(app.drag, Drag::None) { ctx.pointer_hover_pos().filter(|p| resp.rect.contains(*p)).and_then(|p| seg_at(p)) } else { None };
    if let Some((_, _, sp)) = hover_seg {
        // forsýn: hér kemur nýr punktur
        painter.circle(sp, 4.5, Color32::from_white_alpha(60), Stroke::new(1.5, Color32::WHITE));
        painter.text(sp + vec2(8.0, -10.0), egui::Align2::LEFT_BOTTOM, "+", egui::FontId::proportional(14.0), Color32::WHITE);
    }
    for (i, mp) in mask.points.iter().enumerate() {
        let c = fr.to_screen(mp.p);
        for h in [mp.h_in, mp.h_out] {
            if h != [0.0, 0.0] {
                let hp = fr.to_screen(add2(mp.p, h));
                painter.line_segment([c, hp], Stroke::new(1.0, Color32::from_white_alpha(200)));
                painter.circle(hp, 3.5, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(160)));
            }
        }
        let closing = !mask.closed && i == 0 && n >= 3 && hover == Some(MaskHit::Point(0));
        let r = Rect::from_center_size(c, vec2(8.0, 8.0) * if closing { 1.5 } else { 1.0 });
        let fill = if app.mask_point == Some(i) || app.mask_sel.contains(&i) { theme::ACCENT } else { Color32::WHITE };
        painter.rect_filled(r, 1.0, fill);
        painter.rect_stroke(r, 1.0, Stroke::new(1.0, Color32::from_black_alpha(200)), StrokeKind::Outside);
    }

    // ---- bendill
    if matches!(app.drag, Drag::None) && resp.hovered() {
        let icon = match hover {
            Some(MaskHit::Point(0)) if !mask.closed && n >= 3 => egui::CursorIcon::Cell,
            Some(_) => egui::CursorIcon::Grab,
            None if hover_seg.is_some() => egui::CursorIcon::Copy,
            None if !mask.closed => egui::CursorIcon::Crosshair,
            None => egui::CursorIcon::Default,
        };
        ctx.set_cursor_icon(icon);
    }

    // ---- hægrismella á punkt: eyða honum
    if resp.secondary_clicked() {
        if let Some(MaskHit::Point(i)) = pointer.and_then(|p| hit_at(p)) {
            app.checkpoint();
            // hægrismellt á valinn punkt: allir valdir punktar fara
            let mut gone: Vec<usize> = if app.mask_sel.contains(&i) { app.mask_sel.clone() } else { vec![i] };
            gone.sort_unstable();
            gone.dedup();
            if let Some(m) = app.project.clip_mut(id).and_then(|c| c.mask.as_mut()) {
                for &g in gone.iter().rev() {
                    if g < m.points.len() {
                        m.points.remove(g);
                    }
                }
                if m.points.len() < 3 {
                    m.closed = false;
                }
                if m.points.is_empty() {
                    app.project.clip_mut(id).unwrap().mask = None;
                }
            }
            app.mask_point = None;
            app.mask_sel.clear();
            return;
        }
    }
    // ---- tvísmella á punkt: skarpt horn ↔ mjúkur bogi
    if resp.double_clicked() {
        if let Some(MaskHit::Point(i)) = pointer.and_then(|p| hit_at(p)) {
            app.checkpoint();
            if let Some(m) = app.project.clip_mut(id).and_then(|c| c.mask.as_mut()) {
                let len = m.points.len();
                let mp = m.points[i];
                if mp.h_in == [0.0, 0.0] && mp.h_out == [0.0, 0.0] && len >= 2 {
                    let prev = m.points[(i + len - 1) % len].p;
                    let next = m.points[(i + 1) % len].p;
                    let d = [(next[0] - prev[0]) * 0.2, (next[1] - prev[1]) * 0.2];
                    m.points[i].h_out = d;
                    m.points[i].h_in = [-d[0], -d[1]];
                } else {
                    m.points[i].h_in = [0.0, 0.0];
                    m.points[i].h_out = [0.0, 0.0];
                }
            }
            app.drag = Drag::None;
            return;
        }
    }

    // ---- ýtt niður: velja hvað gerist
    let pressed = ctx.input(|i| i.pointer.primary_pressed());
    if pressed && resp.hovered() && matches!(app.drag, Drag::None) {
        if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
            let l = fr.to_local(p);
            match hit_at(p) {
                Some(MaskHit::Point(0)) if !mask.closed && n >= 3 => {
                    app.begin_gesture();
                    if let Some(m) = app.project.clip_mut(id).and_then(|c| c.mask.as_mut()) {
                        m.closed = true;
                    }
                    app.mask_point = Some(0);
                    app.mask_sel = vec![0];
                    app.drag = Drag::MaskNew { clip: id, idx: 0 };
                }
                Some(MaskHit::Point(i)) if shift => {
                    // Shift + smellur: bæta punktinum við valið (eða taka hann af)
                    if let Some(k) = app.mask_sel.iter().position(|&j| j == i) {
                        app.mask_sel.remove(k);
                        app.mask_point = app.mask_sel.last().copied();
                    } else {
                        if app.mask_sel.is_empty() {
                            if let Some(prev) = app.mask_point.filter(|&p| p < n && p != i) {
                                app.mask_sel.push(prev);
                            }
                        }
                        app.mask_sel.push(i);
                        app.mask_point = Some(i);
                        app.begin_gesture();
                        app.drag = Drag::MaskPoint { clip: id, idx: i, grab: sub2(l, mask.points[i].p) };
                    }
                }
                Some(MaskHit::Point(i)) => {
                    app.begin_gesture();
                    app.mask_point = Some(i);
                    // gripið í valinn punkt: allir valdir færast saman; annars bara þessi
                    if !app.mask_sel.contains(&i) {
                        app.mask_sel = vec![i];
                    }
                    app.drag = Drag::MaskPoint { clip: id, idx: i, grab: sub2(l, mask.points[i].p) };
                }
                Some(MaskHit::Handle(i, out)) => {
                    app.begin_gesture();
                    app.mask_point = Some(i);
                    app.mask_sel = vec![i];
                    app.drag = Drag::MaskHandle { clip: id, idx: i, out };
                }
                None if seg_at(p).is_some() => {
                    // smellt á línuna: nýr punktur þar, lögunin helst óbreytt
                    let (seg, t, _) = seg_at(p).unwrap();
                    app.begin_gesture();
                    if let Some(m) = app.project.clip_mut(id).and_then(|c| c.mask.as_mut()) {
                        let idx = split_segment(m, seg, t);
                        app.mask_point = Some(idx);
                        app.mask_sel = vec![idx];
                        let at = m.points[idx].p;
                        app.drag = Drag::MaskPoint { clip: id, idx, grab: sub2(l, at) };
                    }
                }
                None if !mask.closed => {
                    app.begin_gesture();
                    if let Some(c) = app.project.clip_mut(id) {
                        let m = c.mask.get_or_insert_with(Default::default);
                        m.points.push(crate::cutline::model::MaskPoint::corner(l[0], l[1]));
                        let idx = m.points.len() - 1;
                        app.mask_point = Some(idx);
                        app.mask_sel = vec![idx];
                        app.drag = Drag::MaskNew { clip: id, idx };
                    }
                }
                // smellt á autt svæði: valið hreinsað (nema Shift sé niðri)
                None if !shift => {
                    app.mask_point = None;
                    app.mask_sel.clear();
                }
                None => {}
            }
        }
    }

    // ---- dregið
    let alt = ctx.input(|i| i.modifiers.alt);
    match app.drag {
        Drag::MaskNew { clip, idx } | Drag::MaskPoint { clip, idx, .. } | Drag::MaskHandle { clip, idx, .. } if clip == id => {
            if let (Some(p), Some(m)) = (pointer, app.project.clip_mut(id).and_then(|c| c.mask.as_mut())) {
                if idx < m.points.len() {
                    let l = fr.to_local(p);
                    let origin = ctx.input(|i| i.pointer.press_origin()).unwrap_or(p);
                    match app.drag {
                        Drag::MaskNew { .. } => {
                            // togað út úr punktinum: samhverf handföng eins og í teikniforritum
                            if origin.distance(p) > 3.0 {
                                let d = sub2(l, m.points[idx].p);
                                m.points[idx].h_out = d;
                                m.points[idx].h_in = [-d[0], -d[1]];
                            }
                        }
                        Drag::MaskPoint { grab, .. } => {
                            // allir valdir punktar færast jafn mikið og sá sem gripið var í
                            let d = sub2(sub2(l, grab), m.points[idx].p);
                            let sel = &app.mask_sel;
                            for j in 0..m.points.len() {
                                if j == idx || (sel.contains(&idx) && sel.contains(&j)) {
                                    m.points[j].p = add2(m.points[j].p, d);
                                }
                            }
                        }
                        Drag::MaskHandle { out, .. } => {
                            let mp = &mut m.points[idx];
                            let h = sub2(l, mp.p);
                            let (mine, other) = if out { (&mut mp.h_out, &mut mp.h_in) } else { (&mut mp.h_in, &mut mp.h_out) };
                            *mine = h;
                            // hitt handfangið fylgir í beinni línu (Alt brýtur hornið)
                            if !alt && *other != [0.0, 0.0] {
                                // lengd í skjádílum, svo hlutföll myndarinnar skekki ekki
                                let sx = fr.size.x;
                                let sy = fr.size.y;
                                let ol = ((other[0] * sx).powi(2) + (other[1] * sy).powi(2)).sqrt();
                                let hl = ((h[0] * sx).powi(2) + (h[1] * sy).powi(2)).sqrt().max(1e-3);
                                *other = [-h[0] * ol / hl, -h[1] * ol / hl];
                            }
                        }
                        _ => {}
                    }
                }
            }
            ctx.request_repaint();
            if !ctx.input(|i| i.pointer.primary_down()) {
                app.drag = Drag::None;
                app.end_gesture();
            }
        }
        _ => {}
    }
}

/// Hvar línan (punktur `c`, stefna `d`) sker myndina (0..1 í báðar áttir): bil á `u`.
fn clip_to_picture(c: [f32; 2], d: [f32; 2]) -> Option<(f32, f32)> {
    let (mut lo, mut hi) = (-10.0f32, 10.0f32);
    for k in 0..2 {
        if d[k].abs() < 1e-6 {
            if c[k] < 0.0 || c[k] > 1.0 {
                return None;
            }
        } else {
            let a = (0.0 - c[k]) / d[k];
            let b = (1.0 - c[k]) / d[k];
            lo = lo.max(a.min(b));
            hi = hi.min(a.max(b));
        }
    }
    (hi > lo).then_some((lo, hi))
}

/// Samanburðarmaski: hvít lína yfir myndina sem er dregin til hliðar (klippan sést öðrum
/// megin við hana, klippan fyrir neðan hinum megin). Hringurinn neðst á línunni snýr henni.
fn split_editor(app: &mut App, ctx: &egui::Context, resp: &egui::Response, painter: &egui::Painter, id: u64, fr: &Frame, s: crate::cutline::model::Split) {
    let (d, _) = Mask::split_dirs(&s);
    let c = s.pos;
    let at = |u: f32| fr.to_screen([c[0] + d[0] * u, c[1] + d[1] * u]);
    let (lo, hi) = clip_to_picture(c, d).unwrap_or((-0.5, 0.5));
    let (a, b) = (at(lo), at(hi));
    painter.line_segment([a, b], Stroke::new(4.0, Color32::from_black_alpha(110)));
    painter.line_segment([a, b], Stroke::new(2.0, Color32::WHITE));
    // grip á miðri línunni og snúningshringur nálægt neðri endanum
    let mid_u = if (lo..=hi).contains(&0.0) { 0.0 } else { (lo + hi) / 2.0 };
    let grip = at(mid_u);
    let rot_at = at(mid_u + (hi - mid_u) * 0.85);
    painter.circle(grip, 9.0, Color32::from_black_alpha(120), Stroke::new(2.0, Color32::WHITE));
    painter.text(grip, egui::Align2::CENTER_CENTER, "↔", egui::FontId::proportional(12.0), Color32::WHITE);
    painter.circle(rot_at, 6.0, Color32::WHITE, Stroke::new(1.5, theme::ACCENT));

    let pointer = ctx.pointer_latest_pos();
    let near_rot = |p: Pos2| p.distance(rot_at) <= 10.0;
    if matches!(app.drag, Drag::None) && resp.hovered() {
        let icon = match ctx.pointer_hover_pos() {
            Some(p) if near_rot(p) => egui::CursorIcon::Alias,
            _ => egui::CursorIcon::ResizeHorizontal,
        };
        ctx.set_cursor_icon(icon);
    }
    let pressed = ctx.input(|i| i.pointer.primary_pressed());
    if pressed && resp.hovered() && matches!(app.drag, Drag::None) {
        if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
            app.begin_gesture();
            app.drag = Drag::MaskSplit { clip: id, rotate: near_rot(p) };
        }
    }
    if let Drag::MaskSplit { clip, rotate } = app.drag {
        if clip != id {
            return;
        }
        if let (Some(p), Some(m)) = (pointer, app.project.clip_mut(id).and_then(|c| c.mask.as_mut())) {
            if let Some(mut sp) = m.split {
                let l = fr.to_local(p);
                if rotate {
                    // stefnan frá miðju línunnar að músinni (í dílum skjásins, svo halli sé réttur)
                    let center = fr.to_screen(sp.pos);
                    let v = p - center;
                    if v.length() > 4.0 {
                        let lc = fr.to_local(center);
                        let dl = [l[0] - lc[0], l[1] - lc[1]];
                        sp.angle = dl[0].atan2(dl[1]).to_degrees();
                    }
                } else {
                    // línan fer þangað sem músin er (innan myndarinnar)
                    sp.pos = [l[0].clamp(0.0, 1.0), l[1].clamp(0.0, 1.0)];
                }
                m.split = Some(sp);
                m.sync_split();
            }
        }
        ctx.request_repaint();
        if !ctx.input(|i| i.pointer.primary_down()) {
            app.drag = Drag::None;
            app.end_gesture();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::split_segment;
    use crate::cutline::model::Mask;

    #[test]
    fn adding_a_point_keeps_the_shape() {
        let before = Mask::ellipse();
        let mut after = before.clone();
        let idx = split_segment(&mut after, 0, 0.4);
        assert_eq!(idx, 1);
        assert_eq!(after.points.len(), 5);
        // every point of the new outline lies on the old one
        let old = before.flatten(400);
        for p in after.flatten(20) {
            let d = old.iter().map(|q| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()).fold(f32::MAX, f32::min);
            assert!(d < 0.004, "moved by {d}");
        }
    }

    #[test]
    fn adding_a_point_on_a_straight_side() {
        let mut m = Mask::rectangle();
        let idx = split_segment(&mut m, 3, 0.5);
        assert_eq!(idx, 4);
        let p = m.points[4];
        assert!((p.p[0] - 0.15).abs() < 1e-5 && (p.p[1] - 0.5).abs() < 1e-5);
        assert_eq!(p.h_in, [0.0, 0.0]);
    }
}
