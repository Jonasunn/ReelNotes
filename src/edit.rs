//! Klippa: einföld klipping. Myndbönd eru sett í röð á tímalínu, klippt til (stytt í
//! endana eða skorin í tvennt) og svo flutt út í eina skrá með ffmpeg.
//!
//! Allt er reiknað í sekúndum svo myndbönd með ólíkan rammahraða passi saman.

use crate::app::*;
use crate::audio::AudioOut;
use crate::egui;
use crate::i18n::t;
use crate::media::{command, probe, Decoder, MediaInfo, Tools};
use crate::tf;
use egui::{Align2, Color32, CornerRadius, FontId, Key, Modifiers, Pos2, Rect, Sense, Stroke as Line, StrokeKind, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Stysta lengd á klippu (sekúndur).
const MIN_CLIP: f64 = 0.1;
/// Hæð tímalínusvæðisins neðst (stýrihnappar + kvarði + klippur).
const TIMELINE_H: f32 = 196.0;
const EDGE_PX: f32 = 7.0;
const CLIP_COLOURS: [Color32; 4] = [
    Color32::from_rgb(0x2F, 0x5D, 0x86),
    Color32::from_rgb(0x2E, 0x6B, 0x5E),
    Color32::from_rgb(0x5E, 0x4B, 0x86),
    Color32::from_rgb(0x7A, 0x55, 0x2E),
];

/// Það sem dregið er úr safninu yfir á tímalínuna.
#[derive(Clone)]
pub struct LibDrag(pub PathBuf);

#[derive(Clone)]
pub struct Clip {
    pub id: u64,
    pub path: PathBuf,
    pub info: Option<MediaInfo>,
    pub src_in: f64,
    pub src_out: f64,
}

impl Clip {
    pub fn dur(&self) -> f64 {
        (self.src_out - self.src_in).max(0.0)
    }
    fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    }
    fn fps(&self) -> f64 {
        self.info.as_ref().map(|i| i.fps).unwrap_or(25.0)
    }
}

#[derive(Serialize, Deserialize)]
struct ClipSave {
    path: PathBuf,
    src_in: f64,
    src_out: f64,
}

enum ClipDrag {
    Move { id: u64, grab_dx: f32 },
    TrimIn { id: u64, start: f64, x0: f32 },
    TrimOut { id: u64, start: f64, x0: f32 },
    Scrub,
}

struct RenderShared {
    fraction: f32,
    done: Option<Result<PathBuf, String>>,
}

pub struct RenderJob {
    shared: Arc<Mutex<RenderShared>>,
    cancel: Arc<AtomicBool>,
    started: Instant,
}

pub struct EditState {
    pub clips: Vec<Clip>,
    next_id: u64,
    pub selected: Option<u64>,
    pub playhead: f64,
    pub playing: bool,
    clock: Instant,
    clock_from: f64,
    decoders: HashMap<u64, Decoder>,
    tex: Option<egui::TextureHandle>,
    shown: Option<(u64, i64)>,
    audio: Option<AudioOut>,
    audio_tried: bool,
    audio_clip: Option<u64>,
    infos: HashMap<PathBuf, MediaInfo>,
    probing: Vec<PathBuf>,
    probe_tx: Sender<(PathBuf, Result<MediaInfo, String>)>,
    probe_rx: Receiver<(PathBuf, Result<MediaInfo, String>)>,
    undo: Vec<Vec<Clip>>,
    redo: Vec<Vec<Clip>>,
    drag: Option<ClipDrag>,
    frozen_pps: Option<f32>,
    pub render: Option<RenderJob>,
    loaded: bool,
    /// Sett þegar klippur koma úr skipanalínu: vistuð tímalína notandans er ekki snert.
    no_save: bool,
}

impl Default for EditState {
    fn default() -> Self {
        let (probe_tx, probe_rx) = channel();
        EditState {
            clips: Vec::new(),
            next_id: 1,
            selected: None,
            playhead: 0.0,
            playing: false,
            clock: Instant::now(),
            clock_from: 0.0,
            decoders: HashMap::new(),
            tex: None,
            shown: None,
            audio: None,
            audio_tried: false,
            audio_clip: None,
            infos: HashMap::new(),
            probing: Vec::new(),
            probe_tx,
            probe_rx,
            undo: Vec::new(),
            redo: Vec::new(),
            drag: None,
            frozen_pps: None,
            render: None,
            loaded: false,
            no_save: false,
        }
    }
}

fn save_path() -> PathBuf {
    crate::settings::settings_path().with_file_name("klipping.json")
}

impl EditState {
    pub fn total(&self) -> f64 {
        self.clips.iter().map(|c| c.dur()).sum()
    }

    fn fps(&self) -> f64 {
        self.clips.iter().find_map(|c| c.info.as_ref().map(|i| i.fps)).unwrap_or(25.0)
    }

    fn start_of(&self, idx: usize) -> f64 {
        self.clips[..idx].iter().map(|c| c.dur()).sum()
    }

    /// Klippa og tími í upprunaskránni fyrir tíma `t` á tímalínunni.
    fn locate(&self, t: f64) -> Option<(usize, f64)> {
        let mut acc = 0.0;
        for (i, c) in self.clips.iter().enumerate() {
            let d = c.dur();
            if t < acc + d {
                return Some((i, c.src_in + (t - acc).max(0.0)));
            }
            acc += d;
        }
        let i = self.clips.iter().rposition(|c| c.dur() > 0.0)?;
        let c = &self.clips[i];
        Some((i, (c.src_out - 1.0 / c.fps()).max(c.src_in)))
    }

