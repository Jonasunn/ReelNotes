//! Vefmyndbönd: sækir myndbönd af YouTube, TikTok, Vimeo, Instagram o.fl. í opnu möppuna.
//!
//! Sama aðferð og Stacher notar: forritið `yt-dlp` sækir myndbandið, `ffmpeg` setur mynd og
//! hljóð saman og `deno` leysir JavaScript-þrautir YouTube. ReelNotes notar þau tól sem eru
//! þegar á tölvunni (við hliðina á forritinu, í PATH eða í möppu Stacher) og sækir annars
//! nýjustu útgáfu frá GitHub í eigin möppu (`tools/`).

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Gæði sem hægt er að velja.
pub const QUALITIES: [(&str, &str); 4] = [
    ("Besta MP4 (H.264)", "Best MP4 (H.264)"),
    ("Hæsta upplausn", "Highest resolution"),
    ("MP4, mest 720p", "MP4, up to 720p"),
    ("Aðeins hljóð (MP3)", "Audio only (MP3)"),
];

/// Viðbætur sem yt-dlp skilur eftir á meðan það sækir.
const TEMP_EXT: [&str; 3] = [".part", ".ytdl", ".temp"];

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Bíður eftir tólunum (eða að þau séu sótt).
    Waiting,
    Running,
    /// Mynd og hljóð sett saman.
    Finishing,
    Done(PathBuf),
    Failed(String),
    Cancelled,
}

pub struct Job {
    pub id: u64,
    pub url: String,
    pub dir: PathBuf,
    pub quality: usize,
    pub title: String,
    /// 0..1 í núverandi hluta (mynd, svo hljóð).
    pub progress: f32,
    /// Hve mörg skref (mynd / hljóð) eru búin.
    pub part: u32,
    pub speed: String,
    pub eta: String,
    pub status: Status,
    child: Arc<Mutex<Option<Child>>>,
    /// Skráarnafnið sem yt-dlp ætlar að nota (til að hreinsa hálfsóttar skrár).
    planned: Arc<Mutex<Option<PathBuf>>>,
}

impl Job {
    pub fn active(&self) -> bool {
        matches!(self.status, Status::Waiting | Status::Running | Status::Finishing)
    }
}

enum Msg {
    Title(u64, String),
    Planned(u64, PathBuf),
    Progress(u64, f32, String, String),
    Finishing(u64),
    Done(u64, PathBuf),
    Failed(u64, String),
    Tools(Result<Tools, String>),
    ToolNote(String),
}

#[derive(Clone, Debug)]
pub struct Tools {
    pub ytdlp: PathBuf,
    /// JavaScript-keyrsla fyrir YouTube (ef hún fannst).
    pub deno: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub enum ToolState {
    Unknown,
    Fetching(String),
    Ready(Tools),
    Missing(String),
}

pub struct WebDl {
    pub url: String,
    pub quality: usize,
    pub jobs: Vec<Job>,
    pub tools: ToolState,
    /// Skrár sem kláruðust síðan síðast var spurt (safnið endurnýjað).
    pub finished: Vec<PathBuf>,
    next_id: u64,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    data_dir: PathBuf,
}

fn hide(c: &mut Command) {
    #[cfg(windows)]
    {
        c.creation_flags(0x0800_0000);
    }
    let _ = c;
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

/// Staðir þar sem tólið gæti þegar verið, í þessari röð.
fn find_tool(data_dir: &Path, name: &str) -> Option<PathBuf> {
    let file = exe(name);
    let mut cands: Vec<PathBuf> = vec![data_dir.join("tools").join(&file)];
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        cands.push(d.join(&file));
    }
    if let Some(paths) = std::env::var_os("PATH") {
        cands.extend(std::env::split_paths(&paths).map(|p| p.join(&file)));
    }
    if let Some(h) = home() {
        // Stacher geymir tólin sín hér; deno setur sig upp í ~/.deno/bin.
        cands.push(h.join(".stacher").join(&file));
        cands.push(h.join(".deno").join("bin").join(&file));
    }
    if !cfg!(windows) {
        for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
            cands.push(Path::new(d).join(&file));
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

fn curl() -> Command {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    hide(&mut c);
    c
}

fn fetch(url: &str, to: &Path) -> Result<(), String> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = to.with_extension("download");
    let out = curl().args(["-fsSL", "--retry", "2", "-o"]).arg(&tmp).arg(url).output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let _ = std::fs::remove_file(to);
    std::fs::rename(&tmp, to).map_err(|e| e.to_string())
}

#[cfg(unix)]
fn make_exec(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755));
}
#[cfg(not(unix))]
fn make_exec(_: &Path) {}

