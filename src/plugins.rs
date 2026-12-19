//! Viðbætur (plugins): sér forrit sem ReelNotes setur upp, ræsir og talar við.
//!
//! Viðbót er pakki, `<nafn>.rnplugin` (zip), með `plugin.json` efst og forritinu sjálfu. Hún
//! er sett upp í `%APPDATA%\Rynir\plugins\<id>\` (Mac: `~/Library/Application Support/Rynir/
//! plugins/<id>/`). Pakkar sem liggja í `<sameiginleg mappa>/_ReelNotes/plugins/` birtast öllum
//! á vinnustaðnum og þaðan er hægt að setja þá upp eða uppfæra með einum smelli.
//!
//! ReelNotes ræsir forrit viðbótarinnar og talar við það með einni JSON-línu í einu:
//! ReelNotes → viðbót á staðalinntaki (stdin), viðbót → ReelNotes á staðalúttaki (stdout).
//! Lýsing á sniðinu er í docs/PLUGINS.md. Viðbót getur því verið lokaður hugbúnaður þótt
//! ReelNotes sé opinn hugbúnaður: ekkert af kóða hennar fer inn í ReelNotes.

use eframe::egui;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

/// Útgáfa samskiptasniðsins. Viðbót sem biður um nýrra snið er ekki ræst.
pub const API: u32 = reelnotes_plugin_api::API_VERSION;
/// Ending viðbótarpakka.
pub const EXT: &str = "rnplugin";
/// Lýsingarskráin í pakkanum.
pub const MANIFEST: &str = "plugin.json";

#[derive(Clone, Debug, Default, Deserialize)]
pub struct RunSpec {
    #[serde(default)]
    pub windows: Option<String>,
    #[serde(default)]
    pub macos: Option<String>,
    #[serde(default)]
    pub linux: Option<String>,
}

/// Aðgerð sem viðbótin bætir í hægrismellsvalmynd safnsins.
#[derive(Clone, Debug, Deserialize)]
pub struct ActionSpec {
    pub id: String,
    pub label_is: String,
    #[serde(default)]
    pub label_en: String,
    /// Skráarendingar sem aðgerðin á við (tómt: allar skrár).
    #[serde(default)]
    pub extensions: Vec<String>,
}

impl ActionSpec {
    pub fn label(&self) -> &str {
        if crate::i18n::en() && !self.label_en.is_empty() {
            &self.label_en
        } else {
            &self.label_is
        }
    }
    pub fn fits(&self, p: &Path) -> bool {
        if p.is_dir() {
            return false;
        }
        if self.extensions.is_empty() {
            return true;
        }
        let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        self.extensions.iter().any(|x| x.trim_start_matches('.').eq_ignore_ascii_case(&e))
    }
}

#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description_is: String,
    #[serde(default)]
    pub description_en: String,
    #[serde(default = "one")]
    pub api: u32,
    /// Sér forrit sem ReelNotes ræsir og talar við (snið 1).
    #[serde(default)]
    pub run: RunSpec,
    /// Flipaviðbót: safn (.dll / .dylib) sem teiknar flipa inni í glugga ReelNotes (snið 2).
    #[serde(default)]
    pub library: RunSpec,
    #[serde(default)]
    pub args: Vec<String>,
    /// Opin GitHub-geymsla ("eigandi/heiti") þar sem nýjar útgáfur viðbótarinnar eru gefnar út
    /// (.rnplugin-skrár í útgáfum): ReelNotes býðst til að uppfæra hana með einum smelli.
    #[serde(default)]
    pub updates: Option<String>,
    /// Sýna viðbótina sem flipa við hlið Rýna / Klippa.
    #[serde(default)]
    pub tab: bool,
    #[serde(default)]
    pub actions: Vec<ActionSpec>,
}

fn one() -> u32 {
    1
}

impl Manifest {
    pub fn description(&self) -> &str {
        if crate::i18n::en() && !self.description_en.is_empty() {
            &self.description_en
        } else {
            &self.description_is
        }
    }
    /// Forritið fyrir þetta stýrikerfi (slóð innan pakkans).
    pub fn run_file(&self) -> Option<&str> {
        for_os(&self.run)
    }
    /// Safn flipaviðbótar fyrir þetta stýrikerfi (slóð innan pakkans).
    pub fn library_file(&self) -> Option<&str> {
        for_os(&self.library)
    }
    /// Flipaviðbót (teiknar inni í glugga ReelNotes)?
    pub fn is_tab_library(&self) -> bool {
        self.library_file().is_some()
    }
    fn check(&self) -> Result<(), String> {
        let ok_id = !self.id.is_empty() && self.id.len() <= 64 && self.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
        if !ok_id {
            return Err(crate::tf!("Ógilt auðkenni viðbótar: „{}“", "Invalid plugin id: “{}”", self.id));
        }
        if self.api > API {
            return Err(crate::tf!(
                "{} þarf nýrri útgáfu af ReelNotes (snið {}, þessi útgáfa styður {API}).",
                "{} needs a newer ReelNotes (format {}, this version supports {API}).",
                self.name,
                self.api
            ));
        }
        let Some(run) = self.library_file().or(self.run_file()) else {
            return Err(crate::tf!("{} er ekki til fyrir þetta stýrikerfi.", "{} isn't available for this operating system.", self.name));
        };
        if Path::new(run).is_absolute() || run.split(['/', '\\']).any(|p| p == "..") {
            return Err(crate::i18n::t("Ógild slóð á forrit viðbótarinnar.", "Invalid plugin program path.").into());
        }
        Ok(())
    }
}

