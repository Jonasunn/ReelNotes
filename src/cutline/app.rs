//! The editor: state, frame loop, keyboard shortcuts, undo/redo and picture caches.
use crate::cutline::audio::{AudioEngine, ClipSound};
use crate::cutline::captions::CAPTION_Y;
use crate::cutline::export::{ExportMsg, ExportSettings};
use crate::cutline::media::{self, FrameKey, Grabber, Loaded, Stream};
use crate::cutline::model::*;
use crate::cutline::raster::{self, Rgba};
use crate::cutline::theme;
use eframe::egui::{self, Color32, ColorImage, Key, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;
use crate::cutline::tt::tt;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LeftTab {
    Media,
    Audio,
    Text,
    Stickers,
    Effects,
    Transitions,
    Filters,
    Adjustment,
    /// Vefmyndbönd: sækja myndband af YouTube, TikTok o.fl. í opnu möppuna.
    Web,
}

impl LeftTab {
    // (enginn Media-flipi: myndbönd eru dregin beint á tímalínuna úr safninu lengst til vinstri)
    pub const ALL: [LeftTab; 8] = [
        LeftTab::Audio,
        LeftTab::Text,
        LeftTab::Stickers,
        LeftTab::Effects,
        LeftTab::Transitions,
        LeftTab::Filters,
        LeftTab::Adjustment,
        LeftTab::Web,
    ];
    pub fn label(self) -> &'static str {
        match self {
            LeftTab::Media => tt("Media"),
            LeftTab::Audio => tt("Audio"),
            LeftTab::Text => tt("Text"),
            LeftTab::Stickers => tt("Stickers"),
            LeftTab::Effects => tt("Effects"),
            LeftTab::Transitions => tt("Transition"),
            LeftTab::Filters => tt("Filters"),
            LeftTab::Adjustment => tt("Adjust"),
            LeftTab::Web => tt("Web videos"),
        }
    }
}

/// Textar og hljóðrásir myndbandsklippu, lesin í bakgrunni.
pub struct LayerJob {
    pub clip: u64,
    pub tracks: crate::tracks::Tracks,
    /// (sæti í `tracks.subs`, línurnar)
    pub subs: Vec<(usize, Vec<crate::tracks::Cue>)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TexKey {
    pub src: u64,
    pub tick: i64,
    pub adj: u64,
}

pub enum Drag {
    None,
    Scrub,
    Move { clip: u64, grab: f64, from_track: u64, target_row: Option<usize>, new_track: Option<bool> },
    TrimL { clip: u64, start: f64, dur: f64, src_in: f64 },
    TrimR { clip: u64, dur: f64 },
    PreviewMove { clip: u64, start_x: f32, start_y: f32, origin: egui::Pos2 },
    PreviewScale { clip: u64, anchor: egui::Pos2, dir: egui::Vec2, w0: f32, h0: f32, scale0: f32, sx0: f32, sy0: f32, rot: f32 },
    /// Nýr maskapunktur: dregið til að toga út handföng (Bezier).
    MaskNew { clip: u64, idx: usize },
    /// Maskapunktur færður.
    MaskPoint { clip: u64, idx: usize, grab: [f32; 2] },
    /// Handfang dregið (out = handfangið á eftir punktinum).
    MaskHandle { clip: u64, idx: usize, out: bool },
    /// Lína samanburðarmaskans færð (eða snúið, `rotate`).
    MaskSplit { clip: u64, rotate: bool },
}

/// Maski sem á að setja á mynd í forskoðun.
#[derive(Clone, Copy)]
pub struct MaskUse<'a> {
    pub mask: &'a Mask,
    /// Mjúk brún sem hlutfall af breidd myndarinnar.
    pub feather_frac: f32,
    pub flip: bool,
}

impl MaskUse<'_> {
    fn key(&self) -> u64 {
        let f = (self.feather_frac * 2000.0).round() as u64;
        self.mask.hash() ^ f.wrapping_mul(0x100_0000_01b3) ^ (self.flip as u64) << 63
    }
}

pub struct ExportUi {
    pub open: bool,
    pub settings: ExportSettings,
    pub running: Option<Receiver<ExportMsg>>,
    pub progress: f32,
    pub result: Option<Result<PathBuf, String>>,
}

pub struct App {
    pub project: Project,
    pub project_path: Option<PathBuf>,
    pub undo: Vec<Project>,
    pub redo: Vec<Project>,
    pub pending_undo: Option<Project>,
    pub selected: Option<u64>,
    pub clipboard: Option<(Clip, TrackKind)>,
    pub playhead: f64,
    pub playing: bool,
    pub last_tick: Instant,
    pub zoom: f32,
    /// Minnsti aðdráttur: þá sést öll tímalínan í glugganum (reiknað í hverjum ramma).
    pub min_zoom: f32,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub snapping: bool,
    pub left_tab: LeftTab,
    pub left_sub: usize,
    pub insp_tab: usize,
    /// Opna þennan flipa (eftir nafni) næst þegar spjaldið er teiknað.
    pub insp_goto: Option<&'static str>,
    /// Maskaflipinn er opinn fyrir þessa klippu: smellir í spilaranum teikna maskann.
    pub mask_edit: Option<u64>,
    /// Valinn punktur maskans (sýndur fylltur).
    pub mask_point: Option<usize>,
    /// Allir valdir punktar (Shift + smellur bætir við); þeir færast saman.
    pub mask_sel: Vec<usize>,
    /// Reiknaðir maskar: (fingrafar, breidd, hæð) → gegnsæi.
    pub mask_cache: HashMap<(u64, usize, usize), Arc<Vec<u8>>>,
    pub drag: Drag,
    pub media_drag: Option<u64>,
    pub full_preview: bool,
    pub message: Option<(String, Instant)>,
    pub rename_project: bool,

    pub stills: HashMap<u64, Arc<Rgba>>,
    pub thumbs: HashMap<u64, Vec<TextureHandle>>,
    pub waves: HashMap<u64, Vec<f32>>,
    pub raw_frames: HashMap<FrameKey, (Arc<Rgba>, u64)>,
    pub textures: HashMap<TexKey, (TextureHandle, u64)>,
    pub last_good: HashMap<u64, TexKey>,
    pub item_tex: HashMap<u64, (TextureHandle, [usize; 2], u64)>,
    pub ui_tex: HashMap<String, TextureHandle>,
    pub grabber: Grabber,
    pub streams: HashMap<u64, Stream>,
    pub loader_tx: Sender<Loaded>,
    pub loader_rx: Receiver<Loaded>,
    pub importing: usize,
    pub audio: AudioEngine,
    pub export: ExportUi,
    pub frame_no: u64,
    pub screenshot: Option<PathBuf>,
    pub screenshot_sent: bool,
    pub ffmpeg_ok: bool,
    /// Media being imported that should go onto the timeline as soon as it is read.
    pub auto_place: std::collections::HashSet<u64>,
    /// Textar og hljóðrásir myndbanda sem eru lesin í bakgrunni (verða að lögum á tímalínunni).
    pub layer_jobs: Vec<Receiver<LayerJob>>,
    /// Dregið úr safninu á tímalínuna: hvar (tími, rás) klippan á að fara þegar hún er lesin.
    pub place_at: HashMap<u64, (f64, TrackKind)>,
    /// Where the open edit is kept between runs.
    pub autosave_path: Option<PathBuf>,
    pub autosaved: Option<String>,
    pub last_autosave: Instant,
    /// ReelNotes' own folder (speech recognition files are kept in `whisper/` here).
    pub data_dir: PathBuf,
    pub captions: crate::cutline::captions::CaptionUi,
    /// The project as it was last saved to (or opened from) `project_path`.
    pub saved_json: Option<String>,
    /// Something on the timeline hasn't been saved to a project file.
    pub dirty: bool,
    /// Waiting for "Save / Don't save / Cancel".
    pub confirm: Option<Pending>,
    /// The person chose to close without saving (or saved): let the window close.
    pub close_ok: bool,
    pub close_sent: bool,
    /// ReelNotes' shared folder, to find media moved between Windows and Mac paths.
    pub shared_root: Option<PathBuf>,
    /// Folder the save dialog starts in when nothing better is known (the library folder).
    pub default_dir: Option<PathBuf>,
    /// Glugginn „Vista verkefni“ er opinn: Some(taka skrárnar á tímalínunni með).
    pub save_ask: Option<bool>,
    /// Verkefni með skrám (.meditz) sem verið er að skrifa í bakgrunni.
    pub bundle_rx: Option<Receiver<Result<PathBuf, String>>>,
    /// Vefmyndbönd sem verið er að sækja.
    pub web: crate::webdl::WebDl,
}

/// What to do after the "unsaved changes" question.
#[derive(Clone, PartialEq, Debug)]
pub enum Pending {
    New,
    Open(Option<PathBuf>),
    Close,
}

pub const PROJECT_EXT: &str = "rnedit";

/// `target` written relative to the folder `base` ("../Klippur/a.mp4"), with `/` separators.
pub fn relative_path(target: &std::path::Path, base: &std::path::Path) -> Option<String> {
    use std::path::Component;
    let t: Vec<Component> = target.components().collect();
    let b: Vec<Component> = base.components().collect();
    // different drives / roots can't be made relative
    if t.first() != b.first() {
        return None;
    }
    let same = t.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<String> = vec!["..".into(); b.len() - same];
    parts.extend(t[same..].iter().map(|c| c.as_os_str().to_string_lossy().to_string()));
    Some(parts.join("/"))
}

pub fn adj_hash(a: &Adjust) -> u64 {
    if a.is_neutral() {
        return 0;
    }
    let mut h: u64 = 1469598103934665603;
    for v in [a.brightness, a.contrast, a.saturation, a.temperature] {
        h = (h ^ v.to_bits() as u64).wrapping_mul(1099511628211);
    }
    h
}

