//! Aðalgluggi Rýnis: safn úr sameiginlegri möppu, spilari með tímalínu,
//! teikniverkfæri og athugasemdir sem allir notendur sjá.

use crate::audio::AudioOut;
use crate::egui;
use crate::export::{write_html, ExportJob};
use crate::media::{probe, thumbnail, Decoder, FrameImg, MediaInfo, Tools};
use crate::review::{new_id, now_secs, Note, Review, ReviewState, Stroke, Tool};

/// Síur í safnlistanum.
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum LibView {
    All,
    ForMe,
    Open,
    Ready,
    Approved,
}

/// Stutt tilkynning neðst til hægri.
pub struct Toast {
    pub text: String,
    pub at: Instant,
    pub important: bool,
    /// Myndband og rammi til að hoppa á þegar smellt er.
    pub target: Option<(PathBuf, Option<i64>)>,
}

pub const TOAST_SECONDS: f32 = 7.0;
use crate::settings::{PlayMode, Settings, TimeDisplay};
use crate::Args;
use egui::{Color32, Key, Modifiers, Vec2};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub use crate::library::LibItem;

// Litir: hlutlaus dökkgrá litapalletta (#121316 bakgrunnur, #1B1C1F spjöld, #242527 skil,
// #343436 rammar). Áherslur (valið, hnappar) eru ljósari grár; grænt er bara í lógóinu og
// fyrir samþykkt (DONE).
/// Áherslulitur fyrir línur, merki og texta: ljósgrár svo hann sjáist á dökkum bakgrunni.
pub const ACCENT: Color32 = Color32::from_rgb(0xA6, 0xA9, 0xB0);
/// Valið / virkt (valdar línur, virkir hnappar, val í texta): dekkra en bakgrunnurinn, svo
/// það skeri sig frá spjöldunum án þess að lýsa upp.
pub const HIGHLIGHT: Color32 = Color32::from_rgb(0x08, 0x09, 0x0B);
/// Græni liturinn í lógóinu sjálfu.
#[allow(dead_code)]
pub const LOGO_GREEN: Color32 = Color32::from_rgb(0x00, 0x30, 0x18);
pub const DONE: Color32 = Color32::from_rgb(0x4C, 0xAF, 0x50);
pub const OPEN_RED: Color32 = Color32::from_rgb(0xFF, 0x7A, 0x73);
pub const BG: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
pub const PANEL: Color32 = Color32::from_rgb(0x1B, 0x1C, 0x1F);
pub const PANEL_2: Color32 = Color32::from_rgb(0x24, 0x25, 0x27);
/// Rammar og hreyfður hnappur.
pub const BORDER: Color32 = Color32::from_rgb(0x34, 0x34, 0x36);
pub const VIEWER_BG: Color32 = Color32::from_rgb(0x0B, 0x0C, 0x0E);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x9A, 0x9B, 0xA0);

pub const PRESET_COLOURS: [[u8; 4]; 8] = [
    [255, 122, 115, 255],
    [255, 214, 10, 255],
    [76, 217, 100, 255],
    [61, 167, 235, 255],
    [175, 82, 222, 255],
    [255, 149, 0, 255],
    [255, 255, 255, 255],
    [20, 20, 20, 255],
];
/// Línubreiddir í valmyndinni.
pub const LINE_WIDTHS: [f32; 5] = [2.0, 4.0, 8.0, 16.0, 32.0];
pub const TOOLS: [Tool; 8] = [
    Tool::Brush,
    Tool::Arrow,
    Tool::Circle,
    Tool::Square,
    Tool::Line,
    Tool::Text,
    Tool::Eraser,
    Tool::Laser,
];
pub const LASER_FADE: f32 = 1.2;
/// Sjálfgefin hæð athugasemdar.
pub const NOTE_CELL_HEIGHT: f32 = 169.0;
/// Sjálfgefin leturstærð athugasemda.
pub const NOTE_FONT_SIZE: f32 = 13.0;
/// Sjálfgefin leturstærð texta á mynd.
pub const SCREEN_NOTE_FONT_SIZE: f32 = 14.0;