    fn push_undo(&mut self) {
        self.undo.push(self.clips.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn do_undo(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(prev) = from.pop() {
            to.push(std::mem::replace(&mut self.clips, prev));
            self.after_change();
        }
    }

    fn after_change(&mut self) {
        let total = self.total();
        self.playhead = self.playhead.clamp(0.0, total);
        if let Some(s) = self.selected {
            if !self.clips.iter().any(|c| c.id == s) {
                self.selected = None;
            }
        }
        self.shown = None;
        self.audio_clip = None;
        self.save();
    }

    /// Byrjar með þessum klippum (úr skipanalínu) í stað vistaðrar tímalínu.
    pub fn start_with(&mut self, tools: Option<&Tools>, paths: &[PathBuf]) {
        self.loaded = true;
        self.no_save = true;
        for p in paths {
            self.add(tools, p, None);
        }
        self.undo.clear();
    }

    fn save(&self) {
        if self.no_save {
            return;
        }
        let v: Vec<ClipSave> = self
            .clips
            .iter()
            .map(|c| ClipSave { path: c.path.clone(), src_in: c.src_in, src_out: c.src_out })
            .collect();
        if let Ok(j) = serde_json::to_string_pretty(&v) {
            let p = save_path();
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, j);
        }
    }

    fn load(&mut self, tools: Option<&Tools>) {
        self.loaded = true;
        let Ok(s) = std::fs::read_to_string(save_path()) else { return };
        let Ok(v) = serde_json::from_str::<Vec<ClipSave>>(&s) else { return };
        for c in v {
            let id = self.next_id;
            self.next_id += 1;
            self.request_probe(tools, &c.path);
            self.clips.push(Clip { id, path: c.path, info: None, src_in: c.src_in, src_out: c.src_out });
        }
    }

    fn request_probe(&mut self, tools: Option<&Tools>, path: &Path) {
        if self.infos.contains_key(path) || self.probing.iter().any(|p| p == path) {
            return;
        }
        let Some(tools) = tools.cloned() else { return };
        self.probing.push(path.to_path_buf());
        let tx = self.probe_tx.clone();
        let path = path.to_path_buf();
        std::thread::spawn(move || {
            let r = probe(&tools, &path);
            let _ = tx.send((path, r));
        });
    }

    /// Bætir myndbandi við tímalínuna (`at` = sæti, annars aftast).
    pub fn add(&mut self, tools: Option<&Tools>, path: &Path, at: Option<usize>) {
        if !crate::media::is_video(path) {
            return;
        }
        self.push_undo();
        let id = self.next_id;
        self.next_id += 1;
        let info = self.infos.get(path).cloned();
        let dur = info.as_ref().map(|i| i.duration).unwrap_or(0.0);
        if info.is_none() {
            self.request_probe(tools, path);
        }
        let clip = Clip { id, path: path.to_path_buf(), info, src_in: 0.0, src_out: dur };
        let at = at.unwrap_or(self.clips.len()).min(self.clips.len());
        self.clips.insert(at, clip);
        self.selected = Some(id);
        self.after_change();
    }

    pub fn split_at_playhead(&mut self) -> bool {
        let Some((i, src_t)) = self.locate(self.playhead) else { return false };
        let c = &self.clips[i];
        if src_t - c.src_in < MIN_CLIP || c.src_out - src_t < MIN_CLIP {
            return false;
        }
        self.push_undo();
        let mut right = self.clips[i].clone();
        right.id = self.next_id;
        self.next_id += 1;
        right.src_in = src_t;
        self.clips[i].src_out = src_t;
        self.clips.insert(i + 1, right);
        self.selected = Some(self.clips[i + 1].id);
        self.after_change();
        true
    }

    pub fn remove_selected(&mut self) {
        let Some(id) = self.selected else { return };
        let Some(i) = self.clips.iter().position(|c| c.id == id) else { return };
        self.push_undo();
        self.clips.remove(i);
        self.decoders.remove(&id);
        self.selected = self.clips.get(i).or_else(|| self.clips.last()).map(|c| c.id);
        self.after_change();
    }

    fn clear(&mut self) {
        if self.clips.is_empty() {
            return;
        }
        self.push_undo();
        self.clips.clear();
        self.decoders.clear();
        self.playhead = 0.0;
        self.tex = None;
        self.after_change();
    }

    pub fn stop(&mut self) {
        self.playing = false;
        if let Some(a) = &mut self.audio {
            a.stop();
        }
        self.audio_clip = None;
    }

    fn seek(&mut self, t: f64) {
        self.playhead = t.clamp(0.0, self.total());
        self.clock = Instant::now();
        self.clock_from = self.playhead;
        self.audio_clip = None;
    }

    fn toggle_play(&mut self) {
        if self.playing {
            self.stop();
        } else if !self.clips.is_empty() {
            if self.playhead >= self.total() - 0.01 {
                self.playhead = 0.0;
            }
            self.playing = true;
            self.seek(self.playhead);
        }
    }

    fn step_frames(&mut self, n: f64) {
        self.stop();
        let f = 1.0 / self.fps();
        self.seek(self.playhead + n * f);
    }
}

// ------------------------------------------------------------------ hverja mynd

pub fn tick(app: &mut RynirApp, ctx: &egui::Context) {
    let tools = app.tools.clone();
    let vol = app.volume();
    let quiet = app.screenshot.is_some();
    let e = &mut app.edit;
    if !e.loaded {
        e.load(tools.as_ref());
    }
    let mut msgs: Vec<String> = Vec::new();
    while let Ok((path, r)) = e.probe_rx.try_recv() {
        e.probing.retain(|p| p != &path);
        match r {
            Ok(info) => {
                e.infos.insert(path, info);
            }
            Err(err) => {
                let before = e.clips.len();
                e.clips.retain(|c| c.path != path);
                if e.clips.len() != before {
                    e.after_change();
                    msgs.push(tf!("Gat ekki opnað {}: {err}", "Couldn't open {}: {err}", path.display()));
                }
            }
        }
    }
    // Fylla í upplýsingar sem eru komnar (líka í afturkalla-sögunni).
    let infos = &e.infos;
    let mut changed = false;
    for c in e.clips.iter_mut().chain(e.undo.iter_mut().flatten()).chain(e.redo.iter_mut().flatten()) {
        if c.info.is_none() {
            if let Some(i) = infos.get(&c.path) {
                c.info = Some(i.clone());
                if c.src_out <= c.src_in {
                    c.src_out = i.duration;
                }
                c.src_out = c.src_out.min(i.duration.max(MIN_CLIP));
                changed = true;
            }
        }
    }
    if changed {
        e.save();
        e.shown = None;
    }

    // Klukka.
    let total = e.total();
    if e.playing {
        e.playhead = e.clock_from + e.clock.elapsed().as_secs_f64();
        if e.playhead >= total {
            e.playhead = total;
            e.stop();
        }
        ctx.request_repaint();
    }

    for m in msgs {
        app.toast(m, true, None);
    }
    poll_render(app, ctx, quiet);
    let e = &mut app.edit;
    let Some((idx, src_t)) = e.locate(e.playhead) else {
        e.decoders.clear();
        return;
    };
    let cur = e.clips[idx].clone();
    let next_id = e.clips.get(idx + 1).map(|c| c.id);
    // Aðeins afkóðarar fyrir núverandi og næstu klippu eru opnir.
    e.decoders.retain(|id, _| *id == cur.id || Some(*id) == next_id);

    // Hljóð: ræst upp á nýtt við hver klippuskipti.
    if e.playing && e.audio_clip != Some(cur.id) && !quiet {
        e.audio_clip = Some(cur.id);
        if e.audio.is_none() && !e.audio_tried {
            e.audio_tried = true;
            e.audio = AudioOut::new();
        }
        if let (Some(a), Some(tl)) = (&mut e.audio, &tools) {
            if cur.info.as_ref().map(|i| i.has_audio).unwrap_or(false) {
                a.start(tl, &cur.path, src_t, vol);
            } else {
                a.stop();
            }
        }
    }

    let (Some(info), Some(tl)) = (cur.info.clone(), tools.clone()) else { return };
    let dec = e.decoders.entry(cur.id).or_insert_with(|| Decoder::new(tl.clone(), info.clone()));
    let frame = ((src_t * info.fps).floor() as i64).clamp(0, (info.frames - 1).max(0).min(dec.limit().max(0)));
    dec.request(frame, e.playing, true);
    if e.shown != Some((cur.id, frame)) {
        if let Some(img) = dec.get(frame) {
            let ci = egui::ColorImage::from_rgba_unmultiplied([img.w as usize, img.h as usize], &img.rgba);
            match &mut e.tex {
                Some(t) => t.set(ci, egui::TextureOptions::LINEAR),
                None => e.tex = Some(ctx.load_texture("edit-preview", ci, egui::TextureOptions::LINEAR)),
            }
            e.shown = Some((cur.id, frame));
        } else {
            ctx.request_repaint_after(Duration::from_millis(10));
        }
    }
    // Næsta klippa undirbúin síðustu sekúnduna.
    if let Some(n) = e.clips.get(idx + 1).cloned() {
        if cur.src_out - src_t < 1.0 {
            if let Some(ni) = n.info.clone() {
                let d = e.decoders.entry(n.id).or_insert_with(|| Decoder::new(tl.clone(), ni.clone()));
                d.request(((n.src_in * ni.fps).floor() as i64).max(0), false, true);
            }
        }
    }
}

fn poll_render(app: &mut RynirApp, ctx: &egui::Context, quiet: bool) {
    let e = &mut app.edit;
    let finished = e.render.as_ref().and_then(|r| r.shared.lock().unwrap().done.take());
    if e.render.is_some() {
        ctx.request_repaint_after(Duration::from_millis(250));
    }
    if let Some(r) = finished {
        e.render = None;
        match r {
            Ok(p) => {
                app.toast(tf!("Myndbandið er tilbúið: {}", "The video is ready: {}", p.display()), false, Some((p.clone(), None)));
                if !quiet {
                    crate::media::reveal_in_system(&p);
                }
            }
            Err(err) => app.toast(err, true, None),
        }
    }
}

// ------------------------------------------------------------------ lyklar

pub fn keys(app: &mut RynirApp, ctx: &egui::Context) {
    let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
    let e = &mut app.edit;
    if pressed(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || pressed(Modifiers::COMMAND, Key::Y) {
        e.do_undo(true);
    }
    if pressed(Modifiers::COMMAND, Key::Z) {
        e.do_undo(false);
    }
    if pressed(Modifiers::NONE, Key::Space) {
        e.toggle_play();
    }
    if pressed(Modifiers::NONE, Key::S) || pressed(Modifiers::COMMAND, Key::K) {
        e.split_at_playhead();
    }
    if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
        e.remove_selected();
    }
    if pressed(Modifiers::SHIFT, Key::ArrowRight) {
        e.stop();
        e.seek(e.playhead + 1.0);
    }
    if pressed(Modifiers::SHIFT, Key::ArrowLeft) {
        e.stop();
        e.seek(e.playhead - 1.0);
    }
    if pressed(Modifiers::NONE, Key::ArrowRight) {
        e.step_frames(1.0);
    }
    if pressed(Modifiers::NONE, Key::ArrowLeft) {
        e.step_frames(-1.0);
    }
    if pressed(Modifiers::NONE, Key::Home) {
        e.stop();
        e.seek(0.0);
    }
    if pressed(Modifiers::NONE, Key::End) {
        e.stop();
        let t = e.total();
        e.seek(t);
    }
}

// ------------------------------------------------------------------ viðmót

fn fmt_tc(t: f64, fps: f64) -> String {
    let fi = (fps.round() as i64).max(1);
    let total = (t * fps).round() as i64;
    let f = total % fi;
    let s = total / fi;
    format!("{:02}:{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60, f)
}

fn fmt_len(t: f64) -> String {
    let s = t.round() as i64;
    if s >= 60 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        format!("{:.1} s", t)
    }
}

pub fn ui(app: &mut RynirApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    let full = ui.available_rect_before_wrap();
    let preview = Rect::from_min_max(full.min, Pos2::new(full.right(), (full.bottom() - TIMELINE_H).max(full.top() + 80.0)));
    let lower = Rect::from_min_max(Pos2::new(full.left(), preview.bottom()), full.max);
    ui.allocate_rect(full, Sense::hover());

    ui_preview(app, ui, preview);

    ui.painter().rect_filled(lower, CornerRadius::ZERO, PANEL);
    ui.painter().line_segment([lower.left_top(), lower.right_top()], Line::new(1.0_f32, Color32::from_gray(20)));
    let inner = lower.shrink2(Vec2::new(10.0, 8.0));
    let controls = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 34.0));
    let tl = Rect::from_min_max(Pos2::new(inner.left(), controls.bottom() + 8.0), inner.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(controls).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui_controls(app, ui)
    });
    ui_timeline(app, ui, ctx, tl);
    ui_drag_label(ctx);
}

