//! Klippa: einföld klipping í anda algengra myndbandaforrita.
//!
//! * Myndbandsrás: klippur í röð; stytta endana, skera (S), raða, afrita (Ctrl+D).
//! * Hver klippa: hraði (0,25×–4×), hljóðstyrkur, ekkert hljóð, dofna inn/út.
//! * Textarás: titlar á myndinni (staðsetning, stærð, litur, bakgrunnur).
//! * Tónlistarrás: hljóðskrár undir myndinni, með styrk og dofnun.
//! * Snið: upprunalegt, 16:9, 9:16, 1:1, 4:5 (passa eða fylla), gæði og rammahraði.
//! * Tímalína: aðdráttur (Ctrl+hjól), skrun (hjól), segull á brúnir (Shift slekkur).
//! * Útflutningur: ffmpeg setur allt saman í eina MP4-skrá (H.264 + AAC).
//!
//! Allt er reiknað í sekúndum svo myndbönd með ólíkan rammahraða passi saman.

use crate::app::*;
use crate::audio::AudioOut;
use crate::edit_fx::{Adjust, Look, LookSel, Trans, TransKind, TRANS_DEFAULT};
use crate::egui;
use crate::i18n::t;
use crate::media::{command, probe, Decoder, MediaInfo, Tools};
use crate::tf;
use egui::text::LayoutJob;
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
/// Stysta lengd á texta.
const MIN_TEXT: f64 = 0.2;
/// Hæð neðra svæðisins (stýrihnappar + tímalína).
const TIMELINE_H: f32 = 236.0;
/// Breidd eiginleikasvæðisins hægra megin.
const PROPS_W: f32 = 290.0;
const EDGE_PX: f32 = 7.0;
const SNAP_PX: f32 = 8.0;
const RULER_H: f32 = 20.0;
const VIDEO_H: f32 = 70.0;
const TEXT_H: f32 = 28.0;
const MUSIC_H: f32 = 34.0;
const LANE_GAP: f32 = 5.0;
const CLIP_COLOURS: [Color32; 4] = [
    Color32::from_rgb(0x2F, 0x5D, 0x86),
    Color32::from_rgb(0x2E, 0x6B, 0x5E),
    Color32::from_rgb(0x5E, 0x4B, 0x86),
    Color32::from_rgb(0x7A, 0x55, 0x2E),
];
const TEXT_FILL: Color32 = Color32::from_rgb(0x8A, 0x4F, 0xB8);
const MUSIC_FILL: Color32 = Color32::from_rgb(0x2E, 0x7D, 0x5B);
const SNAP_COLOUR: Color32 = Color32::from_rgb(0xFF, 0xD5, 0x4F);
pub const AUDIO_EXTENSIONS: &[&str] = &["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus", "aif", "aiff", "wma"];
const TEXT_COLOURS: [[u8; 3]; 6] = [[255, 255, 255], [255, 214, 10], [20, 20, 20], [255, 90, 90], [61, 167, 235], [76, 217, 100]];

/// Það sem dregið er úr safninu yfir á tímalínuna.
#[derive(Clone)]
pub struct LibDrag(pub PathBuf);

// ------------------------------------------------------------------ gögn

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Clip {
    #[serde(skip)]
    pub id: u64,
    pub path: PathBuf,
    #[serde(skip)]
    pub info: Option<MediaInfo>,
    pub src_in: f64,
    pub src_out: f64,
    /// 1.0 = venjulegur hraði, 2.0 = tvöfaldur.
    pub speed: f64,
    /// 1.0 = óbreytt, 2.0 = tvöfalt hærra.
    pub volume: f32,
    pub muted: bool,
    pub fade_in: f64,
    pub fade_out: f64,
    /// Litastilling (birta, birtuskil, mettun, hlýja).
    pub adjust: Adjust,
    /// Litasía með styrk.
    pub look: Option<LookSel>,
    /// Spegla lárétt.
    pub mirror: bool,
    /// Snúningur í fjórðungum (0–3, réttsælis).
    pub rotate: u8,
    /// Millifærsla inn í þessa klippu frá þeirri á undan.
    pub trans: Option<Trans>,
    /// Kyrrmynd (ljósmynd eða frystur rammi): ramminn við `src_in` sýndur í þetta margar sekúndur.
    pub hold: Option<f64>,
}

impl Default for Clip {
    fn default() -> Self {
        Clip {
            id: 0,
            path: PathBuf::new(),
            info: None,
            src_in: 0.0,
            src_out: 0.0,
            speed: 1.0,
            volume: 1.0,
            muted: false,
            fade_in: 0.0,
            fade_out: 0.0,
            adjust: Adjust::default(),
            look: None,
            mirror: false,
            rotate: 0,
            trans: None,
            hold: None,
        }
    }
}

