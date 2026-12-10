//! Athugasemdir og teikningar fyrir eitt myndband, geymdar í EINNI sameiginlegri
//! skrá sem allir notendur lesa og skrifa:
//!
//!   <mappa myndbandsins>/_ReelNotes/<nafn myndbandsins>.json
//!
//! (Eldri útgáfur notuðu möppuna `_athugasemdir`; athugasemdir þaðan eru lesnar og
//! færðar sjálfkrafa yfir í `_ReelNotes` þegar myndbandið er opnað.)
//!
//! Skráin liggur alltaf við hlið myndbandsins, svo allar tölvur finna sömu skrána,
//! sama hvaða möppu hver og einn valdi í safninu (eða hvort skráin var opnuð beint).
//!
//! Hver breyting er skráð sem aðgerð (ný athugasemd, ný teikning, eyðing, „lokið“,
//! samþykki). Við vistun er skráin læst í örstutta stund (`.lock`-skrá), nýjasta
//! útgáfan lesin af netþjóninum, aðgerðunum bætt við og skráin skrifuð aftur í heilu
//! lagi. Því geta 10-15 manns vistað samtímis án þess að skrifa yfir hver annan.
//! Eyddar athugasemdir og teikningar eru merktar í `deleted` svo þær lifni ekki við.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};

/// Mappa við hlið myndbandanna sem geymir athugasemdaskrárnar.
pub const REVIEW_DIR_NAME: &str = "_ReelNotes";
/// Nafn möppunnar í eldri útgáfum; lesin og flutt yfir í `REVIEW_DIR_NAME`.
pub const OLD_REVIEW_DIR_NAME: &str = "_athugasemdir";
/// Útgáfa skráarsniðsins (1 = ein skrá á notanda, 2 = ein sameiginleg skrá).
const FILE_VERSION: u32 = 2;
/// Hversu lengi er beðið eftir að önnur tölva ljúki vistun áður en hætt er í bili.
const LOCK_WAIT: Duration = Duration::from_secs(6);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tool {
    Brush,
    Line,
    Arrow,
    Square,
    Circle,
    Text,
    Eraser,
    Laser,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::Brush => crate::i18n::t("Pensill", "Brush"),
            Tool::Line => crate::i18n::t("Lína", "Line"),
            Tool::Arrow => crate::i18n::t("Ör", "Arrow"),
            Tool::Square => crate::i18n::t("Ferningur", "Square"),
            Tool::Circle => crate::i18n::t("Hringur", "Circle"),
            Tool::Text => crate::i18n::t("Texti", "Text"),
            Tool::Eraser => crate::i18n::t("Strokleður", "Eraser"),
            Tool::Laser => crate::i18n::t("Leysibendill", "Laser pointer"),
        }
    }
    /// Flýtilyklar (Alt+tala).
    pub fn shortcut(self) -> &'static str {
        match self {
            Tool::Brush => "Alt+1",
            Tool::Arrow => "Alt+2",
            Tool::Circle => "Alt+3",
            Tool::Square => "Alt+4",
            Tool::Eraser => "Alt+5",
            Tool::Text => "Alt+6",
            Tool::Line => "Alt+9",
            Tool::Laser => "Alt+0",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Stroke {
    pub id: String,
    pub author: String,
    pub frame: i64,
    pub tool: Tool,
    pub colour: [u8; 4],
    /// Línubreidd í pixlum miðað við 1080 punkta háa mynd.
    pub width: f32,
    /// Hnit frá 0 til 1 innan myndarinnar.
    pub points: Vec<[f32; 2]>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub font_size: f32,
    pub created: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub author: String,
    pub created: i64,
    /// `None` = athugasemd um allt myndbandið.
    pub frame: Option<i64>,
    pub text: String,
    #[serde(default)]
    pub reply_to: Option<String>,
    /// Viðtakendur („Til:“). Tómt = allir.
    #[serde(default)]
    pub to: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatusEvent {
    pub note_id: String,
    pub done: bool,
    pub by: String,
    pub at: i64,
}

/// „Samþykkt“: útgáfan er tilbúin. Nýjasti atburðurinn gildir.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ApprovalEvent {
    pub approved: bool,
    pub by: String,
    pub at: i64,
}

/// Staða myndbands í ferlinu.
#[derive(Clone, Debug, PartialEq)]
pub enum ReviewState {
    /// Engar athugasemdir enn.
    New,
    /// Opnar athugasemdir sem þarf að laga.
    Open(usize),
    /// Allt lagað, bíður eftir „Samþykkt“.
    Ready,
    /// Samþykkt af (hver, hvenær).
    Approved(String, i64),
}

impl ReviewState {
    pub fn label(&self) -> String {
        match self {
            ReviewState::New => crate::i18n::t("Óyfirfarið", "Not reviewed").into(),
            ReviewState::Open(n) => crate::tf!("{n} opnar", "{n} open"),
            ReviewState::Ready => crate::i18n::t("Bíður samþykkis", "Awaiting approval").into(),
            ReviewState::Approved(..) => crate::i18n::t("Samþykkt", "Approved").into(),
        }
    }
}

/// Sameiginlega skráin fyrir eitt myndband.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReviewDoc {
    #[serde(default)]
    pub version: u32,
    /// Nafn myndbandsins (til upplýsingar).
    #[serde(default)]
    pub video: String,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(default)]
    pub strokes: Vec<Stroke>,
    #[serde(default)]
    pub status: Vec<StatusEvent>,
    #[serde(default)]
    pub approvals: Vec<ApprovalEvent>,
    /// Auðkenni athugasemda og teikninga sem var eytt.
    #[serde(default)]
    pub deleted: Vec<String>,
}

