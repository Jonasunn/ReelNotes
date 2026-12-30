//! Automatic captions: what is said in the clips becomes text on the timeline.
//!
//! Speech recognition is done on this computer by whisper.cpp (`whisper-cli`) with a Whisper
//! model file. Both are fetched the first time (with `curl`, which comes with Windows 10+ and
//! macOS) into ReelNotes' own folder; nothing is sent anywhere else. On macOS the program comes
//! from Homebrew (`brew install whisper-cpp`) because whisper.cpp ships no Mac program.
use crate::cutline::media;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use crate::cutline::tt::tt;

/// whisper.cpp Windows build used when none is installed (pinned so it doesn't change under us).
const WHISPER_ZIP_URL: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip";
const MODEL_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";

/// (label, file, size in bytes) for each quality.
pub const MODELS: [(&str, &str, u64); 5] = [
    ("Fast (150 MB)", "ggml-base.bin", 147_951_465),
    ("Good (490 MB)", "ggml-small.bin", 487_601_967),
    ("Best (1.5 GB)", "ggml-medium.bin", 1_533_763_059),
    ("Icelandic – best (1.1 GB)", "ggml-is-large-q5_0.bin", 1_080_732_108),
    ("Large v3 turbo (870 MB)", "ggml-large-v3-turbo-q8_0.bin", 874_188_075),
];

/// Whisper large-v3-turbo (OpenAI, MIT), 8-bit for whisper.cpp: many languages, Icelandic
/// too; each word gets its time from the sound (DTW) and voice detection finds the speech.
/// The default.
pub const TURBO: usize = 4;
pub const TURBO_SHA256: &str = "317eb69c11673c9de1e1f0d459b253999804ec71ac4c23c17ecf5fbe24e259a1";

/// The Icelandic model: Whisper large trained further on ~1,000 hours of Icelandic speech by
/// Language and Voice Lab, Reykjavík University (CC BY 4.0), converted for whisper.cpp
/// (q5_0). Two identical public copies; the checksum is checked after download.
pub const ICELANDIC: usize = 3;
pub const ICELANDIC_URLS: [&str; 2] = [
    "https://huggingface.co/FredrikKarlssonSpeech/whisper-large-icelandic-62640-steps-967h-ggml/resolve/main/ggml-model-q5_0.bin",
    "https://huggingface.co/skaldrim/whisper-large-icelandic-ggml/resolve/main/ggml-is-whisper-large-v1-icelandic-q5_0.bin",
];
pub const ICELANDIC_SHA256: &str = "733452d416641e1bb18320325958a10129aeec177f1885e933ffe01bb1de0d55";
pub const ICELANDIC_CREDIT: &str = "Icelandic model: Language and Voice Lab, Reykjavík University (whisper-large-icelandic, CC BY 4.0)";

/// Voice detection (Silero VAD for whisper.cpp): finds where speech is, so caption times follow
/// the speech instead of the speech model's own times (the Icelandic model gives no reliable
/// times inside a 30-second window).
pub const VAD_FILE: &str = "ggml-silero-v5.1.2.bin";
pub const VAD_URL: &str = "https://huggingface.co/ggml-org/whisper-vad/resolve/main/ggml-silero-v5.1.2.bin";
pub const VAD_SHA256: &str = "29940d98d42b91fbd05ce489f3ecf7c72f0a42f027e4875919a28fb4c04ea2cf";
pub const VAD_SIZE: u64 = 885_098;
/// Neighbouring speech pieces are recognised together up to this length (seconds). Measured on
/// Icelandic: in longer chunks of real speech (pauses, music, several people) the model often
/// stops halfway and drops the rest of the chunk; with 6 s almost everything is heard.
pub const CHUNK_MAX_S: f64 = 6.0;
/// large-v3-turbo is surer of the words with more speech around them. Measured on Icelandic
/// (shots/isl_test, `measure_models`): 6 s chunks 30% wrong words, 12 s 24%, 16-20 s 25%;
/// the words' times follow the speech equally well (first word about 0.1 s after the speech
/// starts).
pub const TURBO_CHUNK_MAX_S: f64 = 12.0;

/// Whether `model` is the large-v3-turbo file.
pub fn is_turbo(model: &Path) -> bool {
    model.file_name().map(|n| n.to_string_lossy().to_lowercase().contains("large-v3-turbo")).unwrap_or(false)
}

pub fn find_vad(data_dir: &Path) -> Option<PathBuf> {
    let p = data_dir.join("whisper").join(VAD_FILE);
    std::fs::metadata(&p).map(|m| m.len() == VAD_SIZE).unwrap_or(false).then_some(p)
}

/// The speech-finding tool that comes with whisper.cpp, next to `whisper-cli`.
pub fn find_vad_tool(whisper: &Path) -> Option<PathBuf> {
    let p = whisper.parent()?.join(exe("whisper-vad-speech-segments"));
    p.is_file().then_some(p)
}

/// Speech pieces (seconds) from the tool's output ("Speech segment 0: start = 96.00, end = 717.00",
/// in hundredths of a second).
pub fn parse_vad_output(out: &str) -> Vec<(f64, f64)> {
    let mut v = vec![];
    for line in out.lines() {
        let (Some(a), Some(b)) = (line.find("start = "), line.find("end = ")) else { continue };
        let num = |s: &str| s.trim().trim_end_matches(',').split(|c: char| c == ',' || c.is_whitespace()).next().and_then(|x| x.parse::<f64>().ok());
        if let (Some(s), Some(e)) = (num(&line[a + 8..]), num(&line[b + 6..])) {
            if e > s {
                v.push((s / 100.0, e / 100.0));
            }
        }
    }
    v
}