fn for_os(r: &RunSpec) -> Option<&str> {
    let r = if cfg!(windows) {
        &r.windows
    } else if cfg!(target_os = "macos") {
        &r.macos
    } else {
        &r.linux
    };
    r.as_deref().filter(|s| !s.trim().is_empty())
}

/// Uppsett viðbót.
#[derive(Clone, Debug)]
pub struct Plugin {
    pub manifest: Manifest,
    pub dir: PathBuf,
}

impl Plugin {
    pub fn exe(&self) -> Option<PathBuf> {
        self.manifest.run_file().map(|r| self.dir.join(r))
    }
}

/// Þar sem viðbætur þessa notanda eru settar upp.
pub fn plugins_dir() -> PathBuf {
    crate::settings::settings_path().with_file_name("plugins")
}

/// Viðbætur sem boðnar eru öllum á vinnustaðnum (í sameiginlegu möppunni).
pub fn shared_dir(shared_root: &Path) -> PathBuf {
    shared_root.join(crate::review::REVIEW_DIR_NAME).join("plugins")
}

/// Ber saman útgáfur: "1.2.10" > "1.2.9".
pub fn newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next().unwrap_or("").split('.').map(|p| p.parse().unwrap_or(0)).collect() };
    let (x, y) = (parts(a), parts(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q {
            return p > q;
        }
    }
    false
}

fn read_manifest_file(p: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
    serde_json::from_str::<Manifest>(text.trim_start_matches('\u{feff}')).map_err(|e| crate::tf!("plugin.json er ógild: {e}", "plugin.json is invalid: {e}"))
}

/// Uppsettar viðbætur, í stafrófsröð.
pub fn scan_installed() -> Vec<Plugin> {
    let mut v: Vec<Plugin> = std::fs::read_dir(plugins_dir())
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir() && !p.file_name().map(|n| n.to_string_lossy().starts_with('.')).unwrap_or(true))
                .filter_map(|dir| read_manifest_file(&dir.join(MANIFEST)).ok().map(|manifest| Plugin { manifest, dir }))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| a.manifest.name.to_lowercase().cmp(&b.manifest.name.to_lowercase()));
    v
}

/// Les plugin.json úr pakka án þess að afpakka hann.
pub fn read_package(file: &Path) -> Result<Manifest, String> {
    let f = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut za = zip::ZipArchive::new(BufReader::new(f)).map_err(|e| crate::tf!("Ekki gildur viðbótarpakki ({e})", "Not a valid plugin package ({e})"))?;
    let mut entry = za.by_name(MANIFEST).map_err(|_| crate::i18n::t("plugin.json vantar í pakkann.", "plugin.json is missing from the package.").to_string())?;
    let mut text = String::new();
    entry.read_to_string(&mut text).map_err(|e| e.to_string())?;
    let m: Manifest = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| crate::tf!("plugin.json er ógild: {e}", "plugin.json is invalid: {e}"))?;
    m.check()?;
    Ok(m)
}

/// Viðbætur sem boðnar eru einum (`<sameiginleg mappa>/_ReelNotes/plugins/for/<nafn>/`).
pub fn personal_dir(shared_root: &Path, name: &str) -> PathBuf {
    shared_dir(shared_root).join("for").join(crate::review::sanitize(name).to_lowercase())
}

/// Var þessi pakki boðinn mér einum (en ekki öllum)?
pub fn is_personal(package: &Path) -> bool {
    package.parent().and_then(|p| p.parent()).and_then(|p| p.file_name()).map(|n| n == "for").unwrap_or(false)
}

/// Býður viðbót: öllum á vinnustaðnum (`to` = None) eða einum (nafn hans). Pakkinn er afritaður
/// á sameiginlega svæðið; þaðan býðst hann í Viðbætur hjá þeim sem hann er ætlaður.
pub fn offer(shared_root: &Path, package: &Path, to: Option<&str>) -> Result<Manifest, String> {
    let m = read_package(package)?;
    let dir = match to {
        Some(name) if !name.trim().is_empty() => personal_dir(shared_root, name.trim()),
        _ => shared_dir(shared_root),
    };
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::copy(package, dir.join(format!("{}.{}", m.id, EXT))).map_err(|e| e.to_string())?;
    Ok(m)
}

/// Viðbætur í sameiginlegu möppunni (pakkinn og lýsing hans): þær sem eru boðnar öllum, og
/// þær sem eru boðnar mér (`me`) einum.
pub fn scan_shared(shared_root: &Path, me: &str) -> Vec<(PathBuf, Manifest)> {
    let packages_in = |dir: PathBuf| -> Vec<(PathBuf, Manifest)> {
        std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case(EXT)).unwrap_or(false))
                    .filter_map(|p| read_package(&p).ok().map(|m| (p, m)))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut v = packages_in(shared_dir(shared_root));
    if !me.trim().is_empty() {
        v.extend(packages_in(personal_dir(shared_root, me)));
    }
    // sama viðbótin oftar en einu sinni: nýjasta útgáfan
    v.sort_by(|a, b| a.1.id.cmp(&b.1.id).then_with(|| {
        if newer(&a.1.version, &b.1.version) {
            std::cmp::Ordering::Less
        } else if newer(&b.1.version, &a.1.version) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    }));
    v.dedup_by(|b, a| a.1.id == b.1.id);
    v
}