/// Eldra snið (útgáfa 1): ein skrá á notanda. Lesið aðeins til að flytja gögnin yfir.
#[derive(Default, Deserialize)]
struct LegacyUserFile {
    #[serde(default)]
    notes: Vec<Note>,
    #[serde(default)]
    strokes: Vec<Stroke>,
    #[serde(default)]
    status: Vec<StatusEvent>,
    #[serde(default)]
    approvals: Vec<ApprovalEvent>,
    #[serde(default)]
    deleted: Vec<String>,
}

/// Ein breyting sem notandinn gerði og á eftir að fara í sameiginlegu skrána.
#[derive(Clone, Debug)]
enum Op {
    Note(Note),
    Stroke(Stroke),
    Delete(String),
    Status(StatusEvent),
    Approval(ApprovalEvent),
}

impl ReviewDoc {
    fn is_deleted(&self, id: &str) -> bool {
        self.deleted.iter().any(|d| d == id)
    }

    /// Bætir aðgerð við skjalið. Skilar `true` ef eitthvað breyttist. Aðgerðir mega
    /// koma oftar en einu sinni; þá gerist ekkert í seinna skiptið.
    fn apply(&mut self, op: &Op) -> bool {
        match op {
            Op::Note(n) => {
                if self.is_deleted(&n.id) || self.notes.iter().any(|x| x.id == n.id) {
                    return false;
                }
                self.notes.push(n.clone());
                true
            }
            Op::Stroke(s) => {
                if self.is_deleted(&s.id) || self.strokes.iter().any(|x| x.id == s.id) {
                    return false;
                }
                self.strokes.push(s.clone());
                true
            }
            Op::Delete(id) => {
                let mut changed = false;
                if !self.is_deleted(id) {
                    self.deleted.push(id.clone());
                    changed = true;
                }
                let before = self.notes.len() + self.strokes.len();
                self.notes.retain(|n| &n.id != id);
                self.strokes.retain(|s| &s.id != id);
                changed || before != self.notes.len() + self.strokes.len()
            }
            Op::Status(s) => {
                if self.status.contains(s) {
                    return false;
                }
                self.status.push(s.clone());
                true
            }
            Op::Approval(a) => {
                if self.approvals.contains(a) {
                    return false;
                }
                self.approvals.push(a.clone());
                true
            }
        }
    }

    /// (lokið?, hver merkti) — nýjasti atburðurinn gildir.
    pub fn note_status(&self, id: &str) -> (bool, Option<String>) {
        let mut best: Option<&StatusEvent> = None;
        for s in self.status.iter().filter(|s| s.note_id == id) {
            if best.map(|b| s.at >= b.at).unwrap_or(true) {
                best = Some(s);
            }
        }
        match best {
            Some(s) => (s.done, Some(s.by.clone())),
            None => (false, None),
        }
    }

