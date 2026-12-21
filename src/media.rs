//! Myndbandalestur með ffmpeg/ffprobe (keyrt sem sér forrit).
//!
//! Lesarinn keyrir í eigin þræði, heldur ffmpeg-straumi opnum meðan spilað er
//! áfram og geymir nýlega ramma í skyndiminni svo hægt sé að stíga fram og aftur.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Hámarksbreidd ramma sem er lesinn til birtingar.
pub const MAX_DECODE_WIDTH: u32 = 1280;
/// Rammar sem lesnir eru fram í tímann meðan spilað er.
const AHEAD: i64 = 16;
/// Rammar lesnir í einu þegar spilað er afturábak (fram og til baka).
const BACK_CHUNK: i64 = 20;
/// Hámarksfjöldi ramma sem sleppt er í opnum straumi í stað þess að leita upp á nýtt.
const SKIP_MAX: i64 = 60;
const KEEP_BEHIND: i64 = 48;
const KEEP_AHEAD: i64 = 40;

pub const VIDEO_EXTENSIONS: &[&str] = &[
    "mov", "mp4", "m4v", "mxf", "avi", "mkv", "webm", "mpg", "mpeg", "wmv", "mts", "m2ts", "ts",
    "gif",
];

/// Skrá sem hægt er að skoða og gera athugasemdir við: myndband eða mynd (jpg, png …).
pub fn is_reviewable(p: &Path) -> bool {
    is_video(p) || crate::metaclean::is_image(p)
}

pub fn is_video(p: &Path) -> bool {
    p.extension()
        .map(|e| {
            let e = e.to_string_lossy().to_lowercase();
            VIDEO_EXTENSIONS.contains(&e.as_str())
        })
        .unwrap_or(false)
}

#[derive(Clone, Debug)]
pub struct Tools {
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
}

impl Tools {
    /// Leitar að ffmpeg: í stillingum, við hlið forritsins, í PATH og í C:\ffmpeg\bin.
    pub fn find(custom_dir: &str) -> Option<Tools> {
        let exe = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
        let probe = if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" };
        let mut dirs: Vec<PathBuf> = Vec::new();
        if !custom_dir.trim().is_empty() {
            dirs.push(PathBuf::from(custom_dir.trim()));
        }
        if let Ok(me) = std::env::current_exe() {
            if let Some(d) = me.parent() {
                dirs.push(d.to_path_buf());
                dirs.push(d.join("ffmpeg"));
                dirs.push(d.join("ffmpeg").join("bin"));
                // Mac-forritapakki: Rynir.app/Contents/MacOS/rynir → Contents/Resources
                dirs.push(d.join("..").join("Resources"));
                // Þróunarútgáfa (t.d. app/target/debug): ffmpeg sem fylgir Windows-pakkanum
                // í app/dist/Rynir-Windows eða packaging/win-ffmpeg.
                for up in d.ancestors().take(5) {
                    dirs.push(up.join("dist").join("ReelNotes-Windows"));
                    dirs.push(up.join("dist").join("Rynir-Windows"));
                    dirs.push(up.join("packaging").join("win-ffmpeg"));
                    dirs.push(up.join("packaging").join("mac-ffmpeg"));
                }
            }
        }
        // Uppsettur Rýnir (uppsetningarforritið setur ffmpeg við hlið forritsins).
        if cfg!(windows) {
            for var in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
                if let Some(base) = std::env::var_os(var) {
                    let base = PathBuf::from(base);
                    dirs.push(base.join("Programs").join("ReelNotes"));
                    dirs.push(base.join("ReelNotes"));
                    dirs.push(base.join("Programs").join("Rynir"));
                    dirs.push(base.join("Rynir"));
                }
            }
            if let Some(base) = std::env::var_os("LOCALAPPDATA") {
                dirs.push(PathBuf::from(base).join("Microsoft").join("WinGet").join("Links"));
            }
        }
        // Mac-forrit fá ekki PATH úr skel, svo algengir staðir eru prófaðir beint.
        if cfg!(target_os = "macos") {
            dirs.push(PathBuf::from("/opt/homebrew/bin"));
            dirs.push(PathBuf::from("/usr/local/bin"));
        }
        if let Some(path) = std::env::var_os("PATH") {
            dirs.extend(std::env::split_paths(&path));
        }
        dirs.push(PathBuf::from(r"C:\ffmpeg\bin"));
        dirs.push(PathBuf::from(r"C:\Program Files\ffmpeg\bin"));
        for d in dirs {
            let a = d.join(exe);
            let b = d.join(probe);
            if a.is_file() && b.is_file() {
                return Some(Tools { ffmpeg: a, ffprobe: b });
            }
        }
        None
    }
}