/// Neighbouring speech pieces grouped into chunks no longer than `max_s` seconds.
pub fn chunk_pieces(pieces: &[(f64, f64)], max_s: f64) -> Vec<Vec<(f64, f64)>> {
    let mut out: Vec<Vec<(f64, f64)>> = vec![];
    for p in pieces {
        match out.last_mut() {
            Some(ch) if p.1 - ch[0].0 <= max_s => ch.push(*p),
            _ => out.push(vec![*p]),
        }
    }
    out
}

/// Spread `words` over the speech pieces of a chunk in proportion to their length (pauses
/// between the pieces get no words). Times are in the same seconds as the pieces.
pub fn spread_words(words: &[String], pieces: &[(f64, f64)]) -> Vec<(f64, f64, String)> {
    let talk: f64 = pieces.iter().map(|(a, b)| b - a).sum();
    let total: usize = words.iter().map(|w| w.chars().count() + 1).sum::<usize>().max(1);
    // (tími, í hvaða bút) fyrir stað í samanlögðu talinu
    let at = |mut x: f64| -> (f64, usize) {
        for (i, (a, b)) in pieces.iter().enumerate() {
            if x <= b - a + 1e-9 {
                return (a + x.min(b - a), i);
            }
            x -= b - a;
        }
        (pieces.last().map(|p| p.1).unwrap_or(0.0), pieces.len().saturating_sub(1))
    };
    let mut pos = 0.0;
    words
        .iter()
        .map(|w| {
            let d = talk * (w.chars().count() + 1) as f64 / total as f64;
            let ((mut s, si), (mut e, ei)) = (at(pos), at(pos + d));
            // orð sem lendir á mörkum tveggja búta fer allt í bútinn þar sem meira af því er
            if si != ei {
                let in_first = pieces[si].1 - s;
                let in_last = e - pieces[ei].0;
                if in_first >= in_last {
                    e = pieces[si].1;
                } else {
                    s = pieces[ei].0;
                }
            }
            pos += d;
            (s, e, w.clone())
        })
        .collect()
}

/// SHA-256 of a file, as lowercase hex.
pub fn sha256_file(p: &Path) -> Result<String, String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let mut f = std::fs::File::open(p).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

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
    /// Each word with its timeline time (start, end, word).
    pub words: Vec<(f64, f64, String)>,
}

/// How captions look: whole lines, or a few words at a time with a box under the spoken word.
pub const LOOKS: [&str; 2] = ["Lines", "Word by word (highlight)"];

