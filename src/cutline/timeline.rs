//! The timeline: toolbar, ruler, tracks and clips, with move / trim / snap.
use crate::cutline::app::{App, Drag};
use crate::cutline::icons;
use crate::cutline::model::*;
use crate::cutline::raster;
use crate::cutline::theme;
use eframe::egui::{self, pos2, vec2, Color32, Rect, Sense, Shape, Stroke, StrokeKind};
use std::sync::Arc;
use crate::cutline::tt::tt;

const HEADER_W: f32 = 96.0;
const RULER_H: f32 = 26.0;
const EDGE: f32 = 7.0;
/// Hæð skrunstikunnar neðst á tímalínunni.
const SCROLLBAR_H: f32 = 16.0;
/// Þegar dregið er svona nálægt brún tímalínunnar skrunar hún sjálf í þá átt.
const AUTOSCROLL_EDGE: f32 = 40.0;

pub fn row_height(k: TrackKind) -> f32 {
    match k {
        TrackKind::Main => 62.0,
        TrackKind::Overlay => 50.0,
        TrackKind::Audio => 44.0,
        _ => 30.0,
    }
}

fn clip_color(k: TrackKind, c: &Clip) -> Color32 {
    match (&c.content, k) {
        (Content::Text(_), _) => theme::TRACK_TEXT,
        (Content::Sticker { .. }, _) => theme::TRACK_STICKER,
        (Content::Effect { .. }, _) => theme::TRACK_EFFECT,
        (_, TrackKind::Audio) => theme::TRACK_AUDIO,
        (_, TrackKind::Overlay) => theme::TRACK_OVERLAY,
        _ => theme::TRACK_VIDEO,
    }
}

/// Track indexes from top to bottom.
pub fn display_order(p: &Project) -> Vec<usize> {
    let mut top: Vec<usize> = (0..p.tracks.len()).filter(|&i| !matches!(p.tracks[i].kind, TrackKind::Main | TrackKind::Audio)).collect();
    top.reverse();
    let mut v = top;
    v.push(0);
    v.extend((0..p.tracks.len()).filter(|&i| p.tracks[i].kind == TrackKind::Audio));
    v
}

pub fn tool_button(ui: &mut egui::Ui, icon: &str, tip: &str, enabled: bool, active: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), if enabled { Sense::click() } else { Sense::hover() });
    let col = if !enabled {
        theme::TEXT_FAINT.linear_multiply(0.5)
    } else if active {
        theme::ACCENT
    } else if resp.hovered() {
        Color32::WHITE
    } else {
        theme::TEXT
    };
    if resp.hovered() && enabled {
        ui.painter().rect_filled(r, 4.0, theme::CARD_HOVER);
    }
    icons::draw(ui.painter(), r.shrink(7.0), icon, col);
    resp.on_hover_text(tip).clicked() && enabled
}

fn ruler_step(zoom: f32) -> (f64, usize) {
    // (major step seconds, minor divisions)
    let steps: [(f64, usize); 17] = [
        (2.0 / 30.0, 2),
        (5.0 / 30.0, 5),
        (10.0 / 30.0, 2),
        (0.5, 5),
        (1.0, 5),
        (2.0, 4),
        (5.0, 5),
        (10.0, 5),
        (15.0, 3),
        (30.0, 6),
        (60.0, 6),
        (120.0, 4),
        (300.0, 5),
        (600.0, 6),
        // löng verkefni (heil bíómynd) alveg út
        (1200.0, 4),
        (1800.0, 6),
        (3600.0, 6),
    ];
    for s in steps {
        if s.0 as f32 * zoom >= 90.0 {
            return s;
        }
    }
    (7200.0, 4)
}

fn ruler_label(t: f64, step: f64) -> String {
    let frames = (t * 30.0).round() as i64;
    let secs = frames / 30;
    let f = frames % 30;
    if step < 1.0 && f != 0 {
        format!("{f}f")
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }
}

pub fn timeline_panel(app: &mut App, ui: &mut egui::Ui) {
    let ctx = &ui.ctx().clone();
    let h: f32 = 372.0;
    egui::TopBottomPanel::bottom("cl_timeline")
        .resizable(true)
        .default_height(h.min(ui.available_height() * 0.42))
        .min_height(180.0)
        .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::same(0)))
        .show_inside(ui, |ui| {
            ui.expand_to_include_rect(ui.max_rect());
            toolbar(app, ui);
            tracks(app, ui, ctx);
        });
}

