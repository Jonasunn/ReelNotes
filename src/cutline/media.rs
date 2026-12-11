//! Reading media files with ffmpeg / ffprobe (found on this computer), in background threads.
use crate::cutline::model::{Media, MediaKind};
use crate::cutline::raster::Rgba;
use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};

pub const IMAGE_EXT: [&str; 6] = ["png", "jpg", "jpeg", "bmp", "gif", "webp"];
pub const AUDIO_EXT: [&str; 8] = ["mp3", "wav", "aac", "m4a", "flac", "ogg", "opus", "wma"];
pub const VIDEO_EXT: [&str; 9] = ["mp4", "mov", "mkv", "avi", "webm", "m4v", "wmv", "flv", "mpg"];

/// Preview frames are decoded at most this wide.
pub const PREVIEW_W: u32 = 640;

static KNOWN: Mutex<Option<(PathBuf, PathBuf)>> = Mutex::new(None);

/// Use the ffmpeg and ffprobe that ReelNotes found (bundled or chosen in Settings).
pub fn set_tools(ffmpeg: PathBuf, ffprobe: PathBuf) {
    *KNOWN.lock().unwrap() = Some((ffmpeg, ffprobe));
}

pub fn tool(name: &str) -> Option<PathBuf> {
    if let Some((ff, fp)) = KNOWN.lock().unwrap().clone() {
        match name {
            "ffmpeg" => return Some(ff),
            "ffprobe" => return Some(fp),
            _ => {}
        }
    }
    static CACHE: OnceLock<Mutex<HashMap<String, Option<PathBuf>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = cache.lock().unwrap().get(name) {
        return v.clone();
    }
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let mut found = None;
    if let Some(paths) = std::env::var_os("PATH") {
        for p in std::env::split_paths(&paths) {
            let c = p.join(&exe);
            if c.is_file() {
                found = Some(c);
                break;
            }
        }
    }
    if found.is_none() {
        for d in ["C:\\ffmpeg\\bin", "C:\\Program Files\\ffmpeg\\bin", "/usr/bin", "/usr/local/bin", "/opt/homebrew/bin"] {
            let c = Path::new(d).join(&exe);
            if c.is_file() {
                found = Some(c);
                break;
            }
        }
    }
    cache.lock().unwrap().insert(name.to_string(), found.clone());
    found
}

/// How this ffmpeg reads a filter graph from a file. ffmpeg 7 added `-/filter_complex <file>`
/// and ffmpeg 8 removed the old `-filter_complex_script <file>`, so ask the ffmpeg once which
/// one it understands (older builds only know the old one).
pub fn filter_file_option(ff: &Path) -> &'static str {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, &'static str>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(v) = cache.lock().unwrap().get(ff) {
        return v;
    }
    let probe = std::env::temp_dir().join(format!("reelnotes_ffprobe_graph_{}.txt", std::process::id()));
    let new_ok = std::fs::write(&probe, "color=c=black:s=16x16:d=0.1[v]").is_ok()
        && command(ff)
            .args(["-hide_banner", "-v", "error", "-/filter_complex"])
            .arg(&probe)
            .args(["-map", "[v]", "-f", "null", "-"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
    let _ = std::fs::remove_file(&probe);
    let opt = if new_ok { "-/filter_complex" } else { "-filter_complex_script" };
    cache.lock().unwrap().insert(ff.to_path_buf(), opt);
    opt
}

pub fn command(tool_path: &Path) -> Command {
    let mut c = Command::new(tool_path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // no console window
    }
    c.stdin(Stdio::null());
    c
}

pub fn ext_of(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Learn what a file is: kind, length, picture size, sound.
pub fn probe(path: &Path, id: u64) -> Result<Media, String> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let ext = ext_of(path);
    if IMAGE_EXT.contains(&ext.as_str()) {
        let (w, h) = image::image_dimensions(path).map_err(|e| e.to_string())?;
        return Ok(Media { id, name, path: Some(path.into()), rel: None, sample: None, kind: MediaKind::Image, duration: 0.0, width: w, height: h, has_audio: false });
    }
    let probe = tool("ffprobe").ok_or("ffprobe was not found, so videos and sounds can't be opened. Install FFmpeg.")?;
    let out = command(&probe)
        .args(["-v", "error", "-show_streams", "-show_format", "-of", "json"])
        .arg(path)
        .output()
        .map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|e| format!("couldn't read file: {e}"))?;
    let mut dur = v["format"]["duration"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
    let mut width = 0;
    let mut height = 0;
    let mut has_audio = false;
    let mut has_video = false;
    for s in v["streams"].as_array().cloned().unwrap_or_default() {
        match s["codec_type"].as_str() {
            Some("video") if s["disposition"]["attached_pic"].as_i64() != Some(1) => {
                has_video = true;
                width = s["width"].as_u64().unwrap_or(0) as u32;
                height = s["height"].as_u64().unwrap_or(0) as u32;
                let mut rot = s["tags"]["rotate"].as_str().and_then(|r| r.parse::<i64>().ok()).unwrap_or(0);
                if let Some(sd) = s["side_data_list"].as_array() {
                    for d in sd {
                        if let Some(r) = d["rotation"].as_i64() {
                            rot = r;
                        }
                    }
                }
                if rot.abs() % 180 == 90 {
                    std::mem::swap(&mut width, &mut height);
                }
                if dur <= 0.0 {
                    dur = s["duration"].as_str().and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
                }
            }
            Some("audio") => has_audio = true,
            _ => {}
        }
    }
    if !has_video && !has_audio {
        return Err(format!("{name}: no picture or sound found"));
    }
    if dur <= 0.0 {
        return Err(format!("{name}: couldn't tell how long it is"));
    }
    let kind = if has_video { MediaKind::Video } else { MediaKind::Audio };
    Ok(Media { id, name, path: Some(path.into()), rel: None, sample: None, kind, duration: dur, width, height, has_audio })
}

pub fn preview_size(w: u32, h: u32, max_w: u32) -> (u32, u32) {
    if w == 0 || h == 0 {
        return (2, 2);
    }
    let pw = w.min(max_w).max(2) & !1;
    let ph = (((h as f64) * pw as f64 / w as f64).round() as u32).max(2) & !1;
    (pw, ph)
}

/// One decoded picture.
pub struct Frame {
    pub key: FrameKey,
    pub img: Rgba,
}

/// Which media, and which moment (in 1/30 s steps).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FrameKey {
    pub media: u64,
    pub tick: i64,
}