/// Group single words (with times) into captions: a new caption starts after a full stop,
/// after a pause, when the line would be longer than `max_chars`, or after `max_words` words
/// (0 = no word limit).
pub fn group_words(words: &[(f64, f64, String)], max_chars: usize, max_words: usize) -> Vec<Caption> {
    let mut out: Vec<Caption> = vec![];
    let mut cur: Vec<(f64, f64, String)> = vec![];
    let flush = |cur: &mut Vec<(f64, f64, String)>, out: &mut Vec<Caption>| {
        if cur.is_empty() {
            return;
        }
        let text = cur.iter().map(|w| w.2.as_str()).collect::<Vec<_>>().join(" ");
        out.push(Caption { start: cur[0].0, end: cur[cur.len() - 1].1, text, words: std::mem::take(cur) });
    };
    for w in words {
        let word = w.2.trim();
        if word.is_empty() {
            continue;
        }
        if let Some(last) = cur.last() {
            let chars: usize = cur.iter().map(|x| x.2.chars().count() + 1).sum::<usize>() + word.chars().count();
            let pause = w.0 - last.1 > 0.8;
            let full = (max_words > 0 && cur.len() >= max_words) || chars > max_chars;
            if pause || full {
                flush(&mut cur, &mut out);
            }
        }
        cur.push((w.0, w.1, word.to_string()));
        if word.ends_with(['.', '?', '!']) {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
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
    /// 0 = lines, 1 = word by word with a highlight box (see `LOOKS`).
    pub look: usize,
    /// Words per caption in word-by-word look.
    pub words_per_caption: usize,
    pub running: Option<Receiver<CapMsg>>,
    pub status: String,
    pub progress: f32,
    pub error: Option<String>,
}

impl Default for CaptionUi {
    fn default() -> Self {
        // Sjálfgefið: íslenska með large-v3-turbo (orðatímar úr hljóðinu og raddgreining)
        CaptionUi { language: 1, quality: TURBO, look: 0, words_per_caption: 3, running: None, status: String::new(), progress: 0.0, error: None }
    }
}

/// Val notandans í myndatextaglugganum, munað milli skipta (`captions.json` í gagnamöppunni).
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedChoice {
    language: usize,
    quality: usize,
    look: usize,
    words_per_caption: usize,
    /// 2: saved after large-v3-turbo became the default (older choices move to it once).
    #[serde(default)]
    v: u32,
}

impl CaptionUi {
    pub fn load(data_dir: &Path) -> CaptionUi {
        let mut c = CaptionUi::default();
        if let Some(s) = std::fs::read(data_dir.join("captions.json")).ok().and_then(|b| serde_json::from_slice::<SavedChoice>(&b).ok()) {
            c.language = s.language.min(LANGUAGES.len() - 1);
            c.quality = if s.v >= 2 { s.quality.min(MODELS.len() - 1) } else { TURBO };
            c.look = s.look.min(LOOKS.len() - 1);
            c.words_per_caption = s.words_per_caption.clamp(1, 6);
        }
        c
    }
    pub fn save(&self, data_dir: &Path) {
        let s = SavedChoice { language: self.language, quality: self.quality, look: self.look, words_per_caption: self.words_per_caption, v: 2 };
        if let Ok(b) = serde_json::to_vec_pretty(&s) {
            let _ = std::fs::create_dir_all(data_dir);
            let _ = std::fs::write(data_dir.join("captions.json"), b);
        }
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
        v.push(if cfg!(windows) { tt("the speech recognition program (9 MB)").to_string() } else { "whisper-cpp (install with Homebrew: brew install whisper-cpp)".to_string() });
    }
    if find_model(data_dir, quality).is_none() {
        v.push(crate::tf!("talgreiningarlíkanið „{}“", "the speech model \"{}\"", tt(MODELS[quality].0)));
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
    let _ = tx.send(CapMsg::Status(crate::tf!("Sæki {label}…", "Downloading {label}…")));
    let mut child = media::command(Path::new(&curl()))
        .args(["-L", "--fail", "--silent", "--show-error", "-o"])
        .arg(&part)
        .arg(url)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| crate::tf!("Gat ekki ræst curl til að sækja {label}: {e}", "Couldn't start curl to download {label}: {e}"))?;
    loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            if !st.success() {
                let mut err = String::new();
                if let Some(mut s) = child.stderr.take() {
                    use std::io::Read;
                    let _ = s.read_to_string(&mut err);
                }
                return Err(crate::tf!("Ekki tókst að sækja {label}. Athugaðu nettenginguna. {}", "Couldn't download {label}. Check the internet connection. {}", err.trim()));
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
            return Err(tt("Speech recognition needs whisper-cpp. Install it with Homebrew (brew install whisper-cpp) and try again.").into());
        }
        let dir = data_dir.join("whisper");
        let zip = dir.join("whisper-bin-x64.zip");
        download(WHISPER_ZIP_URL, &zip, 9_168_428, tt("the speech recognition program"), tx)?;
        let _ = tx.send(CapMsg::Status(tt("Unpacking…").into()));
        let ok = media::command(Path::new(&exe("tar"))).arg("-xf").arg(&zip).arg("-C").arg(&dir).status().map(|s| s.success()).unwrap_or(false);
        let _ = std::fs::remove_file(&zip);
        if !ok || find_whisper(data_dir).is_none() {
            return Err(tt("Couldn't unpack the speech recognition program.").into());
        }
    }
    // raddgreining (lítil skrá) svo textinn fylgi talinu
    if find_vad(data_dir).is_none() {
        let to = data_dir.join("whisper").join(VAD_FILE);
        if download(VAD_URL, &to, VAD_SIZE, tt("voice detection"), tx).is_ok() && sha256_file(&to).ok().as_deref() != Some(VAD_SHA256) {
            let _ = std::fs::remove_file(&to);
        }
    }
    if find_model(data_dir, quality).is_none() {
        let (label, file, size) = MODELS[quality];
        let to = data_dir.join("whisper").join(file);
        let what = crate::tf!("talgreiningarlíkanið „{}“", "the speech model \"{}\"", tt(label));
        if quality == ICELANDIC {
            // tvö eins afrit: reyna það seinna ef það fyrra svarar ekki; gátsumma staðfest
            let mut last = String::new();
            for url in ICELANDIC_URLS {
                match download(url, &to, size, &what, tx) {
                    Ok(()) => {
                        let _ = tx.send(CapMsg::Status(tt("Checking the download…").into()));
                        if sha256_file(&to)? == ICELANDIC_SHA256 {
                            return Ok(());
                        }
                        let _ = std::fs::remove_file(&to);
                        last = tt("The downloaded Icelandic model was damaged (wrong checksum).").into();
                    }
                    Err(e) => last = e,
                }
            }
            return Err(last);
        }
        download(&format!("{MODEL_URL}{file}"), &to, size, &what, tx)?;
        if quality == TURBO {
            let _ = tx.send(CapMsg::Status(tt("Checking the download…").into()));
            if sha256_file(&to)? != TURBO_SHA256 {
                let _ = std::fs::remove_file(&to);
                return Err(tt("The downloaded speech model was damaged (wrong checksum).").into());
            }
        }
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
    /// Bútar orðanna (með `-ojf`); `t_dtw` = tíminn sem bútnum var raðað á hljóðið (1/100 s).
    #[serde(default)]
    tokens: Vec<WTok>,
}
#[derive(serde::Deserialize)]
struct WTok {
    text: String,
    #[serde(default = "no_time")]
    t_dtw: i64,
}
fn no_time() -> i64 {
    -1
}

/// DTW-stilling whisper.cpp fyrir líkanið (hvaða athyglishausar raða texta á hljóð).
pub fn dtw_preset(model: &Path) -> Option<&'static str> {
    let name = model.file_name()?.to_string_lossy().to_lowercase();
    if name.contains("large-v3-turbo") {
        Some("large.v3.turbo")
    } else if name.contains("is-large") {
        Some("large.v1")
    } else if name.contains("ggml-base") {
        Some("base")
    } else if name.contains("ggml-small") {
        Some("small")
    } else if name.contains("ggml-medium") {
        Some("medium")
    } else {
        None
    }
}

/// Orð með tíma (sekúndur frá upphafi búts) úr DTW-tímum whisper. Orðin sjálf koma úr textanum
/// (bútar geta skipt íslenskum staf í tvennt); bútur sem byrjar á bili byrjar nýtt orð.
/// None ef tíma vantar eða orðin passa ekki saman (þá er orðunum dreift á talið í staðinn).
fn dtw_words(segs: &[WSeg]) -> Option<Vec<(String, f64)>> {
    let mut out = vec![];
    for seg in segs {
        let words: Vec<&str> = seg.text.split_whitespace().collect();
        if words.is_empty() {
            continue;
        }
        let mut starts: Vec<i64> = vec![];
        for t in &seg.tokens {
            if t.text.starts_with("[_") || t.text.starts_with("<|") || t.text.trim().is_empty() {
                continue;
            }
            if t.text.starts_with(' ') || starts.is_empty() {
                starts.push(t.t_dtw);
            }
        }
        if starts.len() != words.len() || starts.iter().any(|t| *t < 0) {
            return None;
        }
        for (w, t) in words.iter().zip(starts) {
            out.push((w.to_string(), t as f64 / 100.0));
        }
    }
    Some(out)
}

/// Orð með DTW-tímum sett á talið: `off` = hvar búturinn byrjar, `pieces` = talbútar hans.
/// Orð sem lendir í þögn fer á upphaf næsta talbúts; hvert orð endar þar sem það næsta byrjar
/// (en ekki inni í þögn).
pub fn place_words(words: &[(String, f64)], pieces: &[(f64, f64)], off: f64) -> Vec<(f64, f64, String)> {
    let piece_of = |t: f64| pieces.iter().position(|(a, b)| t >= *a - 1e-9 && t <= *b + 1e-9);
    let mut starts: Vec<f64> = vec![];
    for (_, t) in words {
        let mut s = off + t;
        if piece_of(s).is_none() {
            s = match pieces.iter().find(|(a, _)| *a > s) {
                Some((a, _)) => *a,
                None => pieces.last().map(|p| p.1 - 0.1).unwrap_or(s),
            };
        }
        if let Some(prev) = starts.last() {
            s = s.max(prev + 0.04);
        }
        starts.push(s);
    }
    (0..words.len())
        .map(|i| {
            let s = starts[i];
            let piece_end = piece_of(s).map(|k| pieces[k].1).unwrap_or(s + 0.4);
            let next = starts.get(i + 1).copied().unwrap_or(piece_end);
            let e = next.min(piece_end).max(s + 0.08);
            (s, e, words[i].0.clone())
        })
        .collect()
}
#[derive(serde::Deserialize)]
struct WOff {
    from: i64,
    to: i64,
}

/// Turn whisper's JSON into captions placed on the timeline for `job`.
pub fn parse_whisper_json(bytes: &[u8], job: &Job) -> Result<Vec<Caption>, String> {
    let s = String::from_utf8_lossy(bytes);
    let out: WOut = serde_json::from_str(&s).map_err(|e| crate::tf!("Ólæsileg niðurstaða talgreiningar: {e}", "Unreadable speech recognition result: {e}"))?;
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
        v.push(Caption { start: a, end: b, text: text.clone(), words: vec![(a, b, text)] });
    }
    Ok(v)
}