fn ytdlp_url() -> &'static str {
    if cfg!(windows) {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
    }
}

fn deno_url() -> &'static str {
    if cfg!(windows) {
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip"
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        "https://github.com/denoland/deno/releases/latest/download/deno-aarch64-apple-darwin.zip"
    } else if cfg!(target_os = "macos") {
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-apple-darwin.zip"
    } else {
        "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-unknown-linux-gnu.zip"
    }
}

/// Finnur tólin eða sækir þau. Keyrir í bakgrunni.
fn prepare(data_dir: &Path, tx: &Sender<Msg>) -> Result<Tools, String> {
    let tools = data_dir.join("tools");
    let ytdlp = match find_tool(data_dir, "yt-dlp") {
        Some(p) => {
            // Okkar eigið eintak: uppfæra (vefsíður breytast oft og gamalt yt-dlp hættir að virka).
            if p.starts_with(&tools) {
                let _ = tx.send(Msg::ToolNote(crate::i18n::t("Uppfæri yt-dlp…", "Updating yt-dlp…").into()));
                let mut c = Command::new(&p);
                c.arg("-U").stdout(Stdio::null()).stderr(Stdio::null());
                hide(&mut c);
                let _ = c.status();
            }
            p
        }
        None => {
            let _ = tx.send(Msg::ToolNote(crate::i18n::t("Sæki yt-dlp (fyrsta skipti, ~20 MB)…", "Downloading yt-dlp (first time, ~20 MB)…").into()));
            let to = tools.join(exe("yt-dlp"));
            fetch(ytdlp_url(), &to).map_err(|e| crate::tf!("Gat ekki sótt yt-dlp: {e}", "Couldn't download yt-dlp: {e}"))?;
            make_exec(&to);
            to
        }
    };
    let deno = match find_tool(data_dir, "deno") {
        Some(p) => Some(p),
        None => {
            let _ = tx.send(Msg::ToolNote(crate::i18n::t("Sæki deno fyrir YouTube (fyrsta skipti, ~45 MB)…", "Downloading deno for YouTube (first time, ~45 MB)…").into()));
            let zip = tools.join("deno.zip");
            let got = fetch(deno_url(), &zip).and_then(|_| {
                let ok = Command::new("tar").arg("-xf").arg(&zip).arg("-C").arg(&tools).status().map(|s| s.success()).unwrap_or(false);
                let _ = std::fs::remove_file(&zip);
                let p = tools.join(exe("deno"));
                if ok && p.is_file() {
                    make_exec(&p);
                    Ok(p)
                } else {
                    Err("tar".into())
                }
            });
            // án deno virka flestar síður samt (bara YouTube þarf það)
            got.ok()
        }
    };
    Ok(Tools { ytdlp, deno })
}

/// Er þetta slóð á vefsíðu?
pub fn looks_like_url(s: &str) -> bool {
    let l = s.trim().to_lowercase();
    (l.starts_with("http://") || l.starts_with("https://")) && l.len() > 10 && !l.contains(' ')
}

