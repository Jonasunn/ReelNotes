//! Automatic captions: what is said in the clips becomes text on the timeline.
//!
//! Speech recognition is done on this computer by whisper.cpp (`whisper-cli`) with a Whisper
//! model file. Both are fetched the first time (with `curl`, which comes with Windows 10+ and
//! macOS) into ReelNotes' own folder; nothing is sent anywhere else. On macOS the program comes
//! from Homebrew (`brew install whisper-cpp`) because whisper.cpp ships no Mac program.
use crate::cutline::media;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

/// whisper.cpp Windows build used when none is installed (pinned so it doesn't change under us).
const WHISPER_ZIP_URL: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip";
const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

/// (label, file, size in bytes) for each quality.
pub const MODELS: [(&str, &str, u64); 3] = [
    ("Fast (150 MB)", "ggml-base.bin", 147_951_465),
    ("Good (490 MB)", "ggml-small.bin", 487_601_967),
    ("Best (1.5 GB)", "ggml-medium.bin", 1_533_763_059),
];

/// (label, whisper language code).
pub const LANGUAGES: [(&str, &str); 3] = [("Detect automatically", "auto"), ("Icelandic", "is"), ("English", "en")];

/// Longest caption line, in characters.
pub const MAX_CHARS: u32 = 42;

/// Where captions sit: this far below the middle of the picture (in picture heights).
pub const CAPTION_Y: f32 = 0.38;

/// Caption font size for a picture of this shape (width / height). Text size follows the
/// picture's height, so tall pictures (9:16) get a smaller size to keep lines readable.
pub fn caption_size_for(aspect: f32) -> u32 {
    (13.0 * (aspect / 1.78).clamp(0.6, 1.0)).round() as u32
}

/// Longest caption piece (characters) for a picture of this shape: shorter on narrow pictures,
/// so a caption is at most about two lines there.
pub fn max_chars_for(aspect: f32) -> u32 {
    if aspect < 1.0 {
        28
    } else if aspect < 1.5 {
        34
    } else {
        MAX_CHARS
    }
}

pub enum CapMsg {
    Status(String),
    Progress(f32),
    Done(Vec<Caption>),
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct Caption {
    /// Timeline time, seconds.
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// A piece of sound to listen to, and where it sits on the timeline.
#[derive(Clone)]
pub struct Job {
    pub path: PathBuf,
    pub src_in: f64,
    pub src_len: f64,
    pub speed: f64,
    pub start: f64,
    pub dur: f64,
}

pub struct CaptionUi {
    pub language: usize,
    pub quality: usize,
    pub running: Option<Receiver<CapMsg>>,
    pub status: String,
    pub progress: f32,
    pub error: Option<String>,
}

impl Default for CaptionUi {
    fn default() -> Self {
        CaptionUi { language: 0, quality: 1, running: None, status: String::new(), progress: 0.0, error: None }
    }
}

fn exe(name: &str) -> String {
    if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    }
}

/// The whisper.cpp program, if it is on this computer.
pub fn find_whisper(data_dir: &Path) -> Option<PathBuf> {
    let name = exe("whisper-cli");
    let mut dirs: Vec<PathBuf> = vec![];
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        dirs.push(d.join("whisper"));
        dirs.push(d.clone());
    }
    dirs.push(data_dir.join("whisper").join("Release"));
    dirs.push(data_dir.join("whisper"));
    if let Some(paths) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&paths));
    }
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(d));
    }
    dirs.into_iter().map(|d| d.join(&name)).find(|p| p.is_file())
}

/// The model file for a quality, if it has been fetched (or put next to the program).
pub fn find_model(data_dir: &Path, quality: usize) -> Option<PathBuf> {
    let (_, file, size) = MODELS[quality.min(MODELS.len() - 1)];
    let mut c = vec![data_dir.join("whisper").join(file)];
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        c.push(d.join("whisper").join(file));
    }
    // a file much smaller than expected is a broken download
    c.into_iter().find(|p| std::fs::metadata(p).map(|m| m.len() >= size * 9 / 10).unwrap_or(false))
}

/// What still has to be fetched before captions can be made, in plain words (empty = ready).
pub fn missing(data_dir: &Path, quality: usize) -> Vec<String> {
    let mut v = vec![];
    if find_whisper(data_dir).is_none() {
        v.push(if cfg!(windows) { "the speech recognition program (9 MB)".to_string() } else { "whisper-cpp (install with Homebrew: brew install whisper-cpp)".to_string() });
    }
    if find_model(data_dir, quality).is_none() {
        v.push(format!("the speech model \"{}\"", MODELS[quality].0));
    }
    v
}

fn curl() -> String {
    exe("curl")
}