    /// Reiknar stöðu út frá athugasemdum, lokið-merkjum og samþykktum.
    /// Ný athugasemd sem skrifuð er eftir samþykkt opnar ferlið aftur.
    pub fn state(&self) -> ReviewState {
        let mut approval: Option<&ApprovalEvent> = None;
        for a in &self.approvals {
            if approval.map(|b| a.at >= b.at).unwrap_or(true) {
                approval = Some(a);
            }
        }
        let roots: Vec<&Note> = self.notes.iter().filter(|n| n.reply_to.is_none()).collect();
        let open = roots.iter().filter(|n| !self.note_status(&n.id).0).count();
        if let Some(a) = approval.filter(|a| a.approved) {
            let reopened = roots.iter().any(|n| n.created > a.at)
                || self.status.iter().any(|s| !s.done && s.at > a.at && !self.note_status(&s.note_id).0);
            if !reopened {
                return ReviewState::Approved(a.by.clone(), a.at);
            }
        }
        if open > 0 {
            ReviewState::Open(open)
        } else if roots.is_empty() {
            ReviewState::New
        } else {
            ReviewState::Ready
        }
    }

    /// Allir sem hafa skrifað, teiknað, merkt eða samþykkt.
    pub fn users(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .notes
            .iter()
            .map(|n| n.author.clone())
            .chain(self.strokes.iter().map(|s| s.author.clone()))
            .chain(self.status.iter().map(|s| s.by.clone()))
            .chain(self.approvals.iter().map(|a| a.by.clone()))
            .collect();
        v.sort_by_key(|u| u.to_lowercase());
        v.dedup_by(|a, b| same_user(a, b));
        v
    }
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_id(user: &str) -> String {
    let ms = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let c = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{}", sanitize(user), ms, c)
}

/// Gerir skráarnafn úr notandanafni eða slóð.
/// Nöfn eru færð í NFC-form fyrst: Mac skilar oft „á“ sem „a + ´“ en Windows sem einum staf,
/// og þá yrðu skrárnar ólíkar eftir stýrikerfi.
pub fn sanitize(s: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let out: String = s
        .nfc()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '.' { c } else { '_' })
        .collect();
    if out.is_empty() {
        "nafnlaus".to_string()
    } else {
        out
    }
}

pub fn same_user(a: &str, b: &str) -> bool {
    sanitize(a).to_lowercase() == sanitize(b).to_lowercase()
}

/// Sameiginlega athugasemdaskráin fyrir myndband: alltaf við hlið þess.
pub fn review_file_for(video: &Path) -> PathBuf {
    let parent = video.parent().unwrap_or(Path::new("."));
    let name = video
        .file_name()
        .map(|n| sanitize(&n.to_string_lossy()))
        .unwrap_or_else(|| "myndband".into());
    parent.join(REVIEW_DIR_NAME).join(format!("{name}.json"))
}

/// Sameiginlega skráin eins og eldri útgáfur geymdu hana (`_athugasemdir`).
fn old_review_file_for(video: &Path) -> PathBuf {
    let file = review_file_for(video);
    let name = file.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    video.parent().unwrap_or(Path::new(".")).join(OLD_REVIEW_DIR_NAME).join(name)
}

fn rel_key(video: &Path, root: &Path) -> Option<String> {
    let rel = video.strip_prefix(root).ok()?;
    let key: Vec<String> = rel
        .components()
        .map(|c| sanitize(&c.as_os_str().to_string_lossy()))
        .collect();
    (!key.is_empty()).then(|| key.join("__"))
}

/// Lykill fyrir „síðast skoðað“ (sami á Mac og Windows).
pub fn video_key(video: &Path, root: Option<&Path>) -> String {
    root.and_then(|r| rel_key(video, r)).unwrap_or_else(|| {
        video
            .file_name()
            .map(|n| sanitize(&n.to_string_lossy()))
            .unwrap_or_default()
    })
}