impl App {
    pub fn new(autosave_path: Option<PathBuf>, data_dir: PathBuf) -> App {
        let captions = crate::cutline::captions::CaptionUi::load(&data_dir);
        let captions_dir = data_dir.clone();
        let screenshot: Option<PathBuf> = None;
        let (loader_tx, loader_rx) = channel();
        let videos = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .map(|h| PathBuf::from(h).join("Videos"))
            .unwrap_or_else(|_| std::env::temp_dir());
        let mut app = App {
            project: Project::new(tt("Untitled project")),
            project_path: None,
            undo: vec![],
            redo: vec![],
            pending_undo: None,
            selected: None,
            clipboard: None,
            playhead: 0.0,
            playing: false,
            last_tick: Instant::now(),
            zoom: 60.0,
            min_zoom: 2.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            snapping: true,
            left_tab: LeftTab::Text,
            left_sub: 0,
            insp_tab: 0,
            drag: Drag::None,
            media_drag: None,
            full_preview: false,
            message: None,
            rename_project: false,
            stills: HashMap::new(),
            thumbs: HashMap::new(),
            waves: HashMap::new(),
            raw_frames: HashMap::new(),
            textures: HashMap::new(),
            mask_edit: None,
            insp_goto: None,
            mask_point: None,
            mask_sel: Vec::new(),
            mask_cache: HashMap::new(),
            last_good: HashMap::new(),
            item_tex: HashMap::new(),
            ui_tex: HashMap::new(),
            grabber: Grabber::new(),
            streams: HashMap::new(),
            loader_tx,
            loader_rx,
            importing: 0,
            audio: AudioEngine::new(),
            export: ExportUi {
                open: false,
                settings: ExportSettings { name: tt("Untitled project").into(), folder: videos, resolution: 1080, fps: 30, hevc: false, container: crate::cutline::export::Container::Mp4, quality: 1 },
                running: None,
                progress: 0.0,
                result: None,
            },
            frame_no: 0,
            screenshot,
            screenshot_sent: false,
            ffmpeg_ok: media::tool("ffmpeg").is_some() && media::tool("ffprobe").is_some(),
            auto_place: Default::default(),
            layer_jobs: Vec::new(),
            place_at: HashMap::new(),
            autosave_path,
            autosaved: None,
            last_autosave: Instant::now(),
            data_dir,
            captions,
            saved_json: None,
            dirty: false,
            confirm: None,
            close_ok: false,
            close_sent: false,
            shared_root: None,
            default_dir: None,
            save_ask: None,
            bundle_rx: None,
            web: crate::webdl::WebDl::new(captions_dir.clone()),
        };
        // Pick up the edit that was open last time, and which project file it belongs to.
        let saved = app.autosave_path.as_ref().and_then(|p| std::fs::read_to_string(p).ok());
        if let Some(s) = saved {
            if let Ok(p) = serde_json::from_str::<Project>(&s) {
                app.export.settings.name = p.name.clone();
                app.project = p;
                app.autosaved = Some(s);
                for m in app.project.media.clone() {
                    app.ensure_extras(&m);
                }
            }
            let file = app.autosave_path.as_ref().and_then(|p| std::fs::read_to_string(p.with_extension("path")).ok()).map(|s| PathBuf::from(s.trim()));
            if let Some(f) = file.filter(|f| f.is_file()) {
                let on_disk = std::fs::read_to_string(&f).ok().and_then(|s| serde_json::from_str::<Project>(&s).ok()).and_then(|p| serde_json::to_string(&p).ok());
                app.project_path = Some(f);
                app.saved_json = on_disk;
            }
        }
        app.dirty = app.compute_dirty();
        // Prófun: RYNIR_TEST_SAVEWIN=1 opnar gluggann „Vista verkefni“ (með hakinu á).
        if std::env::var_os("RYNIR_TEST_SAVEWIN").is_some() {
            app.save_ask = Some(true);
        }
        // Prófun: RYNIR_TEST_WEB=<slóð> opnar Vefmyndbönd-flipann með slóðina í reitnum.
        if let Ok(u) = std::env::var("RYNIR_TEST_WEB") {
            app.left_tab = LeftTab::Web;
            app.web.url = u;
        }
        app
    }

    /// Has the timeline changed since it was last saved to a project file?
    pub fn compute_dirty(&self) -> bool {
        match (&self.project_path, &self.saved_json) {
            (Some(_), Some(saved)) => serde_json::to_string(&self.project).map(|s| &s != saved).unwrap_or(true),
            _ => self.clip_count() > 0,
        }
    }

