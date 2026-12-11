//! The player: the canvas showing the frame at the playhead, with play controls.
use crate::cutline::app::{App, Drag};
use crate::cutline::export::fit_size;
use crate::cutline::model::*;
use crate::cutline::theme;
use eframe::egui::{self, pos2, vec2, Color32, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Vec2};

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
                        if let Some(tex) = app.media_texture(ctx, c, &m, src, &adj) {
                            let (w, h) = fit_size(m.width.max(1) as f32, m.height.max(1) as f32, canvas.width(), canvas.height());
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
        painter.text(head.left_center() + vec2(14.0, 0.0), egui::Align2::LEFT_CENTER, "Player", egui::FontId::proportional(13.0), theme::TEXT);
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
            painter.text(canvas.center(), egui::Align2::CENTER_CENTER, "Add media to the timeline to start editing", egui::FontId::proportional(14.0), theme::TEXT_FAINT);
        }
        // selection box
        if !app.playing {
            if let Some(sel) = app.selected {
                if let Some((_, q, _, _)) = quads.iter().find(|(id, ..)| *id == sel) {
                    let pts = q.to_vec();
                    cp.add(Shape::closed_line(pts, Stroke::new(1.5, Color32::WHITE)));
                    for p in q {
                        painter.circle(*p, 5.0, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(120)));
                    }
                }
            }
        }
        // canvas interaction: pick and move
        let resp = ui.interact(area, ui.id().with("canvas"), Sense::click_and_drag());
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
        } else if resp.clicked() || resp.drag_started() {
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
        let fs = if app.full_preview { "Exit full screen" } else { "Full screen" };
        if bar_ui.add(egui::Button::new(RichText::new("⛶").size(15.0)).frame(false)).on_hover_text(fs).clicked() {
            app.full_preview = !app.full_preview;
        }
        let ratio_label = RATIOS[app.project.ratio].0;
        egui::ComboBox::from_id_salt("ratio").width(88.0).selected_text(format!("Ratio {ratio_label}")).show_ui(&mut bar_ui, |ui| {
            for (i, (name, _)) in RATIOS.iter().enumerate() {
                if ui.selectable_label(app.project.ratio == i, *name).clicked() && app.project.ratio != i {
                    app.checkpoint();
                    app.project.ratio = i;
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
        if presp.on_hover_text("Play / pause (Space)").clicked() {
            app.toggle_play();
        }
        if app.full_preview {
            ui.painter().rect_stroke(inner, 6.0, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        }
    });
}