fn toolbar(app: &mut App, ui: &mut egui::Ui) {
    let bar = Rect::from_min_size(ui.max_rect().min, vec2(ui.max_rect().width(), 38.0));
    ui.painter().line_segment([bar.left_bottom(), bar.right_bottom()], Stroke::new(1.0, theme::LINE));
    let mut tb = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(10.0, 5.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let sel = app.selected.and_then(|s| app.project.clip(s).cloned());
    let sel_media = sel.as_ref().and_then(|c| c.media_id()).and_then(|m| app.project.media(m)).map(|m| m.kind);
    let has_sel = sel.is_some();
    if tool_button(&mut tb, "undo", tt("Undo (Ctrl+Z)"), !app.undo.is_empty(), false) {
        app.do_undo();
    }
    if tool_button(&mut tb, "redo", tt("Redo (Ctrl+Shift+Z)"), !app.redo.is_empty(), false) {
        app.do_redo();
    }
    tb.add_space(4.0);
    let (r, _) = tb.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
    tb.painter().rect_filled(r, 0.0, theme::LINE);
    tb.add_space(4.0);
    if tool_button(&mut tb, "split", tt("Split (Ctrl+B)"), true, false) {
        app.split_at_playhead();
    }
    if tool_button(&mut tb, "delete", tt("Delete (Del)"), has_sel, false) {
        app.delete_selected();
    }
    if tool_button(&mut tb, "freeze", tt("Freeze frame"), sel_media == Some(MediaKind::Video) || app.project.tracks[0].clips.iter().any(|c| c.contains(app.playhead)), false) {
        app.freeze_selected();
    }
    let can_rev = sel_media == Some(MediaKind::Video) && sel.as_ref().map(|c| c.freeze.is_none()).unwrap_or(false) || sel_media == Some(MediaKind::Audio);
    if tool_button(&mut tb, "reverse", tt("Reverse"), can_rev, sel.as_ref().map(|c| c.reverse).unwrap_or(false)) {
        app.modify_selected(|c| c.reverse = !c.reverse);
    }
    let visual = sel.as_ref().map(|c| !matches!(c.content, Content::Effect { .. }) && sel_media != Some(MediaKind::Audio)).unwrap_or(false);
    if tool_button(&mut tb, "mirror", tt("Mirror"), visual, sel.as_ref().map(|c| c.tf.mirror).unwrap_or(false)) {
        app.modify_selected(|c| c.tf.mirror = !c.tf.mirror);
    }
    if tool_button(&mut tb, "rotate", tt("Rotate 90°"), visual, false) {
        app.modify_selected(|c| c.tf.rotation = ((c.tf.rotation + 90.0 + 180.0).rem_euclid(360.0)) - 180.0);
    }
    // right side
    let mut right = ui.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(10.0, 5.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    // Lengst út (sleðinn vinstra megin, − eða Alt + skrunhjól) sést öll tímalínan.
    if tool_button(&mut right, "fit", tt("Fit timeline to window"), true, false) {
        app.zoom = app.min_zoom;
        app.scroll_x = 0.0;
    }
    if tool_button(&mut right, "zoom_in", tt("Zoom in (Ctrl+=)"), true, false) {
        app.zoom_by(1.25);
    }
    let max_zoom = 600f32.max(app.min_zoom);
    let mut lz = app.zoom.clamp(app.min_zoom, max_zoom).ln();
    let before = lz;
    right.add(egui::Slider::new(&mut lz, app.min_zoom.ln()..=max_zoom.ln()).show_value(false));
    if lz != before {
        app.zoom = lz.exp();
        app.zoom_by(1.0);
    }
    if tool_button(&mut right, "zoom_out", tt("Zoom out (Ctrl+-)"), true, false) {
        app.zoom_by(1.0 / 1.25);
    }
    right.add_space(6.0);
    if tool_button(&mut right, "snap", if app.snapping { tt("Auto snapping: on") } else { tt("Auto snapping: off") }, true, app.snapping) {
        app.snapping = !app.snapping;
    }
    let mag = app.project.main_magnet;
    if tool_button(&mut right, "magnet", if mag { tt("Main track magnet: on") } else { tt("Main track magnet: off") }, true, mag) {
        app.checkpoint();
        app.project.main_magnet = !mag;
        app.project.pack_main();
    }
}

struct Row {
    track: usize,
    top: f32,
    h: f32,
}

fn tracks(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    let full = ui.max_rect();
    let area = Rect::from_min_max(pos2(full.left(), full.top() + 38.0), full.max);
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 0.0, theme::PANEL_DARK);
    let ruler = Rect::from_min_max(pos2(area.left() + HEADER_W, area.top()), pos2(area.right(), area.top() + RULER_H));
    // neðst: skrunstika yfir alla lengd verkefnisins
    let body = Rect::from_min_max(pos2(area.left(), ruler.bottom()), pos2(area.right(), area.bottom() - SCROLLBAR_H));
    let lane_left = area.left() + HEADER_W;
    let bar = Rect::from_min_max(pos2(lane_left, area.bottom() - SCROLLBAR_H), area.max);
    let zoom = app.zoom;
    let x_of = |t: f64, sx: f32| lane_left + 12.0 + t as f32 * zoom - sx;
    // hversu langt má skruna: til enda verkefnisins og hálfan glugga í viðbót
    let view_w = (area.right() - lane_left).max(1.0);
    // Minnsti aðdráttur = öll tímalínan kemst fyrir (með smá spássíu); tómt verkefni: 10 sek.
    let fit = ((view_w - 12.0 - 28.0).max(60.0) / app.project.duration().max(10.0) as f32).min(600.0);
    app.min_zoom = fit;
    if app.zoom < fit {
        app.zoom = fit;
        app.scroll_x = 0.0;
    }
    // (alveg út er ekkert auka pláss aftast: skrunstikan fyllir þá alla breiddina)
    let at_min = zoom <= app.min_zoom * 1.001;
    let content_w = app.project.duration() as f32 * zoom + 12.0 + if at_min { 0.0 } else { view_w * 0.5 };
    let max_scroll = (content_w - view_w).max(0.0);

    // input: wheel
    let resp = ui.interact(area, ui.id().with("tl"), Sense::click_and_drag());
    let hovered = ctx.pointer_hover_pos().map(|p| area.contains(p)).unwrap_or(false);
    let order = display_order(&app.project);
    let content_h: f32 = order.iter().map(|&i| row_height(app.project.tracks[i].kind) + 6.0).sum::<f32>() + 16.0;
    let avail_h = body.height();
    if hovered {
        let (delta, raw, cmd, shift, alt, zd) = ctx.input(|i| (i.smooth_scroll_delta, i.raw_scroll_delta, i.modifiers.command, i.modifiers.shift, i.modifiers.alt, i.zoom_delta()));
        // Alt + skrunhjól (eða Ctrl + skrunhjól) = þysja inn / út, miðað við staðinn undir músinni
        let wheel = if raw.y != 0.0 { raw.y } else { raw.x };
        let zoom_key = alt || cmd;
        let delta = if zoom_key { egui::Vec2::ZERO } else { delta };
        let factor = if zoom_key && wheel != 0.0 {
            1.0025f32.powf(wheel)
        } else if (zd - 1.0).abs() > 1e-4 {
            zd
        } else {
            1.0
        };
        if factor != 1.0 {
            let old = app.zoom;
            app.zoom = (app.zoom * factor).clamp(app.min_zoom, 600f32.max(app.min_zoom));
            if let Some(p) = ctx.pointer_hover_pos() {
                let t = (p.x - lane_left - 12.0 + app.scroll_x) / old;
                app.scroll_x = (t * app.zoom - (p.x - lane_left - 12.0)).max(0.0);
            }
            // alveg út: allt sést, frá byrjun
            app.zoom_by(1.0);
        } else if shift || content_h <= avail_h {
            app.scroll_x = (app.scroll_x - delta.y - delta.x).max(0.0);
        } else {
            app.scroll_y = (app.scroll_y - delta.y).clamp(0.0, (content_h - avail_h).max(0.0));
            app.scroll_x = (app.scroll_x - delta.x).max(0.0);
        }
    }
    if content_h <= avail_h {
        app.scroll_y = 0.0;
    }
    // Alveg út: öll tímalínan sést, svo það er ekkert til hliðar að skruna að.
    if app.zoom <= app.min_zoom * 1.001 {
        app.scroll_x = 0.0;
    }
    // follow the playhead while playing
    if app.playing {
        let x = x_of(app.playhead, app.scroll_x);
        if x > area.right() - 40.0 {
            app.scroll_x += x - (lane_left + 60.0);
        }
    }
    // Dregið að brún (spilunarlínan, klippa eða endi hennar): tímalínan skrunar sjálf í þá
    // átt, hraðar eftir því sem músin er nær brúninni eða út fyrir hana.
    let dragging = matches!(app.drag, Drag::Scrub | Drag::Move { .. } | Drag::TrimL { .. } | Drag::TrimR { .. }) && ctx.input(|i| i.pointer.primary_down());
    if dragging {
        if let Some(p) = ctx.pointer_latest_pos() {
            let right = area.right() - AUTOSCROLL_EDGE;
            let left = lane_left + AUTOSCROLL_EDGE;
            if p.x > right {
                app.scroll_x += ((p.x - right) * 0.35).clamp(3.0, 60.0);
                ctx.request_repaint();
            } else if p.x < left && app.scroll_x > 0.0 {
                app.scroll_x -= ((left - p.x) * 0.35).clamp(3.0, 60.0);
                ctx.request_repaint();
            }
        }
    }
    // skrunstikan: dragðu hnúðinn, eða smelltu á stikuna til að stökkva þangað
    let show_bar = max_scroll > 1.0;
    let thumb_w = (bar.width() * view_w / content_w.max(view_w)).clamp(30.0, bar.width());
    let track_room = (bar.width() - thumb_w).max(1.0);
    let bar_resp = ui.interact(bar, ui.id().with("tl_scrollbar"), Sense::click_and_drag());
    if show_bar {
        if let Some(p) = bar_resp.interact_pointer_pos() {
            if bar_resp.drag_started() || bar_resp.clicked() {
                let thumb_x = bar.left() + track_room * (app.scroll_x / max_scroll).clamp(0.0, 1.0);
                let on_thumb = p.x >= thumb_x && p.x <= thumb_x + thumb_w;
                // smellt utan hnúðsins: hann miðjast þar
                let grab = if on_thumb { p.x - thumb_x } else { thumb_w / 2.0 };
                ui.data_mut(|d| d.insert_temp(ui.id().with("tl_scroll_grab"), grab));
            }
            if bar_resp.dragged() || bar_resp.clicked() || bar_resp.drag_started() {
                let grab: f32 = ui.data(|d| d.get_temp(ui.id().with("tl_scroll_grab"))).unwrap_or(thumb_w / 2.0);
                app.scroll_x = ((p.x - grab - bar.left()) / track_room).clamp(0.0, 1.0) * max_scroll;
            }
        }
    }
    // á meðan klippa er dregin má fara aðeins fram yfir endann (til að setja hana aftar)
    let limit = if dragging { max_scroll + view_w } else { max_scroll };
    app.scroll_x = app.scroll_x.clamp(0.0, limit);
    let sx = app.scroll_x;
    let t_of = |x: f32| ((x - lane_left - 12.0 + sx) / zoom) as f64;

    // rows (centred when there's room)
    let mut y = if content_h < avail_h { body.top() + (avail_h - content_h) / 2.0 + 8.0 } else { body.top() + 8.0 - app.scroll_y };
    let mut rows = vec![];
    for &ti in &order {
        let h = row_height(app.project.tracks[ti].kind);
        rows.push(Row { track: ti, top: y, h });
        y += h + 6.0;
    }

    // ---------- ruler
    painter.rect_filled(Rect::from_min_max(area.min, pos2(area.right(), ruler.bottom())), 0.0, theme::PANEL_DARK);
    let (step, minor) = ruler_step(zoom);
    let t0 = t_of(ruler.left()).max(0.0);
    let t1 = t_of(ruler.right());
    let mut k = (t0 / step).floor() as i64;
    let rp = painter.with_clip_rect(ruler);
    while (k as f64) * step <= t1 {
        let t = k as f64 * step;
        let x = x_of(t, sx);
        rp.line_segment([pos2(x, ruler.bottom() - 9.0), pos2(x, ruler.bottom())], Stroke::new(1.0, theme::TEXT_FAINT));
        rp.text(pos2(x + 4.0, ruler.top() + 9.0), egui::Align2::LEFT_CENTER, ruler_label(t, step), egui::FontId::proportional(10.0), theme::TEXT_FAINT);
        for m in 1..minor {
            let xm = x_of(t + step * m as f64 / minor as f64, sx);
            rp.line_segment([pos2(xm, ruler.bottom() - 4.0), pos2(xm, ruler.bottom())], Stroke::new(1.0, theme::TEXT_FAINT.linear_multiply(0.6)));
        }
        k += 1;
    }

    // ---------- rows and clips
    let lanes = Rect::from_min_max(pos2(lane_left, body.top()), body.max);
    let lp = painter.with_clip_rect(lanes);
    let hp = painter.with_clip_rect(Rect::from_min_max(body.min, pos2(lane_left, body.bottom())));
    let selected = app.selected;
    let project = app.project.clone();
    for row in &rows {
        let tr = &project.tracks[row.track];
        let r = Rect::from_min_max(pos2(lane_left, row.top), pos2(area.right(), row.top + row.h));
        if tr.kind == TrackKind::Main {
            lp.rect_filled(r, 0.0, theme::PANEL_DARK);
        }
        // header
        let hr = Rect::from_min_max(pos2(area.left(), row.top), pos2(lane_left - 4.0, row.top + row.h));
        draw_header(app, ui, &hp, hr, row.track, tr);
        for (ci, c) in tr.clips.iter().enumerate() {
            let x0 = x_of(c.start, sx);
            let x1 = x_of(c.end(), sx);
            if x1 < lanes.left() || x0 > lanes.right() {
                continue;
            }
            let cr = Rect::from_min_max(pos2(x0, row.top), pos2(x1.max(x0 + 2.0), row.top + row.h));
            draw_clip(app, ctx, &lp, cr, tr.kind, c, selected == Some(c.id), tr.muted || tr.hidden);
            if c.transition_in.is_some() && ci > 0 {
                let m = pos2(x0, row.top + row.h / 2.0);
                let d = Rect::from_center_size(m, vec2(16.0, 16.0));
                lp.rect_filled(d, 3.0, Color32::from_rgb(0xf2, 0xf2, 0xf2));
                lp.add(Shape::convex_polygon(vec![d.left_top() + vec2(4.0, 4.0), d.center(), d.left_bottom() + vec2(4.0, -4.0)], theme::TRACK_VIDEO, Stroke::NONE));
                lp.add(Shape::convex_polygon(vec![d.right_top() + vec2(-4.0, 4.0), d.right_bottom() + vec2(-4.0, -4.0), d.center()], theme::TRACK_VIDEO, Stroke::NONE));
            }
        }
        if tr.kind == TrackKind::Main && tr.clips.is_empty() {
            lp.text(r.center(), egui::Align2::CENTER_CENTER, tt("Drag media here to start creating"), egui::FontId::proportional(12.0), theme::TEXT_FAINT);
            lp.rect_stroke(r.shrink2(vec2(8.0, 4.0)), 6.0, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        }
    }

    // ---------- interaction
    let pointer = ctx.pointer_latest_pos();
    let hit_clip = |p: egui::Pos2| -> Option<(u64, i8)> {
        for row in &rows {
            if p.y < row.top || p.y > row.top + row.h {
                continue;
            }
            for c in &project.tracks[row.track].clips {
                let x0 = x_of(c.start, sx);
                let x1 = x_of(c.end(), sx);
                if p.x >= x0 - 2.0 && p.x <= x1 + 2.0 {
                    let edge = if p.x - x0 < EDGE.min((x1 - x0) / 3.0) {
                        -1
                    } else if x1 - p.x < EDGE.min((x1 - x0) / 3.0) {
                        1
                    } else {
                        0
                    };
                    return Some((c.id, edge));
                }
            }
        }
        None
    };
    // cursor hint
    if let Some(p) = pointer {
        if lanes.contains(p) && matches!(app.drag, Drag::None) {
            if let Some((_, e)) = hit_clip(p) {
                if e != 0 {
                    ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
            }
        }
    }
    if resp.drag_started() {
        if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
            if p.y < ruler.bottom() || p.x < lane_left {
                if p.x >= lane_left {
                    app.drag = Drag::Scrub;
                }
            } else if let Some((id, edge)) = hit_clip(p) {
                app.selected = Some(id);
                app.begin_gesture();
                let c = app.project.clip(id).cloned().unwrap();
                let from_track = app.project.track_of(id).map(|t| t.id).unwrap_or(0);
                app.drag = match edge {
                    -1 => Drag::TrimL { clip: id, start: c.start, dur: c.dur, src_in: c.src_in },
                    1 => Drag::TrimR { clip: id, dur: c.dur },
                    _ => Drag::Move { clip: id, grab: t_of(p.x) - c.start, from_track, target_row: None, new_track: None },
                };
            } else {
                app.drag = Drag::Scrub;
            }
        }
    }
    if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            if p.x >= lane_left {
                if p.y < ruler.bottom() {
                    app.seek(t_of(p.x));
                } else if let Some((id, _)) = hit_clip(p) {
                    app.selected = Some(id);
                    app.insp_tab = 0;
                } else {
                    app.selected = None;
                    app.seek(t_of(p.x));
                }
            }
        }
    }
    let down = ctx.input(|i| i.pointer.primary_down());
    let mut snap_line: Option<f64> = None;
    // snap helper
    let snap_points: Vec<f64> = {
        let ignore = match &app.drag {
            Drag::Move { clip, .. } | Drag::TrimL { clip, .. } | Drag::TrimR { clip, .. } => *clip,
            _ => 0,
        };
        let mut v = vec![0.0, app.playhead];
        for t in &app.project.tracks {
            for c in &t.clips {
                if c.id != ignore {
                    v.push(c.start);
                    v.push(c.end());
                }
            }
        }
        v
    };
    let snapping = app.snapping;
    let snap = |t: f64, line: &mut Option<f64>| -> f64 {
        if !snapping {
            return t;
        }
        let thr = 8.0 / zoom as f64;
        let mut best = (thr, t);
        for &s in &snap_points {
            let d = (s - t).abs();
            if d < best.0 {
                best = (d, s);
            }
        }
        if best.1 != t {
            *line = Some(best.1);
        }
        best.1
    };
    if let Some(p) = pointer {
        match app.drag {
            Drag::Scrub => {
                if down {
                    app.seek(t_of(p.x.max(lane_left + 12.0)));
                }
            }
            Drag::TrimL { clip, start, dur, src_in } => {
                if down {
                    let (ti, ci) = app.project.find_clip(clip).unwrap_or((0, 0));
                    let c = app.project.tracks[ti].clips[ci].clone();
                    let m = c.media_id().and_then(|id| app.project.media(id)).cloned();
                    let mut ns = snap(t_of(p.x), &mut snap_line);
                    // limits
                    let mut min_start = 0.0f64;
                    if let Some(m) = &m {
                        if matches!(m.kind, MediaKind::Video | MediaKind::Audio) && c.freeze.is_none() {
                            let room = if c.reverse { (m.duration - (src_in + dur * c.speed)).max(0.0) } else { src_in };
                            min_start = min_start.max(start - room / c.speed);
                        }
                    }
                    let track = &app.project.tracks[ti];
                    if !(track.kind == TrackKind::Main && app.project.main_magnet) {
                        if let Some(prev) = track.clips.iter().filter(|o| o.id != clip && o.end() <= start + 1e-6).map(|o| o.end()).reduce(f64::max) {
                            min_start = min_start.max(prev);
                        }
                    }
                    ns = ns.clamp(min_start, start + dur - MIN_CLIP);
                    let delta = ns - start;
                    let c = &mut app.project.tracks[ti].clips[ci];
                    c.start = ns;
                    c.dur = dur - delta;
                    if !c.reverse {
                        c.src_in = (src_in + delta * c.speed).max(0.0);
                    }
                    if track_is_main_magnet(app, ti) {
                        app.project.pack_main();
                    }
                }
            }
            Drag::TrimR { clip, dur } => {
                if down {
                    let (ti, ci) = app.project.find_clip(clip).unwrap_or((0, 0));
                    let c = app.project.tracks[ti].clips[ci].clone();
                    let m = c.media_id().and_then(|id| app.project.media(id)).cloned();
                    let ne = snap(t_of(p.x), &mut snap_line);
                    let mut max_dur = f64::MAX;
                    if let Some(m) = &m {
                        if matches!(m.kind, MediaKind::Video | MediaKind::Audio) && c.freeze.is_none() {
                            max_dur = if c.reverse { dur + c.src_in / c.speed } else { (m.duration - c.src_in) / c.speed };
                        }
                    }
                    let track = &app.project.tracks[ti];
                    if !(track.kind == TrackKind::Main && app.project.main_magnet) {
                        if let Some(next) = track.clips.iter().filter(|o| o.id != clip && o.start >= c.end() - 1e-6).map(|o| o.start).reduce(f64::min) {
                            max_dur = max_dur.min(next - c.start);
                        }
                    }
                    let nd = (ne - c.start).clamp(MIN_CLIP, max_dur.max(MIN_CLIP));
                    let cm = &mut app.project.tracks[ti].clips[ci];
                    if cm.reverse && cm.freeze.is_none() {
                        cm.src_in = (cm.src_in - (nd - cm.dur) * cm.speed).max(0.0);
                    }
                    cm.dur = nd;
                    if track_is_main_magnet(app, ti) {
                        app.project.pack_main();
                    }
                }
            }
            Drag::Move { clip, grab, .. } => {
                if down {
                    let Some((ti, ci)) = app.project.find_clip(clip) else { app.drag = Drag::None; return };
                    let c = app.project.tracks[ti].clips[ci].clone();
                    let raw = (t_of(p.x) - grab).max(0.0);
                    // snap either edge
                    let mut l1 = None;
                    let s1 = snap(raw, &mut l1);
                    let mut l2 = None;
                    let s2 = snap(raw + c.dur, &mut l2) - c.dur;
                    let ns = if l1.is_some() {
                        snap_line = l1;
                        s1
                    } else if l2.is_some() {
                        snap_line = l2;
                        s2
                    } else {
                        raw
                    }
                    .max(0.0);
                    // which row is under the pointer?
                    let row = rows.iter().find(|r| p.y >= r.top - 3.0 && p.y <= r.top + r.h + 3.0).map(|r| r.track);
                    let kind = app.project.tracks[ti].kind;
                    let compatible = |k: TrackKind| -> bool {
                        if kind.is_visual_media() {
                            k.is_visual_media()
                        } else {
                            k == kind
                        }
                    };
                    let mut dest = ti;
                    if let Some(r) = row {
                        if r != ti && compatible(app.project.tracks[r].kind) {
                            let t = &app.project.tracks[r];
                            if t.kind == TrackKind::Main && app.project.main_magnet || t.fits(ns, ns + c.dur, clip) {
                                dest = r;
                            }
                        }
                    }
                    let main_mag = app.project.tracks[dest].kind == TrackKind::Main && app.project.main_magnet;
                    if dest != ti {
                        let mut moved = app.project.tracks[ti].clips.remove(ci);
                        moved.start = ns;
                        if app.project.tracks[dest].kind != TrackKind::Main {
                            moved.transition_in = None;
                        }
                        app.project.tracks[dest].clips.push(moved);
                        if app.project.tracks[ti].kind == TrackKind::Main {
                            // close the gap now
                            let keep_drag = app.project.clone();
                            let _ = keep_drag;
                            app.project.pack_main();
                        }
                    } else if main_mag || app.project.tracks[ti].fits(ns, ns + c.dur, clip) {
                        app.project.tracks[ti].clips[ci].start = ns;
                    }
                }
            }
            _ => {}
        }
    }
    if !down && !matches!(app.drag, Drag::None | Drag::PreviewMove { .. } | Drag::PreviewScale { .. }) {
        let was_move = matches!(app.drag, Drag::Move { .. });
        app.drag = Drag::None;
        if was_move {
            app.project.pack_main();
        }
        app.end_gesture();
    }

    // media dropped from the left panel
    if let Some(mid) = app.media_drag {
        if let Some(p) = pointer {
            if lanes.contains(p) {
                let t = t_of(p.x).max(0.0);
                let main_row = rows.iter().find(|r| r.track == 0).map(|r| (r.top, r.h)).unwrap_or((0.0, 0.0));
                let kind = app.project.media(mid).map(|m| m.kind);
                let target = if kind == Some(MediaKind::Audio) {
                    TrackKind::Audio
                } else if p.y < main_row.0 - 2.0 {
                    TrackKind::Overlay
                } else {
                    TrackKind::Main
                };
                // drop marker
                let x = x_of(t, sx);
                lp.line_segment([pos2(x, body.top()), pos2(x, body.bottom())], Stroke::new(2.0, theme::ACCENT));
                if ctx.input(|i| i.pointer.primary_released()) {
                    app.add_media_to_timeline(mid, Some(t), Some(target));
                }
            }
        }
    }

    // Myndband (eða mynd/hljóð) dregið úr safninu lengst til vinstri: fer þangað sem því er sleppt
    if let Some(lib) = egui::DragAndDrop::payload::<crate::edit::LibDrag>(ctx) {
        use crate::cutline::media::{ext_of, AUDIO_EXT, IMAGE_EXT, VIDEO_EXT};
        let e = ext_of(&lib.0);
        let audio = AUDIO_EXT.contains(&e.as_str());
        let usable = audio || VIDEO_EXT.contains(&e.as_str()) || IMAGE_EXT.contains(&e.as_str()) || crate::media::is_reviewable(&lib.0);
        if let Some(p) = pointer.filter(|p| lanes.contains(*p) && usable) {
            let t = t_of(p.x).max(0.0);
            let main_row = rows.iter().find(|r| app.project.tracks[r.track].kind == TrackKind::Main).map(|r| (r.top, r.h)).unwrap_or((0.0, 0.0));
            let target = if audio {
                TrackKind::Audio
            } else if p.y < main_row.0 - 2.0 {
                TrackKind::Overlay
            } else {
                TrackKind::Main
            };
            let x = x_of(t, sx);
            lp.line_segment([pos2(x, body.top()), pos2(x, body.bottom())], Stroke::new(2.0, theme::ACCENT));
            ctx.request_repaint();
            if ctx.input(|i| i.pointer.primary_released()) {
                if let Some(d) = egui::DragAndDrop::take_payload::<crate::edit::LibDrag>(ctx) {
                    app.import_and_place_at(d.0.clone(), t, target);
                }
            }
        }
    }
    // snap guide
    if let Some(t) = snap_line {
        let x = x_of(t, sx);
        lp.line_segment([pos2(x, body.top()), pos2(x, body.bottom())], Stroke::new(1.0, theme::ACCENT));
    }
    // playhead
    let px = x_of(app.playhead, sx);
    if px >= lane_left && px <= area.right() {
        painter.line_segment([pos2(px, ruler.top() + 6.0), pos2(px, body.bottom())], Stroke::new(1.0, Color32::WHITE));
        let hr = Rect::from_center_size(pos2(px, ruler.top() + 9.0), vec2(10.0, 12.0));
        painter.add(Shape::convex_polygon(
            vec![hr.left_top(), hr.right_top(), pos2(hr.right(), hr.bottom() - 4.0), pos2(hr.center().x, hr.bottom()), pos2(hr.left(), hr.bottom() - 4.0)],
            Color32::WHITE,
            Stroke::NONE,
        ));
    }
    // header divider
    painter.line_segment([pos2(lane_left - 1.0, area.top()), pos2(lane_left - 1.0, area.bottom())], Stroke::new(1.0, theme::LINE));

    // ---------- skrunstikan (teiknuð síðast svo ekkert hylji hana)
    if show_bar {
        let bp = painter.with_clip_rect(bar);
        bp.rect_filled(bar, 0.0, theme::PANEL_DARK);
        bp.rect_filled(bar.shrink2(vec2(4.0, 3.0)), 5.0, theme::PANEL);
        let thumb_x = bar.left() + track_room * (sx / max_scroll.max(1.0)).clamp(0.0, 1.0);
        let thumb = Rect::from_min_max(pos2(thumb_x, bar.top() + 3.0), pos2(thumb_x + thumb_w, bar.bottom() - 3.0));
        let hot = bar_resp.hovered() || bar_resp.dragged();
        let col = if hot { Color32::from_rgb(0x8A, 0x92, 0x9E) } else { Color32::from_rgb(0x5E, 0x66, 0x72) };
        bp.rect_filled(thumb, 5.0, col);
        // spilunarlínan sýnd sem lítið merki á stikunni
        let total = (content_w - 12.0).max(1.0);
        let px = bar.left() + bar.width() * ((app.playhead as f32 * zoom) / total).clamp(0.0, 1.0);
        bp.line_segment([pos2(px, bar.top() + 1.0), pos2(px, bar.bottom() - 1.0)], Stroke::new(2.0, theme::ACCENT));
    }
}