    /// Name shown for the open project (file name, or the project's own name).
    pub fn project_label(&self) -> String {
        self.project_path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| self.project.name.clone())
    }

    /// New / Open / Close: ask first if there is unsaved work.
    pub fn request(&mut self, what: Pending) {
        self.dirty = self.compute_dirty();
        if self.dirty {
            self.pause();
            self.confirm = Some(what);
        } else {
            self.carry_out(what);
        }
    }

    fn carry_out(&mut self, what: Pending) {
        match what {
            Pending::New => self.new_project(),
            Pending::Open(p) => self.open_project_at(p),
            Pending::Close => self.close_ok = true,
        }
    }

    /// The "Save changes?" window.
    pub fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(what) = self.confirm.clone() else { return };
        let mut choice = None;
        egui::Modal::new(egui::Id::new("cl_confirm_save")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(tt("Save the edit?"));
            ui.add_space(4.0);
            ui.label(format!("\"{}\" has changes that haven't been saved to a project file.", self.project_label()));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(egui::RichText::new(tt("Save")).color(Color32::WHITE)).fill(theme::ACCENT)).clicked() {
                    choice = Some(0);
                }
                if ui.button(tt("Don't save")).clicked() {
                    choice = Some(1);
                }
                if ui.button(tt("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    choice = Some(2);
                }
            });
        });
        match choice {
            Some(0) => {
                self.confirm = None;
                if self.save_project(false) {
                    self.carry_out(what);
                }
            }
            Some(1) => {
                self.confirm = None;
                if what == Pending::Close {
                    self.discard_unsaved();
                }
                self.carry_out(what);
            }
            Some(2) => self.confirm = None,
            _ => {}
        }
    }

    /// Number of pieces on the timeline (shown on the Edit tab).
    pub fn clip_count(&self) -> usize {
        // textalínur og hljóðrásir sem fylgja myndbandi eru ekki taldar sér
        self.project.tracks.iter().flat_map(|t| t.clips.iter()).filter(|c| c.link.is_none()).count()
    }

    /// Read a file dropped on the timeline and put it at `at` on a track of kind `kind`.
    pub fn import_and_place_at(&mut self, file: PathBuf, at: f64, kind: TrackKind) {
        let id = self.project.next_id + 1;
        self.auto_place.insert(id);
        self.place_at.insert(id, (at.max(0.0), kind));
        self.import_paths(vec![file]);
    }

    /// Read files and put them at the end of the timeline once they are read.
    pub fn import_and_place(&mut self, files: Vec<PathBuf>) {
        let first = self.project.next_id + 1;
        for i in 0..files.len() as u64 {
            self.auto_place.insert(first + i);
        }
        self.import_paths(files);
    }

    // ---------- automatic captions ----------

    /// The sound to listen to: the selected clip if it has sound, otherwise every clip with
    /// sound on the main and overlay tracks.
    pub fn caption_jobs(&self) -> Vec<crate::cutline::captions::Job> {
        use crate::cutline::captions::Job;
        let job = |c: &Clip| -> Option<Job> {
            let m = c.media_id().and_then(|id| self.project.media(id))?;
            if !m.has_audio || c.muted || c.freeze.is_some() || c.reverse {
                return None;
            }
            Some(Job { path: m.path.clone()?, src_in: c.src_in, src_len: c.src_len(), speed: c.speed, start: c.start, dur: c.dur })
        };
        if let Some(j) = self.selected.and_then(|s| self.project.clip(s)).and_then(job) {
            return vec![j];
        }
        self.project
            .tracks
            .iter()
            .filter(|t| !t.muted && t.kind.is_visual_media())
            .flat_map(|t| t.clips.iter())
            .filter_map(job)
            .collect()
    }

    pub fn start_captions(&mut self) {
        let jobs = self.caption_jobs();
        if jobs.is_empty() {
            self.captions.error = Some(tt("There's no clip with sound on the timeline. Add a video first.").into());
            return;
        }
        if media::tool("ffmpeg").is_none() {
            self.captions.error = Some("ffmpeg wasn't found, so the sound can't be read.".into());
            return;
        }
        self.pause();
        self.captions.save(&self.data_dir);
        self.captions.error = None;
        self.captions.progress = 0.0;
        self.captions.status = tt("Starting…").into();
        let max_chars = crate::cutline::captions::max_chars_for(self.project.aspect());
        // Orð fyrir orð: fá orð í hverjum texta; annars heilar línur.
        let max_words = if self.captions.look == 1 { self.captions.words_per_caption.max(1) } else { 0 };
        self.captions.running = Some(crate::cutline::captions::start(jobs, self.data_dir.clone(), self.captions.quality, self.captions.language, max_chars, max_words));
    }

    fn poll_captions(&mut self) {
        use crate::cutline::captions::CapMsg;
        while let Some(rx) = &self.captions.running {
            match rx.try_recv() {
                Ok(CapMsg::Status(s)) => self.captions.status = s,
                Ok(CapMsg::Progress(p)) => self.captions.progress = p,
                Ok(CapMsg::Done(caps)) => {
                    self.captions.running = None;
                    let n = caps.len();
                    if n == 0 {
                        self.captions.error = Some(tt("No speech was found.").into());
                    } else {
                        self.place_captions(caps);
                        self.toast(format!("{n} captions added – click one to change it"));
                    }
                }
                Ok(CapMsg::Failed(e)) => {
                    self.captions.running = None;
                    self.captions.error = Some(e);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => self.captions.running = None,
            }
        }
    }

    /// The style and place new captions get: the look of existing captions, if there are any.
    pub fn caption_template(&self) -> (TextStyle, Transform) {
        if let Some(c) = self.project.tracks.iter().flat_map(|t| t.clips.iter()).find(|c| matches!(&c.content, Content::Text(s) if s.caption)) {
            if let Content::Text(s) = &c.content {
                return (s.clone(), c.tf.clone());
            }
        }
        let size = crate::cutline::captions::caption_size_for(self.project.aspect());
        let s = TextStyle { text: String::new(), size, bold: true, outline: true, caption: true, ..Default::default() };
        let tf = Transform { y: CAPTION_Y, ..Default::default() };
        (s, tf)
    }

    /// Put captions on a text track of their own, replacing captions made before in the same time.
    fn place_captions(&mut self, caps: Vec<crate::cutline::captions::Caption>) {
        let (mut style, tf) = self.caption_template();
        // Útlitið sem var valið: orð fyrir orð fær kassa undir orðinu, HÁSTAFI og feitt letur
        // (eins og í Reels/TikTok); línur eru venjulegur texti.
        let word_look = self.captions.look == 1;
        if word_look && !style.highlight {
            style.uppercase = true;
            style.bold = true;
            style.outline = true;
            if style.font.is_empty() && raster::available_fonts().contains(&"Impact") {
                style.font = "Impact".into();
            }
            style.size = crate::cutline::captions::caption_size_for(self.project.aspect()) + 3;
        }
        if !word_look && style.highlight {
            style.uppercase = false;
        }
        style.highlight = word_look;
        style.words.clear();
        self.checkpoint();
        let (a, b) = (caps.first().map(|c| c.start).unwrap_or(0.0), caps.last().map(|c| c.end).unwrap_or(0.0));
        for t in self.project.tracks.iter_mut() {
            t.clips.retain(|c| !(matches!(&c.content, Content::Text(s) if s.caption) && c.end() > a && c.start < b));
        }
        self.project.tracks.retain(|t| t.kind == TrackKind::Main || !t.clips.is_empty());
        let ti = match self.project.tracks.iter().position(|t| t.kind == TrackKind::Text && t.clips.iter().all(|c| matches!(&c.content, Content::Text(s) if s.caption)) && caps.iter().all(|k| t.fits(k.start, k.end, 0))) {
            Some(i) => i,
            None => {
                let id = self.project.id();
                self.project.tracks.push(Track { id, kind: TrackKind::Text, clips: vec![], muted: false, hidden: false, name: String::new() });
                self.project.tracks.len() - 1
            }
        };
        for k in caps {
            let id = self.project.id();
            // tími hvers orðs miðað við upphaf textans
            let to_ms = |t: f64| ((t - k.start).max(0.0) * 1000.0).round() as u32;
            let words: Vec<WordTime> = k.words.iter().map(|(a, b, w)| WordTime { text: w.clone(), start_ms: to_ms(*a), end_ms: to_ms(*b) }).collect();
            let mut c = Clip::new(id, k.start, k.end - k.start, Content::Text(TextStyle { text: k.text, words, ..style.clone() }));
            c.tf = tf.clone();
            self.project.tracks[ti].clips.push(c);
        }
        self.project.tracks[ti].clips.sort_by(|x, y| x.start.total_cmp(&y.start));
        self.item_tex.clear();
    }

    /// Ids of every caption, in time order.
    pub fn caption_ids(&self) -> Vec<u64> {
        let mut v: Vec<(f64, u64)> = self
            .project
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .filter(|c| matches!(&c.content, Content::Text(s) if s.caption))
            .map(|c| (c.start, c.id))
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v.into_iter().map(|x| x.1).collect()
    }

    /// Change the look (not the words) of every caption.
    pub fn restyle_captions(&mut self, style: &TextStyle, y: f32) {
        for c in self.project.tracks.iter_mut().flat_map(|t| t.clips.iter_mut()) {
            if let Content::Text(s) = &mut c.content {
                if s.caption {
                    // útlitið breytist, en orðin og tímasetning þeirra halda sér
                    *s = TextStyle { text: std::mem::take(&mut s.text), words: std::mem::take(&mut s.words), ..style.clone() };
                    c.tf.y = y;
                }
            }
        }
    }

    pub fn remove_captions(&mut self) {
        self.checkpoint();
        for t in self.project.tracks.iter_mut() {
            t.clips.retain(|c| !matches!(&c.content, Content::Text(s) if s.caption));
        }
        self.project.tracks.retain(|t| t.kind == TrackKind::Main || !t.clips.is_empty());
        if let Some(s) = self.selected {
            if self.project.clip(s).is_none() {
                self.selected = None;
            }
        }
    }

    /// "Don't save" when closing: next time, start from the saved project file (or empty).
    fn discard_unsaved(&mut self) {
        let back = match (&self.project_path, &self.saved_json) {
            (Some(_), Some(s)) => serde_json::from_str::<Project>(s).ok(),
            _ => None,
        };
        match back {
            Some(p) => self.project = p,
            None => {
                self.project = Project::new(tt("Untitled project"));
                self.project_path = None;
                self.saved_json = None;
            }
        }
        self.autosave_now();
    }

    /// Write the open edit to this computer right away.
    pub fn autosave_now(&mut self) {
        self.last_autosave = Instant::now().checked_sub(std::time::Duration::from_secs(10)).unwrap_or(self.last_autosave);
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        self.autosave();
        self.drag = drag;
    }

    /// Keep the open edit on this computer, so it is still there next time.
    fn autosave(&mut self) {
        if self.last_autosave.elapsed().as_secs_f32() < 2.0 || !matches!(self.drag, Drag::None) {
            return;
        }
        self.last_autosave = Instant::now();
        let Some(path) = self.autosave_path.clone() else { return };
        if let Ok(s) = serde_json::to_string(&self.project) {
            if self.autosaved.as_deref() != Some(s.as_str()) {
                if let Some(dir) = path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if std::fs::write(&path, &s).is_ok() {
                    self.autosaved = Some(s);
                }
            }
        }
        // remember which project file the open edit belongs to
        let file = self.project_path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let side = path.with_extension("path");
        if std::fs::read_to_string(&side).unwrap_or_default() != file {
            let _ = std::fs::write(&side, &file);
        }
    }

    /// A small starting project built from the sample pictures, so there's something to edit.
    fn demo_project(&mut self) {
        let p = demo();
        self.export.settings.name = p.name.clone();
        self.selected = Some(p.tracks[0].clips[1].id);
        self.project = p;
        self.playhead = 4.6;
        for m in self.project.media.clone() {
            self.ensure_extras(&m);
        }
    }
}

/// A small starting project built from the sample pictures.
pub fn demo() -> Project {
    {
        let mut p = Project::new(tt("My first edit"));
        for i in 0..4u8 {
            let id = p.id();
            p.media.push(Media {
                id,
                name: raster::SAMPLE_NAMES[i as usize].into(),
                path: None,
                rel: None,
                sample: Some(i),
                kind: MediaKind::Image,
                duration: 0.0,
                width: 1280,
                height: 720,
                has_audio: false,
            });
        }
        let ids: Vec<u64> = p.media.iter().map(|m| m.id).collect();
        for (k, mid) in ids.iter().take(3).enumerate() {
            let cid = p.id();
            let mut c = Clip::new(cid, k as f64 * PHOTO_DEFAULT, PHOTO_DEFAULT, Content::Media { media: *mid });
            if k == 1 {
                c.transition_in = Some(Transition { kind: TransitionKind::Dissolve, duration: TRANSITION_DEFAULT });
            }
            if k == 2 {
                c.filter = Some(FilterSel { kind: FilterKind::Warm, intensity: 80.0 });
            }
            p.tracks[0].clips.push(c);
        }
        let tid = p.id();
        let cid = p.id();
        let mut t = Clip::new(cid, 0.5, 5.0, Content::Text(TextStyle { text: tt("Summer trip").into(), size: 22, bold: true, outline: true, ..Default::default() }));
        t.tf.y = 0.28;
        p.tracks.push(Track { id: tid, kind: TrackKind::Text, clips: vec![t], muted: false, hidden: false, name: String::new() });
        let sid = p.id();
        let cid = p.id();
        let mut s = Clip::new(cid, 4.0, ITEM_DEFAULT, Content::Sticker { shape: StickerShape::Star, color: [255, 214, 74, 255] });
        s.tf.x = 0.3;
        s.tf.y = -0.22;
        s.tf.scale = 0.7;
        p.tracks.push(Track { id: sid, kind: TrackKind::Sticker, clips: vec![s], muted: false, hidden: false, name: String::new() });
        let eid = p.id();
        let cid = p.id();
        p.tracks.push(Track { id: eid, kind: TrackKind::Effect, clips: vec![Clip::new(cid, 6.0, ITEM_DEFAULT, Content::Effect { kind: EffectKind::Vignette, intensity: 70.0 })], muted: false, hidden: false, name: String::new() });
        p
    }
}

impl App {
    pub fn ensure_extras(&mut self, m: &Media) {
        if let Some(i) = m.sample {
            self.stills.entry(m.id).or_insert_with(|| Arc::new(raster::sample_picture(i, 640, 360)));
        } else {
            media::load_extras(m, &self.loader_tx);
        }
    }

    pub fn toast(&mut self, s: impl Into<String>) {
        self.message = Some((s.into(), Instant::now()));
    }