/// Listen to one piece of sound. Whisper is asked for one word per segment (`-ml 1 -sow`), so
/// every word has its own time; the words are grouped into captions afterwards.
fn transcribe(job: &Job, whisper: &Path, model: &Path, lang: &str, vad: Option<&Path>, work: &Path, n: usize) -> Result<Vec<Caption>, String> {
    let ffmpeg = media::tool("ffmpeg").ok_or("ffmpeg wasn't found")?;
    let caps = transcribe_inner(job, whisper, model, lang, vad, work, n, &ffmpeg);
    caps
}

#[allow(clippy::too_many_arguments)]
fn transcribe_inner(job: &Job, whisper: &Path, model: &Path, lang: &str, vad: Option<&Path>, work: &Path, n: usize, ffmpeg: &Path) -> Result<Vec<Caption>, String> {
    let ffmpeg = ffmpeg.to_path_buf();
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
    let threads = std::thread::available_parallelism().map(|n| n.get().clamp(1, 8)).unwrap_or(4);
    // Með raddgreiningu: talbútarnir fundnir, hver hluti greindur sér og orðunum dreift á
    // talið sjálft – þá fylgir textinn talinu. Annars gamla aðferðin (tímar frá líkaninu).
    if let (Some(vad), Some(tool)) = (vad, find_vad_tool(whisper)) {
        if let Some(r) = transcribe_by_speech(job, whisper, model, lang, vad, &tool, work, n, &wav, &ffmpeg, threads) {
            let _ = std::fs::remove_file(&wav);
            return r;
        }
    }
    let base = work.join(format!("part{n}"));
    let out = media::command(whisper)
        .arg("-m")
        .arg(model)
        .arg("-f")
        .arg(&wav)
        .args(["-l", lang, "-ml", "1", "-sow", "-oj", "-np", "-t", &threads.to_string(), "-of"])
        .arg(&base)
        .output()
        .map_err(|e| crate::tf!("Gat ekki ræst talgreininguna: {e}", "Couldn't start speech recognition: {e}"))?;
    let json = base.with_extension("json");
    let bytes = std::fs::read(&json).map_err(|_| crate::tf!("Talgreiningin mistókst. {}", "Speech recognition failed. {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")))?;
    let _ = std::fs::remove_file(&wav);
    let _ = std::fs::remove_file(&json);
    parse_whisper_json(&bytes, job)
}