fn ui_preview(app: &mut RynirApp, ui: &mut egui::Ui, area: Rect) {
    let painter = ui.painter().with_clip_rect(area);
    painter.rect_filled(area, CornerRadius::ZERO, VIEWER_BG);
    let e = &app.edit;
    if e.clips.is_empty() {
        painter.text(area.center() - Vec2::new(0.0, 30.0), Align2::CENTER_CENTER, "✂", FontId::proportional(44.0), Color32::from_gray(70));
        painter.text(
            area.center() + Vec2::new(0.0, 16.0),
            Align2::CENTER_CENTER,
            t("Dragðu myndbönd úr safninu niður á tímalínuna", "Drag videos from the library down onto the timeline"),
            FontId::proportional(18.0),
            TEXT_DIM,
        );
        painter.text(
            area.center() + Vec2::new(0.0, 44.0),
            Align2::CENTER_CENTER,
            t(
                "…eða tvísmelltu á þau. Raðaðu, klipptu með S og smelltu á „Flytja út“.",
                "…or double-click them. Arrange them, cut with S, then click “Render video”.",
            ),
            FontId::proportional(13.0),
            Color32::from_gray(110),
        );
        return;
    }
    if let Some(tex) = &e.tex {
        let sz = tex.size_vec2();
        let s = ((area.width() - 16.0) / sz.x).min((area.height() - 16.0) / sz.y).max(0.01);
        let r = Rect::from_center_size(area.center(), sz * s);
        painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    } else {
        painter.text(area.center(), Align2::CENTER_CENTER, t("Hleð…", "Loading…"), FontId::proportional(18.0), TEXT_DIM);
    }
    // Nafn klippunnar sem sést.
    if let Some((i, _)) = e.locate(e.playhead) {
        let name = e.clips[i].name();
        let g = painter.layout_no_wrap(name, FontId::proportional(12.0), Color32::from_gray(200));
        let r = Rect::from_min_size(area.left_top() + Vec2::new(10.0, 10.0), g.size() + Vec2::new(12.0, 6.0));
        painter.rect_filled(r, CornerRadius::same(4), Color32::from_black_alpha(150));
        painter.galley(r.min + Vec2::new(6.0, 3.0), g, Color32::WHITE);
    }
}