pub fn c32(c: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

pub fn fmt_date(secs: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(secs, 0)
        .single()
        .map(|d| d.format("%d.%m. %H:%M").to_string())
        .unwrap_or_default()
}

pub fn fmt_frame(frame: i64, info: &MediaInfo, mode: TimeDisplay) -> String {
    match mode {
        // Tímakóði: rammar = rammi + upphafstímakóði, deilt með round(fps);
        // klukkustundir fara hring á 24; neikvætt fær „-“ fremst.
        TimeDisplay::Timecode => {
            let fps = info.fps_int();
            let total = frame + info.tc_start;
            let neg = total < 0;
            let t = total.abs();
            let ff = t % fps;
            let ss = (t / fps) % 60;
            let mm = (t / (fps * 60)) % 60;
            let hh = (t / (fps * 3600)) % 24;
            format!("{}{:02}:{:02}:{:02}:{:02}", if neg { "-" } else { "" }, hh, mm, ss, ff)
        }
        // Rammanúmer byrja á 1 utan tímakóðahams.
        TimeDisplay::Frames => format!("{}", frame + 1),
        // „%08.3f“ sekúndur.
        TimeDisplay::Seconds => format!("{:08.3}", frame as f64 / info.fps),
    }
}

pub fn status_text(s: &ReviewState) -> String {
    match s {
        ReviewState::Approved(by, at) => crate::tf!("Samþykkt af {by} · {}", "Approved by {by} · {}", fmt_date(*at)),
        other => other.label(),
    }
}

pub fn next_time_display(t: TimeDisplay) -> TimeDisplay {
    match t {
        TimeDisplay::Timecode => TimeDisplay::Frames,
        TimeDisplay::Frames => TimeDisplay::Seconds,
        TimeDisplay::Seconds => TimeDisplay::Timecode,
    }
}

/// `Add(s)`: s var bætt við. `Remove(v)`: v var fjarlægt.
pub enum UndoOp {
    Add(Stroke),
    Remove(Vec<Stroke>),
}

pub struct Player {
    pub info: MediaInfo,
    pub decoder: Decoder,
    pub texture: Option<egui::TextureHandle>,
    pub shown: i64,
    pub frame: i64,
    pub playing: bool,
    pub forward: bool,
    pub clock_start: Instant,
    pub clock_frame: i64,
    pub review: Review,
    pub marked: BTreeSet<i64>,
    pub notes: Vec<Note>,
    /// Hvenær ég skoðaði myndbandið síðast áður en það var opnað núna („NÝTT“).
    pub seen_before: i64,
    /// Hljóðrásir og textar myndbandsins (lesið í bakgrunni þegar það er opnað).
    pub tracks: Option<crate::tracks::Tracks>,
    /// Valin hljóðrás (tungumál); None = sjálfgefin rás skráarinnar.
    pub audio_track: Option<usize>,
    /// Valinn texti (sæti í `tracks.subs`) og línurnar hans.
    pub sub: Option<usize>,
    pub cues: std::sync::Arc<Vec<crate::tracks::Cue>>,
}

impl Player {
    pub fn last(&self) -> i64 {
        (self.info.frames - 1).min(self.decoder.limit()).max(0)
    }
    pub fn range(&self) -> (i64, i64) {
        let last = self.last();
        // Inn/út-punktar voru fjarlægðir að ósk notanda: alltaf allt myndbandið.
        (0, last)
    }
    pub fn rebuild(&mut self) {
        self.marked = self.review.marked_frames();
        self.notes = self.review.all_notes();
    }
}

/// Flipar í miðjunni: rýna, klippa eða flipi viðbótar (hver þeirra er í `plugin_tab`).
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum MainTab {
    Review,
    Edit,
    Plugin,
}

#[derive(PartialEq, Eq, Clone, Copy)]
pub enum NoteFilter {
    All,
    Open,
    ForMe,
    Done,
}

pub struct RynirApp {
    pub settings: Settings,
    pub saved_settings: String,
    pub settings_check: Instant,
    pub tools: Option<Tools>,

    pub library: Vec<LibItem>,
    pub lib_rx: Option<Receiver<crate::library::Scan>>,
    pub lib_view: LibView,
    pub known_users: Vec<String>,
    pub toasts: Vec<Toast>,
    /// Litli forskoðunarglugginn (tvísmellt á myndband í safninu í klippiflipanum).
    pub preview: Option<crate::preview::Preview>,
    /// Skráin sem er valin í safninu meðan klippiflipinn er opinn (einn smellur).
    pub edit_pick: Option<PathBuf>,
    pub note_to: Vec<String>,
    pub approve_confirm: bool,
    pub last_scan: Instant,
    pub lib_filter: String,
    pub lib_only_open: bool,
    pub folder_input: String,

    /// Mappan sem er opin í safninu (eins og í Explorer/Finder).
    pub lib_dir: Option<PathBuf>,
    /// Myndbönd og myndir í opnu möppunni, í sömu röð og safnið sýnir þau (fyrir ⏮ / ⏭ í spilaranum).
    pub play_order: Vec<PathBuf>,
    /// Viðbætur (plugins): uppsettar, í boði á sameiginlega svæðinu og í gangi.
    pub plugins: crate::plugins::Host,
    /// Flipi hvaða viðbótar er opinn (þegar `main_tab` er `Plugin`).
    pub plugin_tab: Option<String>,
    /// Fletta safninu að þessari skrá (einu sinni), t.d. þegar spilarinn fór á næsta myndband.
    pub lib_scroll_to: Option<PathBuf>,
    pub lib_back: Vec<PathBuf>,
    pub lib_fwd: Vec<PathBuf>,
    /// Texti í slóðareitnum.
    pub address: String,
    pub address_error: Option<String>,
    pub focus_address: bool,
    /// Innihald opnu möppunnar (möppur og myndbönd).
    pub listing: Option<crate::library::Listing>,
    pub list_rx: Option<Receiver<crate::library::Listing>>,
    pub last_list: Instant,

    /// Möpputréð: undirmöppur hverrar möppu (None = verið að lesa) og opnar greinar.
    /// Þjöppun: röð, verk í gangi og glugginn „Þjappa myndbandi“.
    pub compress: crate::compress_ui::CompressState,
    pub tree_children: HashMap<PathBuf, Option<Vec<crate::library::FolderEntry>>>,
    pub tree_open: std::collections::HashSet<PathBuf>,
    pub tree_tx: Sender<(PathBuf, Vec<crate::library::FolderEntry>)>,
    pub tree_rx: Receiver<(PathBuf, Vec<crate::library::FolderEntry>)>,

    pub thumbs: HashMap<PathBuf, Option<egui::TextureHandle>>,
    pub thumb_tx: Sender<(Tools, PathBuf)>,
    pub thumb_rx: Receiver<(PathBuf, Option<FrameImg>)>,

    pub player: Option<Player>,
    pub open_error: Option<String>,
    pub audio: Option<AudioOut>,
    pub audio_tried: bool,

    pub tool: Option<Tool>,
    pub drawing: Option<Stroke>,
    pub laser: Vec<([f32; 2], Instant)>,
    pub pending_text: Option<([f32; 2], String)>,
    pub undo: Vec<UndoOp>,
    pub redo: Vec<UndoOp>,

    pub note_draft: String,
    pub note_on_frame: bool,
    pub reply_to: Option<String>,
    pub note_filter: NoteFilter,

    pub zoom: f32,
    pub pan: Vec2,
    pub fullscreen: bool,
    pub show_settings: bool,
    pub show_help: bool,
    pub scrubbing: bool,

    pub export_rx: Option<Receiver<Result<(usize, PathBuf), String>>>,
    pub status: Option<(String, Instant)>,
    pub last_refresh: Instant,

    pub screenshot: Option<PathBuf>,
    pub frame_count: u64,
    pub screenshot_sent: bool,
    /// Skrá sem notandinn byrjaði að draga út úr safninu (send til stýrikerfisins í update).
    /// Skrár sem á að draga út úr glugganum (allar valdar ef gripið var í eina þeirra).
    pub pending_drag: Option<Vec<PathBuf>>,
    pub main_tab: MainTab,
    pub edit: crate::edit::EditState,
    /// Klippiforritið í klippiflipanum (búið til þegar flipinn er fyrst opnaður).
    pub editor: Option<Box<crate::cutline::Editor>>,
    /// Ping til mín (úr pósthólfinu á sameiginlega drifinu), elst fyrst.
    pub pings: Vec<crate::ping::Ping>,
    pub ping_poller: Option<crate::ping::Poller>,
    /// Ping úr pósthólfinu á sameiginlega drifinu.
    pub inbox_pings: Vec<crate::ping::Ping>,
    /// Ping sem bárust beint á staðarnetinu (líka geymd á tölvunni).
    pub lan_pings: Vec<crate::ping::Ping>,
    /// Ping sem búið er að láta vita af í þessari keyrslu.
    pub pings_seen: std::collections::HashSet<String>,
    /// Tókst að skrifa síðustu ping líka í pósthólfin?
    pub ping_inbox_ok: bool,
    /// Ping sem hafa ekki náð til viðtakanda enn; send aftur þegar hann opnar ReelNotes.
    pub outbox: Vec<crate::ping::Ping>,
    /// Ping úr úthólfinu sem eru í sendingu núna.
    pub outbox_inflight: std::collections::HashSet<String>,
    pub last_outbox_try: Instant,
    /// ReelNotes á staðarnetinu (finna aðra og pinga beint).
    pub lan: Option<crate::lan::Lan>,
    /// Hvar myndbönd pinga fundust á þessari tölvu (ping-auðkenni → slóð).
    pub ping_paths: HashMap<String, Option<PathBuf>>,
    /// Myndband sem „Fara í möppu“ í bjöllunni merkir í safninu.
    pub lib_select: Option<PathBuf>,
    /// Hljóðrásir / textar myndbandsins sem er verið að lesa.
    pub tracks_rx: Option<Receiver<(PathBuf, crate::tracks::Tracks)>>,
    pub cues_rx: Option<Receiver<(PathBuf, usize, Result<Vec<crate::tracks::Cue>, String>)>>,
    /// Síðast valið tungumál hljóðs og texta (notað aftur í næsta myndbandi).
    pub pref_audio_lang: Option<String>,
    pub pref_sub_lang: Option<String>,
    pub sub_error: Option<String>,
    pub lib_select_scroll: bool,
    /// Myndband sem bíður staðfestingar á eyðingu („Eyða…“ í safninu).
    pub delete_confirm: Option<PathBuf>,
    /// Margar skrár valdar í safninu (Shift = allar á milli, Ctrl = bæta við / taka af).
    pub lib_multi: Vec<PathBuf>,
    /// Önnur skrá (ekki myndband/mynd) sem var smellt á í safninu („Allar skrár“).
    pub lib_file_pick: Option<PathBuf>,
    /// Hvar safnið er á skjánum (Ctrl+C/V þar á við skrár, ekki klippur í klippiflipanum).
    pub lib_rect: Option<egui::Rect>,
    /// Skrár úr Explorer/Finder sem verið er að líma inn í möppu (fjöldi afritaðra skráa).
    pub paste_rx: Option<Receiver<Result<usize, String>>>,
    /// Zip-skrá búin til eða afpökkuð í bakgrunni: skilaboð þegar því lýkur.
    pub file_job_rx: Option<Receiver<Result<String, String>>>,
    /// Skráin sem Shift-val miðast við.
    pub lib_anchor: Option<PathBuf>,
    /// Röð skránna í listanum (síðasta teikning), fyrir Shift-val.
    pub lib_order: Vec<PathBuf>,
    pub lib_order_prev: Vec<PathBuf>,
    /// Eyða mörgum skrám: beðið eftir staðfestingu.
    pub delete_many: Option<Vec<PathBuf>>,
    /// Myndbönd sem verið er að færa í bakgrunni (frá, til, niðurstaða, var opið).
    pub move_rx: Vec<Receiver<(PathBuf, PathBuf, Result<(), String>, bool)>>,
    /// „Ný mappa…“: mappan sem nýja mappan fer í, nafnið sem verið er að skrifa og villa.
    pub new_folder_in: Option<PathBuf>,
    pub new_folder_name: String,
    pub new_folder_error: Option<String>,
    /// Prófun (RYNIR_TEST_CLICKS með „ms“): hvar hver smellur er staddur.
    pub test_click_steps: HashMap<usize, u8>,
    pub test_ping_sent: bool,
    pub test_ping_reported: bool,
    /// Nýjasta pingið sem búið er að láta vita af í þessari keyrslu.
    pub pings_notified: i64,
    pub show_pings: bool,
    pub updater: crate::updater::Updater,
    /// Uppfærsla sem á að setja upp þegar ReelNotes lokast.
    pub update_install: Option<PathBuf>,
    /// Sett þegar stýrikerfið lýkur drættinum, svo egui fái að vita að músinni var sleppt.
    pub drag_done: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Skrár sem klippiflipinn getur sett á tímalínuna (myndbönd, myndir og hljóð).
pub fn is_editor_media(p: &Path) -> bool {
    use crate::cutline::media::{ext_of, AUDIO_EXT, IMAGE_EXT, VIDEO_EXT};
    let e = ext_of(p);
    VIDEO_EXT.contains(&e.as_str()) || IMAGE_EXT.contains(&e.as_str()) || AUDIO_EXT.contains(&e.as_str()) || crate::media::is_video(p)
}

/// Stytt útgáfa af texta á einni línu.
pub fn short(s: &str, n: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n {
        format!("{}…", one.chars().take(n).collect::<String>())
    } else {
        one
    }
}

/// Klippiverkefni vistað úr klippiflipanum.
pub fn is_edit_project(p: &Path) -> bool {
    let e = crate::cutline::media::ext_of(p);
    e == crate::cutline::app::PROJECT_EXT || e == "cutline" || e == crate::ziputil::BUNDLE_EXT
}

impl RynirApp {
    pub fn new(cc: &eframe::CreationContext<'_>, args: Args) -> Self {
        let ctx = cc.egui_ctx.clone();
        crate::ui::style(&ctx);
        let mut settings = Settings::load();
        let saved = settings.to_json();
        if let Some(f) = &args.folder {
            settings.shared_folder = f.clone();
        }
        if let Some(u) = &args.user {
            settings.user_name = u.clone();
        }
        if let Some(l) = args.lang {
            settings.language = l;
        }
        // Prófun: RYNIR_TEST_LIBVIEW="details,all" (eða "list,media") velur útlit safnsins.
        if let Ok(v) = std::env::var("RYNIR_TEST_LIBVIEW") {
            settings.lib_details = v.contains("details");
            settings.lib_all_files = v.contains("all");
        }
        // Prófun: RYNIR_TEST_FFMPEG_DIR=<mappa> notar ffmpeg úr þessari möppu.
        let ff_dir = std::env::var("RYNIR_TEST_FFMPEG_DIR").ok().filter(|d| !d.is_empty()).unwrap_or_else(|| settings.ffmpeg_dir.clone());
        let tools = Tools::find(&ff_dir);
        // Skjákortið (GPU): kveikt eins og síðast; prófað í bakgrunni hvaða kort virkar.
        // (prófun: RYNIR_TEST_GPU=1 kveikir á því)
        if std::env::var_os("RYNIR_TEST_GPU").is_some() {
            settings.gpu = true;
        }
        crate::hw::set_enabled(settings.gpu);
        if let (true, Some(t)) = (settings.gpu, tools.as_ref()) {
            crate::hw::detect_in_background(t.ffmpeg.clone());
        }

        let (thumb_tx, req_rx) = channel::<(Tools, PathBuf)>();
        let (res_tx, thumb_rx) = channel::<(PathBuf, Option<FrameImg>)>();
        let tctx = ctx.clone();
        std::thread::Builder::new()
            .name("rynir-thumbs".into())
            .spawn(move || {
                for (tools, p) in req_rx {
                    let r = thumbnail(&tools, &p);
                    if res_tx.send((p, r)).is_err() {
                        break;
                    }
                    tctx.request_repaint();
                }
            })
            .ok();

        crate::i18n::set(settings.language);
        let start_dir = [settings.last_folder.trim(), settings.shared_folder.trim()]
            .into_iter()
            .find(|d| !d.is_empty() && (args.folder.is_none() || *d == settings.shared_folder.trim()) && Path::new(d).is_dir())
            .map(PathBuf::from)
            .or_else(|| {
                let s = settings.shared_folder.trim();
                (!s.is_empty()).then(|| PathBuf::from(s))
            });
        let (tree_tx, tree_rx) = channel();
        let mut app = RynirApp {
            compress: Default::default(),
            tree_children: HashMap::new(),
            tree_open: Default::default(),
            tree_tx,
            tree_rx,
            lib_dir: start_dir.clone(),
            play_order: Vec::new(),
            plugins: crate::plugins::Host::default(),
            plugin_tab: None,
            lib_scroll_to: None,
            lib_back: Vec::new(),
            lib_fwd: Vec::new(),
            address: start_dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default(),
            address_error: None,
            focus_address: false,
            listing: None,
            list_rx: None,
            last_list: Instant::now(),
            folder_input: settings.shared_folder.clone(),
            settings,
            saved_settings: saved,
            settings_check: Instant::now(),
            tools,
            library: Vec::new(),
            lib_rx: None,
            lib_view: LibView::All,
            known_users: Vec::new(),
            toasts: Vec::new(),
            preview: None,
            edit_pick: None,
            note_to: Vec::new(),
            approve_confirm: false,
            last_scan: Instant::now(),
            lib_filter: String::new(),
            lib_only_open: false,
            thumbs: HashMap::new(),
            thumb_tx,
            thumb_rx,
            player: None,
            open_error: None,
            audio: None,
            audio_tried: false,
            tool: None,
            drawing: None,
            laser: Vec::new(),
            pending_text: None,
            undo: Vec::new(),
            redo: Vec::new(),
            note_draft: String::new(),
            note_on_frame: true,
            reply_to: None,
            note_filter: NoteFilter::All,
            zoom: 1.0,
            pan: Vec2::ZERO,
            fullscreen: false,
            show_settings: false,
            show_help: false,
            scrubbing: false,
            export_rx: None,
            status: None,
            last_refresh: Instant::now(),
            screenshot: args.screenshot,
            frame_count: 0,
            screenshot_sent: false,
            pending_drag: None,
            main_tab: MainTab::Review,
            edit: Default::default(),
            editor: None,
            pings: Vec::new(),
            ping_poller: None,
            inbox_pings: Vec::new(),
            lan_pings: Vec::new(),
            pings_seen: Default::default(),
            ping_inbox_ok: false,
            outbox: Vec::new(),
            outbox_inflight: Default::default(),
            last_outbox_try: Instant::now(),
            lan: None,
            ping_paths: HashMap::new(),
            lib_select: None,
            tracks_rx: None,
            cues_rx: None,
            pref_audio_lang: None,
            // (prófun: RYNIR_TEST_SUB=is velur íslenskan texta ef hann er til)
            pref_sub_lang: std::env::var("RYNIR_TEST_SUB").ok(),
            sub_error: None,
            lib_select_scroll: false,
            delete_confirm: None,
            lib_multi: Vec::new(),
            lib_file_pick: None,
            lib_rect: None,
            paste_rx: None,
            file_job_rx: None,
            lib_anchor: None,
            lib_order: Vec::new(),
            lib_order_prev: Vec::new(),
            delete_many: None,
            move_rx: Vec::new(),
            new_folder_in: None,
            new_folder_name: String::new(),
            new_folder_error: None,
            test_click_steps: HashMap::new(),
            test_ping_sent: false,
            test_ping_reported: false,
            pings_notified: 0,
            show_pings: false,
            updater: Default::default(),
            update_install: None,
            drag_done: Default::default(),
        };
        // Athuga hljóðlaust hvort ný útgáfa sé komin (ekki í sjálfvirkum prófunum).
        if app.screenshot.is_none() {
            crate::updater::cleanup_after_update();
            if app.settings.auto_update_check {
                app.updater.check(true);
                // og nýjar útgáfur viðbóta (þeirra sem segja hvar þær eru gefnar út)
                app.plugins.check_web(&ctx, false);
            }
        } else if std::env::var_os("RYNIR_TEST_UPDATES").is_some() {
            app.updater.open = true;
            app.updater.check(false);
        }
        if app.screenshot.is_none() || std::env::var_os("RYNIR_TEST_PINGS").is_some() {
            app.ping_poller = Some(crate::ping::start_poller(ctx.clone(), app.settings.refresh_seconds.max(2.0)));
        }
        // Staðarnetið: finna aðra sem eru með ReelNotes opið og taka við pingum beint.
        // (Ekki í sjálfvirkum skjámyndaprófum, nema RYNIR_TEST_LAN sé gefið.)
        if app.screenshot.is_none() || std::env::var_os("RYNIR_TEST_LAN").is_some() {
            let port = std::env::var("RYNIR_LAN_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(crate::lan::PORT);
            let waker = ctx.clone();
            match crate::lan::Lan::start_with_waker(&app.settings.user_name, port, crate::lan::PORT, std::sync::Arc::new(move || waker.request_repaint())) {
                Ok(l) => app.lan = Some(l),
                Err(e) => eprintln!("ReelNotes: staðarnetið er ekki tiltækt ({e})"),
            }
            app.lan_pings = crate::ping::load_received();
            if app.screenshot.is_none() {
                app.outbox = crate::ping::load_outbox();
            }
            // gömul ping sem eru þegar lesin eiga ekki að birtast sem ný
            let read = app.settings.pings_read;
            app.pings_seen = app.lan_pings.iter().filter(|p| p.created <= read).map(|p| p.id.clone()).collect();
            app.pings = app.lan_pings.clone();
        }
        if let Some(b) = args.browse.clone() {
            app.navigate(&ctx, b, false);
        }
        app.start_list(&ctx);
        app.start_scan(&ctx);
        if let Some(pf) = &args.project {
            // Klippiverkefni vistað úr klippiflipanum (Valmynd → Vista verkefni).
            let p = std::fs::read_to_string(pf).ok().and_then(|s| serde_json::from_str::<crate::cutline::model::Project>(&s).ok());
            if let Some(p) = p {
                let ed = app.editor_mut();
                ed.project = p;
                ed.project_path = Some(pf.clone());
                for m in ed.project.media.clone() {
                    ed.ensure_extras(&m);
                }
                app.main_tab = MainTab::Edit;
            }
        } else if !args.edit.is_empty() {
            let files = args.edit.clone();
            let ed = app.editor_mut();
            ed.project = crate::cutline::model::Project::new("Untitled project");
            ed.autosave_path = None; // prófun: ekki skrifa yfir vistaða klippingu notandans
            ed.import_and_place(files);
            app.main_tab = MainTab::Edit;
        }
        if let Some(s) = args.at {
            app.editor_mut().playhead = s.max(0.0);
        }
        // Hægrismellsvalmynd Explorer á .mp4/.mov („Opna með ReelNotes“, „Þjappa fyrir Púls Media“).
        if app.screenshot.is_none() {
            let lang = app.settings.language;
            std::thread::spawn(move || {
                if let Err(e) = crate::shell_menu::register(lang) {
                    eprintln!("ReelNotes: could not add the Explorer menu: {e}");
                }
            });
        }
        // „Þjappa fyrir Púls Media“ úr Explorer: opna möppu myndbandsins og byrja að þjappa.
        if let Some(p) = args.compress_puls.clone() {
            let p = std::path::absolute(&p).unwrap_or(p);
            if let Some(dir) = p.parent() {
                app.navigate(&ctx, dir.to_path_buf(), true);
            }
            app.compress_for_puls(&p);
        }
        if let Some(p) = args.open.as_ref().filter(|p| is_edit_project(p)).cloned() {
            app.main_tab = MainTab::Edit;
            app.editor_mut().open_project_at(Some(p));
        } else if let Some(p) = args.open {
            app.open_media(&p);
            if let (Some(f), Some(pl)) = (args.frame, app.player.as_mut()) {
                pl.frame = f.clamp(0, pl.last());
            }
            if args.play {
                app.set_playing(true);
            }
            if args.show_compress {
                app.open_compress_dialog(&p, &ctx);
            }
        }
        // `--show-plugins`: glugginn Viðbætur opinn, með því sem er í boði á sameiginlega svæðinu
        if args.show_plugins {
            app.plugins.open = true;
            if let Some(root) = app.shared_root() {
                app.plugins.shared = crate::plugins::scan_shared(&root, &app.settings.user_name);
            }
        }
        // `--plugin-tab <id>`: opnar flipa viðbótarinnar strax
        if let Some(id) = args.plugin_tab.as_deref() {
            if app.plugins.get(id).is_some() {
                app.plugin_show(&ctx, id);
            }
        }
        app
    }

    pub fn shared_root(&self) -> Option<PathBuf> {
        let s = self.settings.shared_folder.trim();
        if s.is_empty() {
            None
        } else {
            Some(PathBuf::from(s))
        }
    }

    /// Mappan sem safnið sýnir núna.
    pub fn browse_root(&self) -> Option<PathBuf> {
        self.lib_dir.clone().or_else(|| self.shared_root())
    }

    /// Les innihald opnu möppunnar (fljótlegt, ekki undirmöppur).
    pub fn start_list(&mut self, ctx: &egui::Context) {
        let Some(dir) = self.browse_root() else { return };
        if self.list_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let c = ctx.clone();
        let me = self.settings.user_name.clone();
        let key_root = self.shared_root();
        std::thread::spawn(move || {
            let l = crate::library::list_dir(dir, key_root, me);
            let _ = tx.send(l);
            c.request_repaint();
        });
        self.list_rx = Some(rx);
        self.last_list = Instant::now();
    }

    /// Opnar möppu í safninu. `remember` setur fyrri möppu í „til baka“-söguna.
    pub fn navigate(&mut self, ctx: &egui::Context, dir: PathBuf, remember: bool) {
        if self.lib_dir.as_ref() == Some(&dir) {
            self.address = if crate::drives::is_computer(&dir) { crate::drives::computer_label().to_string() } else { dir.display().to_string() };
            return;
        }
        if remember {
            if let Some(cur) = self.lib_dir.clone() {
                self.lib_back.push(cur);
                if self.lib_back.len() > 100 {
                    self.lib_back.remove(0);
                }
            }
            self.lib_fwd.clear();
        }
        let computer = crate::drives::is_computer(&dir);
        self.address = if computer { crate::drives::computer_label().to_string() } else { dir.display().to_string() };
        self.address_error = None;
        if !computer {
            self.settings.last_folder = dir.display().to_string();
        }
        if self.settings.shared_folder.trim().is_empty() && !computer {
            self.settings.shared_folder = dir.display().to_string();
            self.folder_input = self.settings.shared_folder.clone();
            self.settings.first_run_done = true;
        }
        self.lib_dir = Some(dir);
        self.listing = None;
        self.list_rx = None;
        self.library.clear();
        self.lib_rx = None;
        self.start_list(ctx);
        self.start_scan(ctx);
    }

    pub fn go_back(&mut self, ctx: &egui::Context) {
        if let Some(d) = self.lib_back.pop() {
            if let Some(cur) = self.lib_dir.clone() {
                self.lib_fwd.push(cur);
            }
            self.navigate(ctx, d, false);
        }
    }

    pub fn go_forward(&mut self, ctx: &egui::Context) {
        if let Some(d) = self.lib_fwd.pop() {
            if let Some(cur) = self.lib_dir.clone() {
                self.lib_back.push(cur);
            }
            self.navigate(ctx, d, false);
        }
    }

    /// Upp um möppu. Frá rót drifs er farið í „Þessa tölvu“ (öll drifin), eins og í Explorer.
    pub fn go_up(&mut self, ctx: &egui::Context) {
        let Some(cur) = self.lib_dir.clone().or_else(|| self.shared_root()) else { return };
        if crate::drives::is_computer(&cur) {
            return;
        }
        if crate::drives::is_drive_root(&cur) {
            self.navigate(ctx, crate::drives::computer(), true);
            return;
        }
        if let Some(parent) = cur.parent().map(Path::to_path_buf).filter(|p| !p.as_os_str().is_empty()) {
            self.navigate(ctx, parent, true);
        }
    }

    /// Er hægt að fara upp úr opnu möppunni?
    pub fn can_go_up(&self) -> bool {
        self.browse_root().map(|d| !crate::drives::is_computer(&d)).unwrap_or(false)
    }

    /// Fer á slóð sem var skrifuð eða límd inn. Ef hún vísar á myndband er
    /// mappan þess opnuð og myndbandið líka.
    pub fn go_to_input(&mut self, ctx: &egui::Context, text: &str) {
        // „Þessi tölva“ / „This PC“ í slóðareitnum: öll drifin
        let tl = text.trim().to_lowercase();
        if tl == crate::drives::computer_label().to_lowercase() || tl == "this pc" || tl == "þessi tölva" || tl == "computer" {
            self.navigate(ctx, crate::drives::computer(), true);
            return;
        }
        let home = self.shared_root();
        match crate::library::resolve_path(text, home.as_deref()) {
            Some(p) if p.is_dir() => self.navigate(ctx, p, true),
            Some(p) if crate::media::is_reviewable(&p) => {
                if let Some(parent) = p.parent() {
                    self.navigate(ctx, parent.to_path_buf(), true);
                }
                self.open_media(&p);
            }
            Some(p) => {
                if let Some(parent) = p.parent() {
                    self.navigate(ctx, parent.to_path_buf(), true);
                }
                self.address_error = Some(crate::i18n::t(
                    "Þetta er ekki myndbandsskrá – mappan hennar var opnuð.",
                    "That isn't a video file – its folder was opened instead.",
                ).to_string());
            }
            None => {
                let cleaned = crate::library::clean_pasted(text);
                if !cleaned.is_empty() {
                    self.address_error = Some(crate::tf!(
                        "Fann ekki „{cleaned}“. Er netdrifið tengt?",
                        "Couldn't find “{cleaned}”. Is the network drive connected?"
                    ));
                }
            }
        }
    }

    /// Biður um undirmöppur möppu fyrir möpputréð (lesið í bakgrunni, netdrif geta verið hæg).
    pub fn tree_request(&mut self, ctx: &egui::Context, dir: &Path, force: bool) {
        if !force && self.tree_children.contains_key(dir) {
            return;
        }
        if !self.tree_children.contains_key(dir) {
            self.tree_children.insert(dir.to_path_buf(), None);
        }
        let tx = self.tree_tx.clone();
        let c = ctx.clone();
        let d = dir.to_path_buf();
        std::thread::spawn(move || {
            let subs = crate::library::list_subfolders(&d);
            let _ = tx.send((d, subs));
            c.request_repaint();
        });
    }

    /// Myndböndin sem eru sýnd í safninu núna, í sömu röð (fyrir PgUp/PgDn).
    pub fn visible_videos(&self) -> Vec<LibItem> {
        if self.lib_searching() {
            self.filtered_library()
        } else {
            self.listing.as_ref().map(|l| l.videos.clone()).unwrap_or_default()
        }
    }

    /// Leit eða sía er virk: þá eru sýnd myndbönd úr öllum undirmöppum.
    pub fn lib_searching(&self) -> bool {
        !self.lib_filter.trim().is_empty() || self.lib_view != LibView::All
    }

    pub fn start_scan(&mut self, ctx: &egui::Context) {
        let Some(root) = self.browse_root() else { return };
        if self.lib_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        let c = ctx.clone();
        let me = self.settings.user_name.clone();
        let key_root = self.shared_root();
        std::thread::spawn(move || {
            let scan = crate::library::scan_library(root, key_root, me);
            let _ = tx.send(scan);
            c.request_repaint();
        });
        self.lib_rx = Some(rx);
        self.last_scan = Instant::now();
    }

    /// Tekur við nýrri skönnun safnsins og lætur vita af því sem er nýtt fyrir mig.
    pub fn apply_scan(&mut self, ctx: &egui::Context, scan: crate::library::Scan) {
        if Some(&scan.root) != self.browse_root().as_ref() {
            return; // gömul skönnun úr möppu sem búið er að fara úr
        }
        let first = self.library.is_empty();
        let current = self.player.as_ref().map(|p| p.info.path.clone());
        let mut toasts = Vec::new();
        if !first {
            for item in &scan.items {
                if Some(&item.path) == current.as_ref() {
                    continue; // opna myndbandið fær tilkynningar beint
                }
                let Some(old) = self.library.iter().find(|o| o.path == item.path) else { continue };
                if item.summary.for_me > old.summary.for_me {
                    toasts.push((crate::tf!("Ný athugasemd til þín: {}", "New note for you: {}", item.name), true, item.path.clone()));
                } else if matches!(item.summary.state, ReviewState::Approved(..))
                    && !matches!(old.summary.state, ReviewState::Approved(..))
                {
                    if let ReviewState::Approved(by, _) = &item.summary.state {
                        toasts.push((crate::tf!("{by} samþykkti {}", "{by} approved {}", item.name), true, item.path.clone()));
                    }
                } else if item.summary.last_other > old.summary.last_other {
                    toasts.push((crate::tf!("Ný virkni á {}", "New activity on {}", item.name), false, item.path.clone()));
                }
            }
        }
        let mut users = scan.users;
        if !users.iter().any(|u| crate::review::same_user(u, &self.settings.user_name)) {
            users.push(self.settings.user_name.clone());
        }
        self.known_users = users;
        self.library = scan.items;
        let attention = toasts.iter().any(|t| t.1);
        for (text, important, path) in toasts {
            self.toast(text, important, Some((path, None)));
        }
        if attention {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
    }

    pub fn toast(&mut self, text: String, important: bool, target: Option<(PathBuf, Option<i64>)>) {
        self.toasts.push(Toast { text, at: Instant::now(), important, target });
        if self.toasts.len() > 5 {
            self.toasts.remove(0);
        }
    }

    /// Uppfærir stöðu opna myndbandsins í safnlistanum strax eftir breytingu.
    pub fn refresh_current_item(&mut self) {
        let Some(p) = &self.player else { return };
        let path = p.info.path.clone();
        let summary = p.review.summary(&self.settings.user_name);
        if let Some(item) = self.library.iter_mut().find(|i| i.path == path) {
            item.summary = summary.clone();
        }
        if let Some(item) = self.listing.as_mut().and_then(|l| l.videos.iter_mut().find(|i| i.path == path)) {
            item.summary = summary;
        }
        self.mark_seen();
    }

    /// Man hvenær ég skoðaði opna myndbandið síðast („Nýtt“-merkið hverfur).
    pub fn mark_seen(&mut self) {
        let Some(p) = &self.player else { return };
        let key = crate::library::key_for(&p.info.path, self.shared_root().as_deref());
        self.settings.last_seen.insert(key, now_secs());
    }

    pub fn is_new(&self, item: &LibItem) -> bool {
        let seen = self.settings.last_seen.get(&item.key).copied().unwrap_or(0);
        item.summary.last_other > seen
    }

    pub fn set_approved(&mut self, approved: bool) {
        self.approve_confirm = false;
        let Some(p) = &mut self.player else { return };
        p.review.set_approved(approved);
        p.rebuild();
        let name = p.info.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.refresh_current_item();
        if approved {
            self.toast(crate::tf!("{name} er samþykkt ✔", "{name} is approved ✔"), false, None);
        }
    }

    pub fn say(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    pub fn volume(&self) -> f32 {
        if self.settings.muted {
            0.0
        } else {
            self.settings.volume
        }
    }

    // ---------------------------------------------------------------- spilun

    pub fn open_media(&mut self, path: &Path) {
        self.stop_audio();
        self.open_error = None;
        self.lib_select = None;
        let Some(tools) = self.tools.clone() else {
            self.open_error = Some(crate::i18n::t("ffmpeg fannst ekki, svo ekki er hægt að opna myndbönd.", "ffmpeg wasn't found, so videos can't be opened.").into());
            return;
        };
        match probe(&tools, path) {
            Ok(info) => {
                let review = Review::open(path, self.shared_root().as_deref(), &self.settings.user_name);
                let decoder = Decoder::new(tools, info.clone());
                let mut p = Player {
                    info,
                    decoder,
                    texture: None,
                    shown: -1,
                    frame: 0,
                    playing: false,
                    forward: true,
                    clock_start: Instant::now(),
                    clock_frame: 0,
                    review,
                    marked: BTreeSet::new(),
                    notes: Vec::new(),
                    tracks: None,
                    audio_track: None,
                    sub: None,
                    cues: std::sync::Arc::new(Vec::new()),
                    seen_before: {
                        let key = crate::library::key_for(path, self.shared_root().as_deref());
                        self.settings.last_seen.get(&key).copied().unwrap_or(0)
                    },
                };
                p.rebuild();
                self.player = Some(p);
                self.load_tracks(path);
                self.mark_seen();
                self.approve_confirm = false;
                self.note_to.clear();
                self.undo.clear();
                self.redo.clear();
                self.drawing = None;
                self.pending_text = None;
                self.reply_to = None;
                self.zoom = 1.0;
                self.pan = Vec2::ZERO;
            }
            Err(e) => {
                self.player = None;
                self.open_error = Some(format!("{}\n{}", path.display(), e));
            }
        }
    }

    /// Les hljóðrásir og texta myndbandsins í bakgrunni.
    fn load_tracks(&mut self, path: &Path) {
        let Some(tools) = self.tools.clone() else { return };
        let (tx, rx) = channel();
        let p = path.to_path_buf();
        std::thread::spawn(move || {
            let t = crate::tracks::probe_tracks(&tools, &p);
            let _ = tx.send((p, t));
        });
        self.tracks_rx = Some(rx);
    }

    /// Velur texta (eða engan) og les línurnar hans í bakgrunni.
    pub fn choose_sub(&mut self, idx: Option<usize>) {
        let Some(tools) = self.tools.clone() else { return };
        let Some(p) = &mut self.player else { return };
        p.sub = idx;
        p.cues = std::sync::Arc::new(Vec::new());
        self.sub_error = None;
        let Some(i) = idx else {
            self.pref_sub_lang = None;
            return;
        };
        let Some(sub) = p.tracks.as_ref().and_then(|t| t.subs.get(i)).cloned() else { return };
        self.pref_sub_lang = Some(sub.lang.clone());
        let (tx, rx) = channel();
        let video = p.info.path.clone();
        std::thread::spawn(move || {
            let r = crate::tracks::load_cues(&tools, &video, &sub);
            let _ = tx.send((video, i, r));
        });
        self.cues_rx = Some(rx);
    }

    /// Velur hljóðrás (tungumál); hljóðið heldur áfram úr nýju rásinni.
    pub fn choose_audio(&mut self, n: usize) {
        let Some(p) = &mut self.player else { return };
        p.audio_track = Some(n);
        self.pref_audio_lang = p.tracks.as_ref().and_then(|t| t.audio.iter().find(|a| a.n == n)).map(|a| a.lang.clone());
        if p.playing {
            self.start_audio();
        }
    }

    /// Rásir og textar sem bárust úr bakgrunni; síðasta val á tungumáli er notað aftur.
    fn poll_tracks(&mut self) {
        if let Some(rx) = &self.tracks_rx {
            if let Ok((path, t)) = rx.try_recv() {
                self.tracks_rx = None;
                let pref_audio = self.pref_audio_lang.clone();
                let pref_sub = self.pref_sub_lang.clone();
                let mut want_sub = None;
                if let Some(p) = self.player.as_mut().filter(|p| p.info.path == path) {
                    if t.audio.len() > 1 {
                        let pick = pref_audio.as_ref().and_then(|l| t.audio.iter().find(|a| !l.is_empty() && &a.lang == l)).or_else(|| t.audio.iter().find(|a| a.default)).map(|a| a.n);
                        p.audio_track = pick;
                    }
                    if let Some(l) = pref_sub.filter(|l| !l.is_empty()) {
                        want_sub = t.subs.iter().position(|s| s.text && s.lang == l);
                    }
                    p.tracks = Some(t);
                }
                if want_sub.is_some() {
                    self.choose_sub(want_sub);
                }
            }
        }
        if let Some(rx) = &self.cues_rx {
            if let Ok((path, i, r)) = rx.try_recv() {
                self.cues_rx = None;
                if let Some(p) = self.player.as_mut().filter(|p| p.info.path == path && p.sub == Some(i)) {
                    match r {
                        Ok(c) => p.cues = std::sync::Arc::new(c),
                        Err(e) => {
                            p.sub = None;
                            self.sub_error = Some(e);
                        }
                    }
                }
            }
        }
    }

    pub fn set_tab(&mut self, tab: MainTab) {
        if self.main_tab == tab {
            return;
        }
        self.main_tab = tab;
        if tab != MainTab::Review {
            self.set_playing(false);
        }
        if tab != MainTab::Edit {
            if let Some(ed) = &mut self.editor {
                ed.pause();
            }
        }
    }

    /// Opnar flipa viðbótar (hleður henni inn í fyrsta sinn).
    pub fn open_plugin_tab(&mut self, id: &str) {
        self.plugin_tab = Some(id.to_string());
        self.set_tab(MainTab::Plugin);
    }

    /// Klippiforritið; búið til í fyrsta sinn sem þess er þörf.
    pub fn editor_mut(&mut self) -> &mut crate::cutline::Editor {
        if self.editor.is_none() {
            if let Some(t) = &self.tools {
                crate::cutline::media::set_tools(t.ffmpeg.clone(), t.ffprobe.clone());
            }
            // Í sjálfvirkri skjámyndatöku er vistuð klipping hvorki lesin né yfirskrifuð.
            let save = if self.screenshot.is_some() { None } else { Some(crate::settings::settings_path().with_file_name("klipping2.json")) };
            let data_dir = crate::settings::settings_path().parent().map(|p| p.to_path_buf()).unwrap_or_else(std::env::temp_dir);
            self.editor = Some(Box::new(crate::cutline::Editor::new(save, data_dir)));
        }
        self.editor.as_mut().unwrap()
    }

    /// Fjöldi búta á tímalínu klippiflipans.
    pub fn edit_clip_count(&self) -> usize {
        self.editor.as_ref().map(|e| e.clip_count()).unwrap_or(0)
    }

    /// Myndbönd, myndir eða hljóð sett aftast á tímalínu klippiflipans.
    pub fn add_to_editor(&mut self, files: Vec<PathBuf>) {
        let files: Vec<PathBuf> = files.into_iter().filter(|f| is_editor_media(f)).collect();
        if !files.is_empty() {
            self.editor_mut().import_and_place(files);
        }
    }

    pub fn stop_audio(&mut self) {
        if let Some(a) = &mut self.audio {
            a.stop();
        }
    }

    pub fn start_audio(&mut self) {
        let vol = self.volume();
        if self.screenshot.is_some() {
            return; // engin hljóð í sjálfvirkri skjámyndatöku
        }
        let Some(p) = &self.player else { return };
        if !p.playing || !p.forward || !p.info.has_audio {
            return;
        }
        let Some(tools) = self.tools.clone() else { return };
        let secs = p.frame as f64 / p.info.fps;
        let path = p.info.path.clone();
        let track = p.audio_track;
        if self.audio.is_none() && !self.audio_tried {
            self.audio_tried = true;
            self.audio = AudioOut::new();
        }
        if let Some(a) = &mut self.audio {
            a.start_track(&tools, &path, secs, vol, track);
        }
    }

    pub fn set_playing(&mut self, play: bool) {
        let Some(p) = &mut self.player else { return };
        if play {
            let (lo, hi) = p.range();
            if p.frame >= hi || p.frame < lo {
                p.frame = lo;
            }
            p.playing = true;
            p.forward = true;
            p.clock_start = Instant::now();
            p.clock_frame = p.frame;
            self.drawing = None;
            self.start_audio();
        } else {
            p.playing = false;
            p.forward = true;
            self.stop_audio();
        }
    }

    pub fn toggle_play(&mut self) {
        let playing = self.player.as_ref().map(|p| p.playing).unwrap_or(false);
        self.set_playing(!playing);
    }

    pub fn seek(&mut self, frame: i64) {
        let Some(p) = &mut self.player else { return };
        p.frame = frame.clamp(0, p.last());
        if p.playing {
            p.clock_start = Instant::now();
            p.clock_frame = p.frame;
            self.start_audio();
        }
    }

    pub fn step(&mut self, delta: i64) {
        self.set_playing(false);
        if let Some(p) = &self.player {
            let f = p.frame + delta;
            self.seek(f);
        }
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        let mode = self.settings.play_mode;
        let mut restart_audio = false;
        let mut stop_audio = false;
        if let Some(p) = &mut self.player {
            if p.playing && !self.scrubbing {
                let el = p.clock_start.elapsed().as_secs_f64() * p.info.fps;
                let f = if p.forward {
                    p.clock_frame as f64 + el
                } else {
                    p.clock_frame as f64 - el
                };
                let (lo, hi) = p.range();
                let mut fi = f.floor() as i64;
                if p.forward && fi > hi {
                    match mode {
                        PlayMode::Loop => {
                            fi = lo;
                            p.clock_start = Instant::now();
                            p.clock_frame = lo;
                            restart_audio = true;
                        }
                        PlayMode::PingPong => {
                            fi = hi;
                            p.forward = false;
                            p.clock_start = Instant::now();
                            p.clock_frame = hi;
                            stop_audio = true;
                        }
                        PlayMode::Once => {
                            fi = hi;
                            p.playing = false;
                            stop_audio = true;
                        }
                    }
                } else if !p.forward && fi < lo {
                    fi = lo;
                    p.forward = true;
                    if mode == PlayMode::PingPong {
                        p.clock_start = Instant::now();
                        p.clock_frame = lo;
                        restart_audio = true;
                    } else {
                        p.playing = false;
                    }
                }
                p.frame = fi.clamp(0, p.last());
                ctx.request_repaint();
            }
            p.decoder.request(p.frame, p.playing, p.forward);
            if p.shown != p.frame {
                if let Some(img) = p.decoder.get(p.frame) {
                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                        [img.w as usize, img.h as usize],
                        &img.rgba,
                    );
                    match &mut p.texture {
                        Some(t) => t.set(ci, egui::TextureOptions::LINEAR),
                        None => {
                            p.texture = Some(ctx.load_texture("video", ci, egui::TextureOptions::LINEAR))
                        }
                    }
                    p.shown = p.frame;
                } else {
                    ctx.request_repaint_after(Duration::from_millis(8));
                }
            }
        }
        if stop_audio {
            self.stop_audio();
        }
        if restart_audio {
            self.start_audio();
        }

        // Athugasemdir annarra notenda.
        if self.last_refresh.elapsed().as_secs_f32() >= self.settings.refresh_seconds.max(1.0) {
            self.last_refresh = Instant::now();
            let mut events = Vec::new();
            let mut changed = false;
            let mut path = None;
            if let Some(p) = &mut self.player {
                if p.review.refresh() {
                    p.rebuild();
                    changed = true;
                }
                events = p.review.take_events();
                path = Some(p.info.path.clone());
            }
            if changed {
                self.refresh_current_item();
            }
            let attention = events.iter().any(|e| e.important);
            for e in events {
                self.toast(e.text, e.important, path.clone().map(|p| (p, e.frame)));
            }
            if attention {
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                    egui::UserAttentionType::Informational,
                ));
            }
        }
        self.toasts.retain(|t| t.at.elapsed().as_secs_f32() < TOAST_SECONDS);
        if !self.toasts.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        if self.last_scan.elapsed() > Duration::from_secs(20) {
            self.start_scan(ctx);
        }
        if self.last_list.elapsed() > Duration::from_secs(10) {
            self.start_list(ctx);
        }
        ctx.request_repaint_after(Duration::from_millis(500));
    }

    // ------------------------------------------------------------- teikning

    pub fn commit_stroke(&mut self, s: Stroke) {
        let Some(p) = &mut self.player else { return };
        p.review.add_stroke(s.clone());
        p.rebuild();
        self.undo.push(UndoOp::Add(s));
        self.redo.clear();
    }

    pub fn remove_strokes(&mut self, ids: &[String]) {
        let Some(p) = &mut self.player else { return };
        let removed: Vec<Stroke> = p
            .review
            .my_strokes()
            .into_iter()
            .filter(|s| ids.contains(&s.id))
            .collect();
        if removed.is_empty() {
            return;
        }
        let gone: Vec<String> = removed.iter().map(|s| s.id.clone()).collect();
        p.review.delete(&gone);
        p.rebuild();
        self.undo.push(UndoOp::Remove(removed));
        self.redo.clear();
    }

    pub fn do_undo(&mut self, redo: bool) {
        let op = if redo { self.redo.pop() } else { self.undo.pop() };
        let Some(op) = op else { return };
        let Some(p) = &mut self.player else { return };
        p.playing = false;
        // Teikningar sem eru settar aftur inn fá ný auðkenni; aðgerðin er uppfærð svo
        // næsta afturköllun/endurtekning eigi við réttar teikningar.
        let op = match op {
            UndoOp::Add(s) => {
                p.frame = s.frame.clamp(0, p.last());
                if redo {
                    let back = p.review.restore_strokes(std::slice::from_ref(&s));
                    UndoOp::Add(back.into_iter().next().unwrap_or(s))
                } else {
                    p.review.delete(std::slice::from_ref(&s.id));
                    UndoOp::Add(s)
                }
            }
            UndoOp::Remove(v) => {
                if let Some(s) = v.first() {
                    p.frame = s.frame.clamp(0, p.last());
                }
                if redo {
                    let ids: Vec<String> = v.iter().map(|s| s.id.clone()).collect();
                    p.review.delete(&ids);
                    UndoOp::Remove(v)
                } else {
                    UndoOp::Remove(p.review.restore_strokes(&v))
                }
            }
        };
        p.rebuild();
        if redo {
            self.undo.push(op);
        } else {
            self.redo.push(op);
        }
        self.stop_audio();
    }

    pub fn clear_frame(&mut self) {
        let Some(p) = &self.player else { return };
        let ids: Vec<String> = p
            .review
            .my_strokes()
            .iter()
            .filter(|s| s.frame == p.frame)
            .map(|s| s.id.clone())
            .collect();
        self.remove_strokes(&ids);
    }

    pub fn jump_marked(&mut self, next: bool) {
        let Some(p) = &self.player else { return };
        let f = p.frame;
        let target = if next {
            p.marked.range(f + 1..).next().copied()
        } else {
            p.marked.range(..f).next_back().copied()
        };
        if let Some(t) = target {
            self.set_playing(false);
            self.seek(t);
        }
    }

    pub fn filtered_library(&self) -> Vec<LibItem> {
        let f = self.lib_filter.to_lowercase();
        self.library
            .iter()
            .filter(|i| {
                (f.is_empty()
                    || i.name.to_lowercase().contains(&f)
                    || i.folder.to_lowercase().contains(&f))
                    && match self.lib_view {
                        LibView::All => true,
                        LibView::ForMe => i.summary.for_me > 0 || self.is_new(i),
                        LibView::Open => matches!(i.summary.state, ReviewState::Open(_)),
                        LibView::Ready => i.summary.state == ReviewState::Ready,
                        LibView::Approved => matches!(i.summary.state, ReviewState::Approved(..)),
                    }
            })
            .cloned()
            .collect()
    }

    pub fn move_in_library(&mut self, delta: i64) {
        let list = self.visible_videos();
        if list.is_empty() {
            return;
        }
        let cur = self
            .player
            .as_ref()
            .and_then(|p| list.iter().position(|i| i.path == p.info.path));
        let idx = match cur {
            Some(i) => (i as i64 + delta).clamp(0, list.len() as i64 - 1) as usize,
            None => 0,
        };
        let path = list[idx].path.clone();
        self.open_media(&path);
    }

    pub fn add_note(&mut self) {
        let text = self.note_draft.trim().to_string();
        if text.is_empty() {
            return;
        }
        let me = self.settings.user_name.clone();
        let on_frame = self.note_on_frame;
        let reply = self.reply_to.take();
        let candidates = self.ping_candidates();
        let Some(p) = &mut self.player else { return };
        let parent_frame = reply
            .as_ref()
            .and_then(|r| p.notes.iter().find(|n| &n.id == r))
            .map(|n| n.frame);
        let frame = match parent_frame {
            Some(f) => f,
            None if on_frame => Some(p.frame),
            None => None,
        };
        // Viðtakendur: þeir sem valdir voru í „Til:“ og þeir sem eru nefndir með @nafn.
        let mut to = self.note_to.clone();
        let known = crate::ping::mentions(&text, &candidates);
        // @nafn sem er ekki á listanum er líka ping (viðkomandi fær það þegar hann opnar ReelNotes)
        let loose = crate::ping::loose_mentions(&text, &known);
        for u in known.into_iter().chain(loose) {
            if !to.iter().any(|t| crate::review::same_user(t, &u)) && !crate::review::same_user(&u, &me) {
                to.push(u);
            }
        }
        p.review.add_note(Note {
            id: new_id(&me),
            author: me.clone(),
            created: now_secs(),
            frame,
            text: text.clone(),
            reply_to: reply,
            to: to.clone(),
        });
        p.rebuild();
        let video = p.info.path.clone();
        self.note_draft.clear();
        self.refresh_current_item();
        // Ping: beint á staðarnetinu til þeirra sem eru með ReelNotes opið, og í pósthólf á
        // sameiginlega drifinu svo hinir fái það þegar þeir opna ReelNotes.
        if !to.is_empty() {
            for t in &to {
                self.remember_person(t);
            }
            let root = self.ping_root();
            let pings = crate::ping::make(root.as_deref(), &me, &to, &video, frame, &text);
            if pings.is_empty() {
                return;
            }
            let inbox_ok = match &root {
                Some(r) => crate::ping::write_inbox(r, &pings).is_ok(),
                None => false,
            };
            match &self.lan {
                Some(lan) => {
                    lan.send_pings(pings);
                    self.ping_inbox_ok = inbox_ok;
                    self.say(crate::tf!("Pinga {}…", "Pinging {}…", to.join(", ")));
                }
                None if inbox_ok => self.say(crate::tf!("Pingað: {}", "Pinged: {}", to.join(", "))),
                None => self.say(crate::tf!(
                    "Ekki tókst að pinga {}: staðarnetið er ekki tiltækt og engin sameiginleg mappa er valin.",
                    "Couldn't ping {}: the local network isn't available and no shared folder is chosen.",
                    to.join(", ")
                )),
            }
        }
    }

    /// Þeir sem eru með ReelNotes opið á staðarnetinu núna.
    pub fn online_users(&self) -> Vec<String> {
        self.lan.as_ref().map(|l| l.online()).unwrap_or_default()
    }

    /// Man eftir manneskju (sást á netinu, var pinguð eða pingaði mig), svo hægt sé að pinga
    /// hana síðar þótt hún sé ekki með ReelNotes opið.
    pub fn remember_person(&mut self, name: &str) {
        let name = name.trim();
        if name.is_empty() || crate::review::same_user(name, &self.settings.user_name) {
            return;
        }
        if !self.settings.known_people.iter().any(|x| crate::review::same_user(x, name)) {
            self.settings.known_people.push(name.to_string());
            self.settings.known_people.sort_by_key(|n| n.to_lowercase());
        }
    }

    /// Hverjir hægt er að pinga: þeir sem eru á netinu núna (fyrst), þeir sem hafa skrifað
    /// athugasemdir, og allir sem hafa sést á netinu eða skipst á pingum við mig áður – líka
    /// þótt þeir séu ekki með ReelNotes opið (þeir fá pingið þegar þeir opna það).
    pub fn ping_candidates(&self) -> Vec<String> {
        let me = &self.settings.user_name;
        let mut v: Vec<String> = vec![];
        let senders: Vec<String> = self.pings.iter().map(|p| p.from.clone()).collect();
        // fólk sem er nefnt í athugasemdum opna myndbandsins (höfundar og viðtakendur)
        let in_notes: Vec<String> = self
            .player
            .as_ref()
            .map(|p| p.notes.iter().flat_map(|n| std::iter::once(n.author.clone()).chain(n.to.iter().cloned())).collect())
            .unwrap_or_default();
        for u in self
            .online_users()
            .into_iter()
            .chain(self.known_users.iter().cloned())
            .chain(self.settings.known_people.iter().cloned())
            .chain(senders)
            .chain(in_notes)
        {
            if !crate::review::same_user(&u, me) && !v.iter().any(|x| crate::review::same_user(x, &u)) {
                v.push(u);
            }
        }
        v
    }

    /// Mappan sem pósthólfin eru í: sameiginlega mappan (eða mappan sem er opin í safninu).
    pub fn ping_root(&self) -> Option<PathBuf> {
        self.shared_root().or_else(|| self.lib_dir.clone().filter(|d| !crate::drives::is_computer(d)))
    }

    /// Fjöldi ólesinna pinga.
    pub fn unread_pings(&self) -> usize {
        self.pings.iter().filter(|p| p.created > self.settings.pings_read).count()
    }

    /// Myndbandið sem pingið á við, á þessari tölvu (leitað einu sinni og munað).
    pub fn ping_video_path(&mut self, ping: &crate::ping::Ping) -> Option<PathBuf> {
        if let Some(p) = self.ping_paths.get(&ping.id) {
            return p.clone();
        }
        let root = self.ping_root();
        let found = ping.video_path(root.as_deref());
        self.ping_paths.insert(ping.id.clone(), found.clone());
        found
    }

    /// Mappan sem myndbandið er í, eins og hún birtist í bjöllunni: miðað við sameiginlegu
    /// möppuna ef hún er þar („Verk / Auglýsingar“), annars öll slóðin.
    pub fn ping_folder_label(&self, ping: &crate::ping::Ping, found: Option<&Path>) -> String {
        let dir = found.and_then(|f| f.parent().map(|d| d.to_path_buf()));
        if let (Some(d), Some(root)) = (&dir, self.ping_root()) {
            if let Ok(rel) = d.strip_prefix(&root) {
                let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
                let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| root.display().to_string());
                return if parts.is_empty() { name } else { format!("{name} / {}", parts.join(" / ")) };
            }
        }
        match dir {
            Some(d) => d.display().to_string(),
            // ekki á þessari tölvu: sýna slóðina eins og sendandinn sá hana
            None => {
                let v = ping.video.replace('\\', "/");
                v.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or(v)
            }
        }
    }

    /// Býr til möppuna `new_folder_name` inni í `new_folder_in`. Skilar `true` ef það tókst.
    pub fn create_new_folder(&mut self, ctx: &egui::Context) -> bool {
        let Some(parent) = self.new_folder_in.clone() else { return false };
        let name = self.new_folder_name.trim().to_string();
        if name.is_empty() {
            self.new_folder_error = Some(crate::i18n::t("Skrifaðu nafn á möppuna.", "Type a name for the folder.").into());
            return false;
        }
        if name.chars().any(|c| "<>:\"/\\|?*".contains(c) || c.is_control()) || name == "." || name == ".." || name.ends_with('.') {
            self.new_folder_error = Some(crate::i18n::t(
                "Nafnið má ekki innihalda  < > : \" / \\ | ? *  né enda á punkti.",
                "The name can't contain  < > : \" / \\ | ? *  or end with a full stop.",
            ).into());
            return false;
        }
        let dir = parent.join(&name);
        if dir.exists() {
            self.new_folder_error = Some(crate::tf!("„{name}“ er þegar til hér.", "\"{name}\" already exists here."));
            return false;
        }
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                // tréð og listinn lesin aftur svo nýja mappan sjáist strax
                self.tree_children.remove(&parent);
                self.tree_open.insert(parent.clone());
                if self.browse_root().as_ref() == Some(&parent) {
                    self.list_rx = None;
                    self.start_list(ctx);
                }
                self.say(crate::tf!("Mappan „{name}“ var búin til", "Folder \"{name}\" was created"));
                self.new_folder_in = None;
                self.new_folder_error = None;
                true
            }
            Err(e) => {
                self.new_folder_error = Some(crate::tf!("Gat ekki búið til möppuna: {e}", "Couldn't create the folder: {e}"));
                false
            }
        }
    }

    /// Færir myndband (dregið í safninu) í aðra möppu, ásamt athugasemdum þess.
    /// Opnar litla forskoðunargluggann með þessu myndbandi (spilast strax).
    pub fn open_preview(&mut self, path: &Path) {
        let Some(tools) = self.tools.clone() else {
            self.say(crate::i18n::t("ffmpeg fannst ekki, svo ekki er hægt að spila myndbandið.", "ffmpeg wasn't found, so the video can't be played."));
            return;
        };
        self.preview = None; // fyrri gluggi lokast (og hljóðið hans)
        match crate::preview::Preview::open(&tools, path.to_path_buf()) {
            Ok(mut p) => {
                p.pref_audio_lang = self.pref_audio_lang.clone();
                p.pref_sub_lang = self.pref_sub_lang.clone();
                p.load_tracks(&tools);
                // ⏮ / ⏭: myndböndin í möppunni sem er opin í safninu (í sömu röð og þar);
                // annars (t.d. opnað úr Finder) myndböndin í möppu skrárinnar.
                p.playlist = if self.play_order.iter().any(|q| q == path) {
                    self.play_order.clone()
                } else {
                    crate::preview::folder_playlist(path)
                };
                self.preview = Some(p);
            }
            Err(e) => self.say(e),
        }
    }

    /// Spilarinn fór á næsta / fyrra myndband: valið í safninu færist með (og því er flett
    /// í ljós). Í Rýna opnast það líka í Rýna, eins og þegar smellt er á það í safninu.
    /// Sé myndbandið ekki í opnu möppunni (opnað úr Finder) færist valið í Finder í staðinn.
    fn follow_preview(&mut self, path: &Path) {
        if !self.play_order.iter().any(|p| p == path) {
            crate::select_sync::select_in_file_manager(path);
            return;
        }
        self.lib_multi.clear();
        self.lib_anchor = Some(path.to_path_buf());
        if self.main_tab == MainTab::Edit {
            self.edit_pick = Some(path.to_path_buf());
        } else if crate::media::is_reviewable(path) {
            self.open_media(path);
        }
        self.lib_scroll_to = Some(path.to_path_buf());
    }

    /// Það sem viðbót fær að vita um ReelNotes þegar hún er opnuð.
    pub fn plugin_info(&self) -> crate::plugins::HostInfo {
        crate::plugins::HostInfo {
            user: self.settings.user_name.clone(),
            shared_folder: self.settings.shared_folder.trim().to_string(),
            library_folder: self.lib_dir.as_ref().filter(|d| !crate::drives::is_computer(d)).map(|d| d.display().to_string()).unwrap_or_default(),
        }
    }

    /// Opnar viðbót: flipaviðbót opnast sem flipi, sér forrit opnast (eða færist fram).
    pub fn plugin_show(&mut self, ctx: &egui::Context, id: &str) {
        if self.plugins.is_tab(id) {
            self.open_plugin_tab(id);
            return;
        }
        let info = self.plugin_info();
        if let Err(e) = self.plugins.show(id, &info, ctx) {
            self.toast(e, true, None);
        }
    }

    /// Það sem flipaviðbót fær frá ReelNotes í þessum ramma.
    fn plugin_bridge(&self, ctx: &egui::Context, id: &str) -> crate::plugins::Bridge {
        crate::plugins::Bridge {
            ctx: ctx.clone(),
            user: self.settings.user_name.clone(),
            library_folder: self.lib_dir.clone().filter(|d| !crate::drives::is_computer(d)),
            selected: self.copy_selection(),
            plugin_dir: self.plugins.get(id).map(|p| p.dir.clone()).unwrap_or_default(),
            data_dir: crate::plugins::data_dir_for(id),
            requests: Vec::new(),
            videos: Default::default(),
            drawn: Default::default(),
            tools: self.tools.clone(),
            volume: if self.settings.muted { 0.0 } else { self.settings.volume },
        }
    }

    /// Teiknar flipa viðbótarinnar sem er opinn (svæðið hægra megin við safnið).
    pub fn plugin_tab_ui(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.plugin_tab.clone() else { return };
        let ctx = ui.ctx().clone();
        let mut bridge = self.plugin_bridge(&ctx, &id);
        // the plugin's video players (kept between frames)
        bridge.videos = std::mem::take(&mut self.plugins.videos);
        let res = self.plugins.with_tab(&id, &mut bridge, |p, b| p.ui(ui, b));
        // players that weren't drawn this frame are paused
        for (key, (_, p)) in bridge.videos.iter_mut() {
            if !bridge.drawn.contains(key) {
                p.pause();
            }
        }
        self.plugins.videos = std::mem::take(&mut bridge.videos);
        if let Err(e) = res {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                let name = self.plugins.get(&id).map(|p| p.manifest.name.clone()).unwrap_or(id.clone());
                ui.label(egui::RichText::new(name).size(20.0).color(Color32::WHITE));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(e).color(OPEN_RED));
            });
        }
        let name = self.plugins.get(&id).map(|p| p.manifest.name.clone()).unwrap_or(id);
        for r in bridge.requests {
            self.plugin_request(&ctx, &name, r);
        }
    }

    /// Flipaviðbætur fá að vinna í hverjum ramma (líka á öðrum flipum).
    fn plugin_ticks(&mut self, ctx: &egui::Context) {
        // another tab is open: the plugins' videos are paused
        if self.main_tab != MainTab::Plugin {
            for (_, p) in self.plugins.videos.values_mut() {
                p.pause();
            }
        }
        let ids: Vec<(String, crate::plugins::Bridge)> = self.plugins.plugins.iter().filter(|p| self.plugins.tab_loaded(&p.manifest.id)).map(|p| (p.manifest.id.clone(), self.plugin_bridge(ctx, &p.manifest.id))).collect();
        if ids.is_empty() {
            return;
        }
        let mut bridges: std::collections::HashMap<String, crate::plugins::Bridge> = ids.into_iter().collect();
        let reqs = self.plugins.tick_tabs(|id| bridges.remove(id).unwrap_or_else(|| crate::plugins::Bridge { ctx: ctx.clone(), user: String::new(), library_folder: None, selected: Vec::new(), plugin_dir: PathBuf::new(), data_dir: PathBuf::new(), requests: Vec::new(), videos: Default::default(), drawn: Default::default(), tools: None, volume: 0.0 }));
        for r in reqs {
            self.plugin_request(ctx, "", r);
        }
    }

    /// Aðgerð viðbótar á skrár úr safninu (hægrismellsvalmyndin).
    pub fn plugin_action(&mut self, ctx: &egui::Context, id: &str, action: &str, files: &[PathBuf]) {
        let name = self.plugins.get(id).map(|p| p.manifest.name.clone()).unwrap_or_default();
        if self.plugins.is_tab(id) {
            // flipaviðbót: flipinn opnast og hún fær skrárnar
            self.open_plugin_tab(id);
            let mut bridge = self.plugin_bridge(ctx, id);
            let files = files.to_vec();
            if let Err(e) = self.plugins.with_tab(id, &mut bridge, |p, b| p.action(action, files, b)) {
                self.toast(e, true, None);
            }
            for r in bridge.requests {
                self.plugin_request(ctx, &name, r);
            }
            return;
        }
        let info = self.plugin_info();
        match self.plugins.action(id, action, files, &info, ctx) {
            Ok(()) => self.say(crate::tf!("Sent til {name}: {} skrár", "Sent to {name}: {} files", files.len())),
            Err(e) => self.toast(e, true, None),
        }
    }

    /// Setur viðbót upp úr pakka (eldri útgáfu er lokað og hún víkur).
    pub fn plugin_install(&mut self, file: &Path) {
        let m = crate::plugins::read_package(file);
        if let Ok(m) = &m {
            self.plugins.stop(&m.id);
        }
        match crate::plugins::install(file) {
            Ok(m) => {
                self.plugins.rescan();
                self.plugins.message = Some((crate::tf!("{} {} er uppsett.", "{} {} is installed.", m.name, m.version), false));
                self.toast(crate::tf!("Viðbótin {} {} er uppsett", "The plugin {} {} is installed", m.name, m.version), false, None);
            }
            Err(e) if e == crate::plugins::PENDING => {
                let (name, version) = m.map(|m| (m.name, m.version)).unwrap_or_default();
                let text = crate::tf!(
                    "{name} {version} er tilbúin: hún tekur við næst þegar ReelNotes er opnað.",
                    "{name} {version} is ready: it takes over the next time ReelNotes opens."
                );
                self.plugins.message = Some((text.clone(), false));
                self.plugins.restart_needed = true;
                self.toast(text, false, None);
            }
            Err(e) => self.plugins.message = Some((e, true)),
        }
    }

    /// Beiðni frá viðbót: opna skrá í Rýna, sýna í safninu eða tilkynning.
    fn plugin_request(&mut self, ctx: &egui::Context, name: &str, msg: crate::plugins::FromPlugin) {
        match msg {
            crate::plugins::FromPlugin::Open(p) if p.is_file() => {
                self.set_tab(MainTab::Review);
                self.open_media(&p);
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
            crate::plugins::FromPlugin::Open(_) => {}
            crate::plugins::FromPlugin::Reveal(p) => {
                let dir = if p.is_dir() { Some(p.clone()) } else { p.parent().map(|d| d.to_path_buf()) };
                if let Some(dir) = dir {
                    self.settings.show_library = true;
                    self.navigate(ctx, dir, true);
                    if p.is_file() {
                        self.lib_scroll_to = Some(p);
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            }
            crate::plugins::FromPlugin::Toast(text, error) => {
                let text = if name.is_empty() { text } else { format!("{name}: {text}") };
                self.toast(text, error, None)
            }
        }
    }

    /// Endurræsir ReelNotes (t.d. svo ný útgáfa viðbótar taki við): nýtt eintak opnast eftir
    /// að þetta hefur lokað (og vistað).
    pub fn restart(&mut self, ctx: &egui::Context) {
        if let Ok(exe) = std::env::current_exe() {
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                let _ = std::process::Command::new("cmd").creation_flags(0x0800_0000).raw_arg(format!("/C \"ping -n 3 127.0.0.1 >nul & start \"\" \"{}\"\"", exe.display())).spawn();
            }
            #[cfg(not(windows))]
            {
                let _ = std::process::Command::new("sh").arg("-c").arg(format!("sleep 2; \"{}\" >/dev/null 2>&1 &", exe.display())).spawn();
            }
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// „Uppfæra“: sækir nýju útgáfuna; hún er sett upp um leið og hún er komin.
    pub fn plugin_update(&mut self, ctx: &egui::Context, offer: &crate::plugins::WebOffer) {
        self.say(crate::tf!("Sæki {} {}…", "Downloading {} {}…", offer.name, offer.version));
        self.plugins.download(offer, ctx);
    }

    /// Skilaboð frá viðbótum sem eru sér forrit.
    fn plugin_messages(&mut self, ctx: &egui::Context) {
        // viðbætur í boði á sameiginlega svæðinu (sagt frá einu sinni við ræsingu)
        if let Some(note) = self.plugins.offers_note.take() {
            self.toast(note, false, None);
        }
        // niðurstaða leitar að uppfærslum viðbóta sem notandinn bað um
        if let Some((note, err)) = self.plugins.web_note.take() {
            self.plugins.message = Some((note.clone(), err));
            self.toast(note, err, None);
        }
        // uppfærsla viðbótar sem var sótt: sett upp strax
        match self.plugins.poll_web() {
            Some(Ok(path)) => self.plugin_install(&path),
            Some(Err(e)) => self.toast(crate::tf!("Gat ekki sótt uppfærslu viðbótar: {e}", "Couldn't download the plugin update: {e}"), true, None),
            None => {}
        }
        for (id, msg) in self.plugins.poll() {
            let name = self.plugins.get(&id).map(|p| p.manifest.name.clone()).unwrap_or(id);
            self.plugin_request(ctx, &name, msg);
        }
        self.plugin_ticks(ctx);
    }

    /// Myndbandið í Rýna á allan skjáinn (eins og í forskoðunarglugganum): frá sama ramma.
    pub fn review_fullscreen(&mut self) {
        let (Some(tools), Some(p)) = (self.tools.clone(), self.player.as_ref()) else { return };
        let (path, frame, playing) = (p.info.path.clone(), p.frame, p.playing);
        let (track, cues) = (p.audio_track, p.cues.clone());
        self.set_playing(false);
        self.stop_audio();
        match crate::preview::Preview::open_full(&tools, path, frame, playing) {
            Ok(mut pv) => {
                pv.audio_track = track;
                pv.cues = cues;
                pv.tracks = self.player.as_ref().and_then(|p| p.tracks.clone());
                pv.sub = self.player.as_ref().and_then(|p| p.sub);
                pv.pref_audio_lang = self.pref_audio_lang.clone();
                pv.pref_sub_lang = self.pref_sub_lang.clone();
                self.preview = Some(pv);
            }
            Err(e) => self.say(e),
        }
    }

    /// Teiknar forskoðunargluggann ef hann er opinn.
    pub fn show_preview(&mut self, ctx: &egui::Context) {
        let (Some(tools), Some(pv)) = (self.tools.clone(), self.preview.as_mut()) else { return };
        let vol = if self.settings.muted { 0.0 } else { self.settings.volume };
        let action = pv.show(ctx, &tools, vol);
        // ⏮ / ⏭: næsta myndband í möppunni í sama glugga. Spilarinn man sjálfur hvar var
        // hætt í hverju myndbandi (líka eftir að ReelNotes lokast).
        if pv.wants_step() && matches!(action, crate::preview::PreviewAction::None) {
            if pv.take_step(ctx, &tools).is_some() {
                let now = pv.path.clone();
                self.follow_preview(&now);
                return;
            }
        }
        self.pref_audio_lang = pv.pref_audio_lang.clone();
        self.pref_sub_lang = pv.pref_sub_lang.clone();
        let (track, sub, cues) = (pv.audio_track, pv.sub, pv.cues.clone());
        match action {
            crate::preview::PreviewAction::None => {}
            crate::preview::PreviewAction::Close => self.preview = None,
            crate::preview::PreviewAction::BackToReview(f, playing) => {
                self.preview = None;
                if let Some(p) = &mut self.player {
                    p.frame = f.clamp(0, p.last());
                    p.audio_track = track;
                    p.sub = sub;
                    p.cues = cues;
                }
                if playing {
                    self.set_playing(true);
                }
            }
            crate::preview::PreviewAction::AddToTimeline(p) => {
                self.preview = None;
                self.set_tab(MainTab::Edit);
                self.add_to_editor(vec![p]);
            }
        }
    }

    /// „Fjarlægja lýsigögn“: hreint afrit af myndinni í möppunni „Hreinsað“ við hlið hennar.
    pub fn clean_metadata(&mut self, ctx: &egui::Context, src: &Path) {
        let shown = src.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match crate::metaclean::clean(src) {
            Ok(out) => {
                let folder = crate::metaclean::OUT_FOLDER;
                self.toast(
                    crate::tf!("Lýsigögn fjarlægð: hreint afrit í {folder}/{shown}", "Metadata removed: clean copy in {folder}/{shown}"),
                    false,
                    Some((out, None)),
                );
                // mappan „Hreinsað“ birtist í listanum
                self.list_rx = None;
                self.start_list(ctx);
            }
            Err(e) => self.say(crate::tf!("Ekki tókst að hreinsa {shown}: {e}", "Couldn't clean {shown}: {e}")),
        }
    }

    pub fn move_video(&mut self, ctx: &egui::Context, src: &Path, dir: &Path) {
        let Some(name) = src.file_name().map(|n| n.to_os_string()) else { return };
        let shown = name.to_string_lossy().to_string();
        let folder = crate::browser::crumb_label(dir);
        if src.parent() == Some(dir) {
            return;
        }
        let dst = dir.join(&name);
        if dst.exists() {
            self.say(crate::tf!("„{shown}“ er þegar til í {folder} – ekkert fært.", "\"{shown}\" already exists in {folder} – nothing was moved."));
            return;
        }
        // Myndbandið má ekki vera opið á meðan það er fært (Windows læsir skrám í notkun).
        let was_open = self.player.as_ref().map(|p| p.info.path.as_path() == src).unwrap_or(false);
        if was_open {
            self.set_playing(false);
            self.stop_audio();
            self.player = None;
        }
        // Fært í bakgrunni: ef skráin er enn í notkun (t.d. spilarinn eða smámynd að loka henni)
        // er reynt aftur í smástund. Afritað er BARA á milli drifa, og þá er frumritinu eytt –
        // takist það ekki er afritinu eytt aftur, svo skráin sé aldrei á tveimur stöðum.
        self.say(crate::tf!("Færi {shown}…", "Moving {shown}…"));
        let (tx, rx) = channel();
        let (s, d, c) = (src.to_path_buf(), dst.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = crate::library::move_video_file(&s, &d);
            let _ = tx.send((s, d, r, was_open));
            c.request_repaint();
        });
        self.move_rx.push(rx);
    }

    /// Niðurstöður flutninga sem eru í gangi í bakgrunni.
    fn poll_moves(&mut self, ctx: &egui::Context) {
        let mut done = vec![];
        self.move_rx.retain(|rx| match rx.try_recv() {
            Ok(r) => {
                done.push(r);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => false,
        });
        for (src, dst, r, was_open) in done {
            let shown = dst.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let dir = dst.parent().map(Path::to_path_buf).unwrap_or_default();
            let folder = crate::browser::crumb_label(&dir);
            match r {
                Ok(()) => {
                    self.thumbs.remove(&src);
                    self.tree_children.remove(&dir);
                    if let Some(p) = src.parent() {
                        self.tree_children.remove(p);
                    }
                    self.list_rx = None;
                    self.start_list(ctx);
                    self.lib_rx = None;
                    self.start_scan(ctx);
                    if was_open {
                        self.open_media(&dst);
                    }
                    self.say(crate::tf!("{shown} var fært í {folder}", "{shown} was moved to {folder}"));
                }
                Err(e) => {
                    if was_open {
                        self.open_media(&src);
                    }
                    self.toast(crate::tf!("Ekki tókst að færa {shown}: {e}", "Couldn't move {shown}: {e}"), true, None);
                }
            }
        }
        if !self.move_rx.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    /// Eyðir myndbandi (og athugasemdaskrá þess): í ruslafötuna, eða varanlega á netdrifi.
    /// Þjappar öllum völdum myndböndum (sama forstilling og „Þjappa strax“), hverju á eftir öðru.
    pub fn compress_many(&mut self, paths: &[PathBuf]) {
        let mut n = 0;
        for p in paths.iter().filter(|p| crate::media::is_video(p)) {
            if !self.compress.is_running(p) && !self.compress.is_queued(p) {
                self.compress_now(p);
                n += 1;
            }
        }
        self.say(crate::tf!("{n} myndbönd sett í þjöppun", "{n} videos queued for compression"));
    }

    /// Eyðir mörgum skrám (í ruslafötuna, eða varanlega á netdrifi).
    pub fn delete_videos(&mut self, ctx: &egui::Context, paths: &[PathBuf]) {
        for p in paths {
            self.delete_video(ctx, p);
        }
        self.lib_multi.clear();
        if paths.len() > 1 {
            self.say(crate::tf!("{} skrám eytt", "{} files deleted", paths.len()));
        }
    }

    pub fn delete_video(&mut self, ctx: &egui::Context, path: &Path) {
        // Myndbandið má ekki vera opið á meðan því er eytt (Windows læsir skrám í notkun).
        if self.player.as_ref().map(|p| p.info.path.as_path() == path).unwrap_or(false) {
            self.set_playing(false);
            self.stop_audio();
            self.player = None;
        }
        let mut files = vec![path.to_path_buf()];
        files.extend(crate::trash::companions(path));
        let permanent = crate::trash::is_network(path);
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        match crate::trash::delete(&files, permanent) {
            Ok(()) => {
                self.thumbs.remove(path);
                if self.lib_select.as_deref() == Some(path) {
                    self.lib_select = None;
                }
                self.say(if permanent {
                    crate::tf!("{name} var eytt", "{name} was deleted")
                } else {
                    crate::tf!("{name} fór í ruslafötuna", "{name} was moved to the Recycle Bin")
                });
                self.start_list(ctx);
                self.start_scan(ctx);
            }
            Err(e) => self.say(crate::tf!("Ekki tókst að eyða {name}: {e}", "Couldn't delete {name}: {e}")),
        }
    }

    /// Opnar möppu myndbandsins í safninu og velur myndbandið þar.
    pub fn go_to_ping_folder(&mut self, ctx: &egui::Context, ping: &crate::ping::Ping) {
        let Some(video) = self.ping_video_path(ping) else {
            self.say(crate::tf!("Fann ekki myndbandið: {}", "Couldn't find the video: {}", ping.video));
            return;
        };
        let Some(dir) = video.parent().map(|d| d.to_path_buf()) else { return };
        self.set_tab(MainTab::Review);
        self.settings.show_library = true;
        self.lib_filter.clear();
        self.lib_view = LibView::All;
        self.navigate(ctx, dir, true);
        self.lib_select = Some(video);
        self.lib_select_scroll = true;
    }

    /// Opnar myndbandið sem pingið á við, á réttum ramma.
    pub fn open_ping(&mut self, ping: &crate::ping::Ping) {
        let root = self.ping_root();
        match ping.video_path(root.as_deref()) {
            Some(path) => {
                self.set_tab(MainTab::Review);
                self.open_media(&path);
                if let (Some(f), Some(pl)) = (ping.frame, self.player.as_mut()) {
                    pl.frame = f.clamp(0, pl.last());
                }
                self.set_playing(false);
            }
            None => self.say(crate::tf!("Fann ekki myndbandið: {}", "Couldn't find the video: {}", ping.video)),
        }
    }

    /// Les ný ping úr bakgrunnsþræðinum og lætur vita af þeim sem eru ný.
    fn poll_pings(&mut self, ctx: &egui::Context) {
        let Some(poller) = &self.ping_poller else { return };
        let root = self.ping_root();
        {
            let mut t = poller.target.lock().unwrap();
            if t.0 != root || t.1 != self.settings.user_name {
                *t = (root, self.settings.user_name.clone());
            }
        }
        let mut latest = None;
        while let Ok(list) = poller.rx.try_recv() {
            latest = Some(list);
        }
        if let Some(list) = latest {
            self.inbox_pings = list;
        }
        self.merge_and_notify(ctx);
    }

    /// Ping sem berast beint á staðarnetinu, og niðurstöður pinga sem ég sendi.
    fn poll_lan(&mut self, ctx: &egui::Context) {
        let Some(lan) = &self.lan else { return };
        lan.set_name(&self.settings.user_name);
        // Skipanir frá ReelNotes sem var ræst aftur (hægrismellt á myndband í Explorer).
        let mut cmds = vec![];
        while let Ok(c) = lan.commands.try_recv() {
            cmds.push(c);
        }
        for (cmd, path) in cmds {
            let p = PathBuf::from(&path);
            self.set_tab(MainTab::Review);
            if let Some(dir) = p.parent() {
                self.navigate(ctx, dir.to_path_buf(), true);
            }
            match cmd.as_str() {
                "puls" => {
                    self.compress_for_puls(&p);
                    self.say(crate::tf!("Þjappa {} fyrir Púls…", "Compressing {} for Púls…", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
                }
                _ => self.open_media(&p),
            }
            // koma glugganum fram fyrir önnur forrit
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let Some(lan) = &self.lan else { return };
        let mut got = false;
        while let Ok(p) = lan.incoming.try_recv() {
            // ping til einhvers annars (t.d. eftir nafnabreytingu) er hunsað
            if !crate::review::same_user(&p.to, &self.settings.user_name) {
                continue;
            }
            if self.screenshot.is_none() {
                crate::ping::store_received(&p);
            }
            self.lan_pings.push(p);
            got = true;
        }
        let mut reports = vec![];
        while let Ok(d) = lan.deliveries.try_recv() {
            reports.push(d);
        }
        // Prófun: RYNIR_TEST_SEND_PING=<nafn>|<texti> skrifar athugasemd með @nafn þegar
        // viðkomandi sést á netinu (og myndband er opið).
        if !self.test_ping_sent {
            if let Some((who, text)) = std::env::var("RYNIR_TEST_SEND_PING").ok().and_then(|v| v.split_once('|').map(|(a, b)| (a.to_string(), b.to_string()))) {
                // RYNIR_TEST_SEND_PING_OFFLINE: senda strax, líka þótt viðkomandi sé ekki á netinu
                let offline_ok = std::env::var_os("RYNIR_TEST_SEND_PING_OFFLINE").is_some() && self.frame_count > 60;
                if self.player.is_some() && (lan.is_online(&who) || offline_ok) {
                    self.test_ping_sent = true;
                    self.note_draft = format!("@{who} {text}");
                    self.add_note();
                }
            }
        }
        if !reports.is_empty() {
            self.test_ping_reported = true;
        }
        // Muna eftir öllum sem sjást á netinu, svo hægt sé að pinga þá síðar.
        for n in self.online_users() {
            self.remember_person(&n);
        }
        let mut outbox_changed = false;
        for d in reports {
            // Endursending úr úthólfinu: segja bara frá því sem barst.
            let retried: Vec<String> = d.delivered_ids.iter().filter(|id| self.outbox_inflight.contains(*id)).cloned().collect();
            for id in d.delivered_ids.iter().chain(d.undelivered.iter().map(|p| &p.id)) {
                self.outbox_inflight.remove(id);
            }
            let before = self.outbox.len();
            self.outbox.retain(|p| !d.delivered_ids.contains(&p.id));
            outbox_changed |= self.outbox.len() != before;
            if !retried.is_empty() {
                self.say(crate::tf!("Pingið barst núna til {} ✔", "The ping has now reached {} ✔", d.delivered.join(", ")));
                continue;
            }
            // Ping sem ná ekki til viðtakanda bíða í úthólfinu og eru send um leið og hann
            // opnar ReelNotes (og pósthólfið á sameiginlega drifinu geymir þau líka).
            for p in d.undelivered {
                if !self.outbox.iter().any(|o| o.id == p.id) {
                    self.outbox.push(p);
                    outbox_changed = true;
                }
            }
            let mut parts = vec![];
            if !d.delivered.is_empty() {
                parts.push(crate::tf!("Pingað: {} ✔", "Pinged: {} ✔", d.delivered.join(", ")));
            }
            if !d.offline.is_empty() {
                parts.push(crate::tf!(
                    "{} er ekki með ReelNotes opið – fær pingið um leið og það er opnað",
                    "{} doesn't have ReelNotes open – they'll get the ping as soon as they open it",
                    d.offline.join(", ")
                ));
            }
            if !parts.is_empty() {
                self.say(parts.join(" · "));
            }
        }
        // Úthólfið: senda aftur til þeirra sem eru komnir á netið (á 3 sekúndna fresti).
        if !self.outbox.is_empty() && self.last_outbox_try.elapsed() > Duration::from_secs(3) {
            self.last_outbox_try = Instant::now();
            let month = 30 * 24 * 3600;
            let now = now_secs();
            let before = self.outbox.len();
            self.outbox.retain(|p| now - p.created < month);
            outbox_changed |= self.outbox.len() != before;
            if let Some(lan) = &self.lan {
                let ready: Vec<crate::ping::Ping> =
                    self.outbox.iter().filter(|p| !self.outbox_inflight.contains(&p.id) && lan.is_online(&p.to)).cloned().collect();
                if !ready.is_empty() {
                    for p in &ready {
                        self.outbox_inflight.insert(p.id.clone());
                    }
                    lan.send_pings(ready);
                }
            }
        }
        if outbox_changed && self.screenshot.is_none() {
            crate::ping::save_outbox(&self.outbox);
        }
        if got {
            self.merge_and_notify(ctx);
        }
    }

    /// Eyðir tilkynningu úr bjöllunni (hún birtist ekki aftur).
    pub fn dismiss_ping(&mut self, id: &str) {
        if !self.settings.pings_dismissed.iter().any(|x| x == id) {
            self.settings.pings_dismissed.push(id.to_string());
        }
        // ekki láta listann vaxa endalaust: bara auðkenni sem eru enn til
        if self.settings.pings_dismissed.len() > 2000 {
            let live: std::collections::HashSet<String> = self.lan_pings.iter().chain(self.inbox_pings.iter()).map(|p| p.id.clone()).collect();
            self.settings.pings_dismissed.retain(|x| live.contains(x));
        }
        self.pings.retain(|p| p.id != id);
    }

    /// Eyðir öllum tilkynningum úr bjöllunni.
    pub fn dismiss_all_pings(&mut self) {
        let ids: Vec<String> = self.pings.iter().map(|p| p.id.clone()).collect();
        for id in ids {
            self.dismiss_ping(&id);
        }
    }

    /// Sameinar ping úr pósthólfinu og af staðarnetinu og lætur vita af þeim sem eru ný.
    fn merge_and_notify(&mut self, ctx: &egui::Context) {
        let mut all: Vec<crate::ping::Ping> = self.lan_pings.clone();
        for p in &self.inbox_pings {
            if !all.iter().any(|x| x.id == p.id) {
                all.push(p.clone());
            }
        }
        // tilkynningar sem notandinn eyddi birtast ekki aftur
        all.retain(|p| !self.settings.pings_dismissed.contains(&p.id));
        all.sort_by_key(|p| p.created);
        let senders: Vec<String> = all.iter().map(|p| p.from.clone()).collect();
        for s in senders {
            self.remember_person(&s);
        }
        let read = self.settings.pings_read;
        let fresh: Vec<crate::ping::Ping> = all.iter().filter(|p| p.created > read && !self.pings_seen.contains(&p.id)).cloned().collect();
        self.pings = all;
        for p in &fresh {
            self.pings_seen.insert(p.id.clone());
        }
        if fresh.is_empty() {
            return;
        }
        let shown: Vec<&crate::ping::Ping> = fresh.iter().rev().take(3).collect();
        for p in &shown {
            let text = crate::tf!("📣 {} pingaði þig: „{}“ ({})", "📣 {} pinged you: \"{}\" ({})", p.from, short(&p.text, 60), p.video_name());
            let target = self.ping_root().and_then(|r| p.video_path(Some(&r))).map(|v| (v, p.frame));
            self.toast(text, true, target);
        }
        let (title, body) = if fresh.len() == 1 {
            let p = &fresh[0];
            (crate::tf!("{} pingaði þig", "{} pinged you", p.from), format!("{}\n{}", short(&p.text, 120), p.video_name()))
        } else {
            (
                crate::tf!("{} ný ping í ReelNotes", "{} new pings in ReelNotes", fresh.len()),
                fresh.iter().rev().take(3).map(|p| format!("{}: {}", p.from, short(&p.text, 50))).collect::<Vec<_>>().join("\n"),
            )
        };
        if self.screenshot.is_none() || std::env::var_os("RYNIR_TEST_NOTIFY").is_some() {
            crate::ping::os_notify(&title, &body);
        }
        if std::env::var_os("RYNIR_TEST_SHOW_PINGS").is_some() {
            self.show_pings = true;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
    }

    pub fn export(&mut self) {
        let Some(p) = &self.player else { return };
        let Some(tools) = self.tools.clone() else { return };
        let stem = p
            .info
            .path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| crate::i18n::t("myndband", "video").into());
        let Some(out) = rfd::FileDialog::new()
            .set_title(crate::i18n::t("Vista breytingalista", "Save change list"))
            .set_file_name(crate::tf!("{stem}_breytingalisti.html", "{stem}_change-list.html"))
            .add_filter(crate::i18n::t("Vefsíða (HTML)", "Web page (HTML)"), &["html"])
            .save_file()
        else {
            return;
        };
        let notes: Vec<(Note, bool, Option<String>)> = p
            .notes
            .iter()
            .map(|n| {
                let (d, by) = p.review.note_status(&n.id);
                (n.clone(), d, by)
            })
            .collect();
        let info = p.info.clone();
        let info2 = info.clone();
        let mode = self.settings.time_display;
        let job = ExportJob {
            tools,
            info,
            notes,
            strokes: p.review.all_strokes(),
            timecode: Box::new(move |f| fmt_frame(f, &info2, mode)),
            title: stem,
            status: status_text(&p.review.state()),
        };
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = write_html(job, &out).map(|n| (n, out));
            let _ = tx.send(r);
        });
        self.export_rx = Some(rx);
        self.say(crate::i18n::t("Bý til breytingalista…", "Creating change list…"));
    }

    // ------------------------------------------------------------ lyklaborð

    pub fn handle_keys(&mut self, ctx: &egui::Context) {
        // Mappa eða myndband dregið inn í gluggann úr Explorer/Finder.
        // (í flipa viðbótar eru skrár sem dregnar eru inn hennar)
        let dropped: Vec<PathBuf> = if self.main_tab == MainTab::Plugin { Vec::new() } else { ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect()) };
        // Í klippiflipanum fara myndbönd á tímalínuna og hljóðskrár á tónlistarrásina.
        // Klippiverkefni (.rnedit) dregið inn: opnað í klippiflipanum.
        if let Some(p) = dropped.iter().find(|f| is_edit_project(f)).cloned() {
            self.set_tab(MainTab::Edit);
            self.editor_mut().request(crate::cutline::app::Pending::Open(Some(p)));
            return;
        }
        let used_by_edit = self.main_tab == MainTab::Edit && dropped.iter().any(|f| is_editor_media(f));
        if used_by_edit {
            self.add_to_editor(dropped.clone());
        }
        if let Some(p) = dropped.first().filter(|_| !used_by_edit) {
            let s = p.display().to_string();
            self.settings.show_library = true;
            self.go_to_input(ctx, &s);
        }
        // (lesið í hverjum ramma svo „var niðri“ haldist rétt; bara þegar glugginn er virkur)
        let win_ctrl_v = crate::clip::ctrl_v_pressed() && ctx.input(|i| i.focused);
        if ctx.wants_keyboard_input() || self.pending_text.is_some() {
            return;
        }
        // Afrita / líma skrár við Explorer/Finder: í Rýna, eða í klippiflipanum þegar músin er
        // yfir safninu (annars eru Ctrl+C/V klippur á tímalínunni eins og áður).
        let over_lib = ctx.pointer_hover_pos().zip(self.lib_rect).map(|(p, r)| r.contains(p)).unwrap_or(false);
        let files_here = self.main_tab == MainTab::Review || over_lib;
        if files_here && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) {
            let sel = self.copy_selection();
            if !sel.is_empty() {
                self.copy_files_to_clipboard(&sel);
                ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Copy)));
            }
        }
        let paste_cmd = win_ctrl_v || ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Paste(_))));
        if files_here && paste_cmd && self.paste_files_into(ctx, None) {
            // skrár voru á klippiborðinu: ekki líka líma texta / klippur
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
        }
        // Ctrl+V hvar sem er (utan textareita): líma slóð og fara þangað.
        let pasted = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(s) => Some(s.clone()),
                _ => None,
            })
        });
        if let Some(text) = pasted {
            let looks_like_path = text.contains('\\') || text.contains('/') || text.contains(':');
            if looks_like_path && text.trim().lines().count() <= 1 {
                self.settings.show_library = true;
                self.address = crate::library::clean_pasted(&text);
                self.go_to_input(ctx, &text);
            }
        }
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));

        // Safnið: eins og í Explorer/Finder.
        if pressed(Modifiers::ALT, Key::ArrowLeft) {
            self.go_back(ctx);
        }
        if pressed(Modifiers::ALT, Key::ArrowRight) {
            self.go_forward(ctx);
        }
        if pressed(Modifiers::ALT, Key::ArrowUp) || pressed(Modifiers::COMMAND, Key::ArrowUp) {
            self.go_up(ctx);
        }
        // Finder: Cmd+[ og Cmd+] fyrir til baka / áfram.
        if pressed(Modifiers::COMMAND, Key::OpenBracket) {
            self.go_back(ctx);
        }
        if pressed(Modifiers::COMMAND, Key::CloseBracket) {
            self.go_forward(ctx);
        }
        if pressed(Modifiers::ALT, Key::D) {
            self.settings.show_library = true;
            self.focus_address = true;
        }
        if pressed(Modifiers::COMMAND, Key::Num1) {
            self.set_tab(MainTab::Review);
        }
        if pressed(Modifiers::COMMAND, Key::Num2) {
            self.set_tab(MainTab::Edit);
        }
        if self.main_tab == MainTab::Edit {
            self.editor_mut().shortcuts(ctx);
            return;
        }
        // flipi viðbótar: lyklarnir eru hennar (nema safnið hér að ofan)
        if self.main_tab == MainTab::Plugin {
            return;
        }

        if pressed(ctrl_shift, Key::E) {
            if let Some(p) = self.player.as_ref().map(|p| p.info.path.clone()) {
                self.open_compress_dialog(&p, ctx);
            }
        }
        if pressed(ctrl_shift, Key::Z) {
            self.do_undo(true);
        }
        if pressed(Modifiers::COMMAND, Key::Z) {
            self.do_undo(false);
        }
        if pressed(ctrl_shift, Key::O) {
            self.settings.play_mode = PlayMode::Once;
        }
        if pressed(ctrl_shift, Key::L) {
            self.settings.show_library = !self.settings.show_library;
        }
        if pressed(Modifiers::COMMAND, Key::L) {
            self.settings.play_mode = PlayMode::Loop;
        }
        if pressed(Modifiers::COMMAND, Key::P) {
            self.settings.play_mode = PlayMode::PingPong;
        }
        if pressed(Modifiers::COMMAND, Key::T) {
            self.settings.time_display = next_time_display(self.settings.time_display);
        }
        if pressed(Modifiers::COMMAND, Key::N) {
            self.settings.show_notes = !self.settings.show_notes;
        }
        if pressed(Modifiers::COMMAND, Key::E) {
            self.clear_frame();
        }
        if pressed(Modifiers::COMMAND, Key::F) {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }
        if pressed(Modifiers::COMMAND, Key::ArrowRight) {
            self.jump_marked(true);
        }
        if pressed(Modifiers::COMMAND, Key::ArrowLeft) {
            self.jump_marked(false);
        }
        if pressed(Modifiers::COMMAND, Key::Num4) {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }
        if pressed(Modifiers::COMMAND, Key::O) {
            self.open_file_dialog();
        }
        let tool_keys = [
            (Key::Num1, Tool::Brush),
            (Key::Num2, Tool::Arrow),
            (Key::Num3, Tool::Circle),
            (Key::Num4, Tool::Square),
            (Key::Num5, Tool::Eraser),
            (Key::Num6, Tool::Text),
            (Key::Num9, Tool::Line),
            (Key::Num0, Tool::Laser),
        ];
        for (k, t) in tool_keys {
            if pressed(Modifiers::ALT, k) {
                self.tool = if self.tool == Some(t) { None } else { Some(t) };
            }
        }
        if pressed(Modifiers::SHIFT, Key::ArrowRight) {
            self.step(10);
        }
        if pressed(Modifiers::SHIFT, Key::ArrowLeft) {
            self.step(-10);
        }
        if pressed(Modifiers::NONE, Key::Space) {
            self.toggle_play();
        }
        if pressed(Modifiers::NONE, Key::ArrowRight) {
            self.step(1);
        }
        if pressed(Modifiers::NONE, Key::ArrowLeft) {
            self.step(-1);
        }
        if pressed(Modifiers::NONE, Key::Home) {
            let lo = self.player.as_ref().map(|p| p.range().0).unwrap_or(0);
            self.seek(lo);
        }
        if pressed(Modifiers::NONE, Key::End) {
            let hi = self.player.as_ref().map(|p| p.range().1).unwrap_or(0);
            self.seek(hi);
        }
        if pressed(Modifiers::NONE, Key::PageDown) {
            self.move_in_library(1);
        }
        if pressed(Modifiers::NONE, Key::PageUp) {
            self.move_in_library(-1);
        }
        if pressed(Modifiers::NONE, Key::Equals) || pressed(Modifiers::NONE, Key::Plus) {
            self.zoom = (self.zoom * 1.25).min(8.0);
        }
        if pressed(Modifiers::NONE, Key::Minus) {
            self.zoom = (self.zoom / 1.25).max(0.25);
        }
        // Delete (eða Cmd+Backspace eins og í Finder): eyða opna/valda myndbandinu – spyr fyrst.
        if (pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::COMMAND, Key::Backspace)) && self.lib_multi.len() > 1 {
            // margar valdar: spurt einu sinni fyrir þær allar
            self.delete_many = Some(self.lib_multi.clone());
        } else if pressed(Modifiers::NONE, Key::Delete) || pressed(Modifiers::COMMAND, Key::Backspace) {
            let target = self.lib_select.clone().or_else(|| self.player.as_ref().map(|p| p.info.path.clone()));
            match target {
                Some(p) => self.delete_confirm = Some(p),
                None => self.say(crate::i18n::t(
                    "Veldu myndband í safninu fyrst, svo Delete til að eyða því.",
                    "Pick a video in the library first, then Delete to delete it.",
                )),
            }
        }
        if pressed(Modifiers::NONE, Key::Backspace) {
            self.zoom = 1.0;
            self.pan = Vec2::ZERO;
        }
        if pressed(Modifiers::NONE, Key::Escape) {
            if self.fullscreen {
                self.fullscreen = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            } else {
                self.tool = None;
            }
        }
    }

    pub fn open_file_dialog(&mut self) {
        let mut exts: Vec<&str> = crate::media::VIDEO_EXTENSIONS.to_vec();
        exts.extend(crate::metaclean::IMAGE_EXTENSIONS);
        let mut d = rfd::FileDialog::new().add_filter(crate::i18n::t("Myndbönd og myndir", "Videos and pictures"), &exts);
        if let Some(r) = self.browse_root() {
            d = d.set_directory(r);
        }
        if let Some(p) = d.pick_file() {
            self.open_media(&p);
        }
    }

    pub fn pick_folder(&mut self, ctx: &egui::Context) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title(crate::i18n::t("Veldu sameiginlegu myndbandamöppuna", "Choose the shared video folder"))
            .pick_folder()
        {
            self.set_folder(ctx, p.display().to_string());
        }
    }

    pub fn set_folder(&mut self, ctx: &egui::Context, f: String) {
        self.settings.shared_folder = f.trim().to_string();
        self.folder_input = self.settings.shared_folder.clone();
        self.settings.first_run_done = true;
        self.lib_back.clear();
        self.lib_fwd.clear();
        if self.settings.shared_folder.is_empty() {
            return;
        }
        let home = PathBuf::from(&self.settings.shared_folder);
        self.lib_dir = None; // svo navigate opni hana örugglega aftur
        self.navigate(ctx, home, false);
    }

    pub fn reopen_if_renamed(&mut self) {
        let me = self.settings.user_name.clone();
        let path = match &self.player {
            Some(p) if p.review.me != me => p.info.path.clone(),
            _ => return,
        };
        self.open_media(&path);
    }
}