/// Voice detection finds the speech pieces; neighbouring pieces (up to `CHUNK_MAX_S`) are cut
/// out and all recognised in one run of whisper-cli; each chunk's words are spread over its
/// speech. Returns `None` if voice detection didn't work (then the old way is used).
#[allow(clippy::too_many_arguments)]
fn transcribe_by_speech(job: &Job, whisper: &Path, model: &Path, lang: &str, vad: &Path, tool: &Path, work: &Path, n: usize, wav: &Path, ffmpeg: &Path, threads: usize) -> Option<Result<Vec<Caption>, String>> {
    let out = media::command(tool)
        .arg("-vm")
        .arg(vad)
        .args(["-np", "-vsd", "300", "-vp", "80", "-vmsd", "20", "-t", &threads.to_string(), "-f"])
        .arg(wav)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    let pieces = parse_vad_output(&text);
    if !out.status.success() && pieces.is_empty() {
        return None;
    }
    if pieces.is_empty() {
        return Some(Ok(vec![])); // engin tal
    }
    let turbo = is_turbo(model);
    let chunk_max = test_chunk_max().unwrap_or(if turbo { TURBO_CHUNK_MAX_S } else { CHUNK_MAX_S });
    let turbo_nt = test_no_timestamps();
    let chunks = chunk_pieces(&pieces, chunk_max);
    // klippa hvern hluta út (stutt nöfn: whisper-cli keyrir í vinnumöppunni)
    let mut names = vec![];
    for (k, ch) in chunks.iter().enumerate() {
        let name = format!("p{n}_{k}.wav");
        let ok = media::command(ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-ss"])
            .arg(format!("{:.3}", ch[0].0))
            .arg("-to")
            .arg(format!("{:.3}", ch[ch.len() - 1].1))
            .arg("-i")
            .arg(wav)
            .args(["-c:a", "pcm_s16le"])
            .arg(work.join(&name))
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !ok {
            return None;
        }
        names.push(name);
    }
    let mut cmd = media::command(whisper);
    // -nt: engir tímar frá líkaninu (orðunum er dreift á talið). Íslenska líkanið var þjálfað
    // án tíma og hoppar þá oft yfir hluta af talinu; án þeirra fækkaði villum úr 16% í 11%.
    cmd.current_dir(work).arg("-m").arg(model).args(["-l", lang, "-oj", "-np", "-t", &threads.to_string()]);
    if turbo && !turbo_nt {
        // turbo keeps its own timestamps (it was trained with them); noises aren't written out
        cmd.arg("-sns");
    } else {
        cmd.arg("-nt");
    }
    // DTW: hvert orð fær tíma eftir hljóðinu sjálfu (rauði kassinn fylgir talinu, líka þegar
    // líkanið missir af orðum). Þarf -nfa (DTW virkar ekki með „flash attention“).
    let dtw = dtw_preset(model);
    if let Some(p) = dtw {
        cmd.args(["-ojf", "-nfa", "-dtw", p]);
    }
    for name in &names {
        cmd.arg("-f").arg(name);
    }
    let res = cmd.output();
    if let Err(e) = res {
        return Some(Err(crate::tf!("Gat ekki ræst talgreininguna: {e}", "Couldn't start speech recognition: {e}")));
    }
    let speed = if job.speed > 0.0 { job.speed } else { 1.0 };
    let mut caps = vec![];
    for (ch, name) in chunks.iter().zip(&names) {
        let json = work.join(format!("{name}.json"));
        let Ok(bytes) = std::fs::read(&json) else { continue };
        let _ = std::fs::remove_file(&json);
        let _ = std::fs::remove_file(work.join(name));
        let Ok(out) = serde_json::from_str::<WOut>(&String::from_utf8_lossy(&bytes)) else { continue };
        let placed = dtw_words(&out.transcription).map(|ws| {
            let ws: Vec<(String, f64)> = ws.into_iter().filter(|(w, _)| !(w.starts_with('[') || w.starts_with('(') && w.ends_with(')'))).collect();
            place_words(&ws, ch, ch[0].0)
        });
        if let Some(placed) = placed.filter(|p| !p.is_empty()) {
            for (a, b, w) in placed {
                let (a, b) = (job.start + a / speed, (job.start + b / speed).min(job.start + job.dur));
                if b > a {
                    caps.push(Caption { start: a, end: b, text: w.clone(), words: vec![(a, b, w)] });
                }
            }
            continue;
        }
        let words: Vec<String> = out
            .transcription
            .iter()
            .flat_map(|s| s.text.split_whitespace().map(|w| w.to_string()).collect::<Vec<_>>())
            .filter(|w| !(w.starts_with('[') || w.starts_with('(') && w.ends_with(')')))
            .collect();
        for (a, b, w) in spread_words(&words, ch) {
            let (a, b) = (job.start + a / speed, (job.start + b / speed).min(job.start + job.dur));
            if b > a {
                caps.push(Caption { start: a, end: b, text: w.clone(), words: vec![(a, b, w)] });
            }
        }
    }
    Some(Ok(caps))
}

/// Measuring other settings (`measure_models`): RN_CHUNK=<seconds>, RN_NT (turbo without
/// timestamps). Nothing in the program itself.
#[cfg(test)]
fn test_chunk_max() -> Option<f64> {
    std::env::var("RN_CHUNK").ok().and_then(|v| v.parse().ok())
}
#[cfg(not(test))]
fn test_chunk_max() -> Option<f64> {
    None
}
#[cfg(test)]
fn test_no_timestamps() -> bool {
    std::env::var_os("RN_NT").is_some()
}
#[cfg(not(test))]
fn test_no_timestamps() -> bool {
    false
}

/// Fetch what's missing if needed, then listen to every job and send the captions back.
pub fn start(jobs: Vec<Job>, data_dir: PathBuf, quality: usize, language: usize, max_chars: u32, max_words: usize) -> Receiver<CapMsg> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let r = (|| -> Result<Vec<Caption>, String> {
            fetch(&data_dir, quality, &tx)?;
            let whisper = find_whisper(&data_dir).ok_or(tt("The speech recognition program is missing"))?;
            let model = find_model(&data_dir, quality).ok_or(tt("The speech model is missing"))?;
            let vad = find_vad(&data_dir);
            // íslenska líkanið kann bara íslensku
            let lang = if quality == ICELANDIC { "is" } else { LANGUAGES[language.min(LANGUAGES.len() - 1)].1 };
            let work = std::env::temp_dir().join(format!("reelnotes-captions-{}", std::process::id()));
            std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
            let total: f64 = jobs.iter().map(|j| j.src_len).sum::<f64>().max(0.001);
            let mut done = 0.0;
            let mut all = vec![];
            for (i, j) in jobs.iter().enumerate() {
                let _ = tx.send(CapMsg::Status(crate::tf!("Hlusta… ({} af {})", "Listening… ({} of {})", i + 1, jobs.len())));
                let _ = tx.send(CapMsg::Progress((done / total) as f32));
                all.extend(transcribe(j, &whisper, &model, lang, vad.as_deref(), &work, i)?);
                done += j.src_len;
            }
            let _ = std::fs::remove_dir(&work);
            all.sort_by(|a, b| a.start.total_cmp(&b.start));
            // orðin sett saman í myndatexta
            let words: Vec<(f64, f64, String)> = all.iter().flat_map(|c| c.words.iter().cloned()).collect();
            let mut all = group_words(&words, max_chars as usize, max_words);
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
    fn dtw_times_place_each_word_on_the_speech() {
        // whisper -ojf: "bílsprengja" er skipt í búta (líka inni í „í“), tímar í 1/100 s
        let js = r#"{"transcription":[{"offsets":{"from":0,"to":3000},"text":" bílsprengja sprakk í gær",
            "tokens":[{"text":"[_BEG_]","t_dtw":-1},{"text":" b","t_dtw":6},{"text":"\u00ed","t_dtw":8},{"text":"lsprengja","t_dtw":20},
            {"text":" sp","t_dtw":72},{"text":"rakk","t_dtw":86},{"text":" í","t_dtw":116},{"text":" gær","t_dtw":250},
            {"text":"<|endoftext|>","t_dtw":-1}]}]}"#;
        let out: WOut = serde_json::from_str(js).unwrap();
        let ws = dtw_words(&out.transcription).unwrap();
        assert_eq!(ws.iter().map(|w| w.0.as_str()).collect::<Vec<_>>(), ["bílsprengja", "sprakk", "í", "gær"]);
        assert!((ws[1].1 - 0.72).abs() < 1e-9);
        // búturinn byrjar á 10 s; þögn milli 11.3 og 12.2 s
        let pieces = [(10.0, 11.3), (12.2, 13.0)];
        let p = place_words(&ws, &pieces, 10.0);
        assert!((p[0].0 - 10.06).abs() < 1e-9 && (p[1].0 - 10.72).abs() < 1e-9);
        // „í“ á 11.16 s endar ekki inni í þögninni heldur þar sem talbútnum lýkur
        assert!((p[2].0 - 11.16).abs() < 1e-9 && (p[2].1 - 11.3).abs() < 1e-9);
        // „gær“ (12.5 s) er í seinni talbútnum og endar með honum
        assert!((p[3].0 - 12.5).abs() < 1e-9 && (p[3].1 - 13.0).abs() < 1e-9);
    }

    #[test]
    fn word_in_a_pause_moves_to_the_next_speech_and_missing_times_fall_back() {
        let ws = vec![("a".to_string(), 0.1), ("b".to_string(), 1.5)];
        let p = place_words(&ws, &[(0.0, 1.0), (2.0, 3.0)], 0.0);
        assert!((p[1].0 - 2.0).abs() < 1e-9, "word in the pause starts when the speech does");
        let js = r#"{"transcription":[{"offsets":{"from":0,"to":1000},"text":" já nei","tokens":[{"text":" já","t_dtw":-1},{"text":" nei","t_dtw":40}]}]}"#;
        let out: WOut = serde_json::from_str(js).unwrap();
        assert!(dtw_words(&out.transcription).is_none());
        assert_eq!(dtw_preset(Path::new("C:/x/ggml-is-large-q5_0.bin")), Some("large.v1"));
        assert_eq!(dtw_preset(Path::new("ggml-small.bin")), Some("small"));
    }

    #[test]
    fn words_follow_the_speech_pieces() {
        let out = "Detected 2 speech segments:\nSpeech segment 0: start = 96.00, end = 717.00\nSpeech segment 1: start = 813.00, end = 1241.00\n";
        let p = parse_vad_output(out);
        assert_eq!(p, vec![(0.96, 7.17), (8.13, 12.41)]);
        let ch = chunk_pieces(&p, 15.0);
        assert_eq!(ch.len(), 1);
        assert_eq!(chunk_pieces(&p, 5.0).len(), 2);
        // words spread over the speech only, never into the pause between the pieces
        let words: Vec<String> = "eitt tvö þrjú fjögur fimm sex sjö átta".split(' ').map(String::from).collect();
        let w = spread_words(&words, &ch[0]);
        assert_eq!(w.len(), 8);
        assert!((w[0].0 - 0.96).abs() < 1e-9 && (w[7].1 - 12.41).abs() < 1e-6);
        for (a, b, _) in &w {
            let mid = (a + b) / 2.0;
            assert!(!(7.17 + 0.01..8.13 - 0.01).contains(&mid), "a word sits in the pause: {a}-{b}");
        }
    }

    #[test]
    fn words_are_grouped_into_short_captions() {
        let w = |a: f64, b: f64, t: &str| (a, b, t.to_string());
        let words = vec![
            w(0.0, 0.3, "Russians"),
            w(0.3, 0.6, "have"),
            w(0.6, 1.1, "completely"),
            w(1.1, 1.4, "lost"),
            w(1.4, 1.8, "it."),
            w(3.0, 3.3, "And"), // pause before
            w(3.3, 3.6, "there's"),
            w(3.6, 3.7, "a"),
        ];
        let c = group_words(&words, 40, 3);
        let texts: Vec<&str> = c.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(texts, vec!["Russians have completely", "lost it.", "And there's a"]);
        assert_eq!(c[0].words.len(), 3);
        assert!((c[2].start - 3.0).abs() < 1e-9 && (c[2].end - 3.7).abs() < 1e-9);
        // lines look: no word limit, only length and sentences
        let lines = group_words(&words, 40, 0);
        assert_eq!(lines[0].text, "Russians have completely lost it.");
        // the moving box: which word is said when
        let style = crate::cutline::model::TextStyle {
            text: "And there's a".into(),
            highlight: true,
            words: vec![
                crate::cutline::model::WordTime { text: "And".into(), start_ms: 0, end_ms: 300 },
                crate::cutline::model::WordTime { text: "there's".into(), start_ms: 300, end_ms: 600 },
                crate::cutline::model::WordTime { text: "a".into(), start_ms: 600, end_ms: 700 },
            ],
            ..Default::default()
        };
        assert_eq!(style.active_word(0.1, 0.7), Some(0));
        assert_eq!(style.active_word(0.45, 0.7), Some(1));
        assert_eq!(style.active_word(0.69, 0.7), Some(2));
        // rewritten text: words spread over the clip
        let edited = crate::cutline::model::TextStyle { text: "Og það er".into(), ..style.clone() };
        assert_eq!(edited.word_times(0.9).len(), 3);
        // export: one piece per word, each with its own highlighted word
        let mut p = crate::cutline::model::Project::new("t");
        let id = p.id();
        p.tracks.push(crate::cutline::model::Track { id, kind: crate::cutline::model::TrackKind::Text, clips: vec![crate::cutline::model::Clip::new(7, 2.0, 0.7, crate::cutline::model::Content::Text(style))], muted: false, hidden: false, name: String::new() });
        let x = crate::cutline::export::expand_word_highlights(&p);
        let parts: Vec<(f64, Option<usize>)> = x.tracks.last().unwrap().clips.iter().map(|c| match &c.content {
            crate::cutline::model::Content::Text(s) => (c.start, s.render_word),
            _ => (0.0, None),
        }).collect();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1].1, Some(1));
        assert!((parts[1].0 - 2.3).abs() < 1e-9);
    }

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