/// Download `url` to `to` with curl, reporting progress against `expected` bytes.
fn download(url: &str, to: &Path, expected: u64, label: &str, tx: &Sender<CapMsg>) -> Result<(), String> {
    if let Some(d) = to.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let part = to.with_extension("part");
    let _ = tx.send(CapMsg::Status(format!("Downloading {label}…")));
    let mut child = media::command(Path::new(&curl()))
        .args(["-L", "--fail", "--silent", "--show-error", "-o"])
        .arg(&part)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("Couldn't start curl to download {label}: {e}"))?;
    loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            if !st.success() {
                let mut err = String::new();
                if let Some(mut s) = child.stderr.take() {
                    use std::io::Read;
                    let _ = s.read_to_string(&mut err);
                }
                return Err(format!("Couldn't download {label}. Check the internet connection. {}", err.trim()));
            }
            break;
        }
        let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        if expected > 0 {
            let _ = tx.send(CapMsg::Progress((got as f32 / expected as f32).min(1.0)));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    std::fs::rename(&part, to).map_err(|e| e.to_string())
}

/// Fetch what is missing (program and/or model).
fn fetch(data_dir: &Path, quality: usize, tx: &Sender<CapMsg>) -> Result<(), String> {
    if find_whisper(data_dir).is_none() {
        if !cfg!(windows) {
            return Err("Speech recognition needs whisper-cpp. Install it with Homebrew (brew install whisper-cpp) and try again.".into());
        }
        let dir = data_dir.join("whisper");
        let zip = dir.join("whisper-bin-x64.zip");
        download(WHISPER_ZIP_URL, &zip, 9_168_428, "the speech recognition program", tx)?;
        let _ = tx.send(CapMsg::Status("Unpacking…".into()));
        let ok = media::command(Path::new(&exe("tar"))).arg("-xf").arg(&zip).arg("-C").arg(&dir).status().map(|s| s.success()).unwrap_or(false);
        let _ = std::fs::remove_file(&zip);
        if !ok || find_whisper(data_dir).is_none() {
            return Err("Couldn't unpack the speech recognition program.".into());
        }
    }
    if find_model(data_dir, quality).is_none() {
        let (label, file, size) = MODELS[quality];
        download(&format!("{MODEL_URL}{file}"), &data_dir.join("whisper").join(file), size, &format!("the speech model \"{label}\""), tx)?;
    }
    Ok(())
}

#[derive(serde::Deserialize)]
struct WOut {
    transcription: Vec<WSeg>,
}
#[derive(serde::Deserialize)]
struct WSeg {
    offsets: WOff,
    text: String,
}
#[derive(serde::Deserialize)]
struct WOff {
    from: i64,
    to: i64,
}

/// Turn whisper's JSON into captions placed on the timeline for `job`.
pub fn parse_whisper_json(bytes: &[u8], job: &Job) -> Result<Vec<Caption>, String> {
    let s = String::from_utf8_lossy(bytes);
    let out: WOut = serde_json::from_str(&s).map_err(|e| format!("Unreadable speech recognition result: {e}"))?;
    let speed = if job.speed > 0.0 { job.speed } else { 1.0 };
    let mut v = vec![];
    for seg in out.transcription {
        let text = seg.text.trim().to_string();
        // whisper marks silence and noises like "[MUSIC]" or "(laughs)"
        if text.is_empty() || (text.starts_with('[') && text.ends_with(']')) || (text.starts_with('(') && text.ends_with(')')) {
            continue;
        }
        let a = job.start + seg.offsets.from as f64 / 1000.0 / speed;
        let b = job.start + seg.offsets.to as f64 / 1000.0 / speed;
        let b = b.min(job.start + job.dur);
        if b - a < 0.05 {
            continue;
        }
        v.push(Caption { start: a, end: b, text });
    }
    Ok(v)
}

fn transcribe(job: &Job, whisper: &Path, model: &Path, lang: &str, max_chars: u32, work: &Path, n: usize) -> Result<Vec<Caption>, String> {
    let ffmpeg = media::tool("ffmpeg").ok_or("ffmpeg wasn't found")?;
    let wav = work.join(format!("part{n}.wav"));
    let st = media::command(&ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-y", "-ss"])
        .arg(format!("{:.3}", job.src_in))
        .arg("-t")
        .arg(format!("{:.3}", job.src_len))
        .arg("-i")
        .arg(&job.path)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le"])
        .arg(&wav)
        .status()
        .map_err(|e| e.to_string())?;
    if !st.success() || !wav.is_file() {
        return Ok(vec![]); // no sound in this part
    }
    let base = work.join(format!("part{n}"));
    let threads = std::thread::available_parallelism().map(|n| n.get().clamp(1, 8)).unwrap_or(4);
    let out = media::command(whisper)
        .arg("-m")
        .arg(model)
        .arg("-f")
        .arg(&wav)
        .args(["-l", lang, "-ml", &max_chars.to_string(), "-sow", "-oj", "-np", "-t", &threads.to_string(), "-of"])
        .arg(&base)
        .output()
        .map_err(|e| format!("Couldn't start speech recognition: {e}"))?;
    let json = base.with_extension("json");
    let bytes = std::fs::read(&json).map_err(|_| format!("Speech recognition failed. {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")))?;
    let _ = std::fs::remove_file(&wav);
    let _ = std::fs::remove_file(&json);
    parse_whisper_json(&bytes, job)
}