impl RynirApp {
    /// Valdar skrár og möppur í sömu röð og í listanum.
    pub fn selection_in_order(&self) -> Vec<PathBuf> {
        let mut v = self.lib_multi.clone();
        let order = &self.lib_order_prev;
        v.sort_by_key(|p| order.iter().position(|o| o == p).unwrap_or(usize::MAX));
        v
    }

    /// Ctrl/Shift + smellur á möppu eða aðra skrá: bæta við valið, eða velja allt á milli.
    pub fn select_click(&mut self, path: &Path, ctrl: bool, shift: bool) {
        if self.lib_multi.is_empty() {
            // það sem var valið fyrir verður hluti af valinu
            let before = self.lib_file_pick.clone().or_else(|| if self.main_tab == MainTab::Edit { self.edit_pick.clone() } else { self.player.as_ref().map(|p| p.info.path.clone()) });
            if let Some(b) = before.filter(|b| b != path) {
                self.lib_multi.push(b.clone());
                if self.lib_anchor.is_none() {
                    self.lib_anchor = Some(b);
                }
            }
        }
        if shift {
            let order = self.lib_order_prev.clone();
            let anchor = self.lib_anchor.clone().unwrap_or_else(|| path.to_path_buf());
            let range: Vec<PathBuf> = match (order.iter().position(|p| *p == anchor), order.iter().position(|p| p == path)) {
                (Some(a), Some(b)) => order[a.min(b)..=a.max(b)].to_vec(),
                _ => vec![path.to_path_buf()],
            };
            if !ctrl {
                self.lib_multi.clear();
            }
            for p in range {
                if !self.lib_multi.contains(&p) {
                    self.lib_multi.push(p);
                }
            }
        } else if let Some(i) = self.lib_multi.iter().position(|p| p == path) {
            self.lib_multi.remove(i);
            self.lib_anchor = Some(path.to_path_buf());
        } else {
            self.lib_multi.push(path.to_path_buf());
            self.lib_anchor = Some(path.to_path_buf());
        }
        self.lib_file_pick = None;
    }