/// Measurements on real Icelandic speech (shots/isl_test, FLEURS clips): run by hand with
/// `cargo test --release measure_models -- --ignored --nocapture`. Needs the models in
/// ReelNotes' data folder.
#[cfg(test)]
mod turbo_tests {
    use super::*;

    #[test]
    fn turbo_is_the_default_with_its_own_word_timing() {
        assert_eq!(CaptionUi::default().quality, TURBO);
        assert!(is_turbo(Path::new(MODELS[TURBO].1)));
        assert_eq!(dtw_preset(Path::new(MODELS[TURBO].1)), Some("large.v3.turbo"));
        assert_eq!(dtw_preset(Path::new(MODELS[ICELANDIC].1)), Some("large.v1"));
        // a choice saved before turbo existed moves to it once; a later choice is kept
        let dir = std::env::temp_dir().join(format!("reelnotes-capchoice-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("captions.json"), br#"{"language":1,"quality":3,"look":0,"words_per_caption":3}"#).unwrap();
        assert_eq!(CaptionUi::load(&dir).quality, TURBO);
        let mut c = CaptionUi::load(&dir);
        c.quality = ICELANDIC;
        c.save(&dir);
        assert_eq!(CaptionUi::load(&dir).quality, ICELANDIC);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod measure {
    use super::*;

    fn norm(s: &str) -> Vec<String> {
        s.to_lowercase().split_whitespace().map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>()).filter(|w| !w.is_empty()).collect()
    }

    /// Word error rate (edit distance over words / reference words).
    fn wer(r: &[String], h: &[String]) -> f64 {
        let mut d: Vec<usize> = (0..=h.len()).collect();
        for i in 1..=r.len() {
            let mut prev = d[0];
            d[0] = i;
            for j in 1..=h.len() {
                let cur = d[j];
                d[j] = (prev + usize::from(r[i - 1] != h[j - 1])).min(d[j] + 1).min(d[j - 1] + 1);
                prev = cur;
            }
        }
        d[h.len()] as f64 / r.len().max(1) as f64
    }

    #[test]
    #[ignore]
    fn measure_models() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let dir = root.join("shots").join("isl_test");
        let bundled = root.join("dist").join("ReelNotes-Windows");
        if bundled.join("ffmpeg.exe").is_file() {
            media::set_tools(bundled.join("ffmpeg.exe"), bundled.join("ffprobe.exe"));
        }
        let data = PathBuf::from(std::env::var("APPDATA").unwrap()).join("Rynir");
        let whisper = find_whisper(&data).expect("whisper-cli");
        let vad = find_vad(&data);
        let refs: Vec<String> = serde_json::from_slice(&std::fs::read(dir.join("refs.json")).unwrap()).unwrap();
        let truth: Vec<(f64, f64)> = serde_json::from_slice(&std::fs::read(dir.join("sync_truth.json")).unwrap()).unwrap();
        let spans: Vec<(f64, f64)> = truth.into_iter().filter(|(a, b)| b - a > 0.1).collect();
        let only_turbo = std::env::var_os("RN_ONLY_TURBO").is_some();
        for q in [ICELANDIC, TURBO].into_iter().filter(|q| !only_turbo || *q == TURBO) {
            let Some(model) = find_model(&data, q) else {
                println!("{}: model not here", MODELS[q].0);
                continue;
            };
            let work = std::env::temp_dir().join(format!("reelnotes-measure-{}-{q}", std::process::id()));
            std::fs::create_dir_all(&work).unwrap();
            let t0 = std::time::Instant::now();
            // accuracy: each clip on its own
            let (mut errs, mut words) = (0.0, 0usize);
            for (i, r) in refs.iter().enumerate() {
                let path = dir.join(format!("clip{i}.wav"));
                let len = media::probe(&path, 1).map(|m| m.duration).unwrap_or(30.0);
                let job = Job { path, src_in: 0.0, src_len: len, speed: 1.0, start: 0.0, dur: len };
                let caps = transcribe(&job, &whisper, &model, "is", vad.as_deref(), &work, i).unwrap();
                let hyp = norm(&caps.iter().map(|c| c.text.clone()).collect::<Vec<_>>().join(" "));
                let rw = norm(r);
                errs += wer(&rw, &hyp) * rw.len() as f64;
                words += rw.len();
            }
            // timing: the long video with pauses, against where the speech really is
            let path = dir.join("sync_video.mp4");
            let len = media::probe(&path, 1).map(|m| m.duration).unwrap();
            let job = Job { path, src_in: 0.0, src_len: len, speed: 1.0, start: 0.0, dur: len };
            let caps = transcribe(&job, &whisper, &model, "is", vad.as_deref(), &work, 99).unwrap();
            let ws: Vec<(f64, f64, String)> = caps.iter().flat_map(|c| c.words.clone()).collect();
            let inside = ws.iter().filter(|(a, b, _)| {
                let m = (a + b) / 2.0;
                spans.iter().any(|(s, e)| m >= s - 0.25 && m <= e + 0.25)
            });
            let inside = inside.count();
            // how far the first word of each stretch of speech is from where the speech starts
            let mut onset = vec![];
            let mut signed: Vec<f64> = vec![];
            for (s, e) in spans.iter().filter(|(s, e)| e - s > 0.8) {
                if let Some(w) = ws.iter().filter(|(a, _, _)| *a >= s - 1.0 && *a <= *e).min_by(|x, y| x.0.total_cmp(&y.0)) {
                    signed.push(w.0 - s);
                    onset.push((w.0 - s).abs());
                }
            }
            onset.sort_by(f64::total_cmp);
            signed.sort_by(f64::total_cmp);
            println!("signed start offsets (s): {:?}", signed.iter().map(|x| (x * 100.0).round() / 100.0).collect::<Vec<_>>());
            let med = onset.get(onset.len() / 2).copied().unwrap_or(f64::NAN);
            let mean = onset.iter().sum::<f64>() / onset.len().max(1) as f64;
            println!(
                "{}: WER {:.1}% ({} words) · words in speech {}/{} ({:.0}%) · speech start off by median {:.2} s, mean {:.2} s ({} stretches) · {:.0} s",
                MODELS[q].0,
                100.0 * errs / words.max(1) as f64,
                words,
                inside,
                ws.len(),
                100.0 * inside as f64 / ws.len().max(1) as f64,
                med,
                mean,
                onset.len(),
                t0.elapsed().as_secs_f64()
            );
            let _ = std::fs::remove_dir_all(&work);
        }
    }
}