/// Setur viðbót upp úr pakka (eldri útgáfa sömu viðbótar víkur). Viðbótin má ekki vera í
/// gangi (sjá `Host::stop`).
pub fn install(file: &Path) -> Result<Manifest, String> {
    let m = read_package(file)?;
    let root = plugins_dir();
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let tmp = root.join(format!(".{}-ny", m.id));
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp).map_err(|e| e.to_string())?;
    }
    crate::ziputil::extract(file, &tmp)?;
    let dir = root.join(&m.id);
    if dir.exists() {
        // eldri útgáfan til hliðar fyrst, svo hægt sé að skila henni ef eitthvað bregst
        let old = root.join(format!(".{}-gomul", m.id));
        let _ = std::fs::remove_dir_all(&old);
        if std::fs::rename(&dir, &old).is_err() {
            // eldri útgáfan er í notkun (flipaviðbót sem er hlaðin inn): sú nýja bíður þar til
            // ReelNotes er opnað næst
            let pending = root.join(format!(".{}-bida", m.id));
            let _ = std::fs::remove_dir_all(&pending);
            std::fs::rename(&tmp, &pending).map_err(|e| e.to_string())?;
            return Err(PENDING.to_string());
        }
        if let Err(e) = std::fs::rename(&tmp, &dir) {
            let _ = std::fs::rename(&old, &dir);
            return Err(e.to_string());
        }
        let _ = std::fs::remove_dir_all(&old);
    } else {
        std::fs::rename(&tmp, &dir).map_err(|e| e.to_string())?;
    }
    #[cfg(unix)]
    if let Some(run) = m.run_file() {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir.join(run), std::fs::Permissions::from_mode(0o755));
    }
    Ok(m)
}

/// `install` skilar þessu þegar nýja útgáfan bíður næstu ræsingar ReelNotes.
pub const PENDING: &str = "pending-restart";

/// Uppfærslur sem biðu (eldri útgáfan var í notkun): settar á sinn stað við ræsingu.
fn apply_pending() {
    let root = plugins_dir();
    let Ok(rd) = std::fs::read_dir(&root) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some(id) = name.strip_prefix('.').and_then(|n| n.strip_suffix("-bida")) {
            let dir = root.join(id);
            let _ = std::fs::remove_dir_all(&dir);
            let _ = std::fs::rename(e.path(), &dir);
        }
    }
}

/// Fjarlægir uppsetta viðbót (stillingar hennar sjálfrar haldast).
pub fn remove(id: &str) -> Result<(), String> {
    let dir = plugins_dir().join(id);
    std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())
}

/// Skilaboð frá viðbót til ReelNotes.
#[derive(Debug)]
pub enum FromPlugin {
    /// Opna skrá í Rýna.
    Open(PathBuf),
    /// Sýna skrá eða möppu í safninu.
    Reveal(PathBuf),
    /// Tilkynning (texti, villa?).
    Toast(String, bool),
}

struct Running {
    child: Child,
    stdin: Option<ChildStdin>,
}

/// Upplýsingar sem viðbót fær um ReelNotes.
pub struct HostInfo {
    pub user: String,
    pub shared_folder: String,
    pub library_folder: String,
}

/// Heldur utan um uppsettar viðbætur og þær sem eru í gangi.
pub struct Host {
    pub plugins: Vec<Plugin>,
    /// Viðbætur í sameiginlegu möppunni.
    pub shared: Vec<(PathBuf, Manifest)>,
    shared_rx: Option<Receiver<Vec<(PathBuf, Manifest)>>>,
    running: HashMap<String, Running>,
    tx: Sender<(String, String)>,
    rx: Receiver<(String, String)>,
    /// Viðbótaglugginn opinn.
    pub open: bool,
    pub message: Option<(String, bool)>,
    /// Sameiginlega mappan lesin (einu sinni við ræsingu, svo þegar beðið er um það).
    shared_for: Option<String>,
    /// Segja frá viðbótum í boði þegar sameiginlega mappan hefur verið lesin fyrst, og textinn.
    tell_offers: bool,
    pub offers_note: Option<String>,
    /// Nýjar útgáfur viðbóta á netinu (úr `updates` í plugin.json) og leitin að þeim.
    pub web_offers: Vec<WebOffer>,
    web_rx: Option<Receiver<(Vec<WebOffer>, Vec<String>)>>,
    /// Uppfærsla sem verið er að sækja (auðkenni) og niðurstaðan.
    pub downloading: Option<String>,
    dl_rx: Option<Receiver<Result<PathBuf, String>>>,
    /// Ný útgáfa flipaviðbótar bíður: hún tekur við þegar ReelNotes er endurræst.
    pub restart_needed: bool,
    /// Leitin að uppfærslum var hafin af notandanum (þá er sagt frá niðurstöðunni) og það sem á
    /// að segja.
    web_manual: bool,
    pub web_note: Option<(String, bool)>,
    /// Myndbandsspilarar sem flipaviðbætur sýna (Host::video), geymdir milli ramma.
    pub videos: HashMap<String, (PathBuf, crate::preview::Preview)>,
    /// Flipaviðbætur sem hafa verið hlaðnar inn (eða villan ef það tókst ekki).
    tabs: HashMap<String, Result<Box<dyn reelnotes_plugin_api::Plugin>, String>>,
}