/// Fetch what's missing if needed, then listen to every job and send the captions back.
pub fn start(jobs: Vec<Job>, data_dir: PathBuf, quality: usize, language: usize, max_chars: u32) -> Receiver<CapMsg> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = (|| -> Result<Vec<Caption>, String> {
            fetch(&data_dir, quality, &tx)?;
            let whisper = find_whisper(&data_dir).ok_or("The speech recognition program is missing")?;
            let model = find_model(&data_dir, quality).ok_or("The speech model is missing")?;
            let lang = LANGUAGES[language.min(LANGUAGES.len() - 1)].1;
            let work = std::env::temp_dir().join(format!("reelnotes-captions-{}", std::process::id()));
            std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
            let total: f64 = jobs.iter().map(|j| j.src_len).sum::<f64>().max(0.001);
            let mut done = 0.0;
            let mut all = vec![];
            for (i, j) in jobs.iter().enumerate() {
                let _ = tx.send(CapMsg::Status(format!("Listening… ({} of {})", i + 1, jobs.len())));
                let _ = tx.send(CapMsg::Progress((done / total) as f32));
                all.extend(transcribe(j, &whisper, &model, lang, max_chars, &work, i)?);
                done += j.src_len;
            }
            let _ = std::fs::remove_dir(&work);
            all.sort_by(|a, b| a.start.total_cmp(&b.start));
            // captions never overlap each other on one track
            for i in 1..all.len() {
                if all[i - 1].end > all[i].start {
                    all[i - 1].end = all[i].start;
                }
            }
            all.retain(|c| c.end - c.start >= 0.05);
            Ok(all)
        })();
        let _ = tx.send(match r {
            Ok(v) => CapMsg::Done(v),
            Err(e) => CapMsg::Failed(e),
        });
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_wraps_inside_the_frame() {
        use crate::cutline::raster::{text_picture, wrap_lines};
        // every character 10 px wide
        let w = |s: &str| s.chars().count() as f32 * 10.0;
        let l = wrap_lines("the confidence that I have in my taste", 120.0, w);
        assert_eq!(l, vec!["the", "confidence", "that I have", "in my taste"]);
        assert!(l.iter().all(|x| w(x) <= 120.0));
        assert_eq!(wrap_lines("abcdefghij", 40.0, w), vec!["abcd", "efgh", "ij"]);
        assert_eq!(wrap_lines("Lína eitt\nLína tvö", 1000.0, w), vec!["Lína eitt", "Lína tvö"]);
        // a long caption on a 9:16 picture (1080 wide) stays narrower than the picture
        let s = crate::cutline::model::TextStyle { text: "the confidence that I have in my taste is what keeps me going every day".into(), size: 13, bold: true, outline: true, ..Default::default() };
        let tf = crate::cutline::model::Transform::default();
        let max = crate::cutline::raster::text_max_width(1080.0, &tf);
        let img = text_picture(&s, 1920.0, max);
        if img.w > 1 {
            assert!(img.w as f32 <= max + 1.0, "{} > {}", img.w, max);
            assert!(img.h > 150, "should be several lines");
        }
    }

    #[test]
    fn media_paths_relative_to_project() {
        use crate::cutline::app::relative_path;
        let base = Path::new(if cfg!(windows) { "C:\\Server\\Verk\\Edits" } else { "/Volumes/Server/Verk/Edits" });
        let sib = base.parent().unwrap().join("Klippur").join("a.mp4");
        assert_eq!(relative_path(&sib, base).as_deref(), Some("../Klippur/a.mp4"));
        assert_eq!(relative_path(&base.join("b.mov"), base).as_deref(), Some("b.mov"));
        if cfg!(windows) {
            assert_eq!(relative_path(Path::new("D:\\x.mp4"), base), None);
        }
    }

    #[test]
    fn whisper_json_maps_to_timeline() {
        let json = r#"{"transcription":[
            {"offsets":{"from":0,"to":2170},"text":" Hello everyone."},
            {"offsets":{"from":2170,"to":4000},"text":" [MUSIC]"},
            {"offsets":{"from":4000,"to":9000},"text":" Litur í seinna skoti."}]}"#;
        let job = Job { path: "x.mp4".into(), src_in: 10.0, src_len: 8.0, speed: 2.0, start: 5.0, dur: 4.0 };
        let c = parse_whisper_json(json.as_bytes(), &job).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].text, "Hello everyone.");
        assert!((c[0].start - 5.0).abs() < 1e-9 && (c[0].end - 6.085).abs() < 1e-9);
        assert_eq!(c[1].text, "Litur í seinna skoti.");
        assert!((c[1].start - 7.0).abs() < 1e-9 && (c[1].end - 9.0).abs() < 1e-9); // clipped to the clip's end
    }
}