fn track_is_main_magnet(app: &App, ti: usize) -> bool {
    app.project.tracks[ti].kind == TrackKind::Main && app.project.main_magnet
}

fn draw_header(app: &mut App, ui: &mut egui::Ui, p: &egui::Painter, r: Rect, ti: usize, tr: &Track) {
    let mut x = r.left() + 8.0;
    let cy = r.center().y;
    let toggles: Vec<&str> = match tr.kind {
        TrackKind::Main | TrackKind::Overlay => vec!["eye", "sound"],
        TrackKind::Audio => vec!["sound"],
        _ => vec!["eye"],
    };
    for name in toggles {
        let br = Rect::from_center_size(pos2(x + 9.0, cy), vec2(20.0, 20.0));
        let resp = ui.interact(br, ui.id().with(("hdr", tr.id, name)), Sense::click());
        let off = if name == "eye" { tr.hidden } else { tr.muted };
        let icon = match (name, off) {
            ("eye", false) => "eye",
            ("eye", true) => "eye_off",
            (_, false) => "sound",
            _ => "sound_off",
        };
        let col = if resp.hovered() { Color32::WHITE } else { theme::TEXT_DIM };
        icons::draw(p, br.shrink(4.0), icon, col);
        let tip = if name == "eye" { tt("Hide track") } else { tt("Mute track") };
        let tip = if tr.name.is_empty() { tip.to_string() } else { format!("{} – {tip}", tr.name) };
        if resp.on_hover_text(tip).clicked() {
            app.checkpoint();
            let t = &mut app.project.tracks[ti];
            if name == "eye" {
                t.hidden = !t.hidden;
            } else {
                t.muted = !t.muted;
            }
        }
        x += 22.0;
    }
    // nafn lagsins (t.d. „Íslenska“) við hlið hnappanna
    if !tr.name.is_empty() && r.right() - x > 18.0 {
        let short = crate::tracks::short_label(&tr.name);
        let g = p.layout_no_wrap(short, egui::FontId::proportional(9.5), theme::TEXT_DIM);
        let room = r.right() - x - 2.0;
        if g.size().x <= room {
            p.galley(pos2(x + 2.0, cy - g.size().y / 2.0), g, theme::TEXT_DIM);
        }
    }
    if tr.kind == TrackKind::Main {
        // "Cover" box at the start of the main track
        let cr = Rect::from_min_max(pos2(r.right() - 26.0, r.top() + 6.0), pos2(r.right() - 2.0, r.bottom() - 6.0));
        if r.width() > 60.0 {
            p.rect_filled(cr, 3.0, theme::CARD);
            p.text(cr.center(), egui::Align2::CENTER_CENTER, tt("Cover"), egui::FontId::proportional(8.0), theme::TEXT_DIM);
        }
    }
}