    /// „Gera zip-skrá“: ein .zip í möppunni með öllu sem var valið (í bakgrunni).
    pub fn make_zip(&mut self, ctx: &egui::Context, items: Vec<PathBuf>) {
        let Some(base) = items.first().and_then(|p| p.parent()).map(Path::to_path_buf) else { return };
        if self.file_job_rx.is_some() {
            self.say(crate::i18n::t("Bíddu, verið er að klára fyrri aðgerð.", "Wait, the previous job is still running."));
            return;
        }
        let stem = if items.len() == 1 {
            let p = &items[0];
            if p.is_dir() { p.file_name() } else { p.file_stem() }.map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "safn".into())
        } else {
            base.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "safn".into())
        };
        let out = crate::ziputil::unique(&base, &stem, "zip");
        let name = out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        self.say(crate::tf!("Bý til {name}…", "Making {name}…"));
        let (tx, rx) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let r = crate::ziputil::make_zip(&items, &base, &out).map(|n| crate::tf!("{name} tilbúin ({n} skrár)", "{name} is ready ({n} files)"));
            let _ = tx.send(r);
            c.request_repaint();
        });
        self.file_job_rx = Some(rx);
        self.lib_multi.clear();
    }

    /// Tvísmellt á zip-skrá: spurt hvert á að afpakka hana, svo afpakkað í bakgrunni.
    pub fn unzip_ask(&mut self, ctx: &egui::Context, zip: &Path) {
        if self.file_job_rx.is_some() {
            self.say(crate::i18n::t("Bíddu, verið er að klára fyrri aðgerð.", "Wait, the previous job is still running."));
            return;
        }
        let mut d = rfd::FileDialog::new().set_title(crate::tf!(
            "Hvert á að afpakka {}?",
            "Where should {} be extracted?",
            zip.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
        ));
        if let Some(dir) = zip.parent().filter(|d| d.is_dir()) {
            d = d.set_directory(dir);
        }
        let Some(dest) = d.pick_folder() else { return };
        let (tx, rx) = channel();
        let c = ctx.clone();
        let zip = zip.to_path_buf();
        self.say(crate::i18n::t("Afpakka…", "Extracting…"));
        std::thread::spawn(move || {
            let r = crate::ziputil::extract(&zip, &dest).map(|n| crate::tf!("{n} skrár afpakkaðar í {}", "{n} files extracted to {}", dest.display()));
            let _ = tx.send(r);
            c.request_repaint();
        });
        self.file_job_rx = Some(rx);
    }

    /// Það sem Ctrl/Cmd+C í safninu afritar: allar valdar skrár, eða valin mappa/skrá, eða
    /// myndbandið sem er opið (valið í klippiflipanum).
    pub fn copy_selection(&self) -> Vec<PathBuf> {
        if !self.lib_multi.is_empty() {
            let mut v = self.lib_multi.clone();
            let order = &self.lib_order_prev;
            v.sort_by_key(|p| order.iter().position(|o| o == p).unwrap_or(usize::MAX));
            return v;
        }
        if let Some(f) = self.lib_file_pick.clone() {
            return vec![f];
        }
        let cur = if self.main_tab == MainTab::Edit { self.edit_pick.clone() } else { self.player.as_ref().map(|p| p.info.path.clone()) };
        cur.into_iter().collect()
    }

    /// Setur skrárnar á klippiborðið (má líma þær í Explorer/Finder).
    pub fn copy_files_to_clipboard(&mut self, paths: &[PathBuf]) {
        if paths.is_empty() {
            return;
        }
        match crate::clip::copy_files(paths) {
            Ok(()) => {
                let n = paths.len();
                let msg = if n == 1 {
                    crate::tf!("{} afrituð – límdu hana í {}", "{} copied – paste it in {}", paths[0].file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), crate::browser::file_manager())
                } else {
                    crate::tf!("{n} skrár afritaðar – límdu þær í {}", "{n} files copied – paste them in {}", crate::browser::file_manager())
                };
                self.say(msg);
            }
            Err(e) => self.say(crate::tf!("Ekki tókst að afrita: {e}", "Couldn't copy: {e}")),
        }
    }

    /// Límir skrár af klippiborðinu (afritaðar í Explorer/Finder) inn í `dir`.
    /// Skilar `false` ef engar skrár voru á klippiborðinu.
    pub fn paste_files_into(&mut self, ctx: &egui::Context, dir: Option<PathBuf>) -> bool {
        let files = crate::clip::clipboard_files();
        if files.is_empty() {
            return false;
        }
        let Some(dir) = dir.or_else(|| self.browse_root()).filter(|d| !crate::drives::is_computer(d) && d.is_dir()) else {
            self.say(crate::i18n::t("Opnaðu fyrst möppu í safninu til að líma skrárnar í.", "First open a folder in the library to paste the files into."));
            return true;
        };
        if self.paste_rx.is_some() {
            self.say(crate::i18n::t("Bíddu, enn er verið að líma.", "Wait, still pasting."));
            return true;
        }
        let n = files.len();
        self.say(if n == 1 { crate::i18n::t("Límir skrá…", "Pasting file…").to_string() } else { crate::tf!("Límir {n} skrár…", "Pasting {n} files…") });
        let (tx, rx) = channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::clip::paste_into(&files, &dir));
            c.request_repaint();
        });
        self.paste_rx = Some(rx);
        true
    }

    /// Skrárnar sem fylgja þegar gripið er í `grabbed`: allar valdar skrár ef hún er ein
    /// þeirra (Ctrl/Shift + smellur), annars bara hún. Í sömu röð og í listanum.
    pub fn drag_selection(&self, grabbed: &Path) -> Vec<PathBuf> {
        if self.lib_multi.len() > 1 && self.lib_multi.iter().any(|p| p == grabbed) {
            let mut v = self.lib_multi.clone();
            let order = &self.lib_order_prev;
            v.sort_by_key(|p| order.iter().position(|o| o == p).unwrap_or(usize::MAX));
            v
        } else {
            vec![grabbed.to_path_buf()]
        }
    }

    /// Byrjar drátt á skrám út úr glugganum með dráttarkerfi stýrikerfisins.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    fn start_os_drag(&mut self, frame: &eframe::Frame, paths: Vec<PathBuf>) {
        let done = self.drag_done.clone();
        let finish = |ok: bool| {
            let _ = ok;
            done.store(true, std::sync::atomic::Ordering::SeqCst);
        };

        #[cfg(windows)]
        {
            // Slóðin er notuð eins og hún birtist (t.d. Y:\…). Ef hún er breytt í \\netþjónn\…
            // getur skel Windows ekki alltaf undirbúið hana (gerðist á netdrifum).
            let paths: Vec<PathBuf> = paths
                .into_iter()
                .map(|path| {
                    let path = std::path::absolute(&path).unwrap_or(path);
                    let s = path.display().to_string();
                    match s.strip_prefix(r"\\?\UNC\") {
                        Some(rest) => PathBuf::from(format!(r"\\{rest}")),
                        None => PathBuf::from(s.strip_prefix(r"\\?\").unwrap_or(&s)),
                    }
                })
                .collect();
            // Prófun án músar: aðeins undirbúa dráttinn (aldrei sleppa skrá neins staðar).
            if let Ok(out) = std::env::var("RYNIR_TEST_DRAG_OUT") {
                let r = win_drag::prepare(&paths).map(|d| win_drag::file_count(&d));
                let names: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
                let _ = std::fs::write(out, format!("{}\n{:?}\n", names.join("\n"), r));
                finish(r.is_ok());
                return;
            }
            // Á meðan dregið er keyrir Windows eigin skilaboðalykkju; þá er WM_PAINT gleypt
            // svo glugginn biðji ekki endalaust um að teikna sig aftur.
            let _guard = win_drag::PaintGuard::new(frame);
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| win_drag::shell_drag(frame, &paths)));
            let ok = matches!(r, Ok(Ok(())));
            if !ok {
                let why = match r {
                    Ok(Err(e)) => e,
                    _ => "óvænt villa".to_string(),
                };
                self.toast(
                    crate::tf!("Ekki tókst að draga skrána: {why}", "Couldn't drag the file: {why}"),
                    true,
                    None,
                );
            }
            finish(ok);
        }

        #[cfg(target_os = "macos")]
        {
            let paths: Vec<PathBuf> = paths.into_iter().map(|p| std::fs::canonicalize(&p).unwrap_or(p)).collect();
            let d2 = done.clone();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                drag::start_drag(
                    frame,
                    drag::DragItem::Files(paths),
                    drag::Image::Raw(drag_icon_png()),
                    move |_result, _pos| d2.store(true, std::sync::atomic::Ordering::SeqCst),
                    drag::Options::default(),
                )
            }));
            if !matches!(r, Ok(Ok(()))) {
                finish(false);
            }
        }
    }
}