fn ui_controls(app: &mut RynirApp, ui: &mut egui::Ui) {
    let has = !app.edit.clips.is_empty();
    let play_label = if app.edit.playing { "⏸" } else { "▶" };
    let play = egui::Button::new(egui::RichText::new(play_label).size(16.0).color(Color32::WHITE))
        .fill(ACCENT)
        .min_size(Vec2::new(44.0, 28.0));
    if ui.add_enabled(has, play).on_hover_text(t("Spila / stöðva (bil)", "Play / pause (Space)")).clicked() {
        app.edit.toggle_play();
    }
    let fps = app.edit.fps();
    ui.label(
        egui::RichText::new(format!("{}  /  {}", fmt_tc(app.edit.playhead, fps), fmt_tc(app.edit.total(), fps)))
            .monospace()
            .size(14.0)
            .color(Color32::from_gray(220)),
    );
    ui.add_space(10.0);
    if ui
        .add_enabled(has, egui::Button::new(t("✂ Klippa hér", "✂ Cut here")))
        .on_hover_text(t("Skera klippuna í tvennt þar sem spilunarlínan er (S)", "Split the clip at the playhead (S)"))
        .clicked()
    {
        if !app.edit.split_at_playhead() {
            app.say(t("Færðu spilunarlínuna inn í klippu til að skera hana.", "Move the playhead inside a clip to cut it."));
        }
    }
    if ui
        .add_enabled(app.edit.selected.is_some(), egui::Button::new(t("🗑 Fjarlægja", "🗑 Remove")))
        .on_hover_text(t("Fjarlægja valda klippu (Delete)", "Remove the selected clip (Delete)"))
        .clicked()
    {
        app.edit.remove_selected();
    }
    if ui.button(t("+ Bæta við…", "+ Add videos…")).on_hover_text(t("Velja myndbönd til að bæta aftast", "Pick videos to add at the end")).clicked() {
        let mut d = rfd::FileDialog::new().add_filter(t("Myndbönd", "Videos"), crate::media::VIDEO_EXTENSIONS);
        if let Some(dir) = app.browse_root() {
            d = d.set_directory(dir);
        }
        if let Some(files) = d.pick_files() {
            let tools = app.tools.clone();
            for f in files {
                app.edit.add(tools.as_ref(), &f, None);
            }
        }
    }
    if ui.add_enabled(!app.edit.undo.is_empty(), egui::Button::new(t("Afturkalla", "Undo"))).on_hover_text(t("Afturkalla (Ctrl+Z)", "Undo (Ctrl+Z)")).clicked() {
        app.edit.do_undo(false);
    }
    if ui.add_enabled(!app.edit.redo.is_empty(), egui::Button::new(t("Endurgera", "Redo"))).on_hover_text(t("Endurgera (Ctrl+Y)", "Redo (Ctrl+Y)")).clicked() {
        app.edit.do_undo(true);
    }

    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if let Some(r) = &app.edit.render {
            if ui.button(t("Hætta við", "Cancel")).clicked() {
                r.cancel.store(true, Ordering::SeqCst);
            }
            let f = r.shared.lock().unwrap().fraction;
            let secs = r.started.elapsed().as_secs_f32();
            let left = if f > 0.03 { tf!(" · um {} s eftir", " · about {} s left", ((secs / f) * (1.0 - f)).round() as i64) } else { String::new() };
            ui.add(
                egui::ProgressBar::new(f)
                    .desired_width(220.0)
                    .text(tf!("Flyt út… {}%{left}", "Rendering… {}%{left}", (f * 100.0).round() as i64)),
            );
        } else {
            let ready = has && app.edit.clips.iter().all(|c| c.info.is_some()) && app.edit.total() > 0.0;
            let b = egui::Button::new(egui::RichText::new(t("⬇ Flytja út myndband…", "⬇ Render video…")).strong().color(Color32::WHITE))
                .fill(DONE)
                .min_size(Vec2::new(0.0, 28.0));
            if ui
                .add_enabled(ready, b)
                .on_hover_text(t("Setja klippurnar saman í eina MP4-skrá (H.264)", "Join the clips into one MP4 file (H.264)"))
                .clicked()
            {
                start_render(app);
            }
            if has && ui.small_button(t("Hreinsa", "Clear")).on_hover_text(t("Fjarlægja allar klippur", "Remove all clips")).clicked() {
                app.edit.clear();
            }
        }
    });
}