/// A path the way Explorer understands it: `\\?\UNC\server\share` becomes `\\server\share`,
/// `\\?\C:\…` becomes `C:\…` and forward slashes become backslashes. Explorer doesn't open
/// network paths in the `\\?\` form (which `canonicalize` gives) or with forward slashes
/// (`//server/share`); it opens Documents instead.
pub fn explorer_path(path: &Path) -> String {
    let s = path.to_string_lossy().replace('/', "\\");
    let s = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s
    };
    // a drive on its own ("Z:") means that drive's current folder; its root is "Z:\"
    if s.len() == 2 && s.ends_with(':') {
        format!("{s}\\")
    } else {
        s
    }
}

/// Opens the folder of `path` in Explorer with the file selected (SHOpenFolderAndSelectItems).
#[cfg(windows)]
unsafe fn shell_select(path: &str) -> windows::core::Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
    let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
    let result = if pidl.is_null() {
        Err(windows::core::Error::from_win32())
    } else {
        // the item's own full ID and no list: its folder opens with it selected
        let r = SHOpenFolderAndSelectItems(pidl, None, 0);
        ILFree(Some(pidl as *const _));
        r
    };
    if inited {
        CoUninitialize();
    }
    result
}

#[cfg(test)]
mod explorer_tests {
    use super::*;

    #[test]
    fn network_and_long_paths_become_plain_windows_paths() {
        assert_eq!(explorer_path(Path::new(r"\\?\UNC\server\share\Verk\a.mp4")), r"\\server\share\Verk\a.mp4");
        assert_eq!(explorer_path(Path::new("//server/share/Verk/a b.mp4")), r"\\server\share\Verk\a b.mp4");
        assert_eq!(explorer_path(Path::new(r"\\?\C:\Myndir\a.mp4")), r"C:\Myndir\a.mp4");
        assert_eq!(explorer_path(Path::new(r"Z:")), r"Z:\");
        assert_eq!(explorer_path(Path::new(r"Z:\Verk")), r"Z:\Verk");
    }
}

/// Opnar skrá í sjálfgefnu forriti (vafra fyrir HTML) á Windows, Mac og Linux.
pub fn open_in_system(path: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(explorer_path(path)).spawn();
    }
    #[cfg(not(windows))]
    {
        let prog = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let _ = Command::new(prog).arg(path).spawn();
    }
}

/// Sýnir skrá eða möppu í Explorer (Windows) eða Finder (Mac).
pub fn reveal_in_system(path: &Path) {
    if path.is_dir() {
        open_in_system(path);
        return;
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Explorer vill gæsalappir utan um slóðina en ekki utan um „/select,“.
        // Windows' own "open the folder and select the file" (works on network drives and
        // paths Explorer's command line gets wrong); the command line if that fails.
        let shown = explorer_path(path);
        std::thread::spawn(move || {
            if unsafe { shell_select(&shown) }.is_err() {
                let _ = Command::new("explorer").raw_arg(format!("/select,\"{shown}\"")).spawn();
            }
        });
    }
    #[cfg(not(windows))]
    {
        if cfg!(target_os = "macos") {
            let _ = Command::new("open").arg("-R").arg(path).spawn();
        } else if let Some(parent) = path.parent() {
            open_in_system(parent);
        }
    }
}

pub fn command(program: &Path) -> Command {
    let mut c = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c.stdin(Stdio::null());
    c
}

#[derive(Clone, Debug)]
pub struct MediaInfo {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub frames: i64,
    pub duration: f64,
    pub has_audio: bool,
    /// Upphafstímakóði skrárinnar, í römmum.
    pub tc_start: i64,
    pub codec: String,
    /// Fjöldi hljóðrása í fyrstu hljóðrásinni (0 ef ekkert hljóð).
    pub audio_channels: u32,
}

impl MediaInfo {
    pub fn decode_size(&self) -> (u32, u32) {
        let w = self.width.max(2).min(MAX_DECODE_WIDTH);
        let w = w - w % 2;
        let h = ((self.height as f64) * (w as f64) / (self.width.max(1) as f64)).round() as u32;
        let h = (h.max(2)) - (h.max(2) % 2);
        (w, h)
    }
    pub fn fps_int(&self) -> i64 {
        (self.fps.round() as i64).max(1)
    }
}