/// Möppur eldra sniðsins (ein skrá á notanda) sem til eru fyrir þetta myndband.
fn legacy_dirs(video: &Path, root: Option<&Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut bases: Vec<&Path> = root.into_iter().collect();
    if let Some(parent) = video.parent() {
        bases.extend(parent.ancestors());
    }
    for base in bases {
        if let Some(key) = rel_key(video, base) {
            let d = base.join(OLD_REVIEW_DIR_NAME).join(key);
            if d.is_dir() && !out.contains(&d) {
                out.push(d);
            }
        }
    }
    out
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            // Mac skrifar „._nafn.json“ fylgiskrár á netdrif; þær eru hunsaðar.
            let hidden = e.file_name().to_string_lossy().starts_with('.');
            if !hidden && p.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn strip_bom(t: &str) -> &str {
    // Sum forrit (t.d. Notepad) setja BOM-stafi fremst; þeir eru fjarlægðir.
    t.trim_start_matches('\u{feff}')
}

/// Aðgerðir sem flytja gögn eldra sniðsins yfir í sameiginlegu skrána.
fn legacy_ops(video: &Path, root: Option<&Path>) -> Vec<Op> {
    let mut ops = Vec::new();
    // Elsta sniðið (ein skrá á notanda) og sameiginlega skráin í `_athugasemdir`.
    let mut files: Vec<PathBuf> = legacy_dirs(video, root).iter().flat_map(|d| json_files(d)).collect();
    let old_shared = old_review_file_for(video);
    if old_shared.is_file() {
        files.push(old_shared);
    }
    {
        for p in files {
            let Ok(text) = std::fs::read_to_string(&p) else { continue };
            let Ok(f) = serde_json::from_str::<LegacyUserFile>(strip_bom(&text)) else { continue };
            ops.extend(f.deleted.into_iter().map(Op::Delete));
            ops.extend(f.notes.into_iter().map(Op::Note));
            ops.extend(f.strokes.into_iter().map(Op::Stroke));
            ops.extend(f.status.into_iter().map(Op::Status));
            ops.extend(f.approvals.into_iter().map(Op::Approval));
        }
    }
    ops
}

fn read_doc(file: &Path) -> Option<ReviewDoc> {
    let text = std::fs::read_to_string(file).ok()?;
    serde_json::from_str(strip_bom(&text)).ok()
}

/// Les sameiginlegu skrána (og gögn eldra sniðsins, án þess að skrifa neitt).
pub fn load_doc(video: &Path, root: Option<&Path>) -> ReviewDoc {
    let mut doc = read_doc(&review_file_for(video)).unwrap_or_default();
    for op in legacy_ops(video, root) {
        doc.apply(&op);
    }
    doc
}

// ------------------------------------------------------------------ læsing

/// Læsing á sameiginlegu skránni meðan hún er lesin og skrifuð. Fjarlægð sjálfkrafa.
struct FileLock(PathBuf);

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn lock_path(file: &Path) -> PathBuf {
    let mut s = file.as_os_str().to_owned();
    s.push(".lock");
    PathBuf::from(s)
}

/// Bíður eftir læsingunni. Ef sama læsing hefur staðið óbreytt allan biðtímann hefur
/// tölvan sem átti hana líklega hrunið, og þá er hún tekin yfir. (Klukkur tölvanna
/// eru ekki bornar saman, því þær geta verið misréttar.)
fn acquire_lock(file: &Path, me: &str) -> std::io::Result<FileLock> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let path = lock_path(file);
    let token = new_id(me);
    let start = Instant::now();
    let mut first_seen: Option<String> = None;
    loop {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                let _ = f.write_all(token.as_bytes());
                return Ok(FileLock(path));
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::AlreadyExists
                    || e.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                let holder = std::fs::read_to_string(&path).unwrap_or_default();
                if first_seen.is_none() {
                    first_seen = Some(holder.clone());
                }
                if start.elapsed() > LOCK_WAIT {
                    if !holder.is_empty() && first_seen.as_deref() == Some(holder.as_str()) {
                        let _ = std::fs::remove_file(&path);
                        first_seen = None;
                        continue;
                    }
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::WouldBlock,
                        crate::i18n::t(
                            "önnur tölva er að vista; reynt aftur eftir smástund",
                            "another computer is saving; will retry shortly",
                        ),
                    ));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e),
        }
    }
}

fn write_atomic(file: &Path, text: &str) -> std::io::Result<()> {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", COUNTER.fetch_add(1, Ordering::Relaxed)));
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, text)?;
    let mut tries = 0;
    loop {
        match std::fs::rename(&tmp, file) {
            Ok(()) => return Ok(()),
            // Önnur tölva gæti verið að lesa skrána akkúrat núna.
            Err(_) if tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        }
    }
}

// ------------------------------------------------------------------ yfirlit

/// Samantekt fyrir safnlistann.
#[derive(Clone, Debug)]
pub struct Summary {
    pub state: ReviewState,
    pub total: usize,
    /// Opnar athugasemdir sem eru stílaðar á mig.
    pub for_me: usize,
    /// Nýjasta virkni annarra (athugasemd, lokið-merki eða samþykkt).
    pub last_other: i64,
    pub users: Vec<String>,
}

pub fn summarize_doc(doc: &ReviewDoc, me: &str) -> Summary {
    let mut total = 0;
    let mut for_me = 0;
    let mut last_other = 0;
    for n in &doc.notes {
        if !same_user(&n.author, me) {
            last_other = last_other.max(n.created);
        }
        if n.reply_to.is_some() {
            continue;
        }
        total += 1;
        if !doc.note_status(&n.id).0 && n.to.iter().any(|t| same_user(t, me)) {
            for_me += 1;
        }
    }
    for s in doc.status.iter().filter(|s| !same_user(&s.by, me)) {
        last_other = last_other.max(s.at);
    }
    for a in doc.approvals.iter().filter(|a| !same_user(&a.by, me)) {
        last_other = last_other.max(a.at);
    }
    Summary { state: doc.state(), total, for_me, last_other, users: doc.users() }
}