/// Það sem ReelNotes býður flipaviðbót: upplýsingar og beiðnir hennar (opna skrá o.fl.),
/// afgreiddar eftir að hún hefur teiknað.
pub struct Bridge {
    pub ctx: egui::Context,
    pub user: String,
    pub library_folder: Option<PathBuf>,
    pub selected: Vec<PathBuf>,
    pub plugin_dir: PathBuf,
    pub data_dir: PathBuf,
    pub requests: Vec<FromPlugin>,
    /// Video players a plugin shows (Host::video), kept between frames, and which were drawn.
    pub videos: HashMap<String, (PathBuf, crate::preview::Preview)>,
    pub drawn: std::collections::HashSet<String>,
    pub tools: Option<crate::media::Tools>,
    pub volume: f32,
}

impl Bridge {
    fn drag_set(&self, first: &Path) -> Vec<PathBuf> {
        // ein af mörgum völdum skrám dregin: þær allar
        if self.selected.len() > 1 && self.selected.iter().any(|p| p == first) {
            self.selected.clone()
        } else {
            vec![first.to_path_buf()]
        }
    }
}

impl reelnotes_plugin_api::Host for Bridge {
    fn english(&self) -> bool {
        crate::i18n::en()
    }
    fn user_name(&self) -> String {
        self.user.clone()
    }
    fn host_version(&self) -> String {
        crate::updater::current_version().to_string()
    }
    fn library_folder(&self) -> Option<PathBuf> {
        self.library_folder.clone()
    }
    fn selected_files(&self) -> Vec<PathBuf> {
        self.selected.clone()
    }
    fn dragged_files(&self) -> Option<Vec<PathBuf>> {
        egui::DragAndDrop::payload::<crate::edit::LibDrag>(&self.ctx).map(|d| self.drag_set(&d.0))
    }
    fn take_dragged_files(&mut self) -> Option<Vec<PathBuf>> {
        egui::DragAndDrop::take_payload::<crate::edit::LibDrag>(&self.ctx).map(|d| self.drag_set(&d.0))
    }
    fn open_in_review(&mut self, path: &Path) {
        self.requests.push(FromPlugin::Open(path.to_path_buf()));
    }
    fn show_in_library(&mut self, path: &Path) {
        self.requests.push(FromPlugin::Reveal(path.to_path_buf()));
    }
    fn toast(&mut self, text: &str, error: bool) {
        self.requests.push(FromPlugin::Toast(text.to_string(), error));
    }
    fn plugin_dir(&self) -> PathBuf {
        self.plugin_dir.clone()
    }
    fn data_dir(&self) -> PathBuf {
        self.data_dir.clone()
    }
    fn parking_lot(&self) -> *const reelnotes_plugin_api::HostParkingLot {
        &reelnotes_plugin_api::HOST_PARKING_LOT
    }
    fn video_frame(&mut self, ui: &mut egui::Ui, key: &str, path: &Path, rect: egui::Rect, time: f64, playing: bool) -> Option<f64> {
        let Some(tools) = self.tools.clone() else {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, crate::i18n::t("ffmpeg fannst ekki, svo ekki er hægt að spila myndbandið.", "ffmpeg wasn't found, so the video can't be played."), egui::FontId::proportional(13.0), crate::app::OPEN_RED);
            return None;
        };
        let same = self.videos.get(key).map(|(p, _)| p == path).unwrap_or(false);
        if !same {
            match crate::preview::Preview::open(&tools, path.to_path_buf()) {
                Ok(mut p) => {
                    p.standalone = true;
                    p.load_tracks(&tools);
                    // bíður eftir að ýtt sé á spila
                    p.stop();
                    self.videos.insert(key.to_string(), (path.to_path_buf(), p));
                }
                Err(e) => {
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, e, egui::FontId::proportional(13.0), crate::app::OPEN_RED);
                    return None;
                }
            }
        }
        self.drawn.insert(key.to_string());
        let volume = self.volume;
        self.videos.get_mut(key).map(|(_, p)| p.show_frame(ui, rect, &tools, volume, time, playing))
    }
}

/// Mappa fyrir stillingar viðbótar (helst við uppfærslur hennar og ReelNotes).
pub fn data_dir_for(id: &str) -> PathBuf {
    crate::settings::settings_path().with_file_name("plugin-data").join(id)
}