fn ui_drag_label(ctx: &egui::Context) {
    let Some(p) = egui::DragAndDrop::payload::<LibDrag>(ctx) else { return };
    let Some(pos) = ctx.pointer_hover_pos() else { return };
    let name = p.0.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    egui::Area::new(egui::Id::new("edit-drag-label"))
        .fixed_pos(pos + Vec2::new(14.0, 10.0))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(format!("🎞 {name}"));
            });
        });
}

/// Sætið sem klippa lendir í ef henni er sleppt við x.
fn insert_index(xs: &[(u64, f32, f32)], x: f32, skip: Option<u64>) -> usize {
    xs.iter().filter(|(id, a, b)| Some(*id) != skip && (a + b) / 2.0 < x).count()
}

fn ui_timeline(app: &mut RynirApp, ui: &mut egui::Ui, ctx: &egui::Context, area: Rect) {
    let ruler = Rect::from_min_size(area.min, Vec2::new(area.width(), 20.0));
    let track = Rect::from_min_max(Pos2::new(area.left(), ruler.bottom() + 4.0), area.max);
    let painter = ui.painter().with_clip_rect(area);
    painter.rect_filled(track, CornerRadius::same(6), Color32::from_rgb(0x1B, 0x1D, 0x21));

    let total = app.edit.total();
    let x0 = area.left() + 6.0;
    let auto_pps = ((area.width() - 12.0) / (total.max(5.0) as f32 * 1.03)).max(0.5);
    let pps = app.edit.frozen_pps.unwrap_or(auto_pps);
    let to_x = |t: f64| x0 + t as f32 * pps;
    let to_t = |x: f32| ((x - x0) / pps) as f64;

    // Kvarði.
    let step = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0]
        .into_iter()
        .find(|s| *s as f32 * pps >= 70.0)
        .unwrap_or(1200.0);
    let mut s = 0.0;
    let end = to_t(area.right());
    while s <= end {
        let x = to_x(s);
        painter.line_segment([Pos2::new(x, ruler.bottom() - 6.0), Pos2::new(x, ruler.bottom())], Line::new(1.0_f32, Color32::from_gray(90)));
        painter.text(Pos2::new(x + 3.0, ruler.top() + 1.0), Align2::LEFT_TOP, fmt_len(s), FontId::proportional(10.5), Color32::from_gray(120));
        s += step;
    }

    // Staðsetning klippa.
    let mut xs: Vec<(u64, f32, f32)> = Vec::new();
    let mut acc = 0.0;
    for c in &app.edit.clips {
        xs.push((c.id, to_x(acc), to_x(acc + c.dur())));
        acc += c.dur();
    }

    // Músin.
    let resp = ui.interact(area, ui.id().with("edit-timeline"), Sense::click_and_drag());
    let hover = resp.hover_pos();
    let hit = |p: Pos2| -> Option<(usize, i8)> {
        if !track.contains(p) {
            return None;
        }
        xs.iter().enumerate().find_map(|(i, (_, a, b))| {
            if p.x >= a - 1.0 && p.x <= b + 1.0 {
                let w = b - a;
                let edge = EDGE_PX.min(w / 3.0);
                Some((i, if p.x <= a + edge { -1 } else if p.x >= b - edge { 1 } else { 0 }))
            } else {
                None
            }
        })
    };
    if let Some(p) = hover {
        if let Some((_, e)) = hit(p) {
            if e != 0 {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
        }
    }
    if resp.drag_started() {
        if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
            let e = &mut app.edit;
            e.stop();
            if ruler.contains(p) || hit(p).is_none() {
                e.drag = Some(ClipDrag::Scrub);
            } else if let Some((i, edge)) = hit(p) {
                let c = &e.clips[i];
                let id = c.id;
                e.selected = Some(id);
                e.frozen_pps = Some(pps);
                e.drag = Some(match edge {
                    -1 => ClipDrag::TrimIn { id, start: c.src_in, x0: p.x },
                    1 => ClipDrag::TrimOut { id, start: c.src_out, x0: p.x },
                    _ => ClipDrag::Move { id, grab_dx: p.x - xs[i].1 },
                });
                if edge != 0 {
                    e.push_undo();
                }
            }
        }
    }
    if let Some(p) = resp.interact_pointer_pos() {
        let e = &mut app.edit;
        match &e.drag {
            Some(ClipDrag::Scrub) => e.seek(to_t(p.x)),
            Some(ClipDrag::TrimIn { id, start, x0: px }) => {
                let (id, start, px) = (*id, *start, *px);
                if let Some(i) = e.clips.iter().position(|c| c.id == id) {
                    let c = &mut e.clips[i];
                    c.src_in = (start + ((p.x - px) / pps) as f64).clamp(0.0, c.src_out - MIN_CLIP);
                    let st = e.start_of(i);
                    e.seek(st);
                }
            }
            Some(ClipDrag::TrimOut { id, start, x0: px }) => {
                let (id, start, px) = (*id, *start, *px);
                if let Some(i) = e.clips.iter().position(|c| c.id == id) {
                    let c = &mut e.clips[i];
                    let max = c.info.as_ref().map(|i| i.duration).unwrap_or(c.src_out).max(c.src_in + MIN_CLIP);
                    c.src_out = (start + ((p.x - px) / pps) as f64).clamp(c.src_in + MIN_CLIP, max);
                    let fr = 1.0 / c.fps();
                    let st = e.start_of(i) + e.clips[i].dur() - fr;
                    e.seek(st);
                }
            }
            _ => {}
        }
    }
    if resp.drag_stopped() {
        let e = &mut app.edit;
        if let Some(ClipDrag::Move { id, .. }) = e.drag {
            if let Some(p) = resp.interact_pointer_pos().or(hover).or(ctx.pointer_latest_pos()) {
                let to = insert_index(&xs, p.x, Some(id));
                if let Some(from) = e.clips.iter().position(|c| c.id == id) {
                    let others: Vec<u64> = e.clips.iter().filter(|c| c.id != id).map(|c| c.id).collect();
                    let cur: Vec<u64> = {
                        let mut v = others.clone();
                        v.insert(to.min(others.len()), id);
                        v
                    };
                    if cur != e.clips.iter().map(|c| c.id).collect::<Vec<_>>() {
                        e.push_undo();
                        let c = e.clips.remove(from);
                        let to = to.min(e.clips.len());
                        e.clips.insert(to, c);
                        let st = e.start_of(to);
                        e.after_change();
                        e.seek(st);
                    }
                }
            }
        } else if matches!(e.drag, Some(ClipDrag::TrimIn { .. }) | Some(ClipDrag::TrimOut { .. })) {
            e.after_change();
        }
        e.drag = None;
        e.frozen_pps = None;
    }
    if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let e = &mut app.edit;
            e.selected = hit(p).map(|(i, _)| e.clips[i].id);
            let playing = e.playing;
            e.seek(to_t(p.x));
            e.playing = playing;
        }
    }

    // Myndband úr safninu dregið hingað.
    let lib_drag = egui::DragAndDrop::payload::<LibDrag>(ctx);
    let mut drop_marker: Option<f32> = None;
    // Sleppt myndband er sett inn í lok fallsins, eftir að núverandi klippur hafa verið teiknaðar.
    let mut dropped: Option<(PathBuf, usize)> = None;
    if let (Some(d), Some(p)) = (&lib_drag, ctx.pointer_latest_pos()) {
        let over = area.contains(p) || Rect::from_min_max(ui.max_rect().min, area.max).contains(p);
        if over {
            let idx = insert_index(&xs, p.x, None);
            drop_marker = Some(if idx < xs.len() { xs[idx].1 } else { xs.last().map(|x| x.2).unwrap_or(x0) });
            if ctx.input(|i| i.pointer.any_released()) {
                egui::DragAndDrop::clear_payload(ctx);
                dropped = Some((d.0.clone(), idx));
            }
        }
    }

    // Klippur.
    let e = &app.edit;
    let moving = match e.drag {
        Some(ClipDrag::Move { id, grab_dx }) => Some((id, grab_dx)),
        _ => None,
    };
    let tr = track.shrink2(Vec2::new(0.0, 6.0));
    for (i, c) in e.clips.iter().enumerate() {
        let Some(&(_, a, b)) = xs.get(i) else { break };
        let mut r = Rect::from_min_max(Pos2::new(a + 1.0, tr.top()), Pos2::new(b - 1.0, tr.bottom()));
        let dragging = moving.map(|(id, _)| id == c.id).unwrap_or(false);
        if dragging {
            if let Some(p) = ctx.pointer_latest_pos() {
                let w = r.width();
                r = Rect::from_min_size(Pos2::new(p.x - moving.unwrap().1, tr.top() - 4.0), Vec2::new(w, tr.height()));
            }
        }
        draw_clip(app, &painter, ui, r, c, i, dragging);
    }
    if let Some((id, _)) = moving {
        if let Some(p) = ctx.pointer_latest_pos() {
            let idx = insert_index(&xs, p.x, Some(id));
            let others: Vec<&(u64, f32, f32)> = xs.iter().filter(|x| x.0 != id).collect();
            let mx = if idx < others.len() { others[idx].1 } else { others.last().map(|x| x.2).unwrap_or(x0) };
            drop_marker = Some(mx);
        }
    }
    if let Some(mx) = drop_marker {
        painter.line_segment([Pos2::new(mx, track.top() - 2.0), Pos2::new(mx, track.bottom() + 2.0)], Line::new(3.0_f32, Color32::from_rgb(0xFF, 0xD5, 0x4F)));
    }
    if e.clips.is_empty() {
        painter.text(
            track.center(),
            Align2::CENTER_CENTER,
            t("Tímalínan er tóm – dragðu myndbönd hingað", "The timeline is empty – drag videos here"),
            FontId::proportional(13.0),
            Color32::from_gray(100),
        );
    }

    // Spilunarlína.
    let px = to_x(e.playhead);
    painter.line_segment([Pos2::new(px, ruler.top()), Pos2::new(px, track.bottom())], Line::new(2.0_f32, Color32::WHITE));
    painter.add(egui::Shape::convex_polygon(
        vec![Pos2::new(px - 6.0, ruler.top()), Pos2::new(px + 6.0, ruler.top()), Pos2::new(px, ruler.top() + 8.0)],
        Color32::WHITE,
        Line::NONE,
    ));

    if let Some((path, idx)) = dropped {
        let tools = app.tools.clone();
        app.edit.add(tools.as_ref(), &path, Some(idx));
        ctx.request_repaint();
    }
}