/// Allar slóðir í textanum (ein eða fleiri, aðskildar með bili eða línuskilum).
pub fn urls_in(text: &str) -> Vec<String> {
    text.split_whitespace().map(|s| s.trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>')).filter(|s| looks_like_url(s)).map(str::to_string).collect()
}

/// Rök fyrir yt-dlp. Skráarnafnið er titill myndbandsins (stytt) með auðkenni þess.
pub fn args_for(url: &str, dir: &Path, quality: usize, ffmpeg: Option<&Path>) -> Vec<String> {
    let mut a: Vec<String> = vec![
        "--newline".into(),
        "--no-colors".into(),
        "--no-playlist".into(),
        "--progress".into(),
        "--windows-filenames".into(),
        "--no-mtime".into(),
        "--progress-template".into(),
        "download:RNPROG %(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s".into(),
        "--print".into(),
        "before_dl:RNTITLE %(title)s".into(),
        "--print".into(),
        "before_dl:RNNAME %(filename)s".into(),
        "--print".into(),
        "after_move:RNFILE %(filepath)s".into(),
        "-P".into(),
        dir.display().to_string(),
        "-o".into(),
        "%(title).120B [%(id)s].%(ext)s".into(),
    ];
    if let Some(ff) = ffmpeg {
        a.push("--ffmpeg-location".into());
        a.push(ff.display().to_string());
    }
    match quality {
        // H.264 og AAC: opnast alls staðar (Premiere, PowerPoint, símar) og í klippiflipanum
        0 => a.extend(["-f", "bv*+ba/b", "-S", "vcodec:h264,res,acodec:aac", "--merge-output-format", "mp4"].map(String::from)),
        1 => a.extend(["-f", "bv*+ba/b", "--merge-output-format", "mp4/mkv"].map(String::from)),
        2 => a.extend(["-f", "bv*+ba/b", "-S", "vcodec:h264,res:720,acodec:aac", "--merge-output-format", "mp4"].map(String::from)),
        _ => a.extend(["-f", "ba/b", "-x", "--audio-format", "mp3", "--audio-quality", "0"].map(String::from)),
    }
    a.push("--".into());
    a.push(url.to_string());
    a
}

fn parse_pct(s: &str) -> Option<f32> {
    s.trim().trim_end_matches('%').trim().parse::<f32>().ok().map(|v| (v / 100.0).clamp(0.0, 1.0))
}

/// Ein lína frá yt-dlp → skilaboð.
fn line_msg(id: u64, line: &str) -> Option<Msg> {
    let line = line.trim_end();
    if let Some(r) = line.strip_prefix("RNPROG ") {
        let mut it = r.split('|');
        let pct = parse_pct(it.next().unwrap_or(""))?;
        let speed = it.next().unwrap_or("").trim().to_string();
        let eta = it.next().unwrap_or("").trim().to_string();
        let clean = |s: String| if s.contains("Unknown") || s == "NA" { String::new() } else { s };
        return Some(Msg::Progress(id, pct, clean(speed), clean(eta)));
    }
    if let Some(t) = line.strip_prefix("RNTITLE ") {
        return Some(Msg::Title(id, t.trim().to_string()));
    }
    if let Some(n) = line.strip_prefix("RNNAME ") {
        return Some(Msg::Planned(id, PathBuf::from(n.trim())));
    }
    if let Some(f) = line.strip_prefix("RNFILE ") {
        return Some(Msg::Done(id, PathBuf::from(f.trim())));
    }
    if line.starts_with("[Merger]") || line.starts_with("[ExtractAudio]") || line.starts_with("[VideoConvertor]") || line.starts_with("[FixupM3u8]") {
        return Some(Msg::Finishing(id));
    }
    None
}

/// Villuboð yt-dlp á mannamáli (það algengasta).
fn friendly_error(raw: &str) -> String {
    let l = raw.to_lowercase();
    let t = crate::i18n::t;
    if l.contains("unsupported url") {
        t("Þessi síða er ekki studd, eða slóðin vísar ekki á myndband.", "This site isn't supported, or the link doesn't point to a video.").into()
    } else if l.contains("private") || l.contains("sign in") || l.contains("login") || l.contains("log in") {
        t("Myndbandið er lokað eða krefst innskráningar.", "The video is private or needs you to sign in.").into()
    } else if l.contains("not available") || l.contains("unavailable") || l.contains("removed") {
        t("Myndbandið er ekki aðgengilegt (fjarlægt eða lokað á þessu svæði).", "The video isn't available (removed or blocked in this region).").into()
    } else if l.contains("unable to download webpage") || l.contains("getaddrinfo") || l.contains("timed out") {
        t("Náði ekki sambandi við síðuna. Er tölvan tengd netinu?", "Couldn't reach the site. Is the computer online?").into()
    } else if l.contains("permission denied") || l.contains("access is denied") {
        t("Mátti ekki skrifa í möppuna.", "Not allowed to write to the folder.").into()
    } else if raw.trim().is_empty() {
        t("Tókst ekki að sækja myndbandið.", "Couldn't download the video.").into()
    } else {
        raw.trim().trim_start_matches("ERROR:").trim().to_string()
    }
}

fn run(job_id: u64, url: String, dir: PathBuf, quality: usize, tools: Tools, child_slot: Arc<Mutex<Option<Child>>>, tx: Sender<Msg>) {
    let ffmpeg = crate::cutline::media::tool("ffmpeg");
    let mut c = Command::new(&tools.ytdlp);
    c.args(args_for(&url, &dir, quality, ffmpeg.as_deref()))
        .current_dir(&dir)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // deno í PATH: yt-dlp finnur það sjálft og notar fyrir YouTube
    if let Some(d) = tools.deno.as_ref().and_then(|d| d.parent()) {
        let mut paths = vec![d.to_path_buf()];
        if let Some(p) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&p));
        }
        if let Ok(joined) = std::env::join_paths(paths) {
            c.env("PATH", joined);
        }
    }
    hide(&mut c);
    let mut child = match c.spawn() {
        Ok(ch) => ch,
        Err(e) => {
            let _ = tx.send(Msg::Failed(job_id, format!("yt-dlp: {e}")));
            return;
        }
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    *child_slot.lock().unwrap() = Some(child);
    let err_text = Arc::new(Mutex::new(String::new()));
    let et = err_text.clone();
    let err_thread = std::thread::spawn(move || {
        if let Some(s) = stderr {
            for line in BufReader::new(s).split(b'\n').map_while(Result::ok) {
                let line = String::from_utf8_lossy(&line).trim().to_string();
                if line.starts_with("ERROR") {
                    *et.lock().unwrap() = line;
                }
            }
        }
    });
    let mut done: Option<PathBuf> = None;
    if let Some(s) = stdout {
        for line in BufReader::new(s).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line).to_string();
            match line_msg(job_id, &line) {
                // skráin er tilkynnt þegar yt-dlp hefur lokið sér af
                Some(Msg::Done(_, p)) => done = Some(p),
                Some(m) => {
                    let _ = tx.send(m);
                }
                None => {}
            }
        }
    }
    let _ = err_thread.join();
    let status = child_slot.lock().unwrap().take().and_then(|mut ch| ch.wait().ok());
    let ok = status.map(|s| s.success()).unwrap_or(false);
    match done {
        Some(p) if ok || p.is_file() => {
            let _ = tx.send(Msg::Done(job_id, p));
        }
        _ => {
            let e = err_text.lock().unwrap().clone();
            let _ = tx.send(Msg::Failed(job_id, friendly_error(&e)));
        }
    }
}