fn parse_rate(s: &str) -> Option<f64> {
    let mut it = s.split('/');
    let a: f64 = it.next()?.trim().parse().ok()?;
    let b: f64 = it.next().map(|x| x.trim().parse().ok()).unwrap_or(Some(1.0))?;
    if a > 0.0 && b > 0.0 {
        Some(a / b)
    } else {
        None
    }
}

pub fn parse_timecode(tc: &str, fps: i64) -> Option<i64> {
    let parts: Vec<i64> = tc
        .split(|c| c == ':' || c == ';' || c == '.')
        .map(|p| p.trim().parse().ok())
        .collect::<Option<Vec<i64>>>()?;
    if parts.len() != 4 {
        return None;
    }
    Some(((parts[0] * 60 + parts[1]) * 60 + parts[2]) * fps + parts[3])
}

/// Mynd (jpg, png …) lesin beint, rétt snúin eftir EXIF, minnkuð í mesta lagi `max_w` á breidd.
pub fn load_picture(path: &Path, max_w: u32) -> Option<FrameImg> {
    use image::ImageDecoder;
    let mut dec = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let o = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = image::DynamicImage::from_decoder(dec).ok()?;
    img.apply_orientation(o);
    let img = if img.width() > max_w { img.resize(max_w, u32::MAX, image::imageops::FilterType::Triangle) } else { img };
    let rgba = img.to_rgba8();
    Some(FrameImg { w: rgba.width(), h: rgba.height(), rgba: rgba.into_raw() })
}

/// Stærð myndar eins og hún birtist (eftir EXIF-snúningi).
fn picture_size(path: &Path) -> Option<(u32, u32)> {
    use image::metadata::Orientation::*;
    use image::ImageDecoder;
    let mut dec = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    let (w, h) = dec.dimensions();
    Some(match dec.orientation().unwrap_or(NoTransforms) {
        Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH => (h, w),
        _ => (w, h),
    })
}

pub fn probe(tools: &Tools, path: &Path) -> Result<MediaInfo, String> {
    // Mynd: einn rammi, lesinn beint (ffmpeg les ekki myndir sem straum)
    if crate::metaclean::is_image(path) {
        let (width, height) = picture_size(path).ok_or_else(|| crate::i18n::t("Gat ekki lesið myndina.", "Couldn't read the picture.").to_string())?;
        let codec = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        return Ok(MediaInfo { path: path.to_path_buf(), width, height, fps: 25.0, frames: 1, duration: 0.0, has_audio: false, tc_start: 0, codec, audio_channels: 0 });
    }
    let out = command(&tools.ffprobe)
        .args(["-v", "error", "-print_format", "json", "-show_streams", "-show_format"])
        .arg(path)
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .output()
        .map_err(|e| crate::tf!("Gat ekki keyrt ffprobe: {e}", "Couldn't run ffprobe: {e}"))?;
    if !out.status.success() {
        let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(crate::tf!("Gat ekki lesið skrána: {msg}", "Couldn't read the file: {msg}"));
    }
    let v: serde_json::Value =
        serde_json::from_slice(&out.stdout).map_err(|e| crate::tf!("Ólæsilegt svar frá ffprobe: {e}", "Unreadable reply from ffprobe: {e}"))?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"].as_i64() != Some(1))
        .ok_or_else(|| crate::i18n::t("Engin myndrás fannst í skránni.", "No video stream was found in the file.").to_string())?;
    let has_audio = streams.iter().any(|s| s["codec_type"] == "audio");
    let audio_channels = streams
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .and_then(|s| s["channels"].as_u64())
        .unwrap_or(0) as u32;
    let width = video["width"].as_u64().unwrap_or(0) as u32;
    let height = video["height"].as_u64().unwrap_or(0) as u32;
    let fps = video["avg_frame_rate"]
        .as_str()
        .and_then(parse_rate)
        .filter(|f| *f > 1.0 && *f < 240.0)
        .or_else(|| video["r_frame_rate"].as_str().and_then(parse_rate))
        .filter(|f| *f > 0.5 && *f < 1000.0)
        .unwrap_or(25.0);
    let duration = video["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| v["format"]["duration"].as_str().and_then(|s| s.parse::<f64>().ok()))
        .unwrap_or(0.0);
    let frames = video["nb_frames"]
        .as_str()
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|n| *n > 0)
        .unwrap_or_else(|| (duration * fps).round() as i64)
        .max(1);
    let fps_i = (fps.round() as i64).max(1);
    let tc = video["tags"]["timecode"]
        .as_str()
        .or_else(|| v["format"]["tags"]["timecode"].as_str())
        .or_else(|| {
            streams
                .iter()
                .find_map(|s| s["tags"]["timecode"].as_str())
        });
    let tc_start = tc.and_then(|t| parse_timecode(t, fps_i)).unwrap_or(0);
    Ok(MediaInfo {
        path: path.to_path_buf(),
        width,
        height,
        fps,
        frames,
        duration,
        has_audio,
        tc_start,
        codec: video["codec_name"].as_str().unwrap_or("?").to_string(),
        audio_channels,
    })
}