fn draw_clip(app: &RynirApp, painter: &egui::Painter, ui: &egui::Ui, r: Rect, c: &Clip, i: usize, dragging: bool) {
    if r.width() < 1.0 {
        return;
    }
    let selected = app.edit.selected == Some(c.id);
    let base = CLIP_COLOURS[i % CLIP_COLOURS.len()];
    let fill = if dragging { base.linear_multiply(0.8) } else { base };
    painter.rect_filled(r, CornerRadius::same(5), fill);
    let p = painter.with_clip_rect(r.intersect(painter.clip_rect()));
    // Smámynd.
    if r.width() > 50.0 {
        if let Some(Some(tex)) = app.thumbs.get(&c.path) {
            let sz = tex.size_vec2();
            let h = r.height() - 22.0;
            let w = sz.x / sz.y * h;
            let tr = Rect::from_min_size(r.min + Vec2::new(4.0, 4.0), Vec2::new(w.min(r.width() - 8.0), h));
            p.image(tex.id(), tr, Rect::from_min_max(Pos2::ZERO, Pos2::new((tr.width() / w).min(1.0), 1.0)), Color32::WHITE);
        } else if !app.thumbs.contains_key(&c.path) {
            if let Some(tl) = &app.tools {
                let _ = app.thumb_tx.send((tl.clone(), c.path.clone()));
            }
        }
    }
    let label = if c.info.is_none() { format!("{} · {}", c.name(), t("hleð…", "loading…")) } else { c.name() };
    p.text(r.left_bottom() + Vec2::new(5.0, -4.0), Align2::LEFT_BOTTOM, label, FontId::proportional(11.5), Color32::WHITE);
    if r.width() > 90.0 {
        p.text(r.right_top() + Vec2::new(-5.0, 4.0), Align2::RIGHT_TOP, fmt_len(c.dur()), FontId::proportional(10.5), Color32::from_gray(230));
    }
    let stroke = if selected { Line::new(2.0_f32, Color32::WHITE) } else { Line::new(1.0_f32, Color32::from_black_alpha(120)) };
    painter.rect_stroke(r, CornerRadius::same(5), stroke, StrokeKind::Inside);
    // Handföng í endunum.
    if selected && r.width() > 24.0 {
        for x in [r.left() + 3.0, r.right() - 3.0] {
            painter.line_segment([Pos2::new(x, r.center().y - 10.0), Pos2::new(x, r.center().y + 10.0)], Line::new(2.0_f32, Color32::WHITE));
        }
    }
    let _ = ui;
}