#[cfg(windows)]
pub(crate) mod win_drag {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{InvalidateRect, ValidateRect};
    use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

    const WM_PAINT: u32 = 0x000F;
    const SUBCLASS_ID: usize = 0x524E_4452;

    unsafe extern "system" fn swallow_paint(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM, _id: usize, _data: usize) -> LRESULT {
        if msg == WM_PAINT {
            ValidateRect(hwnd, std::ptr::null());
            return 0;
        }
        DefSubclassProc(hwnd, msg, w, l)
    }

    /// Býr til gagnahlut skeljarinnar fyrir skrárnar (sama og Explorer notar þegar ein eða
    /// fleiri skrár eru dregnar).
    pub fn prepare(paths: &[std::path::PathBuf]) -> Result<windows::Win32::System::Com::IDataObject, String> {
        use windows::core::{HSTRING, PCWSTR};
        use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IDataObject};
        use windows::Win32::System::Ole::OleInitialize;
        use windows::Win32::UI::Shell::Common::ITEMIDLIST;
        use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, IShellItemArray, SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists, SHParseDisplayName};
        unsafe {
            // Venjulega þegar gert af winit; S_FALSE ef svo er.
            let _ = OleInitialize(None);
            if paths.len() == 1 {
                let path = &paths[0];
                let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None::<&IBindCtx>)
                    .map_err(|e| format!("{} ({})", e.message(), path.display()))?;
                return item.BindToHandler::<_, IDataObject>(None::<&IBindCtx>, &BHID_DataObject).map_err(|e| e.message().to_string());
            }
            // Margar skrár: ein „IDList“ á hverja, saman í fylki sem skelin gerir gagnahlut úr.
            let mut pidls: Vec<*mut ITEMIDLIST> = Vec::with_capacity(paths.len());
            let mut err = None;
            for p in paths {
                let name = HSTRING::from(p.as_os_str());
                let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
                match SHParseDisplayName(PCWSTR(name.as_ptr()), None::<&IBindCtx>, &mut pidl, 0, None) {
                    Ok(()) if !pidl.is_null() => pidls.push(pidl),
                    Ok(()) => {}
                    Err(e) => {
                        err = Some(format!("{} ({})", e.message(), p.display()));
                        break;
                    }
                }
            }
            let result = match err {
                Some(e) => Err(e),
                None => {
                    let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const ITEMIDLIST).collect();
                    SHCreateShellItemArrayFromIDLists(&list)
                        .and_then(|arr: IShellItemArray| arr.BindToHandler::<_, IDataObject>(None::<&IBindCtx>, &BHID_DataObject))
                        .map_err(|e| e.message().to_string())
                }
            };
            for p in pidls {
                CoTaskMemFree(Some(p as *const core::ffi::c_void));
            }
            result
        }
    }

    /// Hve margar skrár gagnahluturinn ber (eins og Explorer les þær, CF_HDROP). Fyrir prófun.
    pub fn file_count(data: &windows::Win32::System::Com::IDataObject) -> u32 {
        use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
        use windows::Win32::System::Ole::ReleaseStgMedium;
        use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
        const CF_HDROP: u16 = 15;
        let fmt = FORMATETC { cfFormat: CF_HDROP, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        unsafe {
            let Ok(mut med) = data.GetData(&fmt) else { return 0 };
            let n = DragQueryFileW(HDROP(med.u.hGlobal.0), u32::MAX, None);
            ReleaseStgMedium(&mut med);
            n
        }
    }

    /// Dregur skrárnar út með dráttarkerfi skeljarinnar. Aðeins afritun eða flýtileið er
    /// leyfð, svo skrárnar geta aldrei færst af sameiginlega drifinu.
    pub fn shell_drag(frame: &eframe::Frame, paths: &[std::path::PathBuf]) -> Result<(), String> {
        use windows::Win32::Foundation::HWND as WHWND;
        use windows::Win32::System::Ole::{IDropSource, DROPEFFECT_COPY, DROPEFFECT_LINK};
        use windows::Win32::UI::Shell::SHDoDragDrop;
        let data = prepare(paths)?;
        let RawWindowHandle::Win32(h) = frame.window_handle().map_err(|e| e.to_string())?.as_raw() else {
            return Err("no window".into());
        };
        let hwnd = WHWND(h.hwnd.get() as *mut core::ffi::c_void);
        unsafe {
            SHDoDragDrop(hwnd, &data, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_LINK)
                .map(|_| ())
                .map_err(|e| e.message().to_string())
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn several_files_go_out_together() {
            let dir = std::env::temp_dir().join(format!("rn-drag-test-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let files: Vec<std::path::PathBuf> = ["a.mp4", "b.mov", "c.png"].iter().map(|n| dir.join(n)).collect();
            for f in &files {
                std::fs::write(f, b"x").unwrap();
            }
            let all = super::prepare(&files).expect("data object for three files");
            assert_eq!(super::file_count(&all), 3, "Explorer must receive all three files");
            let one = super::prepare(&files[..1]).expect("data object for one file");
            assert_eq!(super::file_count(&one), 1);
            for f in &files {
                let _ = std::fs::remove_file(f);
            }
            let _ = std::fs::remove_dir(&dir);
        }
    }

    /// Gleypir WM_PAINT á meðan hann lifir.
    pub struct PaintGuard(HWND);

    impl PaintGuard {
        pub fn new(frame: &eframe::Frame) -> Option<PaintGuard> {
            let RawWindowHandle::Win32(h) = frame.window_handle().ok()?.as_raw() else { return None };
            let hwnd = h.hwnd.get() as HWND;
            let ok = unsafe { SetWindowSubclass(hwnd, Some(swallow_paint), SUBCLASS_ID, 0) };
            (ok != 0).then_some(PaintGuard(hwnd))
        }
    }

    impl Drop for PaintGuard {
        fn drop(&mut self) {
            unsafe {
                RemoveWindowSubclass(self.0, Some(swallow_paint), SUBCLASS_ID);
                InvalidateRect(self.0, std::ptr::null(), 0);
            }
        }
    }
}

/// Lítil mynd sem fylgir bendlinum meðan dregið er (blár spilunarþríhyrningur á dökku).
#[cfg(target_os = "macos")]
fn drag_icon_png() -> Vec<u8> {
    static PNG: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    PNG.get_or_init(|| {
        let n = 48u32;
        let mut img = image::RgbaImage::new(n, n);
        for y in 0..n {
            for x in 0..n {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let inside_tri = fx >= 17.0 && fx <= 36.0 && (fy - 24.0).abs() <= (36.0 - fx) * 0.6;
                let c = if inside_tri { [61, 167, 235, 255] } else { [32, 33, 37, 230] };
                img.put_pixel(x, y, image::Rgba(c));
            }
        }
        let mut out = Vec::new();
        let _ = img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png);
        out
    })
    .clone()
}

impl eframe::App for RynirApp {
    /// Eftir drátt út úr glugganum fær egui ekki „músinni sleppt“ (stýrikerfið gleypir það),
    /// svo því er bætt við hér; annars héldi Rýnir að enn væri verið að draga.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        // Prófun: RYNIR_TEST_MOUSE_DRAG="x1,y1>x2,y2@3000ms" dregur með músinni frá einum stað á annan.
        if let Ok(spec) = std::env::var("RYNIR_TEST_MOUSE_DRAG") {
            static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            let started = *START.get_or_init(Instant::now);
            let parse = |s: &str| -> Option<egui::Pos2> {
                let (x, y) = s.split_once(',')?;
                Some(egui::Pos2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
            };
            if let Some((path, at)) = spec.split_once('@') {
                let ms = at.trim().trim_end_matches("ms").parse::<u64>().unwrap_or(3000);
                if let (Some((a, b)), true) = (path.split_once('>'), started.elapsed() >= Duration::from_millis(ms)) {
                    if let (Some(a), Some(b)) = (parse(a), parse(b)) {
                        let step = self.test_click_steps.entry(9999).or_insert(0);
                        let btn = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
                        let mut holding = false;
                        match *step {
                            0 => raw.events.push(egui::Event::PointerMoved(a)),
                            1 => raw.events.push(btn(a, true)),
                            2..=13 => {
                                let t = (*step - 1) as f32 / 12.0;
                                raw.events.push(egui::Event::PointerMoved(a + (b - a) * t));
                            }
                            14 | 15 => raw.events.push(egui::Event::PointerMoved(b)),
                            16 => {
                                // RYNIR_TEST_MOUSE_HOLD_MS: halda músinni niðri á endastað svo lengi.
                                static HOLD: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
                                let held = HOLD.get_or_init(Instant::now).elapsed();
                                let hold_ms = std::env::var("RYNIR_TEST_MOUSE_HOLD_MS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
                                if held < Duration::from_millis(hold_ms) {
                                    raw.events.push(egui::Event::PointerMoved(b));
                                    holding = true;
                                } else {
                                    raw.events.push(btn(b, false));
                                }
                            }
                            _ => {}
                        }
                        if holding {
                            _ctx.request_repaint();
                        } else if *step <= 16 {
                            *step += 1;
                            _ctx.request_repaint();
                        }
                    }
                } else {
                    _ctx.request_repaint_after(Duration::from_millis(50));
                }
            }
        }
        // Prófun: RYNIR_TEST_WHEEL="x,y,línur@3000ms" snýr skrunhjólinu með Alt niðri á þessum stað.
        if let Ok(spec) = std::env::var("RYNIR_TEST_WHEEL") {
            static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            let started = *START.get_or_init(Instant::now);
            if let Some((what, at)) = spec.split_once('@') {
                let ms = at.trim().trim_end_matches("ms").parse::<u64>().unwrap_or(3000);
                let v: Vec<f32> = what.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                if v.len() == 3 && started.elapsed() >= Duration::from_millis(ms) && !DONE.swap(true, std::sync::atomic::Ordering::Relaxed) {
                    let alt = egui::Modifiers { alt: true, ..Default::default() };
                    raw.modifiers = alt;
                    raw.events.push(egui::Event::PointerMoved(egui::Pos2::new(v[0], v[1])));
                    raw.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::Vec2::new(0.0, v[2]), modifiers: alt });
                } else if !DONE.load(std::sync::atomic::Ordering::Relaxed) {
                    _ctx.request_repaint_after(Duration::from_millis(50));
                }
            }
        }
        // Prófun: RYNIR_TEST_KEYS="Delete@100;Escape@140" ýtir á lykla í þessum römmum.
        if let Ok(spec) = std::env::var("RYNIR_TEST_KEYS") {
            let f = self.frame_count + 1;
            for k in spec.split(';') {
                let Some((name, at)) = k.split_once('@') else { continue };
                let (Some(key), Ok(at)) = (egui::Key::from_name(name.trim()), at.trim().parse::<u64>()) else { continue };
                if f == at || f == at + 1 {
                    raw.events.push(egui::Event::Key { key, physical_key: None, pressed: f == at, repeat: false, modifiers: Default::default() });
                }
            }
        }
        // Prófun: RYNIR_TEST_CLICKS="x,y@rammi;x,y@rammi" smellir á þessa staði (músin færð í
        // rammanum á undan, ýtt niður í rammanum og sleppt í þeim næsta).
        // „x,y@3500ms“ = smellt þegar 3,5 sekúndur eru liðnar (óháð því hve hratt er teiknað).
        if let Ok(spec) = std::env::var("RYNIR_TEST_CLICKS") {
            static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            let started = *START.get_or_init(Instant::now);
            let f = self.frame_count + 1;
            for (ci, c) in spec.split(';').enumerate() {
                // „R“ á undan = hægrismellur, „B“/„F“ = hliðarhnappar músarinnar (til baka/áfram)
                let c = c.trim();
                // „S“ / „C“ á undan = Shift / Ctrl haldið niðri
                let (c, mods) = if let Some(rest) = c.strip_prefix('S') {
                    (rest, egui::Modifiers::SHIFT)
                } else if let Some(rest) = c.strip_prefix('C') {
                    (rest, egui::Modifiers::COMMAND)
                } else {
                    (c, egui::Modifiers::NONE)
                };
                let (c, which) = if let Some(rest) = c.strip_prefix('R') {
                    (rest, egui::PointerButton::Secondary)
                } else if let Some(rest) = c.strip_prefix('B') {
                    (rest, egui::PointerButton::Extra1)
                } else if let Some(rest) = c.strip_prefix('F') {
                    (rest, egui::PointerButton::Extra2)
                } else {
                    (c, egui::PointerButton::Primary)
                };
                let Some((xy, at)) = c.split_once('@') else { continue };
                let Some((x, y)) = xy.split_once(',') else { continue };
                let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>()) else { continue };
                let pos = egui::Pos2::new(x, y);
                let button = |pressed| egui::Event::PointerButton { pos, button: which, pressed, modifiers: mods };
                if let Some(ms) = at.trim().strip_suffix("ms").and_then(|m| m.parse::<u64>().ok()) {
                    _ctx.request_repaint_after(Duration::from_millis(50));
                    if started.elapsed() < Duration::from_millis(ms) {
                        continue;
                    }
                    let step = self.test_click_steps.entry(ci).or_insert(0);
                    match *step {
                        0 => raw.events.push(egui::Event::PointerMoved(pos)),
                        1 => {
                            raw.modifiers = mods;
                            raw.events.push(egui::Event::PointerMoved(pos));
                            raw.events.push(button(true));
                        }
                        2 => {
                            raw.modifiers = mods;
                            raw.events.push(button(false));
                        }
                        _ => {}
                    }
                    *step = (*step + 1).min(3);
                    continue;
                }
                let Ok(at) = at.trim().parse::<u64>() else { continue };
                if f + 1 == at {
                    raw.events.push(egui::Event::PointerMoved(pos));
                } else if f == at {
                    raw.events.push(egui::Event::PointerMoved(pos));
                    raw.events.push(button(true));
                } else if f == at + 1 {
                    raw.events.push(button(false));
                }
            }
        }
        // Prófun: RYNIR_TEST_DROP=<myndband> sleppir myndbandi á tímalínuna (rammar 40–42).
        if std::env::var_os("RYNIR_TEST_DROP").is_some() && (40..=42).contains(&(self.frame_count + 1)) {
            let r = raw.screen_rect.unwrap_or(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1440.0, 880.0)));
            let pos = egui::Pos2::new(r.left() + r.width() * 0.6, r.bottom() - 70.0);
            raw.events.push(egui::Event::PointerMoved(pos));
            if self.frame_count + 1 == 42 {
                raw.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                });
            }
        }
        if self.drag_done.swap(false, std::sync::atomic::Ordering::SeqCst) {
            raw.events.push(egui::Event::PointerButton {
                pos: egui::Pos2::new(-10.0, -10.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Default::default(),
            });
            raw.events.push(egui::Event::PointerGone);
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.frame_count += 1;
        // Prófun: RYNIR_TEST_DRAG=<skrá> byrjar drátt sjálfkrafa í ramma 30 (án músar).
        if self.frame_count == 1 && std::env::var_os("RYNIR_TEST_HELP").is_some() {
            self.show_help = true;
        }
        if self.frame_count == 40 {
            if let Some(p) = std::env::var_os("RYNIR_TEST_DROP") {
                egui::DragAndDrop::set_payload(ctx, crate::edit::LibDrag(PathBuf::from(p)));
            }
        }
        if self.frame_count == 30 {
            // (fleiri skrár aðskildar með „|“)
            if let Some(p) = std::env::var("RYNIR_TEST_DRAG").ok() {
                self.pending_drag = Some(p.split('|').map(PathBuf::from).collect());
            }
        }
        if let Some(paths) = self.pending_drag.take().filter(|p| !p.is_empty()) {
            #[cfg(any(target_os = "macos", target_os = "windows"))]
            self.start_os_drag(_frame, paths);
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            let _ = paths;
            ctx.request_repaint();
        }

        // Niðurstöður úr bakgrunnsþráðum.
        crate::i18n::set(self.settings.language);
        while let Ok((dir, subs)) = self.tree_rx.try_recv() {
            self.tree_children.insert(dir, Some(subs));
        }
        let listed = self.list_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(l) = listed {
            self.list_rx = None;
            if Some(&l.dir) == self.browse_root().as_ref() {
                self.listing = Some(l);
            }
        }
        let scanned = self.lib_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(scan) = scanned {
            self.lib_rx = None;
            self.apply_scan(ctx, scan);
        }
        while let Ok((path, img)) = self.thumb_rx.try_recv() {
            let tex = img.map(|i| {
                ctx.load_texture(
                    format!("thumb:{}", path.display()),
                    egui::ColorImage::from_rgba_unmultiplied([i.w as usize, i.h as usize], &i.rgba),
                    egui::TextureOptions::LINEAR,
                )
            });
            self.thumbs.insert(path, tex);
        }
        let export_done = self.export_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(r) = export_done {
            self.export_rx = None;
            match r {
                Ok((n, path)) => {
                    self.say(crate::tf!("Breytingalisti vistaður ({n} atriði): {}", "Change list saved ({n} items): {}", path.display()));
                    crate::media::open_in_system(&path);
                }
                Err(e) => self.say(e),
            }
        }

        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Q)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // Lokað með óvistaðri klippingu: spyrja fyrst hvort eigi að vista.
        if ctx.input(|i| i.viewport().close_requested()) && self.screenshot.is_none() {
            let mut cancel = false;
            if let Some(ed) = &mut self.editor {
                if !ed.close_ok && ed.compute_dirty() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    ed.request(crate::cutline::app::Pending::Close);
                    cancel = true;
                    self.set_tab(MainTab::Edit);
                } else {
                    ed.autosave_now();
                }
            }
            // Uppfærsla bíður: setja hana upp um leið og ReelNotes lokast.
            if !cancel {
                if let Some(f) = self.update_install.take() {
                    if let Err(e) = crate::updater::install(&f) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                        cancel = true;
                        self.updater.stage = crate::updater::Stage::Failed(e);
                        self.updater.open = true;
                        if let Some(ed) = &mut self.editor {
                            ed.close_ok = false;
                            ed.close_sent = false;
                        }
                    }
                }
            }
            if !cancel {
                // vista stillingar strax (t.d. lesin ping) áður en glugginn lokast
                Settings::save_json(&self.settings.to_json());
                self.plugins.host_closing();
                self.plugins.save_tabs();
                crate::ping::os_cleanup();
                if let Some(l) = &self.lan {
                    l.bye();
                }
            }
        }
        // hakið fyrir skjákortið er líka í útflutningsglugganum: geyma valið í stillingunum
        self.settings.gpu = crate::hw::enabled();
        // Viðbætur: sameiginlega mappan lesin einu sinni (viðbætur í boði) og skilaboð afgreidd
        if self.screenshot.is_none() {
            let root = self.shared_root();
            let me = self.settings.user_name.clone();
            self.plugins.scan_shared_once(root, &me, ctx);
        }
        self.plugin_messages(ctx);
        // Mac: skrár úr Finder („Opna með → ReelNotes“): mappan opnast í safninu og skráin líka
        #[cfg(target_os = "macos")]
        {
            crate::mac_open::set_ctx(ctx);
            for p in crate::mac_open::take() {
                if is_edit_project(&p) {
                    self.main_tab = MainTab::Edit;
                    self.editor_mut().open_project_at(Some(p));
                } else if p.is_file() {
                    // eins og á Windows: spilarinn (forskoðunarglugginn) opnast með skránni
                    self.open_preview(&p);
                } else {
                    let s = p.display().to_string();
                    self.go_to_input(ctx, &s);
                }
            }
        }
        let mut web_got: Vec<PathBuf> = Vec::new();
        if let Some(ed) = &mut self.editor {
            // ffmpeg sem fannst (eða var valið í Stillingum síðar) gildir líka í klippiflipanum
            if let Some(t) = &self.tools {
                crate::cutline::media::set_tools(t.ffmpeg.clone(), t.ffprobe.clone());
            }
            let root = self.settings.shared_folder.trim();
            ed.shared_root = (!root.is_empty()).then(|| PathBuf::from(root));
            ed.default_dir = self.lib_dir.clone().filter(|d| !crate::drives::is_computer(d));
            // Vefmyndbönd halda áfram þótt annar flipi sé opinn; nýjar skrár birtast í safninu.
            ed.web.poll(ctx);
            web_got = std::mem::take(&mut ed.web.finished);
            // „Vista“ eða „Ekki vista“ valið í lokaspurningunni: loka núna.
            if ed.close_ok && !ed.close_sent {
                ed.close_sent = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if !web_got.is_empty() {
            let n = web_got.len();
            self.say(if n == 1 { crate::i18n::t("Vefmyndband sótt", "Web video downloaded").to_string() } else { crate::tf!("{n} vefmyndbönd sótt", "{n} web videos downloaded") });
            self.list_rx = None;
            self.start_list(ctx);
            self.lib_rx = None;
            self.start_scan(ctx);
        }
        // Myndband úr safninu dregið út fyrir gluggann í klippiflipanum: afhent stýrikerfinu.
        if egui::DragAndDrop::has_payload_of_type::<crate::edit::LibDrag>(ctx) {
            let outside = ctx.input(|i| {
                let r = i.screen_rect();
                i.pointer.latest_pos().map(|p| !r.shrink(2.0).contains(p)).unwrap_or(false) && i.pointer.primary_down()
            });
            if outside {
                if let Some(d) = egui::DragAndDrop::take_payload::<crate::edit::LibDrag>(ctx) {
                    self.pending_drag = Some(self.drag_selection(&d.0));
                }
            }
        }
        // Hliðarhnappar músarinnar (til baka / áfram) gera það sama og örvarnar í safninu.
        let (mouse_back, mouse_fwd) = ctx.input(|i| (i.pointer.button_pressed(egui::PointerButton::Extra1), i.pointer.button_pressed(egui::PointerButton::Extra2)));
        if mouse_back {
            self.go_back(ctx);
        }
        if mouse_fwd {
            self.go_forward(ctx);
        }
        self.handle_keys(ctx);
        self.poll_pings(ctx);
        self.poll_lan(ctx);
        self.poll_moves(ctx);
        self.poll_tracks();
        // rásir / texti á leiðinni: teikna aftur þegar það berst
        if self.tracks_rx.is_some() || self.cues_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        if let Some(r) = self.updater.poll() {
            self.toast(crate::tf!("Ný útgáfa af ReelNotes ({}) er komin – Hjálp → Leita að uppfærslum", "A new version of ReelNotes ({}) is available – Help → Check for updates", r.version()), false, None);
        }
        if self.updater.busy() {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        // Niðurhali lokið: setja upp og endurræsa strax, án frekari spurninga (nema um óvistaða klippingu).
        if self.updater.install_when_ready && self.update_install.is_none() {
            if let crate::updater::Stage::Ready(_, p) = &self.updater.stage {
                self.updater.install_when_ready = false;
                self.update_install = Some(p.clone());
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        self.tick(ctx);
        if self.main_tab != MainTab::Edit {
            if let Some(ed) = &mut self.editor {
                ed.background(ctx);
            }
        }
        self.pump_compress(ctx);
        // Zip-skrá búin til eða afpökkuð: segja frá og sýna útkomuna í safninu.
        if let Some(r) = self.file_job_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.file_job_rx = None;
            match r {
                Ok(msg) => {
                    self.say(msg);
                    self.list_rx = None;
                    self.start_list(ctx);
                    self.lib_rx = None;
                    self.start_scan(ctx);
                    let known: Vec<PathBuf> = self.tree_children.keys().cloned().collect();
                    for d in known {
                        self.tree_request(ctx, &d, true);
                    }
                }
                Err(e) => self.toast(crate::tf!("Tókst ekki: {e}", "Didn't work: {e}"), true, None),
            }
        } else if self.file_job_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        // Skrár límdar úr Explorer/Finder: segja frá og sýna þær í safninu.
        if let Some(r) = self.paste_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.paste_rx = None;
            match r {
                Ok(n) => {
                    self.say(if n == 1 { crate::i18n::t("1 skrá límd inn", "1 file pasted").to_string() } else { crate::tf!("{n} skrár límdar inn", "{n} files pasted") });
                    self.list_rx = None;
                    self.start_list(ctx);
                    self.lib_rx = None;
                    self.start_scan(ctx);
                }
                Err(e) => self.toast(crate::tf!("Ekki tókst að líma: {e}", "Couldn't paste: {e}"), true, None),
            }
        } else if self.paste_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(300));
        }

        crate::ui::draw(self, ctx);

        // Vista stillingar ef þær breyttust.
        if self.settings_check.elapsed() > Duration::from_secs(1) && self.screenshot.is_none() {
            self.settings_check = Instant::now();
            let j = self.settings.to_json();
            if j != self.saved_settings {
                Settings::save_json(&j);
                self.saved_settings = j;
            }
        }

        // --screenshot <skrá>: teikna um 120 ramma, vista mynd og loka.
        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            // Án vsync teiknast rammarnir hratt, svo líka er beðið í a.m.k. 2 s og eftir að
            // opna myndbandið birtist (í mesta lagi 20 s).
            static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
            let waited = START.get_or_init(Instant::now).elapsed();
            let video_ready = self.player.as_ref().map_or(true, |p| p.texture.is_some());
            // Myndatexti í vinnslu (prófun): bíða þar til hann er kominn (í mesta lagi 3 mín.).
            let captions_busy = self.editor.as_ref().map_or(false, |e| e.captions.running.is_some() || e.importing > 0 || e.export.running.is_some())
                || (std::env::var_os("RYNIR_TEST_PINGS").is_some() && self.pings.is_empty() && waited < Duration::from_secs(10))
                || (self.updater.busy() && waited < Duration::from_secs(25))
                || (std::env::var_os("RYNIR_TEST_SEND_PING").is_some() && !self.test_ping_reported && waited < Duration::from_secs(25))
                || (std::env::var_os("RYNIR_TEST_SEND_PING_OFFLINE").is_some() && !self.outbox.is_empty() && waited < Duration::from_secs(40))
                || (std::env::var_os("RYNIR_TEST_WAIT_SECS").and_then(|v| v.to_str().and_then(|s| s.parse::<u64>().ok())).map(|s| waited < Duration::from_secs(s)).unwrap_or(false));
            // (prófun: RYNIR_TEST_MAX_SECS lengir hámarksbiðina, t.d. fyrir stóra talgreiningu)
            let max_wait = std::env::var("RYNIR_TEST_MAX_SECS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(180);
            let ready = waited > Duration::from_secs(2) && (video_ready || waited > Duration::from_secs(20)) && (!captions_busy || waited > Duration::from_secs(max_wait));
            // ekki taka mynd af földum glugga (stærð 0 lætur teiknisafnið hrynja)
            let visible = ctx.input(|i| i.viewport().minimized != Some(true) && i.screen_rect().width() >= 1.0 && i.screen_rect().height() >= 1.0);
            if self.frame_count >= 120 && ready && visible && !self.screenshot_sent {
                self.screenshot_sent = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let shot = ctx.input(|i| {
                i.raw.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                let [w, h] = img.size;
                let mut buf = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    buf.extend_from_slice(&p.to_array());
                }
                if let Some(d) = path.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = image::save_buffer(&path, &buf, w as u32, h as u32, image::ExtendedColorType::Rgba8);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if waited > Duration::from_secs(if captions_busy { max_wait + 20 } else { 60 }) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}