pub fn tick_of(t: f64) -> i64 {
    (t * 30.0).floor() as i64
}

/// Grab single frames in the background; the newest requests are served first.
pub struct Grabber {
    queue: Arc<Mutex<Vec<(FrameKey, PathBuf, u32, u32)>>>,
    signal: Sender<()>,
    pub results: Receiver<Frame>,
}

impl Grabber {
    pub fn new() -> Grabber {
        let queue: Arc<Mutex<Vec<(FrameKey, PathBuf, u32, u32)>>> = Arc::new(Mutex::new(vec![]));
        let (tx_sig, rx_sig) = channel::<()>();
        let (tx_res, rx_res) = channel::<Frame>();
        let rx_sig = Arc::new(Mutex::new(rx_sig));
        for _ in 0..2 {
            let q = queue.clone();
            let rs = rx_sig.clone();
            let tx = tx_res.clone();
            std::thread::spawn(move || loop {
                let job = q.lock().unwrap().pop();
                match job {
                    Some((key, path, w, h)) => {
                        if let Some(img) = grab_frame(&path, key.tick as f64 / 30.0, w, h) {
                            if tx.send(Frame { key, img }).is_err() {
                                return;
                            }
                        }
                    }
                    None => {
                        if rs.lock().unwrap().recv().is_err() {
                            return;
                        }
                    }
                }
            });
        }
        Grabber { queue, signal: tx_sig, results: rx_res }
    }
    pub fn request(&self, key: FrameKey, path: PathBuf, w: u32, h: u32) {
        let mut q = self.queue.lock().unwrap();
        if q.iter().any(|(k, ..)| *k == key) {
            return;
        }
        q.push((key, path, w, h));
        if q.len() > 8 {
            q.remove(0);
        }
        drop(q);
        let _ = self.signal.send(());
        let _ = self.signal.send(());
    }
}