impl Clip {
    pub fn src_dur(&self) -> f64 {
        (self.src_out - self.src_in).max(0.0)
    }
    /// Lengd á tímalínunni (eftir hraðabreytingu; kyrrmyndir eru `hold` langar).
    pub fn dur(&self) -> f64 {
        match self.hold {
            Some(h) => h.max(0.0),
            None => self.src_dur() / self.speed.max(0.01),
        }
    }
    /// Litastillingin sem er notuð (eigin sleðar + sía).
    pub fn look_adjust(&self) -> Adjust {
        crate::edit_fx::effective(self.adjust, self.look)
    }
    fn name(&self) -> String {
        file_name(&self.path)
    }
    fn fps(&self) -> f64 {
        self.info.as_ref().map(|i| i.fps).unwrap_or(25.0)
    }
    fn has_audio(&self) -> bool {
        self.info.as_ref().map(|i| i.has_audio).unwrap_or(false)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TextPos {
    Top,
    Center,
    #[default]
    Bottom,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct TextItem {
    #[serde(skip)]
    pub id: u64,
    pub text: String,
    pub start: f64,
    pub dur: f64,
    pub pos: TextPos,
    /// Leturstærð sem hlutfall af hæð myndarinnar.
    pub size: f32,
    pub colour: [u8; 3],
    pub background: bool,
    /// Svört útlína um stafina.
    pub outline: bool,
}

impl Default for TextItem {
    fn default() -> Self {
        TextItem { id: 0, text: String::new(), start: 0.0, dur: 3.0, pos: TextPos::Bottom, size: 0.07, colour: [255, 255, 255], background: true, outline: false }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MusicItem {
    #[serde(skip)]
    pub id: u64,
    pub path: PathBuf,
    /// Lengd skrárinnar (sekúndur), þegar hún er komin úr ffprobe.
    #[serde(skip)]
    pub length: Option<f64>,
    pub start: f64,
    pub src_in: f64,
    pub src_out: f64,
    pub volume: f32,
    pub fade_in: f64,
    pub fade_out: f64,
}

impl Default for MusicItem {
    fn default() -> Self {
        MusicItem { id: 0, path: PathBuf::new(), length: None, start: 0.0, src_in: 0.0, src_out: 0.0, volume: 0.8, fade_in: 0.0, fade_out: 1.0 }
    }
}

impl MusicItem {
    fn dur(&self) -> f64 {
        (self.src_out - self.src_in).max(0.0)
    }
    fn end(&self) -> f64 {
        self.start + self.dur()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Canvas {
    #[default]
    Original,
    Wide,
    Vertical,
    Square,
    Portrait,
}

impl Canvas {
    const ALL: [Canvas; 5] = [Canvas::Original, Canvas::Wide, Canvas::Vertical, Canvas::Square, Canvas::Portrait];
    fn label(self) -> &'static str {
        match self {
            Canvas::Original => t("Upprunalegt (eins og fyrsta klippan)", "Original (like the first clip)"),
            Canvas::Wide => t("16:9 – lárétt (YouTube, skjáir)", "16:9 – landscape (YouTube, screens)"),
            Canvas::Vertical => t("9:16 – lóðrétt (Reels, TikTok, Stories)", "9:16 – vertical (Reels, TikTok, Stories)"),
            Canvas::Square => t("1:1 – ferningur", "1:1 – square"),
            Canvas::Portrait => t("4:5 – lóðrétt (Instagram-færsla)", "4:5 – portrait (Instagram post)"),
        }
    }
    fn short(self) -> &'static str {
        match self {
            Canvas::Original => t("Upprunalegt", "Original"),
            Canvas::Wide => "16:9",
            Canvas::Vertical => "9:16",
            Canvas::Square => "1:1",
            Canvas::Portrait => "4:5",
        }
    }
    fn dims(self, first: Option<(u32, u32)>) -> (u32, u32) {
        let even = |v: u32| (v.max(2) / 2) * 2;
        match self {
            Canvas::Original => first.map(|(w, h)| (even(w), even(h))).unwrap_or((1920, 1080)),
            Canvas::Wide => (1920, 1080),
            Canvas::Vertical => (1080, 1920),
            Canvas::Square => (1080, 1080),
            Canvas::Portrait => (1080, 1350),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Fit {
    /// Allt myndbandið sést, svartir kantar ef hlutföllin passa ekki.
    #[default]
    Fit,
    /// Fyllir myndflötinn, skorið af köntunum.
    Fill,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Quality {
    High,
    #[default]
    Standard,
    Small,
}

impl Quality {
    fn crf(self) -> u32 {
        match self {
            Quality::High => 18,
            Quality::Standard => 22,
            Quality::Small => 28,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Quality::High => t("Mikil gæði (stór skrá)", "High quality (large file)"),
            Quality::Standard => t("Venjuleg gæði", "Standard quality"),
            Quality::Small => t("Lítil skrá (fyrir póst og vef)", "Small file (for email and web)"),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ExportSettings {
    pub canvas: Canvas,
    pub fit: Fit,
    pub quality: Quality,
    /// Rammar á sekúndu; 0 = eins og fyrsta klippan.
    pub fps: u32,
    /// Upplausn sem styttri hliðin (720, 1080, 1440, 2160); 0 = sjálfgefið fyrir sniðið.
    pub res: u32,
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Project {
    pub clips: Vec<Clip>,
    pub texts: Vec<TextItem>,
    pub music: Vec<MusicItem>,
    pub export: ExportSettings,
}

impl Project {
    pub fn total(&self) -> f64 {
        self.clips.iter().map(|c| c.dur()).sum()
    }
    fn first_dims(&self) -> Option<(u32, u32)> {
        self.clips.iter().find_map(|c| c.info.as_ref().map(|i| if c.rotate % 2 == 1 { (i.height, i.width) } else { (i.width, i.height) }))
    }
    pub fn out_dims(&self) -> (u32, u32) {
        let (w, h) = self.export.canvas.dims(self.first_dims());
        if self.export.res == 0 {
            return (w, h);
        }
        // Styttri hliðin fær valda upplausn; hin í sömu hlutföllum (slétt tala).
        let k = self.export.res as f64 / w.min(h).max(1) as f64;
        let even = |v: f64| (((v.round() as u32).max(2)) / 2) * 2;
        (even(w as f64 * k), even(h as f64 * k))
    }
    pub fn fps(&self) -> f64 {
        if self.export.fps > 0 {
            self.export.fps as f64
        } else {
            self.clips
                .iter()
                .filter(|c| c.hold.is_none())
                .find_map(|c| c.info.as_ref().map(|i| i.fps))
                .unwrap_or(30.0)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sel {
    Clip(u64),
    Text(u64),
    Music(u64),
    /// Millifærslan inn í klippuna með þessu auðkenni.
    Trans(u64),
}

pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "webp", "tif", "tiff"];
/// Sjálfgefin lengd ljósmyndar og frysts ramma.
const HOLD_DEFAULT: f64 = 3.0;

fn is_image(p: &Path) -> bool {
    p.extension().map(|e| IMAGE_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

enum Drag {
    Scrub,
    ClipMove { id: u64, grab_dx: f32 },
    ClipTrimIn { id: u64, start: f64, x0: f32 },
    ClipTrimOut { id: u64, start: f64, x0: f32 },
    /// Texti eða tónlist: `part` −1 = vinstri brún, 0 = færa, 1 = hægri brún.
    Item { sel: Sel, part: i8, start0: f64, a0: f64, b0: f64, x0: f32 },
}

enum ProbeResult {
    Video(Result<MediaInfo, String>),
    Audio(Result<f64, String>),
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
    pub p: Project,
    next_id: u64,
    pub sel: Option<Sel>,
    pub playhead: f64,
    pub playing: bool,
    clock: Instant,
    clock_from: f64,
    decoders: HashMap<u64, Decoder>,
    tex: Option<egui::TextureHandle>,
    shown: Option<(u64, i64)>,
    /// Síðasti rammi klippunnar á undan, á meðan millifærsla stendur yfir.
    tex_prev: Option<egui::TextureHandle>,
    shown_prev: Option<(u64, i64)>,
    audio: Option<AudioOut>,
    audio_key: Option<u64>,
    music_audio: Option<AudioOut>,
    music_key: Option<u64>,
    audio_tried: bool,
    infos: HashMap<PathBuf, MediaInfo>,
    lengths: HashMap<PathBuf, f64>,
    /// Skrár sem ffprobe er að skoða; `true` = sem tónlist (lengd), `false` = sem myndband.
    probing: Vec<(PathBuf, bool)>,
    probe_tx: Sender<(PathBuf, ProbeResult)>,
    probe_rx: Receiver<(PathBuf, ProbeResult)>,
    undo: Vec<Project>,
    redo: Vec<Project>,
    drag: Option<Drag>,
    frozen: Option<(f32, f64)>,
    /// Aðdráttur tímalínunnar (1 = öll tímalínan sést).
    zoom: f32,
    /// Hve langt er skrunað til hægri (punktar).
    scroll: f32,
    snap_line: Option<f64>,
    prop_session: bool,
    dirty: bool,
    last_save: Instant,
    pub render: Option<RenderJob>,
    loaded: bool,
    /// Sett þegar klippur koma úr skipanalínu: vistuð tímalína notandans er ekki snert.
    no_save: bool,
}

impl Default for EditState {
    fn default() -> Self {
        let (probe_tx, probe_rx) = channel();
        EditState {
            p: Project::default(),
            next_id: 1,
            sel: None,
            playhead: 0.0,
            playing: false,
            clock: Instant::now(),
            clock_from: 0.0,
            decoders: HashMap::new(),
            tex: None,
            shown: None,
            tex_prev: None,
            shown_prev: None,
            audio: None,
            audio_key: None,
            music_audio: None,
            music_key: None,
            audio_tried: false,
            infos: HashMap::new(),
            lengths: HashMap::new(),
            probing: Vec::new(),
            probe_tx,
            probe_rx,
            undo: Vec::new(),
            redo: Vec::new(),
            drag: None,
            frozen: None,
            zoom: 1.0,
            scroll: 0.0,
            snap_line: None,
            prop_session: false,
            dirty: false,
            last_save: Instant::now(),
            render: None,
            loaded: false,
            no_save: false,
        }
    }
}

fn save_path() -> PathBuf {
    crate::settings::settings_path().with_file_name("klipping.json")
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn is_audio(p: &Path) -> bool {
    p.extension().map(|e| AUDIO_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

/// Les verkefni úr JSON (nýja sniðið, eða eldra snið sem var bara listi af klippum).
pub fn parse_project(s: &str) -> Option<Project> {
    serde_json::from_str::<Project>(s)
        .ok()
        .or_else(|| serde_json::from_str::<Vec<Clip>>(s).ok().map(|clips| Project { clips, ..Default::default() }))
}

/// Tími í upprunaskránni á tíma `local` innan klippunnar.
fn src_time(c: &Clip, local: f64) -> f64 {
    if c.hold.is_some() {
        return c.src_in;
    }
    let fr = 1.0 / c.fps().max(1.0);
    (c.src_in + local * c.speed).min((c.src_out - fr).max(c.src_in))
}

/// Styrkur (0..1) vegna dofnunar inn og út, á tíma `local` í hlut sem er `dur` langur.
fn fade(local: f64, dur: f64, fi: f64, fo: f64) -> f32 {
    let mut f: f64 = 1.0;
    if fi > 0.0 {
        f = f.min(local / fi);
    }
    if fo > 0.0 {
        f = f.min((dur - local) / fo);
    }
    f.clamp(0.0, 1.0) as f32
}

/// atempo tekur aðeins 0,5–2,0, svo hraðar breytingar eru keðjaðar.
fn atempo_chain(speed: f64) -> String {
    let mut s = speed.clamp(0.25, 4.0);
    let mut parts = Vec::new();
    while s > 2.0 {
        parts.push(2.0);
        s /= 2.0;
    }
    while s < 0.5 {
        parts.push(0.5);
        s /= 0.5;
    }
    parts.push(s);
    parts.iter().map(|v| format!("atempo={v:.4}")).collect::<Vec<_>>().join(",")
}

fn snap(t: f64, pts: &[f64], tol: f64) -> (f64, bool) {
    pts.iter()
        .copied()
        .filter(|p| (p - t).abs() <= tol)
        .min_by(|a, b| (a - t).abs().partial_cmp(&(b - t).abs()).unwrap_or(std::cmp::Ordering::Equal))
        .map(|p| (p, true))
        .unwrap_or((t, false))
}

/// Lengd hljóðskrár (eða myndbands) í sekúndum.
fn probe_length(tools: &Tools, path: &Path) -> Result<f64, String> {
    let out = command(&tools.ffprobe)
        .args(["-v", "error", "-show_entries", "format=duration:stream=codec_type", "-of", "json"])
        .arg(path)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    let has_audio = v["streams"].as_array().map(|s| s.iter().any(|x| x["codec_type"] == "audio")).unwrap_or(false);
    if !has_audio {
        return Err(t("Ekkert hljóð er í skránni.", "The file has no sound.").into());
    }
    v["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| *d > 0.0)
        .ok_or_else(|| t("Gat ekki lesið lengd skrárinnar.", "Couldn't read the file's length.").into())
}

impl EditState {
    pub fn clip_count(&self) -> usize {
        self.p.clips.len()
    }

    fn new_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn total(&self) -> f64 {
        self.p.total()
    }

    fn fps(&self) -> f64 {
        self.p.fps()
    }

    fn start_of(&self, idx: usize) -> f64 {
        self.p.clips[..idx].iter().map(|c| c.dur()).sum()
    }

    /// Klippa, tími innan klippunnar og tími í upprunaskránni fyrir tíma `t` á tímalínunni.
    fn locate(&self, t: f64) -> Option<(usize, f64, f64)> {
        let mut acc = 0.0;
        for (i, c) in self.p.clips.iter().enumerate() {
            let d = c.dur();
            if t < acc + d {
                let local = (t - acc).max(0.0);
                return Some((i, local, src_time(c, local)));
            }
            acc += d;
        }
        let i = self.p.clips.iter().rposition(|c| c.dur() > 0.0)?;
        let c = &self.p.clips[i];
        Some((i, c.dur(), src_time(c, c.dur())))
    }

    /// Klippan á undan þessari (fyrir millifærslu), ef hún er til.
    fn prev_of(&self, idx: usize) -> Option<&Clip> {
        idx.checked_sub(1).and_then(|i| self.p.clips.get(i))
    }

    /// Leyfileg lengd millifærslu inn í klippu `idx` (helmingur styttri klippunnar).
    fn trans_max(&self, idx: usize) -> f64 {
        let Some(prev) = self.prev_of(idx) else { return 0.0 };
        (prev.dur().min(self.p.clips[idx].dur()) / 2.0).max(0.0)
    }

    /// Bætir við millifærslu inn í klippuna (eða velur þá sem er fyrir).
    pub fn add_transition(&mut self, id: u64) {
        let Some(i) = self.p.clips.iter().position(|c| c.id == id) else { return };
        if i == 0 {
            return;
        }
        if self.p.clips[i].trans.is_none() {
            self.push_undo();
            let dur = TRANS_DEFAULT.min(self.trans_max(i));
            self.p.clips[i].trans = Some(Trans { kind: TransKind::Dissolve, dur });
            self.after_change();
        }
        self.sel = Some(Sel::Trans(id));
    }

    /// Frystir rammann við spilunarlínuna: klippan sker og 3 s kyrrmynd sett inn á milli.
    pub fn freeze_frame(&mut self) -> bool {
        let Some((i, local, src_t)) = self.locate(self.playhead) else { return false };
        let c = self.p.clips[i].clone();
        self.push_undo();
        let still = Clip {
            id: self.new_id(),
            hold: Some(HOLD_DEFAULT),
            src_in: src_t,
            src_out: src_t,
            fade_in: 0.0,
            fade_out: 0.0,
            trans: None,
            muted: true,
            ..c.clone()
        };
        let sid = still.id;
        if c.hold.is_some() || local < MIN_CLIP || c.dur() - local < MIN_CLIP {
            // Við enda eða byrjun klippu: kyrrmyndin fer á eftir (eða á undan) henni.
            let at = if local < MIN_CLIP { i } else { i + 1 };
            self.p.clips.insert(at, still);
        } else {
            let mut right = c.clone();
            right.id = self.new_id();
            right.src_in = src_t;
            right.fade_in = 0.0;
            right.trans = None;
            self.p.clips[i].src_out = src_t;
            self.p.clips[i].fade_out = 0.0;
            self.p.clips.insert(i + 1, still);
            self.p.clips.insert(i + 2, right);
        }
        self.sel = Some(Sel::Clip(sid));
        self.after_change();
        true
    }

    fn music_at(&self, t: f64) -> Option<usize> {
        self.p.music.iter().position(|m| t >= m.start && t < m.end())
    }

    fn push_undo(&mut self) {
        self.undo.push(self.p.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn do_undo(&mut self, redo: bool) {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(prev) = from.pop() {
            to.push(std::mem::replace(&mut self.p, prev));
            self.after_change();
        }
    }

    fn after_change(&mut self) {
        let total = self.total();
        self.playhead = self.playhead.clamp(0.0, total);
        let exists = match self.sel {
            Some(Sel::Clip(id)) => self.p.clips.iter().any(|c| c.id == id),
            Some(Sel::Text(id)) => self.p.texts.iter().any(|c| c.id == id),
            Some(Sel::Music(id)) => self.p.music.iter().any(|c| c.id == id),
            Some(Sel::Trans(id)) => self.p.clips.iter().any(|c| c.id == id && c.trans.is_some()),
            None => true,
        };
        // Millifærslur: engin inn í fyrstu klippuna og hver passar í klippurnar beggja vegna.
        for i in 0..self.p.clips.len() {
            let max = self.trans_max(i);
            let c = &mut self.p.clips[i];
            c.trans = match c.trans {
                Some(_) if i == 0 || max < MIN_CLIP => None,
                Some(tr) => Some(Trans { dur: tr.dur.clamp(MIN_CLIP, max), ..tr }),
                None => None,
            };
        }
        if !exists {
            self.sel = None;
        }
        self.shown = None;
        self.shown_prev = None;
        self.audio_key = None;
        self.music_key = None;
        self.dirty = true;
    }

    fn maybe_save(&mut self, force: bool) {
        if self.dirty && (force || self.last_save.elapsed() > Duration::from_millis(800)) {
            self.save();
            self.dirty = false;
            self.last_save = Instant::now();
        }
    }

    fn save(&self) {
        if self.no_save {
            return;
        }
        if let Ok(j) = serde_json::to_string_pretty(&self.p) {
            let p = save_path();
            if let Some(d) = p.parent() {
                let _ = std::fs::create_dir_all(d);
            }
            let _ = std::fs::write(p, j);
        }
    }

    fn adopt(&mut self, tools: Option<&Tools>, mut p: Project) {
        for c in &mut p.clips {
            c.id = self.new_id();
            c.info = None;
        }
        for x in &mut p.texts {
            x.id = self.new_id();
        }
        for m in &mut p.music {
            m.id = self.new_id();
            m.length = None;
        }
        let paths: Vec<PathBuf> = p.clips.iter().map(|c| c.path.clone()).collect();
        let mpaths: Vec<PathBuf> = p.music.iter().map(|m| m.path.clone()).collect();
        self.p = p;
        for path in paths {
            self.request_probe(tools, &path, false);
        }
        for path in mpaths {
            self.request_probe(tools, &path, true);
        }
    }

    fn load(&mut self, tools: Option<&Tools>) {
        self.loaded = true;
        let Ok(s) = std::fs::read_to_string(save_path()) else { return };
        if let Some(p) = parse_project(&s) {
            self.adopt(tools, p);
        }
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

    /// Byrjar með verkefni úr skrá (úr skipanalínu, `--project`).
    pub fn start_with_project(&mut self, tools: Option<&Tools>, p: Project) {
        self.loaded = true;
        self.no_save = true;
        self.adopt(tools, p);
    }

    fn request_probe(&mut self, tools: Option<&Tools>, path: &Path, audio: bool) {
        let known = if audio { self.lengths.contains_key(path) } else { self.infos.contains_key(path) };
        if known || self.probing.iter().any(|(p, a)| p == path && *a == audio) {
            return;
        }
        let Some(tools) = tools.cloned() else { return };
        self.probing.push((path.to_path_buf(), audio));
        let tx = self.probe_tx.clone();
        let path = path.to_path_buf();
        std::thread::spawn(move || {
            let r = if audio { ProbeResult::Audio(probe_length(&tools, &path)) } else { ProbeResult::Video(probe(&tools, &path)) };
            let _ = tx.send((path, r));
        });
    }

    /// Bætir myndbandi við tímalínuna (`at` = sæti, annars aftast).
    pub fn add(&mut self, tools: Option<&Tools>, path: &Path, at: Option<usize>) {
        let image = is_image(path);
        if !crate::media::is_video(path) && !image {
            return;
        }
        self.push_undo();
        let id = self.new_id();
        let info = self.infos.get(path).cloned();
        let dur = info.as_ref().map(|i| i.duration).unwrap_or(0.0);
        if info.is_none() {
            self.request_probe(tools, path, false);
        }
        let clip = if image {
            Clip { id, path: path.to_path_buf(), info, hold: Some(HOLD_DEFAULT), muted: true, ..Default::default() }
        } else {
            Clip { id, path: path.to_path_buf(), info, src_out: dur, ..Default::default() }
        };
        let at = at.unwrap_or(self.p.clips.len()).min(self.p.clips.len());
        self.p.clips.insert(at, clip);
        self.sel = Some(Sel::Clip(id));
        self.after_change();
    }

    /// Bætir tónlist (eða hljóði úr myndbandi) við tónlistarrásina á tíma `start`.
    pub fn add_music(&mut self, tools: Option<&Tools>, path: &Path, start: f64) {
        self.push_undo();
        let id = self.new_id();
        let length = self.lengths.get(path).copied();
        if length.is_none() {
            self.request_probe(tools, path, true);
        }
        let m = MusicItem { id, path: path.to_path_buf(), length, start: start.max(0.0), src_out: length.unwrap_or(0.0), ..Default::default() };
        self.p.music.push(m);
        self.sel = Some(Sel::Music(id));
        self.after_change();
    }

    pub fn add_text(&mut self) {
        self.push_undo();
        let id = self.new_id();
        let total = self.total();
        let start = if total > 0.0 { self.playhead.min((total - 0.5).max(0.0)) } else { 0.0 };
        let dur = if total > 0.0 { 3.0_f64.min((total - start).max(MIN_TEXT)) } else { 3.0 };
        self.p.texts.push(TextItem { id, text: t("Texti", "Text").into(), start, dur, ..Default::default() });
        self.sel = Some(Sel::Text(id));
        self.after_change();
    }

    /// Sker þar sem spilunarlínan er: valda tónlist ef hún er undir línunni, annars klippuna.
    pub fn split(&mut self) -> bool {
        let t = self.playhead;
        if let Some(Sel::Music(id)) = self.sel {
            if let Some(i) = self.p.music.iter().position(|m| m.id == id && t > m.start + MIN_CLIP && t < m.end() - MIN_CLIP) {
                self.push_undo();
                let nid = self.new_id();
                let m = &mut self.p.music[i];
                let cut = m.src_in + (t - m.start);
                let mut right = m.clone();
                m.src_out = cut;
                right.id = nid;
                right.src_in = cut;
                right.start = t;
                self.p.music.insert(i + 1, right);
                self.sel = Some(Sel::Music(nid));
                self.after_change();
                return true;
            }
        }
        let Some((i, local, src_t)) = self.locate(t) else { return false };
        let c = &self.p.clips[i];
        if let Some(h) = c.hold {
            // Kyrrmynd: skipt eftir lengd.
            if local < MIN_CLIP || h - local < MIN_CLIP {
                return false;
            }
        } else if src_t - c.src_in < MIN_CLIP || c.src_out - src_t < MIN_CLIP {
            return false;
        }
        self.push_undo();
        let nid = self.new_id();
        let mut right = self.p.clips[i].clone();
        right.id = nid;
        right.fade_in = 0.0;
        right.trans = None;
        if let Some(h) = right.hold {
            right.hold = Some(h - local);
            self.p.clips[i].hold = Some(local);
        } else {
            right.src_in = src_t;
            self.p.clips[i].src_out = src_t;
        }
        self.p.clips[i].fade_out = 0.0;
        self.p.clips.insert(i + 1, right);
        self.sel = Some(Sel::Clip(nid));
        self.after_change();
        true
    }

    pub fn remove_selected(&mut self) {
        let Some(sel) = self.sel else { return };
        self.push_undo();
        match sel {
            Sel::Clip(id) => {
                if let Some(i) = self.p.clips.iter().position(|c| c.id == id) {
                    self.p.clips.remove(i);
                    self.decoders.remove(&id);
                    self.sel = self.p.clips.get(i).or_else(|| self.p.clips.last()).map(|c| Sel::Clip(c.id));
                }
            }
            Sel::Text(id) => {
                self.p.texts.retain(|x| x.id != id);
                self.sel = None;
            }
            Sel::Music(id) => {
                self.p.music.retain(|x| x.id != id);
                self.sel = None;
            }
            Sel::Trans(id) => {
                if let Some(c) = self.p.clips.iter_mut().find(|c| c.id == id) {
                    c.trans = None;
                }
                self.sel = Some(Sel::Clip(id));
            }
        }
        self.after_change();
    }

    pub fn duplicate_selected(&mut self) {
        let Some(sel) = self.sel else { return };
        let nid = self.new_id();
        match sel {
            Sel::Clip(id) => {
                let Some(i) = self.p.clips.iter().position(|c| c.id == id) else { return };
                self.push_undo();
                let mut c = self.p.clips[i].clone();
                c.id = nid;
                c.trans = None;
                self.p.clips.insert(i + 1, c);
                self.sel = Some(Sel::Clip(nid));
            }
            Sel::Trans(_) => return,
            Sel::Text(id) => {
                let Some(x) = self.p.texts.iter().find(|x| x.id == id).cloned() else { return };
                self.push_undo();
                self.p.texts.push(TextItem { id: nid, start: x.start + x.dur, ..x });
                self.sel = Some(Sel::Text(nid));
            }
            Sel::Music(id) => {
                let Some(m) = self.p.music.iter().find(|m| m.id == id).cloned() else { return };
                self.push_undo();
                let start = m.end();
                self.p.music.push(MusicItem { id: nid, start, ..m });
                self.sel = Some(Sel::Music(nid));
            }
        }
        self.after_change();
    }

    fn clear(&mut self) {
        if self.p.clips.is_empty() && self.p.texts.is_empty() && self.p.music.is_empty() {
            return;
        }
        self.push_undo();
        let export = self.p.export.clone();
        self.p = Project { export, ..Default::default() };
        self.decoders.clear();
        self.playhead = 0.0;
        self.tex = None;
        self.sel = None;
        self.after_change();
    }

    pub fn stop(&mut self) {
        self.playing = false;
        if let Some(a) = &mut self.audio {
            a.stop();
        }
        if let Some(a) = &mut self.music_audio {
            a.stop();
        }
        self.audio_key = None;
        self.music_key = None;
    }

    fn seek(&mut self, t: f64) {
        self.playhead = t.clamp(0.0, self.total());
        self.clock = Instant::now();
        self.clock_from = self.playhead;
        self.audio_key = None;
        self.music_key = None;
    }

    fn toggle_play(&mut self) {
        if self.playing {
            self.stop();
        } else if !self.p.clips.is_empty() {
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

    /// Staðir sem segullinn grípur: byrjun, klippuskil, spilunarlína og brúnir annarra hluta.
    fn snap_points(&self, exclude: Option<Sel>) -> Vec<f64> {
        let mut v = vec![0.0, self.playhead];
        let mut acc = 0.0;
        for c in &self.p.clips {
            acc += c.dur();
            v.push(acc);
        }
        for x in &self.p.texts {
            if Some(Sel::Text(x.id)) != exclude {
                v.push(x.start);
                v.push(x.start + x.dur);
            }
        }
        for m in &self.p.music {
            if Some(Sel::Music(m.id)) != exclude {
                v.push(m.start);
                v.push(m.end());
            }
        }
        v
    }

    /// Fyllir í upplýsingar úr ffprobe (líka í afturkalla-sögunni).
    fn fill_infos(&mut self) -> bool {
        let mut changed = false;
        let infos = &self.infos;
        let lengths = &self.lengths;
        let projects = std::iter::once(&mut self.p).chain(self.undo.iter_mut()).chain(self.redo.iter_mut());
        for p in projects {
            for c in &mut p.clips {
                if c.info.is_none() {
                    if let Some(i) = infos.get(&c.path) {
                        c.info = Some(i.clone());
                        if c.hold.is_none() {
                            if c.src_out <= c.src_in {
                                c.src_out = i.duration;
                            }
                            c.src_out = c.src_out.min(i.duration.max(MIN_CLIP));
                        }
                        changed = true;
                    }
                }
            }
            for m in &mut p.music {
                if m.length.is_none() {
                    if let Some(&l) = lengths.get(&m.path) {
                        m.length = Some(l);
                        if m.src_out <= m.src_in {
                            m.src_out = l;
                        }
                        m.src_out = m.src_out.min(l.max(MIN_CLIP));
                        changed = true;
                    }
                }
            }
        }
        changed
    }
}

// ------------------------------------------------------------------ hverja mynd

pub fn tick(app: &mut RynirApp, ctx: &egui::Context) {
    let tools = app.tools.clone();
    let vol = app.volume();
    let quiet = app.screenshot.is_some();
    let mut msgs: Vec<String> = Vec::new();
    {
        let e = &mut app.edit;
        if !e.loaded {
            e.load(tools.as_ref());
        }
        while let Ok((path, r)) = e.probe_rx.try_recv() {
            let audio = matches!(r, ProbeResult::Audio(_));
            e.probing.retain(|(p, a)| !(p == &path && *a == audio));
            match r {
                ProbeResult::Video(Ok(info)) => {
                    e.infos.insert(path, info);
                }
                ProbeResult::Video(Err(err)) => {
                    let before = e.p.clips.len();
                    e.p.clips.retain(|c| c.path != path);
                    if e.p.clips.len() != before {
                        e.after_change();
                        msgs.push(tf!("Gat ekki opnað {}: {err}", "Couldn't open {}: {err}", path.display()));
                    }
                }
                ProbeResult::Audio(Ok(len)) => {
                    e.lengths.insert(path, len);
                }
                ProbeResult::Audio(Err(err)) => {
                    let before = e.p.music.len();
                    e.p.music.retain(|m| m.path != path);
                    if e.p.music.len() != before {
                        e.after_change();
                        msgs.push(tf!("Gat ekki notað {} sem tónlist: {err}", "Couldn't use {} as music: {err}", file_name(&path)));
                    }
                }
            }
        }
        if e.fill_infos() {
            e.dirty = true;
            e.shown = None;
        }
        let total = e.total();
        if e.playing {
            e.playhead = e.clock_from + e.clock.elapsed().as_secs_f64();
            if e.playhead >= total {
                e.playhead = total;
                e.stop();
            }
            ctx.request_repaint();
        }
        e.maybe_save(false);
    }
    for m in msgs {
        app.toast(m, true, None);
    }
    poll_render(app, ctx, quiet);

    let e = &mut app.edit;
    // Tónlist.
    let mi = if e.playing && !quiet { e.music_at(e.playhead) } else { None };
    match mi {
        Some(i) => {
            let m = e.p.music[i].clone();
            let local = e.playhead - m.start;
            let level = vol * m.volume * fade(local, m.dur(), m.fade_in, m.fade_out);
            if e.music_key != Some(m.id) {
                e.music_key = Some(m.id);
                if e.music_audio.is_none() {
                    e.music_audio = AudioOut::new();
                }
                if let (Some(a), Some(tl)) = (&mut e.music_audio, &tools) {
                    a.start(tl, &m.path, m.src_in + local, level);
                }
            } else if let Some(a) = &e.music_audio {
                a.set_volume(level);
            }
        }
        None => {
            if e.music_key.is_some() {
                if let Some(a) = &mut e.music_audio {
                    a.stop();
                }
                e.music_key = None;
            }
        }
    }

    let Some((idx, local, src_t)) = e.locate(e.playhead) else {
        e.decoders.clear();
        return;
    };
    let cur = e.p.clips[idx].clone();
    let next_id = e.p.clips.get(idx + 1).map(|c| c.id);
    // Í millifærslu þarf síðasta ramma klippunnar á undan líka.
    let prev = match cur.trans {
        Some(tr) if local < tr.dur => e.prev_of(idx).cloned(),
        _ => None,
    };
    let prev_id = prev.as_ref().map(|c| c.id);
    // Aðeins afkóðarar fyrir núverandi, næstu og (í millifærslu) fyrri klippu eru opnir.
    e.decoders.retain(|id, _| *id == cur.id || Some(*id) == next_id || Some(*id) == prev_id);

    // Hljóð klippunnar: ræst upp á nýtt við hver klippuskipti.
    if e.playing && !quiet {
        let level = if cur.muted { 0.0 } else { vol * cur.volume * fade(local, cur.dur(), cur.fade_in, cur.fade_out) };
        if e.audio_key != Some(cur.id) {
            e.audio_key = Some(cur.id);
            if e.audio.is_none() && !e.audio_tried {
                e.audio_tried = true;
                e.audio = AudioOut::new();
            }
            if let (Some(a), Some(tl)) = (&mut e.audio, &tools) {
                if cur.has_audio() && !cur.muted && cur.volume > 0.0 {
                    let filter = ((cur.speed - 1.0).abs() > 0.001).then(|| atempo_chain(cur.speed));
                    a.start_filtered(tl, &cur.path, src_t, level, filter.as_deref());
                } else {
                    a.stop();
                }
            }
        } else if let Some(a) = &e.audio {
            a.set_volume(level);
        }
    }

    let Some(tl) = tools.clone() else { return };
    let streaming = e.playing && cur.hold.is_none();
    if let Some(key) = show_frame(e, ctx, &tl, &cur, src_t, streaming, false) {
        e.shown = Some(key);
    }
    match &prev {
        Some(p) => {
            if let Some(key) = show_frame(e, ctx, &tl, p, src_time(p, p.dur()), false, true) {
                e.shown_prev = Some(key);
            }
        }
        None => {
            e.shown_prev = None;
        }
    }
    // Næsta klippa undirbúin síðustu sekúnduna.
    if let Some(n) = e.p.clips.get(idx + 1).cloned() {
        if cur.dur() - local < 1.0 {
            if let Some(ni) = n.info.clone() {
                let d = e.decoders.entry(n.id).or_insert_with(|| Decoder::new(tl.clone(), ni.clone()));
                d.request(((n.src_in * ni.fps).floor() as i64).max(0), false, true);
            }
        }
    }
}

/// Sækir rammann á tíma `src_t` í klippunni `c` og setur hann í myndflötinn (`prev` = rammi
/// klippunnar á undan, í millifærslu). Litastilling klippunnar er sett á pixlana. Skilar lykli
/// rammans þegar ný mynd var sett inn.
fn show_frame(e: &mut EditState, ctx: &egui::Context, tl: &Tools, c: &Clip, src_t: f64, streaming: bool, prev: bool) -> Option<(u64, i64)> {
    let info = c.info.clone()?;
    let dec = e.decoders.entry(c.id).or_insert_with(|| Decoder::new(tl.clone(), info.clone()));
    let frame = ((src_t * info.fps).floor() as i64).clamp(0, (info.frames - 1).max(0).min(dec.limit().max(0)));
    dec.request(frame, streaming, true);
    let key = (c.id, frame);
    let shown = if prev { e.shown_prev } else { e.shown };
    if shown == Some(key) {
        return None;
    }
    let Some(img) = dec.get(frame) else {
        ctx.request_repaint_after(Duration::from_millis(10));
        return None;
    };
    let mut rgba = img.rgba.clone();
    crate::edit_fx::apply_rgba(&mut rgba, c.look_adjust());
    let ci = egui::ColorImage::from_rgba_unmultiplied([img.w as usize, img.h as usize], &rgba);
    let slot = if prev { &mut e.tex_prev } else { &mut e.tex };
    match slot {
        Some(t) => t.set(ci, egui::TextureOptions::LINEAR),
        None => *slot = Some(ctx.load_texture(if prev { "edit-prev" } else { "edit-preview" }, ci, egui::TextureOptions::LINEAR)),
    }
    Some(key)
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

/// Skrár dregnar inn í gluggann úr Explorer/Finder á meðan klippiflipinn er opinn:
/// myndbönd fara á tímalínuna, hljóðskrár á tónlistarrásina. Skilar `true` ef notað.
pub fn take_dropped(app: &mut RynirApp, files: &[PathBuf]) -> bool {
    let tools = app.tools.clone();
    let mut used = false;
    for f in files {
        if is_audio(f) {
            let at = app.edit.playhead;
            app.edit.add_music(tools.as_ref(), f, at);
            used = true;
        } else if crate::media::is_video(f) || is_image(f) {
            app.edit.add(tools.as_ref(), f, None);
            used = true;
        }
    }
    used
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
    if pressed(Modifiers::COMMAND, Key::D) {
        e.duplicate_selected();
    }
    if pressed(Modifiers::NONE, Key::Space) {
        e.toggle_play();
    }
    if pressed(Modifiers::NONE, Key::S) || pressed(Modifiers::COMMAND, Key::K) {
        e.split();
    }
    if pressed(Modifiers::NONE, Key::T) {
        e.add_text();
    }
    if pressed(Modifiers::NONE, Key::F) {
        e.freeze_frame();
    }
    if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::NONE, Key::Backspace) {
        e.remove_selected();
    }
    if pressed(Modifiers::NONE, Key::Escape) {
        e.sel = None;
    }
    if pressed(Modifiers::COMMAND, Key::Plus) || pressed(Modifiers::COMMAND, Key::Equals) {
        e.zoom = (e.zoom * 1.5).min(200.0);
    }
    if pressed(Modifiers::COMMAND, Key::Minus) {
        e.zoom = (e.zoom / 1.5).max(1.0);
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
    ui.allocate_rect(full, Sense::hover());
    let top = Rect::from_min_max(full.min, Pos2::new(full.right(), (full.bottom() - TIMELINE_H).max(full.top() + 120.0)));
    let props_w = PROPS_W.min(top.width() * 0.4);
    let props = Rect::from_min_max(Pos2::new(top.right() - props_w, top.top()), top.max);
    let preview = Rect::from_min_max(top.min, Pos2::new(props.left(), top.bottom()));
    let lower = Rect::from_min_max(Pos2::new(full.left(), top.bottom()), full.max);

    ui_preview(app, ui, preview);

    ui.painter().rect_filled(props, CornerRadius::ZERO, PANEL);
    ui.painter().line_segment([props.left_top(), props.left_bottom()], Line::new(1.0_f32, Color32::from_gray(20)));
    ui.scope_builder(egui::UiBuilder::new().max_rect(props.shrink2(Vec2::new(12.0, 10.0))), |ui| {
        egui::ScrollArea::vertical().id_salt("edit-props").auto_shrink([false, false]).show(ui, |ui| ui_props(app, ui, ctx));
    });

    ui.painter().rect_filled(lower, CornerRadius::ZERO, PANEL);
    ui.painter().line_segment([lower.left_top(), lower.right_top()], Line::new(1.0_f32, Color32::from_gray(20)));
    let inner = lower.shrink2(Vec2::new(10.0, 8.0));
    let controls = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 34.0));
    let tl = Rect::from_min_max(Pos2::new(inner.left(), controls.bottom() + 6.0), inner.max);
    ui.scope_builder(egui::UiBuilder::new().max_rect(controls).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
        ui_controls(app, ui)
    });
    ui_timeline(app, ui, ctx, tl);
    ui_drag_label(ctx);
}

/// Myndflöturinn (í hlutföllum útflutningsins) innan svæðisins `area`.
fn canvas_rect(e: &EditState, area: Rect) -> Rect {
    let (w, h) = e.p.out_dims();
    let aspect = w as f32 / h.max(1) as f32;
    let avail = area.shrink(14.0);
    let size = if avail.width() / avail.height().max(1.0) > aspect {
        Vec2::new(avail.height() * aspect, avail.height())
    } else {
        Vec2::new(avail.width(), avail.width() / aspect)
    };
    Rect::from_center_size(area.center(), size)
}

fn ui_preview(app: &mut RynirApp, ui: &mut egui::Ui, area: Rect) {
    let painter = ui.painter().with_clip_rect(area);
    painter.rect_filled(area, CornerRadius::ZERO, VIEWER_BG);
    let e = &app.edit;
    if e.p.clips.is_empty() {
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
            t("…eða tvísmelltu á þau. S = klippa, T = texti, „+ Tónlist“ fyrir hljóð.", "…or double-click them. S = cut, T = text, “+ Music” for sound."),
            FontId::proportional(13.0),
            Color32::from_gray(110),
        );
        return;
    }
    let canvas = canvas_rect(e, area);
    painter.rect_filled(canvas, CornerRadius::ZERO, Color32::BLACK);
    let at = e.locate(e.playhead);
    let level = at
        .map(|(i, local, _)| {
            let c = &e.p.clips[i];
            fade(local, c.dur(), c.fade_in, c.fade_out)
        })
        .unwrap_or(1.0);
    if let (Some(tex), Some((i, local, _))) = (&e.tex, at) {
        let cp = painter.with_clip_rect(canvas.intersect(area));
        let cur = &e.p.clips[i];
        let fit = e.p.export.fit;
        let gray = |k: f32| Color32::from_gray((255.0 * k.clamp(0.0, 1.0)).round() as u8);
        let trans = cur.trans.filter(|tr| local < tr.dur).zip(e.tex_prev.as_ref()).zip(e.prev_of(i));
        match trans {
            Some(((tr, ptex), prev)) => {
                let k = (local / tr.dur.max(1e-6)) as f32;
                let w = canvas.width();
                match tr.kind {
                    TransKind::Dissolve => {
                        draw_frame(&cp, canvas, ptex, prev, fit, Color32::WHITE, 0.0);
                        draw_frame(&cp, canvas, tex, cur, fit, gray(level).gamma_multiply(k), 0.0);
                    }
                    TransKind::Black => {
                        if k < 0.5 {
                            draw_frame(&cp, canvas, ptex, prev, fit, gray(1.0 - 2.0 * k), 0.0);
                        } else {
                            draw_frame(&cp, canvas, tex, cur, fit, gray((2.0 * k - 1.0) * level), 0.0);
                        }
                    }
                    TransKind::Wipe => {
                        draw_frame(&cp, canvas, ptex, prev, fit, Color32::WHITE, 0.0);
                        let reveal = Rect::from_min_max(Pos2::new(canvas.right() - w * k, canvas.top()), canvas.max);
                        draw_frame(&cp.with_clip_rect(reveal.intersect(cp.clip_rect())), canvas, tex, cur, fit, gray(level), 0.0);
                    }
                    TransKind::Slide => {
                        draw_frame(&cp, canvas, ptex, prev, fit, Color32::WHITE, -w * k);
                        draw_frame(&cp, canvas, tex, cur, fit, gray(level), w * (1.0 - k));
                    }
                }
            }
            None => draw_frame(&cp, canvas, tex, cur, fit, gray(level), 0.0),
        }
    } else {
        painter.text(canvas.center(), Align2::CENTER_CENTER, t("Hleð…", "Loading…"), FontId::proportional(18.0), TEXT_DIM);
    }
    // Textar sem sjást núna.
    let tp = painter.with_clip_rect(canvas.intersect(area));
    for x in &e.p.texts {
        if e.playhead >= x.start && e.playhead < x.start + x.dur && !x.text.trim().is_empty() {
            draw_text_preview(&tp, canvas, x, e.sel == Some(Sel::Text(x.id)));
        }
    }
    painter.rect_stroke(canvas, CornerRadius::ZERO, Line::new(1.0_f32, Color32::from_gray(45)), StrokeKind::Outside);
    // Nafn klippunnar og snið.
    if let Some((i, _, _)) = at {
        let (w, h) = e.p.out_dims();
        let name = format!("{}   ·   {} {w}×{h}", e.p.clips[i].name(), e.p.export.canvas.short());
        let g = painter.layout_no_wrap(name, FontId::proportional(12.0), Color32::from_gray(200));
        let r = Rect::from_min_size(area.left_top() + Vec2::new(10.0, 10.0), g.size() + Vec2::new(12.0, 6.0));
        painter.rect_filled(r, CornerRadius::same(4), Color32::from_black_alpha(150));
        painter.galley(r.min + Vec2::new(6.0, 3.0), g, Color32::WHITE);
    }
}

/// Teiknar ramma klippu í myndflötinn: passa/fylla, snúningur og speglun (`dx` = hliðrun).
fn draw_frame(painter: &egui::Painter, canvas: Rect, tex: &egui::TextureHandle, c: &Clip, fit: Fit, tint: Color32, dx: f32) {
    let mut sz = tex.size_vec2();
    let quarter = c.rotate % 4;
    if quarter % 2 == 1 {
        sz = Vec2::new(sz.y, sz.x);
    }
    let s = match fit {
        Fit::Fit => (canvas.width() / sz.x).min(canvas.height() / sz.y),
        Fit::Fill => (canvas.width() / sz.x).max(canvas.height() / sz.y),
    };
    let r = Rect::from_center_size(canvas.center() + Vec2::new(dx, 0.0), sz * s);
    // Horn myndarinnar (uv) sett á horn reitsins: efst-vinstri, efst-hægri, neðst-hægri, neðst-vinstri.
    let mut uv = [Pos2::new(0.0, 0.0), Pos2::new(1.0, 0.0), Pos2::new(1.0, 1.0), Pos2::new(0.0, 1.0)];
    if c.mirror {
        uv = [uv[1], uv[0], uv[3], uv[2]];
    }
    // Snúningur réttsælis: horn reitsins fá uv frá horninu „á undan“.
    uv.rotate_right(quarter as usize);
    let corners = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    let mut mesh = egui::Mesh::with_texture(tex.id());
    for (p, t) in corners.iter().zip(uv.iter()) {
        mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv: *t, color: tint });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(egui::Shape::mesh(mesh));
}

fn draw_text_preview(painter: &egui::Painter, canvas: Rect, x: &TextItem, selected: bool) {
    let size = (canvas.height() * x.size).max(4.0);
    let colour = Color32::from_rgb(x.colour[0], x.colour[1], x.colour[2]);
    let mut job = LayoutJob::simple(x.text.clone(), FontId::proportional(size), colour, canvas.width() * 0.9);
    job.halign = egui::Align::Center;
    let galley = painter.layout_job(job);
    let gh = galley.size().y;
    let y = match x.pos {
        TextPos::Top => canvas.top() + canvas.height() * 0.06,
        TextPos::Center => canvas.center().y - gh / 2.0,
        TextPos::Bottom => canvas.bottom() - canvas.height() * 0.08 - gh,
    };
    let pos = Pos2::new(canvas.center().x, y);
    let r = galley.rect.translate(pos.to_vec2()).expand(size * 0.3);
    if x.background {
        painter.rect_filled(r, CornerRadius::same(2), Color32::from_black_alpha(140));
    }
    if x.outline {
        let o = (size * 0.06).max(1.0);
        for (dx, dy) in [(-1.0, -1.0), (0.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (0.0, 1.0), (1.0, 1.0)] {
            painter.galley_with_override_text_color(pos + Vec2::new(dx * o, dy * o), galley.clone(), Color32::BLACK);
        }
    }
    painter.galley(pos, galley, colour);
    if selected {
        painter.rect_stroke(r.expand(2.0), CornerRadius::same(3), Line::new(1.0_f32, SNAP_COLOUR), StrokeKind::Outside);
    }
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(title).strong().color(Color32::from_gray(225)));
}

fn ui_props(app: &mut RynirApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    let before = app.edit.p.clone();
    let mut changed = false;
    let mut act_dup = false;
    let mut act_del = false;
    let mut act_freeze = false;
    let e = &mut app.edit;
    match e.sel {
        Some(Sel::Trans(id)) => {
            let idx = e.p.clips.iter().position(|c| c.id == id);
            let max = idx.map(|i| e.trans_max(i)).unwrap_or(0.0);
            if let Some(tr) = idx.and_then(|i| e.p.clips[i].trans.as_mut()) {
                ui.heading(t("Millifærsla", "Transition"));
                ui.label(egui::RichText::new(t("Á milli tveggja klippa. Fyrri klippan heldur síðasta rammanum á meðan.", "Between two clips. The first clip holds its last frame meanwhile.")).small().color(TEXT_DIM));
                section(ui, t("Gerð", "Type"));
                ui.horizontal_wrapped(|ui| {
                    for k in TransKind::ALL {
                        if ui.selectable_label(tr.kind == k, k.name()).clicked() {
                            tr.kind = k;
                            changed = true;
                        }
                    }
                });
                section(ui, t("Lengd", "Length"));
                changed |= ui.add(egui::Slider::new(&mut tr.dur, MIN_CLIP..=max.max(MIN_CLIP)).suffix(" s").fixed_decimals(2)).changed();
            }
        }
        Some(Sel::Clip(id)) => {
            if let Some(c) = e.p.clips.iter_mut().find(|c| c.id == id) {
                let still = c.hold.is_some();
                let photo = is_image(&c.path);
                ui.heading(if photo {
                    t("Ljósmynd", "Photo")
                } else if still {
                    t("Frystur rammi", "Freeze frame")
                } else {
                    t("Klippa", "Clip")
                });
                ui.label(egui::RichText::new(c.name()).small().color(TEXT_DIM));
                if let Some(h) = c.hold.as_mut() {
                    section(ui, t("Lengd", "Length"));
                    changed |= ui.add(egui::DragValue::new(h).range(MIN_CLIP..=3600.0).speed(0.05).suffix(" s").max_decimals(2)).changed();
                } else {
                    section(ui, t("Hraði", "Speed"));
                    changed |= ui.add(egui::Slider::new(&mut c.speed, 0.25..=4.0).logarithmic(true).suffix("×").fixed_decimals(2)).changed();
                    ui.horizontal_wrapped(|ui| {
                        for s in [0.5, 1.0, 1.5, 2.0, 3.0] {
                            if ui.selectable_label((c.speed - s).abs() < 1e-3, format!("{s}×")).clicked() {
                                c.speed = s;
                                changed = true;
                            }
                        }
                    });
                    section(ui, t("Hljóð", "Sound"));
                    let mut v = c.volume * 100.0;
                    if ui.add_enabled(!c.muted, egui::Slider::new(&mut v, 0.0..=200.0).suffix(" %").fixed_decimals(0)).changed() {
                        c.volume = v / 100.0;
                        changed = true;
                    }
                    changed |= ui.checkbox(&mut c.muted, t("Ekkert hljóð", "Mute")).changed();
                    if !c.has_audio() && c.info.is_some() {
                        ui.label(egui::RichText::new(t("Þessi klippa er hljóðlaus.", "This clip has no sound.")).small().color(TEXT_DIM));
                    }
                }
                section(ui, t("Litir", "Colour"));
                egui::Grid::new("clip-adjust").num_columns(2).show(ui, |ui| {
                    for (label, v) in [
                        (t("Birta", "Brightness"), &mut c.adjust.brightness),
                        (t("Birtuskil", "Contrast"), &mut c.adjust.contrast),
                        (t("Mettun", "Saturation"), &mut c.adjust.saturation),
                        (t("Hlýja", "Warmth"), &mut c.adjust.warmth),
                    ] {
                        ui.label(label);
                        changed |= ui.add(egui::Slider::new(v, -50.0..=50.0).fixed_decimals(0)).changed();
                        ui.end_row();
                    }
                });
                section(ui, t("Litasía", "Filter"));
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(c.look.is_none(), t("Engin", "None")).clicked() {
                        c.look = None;
                        changed = true;
                    }
                    for l in Look::ALL {
                        let on = c.look.map(|s| s.look == l).unwrap_or(false);
                        if ui.selectable_label(on, l.name()).clicked() {
                            let strength = c.look.map(|s| s.strength).unwrap_or(80.0);
                            c.look = Some(LookSel { look: l, strength });
                            changed = true;
                        }
                    }
                });
                if let Some(s) = c.look.as_mut() {
                    ui.horizontal(|ui| {
                        ui.label(t("Styrkur", "Strength"));
                        changed |= ui.add(egui::Slider::new(&mut s.strength, 0.0..=100.0).suffix(" %").fixed_decimals(0)).changed();
                    });
                }
                if ui.small_button(t("Núllstilla liti", "Reset colours")).clicked() {
                    c.adjust = Adjust::default();
                    c.look = None;
                    changed = true;
                }
                section(ui, t("Mynd", "Picture"));
                ui.horizontal(|ui| {
                    changed |= ui.checkbox(&mut c.mirror, t("Spegla", "Mirror")).changed();
                    if ui.button(t("↻ Snúa 90°", "↻ Rotate 90°")).clicked() {
                        c.rotate = (c.rotate + 1) % 4;
                        changed = true;
                    }
                    if c.rotate > 0 {
                        ui.label(egui::RichText::new(format!("{}°", c.rotate as u32 * 90)).color(TEXT_DIM));
                    }
                });
                if !still && ui.button(t("❄ Frysta ramma við spilunarlínu", "❄ Freeze frame at playhead")).on_hover_text(t("Setur 3 s kyrrmynd af rammanum inn í klippuna", "Inserts a 3 s still of the frame into the clip")).clicked() {
                    act_freeze = true;
                }
                section(ui, t("Dofna", "Fade"));
                let maxf = (c.dur() / 2.0).clamp(0.0, 5.0);
                ui.horizontal(|ui| {
                    ui.label(t("Inn", "In"));
                    changed |= ui.add(egui::Slider::new(&mut c.fade_in, 0.0..=maxf).suffix(" s").fixed_decimals(1)).changed();
                });
                ui.horizontal(|ui| {
                    ui.label(t("Út", "Out"));
                    changed |= ui.add(egui::Slider::new(&mut c.fade_out, 0.0..=maxf).suffix(" s").fixed_decimals(1)).changed();
                });
                c.fade_in = c.fade_in.min(maxf);
                c.fade_out = c.fade_out.min(maxf);
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tf!(
                        "Lengd á tímalínu: {} (úr {} af upptökunni)",
                        "On the timeline: {} (from {} of footage)",
                        fmt_len(c.dur()),
                        fmt_len(c.src_dur())
                    ))
                    .small()
                    .color(TEXT_DIM),
                );
            }
        }
        Some(Sel::Text(id)) => {
            if let Some(x) = e.p.texts.iter_mut().find(|x| x.id == id) {
                ui.heading(t("Texti", "Text"));
                changed |= ui
                    .add(egui::TextEdit::multiline(&mut x.text).desired_rows(3).desired_width(f32::INFINITY).hint_text(t("Skrifaðu texta…", "Type some text…")))
                    .changed();
                section(ui, t("Staðsetning", "Position"));
                ui.horizontal(|ui| {
                    for (p, l) in [(TextPos::Top, t("Efst", "Top")), (TextPos::Center, t("Miðja", "Middle")), (TextPos::Bottom, t("Neðst", "Bottom"))] {
                        if ui.selectable_label(x.pos == p, l).clicked() {
                            x.pos = p;
                            changed = true;
                        }
                    }
                });
                section(ui, t("Stærð", "Size"));
                let mut s = x.size * 100.0;
                if ui.add(egui::Slider::new(&mut s, 3.0..=16.0).suffix(" %").fixed_decimals(1)).changed() {
                    x.size = s / 100.0;
                    changed = true;
                }
                section(ui, t("Litur", "Colour"));
                ui.horizontal(|ui| {
                    for c in TEXT_COLOURS {
                        let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                        let col = Color32::from_rgb(c[0], c[1], c[2]);
                        ui.painter().circle_filled(r.center(), 9.0, col);
                        let on = x.colour == c;
                        ui.painter().circle_stroke(r.center(), 10.0, Line::new(if on { 2.0_f32 } else { 1.0 }, if on { Color32::WHITE } else { Color32::from_gray(70) }));
                        if resp.clicked() {
                            x.colour = c;
                            changed = true;
                        }
                    }
                    changed |= ui.color_edit_button_srgb(&mut x.colour).changed();
                });
                changed |= ui.checkbox(&mut x.background, t("Dökkur bakgrunnur", "Dark background")).changed();
                changed |= ui.checkbox(&mut x.outline, t("Útlína", "Outline")).changed();
                section(ui, t("Tími", "Timing"));
                egui::Grid::new("text-time").num_columns(2).show(ui, |ui| {
                    ui.label(t("Byrjar", "Starts"));
                    changed |= ui.add(egui::DragValue::new(&mut x.start).range(0.0..=36000.0).speed(0.05).suffix(" s").max_decimals(2)).changed();
                    ui.end_row();
                    ui.label(t("Lengd", "Length"));
                    changed |= ui.add(egui::DragValue::new(&mut x.dur).range(MIN_TEXT..=36000.0).speed(0.05).suffix(" s").max_decimals(2)).changed();
                    ui.end_row();
                });
            }
        }
        Some(Sel::Music(id)) => {
            if let Some(m) = e.p.music.iter_mut().find(|m| m.id == id) {
                ui.heading(t("Tónlist", "Music"));
                ui.label(egui::RichText::new(file_name(&m.path)).small().color(TEXT_DIM));
                section(ui, t("Hljóðstyrkur", "Volume"));
                let mut v = m.volume * 100.0;
                if ui.add(egui::Slider::new(&mut v, 0.0..=200.0).suffix(" %").fixed_decimals(0)).changed() {
                    m.volume = v / 100.0;
                    changed = true;
                }
                section(ui, t("Dofna", "Fade"));
                let maxf = (m.dur() / 2.0).clamp(0.0, 10.0);
                ui.horizontal(|ui| {
                    ui.label(t("Inn", "In"));
                    changed |= ui.add(egui::Slider::new(&mut m.fade_in, 0.0..=maxf).suffix(" s").fixed_decimals(1)).changed();
                });
                ui.horizontal(|ui| {
                    ui.label(t("Út", "Out"));
                    changed |= ui.add(egui::Slider::new(&mut m.fade_out, 0.0..=maxf).suffix(" s").fixed_decimals(1)).changed();
                });
                m.fade_in = m.fade_in.min(maxf);
                m.fade_out = m.fade_out.min(maxf);
                section(ui, t("Tími", "Timing"));
                ui.horizontal(|ui| {
                    ui.label(t("Byrjar", "Starts"));
                    changed |= ui.add(egui::DragValue::new(&mut m.start).range(0.0..=36000.0).speed(0.05).suffix(" s").max_decimals(2)).changed();
                });
                ui.label(egui::RichText::new(tf!("Lengd: {}", "Length: {}", fmt_len(m.dur()))).small().color(TEXT_DIM));
            }
        }
        None => {
            ui.heading(t("Verkefni", "Project"));
            ui.label(
                egui::RichText::new(t("Ekkert valið. Smelltu á klippu, texta eða tónlist til að breyta.", "Nothing selected. Click a clip, text or music to change it."))
                    .small()
                    .color(TEXT_DIM),
            );
            section(ui, t("Snið", "Format"));
            let mut canvas = e.p.export.canvas;
            egui::ComboBox::from_id_salt("edit-canvas").width(ui.available_width()).selected_text(canvas.label()).show_ui(ui, |ui| {
                for c in Canvas::ALL {
                    ui.selectable_value(&mut canvas, c, c.label());
                }
            });
            if canvas != e.p.export.canvas {
                e.p.export.canvas = canvas;
                changed = true;
            }
            ui.horizontal(|ui| {
                for (f, l, tip) in [
                    (Fit::Fit, t("Passa", "Fit"), t("Allt myndbandið sést (svartir kantar)", "Show the whole video (black bars)")),
                    (Fit::Fill, t("Fylla", "Fill"), t("Fylla flötinn (skorið af köntum)", "Fill the frame (edges cropped)")),
                ] {
                    if ui.selectable_label(e.p.export.fit == f, l).on_hover_text(tip).clicked() {
                        e.p.export.fit = f;
                        changed = true;
                    }
                }
            });
            section(ui, t("Gæði", "Quality"));
            let mut q = e.p.export.quality;
            egui::ComboBox::from_id_salt("edit-quality").width(ui.available_width()).selected_text(q.label()).show_ui(ui, |ui| {
                for v in [Quality::High, Quality::Standard, Quality::Small] {
                    ui.selectable_value(&mut q, v, v.label());
                }
            });
            if q != e.p.export.quality {
                e.p.export.quality = q;
                changed = true;
            }
            section(ui, t("Rammar á sekúndu", "Frame rate"));
            let mut fps = e.p.export.fps;
            let fps_label = |f: u32| if f == 0 { t("Eins og fyrsta klippan", "Like the first clip").to_string() } else { format!("{f}") };
            egui::ComboBox::from_id_salt("edit-fps").width(ui.available_width()).selected_text(fps_label(fps)).show_ui(ui, |ui| {
                for v in [0, 24, 25, 30, 50, 60] {
                    ui.selectable_value(&mut fps, v, fps_label(v));
                }
            });
            if fps != e.p.export.fps {
                e.p.export.fps = fps;
                changed = true;
            }
            section(ui, t("Upplausn", "Resolution"));
            let mut res = e.p.export.res;
            let res_label = |r: u32| match r {
                0 => t("Sjálfgefin fyrir sniðið", "Default for the format").to_string(),
                1440 => "1440p (2K)".to_string(),
                2160 => "2160p (4K)".to_string(),
                r => format!("{r}p"),
            };
            egui::ComboBox::from_id_salt("edit-res").width(ui.available_width()).selected_text(res_label(res)).show_ui(ui, |ui| {
                for v in [0, 480, 720, 1080, 1440, 2160] {
                    ui.selectable_value(&mut res, v, res_label(v));
                }
            });
            if res != e.p.export.res {
                e.p.export.res = res;
                changed = true;
            }
            let (w, h) = e.p.out_dims();
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(tf!("Útkoma: {w}×{h}, {:.2} r/s, {}", "Output: {w}×{h}, {:.2} fps, {}", e.p.fps(), fmt_len(e.total())))
                    .small()
                    .color(TEXT_DIM),
            );
            ui.add_space(10.0);
            section(ui, t("Flýtilyklar", "Shortcuts"));
            for (k, d) in [
                ("S", t("Skera við spilunarlínu", "Cut at the playhead")),
                ("T", t("Nýr texti", "New text")),
                ("Ctrl+D", t("Afrita valið", "Duplicate selection")),
                ("F", t("Frysta ramma", "Freeze frame")),
                ("Delete", t("Eyða völdu", "Delete selection")),
                ("◆", t("Smelltu á skil klippa: millifærsla", "Click a join between clips: transition")),
                (t("Ctrl+hjól", "Ctrl+wheel"), t("Aðdráttur á tímalínu", "Zoom the timeline")),
                ("Shift", t("Án seguls á meðan dregið er", "No snapping while dragging")),
            ] {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(k).monospace().color(ACCENT));
                    ui.label(egui::RichText::new(d).small());
                });
            }
        }
    }
    if let Some(sel) = e.sel {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if !matches!(sel, Sel::Trans(_)) {
                act_dup = ui.button(t("Afrita", "Duplicate")).on_hover_text("Ctrl+D").clicked();
            }
            act_del = ui.button(t("🗑 Eyða", "🗑 Delete")).on_hover_text("Delete").clicked();
        });
    }
    if changed {
        if !e.prop_session {
            e.undo.push(before);
            if e.undo.len() > 100 {
                e.undo.remove(0);
            }
            e.redo.clear();
            e.prop_session = true;
        }
        e.after_change();
    }
    if !ctx.input(|i| i.pointer.any_down()) && !ctx.wants_keyboard_input() {
        e.prop_session = false;
    }
    if act_dup {
        e.duplicate_selected();
    }
    if act_del {
        e.remove_selected();
    }
    if act_freeze {
        e.freeze_frame();
    }
}

fn ui_controls(app: &mut RynirApp, ui: &mut egui::Ui) {
    let has = !app.edit.p.clips.is_empty();
    let play_label = if app.edit.playing { "⏸" } else { "▶" };
    let play = egui::Button::new(egui::RichText::new(play_label).size(16.0).color(Color32::WHITE)).fill(HIGHLIGHT).min_size(Vec2::new(44.0, 28.0));
    if ui.add_enabled(has, play).on_hover_text(t("Spila / stöðva (bil)", "Play / pause (Space)")).clicked() {
        app.edit.toggle_play();
    }
    let fps = app.edit.fps();
    ui.label(
        egui::RichText::new(format!("{} / {}", fmt_tc(app.edit.playhead, fps), fmt_tc(app.edit.total(), fps)))
            .monospace()
            .size(13.0)
            .color(Color32::from_gray(220)),
    );
    ui.add_space(6.0);
    if ui
        .add_enabled(has, egui::Button::new(t("✂ Klippa", "✂ Cut")))
        .on_hover_text(t("Skera í tvennt við spilunarlínuna (S)", "Split at the playhead (S)"))
        .clicked()
        && !app.edit.split()
    {
        app.say(t("Færðu spilunarlínuna inn í klippu til að skera hana.", "Move the playhead inside a clip to cut it."));
    }
    if ui
        .button(t("+ Myndbönd/myndir…", "+ Videos/photos…"))
        .on_hover_text(t("Velja myndbönd eða ljósmyndir til að bæta aftast", "Pick videos or photos to add at the end"))
        .clicked()
    {
        let mut exts: Vec<&str> = crate::media::VIDEO_EXTENSIONS.to_vec();
        exts.extend_from_slice(IMAGE_EXTENSIONS);
        let mut d = rfd::FileDialog::new().add_filter(t("Myndbönd og myndir", "Videos and photos"), &exts);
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
    if ui.button(t("+ Texti", "+ Text")).on_hover_text(t("Texti á myndina við spilunarlínuna (T)", "Text on the picture at the playhead (T)")).clicked() {
        app.edit.add_text();
    }
    if ui
        .button(t("+ Tónlist…", "+ Music…"))
        .on_hover_text(t("Hljóðskrá undir myndinni, frá spilunarlínunni", "A sound file under the picture, from the playhead"))
        .clicked()
    {
        let mut exts: Vec<&str> = AUDIO_EXTENSIONS.to_vec();
        exts.extend_from_slice(crate::media::VIDEO_EXTENSIONS);
        let mut d = rfd::FileDialog::new().add_filter(t("Hljóð", "Audio"), &exts);
        if let Some(dir) = app.browse_root() {
            d = d.set_directory(dir);
        }
        if let Some(f) = d.pick_file() {
            let tools = app.tools.clone();
            let at = app.edit.playhead;
            app.edit.add_music(tools.as_ref(), &f, at);
        }
    }
    if ui.add_enabled(!app.edit.undo.is_empty(), egui::Button::new(t("Afturkalla", "Undo"))).on_hover_text("Ctrl+Z").clicked() {
        app.edit.do_undo(false);
    }
    if ui.add_enabled(!app.edit.redo.is_empty(), egui::Button::new(t("Endurgera", "Redo"))).on_hover_text("Ctrl+Y").clicked() {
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
            ui.add(egui::ProgressBar::new(f).desired_width(220.0).text(tf!("Flyt út… {}%{left}", "Rendering… {}%{left}", (f * 100.0).round() as i64)));
        } else {
            let e = &app.edit;
            let ready = has && e.p.clips.iter().all(|c| c.info.is_some()) && e.p.music.iter().all(|m| m.length.is_some()) && e.total() > 0.0;
            let b = egui::Button::new(egui::RichText::new(t("⬇ Flytja út…", "⬇ Render…")).strong().color(Color32::WHITE)).fill(DONE).min_size(Vec2::new(0.0, 28.0));
            let (w, h) = e.p.out_dims();
            if ui
                .add_enabled(ready, b)
                .on_hover_text(tf!("Setja allt saman í eina MP4-skrá ({w}×{h})", "Put everything into one MP4 file ({w}×{h})"))
                .clicked()
            {
                start_render(app);
            }
            // Aðdráttur.
            let e = &mut app.edit;
            if ui.small_button("+").on_hover_text(t("Aðdráttur inn (Ctrl+hjól)", "Zoom in (Ctrl+wheel)")).clicked() {
                e.zoom = (e.zoom * 1.5).min(200.0);
            }
            if ui.small_button(t("Allt", "Fit")).on_hover_text(t("Sýna alla tímalínuna", "Show the whole timeline")).clicked() {
                e.zoom = 1.0;
                e.scroll = 0.0;
            }
            if ui.small_button("−").on_hover_text(t("Aðdráttur út", "Zoom out")).clicked() {
                e.zoom = (e.zoom / 1.5).max(1.0);
            }
        }
    });
}

fn ui_drag_label(ctx: &egui::Context) {
    let Some(p) = egui::DragAndDrop::payload::<LibDrag>(ctx) else { return };
    let Some(pos) = ctx.pointer_hover_pos() else { return };
    let name = file_name(&p.0);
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
    let ruler = Rect::from_min_size(area.min, Vec2::new(area.width(), RULER_H));
    let video = Rect::from_min_size(Pos2::new(area.left(), ruler.bottom() + LANE_GAP), Vec2::new(area.width(), VIDEO_H));
    let text = Rect::from_min_size(Pos2::new(area.left(), video.bottom() + LANE_GAP), Vec2::new(area.width(), TEXT_H));
    let music = Rect::from_min_size(Pos2::new(area.left(), text.bottom() + LANE_GAP), Vec2::new(area.width(), MUSIC_H));
    let painter = ui.painter().with_clip_rect(area);
    let (no_text, no_music) = (app.edit.p.texts.is_empty(), app.edit.p.music.is_empty());
    for (r, label) in [
        (video, ""),
        (text, if no_text { t("Texti – ýttu á T", "Text – press T") } else { "" }),
        (music, if no_music { t("Tónlist – „+ Tónlist“ eða dragðu skrá hingað", "Music – “+ Music” or drag a file here") } else { "" }),
    ] {
        painter.rect_filled(r, CornerRadius::same(5), Color32::from_rgb(0x1B, 0x1D, 0x21));
        if !label.is_empty() {
            painter.text(r.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(11.0), Color32::from_gray(70));
        }
    }

    // Kvarði: aðdráttur og skrun.
    let view_w = (area.width() - 12.0).max(50.0);
    let e = &mut app.edit;
    let total = e.total();
    let items_end = e.p.texts.iter().map(|x| x.start + x.dur).chain(e.p.music.iter().map(|m| m.end())).fold(0.0_f64, f64::max);
    let span_live = total.max(items_end).max(5.0) * 1.03;
    let (pps, span) = match e.frozen {
        Some(f) => f,
        None => {
            let fit = (view_w / span_live as f32).max(0.5);
            // Ctrl+hjól = aðdráttur um bendilinn, hjól = skrun.
            if let Some(hp) = ctx.pointer_hover_pos().filter(|p| area.contains(*p)) {
                let (delta, zoomd) = ctx.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
                if (zoomd - 1.0).abs() > 1e-4 {
                    let old = fit * e.zoom;
                    let t_at = (hp.x - (area.left() + 6.0) + e.scroll) / old;
                    e.zoom = (e.zoom * zoomd).clamp(1.0, 200.0);
                    e.scroll = t_at * fit * e.zoom - (hp.x - (area.left() + 6.0));
                } else if delta.x != 0.0 || delta.y != 0.0 {
                    e.scroll -= delta.x + delta.y;
                }
            }
            (fit * e.zoom, span_live)
        }
    };
    let content_w = span as f32 * pps;
    // Fylgja spilunarlínunni meðan spilað er.
    if e.playing {
        let px = e.playhead as f32 * pps - e.scroll;
        if px > view_w - 30.0 || px < 0.0 {
            e.scroll = e.playhead as f32 * pps - view_w * 0.15;
        }
    }
    e.scroll = e.scroll.clamp(0.0, (content_w - view_w).max(0.0));
    let x0 = area.left() + 6.0 - e.scroll;
    let to_x = |t: f64| x0 + t as f32 * pps;
    let to_t = |x: f32| ((x - x0) / pps) as f64;
    let tol = (SNAP_PX / pps) as f64;

    let step = [0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0].into_iter().find(|s| *s as f32 * pps >= 70.0).unwrap_or(1200.0);
    let mut s = (to_t(area.left()) / step).floor().max(0.0) * step;
    let end = to_t(area.right());
    while s <= end {
        let x = to_x(s);
        painter.line_segment([Pos2::new(x, ruler.bottom() - 6.0), Pos2::new(x, ruler.bottom())], Line::new(1.0_f32, Color32::from_gray(90)));
        painter.text(Pos2::new(x + 3.0, ruler.top() + 1.0), Align2::LEFT_TOP, fmt_len(s), FontId::proportional(10.5), Color32::from_gray(120));
        s += step;
    }

    // Staðsetning allra hluta.
    let mut xs: Vec<(u64, f32, f32)> = Vec::new();
    let mut acc = 0.0;
    for c in &e.p.clips {
        xs.push((c.id, to_x(acc), to_x(acc + c.dur())));
        acc += c.dur();
    }
    let mut hits: Vec<(Sel, Rect)> = Vec::new();
    for (id, a, b) in &xs {
        hits.push((Sel::Clip(*id), Rect::from_min_max(Pos2::new(*a, video.top()), Pos2::new(*b, video.bottom()))));
    }
    for x in &e.p.texts {
        hits.push((Sel::Text(x.id), Rect::from_min_max(Pos2::new(to_x(x.start), text.top()), Pos2::new(to_x(x.start + x.dur), text.bottom()))));
    }
    for m in &e.p.music {
        hits.push((Sel::Music(m.id), Rect::from_min_max(Pos2::new(to_x(m.start), music.top()), Pos2::new(to_x(m.end()), music.bottom()))));
    }
    // Hnappar á skilum klippa: millifærsla (síðast, svo þeir gangi fyrir).
    let joins: Vec<(u64, Rect, bool)> = e
        .p
        .clips
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(i, c)| xs.get(i).map(|x| (c.id, Rect::from_center_size(Pos2::new(x.1, video.center().y), Vec2::splat(18.0)), c.trans.is_some())))
        .collect();
    for (id, r, _) in &joins {
        hits.push((Sel::Trans(*id), *r));
    }
    let hit = |p: Pos2| -> Option<(Sel, i8)> {
        hits.iter().rev().find_map(|(sel, r)| {
            if r.expand2(Vec2::new(1.0, 0.0)).contains(p) {
                if matches!(sel, Sel::Trans(_)) {
                    return Some((*sel, 0));
                }
                let edge = EDGE_PX.min(r.width() / 3.0);
                Some((*sel, if p.x <= r.left() + edge { -1 } else if p.x >= r.right() - edge { 1 } else { 0 }))
            } else {
                None
            }
        })
    };

    // Músin.
    let resp = ui.interact(area, ui.id().with("edit-timeline"), Sense::click_and_drag());
    let hover = resp.hover_pos();
    if let Some(p) = hover {
        if let Some((_, edge)) = hit(p) {
            if edge != 0 {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
        }
    }
    let no_snap = ctx.input(|i| i.modifiers.shift);
    if resp.drag_started() {
        if let Some(p) = ctx.input(|i| i.pointer.press_origin()) {
            e.stop();
            match hit(p).filter(|_| !ruler.contains(p)) {
                None => e.drag = Some(Drag::Scrub),
                Some((sel, edge)) => {
                    e.sel = Some(sel);
                    e.frozen = Some((pps, span));
                    match sel {
                        Sel::Clip(id) => {
                            let i = e.p.clips.iter().position(|c| c.id == id).unwrap_or(0);
                            let c = &e.p.clips[i];
                            // Kyrrmyndir: brúnirnar breyta lengdinni (`hold`).
                            e.drag = Some(match edge {
                                -1 => Drag::ClipTrimIn { id, start: c.hold.unwrap_or(c.src_in), x0: p.x },
                                1 => Drag::ClipTrimOut { id, start: c.hold.unwrap_or(c.src_out), x0: p.x },
                                _ => Drag::ClipMove { id, grab_dx: p.x - xs[i].1 },
                            });
                            if edge != 0 {
                                e.push_undo();
                            }
                        }
                        Sel::Text(id) => {
                            if let Some((s0, d0)) = e.p.texts.iter().find(|x| x.id == id).map(|x| (x.start, x.dur)) {
                                e.push_undo();
                                e.drag = Some(Drag::Item { sel, part: edge, start0: s0, a0: d0, b0: 0.0, x0: p.x });
                            }
                        }
                        Sel::Music(id) => {
                            if let Some((s0, a0, b0)) = e.p.music.iter().find(|m| m.id == id).map(|m| (m.start, m.src_in, m.src_out)) {
                                e.push_undo();
                                e.drag = Some(Drag::Item { sel, part: edge, start0: s0, a0, b0, x0: p.x });
                            }
                        }
                        Sel::Trans(_) => e.drag = Some(Drag::Scrub),
                    }
                }
            }
        }
    }
    e.snap_line = None;
    if let (Some(p), true) = (resp.interact_pointer_pos(), resp.dragged()) {
        let pts_for = |e: &EditState, ex: Option<Sel>| if no_snap { Vec::new() } else { e.snap_points(ex) };
        match &e.drag {
            Some(Drag::Scrub) => {
                let mut pts = pts_for(e, None);
                pts.retain(|v| (*v - e.playhead).abs() > 1e-9);
                let (tt, snapped) = snap(to_t(p.x), &pts, tol);
                if snapped {
                    e.snap_line = Some(tt);
                }
                e.seek(tt);
            }
            Some(Drag::ClipTrimIn { id, start, x0: px }) => {
                let (id, start, px) = (*id, *start, *px);
                if let Some(i) = e.p.clips.iter().position(|c| c.id == id) {
                    let c = &mut e.p.clips[i];
                    let dt = ((p.x - px) / pps) as f64;
                    match c.hold {
                        Some(_) => c.hold = Some((start - dt).clamp(MIN_CLIP, 3600.0)),
                        None => c.src_in = (start + dt * c.speed).clamp(0.0, c.src_out - MIN_CLIP),
                    }
                    let st = e.start_of(i);
                    e.seek(st);
                }
            }
            Some(Drag::ClipTrimOut { id, start, x0: px }) => {
                let (id, start, px) = (*id, *start, *px);
                if let Some(i) = e.p.clips.iter().position(|c| c.id == id) {
                    let c = &mut e.p.clips[i];
                    let dt = ((p.x - px) / pps) as f64;
                    match c.hold {
                        Some(_) => c.hold = Some((start + dt).clamp(MIN_CLIP, 3600.0)),
                        None => {
                            let max = c.info.as_ref().map(|i| i.duration).unwrap_or(c.src_out).max(c.src_in + MIN_CLIP);
                            c.src_out = (start + dt * c.speed).clamp(c.src_in + MIN_CLIP, max);
                        }
                    }
                    let fr = 1.0 / c.fps();
                    let st = e.start_of(i) + e.p.clips[i].dur() - fr;
                    e.seek(st);
                }
            }
            Some(Drag::Item { sel, part, start0, a0, b0, x0: px }) => {
                let (sel, part, start0, a0, b0, px) = (*sel, *part, *start0, *a0, *b0, *px);
                let dt = ((p.x - px) / pps) as f64;
                let pts = pts_for(e, Some(sel));
                let mut line = None;
                match sel {
                    Sel::Text(id) => {
                        let end0 = start0 + a0;
                        if let Some(x) = e.p.texts.iter_mut().find(|x| x.id == id) {
                            match part {
                                0 => {
                                    let ns = (start0 + dt).max(0.0);
                                    let (s1, h1) = snap(ns, &pts, tol);
                                    let (e1, h2) = snap(ns + a0, &pts, tol);
                                    x.start = if h1 { s1 } else if h2 { (e1 - a0).max(0.0) } else { ns };
                                    line = if h1 { Some(s1) } else if h2 { Some(e1) } else { None };
                                }
                                -1 => {
                                    let (ns, h) = snap((start0 + dt).clamp(0.0, end0 - MIN_TEXT), &pts, tol);
                                    let ns = ns.clamp(0.0, end0 - MIN_TEXT);
                                    x.start = ns;
                                    x.dur = end0 - ns;
                                    line = h.then_some(ns);
                                }
                                _ => {
                                    let (ne, h) = snap((end0 + dt).max(start0 + MIN_TEXT), &pts, tol);
                                    x.dur = (ne - x.start).max(MIN_TEXT);
                                    line = h.then_some(ne);
                                }
                            }
                        }
                    }
                    Sel::Music(id) => {
                        if let Some(m) = e.p.music.iter_mut().find(|m| m.id == id) {
                            let len = m.length.unwrap_or(b0);
                            let dur0 = b0 - a0;
                            match part {
                                0 => {
                                    let ns = (start0 + dt).max(0.0);
                                    let (s1, h1) = snap(ns, &pts, tol);
                                    let (e1, h2) = snap(ns + dur0, &pts, tol);
                                    m.start = if h1 { s1 } else if h2 { (e1 - dur0).max(0.0) } else { ns };
                                    line = if h1 { Some(s1) } else if h2 { Some(e1) } else { None };
                                }
                                -1 => {
                                    let lo = (-a0).max(-start0);
                                    let hi = (dur0 - MIN_CLIP).max(lo);
                                    let (ns, h) = snap(start0 + dt.clamp(lo, hi), &pts, tol);
                                    let d = (ns - start0).clamp(lo, hi);
                                    m.start = start0 + d;
                                    m.src_in = a0 + d;
                                    line = h.then_some(m.start);
                                }
                                _ => {
                                    let hi = (len - a0).max(MIN_CLIP);
                                    let (ne, h) = snap(start0 + (dur0 + dt).clamp(MIN_CLIP, hi), &pts, tol);
                                    m.src_out = (a0 + (ne - start0)).clamp(a0 + MIN_CLIP, len.max(a0 + MIN_CLIP));
                                    line = h.then_some(ne);
                                }
                            }
                        }
                    }
                    Sel::Clip(_) | Sel::Trans(_) => {}
                }
                e.snap_line = line;
                e.shown = None;
            }
            _ => {}
        }
    }
    if resp.drag_stopped() {
        if let Some(Drag::ClipMove { id, .. }) = e.drag {
            if let Some(p) = resp.interact_pointer_pos().or(hover).or(ctx.pointer_latest_pos()) {
                let to = insert_index(&xs, p.x, Some(id));
                if let Some(from) = e.p.clips.iter().position(|c| c.id == id) {
                    let mut order: Vec<u64> = e.p.clips.iter().filter(|c| c.id != id).map(|c| c.id).collect();
                    order.insert(to.min(order.len()), id);
                    if order != e.p.clips.iter().map(|c| c.id).collect::<Vec<_>>() {
                        e.push_undo();
                        let c = e.p.clips.remove(from);
                        let to = to.min(e.p.clips.len());
                        e.p.clips.insert(to, c);
                        let st = e.start_of(to);
                        e.after_change();
                        e.seek(st);
                    }
                }
            }
        } else if e.drag.is_some() && !matches!(e.drag, Some(Drag::Scrub)) {
            e.after_change();
        }
        e.drag = None;
        e.frozen = None;
        e.snap_line = None;
    }
    if resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let picked = hit(p).filter(|_| !ruler.contains(p)).map(|(s, _)| s);
            let playing = e.playing;
            if let Some(Sel::Trans(id)) = picked {
                // Smellt á skil: millifærslu bætt við (eða hún valin); spilunarlínan rétt á undan skilunum.
                e.add_transition(id);
                let i = e.p.clips.iter().position(|c| c.id == id).unwrap_or(0);
                let st = e.start_of(i) + 0.001;
                e.seek(st);
            } else {
                e.sel = picked;
                e.seek(to_t(p.x));
            }
            e.playing = playing;
        }
    }

    // Myndband úr safninu dregið hingað: á myndbandsrásina eða tónlistarrásina.
    let lib_drag = egui::DragAndDrop::payload::<LibDrag>(ctx);
    let mut drop_marker: Option<(f32, Rect)> = None;
    let mut dropped: Option<(PathBuf, Option<usize>, f64)> = None;
    if let (Some(d), Some(p)) = (&lib_drag, ctx.pointer_latest_pos()) {
        let over = Rect::from_min_max(ui.max_rect().min, area.max).contains(p);
        if over {
            if music.expand(LANE_GAP).contains(p) {
                let (tt, _) = snap(to_t(p.x).max(0.0), &e.snap_points(None), tol);
                drop_marker = Some((to_x(tt), music));
                if ctx.input(|i| i.pointer.any_released()) {
                    egui::DragAndDrop::clear_payload(ctx);
                    dropped = Some((d.0.clone(), None, tt));
                }
            } else {
                let idx = insert_index(&xs, p.x, None);
                let mx = if idx < xs.len() { xs[idx].1 } else { xs.last().map(|x| x.2).unwrap_or(x0) };
                drop_marker = Some((mx, video));
                if ctx.input(|i| i.pointer.any_released()) {
                    egui::DragAndDrop::clear_payload(ctx);
                    dropped = Some((d.0.clone(), Some(idx), 0.0));
                }
            }
        }
    }

    // Teikna.
    let e = &app.edit;
    let moving = match e.drag {
        Some(Drag::ClipMove { id, grab_dx }) => Some((id, grab_dx)),
        _ => None,
    };
    let vr = video.shrink2(Vec2::new(0.0, 4.0));
    for (i, c) in e.p.clips.iter().enumerate() {
        let Some(&(_, a, b)) = xs.get(i) else { break };
        let mut r = Rect::from_min_max(Pos2::new(a + 1.0, vr.top()), Pos2::new(b - 1.0, vr.bottom()));
        let dragging = moving.map(|(id, _)| id == c.id).unwrap_or(false);
        if let (true, Some(p), Some((_, grab))) = (dragging, ctx.pointer_latest_pos(), moving) {
            let w = r.width();
            r = Rect::from_min_size(Pos2::new(p.x - grab, vr.top() - 3.0), Vec2::new(w, vr.height()));
        }
        draw_clip(app, &painter, r, c, i, dragging, e.sel == Some(Sel::Clip(c.id)));
    }
    // Skil klippa: millifærslur (fylltur tígull) eða „+“ þegar músin er nálægt.
    let near = ctx.pointer_hover_pos().filter(|p| video.expand(4.0).contains(*p));
    for (id, r, has) in &joins {
        let selected = e.sel == Some(Sel::Trans(*id));
        let close = near.map(|p| (p.x - r.center().x).abs() < 24.0).unwrap_or(false);
        if !*has && !close && !selected {
            continue;
        }
        let c = r.center();
        let pts = vec![Pos2::new(c.x, c.y - 8.0), Pos2::new(c.x + 8.0, c.y), Pos2::new(c.x, c.y + 8.0), Pos2::new(c.x - 8.0, c.y)];
        let fill = if *has { ACCENT } else { Color32::from_gray(60) };
        let stroke = if selected { Line::new(2.0_f32, Color32::WHITE) } else { Line::new(1.0_f32, Color32::from_black_alpha(160)) };
        painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
        if !*has {
            painter.text(c, Align2::CENTER_CENTER, "+", FontId::proportional(12.0), Color32::WHITE);
        }
    }
    if let Some(p) = hover {
        if let Some((Sel::Trans(id), _)) = hit(p) {
            let has = joins.iter().any(|(j, _, h)| *j == id && *h);
            egui::show_tooltip_at_pointer(ctx, ui.layer_id(), egui::Id::new("trans-tip"), |ui| {
                ui.label(if has { t("Millifærsla – smelltu til að breyta", "Transition – click to change") } else { t("Smelltu til að bæta við millifærslu", "Click to add a transition") });
            });
        }
    }
    for x in &e.p.texts {
        let r = Rect::from_min_max(Pos2::new(to_x(x.start) + 1.0, text.top() + 2.0), Pos2::new(to_x(x.start + x.dur) - 1.0, text.bottom() - 2.0));
        let first = x.text.lines().next().unwrap_or("").to_string();
        draw_bar(&painter, r, TEXT_FILL, &format!("T  {first}"), e.sel == Some(Sel::Text(x.id)), 0.0, 0.0, pps);
    }
    for m in &e.p.music {
        let r = Rect::from_min_max(Pos2::new(to_x(m.start) + 1.0, music.top() + 2.0), Pos2::new(to_x(m.end()) - 1.0, music.bottom() - 2.0));
        let label = if m.length.is_none() { format!("♫  {} · {}", file_name(&m.path), t("hleð…", "loading…")) } else { format!("♫  {}", file_name(&m.path)) };
        draw_bar(&painter, r, MUSIC_FILL, &label, e.sel == Some(Sel::Music(m.id)), m.fade_in, m.fade_out, pps);
    }
    if let (Some((id, _)), Some(p)) = (moving, ctx.pointer_latest_pos()) {
        let idx = insert_index(&xs, p.x, Some(id));
        let others: Vec<&(u64, f32, f32)> = xs.iter().filter(|x| x.0 != id).collect();
        let mx = if idx < others.len() { others[idx].1 } else { others.last().map(|x| x.2).unwrap_or(x0) };
        drop_marker = Some((mx, video));
    }
    if let Some((mx, lane)) = drop_marker {
        painter.line_segment([Pos2::new(mx, lane.top() - 2.0), Pos2::new(mx, lane.bottom() + 2.0)], Line::new(3.0_f32, SNAP_COLOUR));
    }
    if let Some(st) = e.snap_line {
        let x = to_x(st);
        painter.line_segment([Pos2::new(x, ruler.bottom()), Pos2::new(x, music.bottom())], Line::new(1.0_f32, SNAP_COLOUR));
    }
    if e.p.clips.is_empty() {
        painter.text(
            video.center(),
            Align2::CENTER_CENTER,
            t("Tímalínan er tóm – dragðu myndbönd hingað", "The timeline is empty – drag videos here"),
            FontId::proportional(13.0),
            Color32::from_gray(100),
        );
    }

    // Spilunarlína.
    let px = to_x(e.playhead);
    painter.line_segment([Pos2::new(px, ruler.top()), Pos2::new(px, music.bottom())], Line::new(2.0_f32, Color32::WHITE));
    painter.add(egui::Shape::convex_polygon(
        vec![Pos2::new(px - 6.0, ruler.top()), Pos2::new(px + 6.0, ruler.top()), Pos2::new(px, ruler.top() + 8.0)],
        Color32::WHITE,
        Line::NONE,
    ));

    // Skrunstika þegar aðdráttur er á.
    if content_w > view_w + 1.0 {
        let bar = Rect::from_min_max(Pos2::new(area.left() + 6.0, area.bottom() - 4.0), Pos2::new(area.right() - 6.0, area.bottom()));
        let frac = view_w / content_w;
        let pos = e.scroll / content_w;
        let thumb = Rect::from_min_size(Pos2::new(bar.left() + bar.width() * pos, bar.top()), Vec2::new((bar.width() * frac).max(20.0), bar.height()));
        painter.rect_filled(bar, CornerRadius::same(2), Color32::from_gray(35));
        painter.rect_filled(thumb, CornerRadius::same(2), Color32::from_gray(110));
    }

    if let Some((path, idx, at)) = dropped {
        let tools = app.tools.clone();
        match idx {
            Some(i) => app.edit.add(tools.as_ref(), &path, Some(i)),
            None => app.edit.add_music(tools.as_ref(), &path, at),
        }
        ctx.request_repaint();
    }
}

/// Texta- eða tónlistarbútur á tímalínunni.
#[allow(clippy::too_many_arguments)]
fn draw_bar(painter: &egui::Painter, r: Rect, fill: Color32, label: &str, selected: bool, fi: f64, fo: f64, pps: f32) {
    if r.width() < 1.0 {
        return;
    }
    painter.rect_filled(r, CornerRadius::same(4), fill);
    let p = painter.with_clip_rect(r.intersect(painter.clip_rect()));
    // Dofnun sýnd sem skáhalli í hornunum.
    let fade_c = Color32::from_white_alpha(90);
    if fi > 0.0 {
        let w = (fi as f32 * pps).min(r.width());
        p.line_segment([r.left_bottom(), Pos2::new(r.left() + w, r.top())], Line::new(1.5_f32, fade_c));
    }
    if fo > 0.0 {
        let w = (fo as f32 * pps).min(r.width());
        p.line_segment([Pos2::new(r.right() - w, r.top()), r.right_bottom()], Line::new(1.5_f32, fade_c));
    }
    p.text(r.left_center() + Vec2::new(6.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(11.5), Color32::WHITE);
    let stroke = if selected { Line::new(2.0_f32, Color32::WHITE) } else { Line::new(1.0_f32, Color32::from_black_alpha(120)) };
    painter.rect_stroke(r, CornerRadius::same(4), stroke, StrokeKind::Inside);
    if selected && r.width() > 24.0 {
        for x in [r.left() + 3.0, r.right() - 3.0] {
            painter.line_segment([Pos2::new(x, r.center().y - 6.0), Pos2::new(x, r.center().y + 6.0)], Line::new(2.0_f32, Color32::WHITE));
        }
    }
}

fn draw_clip(app: &RynirApp, painter: &egui::Painter, r: Rect, c: &Clip, i: usize, dragging: bool, selected: bool) {
    if r.width() < 1.0 {
        return;
    }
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
    let mut badges = Vec::new();
    if (c.speed - 1.0).abs() > 1e-3 {
        badges.push(format!("{}×", (c.speed * 100.0).round() / 100.0));
    }
    if c.muted {
        badges.push(t("hljóðlaust", "muted").to_string());
    } else if (c.volume - 1.0).abs() > 0.005 {
        badges.push(format!("{:.0}%", c.volume * 100.0));
    }
    if r.width() > 90.0 {
        badges.push(fmt_len(c.dur()));
    }
    if !badges.is_empty() {
        p.text(r.right_top() + Vec2::new(-5.0, 4.0), Align2::RIGHT_TOP, badges.join(" · "), FontId::proportional(10.5), Color32::from_gray(235));
    }
    // Dofnun.
    let pps = r.width() / c.dur().max(0.001) as f32;
    let fade_c = Color32::from_white_alpha(110);
    if c.fade_in > 0.0 {
        let w = (c.fade_in as f32 * pps).min(r.width());
        p.line_segment([r.left_bottom(), Pos2::new(r.left() + w, r.top())], Line::new(1.5_f32, fade_c));
    }
    if c.fade_out > 0.0 {
        let w = (c.fade_out as f32 * pps).min(r.width());
        p.line_segment([Pos2::new(r.right() - w, r.top()), r.right_bottom()], Line::new(1.5_f32, fade_c));
    }
    let stroke = if selected { Line::new(2.0_f32, Color32::WHITE) } else { Line::new(1.0_f32, Color32::from_black_alpha(120)) };
    painter.rect_stroke(r, CornerRadius::same(5), stroke, StrokeKind::Inside);
    if selected && r.width() > 24.0 {
        for x in [r.left() + 3.0, r.right() - 3.0] {
            painter.line_segment([Pos2::new(x, r.center().y - 10.0), Pos2::new(x, r.center().y + 10.0)], Line::new(2.0_f32, Color32::WHITE));
        }
    }
}

// ------------------------------------------------------------------ útflutningur

/// Letrið sem forskoðunin notar, svo textinn líti eins út í útfluttu skránni.
fn ui_font_bytes() -> Option<Vec<u8>> {
    let defs = egui::FontDefinitions::default();
    let name = defs.families.get(&egui::FontFamily::Proportional)?.first()?.clone();
    defs.font_data.get(&name).map(|f| f.font.to_vec())
}

fn start_render(app: &mut RynirApp) {
    let Some(tools) = app.tools.clone() else {
        app.say(t("ffmpeg fannst ekki", "ffmpeg not found"));
        return;
    };
    let mut p = app.edit.p.clone();
    p.clips.retain(|c| c.dur() > 0.0 && c.info.is_some());
    if p.clips.is_empty() {
        return;
    }
    let dir = p.clips[0].path.parent().map(|p| p.to_path_buf()).or_else(|| app.browse_root());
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
    if p.clips.iter().any(|c| c.path == out) || p.music.iter().any(|m| m.path == out) {
        app.say(t("Ekki er hægt að vista yfir skrá sem er á tímalínunni.", "You can't save over a file that's on the timeline."));
        return;
    }
    app.edit.stop();
    let font = ui_font_bytes();
    let shared = Arc::new(Mutex::new(RenderShared { fraction: 0.0, done: None }));
    let cancel = Arc::new(AtomicBool::new(false));
    let (s2, c2) = (shared.clone(), cancel.clone());
    std::thread::spawn(move || {
        let r = render(&tools, &p, &out, font.as_deref(), &s2, &c2);
        s2.lock().unwrap().done = Some(r.map(|_| out));
    });
    app.edit.render = Some(RenderJob { shared, cancel, started: Instant::now() });
}

/// Það sem ffmpeg þarf: skipunin og hjálparskrár (letur, textar) í vinnumöppunni.
pub struct RenderPlan {
    pub args: Vec<String>,
    pub files: Vec<(String, Vec<u8>)>,
    pub total: f64,
}

/// Byggir ffmpeg-skipunina. Textaskrár og letur eru í vinnumöppunni (`files`) og vísað til
/// þeirra með stuttum nöfnum, svo ekki þurfi að „escape“-a slóðir eða texta í síunni.
pub fn render_plan(p: &Project, out: &Path, font: Option<&[u8]>) -> RenderPlan {
    let clips: Vec<&Clip> = p.clips.iter().filter(|c| c.info.is_some() && c.dur() > 0.0).collect();
    let total: f64 = clips.iter().map(|c| c.dur()).sum();
    let (w, h) = p.out_dims();
    let fps = p.fps();
    let mut a: Vec<String> = vec!["-hide_banner".into(), "-nostdin".into(), "-y".into()];
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for c in &clips {
        let path = c.path.to_string_lossy().to_string();
        if is_image(&c.path) {
            a.extend(["-i".into(), path]);
        } else if c.hold.is_some() {
            // Frystur rammi: aðeins fyrsti ramminn frá `src_in` er notaður.
            a.extend(["-ss".into(), format!("{:.4}", c.src_in), "-i".into(), path]);
        } else {
            a.extend(["-ss".into(), format!("{:.4}", c.src_in), "-t".into(), format!("{:.4}", c.src_dur()), "-i".into(), path]);
        }
    }
    let music: Vec<&MusicItem> = p.music.iter().filter(|m| m.dur() > 0.0 && m.start < total).collect();
    for m in &music {
        a.extend(["-ss".into(), format!("{:.4}", m.src_in), "-t".into(), format!("{:.4}", m.dur()), "-i".into(), m.path.to_string_lossy().to_string()]);
    }
    let fit = match p.export.fit {
        Fit::Fit => format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:black"),
        Fit::Fill => format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}"),
    };
    let mut f = String::new();
    for (i, c) in clips.iter().enumerate() {
        let d = c.dur();
        let sp = c.speed.max(0.01);
        // Speglun og snúningur (sama röð og í forskoðuninni).
        let mut geom = String::new();
        if c.mirror {
            geom += "hflip,";
        }
        geom += match c.rotate % 4 {
            1 => "transpose=1,",
            2 => "hflip,vflip,",
            3 => "transpose=2,",
            _ => "",
        };
        let adj = crate::edit_fx::ffmpeg_filter(c.look_adjust());
        let start = if c.hold.is_some() { "trim=end_frame=1,setpts=PTS-STARTPTS".to_string() } else { format!("setpts=(PTS-STARTPTS)/{sp:.6}") };
        f += &format!(
            "[{i}:v:0]{start},{geom}fps={fps:.4},{fit},setsar=1{adj},format=yuv420p,tpad=stop_mode=clone:stop_duration={:.4},trim=duration={d:.4},setpts=PTS-STARTPTS",
            d + 2.0
        );
        if c.fade_in > 0.0 {
            f += &format!(",fade=t=in:st=0:d={:.3}", c.fade_in);
        }
        if c.fade_out > 0.0 {
            f += &format!(",fade=t=out:st={:.3}:d={:.3}", (d - c.fade_out).max(0.0), c.fade_out);
        }
        // xfade þarf fastan rammahraða og sama tímagrunn á báðum inntökum.
        f += &format!(",settb=AVTB,fps={fps:.4}[v{i}];");
        if c.has_audio() && !c.muted && c.volume > 0.0 && c.hold.is_none() {
            f += &format!("[{i}:a:0]asetpts=PTS-STARTPTS");
            if (c.speed - 1.0).abs() > 1e-3 {
                f += &format!(",{}", atempo_chain(c.speed));
            }
            f += &format!(",volume={:.3},aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad,atrim=duration={d:.4}", c.volume);
            if c.fade_in > 0.0 {
                f += &format!(",afade=t=in:st=0:d={:.3}", c.fade_in);
            }
            if c.fade_out > 0.0 {
                f += &format!(",afade=t=out:st={:.3}:d={:.3}", (d - c.fade_out).max(0.0), c.fade_out);
            }
            f += &format!(",asetpts=PTS-STARTPTS[a{i}];");
        } else {
            f += &format!("anullsrc=channel_layout=stereo:sample_rate=48000,atrim=duration={d:.4},aformat=sample_fmts=fltp,asetpts=PTS-STARTPTS[a{i}];");
        }
    }
    // Mynd: skeytt saman, með millifærslum (xfade) þar sem þær eru. Fyrri klippan heldur síðasta
    // rammanum í lengd millifærslunnar, svo heildarlengdin helst sú sama og hljóðið passar.
    let mut cur = "v0".to_string();
    let mut acc = clips[0].dur();
    for (i, c) in clips.iter().enumerate().skip(1) {
        match c.trans {
            Some(tr) if tr.dur > 0.0 => {
                f += &format!(
                    "[{cur}]tpad=stop_mode=clone:stop_duration={:.4}[p{i}];[p{i}][v{i}]xfade=transition={}:duration={:.4}:offset={acc:.4}[x{i}];",
                    tr.dur,
                    tr.kind.xfade(),
                    tr.dur
                );
            }
            _ => f += &format!("[{cur}][v{i}]concat=n=2:v=1:a=0,settb=AVTB,fps={fps:.4}[x{i}];"),
        }
        cur = format!("x{i}");
        acc += c.dur();
    }
    f += &format!("[{cur}]null[vcat];");
    for i in 0..clips.len() {
        f += &format!("[a{i}]");
    }
    f += &format!("concat=n={}:v=0:a=1[acat];", clips.len());

    // Textar.
    let texts: Vec<&TextItem> = p.texts.iter().filter(|x| !x.text.trim().is_empty() && x.start < total && x.dur > 0.0).collect();
    match font {
        Some(font_bytes) if !texts.is_empty() => {
            files.push(("font.ttf".into(), font_bytes.to_vec()));
            f += "[vcat]";
            for (j, x) in texts.iter().enumerate() {
                files.push((format!("t{j}.txt"), x.text.replace("\r\n", "\n").into_bytes()));
                let fs = ((h as f32) * x.size).round().max(4.0) as u32;
                let y = match x.pos {
                    TextPos::Top => "h*0.06",
                    TextPos::Center => "(h-text_h)/2",
                    TextPos::Bottom => "h-h*0.08-text_h",
                };
                let mut bx = if x.background { format!(":box=1:boxcolor=black@0.55:boxborderw={}", (fs as f32 * 0.3).round() as u32) } else { String::new() };
                if x.outline {
                    bx += &format!(":borderw={}:bordercolor=black", ((fs as f32 * 0.06).round() as u32).max(1));
                }
                if j > 0 {
                    f += ",";
                }
                f += &format!(
                    "drawtext=fontfile=font.ttf:textfile=t{j}.txt:expansion=none:fontsize={fs}:fontcolor=0x{:02X}{:02X}{:02X}:x=(w-text_w)/2:y={y}:text_align=C{bx}:enable='between(t,{:.3},{:.3})'",
                    x.colour[0],
                    x.colour[1],
                    x.colour[2],
                    x.start,
                    x.start + x.dur
                );
            }
            f += "[vout];";
        }
        _ => f += "[vcat]null[vout];",
    }

    // Tónlist blönduð saman við hljóð klippanna.
    if music.is_empty() {
        f += "[acat]anull[aout]";
    } else {
        let base = clips.len();
        for (j, m) in music.iter().enumerate() {
            let k = base + j;
            let d = m.dur();
            let ms = (m.start * 1000.0).round() as i64;
            f += &format!("[{k}:a:0]asetpts=PTS-STARTPTS,aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,volume={:.3}", m.volume);
            if m.fade_in > 0.0 {
                f += &format!(",afade=t=in:st=0:d={:.3}", m.fade_in);
            }
            if m.fade_out > 0.0 {
                f += &format!(",afade=t=out:st={:.3}:d={:.3}", (d - m.fade_out).max(0.0), m.fade_out);
            }
            f += &format!(",adelay=delays={ms}:all=1[m{j}];");
        }
        f += "[acat]";
        for j in 0..music.len() {
            f += &format!("[m{j}]");
        }
        f += &format!("amix=inputs={}:duration=first:normalize=0[aout]", music.len() + 1);
    }

    a.extend([
        "-filter_complex".into(),
        f,
        "-map".into(),
        "[vout]".into(),
        "-map".into(),
        "[aout]".into(),
        "-c:v".into(),
        "libx264".into(),
        "-preset".into(),
        "medium".into(),
        "-crf".into(),
        p.export.quality.crf().to_string(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-c:a".into(),
        "aac".into(),
        "-b:a".into(),
        "192k".into(),
        "-t".into(),
        format!("{total:.4}"),
        "-movflags".into(),
        "+faststart".into(),
        "-progress".into(),
        "pipe:1".into(),
        "-nostats".into(),
        out.to_string_lossy().to_string(),
    ]);
    RenderPlan { args: a, files, total }
}

fn run_ffmpeg(tools: &Tools, plan: &RenderPlan, work: &Path, out: &Path, shared: &Arc<Mutex<RenderShared>>, cancel: &Arc<AtomicBool>) -> Result<(), String> {
    let total = plan.total.max(0.01);
    let mut child = command(&tools.ffmpeg)
        .args(&plan.args)
        .current_dir(work)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| tf!("Gat ekki ræst ffmpeg: {e}", "Couldn't start ffmpeg: {e}"))?;
    let mut err = child.stderr.take().ok_or("stderr")?;
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = err.read_to_string(&mut s);
        s
    });
    let stdout = child.stdout.take().ok_or("stdout")?;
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
    if std::env::var_os("RYNIR_RENDER_DEBUG").is_some() {
        eprintln!("ffmpeg {}\n{log}", plan.args.join(" "));
    }
    if cancel.load(Ordering::SeqCst) {
        let _ = std::fs::remove_file(out);
        return Err(t("Hætt við útflutning.", "Rendering cancelled.").to_string());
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

fn render(tools: &Tools, p: &Project, out: &Path, font: Option<&[u8]>, shared: &Arc<Mutex<RenderShared>>, cancel: &Arc<AtomicBool>) -> Result<(), String> {
    let plan = render_plan(p, out, font);
    // Vinnumappa fyrir letur og texta (stutt nöfn, engin sértákn).
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let work = std::env::temp_dir().join(format!("reelnotes-render-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
    let mut result = Ok(());
    for (name, bytes) in &plan.files {
        if let Err(e) = std::fs::write(work.join(name), bytes) {
            result = Err(e.to_string());
        }
    }
    if result.is_ok() {
        result = run_ffmpeg(tools, &plan, &work, out, shared, cancel);
    }
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Án glugga: `--render <út.mp4>` með `--edit <a> --edit <b>…` eða `--project <verkefni.json>`.
pub fn headless_render(tools: &Tools, paths: &[PathBuf], project: Option<Project>, out: &Path) -> Result<(), String> {
    let mut p = project.unwrap_or_default();
    for path in paths {
        p.clips.push(Clip { path: path.clone(), ..Default::default() });
    }
    for c in &mut p.clips {
        let info = probe(tools, &c.path)?;
        if c.src_out <= c.src_in {
            c.src_out = info.duration;
        }
        c.src_out = c.src_out.min(info.duration);
        c.info = Some(info);
    }
    for m in &mut p.music {
        let l = probe_length(tools, &m.path)?;
        if m.src_out <= m.src_in {
            m.src_out = l;
        }
        m.src_out = m.src_out.min(l);
        m.length = Some(l);
    }
    if p.clips.is_empty() {
        return Err("--render þarf --edit <myndband> eða --project <skrá>".into());
    }
    let font = ui_font_bytes();
    let shared = Arc::new(Mutex::new(RenderShared { fraction: 0.0, done: None }));
    render(tools, &p, out, font.as_deref(), &shared, &Arc::new(AtomicBool::new(false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_saved_timeline_still_loads() {
        let p = parse_project(r#"[{"path":"a.mp4","src_in":1.0,"src_out":3.0}]"#).unwrap();
        assert_eq!(p.clips.len(), 1);
        assert_eq!(p.clips[0].speed, 1.0);
        assert!((p.clips[0].dur() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn speed_changes_length_and_atempo_is_chained() {
        let c = Clip { src_in: 0.0, src_out: 10.0, speed: 2.0, ..Default::default() };
        assert!((c.dur() - 5.0).abs() < 1e-9);
        assert_eq!(atempo_chain(4.0), "atempo=2.0000,atempo=2.0000");
        assert_eq!(atempo_chain(0.25), "atempo=0.5000,atempo=0.5000");
        assert_eq!(atempo_chain(1.5), "atempo=1.5000");
    }

    #[test]
    fn fades_ramp_in_and_out() {
        assert_eq!(fade(0.0, 10.0, 2.0, 2.0), 0.0);
        assert!((fade(1.0, 10.0, 2.0, 2.0) - 0.5).abs() < 1e-6);
        assert_eq!(fade(5.0, 10.0, 2.0, 2.0), 1.0);
        assert!((fade(9.5, 10.0, 2.0, 2.0) - 0.25).abs() < 1e-6);
    }

    #[test]
    fn canvas_sizes() {
        assert_eq!(Canvas::Vertical.dims(Some((1280, 720))), (1080, 1920));
        assert_eq!(Canvas::Original.dims(Some((1281, 721))), (1280, 720));
    }

    #[test]
    fn snapping_grabs_the_nearest_point() {
        assert_eq!(snap(4.97, &[0.0, 5.0, 10.0], 0.1), (5.0, true));
        assert_eq!(snap(4.5, &[0.0, 5.0, 10.0], 0.1), (4.5, false));
    }
}