pub struct FrameImg {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
}

/// Les einn ramma sem PNG (fyrir útflutning).
pub fn frame_png(tools: &Tools, info: &MediaInfo, frame: i64, width: u32) -> Option<Vec<u8>> {
    if crate::metaclean::is_image(&info.path) {
        let f = load_picture(&info.path, width)?;
        let img = image::RgbaImage::from_raw(f.w, f.h, f.rgba)?;
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).ok()?;
        return Some(out.into_inner());
    }
    let t = ((frame as f64 - 0.5).max(0.0)) / info.fps;
    let out = command(&tools.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-ss", &format!("{t:.4}"), "-i"])
        .arg(&info.path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={width}:-2"),
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if out.stdout.is_empty() {
        None
    } else {
        Some(out.stdout)
    }
}

/// Lítil smámynd fyrir safnlistann.
pub fn thumbnail(tools: &Tools, path: &Path) -> Option<FrameImg> {
    if crate::metaclean::is_image(path) {
        return load_picture(path, 160);
    }
    let info = probe(tools, path).ok()?;
    let w: u32 = 160;
    let h = (((info.height as f64) * w as f64 / info.width.max(1) as f64).round() as u32).max(2);
    let h = h - h % 2;
    let t = (info.duration * 0.1).min(1.0);
    let out = command(&tools.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-ss", &format!("{t:.3}"), "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={w}:{h}"),
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let need = (w * h * 4) as usize;
    if out.stdout.len() < need {
        return None;
    }
    Some(FrameImg { w, h, rgba: out.stdout[..need].to_vec() })
}

struct FfStream {
    child: Child,
    out: ChildStdout,
    next: i64,
}

impl Drop for FfStream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct DecState {
    wanted: i64,
    playing: bool,
    forward: bool,
    cache: BTreeMap<i64, Arc<FrameImg>>,
    limit: i64,
    failed: Option<String>,
    quit: bool,
}

pub struct Decoder {
    shared: Arc<(Mutex<DecState>, Condvar)>,
}

impl Decoder {
    pub fn new(tools: Tools, info: MediaInfo) -> Decoder {
        // Mynd: einn rammi lesinn beint og geymdur
        if crate::metaclean::is_image(&info.path) {
            let shared = Arc::new((Mutex::new(DecState { limit: 0, forward: true, ..Default::default() }), Condvar::new()));
            let s2 = shared.clone();
            let (w, _) = info.decode_size();
            std::thread::spawn(move || {
                let img = load_picture(&info.path, w);
                let mut st = s2.0.lock().unwrap();
                match img {
                    Some(f) => {
                        st.cache.insert(0, Arc::new(f));
                    }
                    None => st.failed = Some(crate::i18n::t("Gat ekki lesið myndina.", "Couldn't read the picture.").into()),
                }
            });
            return Decoder { shared };
        }
        let shared = Arc::new((
            Mutex::new(DecState {
                limit: info.frames - 1,
                forward: true,
                ..Default::default()
            }),
            Condvar::new(),
        ));
        let s2 = shared.clone();
        std::thread::Builder::new()
            .name("rynir-decoder".into())
            .spawn(move || decode_thread(tools, info, s2))
            .ok();
        Decoder { shared }
    }

    pub fn request(&self, frame: i64, playing: bool, forward: bool) {
        let (lock, cv) = &*self.shared;
        let mut st = lock.lock().unwrap();
        if st.wanted != frame || st.playing != playing || st.forward != forward {
            st.wanted = frame;
            st.playing = playing;
            st.forward = forward;
            cv.notify_all();
        }
    }

    pub fn get(&self, frame: i64) -> Option<Arc<FrameImg>> {
        self.shared.0.lock().unwrap().cache.get(&frame).cloned()
    }

    /// Síðasti rammi sem raunverulega er til (getur verið minni en ffprobe sagði).
    pub fn limit(&self) -> i64 {
        self.shared.0.lock().unwrap().limit
    }

    pub fn error(&self) -> Option<String> {
        self.shared.0.lock().unwrap().failed.clone()
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        let (lock, cv) = &*self.shared;
        lock.lock().unwrap().quit = true;
        cv.notify_all();
    }
}

fn spawn_stream(tools: &Tools, info: &MediaInfo, start: i64, w: u32, h: u32) -> Option<FfStream> {
    let t = ((start as f64 - 0.5).max(0.0)) / info.fps;
    let mut child = command(&tools.ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-nostdin"])
        .args(["-ss", &format!("{t:.5}")])
        .arg("-i")
        .arg(&info.path)
        .args([
            "-an",
            "-sn",
            "-vf",
            &format!("fps={:.6},scale={w}:{h}:flags=bilinear", info.fps),
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let out = child.stdout.take()?;
    Some(FfStream { child, out, next: start })
}

fn decode_thread(tools: Tools, info: MediaInfo, shared: Arc<(Mutex<DecState>, Condvar)>) {
    let (w, h) = info.decode_size();
    let frame_bytes = (w * h * 4) as usize;
    let mut stream: Option<FfStream> = None;
    loop {
        let (target, backward) = {
            let (lock, cv) = &*shared;
            let mut st = lock.lock().unwrap();
            loop {
                if st.quit {
                    return;
                }
                if st.failed.is_some() {
                    st = cv.wait_timeout(st, Duration::from_millis(200)).unwrap().0;
                    continue;
                }
                let last = st.limit.max(0);
                let w = st.wanted.clamp(0, last);
                st.cache.retain(|k, _| *k >= w - KEEP_BEHIND && *k <= w + KEEP_AHEAD);
                let missing = if st.playing && st.forward {
                    (w..=(w + AHEAD).min(last)).find(|f| !st.cache.contains_key(f))
                } else if st.playing {
                    ((w - AHEAD).max(0)..=w).rev().find(|f| !st.cache.contains_key(f))
                } else if st.cache.contains_key(&w) {
                    None
                } else {
                    Some(w)
                };
                match missing {
                    Some(m) => break (m, st.playing && !st.forward),
                    None => {
                        st = cv.wait_timeout(st, Duration::from_millis(30)).unwrap().0;
                    }
                }
            }
        };

        let start = if backward { (target - BACK_CHUNK).max(0) } else { target };
        let reusable = match &stream {
            Some(s) => {
                if backward {
                    s.next >= start && s.next <= target
                } else {
                    s.next <= target && target - s.next <= SKIP_MAX
                }
            }
            None => false,
        };
        if !reusable {
            stream = None;
            stream = spawn_stream(&tools, &info, start, w, h);
            if stream.is_none() {
                let mut st = shared.0.lock().unwrap();
                st.failed = Some(crate::i18n::t("Gat ekki ræst ffmpeg til að lesa myndbandið.", "Couldn't start ffmpeg to read the video.").into());
                continue;
            }
        }

        let s = stream.as_mut().unwrap();
        let mut buf = vec![0u8; frame_bytes];
        let mut abort = false;
        while s.next <= target && !abort {
            match s.out.read_exact(&mut buf) {
                Ok(()) => {
                    let img = Arc::new(FrameImg { w, h, rgba: std::mem::replace(&mut buf, vec![0u8; frame_bytes]) });
                    let mut st = shared.0.lock().unwrap();
                    st.cache.insert(s.next, img);
                    s.next += 1;
                    if st.quit || (st.wanted - target).abs() > SKIP_MAX * 2 {
                        abort = true;
                    }
                }
                Err(_) => {
                    // Skráin endaði fyrr en ffprobe sagði.
                    let mut st = shared.0.lock().unwrap();
                    if s.next <= 0 {
                        st.failed = Some(crate::i18n::t("Ekki tókst að lesa neina ramma úr skránni.", "No frames could be read from the file.").into());
                    } else {
                        // Síðasti rammi sem tókst að lesa (eða rammi á undan leitarstað).
                        st.limit = st.limit.min(s.next - 1);
                    }
                    abort = true;
                }
            }
        }
        if abort {
            if let Some(s) = &stream {
                if s.next <= target {
                    stream = None;
                }
            }
        }
    }
}