    // ---------- undo ----------
    pub fn checkpoint(&mut self) {
        self.undo.push(self.project.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.audio.stop_all();
        self.streams.clear();
    }
    pub fn begin_gesture(&mut self) {
        if self.pending_undo.is_none() {
            self.pending_undo = Some(self.project.clone());
        }
    }
    pub fn end_gesture(&mut self) {
        if let Some(p) = self.pending_undo.take() {
            if p != self.project {
                self.undo.push(p);
                if self.undo.len() > 100 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.audio.stop_all();
                self.streams.clear();
            }
        }
    }
    pub fn do_undo(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.project, p));
            self.after_history();
        }
    }
    pub fn do_redo(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.project, p));
            self.after_history();
        }
    }
    fn after_history(&mut self) {
        if let Some(s) = self.selected {
            if self.project.clip(s).is_none() {
                self.selected = None;
            }
        }
        self.audio.stop_all();
        self.streams.clear();
        self.item_tex.clear();
    }

    // ---------- editing commands ----------
    pub fn split_at_playhead(&mut self) {
        let t = self.playhead;
        let target = match self.selected.and_then(|s| self.project.clip(s)) {
            Some(c) if c.contains(t) => Some(c.id),
            _ => self.project.tracks[0].clips.iter().find(|c| c.contains(t)).map(|c| c.id),
        };
        match target {
            Some(id) => {
                let before = self.project.clone();
                if let Some(n) = self.project.split(id, t) {
                    self.push_undo(before);
                    self.selected = Some(n);
                } else {
                    self.toast(tt("Move the playhead inside the clip to split it"));
                }
            }
            None => self.toast(tt("No clip under the playhead to split")),
        }
    }
    pub fn push_undo(&mut self, before: Project) {
        self.undo.push(before);
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.audio.stop_all();
        self.streams.clear();
    }
    pub fn delete_selected(&mut self) {
        if let Some(id) = self.selected.take() {
            self.checkpoint();
            self.project.delete(id);
        }
    }
    pub fn freeze_selected(&mut self) {
        let t = self.playhead;
        let target = match self.selected.and_then(|s| self.project.clip(s)) {
            Some(c) if c.contains(t) => Some(c.id),
            _ => self.project.tracks[0].clips.iter().find(|c| c.contains(t)).map(|c| c.id),
        };
        if let Some(id) = target {
            let before = self.project.clone();
            if let Some(f) = self.project.freeze(id, t) {
                self.push_undo(before);
                self.selected = Some(f);
            } else {
                self.toast(tt("Freeze works on video clips"));
            }
        } else {
            self.toast(tt("Put the playhead over a video clip to freeze a frame"));
        }
    }
    pub fn modify_selected(&mut self, f: impl FnOnce(&mut Clip)) {
        if let Some(id) = self.selected {
            if self.project.clip(id).is_some() {
                self.checkpoint();
                if let Some(c) = self.project.clip_mut(id) {
                    f(c);
                }
                self.project.pack_main();
            }
        }
    }
    pub fn copy_selected(&mut self) {
        if let Some(id) = self.selected {
            if let (Some(c), Some(t)) = (self.project.clip(id), self.project.track_of(id)) {
                self.clipboard = Some((c.clone(), t.kind));
                self.toast(tt("Copied"));
            }
        }
    }
    pub fn paste(&mut self) {
        let Some((mut c, kind)) = self.clipboard.clone() else { return };
        self.checkpoint();
        c.id = self.project.id();
        c.start = self.playhead;
        c.transition_in = None;
        if kind == TrackKind::Main {
            // insert at the playhead, pushing later clips along
            let t = self.playhead;
            let at = self.project.tracks[0]
                .clips
                .iter()
                .find(|o| o.contains(t))
                .map(|o| if t - o.start < o.dur / 2.0 { o.start } else { o.end() })
                .unwrap_or(t);
            for o in self.project.tracks[0].clips.iter_mut() {
                if o.start >= at - 1e-6 {
                    o.start += c.dur;
                }
            }
            c.start = at;
            self.project.tracks[0].clips.push(c.clone());
        } else {
            let ti = self.project.track_with_room(kind, c.start, c.end());
            self.project.tracks[ti].clips.push(c.clone());
        }
        self.selected = Some(c.id);
        self.project.pack_main();
    }

    /// Put media on the timeline (the "+" on a media card).
    pub fn add_media_to_timeline(&mut self, mid: u64, at: Option<f64>, track_kind: Option<TrackKind>) {
        let Some(m) = self.project.media(mid).cloned() else { return };
        self.checkpoint();
        let dur = match m.kind {
            MediaKind::Image => PHOTO_DEFAULT,
            _ => m.duration.max(MIN_CLIP),
        };
        let id = self.project.id();
        let mut c = Clip::new(id, 0.0, dur, Content::Media { media: mid });
        let kind = match (m.kind, track_kind) {
            (MediaKind::Audio, _) => TrackKind::Audio,
            (_, Some(TrackKind::Overlay)) => TrackKind::Overlay,
            _ => TrackKind::Main,
        };
        match kind {
            TrackKind::Main => {
                let end = self.project.tracks[0].clips.iter().map(|c| c.end()).fold(0.0, f64::max);
                let t = at.unwrap_or(end);
                // insert at a clip boundary near t
                let at = if self.project.main_magnet {
                    self.project.tracks[0]
                        .clips
                        .iter()
                        .find(|o| o.contains(t))
                        .map(|o| if t - o.start < o.dur / 2.0 { o.start } else { o.end() })
                        .unwrap_or(end.min(t.max(0.0)).max(if t >= end { end } else { 0.0 }))
                } else {
                    t.max(0.0)
                };
                for o in self.project.tracks[0].clips.iter_mut() {
                    if o.start >= at - 1e-6 {
                        o.start += dur;
                    }
                }
                c.start = at;
                self.project.tracks[0].clips.push(c);
            }
            k => {
                c.start = at.unwrap_or(self.playhead).max(0.0);
                let ti = self.project.track_with_room(k, c.start, c.end());
                self.project.tracks[ti].clips.push(c);
            }
        }
        self.selected = Some(id);
        self.project.pack_main();
        if m.kind == MediaKind::Video {
            if let Some(path) = m.path.clone() {
                self.read_layers(id, path);
            }
        }
    }

    /// Les texta og hljóðrásir myndbandsins í bakgrunni; þau verða að lögum á tímalínunni.
    fn read_layers(&mut self, clip: u64, path: PathBuf) {
        let (Some(ffmpeg), Some(ffprobe)) = (media::tool("ffmpeg"), media::tool("ffprobe")) else { return };
        let tools = crate::media::Tools { ffmpeg, ffprobe };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let tracks = crate::tracks::probe_tracks(&tools, &path);
            if tracks.audio.len() < 2 && !tracks.subs.iter().any(|s| s.text) {
                return; // ekkert aukalega
            }
            let mut subs = vec![];
            for (i, s) in tracks.subs.iter().enumerate().filter(|(_, s)| s.text) {
                if let Ok(c) = crate::tracks::load_cues(&tools, &path, s) {
                    if !c.is_empty() {
                        subs.push((i, c));
                    }
                }
            }
            let _ = tx.send(LayerJob { clip, tracks, subs });
        });
        self.layer_jobs.push(rx);
    }

    /// Bætir textum (hver í sínu lagi) og auka hljóðrásum (þögguðum) við klippuna sem þau komu úr.
    fn poll_layers(&mut self) {
        let mut done = vec![];
        self.layer_jobs.retain(|rx| match rx.try_recv() {
            Ok(j) => {
                done.push(j);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for j in done {
            let Some(c) = self.project.clip(j.clip).cloned() else { continue };
            let Some(mid) = c.media_id() else { continue };
            self.checkpoint();
            let speed = if c.speed > 0.0 { c.speed } else { 1.0 };
            // hljóð: klippan spilar sjálfgefnu rásina, hinar koma sem þögguð lög
            if j.tracks.audio.len() > 1 {
                let main = j.tracks.audio.iter().find(|a| a.default).unwrap_or(&j.tracks.audio[0]).n;
                if let Some(cm) = self.project.clip_mut(j.clip) {
                    cm.audio_stream = Some(main);
                }
                for a in j.tracks.audio.iter().filter(|a| a.n != main) {
                    let id = self.project.id();
                    let mut ac = Clip::new(id, c.start, c.dur, Content::Media { media: mid });
                    ac.src_in = c.src_in;
                    ac.speed = c.speed;
                    ac.reverse = c.reverse;
                    ac.audio_stream = Some(a.n);
                    ac.link = Some(Link { parent: c.id, src: c.src_in });
                    let tid = self.project.id();
                    self.project.tracks.push(Track { id: tid, kind: TrackKind::Audio, clips: vec![ac], muted: true, hidden: false, name: a.label.clone() });
                }
            }
            // textar: hver í sínu lagi; íslenski (eða sá fyrsti) sést, hinir eru faldir
            if !j.subs.is_empty() {
                let (style, tf) = self.caption_template();
                let shown = j.subs.iter().position(|(i, _)| j.tracks.subs[*i].lang == "is").unwrap_or(0);
                for (k, (i, cues)) in j.subs.iter().enumerate() {
                    let tid = self.project.id();
                    let mut clips = vec![];
                    for q in cues {
                        let a = (q.start - c.src_in) / speed;
                        let b = ((q.end - c.src_in) / speed).min(c.dur);
                        if b <= 0.0 || a >= c.dur || b - a < 0.05 {
                            continue;
                        }
                        let a = a.max(0.0);
                        let id = self.project.id();
                        let mut tc = Clip::new(id, c.start + a, b - a, Content::Text(TextStyle { text: q.text.clone(), ..style.clone() }));
                        tc.tf = tf.clone();
                        tc.link = Some(Link { parent: c.id, src: c.src_in + a * speed });
                        clips.push(tc);
                    }
                    if !clips.is_empty() {
                        let name = j.tracks.subs[*i].label.clone();
                        self.project.tracks.push(Track { id: tid, kind: TrackKind::Text, clips, muted: false, hidden: k != shown, name });
                    }
                }
                self.item_tex.clear();
            }
        }
    }

    /// Lög sem komu úr myndbandsklippu fylgja henni ef hún er færð eða klippt framan af.
    fn sync_links(&mut self) {
        let parents: HashMap<u64, (f64, f64, f64)> = self
            .project
            .tracks
            .iter()
            .flat_map(|t| t.clips.iter())
            .filter(|c| c.link.is_none())
            .map(|c| (c.id, (c.start, c.src_in, if c.speed > 0.0 { c.speed } else { 1.0 })))
            .collect();
        for t in self.project.tracks.iter_mut() {
            for c in t.clips.iter_mut() {
                let Some(l) = c.link else { continue };
                let Some((ps, pin, sp)) = parents.get(&l.parent) else { continue };
                let want = ps + (l.src - pin) / sp;
                if (want - c.start).abs() > 1e-4 {
                    c.start = want;
                }
            }
        }
    }

    pub fn add_item(&mut self, content: Content, kind: TrackKind) {
        self.checkpoint();
        let id = self.project.id();
        let start = self.playhead;
        let c = Clip::new(id, start, ITEM_DEFAULT, content);
        let ti = self.project.track_with_room(kind, start, start + ITEM_DEFAULT);
        self.project.tracks[ti].clips.push(c);
        self.project.pack_main();
        self.selected = Some(id);
        self.insp_tab = 0;
    }

    pub fn apply_transition(&mut self, kind: TransitionKind) {
        // the join closest to the playhead, or the selected main clip's start
        let main = &self.project.tracks[0].clips;
        if main.len() < 2 {
            self.toast(tt("Transitions go between two clips on the main track"));
            return;
        }
        let mut target = None;
        if let Some(s) = self.selected {
            if let Some(i) = main.iter().position(|c| c.id == s) {
                target = Some(if i == 0 { 1 } else { i });
            }
        }
        if target.is_none() {
            let mut best = (f64::MAX, 1);
            for i in 1..main.len() {
                let d = (main[i].start - self.playhead).abs();
                if d < best.0 {
                    best = (d, i);
                }
            }
            target = Some(best.1);
        }
        let i = target.unwrap();
        if (main[i - 1].end() - main[i].start).abs() > 1e-3 {
            self.toast(tt("The two clips need to touch for a transition"));
            return;
        }
        let id = main[i].id;
        self.checkpoint();
        if let Some(c) = self.project.clip_mut(id) {
            c.transition_in = Some(Transition { kind, duration: TRANSITION_DEFAULT });
        }
        self.project.pack_main();
        self.selected = Some(id);
        self.insp_goto = Some("Transition");
        self.toast(format!("{} added", kind.name()));
    }

    pub fn import_dialog(&mut self, audio_only: bool) {
        let mut exts: Vec<&str> = vec![];
        if !audio_only {
            exts.extend(media::VIDEO_EXT);
            exts.extend(media::IMAGE_EXT);
        }
        exts.extend(media::AUDIO_EXT);
        let picked = rfd::FileDialog::new().set_title(tt("Import media")).add_filter(tt("Media"), &exts).pick_files();
        if let Some(files) = picked {
            self.import_paths(files);
        }
    }

    pub fn import_paths(&mut self, files: Vec<PathBuf>) {
        if files.is_empty() {
            return;
        }
        let files: Vec<PathBuf> = files.into_iter().map(|f| std::path::absolute(&f).unwrap_or(f)).collect();
        let first = self.project.next_id + 1;
        self.project.next_id += files.len() as u64 + 1;
        self.importing += files.len();
        media::import_async(files, first, self.loader_tx.clone());
    }

    fn poll_loader(&mut self, ctx: &egui::Context) {
        self.poll_layers();
        if !self.layer_jobs.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        self.sync_links();
        while let Ok(msg) = self.loader_rx.try_recv() {
            match msg {
                Loaded::Probed(r) => {
                    self.importing = self.importing.saturating_sub(1);
                    match r {
                        Ok(m) => {
                            if !self.project.media.iter().any(|o| o.id == m.id) {
                                let id = m.id;
                                self.project.media.push(m);
                                if self.auto_place.remove(&id) {
                                    let (at, kind) = self.place_at.remove(&id).map(|(t, k)| (Some(t), Some(k))).unwrap_or((None, None));
                                    // hljóðskrá fer alltaf á hljóðrás
                                    let kind = if self.project.media(id).map(|m| m.kind) == Some(MediaKind::Audio) { at.map(|_| TrackKind::Audio) } else { kind };
                                    self.add_media_to_timeline(id, at, kind);
                                }
                            }
                        }
                        Err(e) => self.toast(e),
                    }
                }
                Loaded::Thumbs(id, imgs) => {
                    let tex = imgs
                        .iter()
                        .enumerate()
                        .map(|(i, im)| ctx.load_texture(format!("thumb{id}_{i}"), ColorImage::from_rgba_unmultiplied([im.w, im.h], &im.px), TextureOptions::LINEAR))
                        .collect();
                    self.thumbs.insert(id, tex);
                }
                Loaded::Wave(id, w) => {
                    self.waves.insert(id, w);
                }
                Loaded::Still(id, img) => {
                    self.stills.insert(id, Arc::new(img));
                }
            }
        }
        self.poll_captions();
        // Test: RYNIR_TEST_SAVE=<file> saves the project there once the imported clips (and the
        // captions, when RYNIR_TEST_CAPTIONS is set) are in.
        let caps_wanted = std::env::var_os("RYNIR_TEST_CAPTIONS").is_some();
        let caps_ready = !caps_wanted || (!self.caption_ids().is_empty() && self.captions.running.is_none()) || self.captions.error.is_some();
        if self.importing == 0 && self.auto_place.is_empty() && self.clip_count() > 0 && self.project_path.is_none() && caps_ready {
            if let Some(f) = std::env::var_os("RYNIR_TEST_SAVE") {
                self.save_to(PathBuf::from(f));
            }
        }
        // Test: RYNIR_TEST_MASK="ellipse:40" (or "rect:0", "pen") puts a mask with this feather on
        // the first clip, selects it and opens the Mask tab ("pen" only opens the tab).
        // Test: RYNIR_TEST_OVERLAY=<file> puts this file on an overlay track at 0 s once the clips are in.
        if let Some(f) = std::env::var_os("RYNIR_TEST_OVERLAY").map(PathBuf::from) {
            static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if self.importing == 0 && self.auto_place.is_empty() && self.clip_count() > 0 && !DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                self.import_and_place_at(f, 0.0, TrackKind::Overlay);
            }
        }
        let overlay_wanted = std::env::var_os("RYNIR_TEST_OVERLAY").is_some();
        if let Ok(spec) = std::env::var("RYNIR_TEST_MASK") {
            static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            let overlay_in = !overlay_wanted || self.project.tracks.iter().any(|t| t.kind == TrackKind::Overlay && !t.clips.is_empty());
            if self.importing == 0 && self.auto_place.is_empty() && self.clip_count() > 0 && overlay_in && !DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                let (shape, feather) = spec.split_once(':').unwrap_or((spec.as_str(), "0"));
                let feather = feather.parse::<f32>().unwrap_or(0.0);
                // ("split" fer á klippuna á yfirlagsrásinni ef hún er til)
                let on_overlay = if shape == "split" { self.project.tracks.iter().find(|t| t.kind == TrackKind::Overlay).and_then(|t| t.clips.first()).map(|c| c.id) } else { None };
                let first = on_overlay.or_else(|| self.project.tracks.iter().find(|t| t.kind == TrackKind::Main).and_then(|t| t.clips.first()).map(|c| c.id));
                if let Some(id) = first {
                    let m = match shape {
                        "rect" => Some(Mask::rectangle()),
                        "ellipse" => Some(Mask::ellipse()),
                        "split" => {
                            let mut m = Mask::split();
                            // RYNIR_TEST_SPLIT="0.3,20": staða og halli
                            if let Some((p, a)) = std::env::var("RYNIR_TEST_SPLIT").ok().and_then(|v| v.split_once(',').map(|(p, a)| (p.parse::<f32>().unwrap_or(0.5), a.parse::<f32>().unwrap_or(0.0)))) {
                                m.split = Some(crate::cutline::model::Split { pos: [p, 0.5], angle: a });
                                m.sync_split();
                            }
                            Some(m)
                        }
                        _ => None,
                    };
                    if let (Some(m), Some(c)) = (m, self.project.clip_mut(id)) {
                        c.mask = Some(Mask { feather, invert: std::env::var_os("RYNIR_TEST_MASK_INVERT").is_some(), ..m });
                    }
                    self.selected = Some(id);
                    self.insp_goto = Some("Mask");
                }
            }
        }
        // Test: RYNIR_TEST_EXPORT=<folder> exports once the clips (and captions) are in, and writes
        // the outcome to <folder>/result.txt.
        if let Some(dir) = std::env::var_os("RYNIR_TEST_EXPORT").map(PathBuf::from) {
            let busy = self.importing > 0 || !self.auto_place.is_empty() || self.captions.running.is_some();
            let want_caps = std::env::var_os("RYNIR_TEST_CAPTIONS").is_some();
            let caps_ready = !want_caps || !self.caption_ids().is_empty() || self.captions.error.is_some();
            if !busy && caps_ready && self.clip_count() > 0 && self.export.running.is_none() && self.export.result.is_none() && !self.export.open {
                self.export.open = true;
                self.export.settings.folder = dir.clone();
                self.export.settings.name = "export-test".into();
                self.export.settings.resolution = 480;
                // RYNIR_TEST_EXPORT_FORMAT=mp3|wav|mov: that kind of file instead of mp4
                if let Some(f) = std::env::var("RYNIR_TEST_EXPORT_FORMAT").ok() {
                    if let Some(c) = crate::cutline::export::Container::ALL.into_iter().find(|c| c.ext() == f) {
                        self.export.settings.container = c;
                    }
                }
                match crate::cutline::export::start(&self.project, &self.export.settings) {
                    Ok(rx) => self.export.running = Some(rx),
                    Err(e) => self.export.result = Some(Err(e)),
                }
            }
            if let Some(r) = &self.export.result {
                let line = match r {
                    Ok(p) => format!("OK {} gpu={:?}", p.display(), crate::hw::found().flatten().filter(|_| crate::hw::enabled()).map(|g| g.label())),
                    Err(e) => format!("FAILED {e}"),
                };
                let f = dir.join("result.txt");
                if std::fs::read_to_string(&f).ok().as_deref() != Some(line.as_str()) {
                    let _ = std::fs::create_dir_all(&dir);
                    let _ = std::fs::write(f, line);
                    // RYNIR_TEST_EXPORT_QUIT: close the program once the outcome is written
                    if std::env::var_os("RYNIR_TEST_EXPORT_QUIT").is_some() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        }
        // Test: RYNIR_TEST_CAPTIONS=<accuracy 0-2> makes captions once the imported clips are in.
        if self.importing == 0 && self.auto_place.is_empty() && self.captions.running.is_none() && self.clip_count() > 0 && self.captions.status.is_empty() {
            if let Some(q) = std::env::var("RYNIR_TEST_CAPTIONS").ok().and_then(|v| v.parse::<usize>().ok()) {
                self.captions.quality = q.min(crate::cutline::captions::MODELS.len() - 1);
                // RYNIR_TEST_CAPTION_LOOK=1: word by word with a highlight box
                if let Some(l) = std::env::var("RYNIR_TEST_CAPTION_LOOK").ok().and_then(|v| v.parse::<usize>().ok()) {
                    self.captions.look = l.min(1);
                }
                // RYNIR_TEST_RATIO=<n>: picture shape from RATIOS (2 = 9:16)
                if let Some(r) = std::env::var("RYNIR_TEST_RATIO").ok().and_then(|v| v.parse::<usize>().ok()) {
                    self.project.ratio = r.min(RATIOS.len() - 1);
                }
                self.left_tab = LeftTab::Text;
                self.left_sub = 2;
                self.selected = None;
                self.start_captions();
            }
        }
        while let Ok(f) = self.grabber.results.try_recv() {
            self.raw_frames.insert(f.key, (Arc::new(f.img), self.frame_no));
        }
        while let Some(rx) = &self.export.running {
            match rx.try_recv() {
                Ok(ExportMsg::Progress(p)) => self.export.progress = p,
                Ok(ExportMsg::Done(p)) => {
                    self.export.result = Some(Ok(p));
                    self.export.running = None;
                }
                Ok(ExportMsg::Failed(e)) => {
                    self.export.result = Some(Err(e));
                    self.export.running = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => {
                    self.export.running = None;
                }
            }
        }
    }

    /// A picture of the media at source time `src_t`, with colour adjustment applied.
    pub fn media_texture(&mut self, ctx: &egui::Context, clip: &Clip, m: &Media, src_t: f64, adj: &Adjust, mask: Option<MaskUse>) -> Option<egui::TextureId> {
        // maskinn er hluti af lyklinum: sama mynd með öðrum maska fær aðra áferð
        let ah = adj_hash(adj) ^ mask.map(|mu| mu.key()).unwrap_or(0);
        let (key, raw) = match m.kind {
            MediaKind::Image => (TexKey { src: m.id, tick: -1, adj: ah }, self.stills.get(&m.id).cloned()),
            MediaKind::Video => {
                let tick = media::tick_of(src_t.min(m.duration - 0.04).max(0.0));
                let fk = FrameKey { media: m.id, tick };
                let mut found = self.raw_frames.get(&fk).map(|r| r.0.clone());
                let path = m.path.clone()?;
                let (w, h) = media::preview_size(m.width, m.height, media::PREVIEW_W);
                if self.playing && clip.freeze.is_none() && !clip.reverse && clip.speed <= 4.0 {
                    let restart = match self.streams.get(&clip.id) {
                        Some(s) => s.media != m.id || src_t < s.start - 0.05 || s.next_time().map(|n| src_t > n + 1.0).unwrap_or(false) && src_t > s.start + 1.5,
                        None => true,
                    };
                    if restart {
                        if let Some(s) = Stream::open(m.id, &path, src_t, w, h) {
                            self.streams.insert(clip.id, s);
                        }
                    }
                    if let Some(s) = self.streams.get_mut(&clip.id) {
                        if let Some((ft, img)) = s.take_until(src_t) {
                            let k = FrameKey { media: m.id, tick: media::tick_of(ft + 0.001) };
                            let arc = Arc::new(img);
                            self.raw_frames.insert(k, (arc.clone(), self.frame_no));
                            let tk = TexKey { src: m.id, tick: k.tick, adj: ah };
                            self.upload(ctx, tk, &arc, adj, mask);
                            self.last_good.insert(clip.id, tk);
                        }
                    }
                    let lg = self.last_good.get(&clip.id).copied();
                    if let Some(tk) = lg {
                        if let Some(t) = self.textures.get_mut(&tk) {
                            t.1 = self.frame_no;
                            return Some(t.0.id());
                        }
                    }
                } else if found.is_none() {
                    self.grabber.request(fk, path, w, h);
                }
                if let Some(r) = self.raw_frames.get_mut(&fk) {
                    r.1 = self.frame_no;
                    found = Some(r.0.clone());
                }
                (TexKey { src: m.id, tick, adj: ah }, found)
            }
            MediaKind::Audio => return None,
        };
        if let Some(t) = self.textures.get_mut(&key) {
            t.1 = self.frame_no;
            self.last_good.insert(clip.id, key);
            return Some(t.0.id());
        }
        if let Some(raw) = raw {
            self.upload(ctx, key, &raw, adj, mask);
            self.last_good.insert(clip.id, key);
            return self.textures.get(&key).map(|t| t.0.id());
        }
        // still loading: keep showing the last picture of this clip
        let lg = self.last_good.get(&clip.id).copied()?;
        self.textures.get(&lg).map(|t| t.0.id())
    }

    fn upload(&mut self, ctx: &egui::Context, key: TexKey, raw: &Rgba, adj: &Adjust, mask: Option<MaskUse>) {
        if self.textures.contains_key(&key) {
            return;
        }
        let alpha = mask.and_then(|mu| self.mask_alpha(mu, raw.w, raw.h));
        let img = if adj.is_neutral() && alpha.is_none() {
            ColorImage::from_rgba_unmultiplied([raw.w, raw.h], &raw.px)
        } else {
            let mut c = Rgba { w: raw.w, h: raw.h, px: raw.px.clone() };
            if !adj.is_neutral() {
                raster::apply_adjust(&mut c, adj);
            }
            if let Some(a) = &alpha {
                raster::apply_mask(&mut c, a);
            }
            ColorImage::from_rgba_unmultiplied([c.w, c.h], &c.px)
        };
        let t = ctx.load_texture(format!("f{}_{}_{}", key.src, key.tick, key.adj), img, TextureOptions::LINEAR);
        self.textures.insert(key, (t, self.frame_no));
    }

    /// Gegnsæi maskans fyrir mynd af þessari stærð (geymt, svo það er ekki reiknað í hverjum ramma).
    fn mask_alpha(&mut self, mu: MaskUse, w: usize, h: usize) -> Option<Arc<Vec<u8>>> {
        let k = (mu.key(), w, h);
        if let Some(a) = self.mask_cache.get(&k) {
            return Some(a.clone());
        }
        let a = Arc::new(raster::mask_alpha(mu.mask, w, h, mu.feather_frac * w as f32, mu.flip)?);
        if self.mask_cache.len() > 48 {
            self.mask_cache.clear();
        }
        self.mask_cache.insert(k, a.clone());
        Some(a)
    }

    /// Texture for a text or sticker clip, drawn for a canvas `canvas_w` × `canvas_h` px.
    pub fn item_texture(&mut self, ctx: &egui::Context, clip: &Clip, canvas_w: f32, canvas_h: f32) -> Option<(egui::TextureId, [usize; 2])> {
        let bucket = ((canvas_h / 8.0).round() * 8.0).max(8.0);
        // widest the text may be, in the texture's own pixels (it is drawn at `bucket` height)
        let max_w = raster::text_max_width(canvas_w * bucket / canvas_h.max(1.0), &clip.tf);
        let mut h: u64 = 1469598103934665603;
        let mut feed = |b: &[u8]| {
            for x in b {
                h = (h ^ *x as u64).wrapping_mul(1099511628211);
            }
        };
        feed(&bucket.to_bits().to_le_bytes());
        let img = match &clip.content {
            Content::Text(s) => {
                // Orð fyrir orð: orðið sem er sagt núna (eftir spilunarlínunni) fær kassann.
                let word = if s.highlight { s.active_word(self.playhead - clip.start, clip.dur) } else { None };
                feed(s.text.as_bytes());
                feed(&[s.size as u8, (s.size >> 8) as u8, s.bold as u8, s.outline as u8, s.background as u8, s.highlight as u8, s.uppercase as u8]);
                feed(s.font.as_bytes());
                feed(&(max_w.round() as u32).to_le_bytes());
                feed(&s.color);
                feed(&s.highlight_color);
                feed(&(word.map(|w| w as u32 + 1).unwrap_or(0)).to_le_bytes());
                if let Some((t, sz, hh)) = self.item_tex.get(&clip.id) {
                    if *hh == h {
                        return Some((t.id(), *sz));
                    }
                }
                let mut st = s.clone();
                st.render_word = word;
                raster::text_picture(&st, bucket, max_w)
            }
            Content::Sticker { shape, color } => {
                feed(&[*shape as u8]);
                feed(color);
                if let Some((t, sz, hh)) = self.item_tex.get(&clip.id) {
                    if *hh == h {
                        return Some((t.id(), *sz));
                    }
                }
                raster::sticker_picture(*shape, *color, (bucket * 0.3) as usize)
            }
            _ => return None,
        };
        let t = ctx.load_texture(format!("item{}", clip.id), ColorImage::from_rgba_unmultiplied([img.w, img.h], &img.px), TextureOptions::LINEAR);
        let id = t.id();
        self.item_tex.insert(clip.id, (t, [img.w, img.h], h));
        Some((id, [img.w, img.h]))
    }

    pub fn ui_texture(&mut self, ctx: &egui::Context, name: &str, make: impl FnOnce() -> Rgba) -> egui::TextureId {
        if let Some(t) = self.ui_tex.get(name) {
            return t.id();
        }
        let img = make();
        let t = ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([img.w, img.h], &img.px), TextureOptions::LINEAR);
        let id = t.id();
        self.ui_tex.insert(name.to_string(), t);
        id
    }

    fn evict(&mut self) {
        let now = self.frame_no;
        if self.textures.len() > 160 {
            self.textures.retain(|_, v| now - v.1 < 90);
        }
        if self.raw_frames.len() > 120 {
            self.raw_frames.retain(|_, v| now - v.1 < 120);
        }
    }

    // ---------- playback ----------
    pub fn toggle_play(&mut self) {
        if self.playing {
            self.pause();
        } else {
            if self.playhead >= self.project.duration() - 0.02 {
                self.playhead = 0.0;
            }
            self.playing = true;
            self.last_tick = Instant::now();
        }
    }
    pub fn pause(&mut self) {
        self.playing = false;
        self.audio.stop_all();
        self.streams.clear();
    }
    pub fn seek(&mut self, t: f64) {
        let t = t.max(0.0);
        if (t - self.playhead).abs() > 1e-9 {
            self.playhead = t;
            if self.playing {
                self.audio.stop_all();
            }
        }
    }

    fn update_playback(&mut self) {
        if !self.playing {
            return;
        }
        let now = Instant::now();
        // Klukkan fylgir rauntíma eins og hljóðið: ef rammi er seinn (stórt myndband) hoppar
        // myndin fram í stað þess að dragast aftur úr hljóðinu (áður mest 0,25 s í hverjum ramma)
        let dt = now.duration_since(self.last_tick).as_secs_f64().min(5.0);
        self.last_tick = now;
        // Hljóðið er klukkan: myndin sýnir það sem heyrist. Löng skrá er stundum sein að fara
        // af stað eða hikstar (netdrif); áður hélt myndin áfram eftir rauntíma og hljóðið varð
        // æ meira á eftir. Nú bíður myndin meðan hljóðið fer af stað og fylgir því svo.
        match self.audio.clock() {
            crate::cutline::audio::Clock::At(t) if (t - self.playhead).abs() < 3.0 => self.playhead = t.max(self.playhead - 0.2),
            crate::cutline::audio::Clock::Starting => {}
            _ => self.playhead += dt,
        }
        let end = self.project.duration();
        if self.playhead >= end {
            self.playhead = end;
            self.pause();
            return;
        }
        // sound: start clips that are under the playhead
        let t = self.playhead;
        let mut want: Vec<u64> = vec![];
        let tracks = self.project.tracks.clone();
        for tr in tracks.iter().filter(|tr| !tr.muted && (tr.kind == TrackKind::Main || tr.kind == TrackKind::Overlay || tr.kind == TrackKind::Audio)) {
            for c in tr.clips.iter().filter(|c| c.contains(t) && !c.muted && c.freeze.is_none()) {
                let Some(m) = c.media_id().and_then(|id| self.project.media(id)) else { continue };
                if !m.has_audio {
                    continue;
                }
                let Some(path) = m.path.clone() else { continue };
                want.push(c.id);
                if !self.audio.is_playing(c.id) && t - c.start < c.dur - 0.05 {
                    self.audio.start(ClipSound {
                        clip: c.id,
                        path: &path,
                        src_in: c.src_in,
                        src_len: c.src_len(),
                        speed: c.speed,
                        reverse: c.reverse,
                        volume_db: c.volume_db,
                        fade_in: c.fade_in,
                        fade_out: c.fade_out,
                        dur: c.dur,
                        offset: t - c.start,
                        stream: c.audio_stream,
                    }, t);
                }
            }
        }
        self.audio.retain(&want);
        let live: Vec<u64> = want.clone();
        let visible: Vec<u64> = tracks.iter().flat_map(|tr| tr.clips.iter()).filter(|c| c.start <= t + 0.5 && c.end() >= t - 0.5).map(|c| c.id).collect();
        self.streams.retain(|k, _| visible.contains(k) || live.contains(k));
    }

    pub fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.wants_keyboard_input() {
            return;
        }
        let (cmd, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        if pressed(Key::Space) {
            self.toggle_play();
        }
        if cmd && pressed(Key::B) {
            self.split_at_playhead();
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.delete_selected();
        }
        if cmd && pressed(Key::Z) {
            if shift {
                self.do_redo();
            } else {
                self.do_undo();
            }
        }
        if cmd && pressed(Key::Y) {
            self.do_redo();
        }
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            self.copy_selected();
        }
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)))) {
            self.paste();
        }
        if cmd && pressed(Key::I) {
            self.import_dialog(false);
        }
        if cmd && pressed(Key::E) {
            self.open_export();
        }
        if cmd && pressed(Key::S) {
            self.request_save(shift);
        }
        if cmd && pressed(Key::O) {
            self.request(Pending::Open(None));
        }
        if cmd && (pressed(Key::Equals) || pressed(Key::Plus)) {
            self.zoom_by(1.25);
        }
        if cmd && pressed(Key::Minus) {
            self.zoom_by(1.0 / 1.25);
        }
        if !cmd && pressed(Key::ArrowLeft) {
            let t = ((self.playhead * 30.0).round() - 1.0) / 30.0;
            self.seek(t);
        }
        if !cmd && pressed(Key::ArrowRight) {
            let t = ((self.playhead * 30.0).round() + 1.0) / 30.0;
            self.seek(t);
        }
        if pressed(Key::Home) {
            self.seek(0.0);
        }
        if pressed(Key::End) {
            self.seek(self.project.duration());
        }
    }

    pub fn open_export(&mut self) {
        self.pause();
        self.export.open = true;
        self.export.result = None;
        self.export.progress = 0.0;
        if self.export.settings.name.is_empty() {
            self.export.settings.name = self.project.name.clone();
        }
    }

    /// Vista: beint í verkefnisskrána ef hún er til (og ekki spurt), annars opnast glugginn
    /// „Vista verkefni“ með hakinu „Taka skrárnar á tímalínunni með“.
    pub fn request_save(&mut self, ask: bool) {
        if !ask && self.project_path.is_some() {
            self.save_project(false);
        } else {
            self.save_ask = Some(self.save_ask.unwrap_or(false));
        }
    }

    /// Möppan sem vistunarglugginn byrjar í.
    fn save_start_dir(&self) -> Option<PathBuf> {
        self.project_path
            .as_ref()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .or_else(|| self.project.media.iter().filter_map(|m| m.path.as_ref()).find_map(|p| p.parent().map(|d| d.to_path_buf())))
            .or_else(|| self.default_dir.clone())
            .filter(|d| d.is_dir())
    }

    /// Skrárnar á tímalínunni (sem eru til á diskinum) og samanlögð stærð þeirra.
    fn timeline_files(&self) -> (Vec<PathBuf>, u64) {
        let used: std::collections::HashSet<u64> = self.project.tracks.iter().flat_map(|t| t.clips.iter()).filter_map(|c| c.media_id()).collect();
        let files: Vec<PathBuf> = self.project.media.iter().filter(|m| used.contains(&m.id)).filter_map(|m| m.path.clone()).filter(|p| p.is_file()).collect();
        let size = files.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
        (files, size)
    }

    /// Glugginn „Vista verkefni“: hakið og svo venjulegi vistunargluggi stýrikerfisins.
    pub fn save_window(&mut self, ctx: &egui::Context) {
        let Some(mut include) = self.save_ask else { return };
        let (files, size) = self.timeline_files();
        let mut go = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::new("cl_save_window")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.heading(tt("Save edit project"));
            ui.add_space(8.0);
            ui.checkbox(&mut include, tt("Include files on timeline"));
            let note = if include {
                crate::tf!(
                    "Verkefnið og {} skrár ({}) fara saman í eina .meditz-skrá sem má senda eða færa á aðra tölvu. ReelNotes opnar hana og afpakkar sjálft.",
                    "The project and {} files ({}) go into one .meditz file that can be sent or moved to another computer. ReelNotes opens and unpacks it by itself.",
                    files.len(),
                    crate::compress::fmt_bytes(size)
                )
            } else {
                tt("Only the project file (.rnedit) is saved; it points to the video files where they are, e.g. on the shared server.").to_string()
            };
            ui.label(egui::RichText::new(note).size(12.0).color(theme::TEXT_DIM));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                let b = egui::Button::new(egui::RichText::new(tt("Save…")).color(theme::ON_ACCENT)).fill(theme::ACCENT);
                if ui.add(b).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                    go = true;
                }
                if ui.button(tt("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                    cancel = true;
                }
            });
        });
        self.save_ask = Some(include);
        if cancel {
            self.save_ask = None;
        } else if go {
            self.save_ask = None;
            if include {
                self.save_bundle_ask();
            } else {
                self.save_project(true);
            }
        }
    }

    /// Spyr hvar verkefnið með skrám (.meditz) á að vistast og skrifar það í bakgrunni.
    fn save_bundle_ask(&mut self) {
        let ext = crate::ziputil::BUNDLE_EXT;
        let mut d = rfd::FileDialog::new()
            .set_title(tt("Save project with files"))
            .add_filter(tt("ReelNotes project with files"), &[ext])
            .set_file_name(format!("{}.{ext}", self.project_label()));
        if let Some(dir) = self.save_start_dir() {
            d = d.set_directory(dir);
        }
        let Some(out) = d.save_file().map(|p| if p.extension().map(|e| e != ext).unwrap_or(true) { p.with_extension(ext) } else { p }) else { return };
        if self.bundle_rx.is_some() {
            self.toast(tt("Still saving the previous one, wait a moment."));
            return;
        }
        // Afrit af verkefninu þar sem hver skrá er í media/ inni í zip-skránni
        let mut proj = self.project.clone();
        let mut files: Vec<(PathBuf, String)> = vec![];
        let mut taken: std::collections::HashMap<PathBuf, String> = Default::default();
        for m in proj.media.iter_mut() {
            let Some(src) = m.path.clone().filter(|p| p.is_file()) else { continue };
            let name = match taken.get(&src) {
                Some(n) => n.clone(),
                None => {
                    let base = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| format!("media{}", m.id));
                    let mut name = base.clone();
                    let mut k = 2;
                    while files.iter().any(|(_, n)| n.eq_ignore_ascii_case(&name)) {
                        let p = std::path::Path::new(&base);
                        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        let e = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                        name = format!("{stem} ({k}){e}");
                        k += 1;
                    }
                    files.push((src.clone(), name.clone()));
                    taken.insert(src.clone(), name.clone());
                    name
                }
            };
            m.rel = Some(format!("media/{name}"));
            m.path = None;
        }
        let json = match serde_json::to_string_pretty(&proj) {
            Ok(j) => j,
            Err(e) => {
                self.toast(crate::tf!("Ekki tókst að vista: {e}", "Couldn't save: {e}"));
                return;
            }
        };
        let name: String = self.project_label().chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect();
        let (tx, rx) = channel();
        self.toast(crate::tf!("Vista verkefni með {} skrám…", "Saving the project with {} files…", files.len()));
        std::thread::spawn(move || {
            let r = crate::ziputil::write_bundle(&json, &name, &files, &out).map(|_| out);
            let _ = tx.send(r);
        });
        self.bundle_rx = Some(rx);
    }

    /// Les niðurstöðu vistunar með skrám. Kallað í hverjum ramma.
    pub fn poll_bundle(&mut self, ctx: &egui::Context) {
        let Some(r) = self.bundle_rx.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            if self.bundle_rx.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            }
            return;
        };
        self.bundle_rx = None;
        match r {
            Ok(p) => self.toast(crate::tf!("Vistað með skrám: {}", "Saved with files: {}", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())),
            Err(e) => self.toast(crate::tf!("Ekki tókst að vista: {e}", "Couldn't save: {e}")),
        }
    }

    /// Save to the project file (asking where the first time, or always with `ask`).
    /// Returns true when it was saved.
    pub fn save_project(&mut self, ask: bool) -> bool {
        let path = if ask || self.project_path.is_none() {
            // start next to the project, else next to the first video (often the shared server)
            let dir = self
                .project_path
                .as_ref()
                .and_then(|p| p.parent().map(|d| d.to_path_buf()))
                .or_else(|| self.project.media.iter().filter_map(|m| m.path.as_ref()).find_map(|p| p.parent().map(|d| d.to_path_buf())))
                .or_else(|| self.default_dir.clone());
            let mut d = rfd::FileDialog::new().set_title(tt("Save edit project")).add_filter(tt("ReelNotes edit project"), &[PROJECT_EXT]).set_file_name(format!("{}.{PROJECT_EXT}", self.project_label()));
            if let Some(dir) = dir.filter(|d| d.is_dir()) {
                d = d.set_directory(dir);
            }
            d.save_file().map(|p| if p.extension().is_none() { p.with_extension(PROJECT_EXT) } else { p })
        } else {
            self.project_path.clone()
        };
        let Some(p) = path else { return false };
        self.save_to(p)
    }

    /// Write the project file at `p`.
    pub fn save_to(&mut self, p: PathBuf) -> bool {
        // keep each file's place relative to the project file
        let abs = |x: &std::path::Path| std::path::absolute(x).unwrap_or_else(|_| x.to_path_buf());
        let p = abs(&p);
        if let Some(dir) = p.parent() {
            for m in self.project.media.iter_mut() {
                if let Some(f) = m.path.as_mut() {
                    *f = abs(f);
                }
                m.rel = m.path.as_ref().and_then(|f| relative_path(f, dir));
            }
        }
        if self.project.name == "Untitled project" || self.project.name == tt("Untitled project") {
            if let Some(s) = p.file_stem() {
                self.project.name = s.to_string_lossy().to_string();
                self.export.settings.name = self.project.name.clone();
            }
        }
        let written = serde_json::to_string_pretty(&self.project).map_err(|e| e.to_string()).and_then(|s| {
            let tmp = p.with_extension(format!("{PROJECT_EXT}.saving"));
            std::fs::write(&tmp, s).map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &p).map_err(|e| e.to_string())
        });
        match written {
            Ok(()) => {
                self.saved_json = serde_json::to_string(&self.project).ok();
                self.project_path = Some(p.clone());
                self.dirty = false;
                self.toast(crate::tf!("Vistað: {}", "Saved: {}", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                true
            }
            Err(e) => {
                self.toast(crate::tf!("Ekki tókst að vista: {e}", "Couldn't save: {e}"));
                false
            }
        }
    }

    pub fn open_project(&mut self) {
        self.request(Pending::Open(None));
    }

    /// Open a project file (`None` = ask which). Files that moved are looked for next to the
    /// project, then in the shared folder (Windows and Mac paths both work).
    pub fn open_project_at(&mut self, file: Option<PathBuf>) {
        let file = file.or_else(|| {
            let mut d = rfd::FileDialog::new().set_title(tt("Open edit project")).add_filter(tt("ReelNotes edit project"), &[PROJECT_EXT, crate::ziputil::BUNDLE_EXT, "cutline"]);
            if let Some(dir) = self.project_path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).or_else(|| self.default_dir.clone()).filter(|d| d.is_dir()) {
                d = d.set_directory(dir);
            }
            d.pick_file()
        });
        let Some(mut p) = file else { return };
        // Verkefni með skrám (.meditz): afpakkað í möppu við hlið þess og opnað þaðan
        if p.extension().map(|e| e.eq_ignore_ascii_case(crate::ziputil::BUNDLE_EXT)).unwrap_or(false) {
            match crate::ziputil::open_bundle(&p) {
                Ok(proj) => p = proj,
                Err(e) => {
                    self.toast(crate::tf!("Ekki tókst að opna: {e}", "Couldn't open: {e}"));
                    return;
                }
            }
        }
        let read = std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Project>(&s).map_err(|e| e.to_string()));
        match read {
            Ok(mut proj) => {
                let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
                let mut missing = vec![];
                for m in proj.media.iter_mut() {
                    if m.sample.is_some() || m.path.as_ref().map(|f| f.is_file()).unwrap_or(false) {
                        continue;
                    }
                    let mut cands: Vec<PathBuf> = vec![];
                    if let Some(r) = &m.rel {
                        cands.push(r.split('/').fold(dir.clone(), |acc, part| if part == ".." { acc.parent().map(|x| x.to_path_buf()).unwrap_or(acc) } else { acc.join(part) }));
                    }
                    if let Some(f) = &m.path {
                        if let Some(r) = crate::library::resolve_path(&f.to_string_lossy(), self.shared_root.as_deref()) {
                            cands.push(r);
                        }
                        if let Some(n) = f.file_name() {
                            cands.push(dir.join(n));
                        }
                    }
                    match cands.into_iter().find(|c| c.is_file()) {
                        Some(c) => m.path = Some(c),
                        None => missing.push(m.name.clone()),
                    }
                }
                self.pause();
                self.saved_json = serde_json::to_string(&proj).ok();
                self.project = proj;
                self.project_path = Some(p);
                self.undo.clear();
                self.redo.clear();
                self.selected = None;
                self.playhead = 0.0;
                self.item_tex.clear();
                self.textures.clear();
                self.raw_frames.clear();
                self.last_good.clear();
                self.export.settings.name = self.project.name.clone();
                for m in self.project.media.clone() {
                    self.ensure_extras(&m);
                }
                self.dirty = false;
                if missing.is_empty() {
                    self.toast(crate::tf!("Opnaði „{}“", "Opened \"{}\"", self.project_label()));
                } else {
                    self.toast(format!("{} file(s) weren't found: {}", missing.len(), missing.join(", ")));
                }
            }
            Err(e) => self.toast(crate::tf!("Ekki tókst að opna: {e}", "Couldn't open: {e}")),
        }
    }

    pub fn new_project(&mut self) {
        self.pause();
        self.checkpoint();
        let media = self.project.media.clone();
        let next = self.project.next_id;
        self.project = Project::new(tt("Untitled project"));
        self.project.media = media;
        self.project.next_id = next;
        self.project_path = None;
        self.saved_json = None;
        self.selected = None;
        self.playhead = 0.0;
        self.export.settings.name = self.project.name.clone();
        self.dirty = false;
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        ctx.request_repaint();
        if self.frame_no >= 120 && !self.screenshot_sent {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            self.screenshot_sent = true;
        }
        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None })
        });
        if let Some(img) = shot {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let [w, h] = img.size;
            let _ = image::save_buffer(&path, img.as_raw(), w as u32, h as u32, image::ColorType::Rgba8);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if self.frame_no > 600 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl App {
    /// Þysja inn (f > 1) eða út. Lengst út sést öll tímalínan, frá byrjun.
    pub fn zoom_by(&mut self, f: f32) {
        self.zoom = (self.zoom * f).clamp(self.min_zoom, 600.0_f32.max(self.min_zoom));
        if self.zoom <= self.min_zoom * 1.001 {
            self.zoom = self.min_zoom;
            self.scroll_x = 0.0;
        }
    }

    /// Draw the whole editor inside `ui` (the Edit tab). Keyboard shortcuts are handled by
    /// the caller through [`App::shortcuts`], so they only work while the Edit tab is open.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = &ui.ctx().clone();
        self.frame_no += 1;
        self.poll_loader(ctx);
        self.update_playback();
        if matches!(self.drag, Drag::None) {
            self.dirty = self.compute_dirty();
        }
        self.confirm_window(ctx);
        self.save_window(ctx);
        self.poll_bundle(ctx);
        theme::apply_ui(ui);

        crate::cutline::panels::top_bar(self, ui);
        // maskaflipinn setur þetta aftur í hverjum ramma meðan hann er opinn
        self.mask_edit = None;
        if !self.full_preview {
            crate::cutline::timeline::timeline_panel(self, ui);
            // verkfærin og stillingar bútar saman í einum dálki hægra megin (meira pláss fyrir myndina)
            crate::cutline::panels::side_column(self, ui);
        }
        crate::cutline::player::player_panel(self, ui);
        crate::cutline::panels::export_window(self, ctx);
        crate::cutline::panels::media_drag_ghost(self, ctx);
        if let Some((msg, at)) = &self.message {
            if at.elapsed().as_secs_f32() < 2.5 {
                let msg = msg.clone();
                egui::Area::new(egui::Id::new("toast")).anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 56.0)).show(ctx, |ui| {
                    egui::Frame::new().fill(theme::BUTTON).corner_radius(6).inner_margin(egui::Margin::symmetric(14, 8)).show(ui, |ui| {
                        ui.label(egui::RichText::new(msg).color(Color32::WHITE));
                    });
                });
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            } else {
                self.message = None;
            }
        }
        if self.playing || self.importing > 0 || self.export.running.is_some() || !matches!(self.drag, Drag::None) {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
        self.evict();
        self.autosave();
    }

    /// Work that has to go on while another tab is open (reading media, export, saving).
    pub fn background(&mut self, ctx: &egui::Context) {
        self.poll_loader(ctx);
        if self.importing > 0 || self.export.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        self.autosave();
    }
}