/// Hleður flipaviðbót inn: fingrafar hennar þarf að vera það sama og ReelNotes (sami
/// þýðandi og sama viðmótssafn), annars er hún ekki notuð.
fn load_library(p: &Plugin, bridge: &mut Bridge) -> Result<Box<dyn reelnotes_plugin_api::Plugin>, String> {
    use reelnotes_plugin_api as api;
    let file = p.manifest.library_file().map(|f| p.dir.join(f)).ok_or_else(|| crate::tf!("{} er ekki til fyrir þetta stýrikerfi.", "{} isn't available for this operating system.", p.manifest.name))?;
    unsafe {
        let lib = libloading::Library::new(&file).map_err(|e| crate::tf!("Gat ekki hlaðið {}: {e}", "Couldn't load {}: {e}", p.manifest.name))?;
        let fp: libloading::Symbol<api::FingerprintFn> = lib.get(api::FINGERPRINT_SYMBOL).map_err(|_| crate::tf!("{} er ekki flipaviðbót fyrir ReelNotes.", "{} isn't a ReelNotes tab plugin.", p.manifest.name))?;
        let theirs = std::ffi::CStr::from_ptr(fp()).to_string_lossy().to_string();
        if theirs != api::FINGERPRINT {
            return Err(crate::tf!(
                "{} {} var smíðuð fyrir aðra útgáfu af ReelNotes. Settu upp útgáfu af {} sem passar við ReelNotes {}.",
                "{} {} was built for another version of ReelNotes. Install a version of {} made for ReelNotes {}.",
                p.manifest.name,
                p.manifest.version,
                p.manifest.name,
                crate::updater::current_version()
            ));
        }
        let create: libloading::Symbol<api::CreateFn> = lib.get(api::CREATE_SYMBOL).map_err(|e| e.to_string())?;
        let plugin = create(&bridge.ctx.clone(), bridge);
        // safnið er aldrei losað (kóði þess er í notkun þar til ReelNotes lokast)
        std::mem::forget(lib);
        Ok(plugin)
    }
}

impl Default for Host {
    fn default() -> Self {
        let (tx, rx) = channel();
        apply_pending();
        Host { web_manual: false, web_note: None, videos: HashMap::new(), web_offers: Vec::new(), web_rx: None, downloading: None, dl_rx: None, restart_needed: false, tabs: HashMap::new(), plugins: scan_installed(), shared: Vec::new(), shared_rx: None, running: HashMap::new(), tx, rx, open: false, message: None, shared_for: None, tell_offers: false, offers_note: None }
    }
}

impl Host {
    pub fn rescan(&mut self) {
        self.plugins = scan_installed();
    }

    /// Les sameiginlegu möppuna ef það hefur ekki verið gert fyrir þessa möppu (við ræsingu
    /// og þegar önnur sameiginleg mappa er valin).
    pub fn scan_shared_once(&mut self, shared_root: Option<PathBuf>, me: &str, ctx: &egui::Context) {
        let key = format!("{}|{me}", shared_root.as_ref().map(|p| p.display().to_string()).unwrap_or_default());
        if self.shared_for.as_deref() != Some(key.as_str()) {
            // the first look at the shared folder: say what is offered (once)
            self.tell_offers = self.shared_for.is_none();
            self.shared_for = Some(key);
            self.scan_shared_bg(shared_root, me, ctx);
        }
    }

    /// Les sameiginlegu möppuna í bakgrunni (netdrif geta verið hæg).
    pub fn scan_shared_bg(&mut self, shared_root: Option<PathBuf>, me: &str, ctx: &egui::Context) {
        let Some(root) = shared_root else {
            self.shared.clear();
            return;
        };
        let (tx, rx) = channel();
        let (ctx, me) = (ctx.clone(), me.to_string());
        std::thread::spawn(move || {
            let _ = tx.send(scan_shared(&root, &me));
            ctx.request_repaint();
        });
        self.shared_rx = Some(rx);
    }

    pub fn get(&self, id: &str) -> Option<&Plugin> {
        self.plugins.iter().find(|p| p.manifest.id == id)
    }

    /// Flipaviðbót (teiknar inni í glugga ReelNotes)?
    pub fn is_tab(&self, id: &str) -> bool {
        self.get(id).map(|p| p.manifest.is_tab_library()).unwrap_or(false)
    }

    /// Er flipaviðbótin hlaðin inn (þá er ekki hægt að skipta henni út fyrr en ReelNotes lokast)?
    pub fn tab_loaded(&self, id: &str) -> bool {
        matches!(self.tabs.get(id), Some(Ok(_)))
    }

    /// Kallar á flipaviðbót (hleður henni inn í fyrsta sinn).
    pub fn with_tab(&mut self, id: &str, bridge: &mut Bridge, f: impl FnOnce(&mut dyn reelnotes_plugin_api::Plugin, &mut Bridge)) -> Result<(), String> {
        if !self.tabs.contains_key(id) {
            let p = self.get(id).cloned().ok_or_else(|| crate::tf!("Viðbótin {id} er ekki uppsett.", "The plugin {id} isn't installed."))?;
            let loaded = load_library(&p, bridge);
            self.tabs.insert(id.to_string(), loaded);
        }
        match self.tabs.get_mut(id) {
            Some(Ok(p)) => {
                if let Some(e) = p.failed() {
                    return Err(crate::tf!("Viðbótin hætti að virka ({e}). Lokaðu ReelNotes og opnaðu aftur.", "The plugin stopped working ({e}). Close ReelNotes and open it again."));
                }
                f(p.as_mut(), bridge);
                Ok(())
            }
            Some(Err(e)) => Err(e.clone()),
            None => Err("not loaded".into()),
        }
    }

    /// Flipaviðbætur sem eru hlaðnar inn fá að vinna í hverjum ramma (líka á öðrum flipum).
    pub fn tick_tabs(&mut self, mut bridge_for: impl FnMut(&str) -> Bridge) -> Vec<FromPlugin> {
        let mut out = Vec::new();
        for (id, t) in self.tabs.iter_mut() {
            if let Ok(p) = t {
                if p.failed().is_none() {
                    let mut b = bridge_for(id);
                    let ctx = b.ctx.clone();
                    p.tick(&ctx, &mut b);
                    out.append(&mut b.requests);
                }
            }
        }
        out
    }