/// Hreinsar hálfsóttar skrár (eftir að hætt var við).
fn remove_partials(dir: &Path, planned: &Path) {
    let Some(stem) = planned.file_stem().map(|s| s.to_string_lossy().to_string()) else { return };
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with(&stem) && (TEMP_EXT.iter().any(|x| name.ends_with(x)) || name[stem.len()..].starts_with(".f")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

impl WebDl {
    pub fn new(data_dir: PathBuf) -> WebDl {
        let (tx, rx) = channel();
        WebDl { url: String::new(), quality: 0, jobs: Vec::new(), tools: ToolState::Unknown, finished: Vec::new(), next_id: 1, tx, rx, data_dir }
    }

    pub fn busy(&self) -> bool {
        self.jobs.iter().any(Job::active) || matches!(self.tools, ToolState::Fetching(_))
    }

    fn ensure_tools(&mut self, ctx: &eframe::egui::Context) {
        if matches!(self.tools, ToolState::Unknown | ToolState::Missing(_)) {
            self.tools = ToolState::Fetching(crate::i18n::t("Leita að yt-dlp…", "Looking for yt-dlp…").into());
            let tx = self.tx.clone();
            let dir = self.data_dir.clone();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let r = prepare(&dir, &tx);
                let _ = tx.send(Msg::Tools(r));
                c.request_repaint();
            });
        }
    }

    /// Setur allar slóðirnar í reitnum í röð til að sækja í `dir`.
    pub fn start(&mut self, ctx: &eframe::egui::Context, dir: PathBuf) -> usize {
        let urls = urls_in(&self.url);
        for u in &urls {
            let id = self.next_id;
            self.next_id += 1;
            self.jobs.insert(
                0,
                Job {
                    id,
                    url: u.clone(),
                    dir: dir.clone(),
                    quality: self.quality,
                    title: String::new(),
                    progress: 0.0,
                    part: 0,
                    speed: String::new(),
                    eta: String::new(),
                    status: Status::Waiting,
                    child: Arc::new(Mutex::new(None)),
                    planned: Arc::new(Mutex::new(None)),
                },
            );
        }
        if !urls.is_empty() {
            self.url.clear();
            self.ensure_tools(ctx);
            self.launch_waiting(ctx);
        }
        urls.len()
    }

    fn launch_waiting(&mut self, ctx: &eframe::egui::Context) {
        let ToolState::Ready(tools) = &self.tools else { return };
        // Mest tvö í einu svo netið (og netdrifið) kafni ekki.
        let running = self.jobs.iter().filter(|j| matches!(j.status, Status::Running | Status::Finishing)).count();
        let mut slots = 2usize.saturating_sub(running);
        for j in self.jobs.iter_mut().rev() {
            if slots == 0 {
                break;
            }
            if j.status == Status::Waiting {
                slots -= 1;
                j.status = Status::Running;
                let (id, url, dir, q, tools, slot, tx, c) = (j.id, j.url.clone(), j.dir.clone(), j.quality, tools.clone(), j.child.clone(), self.tx.clone(), ctx.clone());
                std::thread::spawn(move || {
                    run(id, url, dir, q, tools, slot, tx);
                    c.request_repaint();
                });
            }
        }
    }

    pub fn cancel(&mut self, id: u64) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            if let Some(ch) = j.child.lock().unwrap().as_mut() {
                let _ = ch.kill();
            }
            j.status = Status::Cancelled;
            let planned = j.planned.lock().unwrap().clone();
            let dir = j.dir.clone();
            std::thread::spawn(move || {
                // yt-dlp sleppir skránum þegar það hættir
                std::thread::sleep(std::time::Duration::from_millis(800));
                if let Some(p) = planned {
                    remove_partials(&dir, &p);
                }
            });
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.jobs.retain(|j| j.id != id || j.active());
    }

    pub fn clear_finished(&mut self) {
        self.jobs.retain(Job::active);
    }

    pub fn retry(&mut self, ctx: &eframe::egui::Context, id: u64) {
        if let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) {
            j.status = Status::Waiting;
            j.progress = 0.0;
            j.part = 0;
        }
        self.ensure_tools(ctx);
        self.launch_waiting(ctx);
    }

    /// Les skilaboð úr bakgrunninum. Kallað í hverjum ramma.
    pub fn poll(&mut self, ctx: &eframe::egui::Context) {
        let mut any = false;
        while let Ok(m) = self.rx.try_recv() {
            any = true;
            match m {
                Msg::Tools(Ok(t)) => self.tools = ToolState::Ready(t),
                Msg::Tools(Err(e)) => {
                    for j in self.jobs.iter_mut().filter(|j| j.status == Status::Waiting) {
                        j.status = Status::Failed(e.clone());
                    }
                    self.tools = ToolState::Missing(e);
                }
                Msg::ToolNote(n) => self.tools = ToolState::Fetching(n),
                other => {
                    let id = match &other {
                        Msg::Title(i, _) | Msg::Planned(i, _) | Msg::Progress(i, ..) | Msg::Finishing(i) | Msg::Done(i, _) | Msg::Failed(i, _) => *i,
                        _ => continue,
                    };
                    let Some(j) = self.jobs.iter_mut().find(|j| j.id == id) else { continue };
                    if j.status == Status::Cancelled {
                        continue;
                    }
                    match other {
                        Msg::Title(_, t) => j.title = t,
                        Msg::Planned(_, p) => *j.planned.lock().unwrap() = Some(p),
                        Msg::Progress(_, p, s, e) => {
                            // nýr hluti (fyrst mynd, svo hljóð) byrjar aftur í 0
                            if p + 0.5 < j.progress {
                                j.part += 1;
                            }
                            j.progress = p;
                            j.speed = s;
                            j.eta = e;
                            j.status = Status::Running;
                        }
                        Msg::Finishing(_) => j.status = Status::Finishing,
                        Msg::Done(_, p) => {
                            self.finished.push(p.clone());
                            j.progress = 1.0;
                            j.status = Status::Done(p);
                        }
                        Msg::Failed(_, e) => j.status = Status::Failed(e),
                        _ => {}
                    }
                }
            }
        }
        if any {
            self.launch_waiting(ctx);
        }
        if self.busy() {
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
    }

    /// Lýsing á tólunum (neðst í flipanum).
    pub fn tool_note(&self) -> String {
        match &self.tools {
            ToolState::Unknown => match find_tool(&self.data_dir, "yt-dlp") {
                Some(p) => crate::tf!("Notar yt-dlp: {}", "Uses yt-dlp: {}", p.display()),
                None => crate::i18n::t("yt-dlp er sótt sjálfkrafa í fyrsta skipti.", "yt-dlp is downloaded automatically the first time.").into(),
            },
            ToolState::Fetching(s) => s.clone(),
            ToolState::Ready(t) => {
                let mut s = crate::tf!("Notar yt-dlp: {}", "Uses yt-dlp: {}", t.ytdlp.display());
                if t.deno.is_none() {
                    s.push_str(crate::i18n::t("  (deno fannst ekki: YouTube gæti brugðist)", "  (deno not found: YouTube may fail)"));
                }
                s
            }
            ToolState::Missing(e) => e.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_urls() {
        let u = urls_in("https://www.youtube.com/watch?v=abc123\n  https://www.tiktok.com/@a/video/1  bull");
        assert_eq!(u.len(), 2);
        assert!(!looks_like_url("C:\\Myndir"));
    }

    #[test]
    fn reads_progress_lines() {
        match line_msg(1, "RNPROG  45.3%|  2.10MiB/s|00:12") {
            Some(Msg::Progress(1, p, s, e)) => {
                assert!((p - 0.453).abs() < 0.001);
                assert_eq!(s, "2.10MiB/s");
                assert_eq!(e, "00:12");
            }
            _ => panic!("progress"),
        }
        assert!(matches!(line_msg(1, "RNFILE C:\\a\\b.mp4"), Some(Msg::Done(1, _))));
    }

    #[test]
    fn mp4_by_default() {
        let a = args_for("https://x.y/v", Path::new("C:\\M"), 0, None);
        assert!(a.iter().any(|s| s == "mp4"));
        assert_eq!(a.last().unwrap(), "https://x.y/v");
    }
}