fn grab_frame(path: &Path, t: f64, w: u32, h: u32) -> Option<Rgba> {
    let ff = tool("ffmpeg")?;
    let out = command(&ff)
        .args(["-v", "error", "-ss", &format!("{:.3}", t.max(0.0))])
        .arg("-i")
        .arg(path)
        .args(["-frames:v", "1", "-vf", &format!("scale={w}:{h}"), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let need = (w * h * 4) as usize;
    if out.stdout.len() >= need {
        Some(Rgba { w: w as usize, h: h as usize, px: out.stdout[..need].to_vec() })
    } else {
        None
    }
}

/// Frames read one after another while playing.
pub struct Stream {
    pub media: u64,
    pub start: f64,
    pub step: f64,
    rx: Receiver<(f64, Rgba)>,
    child: Arc<Mutex<Option<Child>>>,
    pub pending: Option<(f64, Rgba)>,
}

impl Stream {
    pub fn open(media: u64, path: &Path, start: f64, w: u32, h: u32) -> Option<Stream> {
        let ff = tool("ffmpeg")?;
        let mut child = command(&ff)
            .args(["-v", "error", "-ss", &format!("{:.3}", start.max(0.0))])
            .arg("-i")
            .arg(path)
            .args(["-an", "-vf", &format!("fps=30,scale={w}:{h}"), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let stdout = child.stdout.take()?;
        let (tx, rx) = sync_channel(6);
        let child = Arc::new(Mutex::new(Some(child)));
        let size = (w * h * 4) as usize;
        std::thread::spawn(move || {
            let mut r = BufReader::with_capacity(size * 2, stdout);
            let mut n = 0u64;
            loop {
                let mut buf = vec![0u8; size];
                if r.read_exact(&mut buf).is_err() {
                    return;
                }
                let t = start + n as f64 / 30.0;
                n += 1;
                if tx.send((t, Rgba { w: w as usize, h: h as usize, px: buf })).is_err() {
                    return;
                }
            }
        });
        Some(Stream { media, start, step: 1.0 / 30.0, rx, child, pending: None })
    }
    /// The newest frame at or before source time `t`.
    pub fn take_until(&mut self, t: f64) -> Option<(f64, Rgba)> {
        let mut best = None;
        loop {
            if self.pending.is_none() {
                match self.rx.try_recv() {
                    Ok(f) => self.pending = Some(f),
                    Err(_) => break,
                }
            }
            let ready = self.pending.as_ref().map(|(ft, _)| *ft <= t + self.step * 0.5).unwrap_or(false);
            if ready {
                best = self.pending.take();
            } else {
                break;
            }
        }
        best
    }
    pub fn next_time(&self) -> Option<f64> {
        self.pending.as_ref().map(|p| p.0)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(mut c) = self.child.lock().unwrap().take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// Small pictures along a video, for the media panel and the timeline.
pub fn thumbnails(path: &Path, duration: f64, w: u32, h: u32, count: usize) -> Vec<Rgba> {
    let Some(ff) = tool("ffmpeg") else { return vec![] };
    let rate = (count as f64 / duration.max(0.1)).max(0.01);
    let out = command(&ff)
        .args(["-v", "error"])
        .arg("-i")
        .arg(path)
        .args(["-an", "-vf", &format!("fps={rate:.5},scale={w}:{h}"), "-frames:v", &count.to_string(), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .stderr(Stdio::null())
        .output();
    let Ok(out) = out else { return vec![] };
    let size = (w * h * 4) as usize;
    out.stdout.chunks_exact(size).map(|c| Rgba { w: w as usize, h: h as usize, px: c.to_vec() }).collect()
}

/// Loudness peaks, 50 per second, 0..1.
pub fn waveform(path: &Path) -> Vec<f32> {
    let Some(ff) = tool("ffmpeg") else { return vec![] };
    let out = command(&ff)
        .args(["-v", "error"])
        .arg("-i")
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "4000", "-f", "s16le", "-"])
        .stderr(Stdio::null())
        .output();
    let Ok(out) = out else { return vec![] };
    let samples: Vec<i16> = out.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    samples.chunks(80).map(|c| c.iter().map(|s| (*s as f32).abs()).fold(0.0, f32::max) / 32768.0).collect()
}

pub fn load_image(path: &Path, max: u32) -> Option<Rgba> {
    let img = image::open(path).ok()?;
    let img = if img.width() > max || img.height() > max { img.thumbnail(max, max) } else { img };
    let rgba = img.to_rgba8();
    Some(Rgba { w: rgba.width() as usize, h: rgba.height() as usize, px: rgba.into_raw() })
}

/// Results of background work on newly imported media.
pub enum Loaded {
    Probed(Result<Media, String>),
    Thumbs(u64, Vec<Rgba>),
    Wave(u64, Vec<f32>),
    Still(u64, Rgba),
}

pub fn import_async(paths: Vec<PathBuf>, first_id: u64, tx: Sender<Loaded>) {
    std::thread::spawn(move || {
        for (i, p) in paths.into_iter().enumerate() {
            let id = first_id + i as u64;
            let r = probe(&p, id);
            let ok = r.as_ref().ok().cloned();
            let _ = tx.send(Loaded::Probed(r));
            if let Some(m) = ok {
                load_extras(&m, &tx);
            }
        }
    });
}

pub fn load_extras(m: &Media, tx: &Sender<Loaded>) {
    let Some(path) = m.path.clone() else { return };
    let m = m.clone();
    let tx = tx.clone();
    std::thread::spawn(move || match m.kind {
        MediaKind::Image => {
            if let Some(img) = load_image(&path, 1920) {
                let _ = tx.send(Loaded::Still(m.id, img));
            }
        }
        MediaKind::Video => {
            let (w, h) = preview_size(m.width, m.height, 160);
            let th = thumbnails(&path, m.duration, w, h, 12);
            let _ = tx.send(Loaded::Thumbs(m.id, th));
            if m.has_audio {
                let _ = tx.send(Loaded::Wave(m.id, waveform(&path)));
            }
        }
        MediaKind::Audio => {
            let _ = tx.send(Loaded::Wave(m.id, waveform(&path)));
        }
    });
}