// ------------------------------------------------------------------ útflutningur

fn start_render(app: &mut RynirApp) {
    let Some(tools) = app.tools.clone() else {
        app.say(t("ffmpeg fannst ekki", "ffmpeg not found"));
        return;
    };
    let clips: Vec<Clip> = app.edit.clips.iter().filter(|c| c.dur() > 0.0 && c.info.is_some()).cloned().collect();
    if clips.is_empty() {
        return;
    }
    let dir = clips[0].path.parent().map(|p| p.to_path_buf()).or_else(|| app.browse_root());
    let name = format!("{}_{}.mp4", t("Klipp", "Edit"), chrono::Local::now().format("%Y-%m-%d_%H%M"));
    let out = if let Ok(p) = std::env::var("RYNIR_RENDER_TO") {
        PathBuf::from(p)
    } else {
        let mut d = rfd::FileDialog::new().set_file_name(&name).add_filter("MP4", &["mp4"]);
        if let Some(dir) = &dir {
            d = d.set_directory(dir);
        }
        let Some(mut p) = d.save_file() else { return };
        if p.extension().is_none() {
            p.set_extension("mp4");
        }
        p
    };
    if clips.iter().any(|c| c.path == out) {
        app.say(t("Ekki er hægt að vista yfir myndband sem er á tímalínunni.", "You can't save over a video that's on the timeline."));
        return;
    }
    app.edit.stop();
    let shared = Arc::new(Mutex::new(RenderShared { fraction: 0.0, done: None }));
    let cancel = Arc::new(AtomicBool::new(false));
    let (s2, c2) = (shared.clone(), cancel.clone());
    std::thread::spawn(move || {
        let r = render(&tools, &clips, &out, &s2, &c2);
        s2.lock().unwrap().done = Some(r.map(|_| out));
    });
    app.edit.render = Some(RenderJob { shared, cancel, started: Instant::now() });
}