pub fn summarize_video(video: &Path, root: Option<&Path>, me: &str) -> Summary {
    summarize_doc(&load_doc(video, root), me)
}

// ------------------------------------------------------------------ opið myndband

/// Tilkynning um eitthvað sem annar notandi gerði.
#[derive(Clone, Debug)]
pub struct Activity {
    pub text: String,
    pub frame: Option<i64>,
    pub important: bool,
}

pub struct Review {
    /// Sameiginlega athugasemdaskráin.
    pub file: PathBuf,
    pub me: String,
    /// Skráin eins og hún var síðast lesin eða skrifuð.
    doc: ReviewDoc,
    /// Breytingar sem hafa ekki enn komist í skrána (t.d. ef netið datt út).
    pending: Vec<Op>,
    /// Það sem birtist: `doc` + `pending`.
    view: ReviewDoc,
    last_text: Option<String>,
    pub last_error: Option<String>,
    pub last_refresh: Option<chrono::DateTime<chrono::Local>>,
    events: Vec<Activity>,
}

impl Review {
    pub fn open(video: &Path, shared_root: Option<&Path>, me: &str) -> Review {
        let file = review_file_for(video);
        let mut r = Review {
            file,
            me: me.to_string(),
            doc: ReviewDoc::default(),
            pending: Vec::new(),
            view: ReviewDoc::default(),
            last_text: None,
            last_error: None,
            last_refresh: None,
            events: Vec::new(),
        };
        r.doc.video = video.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        r.load_disk(false);
        // Flytja athugasemdir úr eldra sniðinu (ein skrá á notanda) yfir.
        let mut probe = r.doc.clone();
        let migrate: Vec<Op> = legacy_ops(video, shared_root)
            .into_iter()
            .filter(|op| probe.apply(op))
            .collect();
        if !migrate.is_empty() {
            r.pending.extend(migrate);
            r.flush();
        }
        r.rebuild_view();
        r.events.clear();
        r.last_refresh = Some(chrono::Local::now());
        r
    }

    fn rebuild_view(&mut self) {
        let mut v = self.doc.clone();
        for op in &self.pending {
            v.apply(op);
        }
        self.view = v;
    }

    /// Les skrána ef hún breyttist. Skilar `true` ef eitthvað breyttist.
    fn load_disk(&mut self, with_events: bool) -> bool {
        let Ok(text) = std::fs::read_to_string(&self.file) else { return false };
        if self.last_text.as_deref() == Some(text.as_str()) {
            return false;
        }
        let Ok(doc) = serde_json::from_str::<ReviewDoc>(strip_bom(&text)) else { return false };
        let old = self.view.clone();
        self.doc = doc;
        self.last_text = Some(text);
        self.rebuild_view();
        if with_events {
            self.collect_events(&old);
        }
        true
    }