    /// ReelNotes er að loka: flipaviðbætur vista það sem þarf.
    pub fn save_tabs(&mut self) {
        for p in self.tabs.values_mut().flatten() {
            p.save();
        }
    }

    pub fn is_running(&mut self, id: &str) -> bool {
        match self.running.get_mut(id) {
            Some(r) => matches!(r.child.try_wait(), Ok(None)),
            None => false,
        }
    }

    /// Viðbætur í sameiginlegu möppunni sem eru nýjar hér eða nýrri en sú uppsetta.
    pub fn offers(&self) -> Vec<(PathBuf, Manifest, bool)> {
        self.shared
            .iter()
            .filter_map(|(p, m)| match self.get(&m.id) {
                None => Some((p.clone(), m.clone(), false)),
                Some(i) if newer(&m.version, &i.manifest.version) => Some((p.clone(), m.clone(), true)),
                _ => None,
            })
            .collect()
    }

    /// Ræsir viðbótina (ef hún er ekki þegar í gangi) og sendir henni skilaboð.
    pub fn send(&mut self, id: &str, msg: Value, info: &HostInfo, ctx: &egui::Context) -> Result<(), String> {
        if !self.is_running(id) {
            self.launch(id, info, ctx)?;
        }
        let r = self.running.get_mut(id).ok_or("not running")?;
        let ok = r.stdin.as_mut().map(|w| writeln!(w, "{msg}").and_then(|_| w.flush()).is_ok()).unwrap_or(false);
        if ok {
            Ok(())
        } else {
            Err(crate::i18n::t("Náði ekki sambandi við viðbótina.", "Couldn't reach the plugin.").into())
        }
    }

    /// Opnar viðbótina (eða færir gluggann hennar fram ef hún er þegar opin).
    pub fn show(&mut self, id: &str, info: &HostInfo, ctx: &egui::Context) -> Result<(), String> {
        let running = self.is_running(id);
        if running {
            self.send(id, json!({"type": "show", "library_folder": info.library_folder}), info, ctx)
        } else {
            self.launch(id, info, ctx)
        }
    }

    /// Aðgerð úr hægrismellsvalmynd safnsins.
    pub fn action(&mut self, id: &str, action: &str, files: &[PathBuf], info: &HostInfo, ctx: &egui::Context) -> Result<(), String> {
        let files: Vec<String> = files.iter().map(|p| p.display().to_string()).collect();
        self.send(id, json!({"type": "action", "action": action, "files": files, "library_folder": info.library_folder}), info, ctx)
    }