/// ffmpeg-skipunin sem setur klippurnar saman (stærð og rammahraði fyrstu klippunnar).
pub fn render_args(clips: &[Clip], out: &Path) -> Vec<String> {
    let first = clips[0].info.as_ref().unwrap();
    let even = |v: u32| (v.max(2) / 2) * 2;
    let (w, h) = (even(first.width), even(first.height));
    let fps = first.fps;
    let mut a: Vec<String> = vec!["-hide_banner".into(), "-nostdin".into(), "-y".into()];
    for c in clips {
        a.extend(["-ss".into(), format!("{:.4}", c.src_in), "-t".into(), format!("{:.4}", c.dur()), "-i".into(), c.path.to_string_lossy().to_string()]);
    }
    let mut f = String::new();
    for (i, c) in clips.iter().enumerate() {
        let d = c.dur();
        f += &format!(
            "[{i}:v:0]scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:black,setsar=1,fps={fps:.4},format=yuv420p,tpad=stop_mode=clone:stop_duration=2,trim=duration={d:.4},setpts=PTS-STARTPTS[v{i}];"
        );
        if c.info.as_ref().map(|i| i.has_audio).unwrap_or(false) {
            f += &format!("[{i}:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad,atrim=duration={d:.4},asetpts=PTS-STARTPTS[a{i}];");
        } else {
            f += &format!("anullsrc=channel_layout=stereo:sample_rate=48000,atrim=duration={d:.4},aformat=sample_fmts=fltp,asetpts=PTS-STARTPTS[a{i}];");
        }
    }
    for i in 0..clips.len() {
        f += &format!("[v{i}][a{i}]");
    }
    f += &format!("concat=n={}:v=1:a=1[v][a]", clips.len());
    a.extend([
        "-filter_complex".into(),
        f,
        "-map".into(),
        "[v]".into(),
        "-map".into(),
        "[a]".into(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "medium".into(),
        "-crf".into(),
        "20".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "192k".into(),
        "-movflags".into(),
        "+faststart".into(),
        "-progress".into(),
        "pipe:1".into(),
        "-nostats".into(),
        out.to_string_lossy().to_string(),
    ]);
    a
}

fn render(tools: &Tools, clips: &[Clip], out: &Path, shared: &Arc<Mutex<RenderShared>>, cancel: &Arc<AtomicBool>) -> Result<(), String> {
    let total: f64 = clips.iter().map(|c| c.dur()).sum::<f64>().max(0.01);
    let mut child = command(&tools.ffmpeg)
        .args(render_args(clips, out))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| tf!("Gat ekki ræst ffmpeg: {e}", "Couldn't start ffmpeg: {e}"))?;
    let mut err = child.stderr.take().unwrap();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let stdout = child.stdout.take().unwrap();
    for line in BufReader::new(stdout).lines() {
        let Ok(line) = line else { break };
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            break;
        }
        if let Some(v) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
            if let Ok(us) = v.trim().parse::<f64>() {
                shared.lock().unwrap().fraction = ((us / 1e6) / total).clamp(0.0, 1.0) as f32;
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let log = err_thread.join().unwrap_or_default();
    if cancel.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(out);
        return Err(t("Hætt við útflutning.", "Rendering cancelled.").into());
    }
    if !status.success() {
        let _ = std::fs::remove_file(out);
        let last: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail = last[last.len().saturating_sub(3)..].join("\n");
        return Err(tf!("Útflutningur mistókst:\n{tail}", "Rendering failed:\n{tail}"));
    }
    shared.lock().unwrap().fraction = 1.0;
    Ok(())
}

/// Án glugga: `--render <út.mp4> --edit <a> --edit <b>…` (til prófunar og skripta).
pub fn headless_render(tools: &Tools, paths: &[PathBuf], out: &Path) -> Result<(), String> {
    let mut clips = Vec::new();
    for (i, p) in paths.iter().enumerate() {
        let info = probe(tools, p)?;
        clips.push(Clip { id: i as u64 + 1, path: p.clone(), src_in: 0.0, src_out: info.duration, info: Some(info) });
    }
    if clips.is_empty() {
        return Err("--render þarf --edit <myndband>".into());
    }
    let shared = Arc::new(Mutex::new(RenderShared { fraction: 0.0, done: None }));
    render(tools, &clips, out, &shared, &Arc::new(AtomicBool::new(false)))
}