    /// Setur óvistaðar breytingar í sameiginlegu skrána: læsa, lesa nýjustu útgáfu,
    /// bæta við, skrifa, opna læsinguna.
    fn flush(&mut self) -> bool {
        if self.pending.is_empty() {
            return true;
        }
        let result = (|| -> std::io::Result<(ReviewDoc, String)> {
            let _lock = acquire_lock(&self.file, &self.me)?;
            let disk_text = match std::fs::read_to_string(&self.file) {
                Ok(t) => Some(t),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e),
            };
            let mut base = match disk_text.as_deref().map(|t| serde_json::from_str::<ReviewDoc>(strip_bom(t))) {
                Some(Ok(d)) => d,
                Some(Err(_)) => {
                    // Skemmd skrá (t.d. breytt í höndunum): geymd til hliðar, ekkert glatast.
                    let mut aside = self.file.as_os_str().to_owned();
                    aside.push(format!(".skemmd-{}", now_secs()));
                    let _ = std::fs::rename(&self.file, PathBuf::from(aside));
                    self.doc.clone()
                }
                None => self.doc.clone(),
            };
            let mut changed = disk_text.is_none();
            for op in &self.pending {
                changed |= base.apply(op);
            }
            base.version = FILE_VERSION;
            if base.video.is_empty() {
                base.video = self.doc.video.clone();
            }
            if changed {
                let text = serde_json::to_string_pretty(&base)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
                write_atomic(&self.file, &text)?;
                Ok((base, text))
            } else {
                Ok((base, disk_text.unwrap_or_default()))
            }
        })();
        match result {
            Ok((doc, text)) => {
                let old = self.view.clone();
                self.doc = doc;
                self.last_text = Some(text);
                self.pending.clear();
                self.rebuild_view();
                // Breytingar annarra sem komu með í leiðinni.
                self.collect_events(&old);
                self.last_error = None;
                true
            }
            Err(e) => {
                self.last_error = Some(crate::tf!(
                    "Gat ekki vistað athugasemdir í {}: {}",
                    "Couldn't save notes to {}: {}",
                    self.file.display(),
                    e
                ));
                false
            }
        }
    }

    fn push(&mut self, ops: Vec<Op>) {
        self.pending.extend(ops);
        self.rebuild_view();
        self.flush();
    }

    /// Les inn breytingar frá öðrum notendum (og reynir aftur að vista það sem beið).
    /// Skilar `true` ef eitthvað breyttist.
    pub fn refresh(&mut self) -> bool {
        let mut changed = false;
        if !self.pending.is_empty() {
            let before = self.last_text.clone();
            self.flush();
            changed |= before != self.last_text;
        }
        changed |= self.load_disk(true);
        self.last_refresh = Some(chrono::Local::now());
        changed
    }

    /// Ber saman það sem birtist áður og núna og býr til tilkynningar um verk annarra.
    fn collect_events(&mut self, old: &ReviewDoc) {
        let me = self.me.clone();
        let old_notes: BTreeSet<&str> = old.notes.iter().map(|n| n.id.as_str()).collect();
        let mut ev = Vec::new();
        for n in self.view.notes.iter().filter(|n| !old_notes.contains(n.id.as_str())) {
            if same_user(&n.author, &me) {
                continue;
            }
            let to_me = n.to.iter().any(|t| same_user(t, &me));
            let first = n.text.lines().next().unwrap_or("");
            let what = if n.reply_to.is_some() {
                crate::i18n::t("svaraði", "replied")
            } else if to_me {
                crate::i18n::t("sendi þér", "sent you")
            } else {
                crate::i18n::t("skrifaði", "wrote")
            };
            ev.push(Activity {
                text: crate::tf!("{} {}: „{}“", "{} {}: “{}”", n.author, what, first),
                frame: n.frame,
                important: to_me,
            });
        }
        for s in self.view.status.iter().filter(|s| s.done && !old.status.contains(s)) {
            if same_user(&s.by, &me) {
                continue;
            }
            let txt = self
                .view
                .notes
                .iter()
                .find(|n| n.id == s.note_id)
                .map(|n| n.text.lines().next().unwrap_or("").to_string())
                .unwrap_or_default();
            ev.push(Activity {
                text: crate::tf!("{} merkti lokið: „{}“", "{} marked done: “{}”", s.by, txt),
                frame: None,
                important: false,
            });
        }
        for a in self.view.approvals.iter().filter(|a| !old.approvals.contains(a)) {
            if same_user(&a.by, &me) {
                continue;
            }
            let text = if a.approved {
                crate::tf!("{} samþykkti útgáfuna ✔", "{} approved this version ✔", a.by)
            } else {
                crate::tf!("{} afturkallaði samþykki", "{} withdrew approval", a.by)
            };
            ev.push(Activity { text, frame: None, important: true });
        }
        self.events.extend(ev);
    }

    pub fn take_events(&mut self) -> Vec<Activity> {
        std::mem::take(&mut self.events)
    }

    // -------------------------------------------------------------- breytingar

    pub fn add_note(&mut self, n: Note) {
        self.push(vec![Op::Note(n)]);
    }

    pub fn add_stroke(&mut self, s: Stroke) {
        self.push(vec![Op::Stroke(s)]);
    }

    /// Setur teikningar aftur inn (afturkalla/endurtaka). Þær fá ný auðkenni, því
    /// gömlu auðkennin eru merkt sem eydd.
    pub fn restore_strokes(&mut self, strokes: &[Stroke]) -> Vec<Stroke> {
        let fresh: Vec<Stroke> = strokes
            .iter()
            .map(|s| Stroke { id: new_id(&self.me), ..s.clone() })
            .collect();
        self.push(fresh.iter().cloned().map(Op::Stroke).collect());
        fresh
    }

    pub fn delete(&mut self, ids: &[String]) {
        self.push(ids.iter().cloned().map(Op::Delete).collect());
    }

    /// Eyðir athugasemd og öllum svörum við henni.
    pub fn delete_note(&mut self, id: &str) {
        let mut ids = vec![id.to_string()];
        ids.extend(
            self.view
                .notes
                .iter()
                .filter(|n| n.reply_to.as_deref() == Some(id))
                .map(|n| n.id.clone()),
        );
        self.delete(&ids);
    }

    pub fn set_done(&mut self, id: &str, done: bool) {
        let ev = StatusEvent { note_id: id.to_string(), done, by: self.me.clone(), at: now_secs() };
        self.push(vec![Op::Status(ev)]);
    }

    pub fn set_approved(&mut self, approved: bool) {
        let ev = ApprovalEvent { approved, by: self.me.clone(), at: now_secs() };
        self.push(vec![Op::Approval(ev)]);
    }

    // -------------------------------------------------------------- lestur

    pub fn state(&self) -> ReviewState {
        self.view.state()
    }

    pub fn summary(&self, me: &str) -> Summary {
        summarize_doc(&self.view, me)
    }

    pub fn users(&self) -> Vec<String> {
        self.view.users()
    }

    pub fn all_notes(&self) -> Vec<Note> {
        let mut v = self.view.notes.clone();
        v.sort_by(|a, b| {
            a.frame
                .unwrap_or(-1)
                .cmp(&b.frame.unwrap_or(-1))
                .then(a.created.cmp(&b.created))
        });
        v
    }

    pub fn strokes_on(&self, frame: i64) -> Vec<Stroke> {
        let mut v: Vec<Stroke> = self.view.strokes.iter().filter(|s| s.frame == frame).cloned().collect();
        v.sort_by_key(|s| s.created);
        v
    }

    pub fn all_strokes(&self) -> Vec<Stroke> {
        self.view.strokes.clone()
    }

    /// Teikningar sem ég gerði (aðeins þær má stroka út).
    pub fn my_strokes(&self) -> Vec<Stroke> {
        self.view.strokes.iter().filter(|s| same_user(&s.author, &self.me)).cloned().collect()
    }

    /// (lokið?, hver merkti)
    pub fn note_status(&self, id: &str) -> (bool, Option<String>) {
        self.view.note_status(id)
    }

    /// Rammar með teikningu eða athugasemd.
    pub fn marked_frames(&self) -> BTreeSet<i64> {
        let mut s: BTreeSet<i64> = self.view.strokes.iter().map(|st| st.frame).collect();
        s.extend(self.view.notes.iter().filter_map(|n| n.frame));
        s
    }

    pub fn open_count(&self) -> usize {
        self.view
            .notes
            .iter()
            .filter(|n| n.reply_to.is_none() && !self.note_status(&n.id).0)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root(tag: &str) -> PathBuf {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("testmedia")
            .join(format!("review-test-{}", new_id(tag)));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn note(id: &str, user: &str, frame: i64) -> Note {
        Note {
            id: id.into(), author: user.into(), created: 1, frame: Some(frame),
            text: format!("Note {id}"), reply_to: None, to: vec![],
        }
    }

    fn ids(r: &Review) -> Vec<String> {
        r.all_notes().iter().map(|n| n.id.clone()).collect()
    }

    #[test]
    fn everyone_shares_one_file_next_to_the_video() {
        let root = test_root("onefile");
        let sub = root.join("Scene");
        std::fs::create_dir_all(&sub).unwrap();
        let video = sub.join("clip.mov");
        // Anna valdi rótina sem safn, Siggi opnaði skrána beint og Gunna valdi undirmöppuna.
        let mut anna = Review::open(&video, Some(&root), "Anna");
        let mut siggi = Review::open(&video, None, "Siggi");
        let mut gunna = Review::open(&video, Some(&sub), "Gunna");
        anna.add_note(note("a1", "Anna", 10));
        siggi.add_note(note("s1", "Siggi", 20));
        gunna.add_note(note("g1", "Gunna", 30));
        for r in [&anna, &siggi, &gunna] {
            assert!(r.last_error.is_none(), "{:?}", r.last_error);
        }
        // Ein skrá, engin læsing eftir.
        let files: Vec<_> = std::fs::read_dir(sub.join(REVIEW_DIR_NAME)).unwrap().flatten()
            .map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(files, vec!["clip.mov.json".to_string()]);
        anna.refresh();
        siggi.refresh();
        assert_eq!(ids(&anna), vec!["a1", "s1", "g1"]);
        assert_eq!(ids(&siggi), vec!["a1", "s1", "g1"]);
        // Tilkynning um verk annarra.
        let ev = anna.take_events();
        assert!(ev.iter().any(|e| e.text.contains("Gunna")));
        // Eyðing gengur yfir og lifnar ekki við þegar aðrir vista.
        anna.delete_note("a1");
        siggi.set_done("g1", true);
        gunna.refresh();
        assert_eq!(ids(&gunna), vec!["s1", "g1"]);
        assert!(gunna.note_status("g1").0);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn fifteen_reviewers_saving_at_once_lose_nothing() {
        let root = test_root("fifteen");
        let video = root.join("clip.mov");
        let jobs: Vec<_> = (0..15).map(|i| {
            let video = video.clone();
            let root = root.clone();
            std::thread::spawn(move || {
                let user = format!("Reviewer-{i}");
                let mut review = Review::open(&video, Some(&root), &user);
                for n in 0..2 {
                    review.add_note(Note {
                        id: format!("{i}-{n}"), author: user.clone(), created: 1,
                        frame: Some(i), text: format!("Change {n}"), reply_to: None,
                        to: vec!["Editor".into()],
                    });
                    assert!(review.last_error.is_none(), "{:?}", review.last_error);
                }
            })
        }).collect();
        for job in jobs { job.join().unwrap(); }
        let mut editor = Review::open(&video, Some(&root), "Editor");
        assert_eq!(editor.all_notes().len(), 30);
        assert_eq!(editor.state(), ReviewState::Open(30));
        assert_eq!(editor.summary("Editor").for_me, 30);
        for note in editor.all_notes() { editor.set_done(&note.id, true); }
        assert!(editor.last_error.is_none());
        assert_eq!(editor.state(), ReviewState::Ready);
        editor.set_approved(true);
        let observer = Review::open(&video, Some(&root), "Observer");
        assert!(matches!(observer.state(), ReviewState::Approved(..)));
        assert_eq!(observer.open_count(), 0);
        assert!(!lock_path(&review_file_for(&video)).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn old_per_user_files_are_moved_into_the_shared_file() {
        let root = test_root("legacy");
        let sub = root.join("Scene");
        std::fs::create_dir_all(&sub).unwrap();
        let video = sub.join("clip.mov");
        let legacy = root.join(OLD_REVIEW_DIR_NAME).join("Scene__clip.mov");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(
            legacy.join("Anna.json"),
            r#"{"version":1,"user":"Anna","notes":[{"id":"old-1","author":"Anna","created":5,"frame":12,"text":"Gamalt"}]}"#,
        ).unwrap();
        let siggi = Review::open(&video, Some(&root), "Siggi");
        assert_eq!(ids(&siggi), vec!["old-1"]);
        let shared = read_doc(&review_file_for(&video)).unwrap();
        assert_eq!(shared.notes.len(), 1);
        assert_eq!(shared.version, FILE_VERSION);
        // Safnlistinn sér það líka.
        assert_eq!(summarize_video(&video, Some(&root), "Siggi").total, 1);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn notes_in_the_old_athugasemdir_folder_move_to_reelnotes() {
        let root = test_root("rename");
        let video = root.join("clip.mov");
        let old = root.join(OLD_REVIEW_DIR_NAME);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(
            old.join("clip.mov.json"),
            r#"{"version":2,"video":"clip.mov","notes":[{"id":"Anna-1","author":"Anna","created":5,"frame":3,"text":"Gamla mappan"}],"status":[{"note_id":"Anna-1","done":true,"by":"Siggi","at":9}]}"#,
        )
        .unwrap();
        // Safnlistinn sér gömlu athugasemdina strax.
        assert_eq!(summarize_video(&video, Some(&root), "Siggi").total, 1);
        let r = Review::open(&video, Some(&root), "Siggi");
        assert_eq!(ids(&r), vec!["Anna-1"]);
        assert_eq!(r.file, root.join(REVIEW_DIR_NAME).join("clip.mov.json"));
        let shared = read_doc(&r.file).unwrap();
        assert_eq!(shared.notes.len(), 1);
        assert_eq!(shared.status.len(), 1);
        // Gamla skráin er ekki snert.
        assert!(old.join("clip.mov.json").is_file());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_stale_lock_from_a_crashed_computer_is_taken_over() {
        let root = test_root("stale");
        let video = root.join("clip.mov");
        let file = review_file_for(&video);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(lock_path(&file), "hrunin-tolva").unwrap();
        let mut r = Review::open(&video, None, "Anna");
        r.add_note(note("n1", "Anna", 1));
        assert!(r.last_error.is_none(), "{:?}", r.last_error);
        assert!(!lock_path(&file).exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