fn still_texture(app: &mut App, ctx: &egui::Context, mid: u64) -> Option<egui::TextureId> {
    let raw = app.stills.get(&mid).cloned()?;
    let name = format!("still{mid}");
    Some(app.ui_texture(ctx, &name, || {
        // small copy for thumbnails
        let img = image::RgbaImage::from_raw(raw.w as u32, raw.h as u32, raw.px.clone()).unwrap();
        let t = image::imageops::thumbnail(&img, 192, (192 * raw.h / raw.w.max(1)) as u32);
        raster::Rgba { w: t.width() as usize, h: t.height() as usize, px: t.into_raw() }
    }))
}

pub fn media_thumb(app: &mut App, ctx: &egui::Context, mid: u64, frac: f64) -> Option<(egui::TextureId, f32)> {
    let m = app.project.media(mid)?.clone();
    match m.kind {
        MediaKind::Image => {
            let id = still_texture(app, ctx, mid)?;
            Some((id, m.width as f32 / m.height.max(1) as f32))
        }
        MediaKind::Video => {
            let th = app.thumbs.get(&mid)?;
            if th.is_empty() {
                return None;
            }
            let i = ((frac * th.len() as f64) as usize).min(th.len() - 1);
            let s = th[i].size();
            Some((th[i].id(), s[0] as f32 / s[1].max(1) as f32))
        }
        MediaKind::Audio => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_clip(app: &mut App, ctx: &egui::Context, p: &egui::Painter, r: Rect, kind: TrackKind, c: &Clip, selected: bool, dim: bool) {
    let col = clip_color(kind, c);
    p.rect_filled(r, 4.0, col);
    let inner = p.with_clip_rect(r.shrink(1.0).intersect(p.clip_rect()));
    let media = c.media_id().and_then(|id| app.project.media(id)).cloned();
    let mut label = String::new();
    match &c.content {
        Content::Media { media: mid } => {
            if let Some(m) = &media {
                label = m.name.clone();
                if matches!(m.kind, MediaKind::Video | MediaKind::Image) {
                    // filmstrip
                    let strip_h = if m.has_audio && m.kind == MediaKind::Video && kind != TrackKind::Audio { r.height() - 14.0 } else { r.height() };
                    let tile_h = strip_h;
                    if let Some((_, aspect)) = media_thumb(app, ctx, *mid, 0.0) {
                        let tile_w = (tile_h * aspect).max(8.0);
                        let mut x = r.left();
                        let vis = p.clip_rect();
                        while x < r.right() {
                            if x + tile_w >= vis.left() && x <= vis.right() {
                                let t = c.start + ((x - r.left()) / app.zoom) as f64;
                                let src = c.src_time(t);
                                let frac = if m.duration > 0.0 { src / m.duration } else { 0.0 };
                                if let Some((tex, _)) = media_thumb(app, ctx, *mid, frac) {
                                    let tr = Rect::from_min_size(pos2(x, r.top()), vec2(tile_w, tile_h));
                                    inner.image(tex, tr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                }
                            }
                            x += tile_w;
                        }
                    }
                    if strip_h < r.height() {
                        let wr = Rect::from_min_max(pos2(r.left(), r.top() + strip_h), r.max);
                        inner.rect_filled(wr, 0.0, theme::TRACK_AUDIO);
                        draw_wave(app, &inner, wr, c, m.id, theme::WAVE);
                    }
                } else {
                    draw_wave(app, &inner, r, c, m.id, theme::WAVE);
                }
            }
        }
        Content::Text(s) => label = format!("T  {}", s.text.lines().next().unwrap_or("")),
        Content::Sticker { shape, .. } => label = format!("★  {}", shape.name()),
        Content::Effect { kind, .. } => label = format!("✦  {}", kind.name()),
    }
    // label chip
    let mut badges = vec![];
    if (c.speed - 1.0).abs() > 1e-3 {
        badges.push(format!("{:.1}x", c.speed));
    }
    if c.reverse {
        badges.push(tt("Reversed").into());
    }
    if c.freeze.is_some() {
        badges.push(tt("Freeze").into());
        label = tt("Freeze frame").into();
    }
    if c.muted && media.as_ref().map(|m| m.has_audio).unwrap_or(false) {
        badges.push(tt("Muted").into());
    }
    if c.filter.is_some() || !c.adjust.is_neutral() {
        badges.push(c.filter.map(|f| f.kind.name().to_string()).unwrap_or(tt("Adjusted").into()));
    }
    let dur = format!("{:.1}s", c.dur);
    let text = if badges.is_empty() { format!("{label}  {dur}") } else { format!("{}  {label}  {dur}", badges.join(" · ")) };
    let small = r.height() < 40.0;
    let font = egui::FontId::proportional(10.5);
    let galley = ctx.fonts(|f| f.layout_no_wrap(text, font, Color32::WHITE));
    if small {
        inner.galley(pos2(r.left() + 6.0, r.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
    } else {
        let chip = Rect::from_min_size(pos2(r.left() + 3.0, r.top() + 3.0), galley.size() + vec2(8.0, 2.0));
        inner.rect_filled(chip, 3.0, Color32::from_black_alpha(120));
        inner.galley(chip.min + vec2(4.0, 1.0), galley, Color32::WHITE);
    }
    if dim {
        p.rect_filled(r, 4.0, Color32::from_black_alpha(140));
    }
    if selected {
        p.rect_stroke(r, 4.0, Stroke::new(2.0, Color32::WHITE), StrokeKind::Inside);
        let hl = Rect::from_min_max(r.left_top(), pos2(r.left() + 6.0, r.bottom()));
        let hr = Rect::from_min_max(pos2(r.right() - 6.0, r.top()), r.right_bottom());
        p.rect_filled(hl, 3.0, Color32::WHITE);
        p.rect_filled(hr, 3.0, Color32::WHITE);
        for h in [hl, hr] {
            p.line_segment([h.center() - vec2(0.0, 5.0), h.center() + vec2(0.0, 5.0)], Stroke::new(1.0, Color32::from_gray(90)));
        }
    } else {
        p.rect_stroke(r, 4.0, Stroke::new(1.0, Color32::from_black_alpha(160)), StrokeKind::Inside);
    }
}

fn draw_wave(app: &App, p: &egui::Painter, r: Rect, c: &Clip, mid: u64, col: Color32) {
    let Some(w) = app.waves.get(&mid) else { return };
    if w.is_empty() {
        return;
    }
    let vis = p.clip_rect().intersect(r);
    let gain = 10f32.powf(c.volume_db / 20.0);
    let mid_y = r.center().y;
    let mut x = vis.left().floor();
    while x < vis.right() {
        let t = c.start + ((x - r.left()) / app.zoom) as f64;
        let src = c.src_time(t);
        let i = (src * 50.0) as usize;
        let v = w.get(i).copied().unwrap_or(0.0) * gain;
        let hh = (v.min(1.0) * (r.height() / 2.0 - 2.0)).max(0.5);
        p.line_segment([pos2(x, mid_y - hh), pos2(x, mid_y + hh)], Stroke::new(1.0, col));
        x += 2.0;
    }
    let _ = Arc::new(0);
}