    fn launch(&mut self, id: &str, info: &HostInfo, ctx: &egui::Context) -> Result<(), String> {
        let plugin = self.get(id).cloned().ok_or_else(|| crate::tf!("Viðbótin {id} er ekki uppsett.", "The plugin {id} isn't installed."))?;
        plugin.manifest.check()?;
        let exe = plugin.exe().filter(|p| p.is_file()).ok_or_else(|| crate::tf!("Forrit viðbótarinnar {} fannst ekki.", "The program of the plugin {} wasn't found.", plugin.manifest.name))?;
        let lang = if crate::i18n::en() { "en" } else { "is" };
        let mut c = Command::new(&exe);
        c.args(&plugin.manifest.args)
            .current_dir(&plugin.dir)
            .env("REELNOTES_PLUGIN_API", API.to_string())
            .env("REELNOTES_VERSION", crate::updater::current_version())
            .env("REELNOTES_LANG", lang)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let mut child = c.spawn().map_err(|e| crate::tf!("Gat ekki opnað {}: {e}", "Couldn't open {}: {e}", plugin.manifest.name))?;
        let stdout = child.stdout.take();
        let mut stdin = child.stdin.take();
        if let Some(out) = stdout {
            let (tx, id2, ctx) = (self.tx.clone(), id.to_string(), ctx.clone());
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines() {
                    let Ok(line) = line else { break };
                    if tx.send((id2.clone(), line)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }
        let hello = json!({
            "type": "hello",
            "api": API,
            "host": "ReelNotes",
            "host_version": crate::updater::current_version(),
            "lang": lang,
            "user": info.user,
            "shared_folder": info.shared_folder,
            "library_folder": info.library_folder,
        });
        if let Some(w) = stdin.as_mut() {
            let _ = writeln!(w, "{hello}").and_then(|_| w.flush());
        }
        self.running.insert(id.to_string(), Running { child, stdin });
        Ok(())
    }

    /// Lokar viðbótinni (t.d. áður en ný útgáfa er sett upp): biður hana fyrst um að hætta.
    pub fn stop(&mut self, id: &str) {
        if let Some(mut r) = self.running.remove(id) {
            if let Some(w) = r.stdin.as_mut() {
                let _ = writeln!(w, "{}", json!({"type": "quit"})).and_then(|_| w.flush());
            }
            r.stdin = None;
            let until = Instant::now() + Duration::from_secs(4);
            while Instant::now() < until {
                if !matches!(r.child.try_wait(), Ok(None)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = r.child.kill();
            let _ = r.child.wait();
        }
    }

    /// ReelNotes er að loka: viðbætur fá að vita það (þær ráða hvort þær loka líka).
    pub fn host_closing(&mut self) {
        for r in self.running.values_mut() {
            if let Some(w) = r.stdin.as_mut() {
                let _ = writeln!(w, "{}", json!({"type": "host_closing"})).and_then(|_| w.flush());
            }
        }
    }

    /// Skilaboð frá viðbótum síðan síðast.
    pub fn poll(&mut self) -> Vec<(String, FromPlugin)> {
        if let Some(v) = self.shared_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.shared = v;
            self.shared_rx = None;
            // at start: tell about plugins offered (to everyone, or to me) that aren't installed
            if std::mem::take(&mut self.tell_offers) {
                let lines: Vec<String> = self
                    .offers()
                    .iter()
                    .map(|(p, m, update)| {
                        let whom = if is_personal(p) { crate::i18n::t(" (boðin þér)", " (offered to you)") } else { "" };
                        if *update {
                            crate::tf!("Ný útgáfa í boði: {} {}{whom}", "New version offered: {} {}{whom}", m.name, m.version)
                        } else {
                            crate::tf!("Viðbót í boði: {} {}{whom}", "Plugin offered: {} {}{whom}", m.name, m.version)
                        }
                    })
                    .collect();
                if !lines.is_empty() {
                    self.offers_note = Some(crate::tf!("{} – Viðbætur", "{} – Plugins", lines.join("; ")));
                }
            }
        }
        let mut out = Vec::new();
        while let Ok((id, line)) = self.rx.try_recv() {
            let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
            let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            let msg = match s("type").as_str() {
                "open" if !s("path").is_empty() => FromPlugin::Open(PathBuf::from(s("path"))),
                "reveal" if !s("path").is_empty() => FromPlugin::Reveal(PathBuf::from(s("path"))),
                "toast" if !s("text").is_empty() => FromPlugin::Toast(s("text"), v.get("error").and_then(|e| e.as_bool()).unwrap_or(false)),
                _ => continue,
            };
            out.push((id, msg));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package(dir: &Path, manifest: &str) -> PathBuf {
        let file = dir.join("prufa.rnplugin");
        let f = std::fs::File::create(&file).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let o = zip::write::SimpleFileOptions::default();
        zw.start_file(MANIFEST, o).unwrap();
        zw.write_all(manifest.as_bytes()).unwrap();
        zw.start_file("bin/prufa.exe", o).unwrap();
        zw.write_all(b"x").unwrap();
        zw.finish().unwrap();
        file
    }

    /// shots/test.rnplugin (ef til): athugar raunverulegan viðbótarpakka.
    #[test]
    fn real_package_if_given() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("shots").join("test.rnplugin");
        if !p.is_file() {
            return;
        }
        let m = read_package(&p).expect("package is valid");
        assert!(m.run_file().is_some());
        println!("{} {} actions={} tab={}", m.name, m.version, m.actions.len(), m.tab);
    }

    #[test]
    fn package_manifest_is_read_and_checked() {
        let dir = std::env::temp_dir().join(format!("reelnotes-plugin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let good = r#"{"id":"prufa","name":"Prufa","version":"1.2.0","run":{"windows":"bin/prufa.exe","macos":"bin/prufa","linux":"bin/prufa"},"tab":true,
            "actions":[{"id":"senda","label_is":"Senda","label_en":"Send","extensions":["mp4","JPG"]}]}"#;
        let m = read_package(&package(&dir, good)).unwrap();
        assert_eq!(m.id, "prufa");
        assert!(m.tab);
        assert!(m.actions[0].fits(Path::new("a.MP4")) && m.actions[0].fits(Path::new("b.jpg")) && !m.actions[0].fits(Path::new("c.txt")));
        let too_new = good.replace(r#""id":"prufa""#, r#""id":"prufa","api":99"#);
        assert!(read_package(&package(&dir, &too_new)).is_err());
        let escape = good.replace("bin/prufa.exe", "../prufa.exe").replace("bin/prufa\"", "../prufa\"");
        assert!(read_package(&package(&dir, &escape)).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(newer("1.0.10", "1.0.9") && !newer("1.0.4", "1.0.4"));
    }

    #[test]
    fn offers_to_everyone_or_one_person() {
        let base = std::env::temp_dir().join(format!("reelnotes-offer-{}", std::process::id()));
        let (src, root) = (base.join("src"), base.join("shared"));
        std::fs::create_dir_all(&src).unwrap();
        let man = |id: &str, v: &str| format!(r#"{{"id":"{id}","name":"{id}","version":"{v}","run":{{"windows":"bin/prufa.exe","macos":"bin/prufa","linux":"bin/prufa"}}}}"#);
        // öllum: allir sjá
        offer(&root, &package(&src, &man("alla", "1.0.0")), None).unwrap();
        // bara Önnu: Anna sér, Jón ekki
        let p = offer(&root, &package(&src, &man("einka", "2.0.0")), Some("Anna Jóns")).unwrap();
        assert_eq!(p.id, "einka");
        let anna = scan_shared(&root, "anna jóns");
        let jon = scan_shared(&root, "Jón");
        assert_eq!(anna.len(), 2);
        assert_eq!(jon.len(), 1);
        assert!(anna.iter().any(|(f, m)| m.id == "einka" && is_personal(f)));
        assert!(jon.iter().all(|(f, _)| !is_personal(f)));
        // sama viðbót boðin öllum (eldri) og mér (nýrri): sú nýjasta ein birtist
        offer(&root, &package(&src, &man("einka", "1.5.0")), None).unwrap();
        let anna = scan_shared(&root, "Anna Jóns");
        let e: Vec<_> = anna.iter().filter(|(_, m)| m.id == "einka").collect();
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].1.version, "2.0.0");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Ný útgáfa uppsettrar viðbótar á netinu.
#[derive(Clone, Debug)]
pub struct WebOffer {
    pub id: String,
    pub name: String,
    pub version: String,
    pub asset: crate::updater::Asset,
}

/// Pakkinn fyrir þessa tölvu í útgáfu viðbótar (…-windows.rnplugin / …-mac.rnplugin).
fn asset_for_here(assets: &[crate::updater::Asset]) -> Option<crate::updater::Asset> {
    let os = if cfg!(windows) { "-windows" } else if cfg!(target_os = "macos") { "-mac" } else { "-linux" };
    let ext = format!(".{EXT}");
    assets
        .iter()
        .find(|a| {
            let n = a.name.to_lowercase();
            n.ends_with(&ext) && n.contains(os)
        })
        .cloned()
}

impl Host {
    /// Leitar að nýjum útgáfum viðbóta á netinu (í bakgrunni), þeirra sem segja hvar þær eru
    /// gefnar út (`updates`). Kallað þegar ReelNotes leitar að eigin uppfærslum.
    pub fn check_web(&mut self, ctx: &egui::Context, manual: bool) {
        self.web_manual = manual;
        if self.web_rx.is_some() {
            return;
        }
        let list: Vec<(String, String, String, String)> = self
            .plugins
            .iter()
            .filter_map(|p| p.manifest.updates.clone().filter(|r| !r.trim().is_empty()).map(|r| (p.manifest.id.clone(), p.manifest.name.clone(), p.manifest.version.clone(), r)))
            .collect();
        if list.is_empty() {
            if manual {
                self.web_note = Some((
                    crate::i18n::t(
                        "Engin uppsett viðbót segir hvar nýjar útgáfur hennar fást; þær koma þá af sameiginlega svæðinu.",
                        "No installed plugin says where its new versions are published; they come from the shared server instead.",
                    )
                    .to_string(),
                    false,
                ));
            }
            return;
        }
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut found = Vec::new();
            let mut notes = Vec::new();
            for (id, name, have, repo) in list {
                let rel = match crate::updater::fetch_release(&repo) {
                    Ok(r) => r,
                    Err(e) => {
                        notes.push(crate::tf!("{name}: gat ekki leitað ({e})", "{name}: couldn't check ({e})"));
                        continue;
                    }
                };
                if !newer(&rel.version(), &have) {
                    let there = rel.version();
                    notes.push(if newer(&have, &there) {
                        // the page has only older versions: new ones haven't been published there
                        crate::tf!(
                            "Engin nýrri útgáfa af {name} er á uppfærslusíðunni ({repo}); þar er nýjust {there}, þú ert með {have}. Nýjar útgáfur geta líka komið af sameiginlega svæðinu.",
                            "No newer version of {name} is on its update page ({repo}); the newest there is {there}, you have {have}. New versions can also come from the shared server."
                        )
                    } else {
                        crate::tf!("{name} {have} er nýjasta útgáfan.", "{name} {have} is the newest version.")
                    });
                    continue;
                }
                match asset_for_here(&rel.assets) {
                    Some(asset) => found.push(WebOffer { id, name, version: rel.version(), asset }),
                    // a newer release without a plugin file for this computer
                    None => notes.push(crate::tf!(
                        "{name}: útgáfa {} á netinu er ekki með viðbótarskrá fyrir þessa tölvu.",
                        "{name}: version {} online has no plugin file for this computer.",
                        rel.version()
                    )),
                }
            }
            let _ = tx.send((found, notes));
            ctx.request_repaint();
        });
        self.web_rx = Some(rx);
    }

    /// Sækir uppfærslu (í bakgrunni); `poll_web` skilar skránni þegar hún er komin.
    pub fn download(&mut self, offer: &WebOffer, ctx: &egui::Context) {
        if self.dl_rx.is_some() {
            return;
        }
        self.downloading = Some(offer.id.clone());
        let (tx, rx) = channel();
        let (asset, ctx) = (offer.asset.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(crate::updater::download_asset(&asset));
            ctx.request_repaint();
        });
        self.dl_rx = Some(rx);
    }

    /// Niðurstöður leitar og niðurhals: skrá sem var sótt og á að setja upp.
    pub fn poll_web(&mut self) -> Option<Result<PathBuf, String>> {
        if let Some((v, notes)) = self.web_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            if self.web_manual {
                let mut all: Vec<String> = v.iter().map(|o| crate::tf!("Ný útgáfa: {} {} (Viðbætur › Uppfæra)", "New version: {} {} (Plugins › Update)", o.name, o.version)).collect();
                all.extend(notes);
                self.web_note = Some((all.join("\n"), false));
            }
            self.web_offers = v;
            self.web_rx = None;
        }
        let got = self.dl_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if got.is_some() {
            self.dl_rx = None;
            self.downloading = None;
        }
        got
    }

    /// Uppfærslur á netinu sem eru nýrri en það sem er uppsett.
    pub fn web_updates(&self) -> Vec<WebOffer> {
        self.web_offers
            .iter()
            .filter(|o| self.get(&o.id).map(|p| newer(&o.version, &p.manifest.version)).unwrap_or(false))
            .cloned()
            .collect()
    }
}
