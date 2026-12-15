//! Þjöppun myndbanda með ffmpeg, með forstillingum eins og í HandBrake og
//! sérstakri „Púls“-forstillingu fyrir vefborða (undir 2,5 MB).
//!
//! Gildin í HandBrake-forstillingunum eru áætluð (sömu nöfn, upplausn og rammatíðni,
//! svipuð gæði); ffmpeg sér um sjálfa þjöppunina.

use crate::i18n::t;
use crate::media::{command, MediaInfo, Tools};
use crate::tf;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Nafn Púls-forstillingarinnar (sjálfgefin fyrir „Þjappa strax“).
pub const PULS: &str = "Púls vefborði (undir 2,5 MB)";
/// Hámarksstærð Púls-vefborða.
pub const PULS_MAX_BYTES: u64 = 2_500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Encoder {
    X264,
    X265,
    Av1,
    DnxhrSq,
    DnxhrHqx,
}

impl Encoder {
    pub const ALL: [Encoder; 5] = [Encoder::X264, Encoder::X265, Encoder::Av1, Encoder::DnxhrSq, Encoder::DnxhrHqx];
    pub fn label(self) -> &'static str {
        match self {
            Encoder::X264 => "H.264 (x264)",
            Encoder::X265 => t("H.265 10-bita (x265)", "H.265 10-bit (x265)"),
            Encoder::Av1 => t("AV1 10-bita (SVT-AV1)", "AV1 10-bit (SVT-AV1)"),
            Encoder::DnxhrSq => t("DNxHR SQ (klippiskrá)", "DNxHR SQ (editing file)"),
            Encoder::DnxhrHqx => t("DNxHR HQX 10-bita (klippiskrá)", "DNxHR HQX 10-bit (editing file)"),
        }
    }
    pub fn is_dnx(self) -> bool {
        matches!(self, Encoder::DnxhrSq | Encoder::DnxhrHqx)
    }
    /// Hraðavalkostir kóðarans (x264/x265: forstillingar; SVT-AV1: 12 = hraðast … 1 = best).
    pub fn speeds(self) -> &'static [&'static str] {
        match self {
            Encoder::X264 | Encoder::X265 => {
                &["ultrafast", "superfast", "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow"]
            }
            Encoder::Av1 => &["12", "10", "8", "7", "6", "5", "4", "3", "2", "1"],
            _ => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Rate {
    /// Föst gæði (RF/CRF). Lægri tala = meiri gæði.
    Quality(f32),
    /// Meðalbitahraði í kb/s.
    Bitrate(u32),
    /// Hámarksstærð í bætum: tvær umferðir og þjappað aftur ef skráin fer yfir.
    MaxSize(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Audio {
    Keep,
    Aac(u32),
    Pcm,
    None,
}

impl Audio {
    pub fn label(self) -> String {
        match self {
            Audio::Keep => t("hljóð óbreytt", "audio unchanged").to_string(),
            Audio::Aac(k) => format!("AAC {k} kb/s"),
            Audio::Pcm => t("óþjappað hljóð (PCM)", "uncompressed audio (PCM)").to_string(),
            Audio::None => t("ekkert hljóð", "no audio").to_string(),
        }
    }
    fn kbps(self, channels: u32) -> u32 {
        match self {
            Audio::Aac(k) => k,
            Audio::Keep => 192,
            Audio::Pcm => 48 * 24 * channels.max(2),
            Audio::None => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Container {
    Mp4,
    Mov,
    Mkv,
}

impl Container {
    pub const ALL: [Container; 3] = [Container::Mp4, Container::Mov, Container::Mkv];
    pub fn ext(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mov => "mov",
            Container::Mkv => "mkv",
        }
    }
}

/// Allar stillingar einnar þjöppunar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub encoder: Encoder,
    pub speed: String,
    pub rate: Rate,
    /// Mesta hæð (breidd fylgir: 2160 → 3840, 1080 → 1920 …). None = óbreytt stærð.
    pub max_height: Option<u32>,
    /// Mesta rammatíðni. None = sama og upprunalega.
    pub max_fps: Option<u32>,
    pub audio: Audio,
    /// Halda víðóma (5.1) rásum í stað þess að blanda niður í tvær.
    pub keep_surround: bool,
    pub container: Container,
    /// Vefbestilla (moov fremst: byrjar strax að spila af netþjóni).
    pub web_optimize: bool,
    /// Hámarkslengd í sekúndum (Social-forstillingar).
    pub max_seconds: Option<f64>,
}

/// Breidd sem fylgir hverri hæð (16:9).
pub fn width_for(h: u32) -> u32 {
    match h {
        2160 => 3840,
        1440 => 2560,
        1080 => 1920,
        720 => 1280,
        576 => 720,
        540 => 960,
        480 => 720,
        360 => 640,
        h => h * 16 / 9,
    }
}

pub const HEIGHTS: [u32; 8] = [2160, 1440, 1080, 720, 576, 540, 480, 360];
pub const FPS_CAPS: [u32; 6] = [60, 50, 30, 25, 24, 15];

pub struct Preset {
    pub group: &'static str,
    pub name: &'static str,
    pub settings: Settings,
}

fn s(
    encoder: Encoder,
    speed: &str,
    rate: Rate,
    max_height: Option<u32>,
    max_fps: Option<u32>,
    audio: Audio,
    container: Container,
) -> Settings {
    Settings {
        encoder,
        speed: speed.to_string(),
        rate,
        max_height,
        max_fps,
        audio,
        keep_surround: false,
        container,
        web_optimize: container != Container::Mkv,
        max_seconds: None,
    }
}

/// Hópar forstillinga, í þeirri röð sem þeir birtast.
pub fn groups() -> [&'static str; 4] {
    ["Púls", t("Almennt", "General"), t("Vefur", "Web"), t("Framleiðsla", "Production")]
}

pub fn presets() -> Vec<Preset> {
    use Container::*;
    use Encoder::*;
    let q = Rate::Quality;
    let mut v = Vec::new();
    let mut add = |group: &'static str, name: &'static str, settings: Settings| v.push(Preset { group, name, settings });
    let [puls, general, web, production] = groups();

    // Púls: vefborðar á Púls-auglýsinganetinu mega vera í mesta lagi 2,5 MB.
    // H.264 „slow“, tvær umferðir, stærð og rammatíðni óbreytt, MP4 vefbestillt.
    add(puls, PULS, s(X264, "slow", Rate::MaxSize(PULS_MAX_BYTES), None, None, Audio::Aac(96), Mp4));

    // Almennt – eins og „General“ í HandBrake.
    for (name, speed, rf, h, fps) in [
        ("Very Fast 1080p30", "veryfast", 22.0, 1080, 30),
        ("Very Fast 720p30", "veryfast", 23.0, 720, 30),
        ("Very Fast 576p25", "veryfast", 22.0, 576, 25),
        ("Very Fast 480p30", "veryfast", 22.0, 480, 30),
    ] {
        add(general, name, s(X264, speed, q(rf), Some(h), Some(fps), Audio::Aac(160), Mp4));
    }
    add(general, "Very Fast 2160p60 4K HEVC", s(X265, "superfast", q(24.0), Some(2160), Some(60), Audio::Aac(160), Mp4));
    add(general, "Very Fast 2160p60 4K AV1", s(Av1, "7", q(33.0), Some(2160), Some(60), Audio::Aac(160), Mp4));
    for (name, rf, h, fps) in [
        ("Fast 1080p30", 22.0, 1080, 30),
        ("Fast 720p30", 21.0, 720, 30),
        ("Fast 576p25", 20.0, 576, 25),
        ("Fast 480p30", 20.0, 480, 30),
    ] {
        add(general, name, s(X264, "fast", q(rf), Some(h), Some(fps), Audio::Aac(160), Mp4));
    }
    add(general, "Fast 2160p60 4K HEVC", s(X265, "faster", q(22.0), Some(2160), Some(60), Audio::Aac(160), Mp4));
    add(general, "Fast 2160p60 4K AV1", s(Av1, "6", q(30.0), Some(2160), Some(60), Audio::Aac(160), Mp4));
    for (name, rf, h, fps) in [
        ("HQ 1080p30 Surround", 20.0, 1080, 30),
        ("HQ 720p30 Surround", 20.0, 720, 30),
        ("HQ 576p25 Surround", 19.0, 576, 25),
        ("HQ 480p30 Surround", 19.0, 480, 30),
    ] {
        let mut st = s(X264, "slow", q(rf), Some(h), Some(fps), Audio::Aac(160), Mp4);
        st.keep_surround = true;
        add(general, name, st);
    }
    let mut st = s(X265, "medium", q(20.0), Some(2160), Some(60), Audio::Aac(160), Mp4);
    st.keep_surround = true;
    add(general, "HQ 2160p60 4K HEVC Surround", st);
    let mut st = s(Av1, "4", q(28.0), Some(2160), Some(60), Audio::Aac(160), Mp4);
    st.keep_surround = true;
    add(general, "HQ 2160p60 4K AV1 Surround", st);
    for (name, rf, h, fps) in [
        ("Super HQ 1080p30 Surround", 18.0, 1080, 30),
        ("Super HQ 720p30 Surround", 18.0, 720, 30),
        ("Super HQ 576p25 Surround", 17.0, 576, 25),
        ("Super HQ 480p30 Surround", 17.0, 480, 30),
    ] {
        let mut st = s(X264, "veryslow", q(rf), Some(h), Some(fps), Audio::Aac(256), Mp4);
        st.keep_surround = true;
        add(general, name, st);
    }
    let mut st = s(X265, "veryslow", q(18.0), Some(2160), Some(60), Audio::Aac(256), Mp4);
    st.keep_surround = true;
    add(general, "Super HQ 2160p60 4K HEVC Surround", st);
    let mut st = s(Av1, "3", q(25.0), Some(2160), Some(60), Audio::Aac(256), Mp4);
    st.keep_surround = true;
    add(general, "Super HQ 2160p60 4K AV1 Surround", st);

    // Vefur – „Creator“ og „Social“ í HandBrake.
    for (name, h) in [
        ("Creator 2160p60 4K", 2160),
        ("Creator 1440p60 2.5K", 1440),
        ("Creator 1080p60", 1080),
        ("Creator 720p60", 720),
    ] {
        add(web, name, s(X264, "medium", q(18.0), Some(h), Some(60), Audio::Aac(320), Mp4));
    }
    for (name, mb, secs, h) in [
        ("Social 25 MB 30 Seconds 1080p60", 25, 30.0, 1080),
        ("Social 25 MB 1 Minute 720p60", 25, 60.0, 720),
        ("Social 25 MB 2 Minutes 540p60", 25, 120.0, 540),
        ("Social 25 MB 5 Minutes 360p60", 25, 300.0, 360),
        ("Social 10 MB 30 Seconds 720p60", 10, 30.0, 720),
        ("Social 10 MB 1 Minute 540p60", 10, 60.0, 540),
        ("Social 10 MB 2 Minutes 360p60", 10, 120.0, 360),
    ] {
        let mut st = s(X264, "medium", Rate::MaxSize(mb * 1_000_000), Some(h), Some(60), Audio::Aac(128), Mp4);
        st.max_seconds = Some(secs);
        add(web, name, st);
    }

    // Framleiðsla – klippiskrár.
    add(production, "Production Max", s(X264, "fast", q(8.0), None, None, Audio::Pcm, Mov));
    add(production, "Production Standard", s(X264, "fast", q(14.0), None, None, Audio::Pcm, Mov));
    add(production, "Production Proxy 1080p", s(X264, "veryfast", q(22.0), Some(1080), None, Audio::Pcm, Mov));
    add(production, "Production Proxy 540p", s(X264, "veryfast", q(22.0), Some(540), None, Audio::Pcm, Mov));
    add(production, "Production DNxHR HQX", s(DnxhrHqx, "", q(0.0), None, None, Audio::Pcm, Mov));
    add(production, "Production DNxHR SQ", s(DnxhrSq, "", q(0.0), None, None, Audio::Pcm, Mov));
    add(production, "Production DNxHR Proxy 1080p", s(DnxhrSq, "", q(0.0), Some(1080), None, Audio::Pcm, Mov));
    add(production, "Production DNxHR Proxy 540p", s(DnxhrSq, "", q(0.0), Some(540), None, Audio::Pcm, Mov));
    v
}

pub fn find_preset(name: &str) -> Option<Preset> {
    let n = name.trim().to_lowercase();
    presets()
        .into_iter()
        .find(|p| p.name.to_lowercase() == n || (n == "púls" || n == "puls") && p.name == PULS)
}

pub fn fmt_bytes(b: u64) -> String {
    let mb = b as f64 / 1_000_000.0;
    let s = if mb >= 100.0 {
        format!("{mb:.0} MB")
    } else if mb >= 1.0 {
        // „2.50“ → „2.5“, „3.00“ → „3“ (eins og „Púls vefborði (undir 2,5 MB)“).
        let n = format!("{mb:.2}");
        let n = n.trim_end_matches('0').trim_end_matches('.').to_string();
        format!("{n} MB")
    } else {
        format!("{:.0} kB", b as f64 / 1000.0)
    };
    if crate::i18n::en() {
        s
    } else {
        s.replace('.', ",")
    }
}

pub fn fmt_duration(secs: f64) -> String {
    let s = secs.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Stutt lýsing á stillingum („H.264 (x264) · undir 2,5 MB, 2 umferðir · mp4“).
pub fn summary(st: &Settings) -> String {
    let rate = match st.rate {
        Rate::Quality(rf) if !st.encoder.is_dnx() => tf!("gæði RF {rf:.0}", "quality RF {rf:.0}"),
        Rate::Quality(_) => String::new(),
        Rate::Bitrate(k) => format!("{k} kb/s"),
        Rate::MaxSize(b) => tf!("undir {}, 2 umferðir", "under {}, 2 passes", fmt_bytes(b)),
    };
    let size = match st.max_height {
        None => t("óbreytt stærð", "original size").to_string(),
        Some(h) => tf!("mest {h}p", "max {h}p"),
    };
    let fps = match st.max_fps {
        None => t("óbreytt rammatíðni", "original frame rate").to_string(),
        Some(f) => tf!("mest {f} r/s", "max {f} fps"),
    };
    let mut parts = vec![st.encoder.label().to_string()];
    if !rate.is_empty() {
        parts.push(rate);
    }
    parts.extend([size, fps, st.audio.label(), st.container.ext().to_string()]);
    parts.join(" · ")
}

/// Villa í stillingum sem kemur í veg fyrir þjöppun.
pub fn validate(st: &Settings) -> Option<String> {
    if st.encoder.is_dnx() && st.container == Container::Mp4 {
        return Some(t("DNxHR passar ekki í MP4. Veldu MOV eða MKV (eða H.264/H.265).", "DNxHR doesn't fit in MP4. Choose MOV or MKV (or H.264/H.265).").into());
    }
    None
}

/// Lengdin sem verður þjöppuð (Social-forstillingar stytta).
pub fn out_duration(info: &MediaInfo, st: &Settings) -> f64 {
    match st.max_seconds {
        Some(m) if info.duration > 0.0 => info.duration.min(m),
        Some(m) => m,
        None => info.duration,
    }
}

fn audio_channels(info: &MediaInfo, st: &Settings) -> u32 {
    if st.keep_surround && info.audio_channels > 2 {
        info.audio_channels.min(8)
    } else {
        2
    }
}

/// Bitahraði myndar (kb/s) sem nær `bytes` fyrir þessa lengd, með 4% svigrúmi fyrir ílát.
fn video_kbps_for(bytes: u64, secs: f64, audio_kbps: u32) -> u32 {
    let total_kbps = bytes as f64 * 8.0 / 1000.0 / secs.max(0.1) * 0.96;
    ((total_kbps - audio_kbps as f64).max(30.0)) as u32
}

/// Ein ffmpeg-skipun. `pass`: None = ein umferð, Some(1|2) = tvær umferðir.
#[allow(clippy::too_many_arguments)]
fn build_args(
    info: &MediaInfo,
    st: &Settings,
    input: &Path,
    output: &Path,
    start: Option<f64>,
    length: Option<f64>,
    video_kbps: Option<u32>,
    pass: Option<(u8, &Path)>,
    gpu: Option<crate::hw::Gpu>,
) -> Vec<String> {
    // skjákortið kóðar bara H.264/H.265 í einni umferð (tvær umferðir þurfa x264/x265)
    let gpu = gpu.filter(|_| pass.is_none() && matches!(st.encoder, Encoder::X264 | Encoder::X265));
    let mut a: Vec<String> = ["-hide_banner", "-nostdin", "-y", "-loglevel", "error", "-progress", "pipe:1", "-nostats"]
        .iter()
        .map(|x| x.to_string())
        .collect();
    if let Some(ss) = start {
        a.extend(["-ss".into(), format!("{ss:.3}")]);
    }
    if let Some(t) = length.or(st.max_seconds) {
        a.extend(["-t".into(), format!("{t:.3}")]);
    }
    if gpu.is_some() {
        // skjákortið les líka myndbandið (fljótlegra með stórar 4K / HEVC skrár)
        a.extend(["-hwaccel".into(), "auto".into()]);
    }
    a.push("-i".into());
    a.push(input.display().to_string());
    a.extend(["-map", "0:v:0", "-map", "0:a:0?", "-map_metadata", "0", "-sn", "-dn"].iter().map(|x| x.to_string()));
    if let Some(h) = st.max_height {
        let w = width_for(h);
        a.push("-vf".into());
        a.push(format!(
            "scale=w='min(iw,{w})':h='min(ih,{h})':force_original_aspect_ratio=decrease:force_divisible_by=2"
        ));
    } else if !st.encoder.is_dnx() {
        // x264/x265 þurfa sléttar víddir.
        a.push("-vf".into());
        a.push("scale=trunc(iw/2)*2:trunc(ih/2)*2".into());
    }
    if let Some(f) = st.max_fps {
        if info.fps > f as f64 + 0.01 {
            a.extend(["-fpsmax".into(), f.to_string()]);
        }
    }
    let hw_crf = match (st.rate, video_kbps) {
        (Rate::Quality(rf), None) => Some(rf.round().max(0.0) as u32),
        (Rate::MaxSize(_), None) => Some(23),
        _ => None,
    };
    match st.encoder {
        Encoder::X264 | Encoder::X265 if gpu.is_some() => {
            a.extend(crate::hw::video_args(gpu.unwrap(), matches!(st.encoder, Encoder::X265), hw_crf));
        }
        Encoder::X264 => {
            a.extend(["-c:v", "libx264", "-preset"].iter().map(|x| x.to_string()));
            a.push(if st.speed.is_empty() { "medium".into() } else { st.speed.clone() });
            a.extend(["-pix_fmt".into(), "yuv420p".into()]);
        }
        Encoder::X265 => {
            a.extend(["-c:v", "libx265", "-preset"].iter().map(|x| x.to_string()));
            a.push(if st.speed.is_empty() { "medium".into() } else { st.speed.clone() });
            a.extend(["-pix_fmt", "yuv420p10le", "-tag:v", "hvc1", "-x265-params", "log-level=error"].iter().map(|x| x.to_string()));
        }
        Encoder::Av1 => {
            a.extend(["-c:v", "libsvtav1", "-preset"].iter().map(|x| x.to_string()));
            a.push(if st.speed.is_empty() { "6".into() } else { st.speed.clone() });
            a.extend(["-pix_fmt".into(), "yuv420p10le".into()]);
        }
        Encoder::DnxhrSq => {
            a.extend(["-c:v", "dnxhd", "-profile:v", "dnxhr_sq", "-pix_fmt", "yuv422p"].iter().map(|x| x.to_string()));
        }
        Encoder::DnxhrHqx => {
            a.extend(["-c:v", "dnxhd", "-profile:v", "dnxhr_hqx", "-pix_fmt", "yuv422p10le"].iter().map(|x| x.to_string()));
        }
    }
    if !st.encoder.is_dnx() {
        match (st.rate, video_kbps) {
            (_, Some(k)) | (Rate::Bitrate(k), None) => {
                a.extend(["-b:v".into(), format!("{k}k")]);
                if let Some((n, log)) = pass {
                    // Bara fyrir myndina (`:v`): nýrri ffmpeg (8+) lætur annars hljóðið (aac) líka
                    // leita að skrá úr fyrri umferð, sem er ekki til, og þjöppunin stöðvast.
                    a.extend(["-pass:v".into(), n.to_string(), "-passlogfile:v".into(), log.display().to_string()]);
                }
            }
            // (á skjákortinu eru gæðin þegar sett í video_args)
            (Rate::Quality(_), None) | (Rate::MaxSize(_), None) if gpu.is_some() => {}
            (Rate::Quality(rf), None) => a.extend(["-crf".into(), format!("{rf}")]),
            (Rate::MaxSize(_), None) => a.extend(["-crf".into(), "23".into()]),
        }
    }
    let first_pass = matches!(pass, Some((1, _)));
    if first_pass || st.audio == Audio::None || !info.has_audio {
        a.push("-an".into());
    } else {
        match st.audio {
            Audio::Pcm => a.extend(["-c:a".into(), "pcm_s24le".into()]),
            Audio::Keep => a.extend(["-c:a".into(), "copy".into()]),
            Audio::Aac(k) => {
                let ch = audio_channels(info, st);
                let k = if ch > 2 { k.max(384) } else { k };
                a.extend(["-c:a".into(), "aac".into(), "-b:a".into(), format!("{k}k"), "-ac".into(), ch.to_string()]);
            }
            Audio::None => {}
        }
    }
    if first_pass {
        a.extend(["-f".into(), "null".into(), if cfg!(windows) { "NUL".into() } else { "/dev/null".into() }]);
        return a;
    }
    if st.container != Container::Mkv {
        // Engin aukarás fyrir tímakóða (vefborðar eiga að vera hreinar skrár).
        a.extend(["-write_tmcd".into(), "0".into()]);
    }
    if st.web_optimize && st.container != Container::Mkv {
        a.extend(["-movflags".into(), "+faststart".into()]);
    }
    match st.container {
        Container::Mp4 => a.extend(["-f".into(), "mp4".into()]),
        Container::Mov => a.extend(["-f".into(), "mov".into()]),
        Container::Mkv => a.extend(["-f".into(), "matroska".into()]),
    }
    a.push(output.display().to_string());
    a
}

/// Staða í gangi.
#[derive(Clone, Default)]
pub struct Progress {
    /// 0..1
    pub fraction: f32,
    pub text: String,
}

/// Niðurstaða þjöppunar.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub source: PathBuf,
    pub output: PathBuf,
    pub before: u64,
    pub after: u64,
    pub overwritten: bool,
    /// Skráin var þegar undir mörkunum og engu var breytt.
    pub unchanged: bool,
}

impl Outcome {
    pub fn message(&self) -> String {
        let name = self.source.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if self.unchanged {
            return tf!(
                "{name} er þegar {} – undir {}. Engu breytt.",
                "{name} is already {} – under {}. Nothing changed.",
                fmt_bytes(self.before),
                fmt_bytes(PULS_MAX_BYTES)
            );
        }
        let pct = if self.before > 0 {
            (self.after as f64 / self.before as f64 - 1.0) * 100.0
        } else {
            0.0
        };
        let change = if pct > 0.0 {
            tf!("{:.0}% stærri", "{:.0}% larger", pct)
        } else {
            tf!("{:.0}% minni", "{:.0}% smaller", -pct)
        };
        let head = if self.overwritten { t("Skrá yfirskrifuð:", "File overwritten:") } else { t("Ný skrá vistuð:", "New file saved:") };
        let out_name = self.output.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        tf!(
            "{head} {out_name} fór úr {} í {} ({change})",
            "{head} {out_name} went from {} to {} ({change})",
            fmt_bytes(self.before),
            fmt_bytes(self.after)
        )
    }
}

/// Hvert á að vista.
#[derive(Clone, Debug)]
pub enum Target {
    NewFile(PathBuf),
    Overwrite,
}

/// Þjöppun í bakgrunni.
pub struct Job {
    pub source: PathBuf,
    pub cancel: Arc<AtomicBool>,
    pub progress: Arc<Mutex<Progress>>,
    pub rx: Receiver<Result<Outcome, String>>,
    pub started: Instant,
}

/// Sjálfgefið nafn nýrrar skráar: „nafn_thjappad.mp4“.
pub fn default_output(source: &Path, st: &Settings) -> PathBuf {
    let stem = source.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let dir = source.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut out = dir.join(format!("{stem}_thjappad.{}", st.container.ext()));
    let mut n = 2;
    while out.exists() {
        out = dir.join(format!("{stem}_thjappad_{n}.{}", st.container.ext()));
        n += 1;
    }
    out
}

/// Er hægt að yfirskrifa skrána með þessum stillingum (sama skráarending)?
pub fn can_overwrite(source: &Path, st: &Settings) -> Result<(), String> {
    let ext = source.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let ok = match st.container {
        Container::Mp4 => ext == "mp4" || ext == "m4v",
        Container::Mov => ext == "mov",
        Container::Mkv => ext == "mkv",
    };
    if ok {
        Ok(())
    } else {
        Err(tf!(
            "Ekki er hægt að yfirskrifa .{ext}-skrá með þjappaðri útgáfu. Taktu hakið af og búðu til nýja skrá.",
            "A .{ext} file can't be overwritten with the compressed version. Untick it and create a new file."
        ))
    }
}

/// Byrjar þjöppun í bakgrunni (myndbandið er lesið þar líka, netdrif geta verið hæg).
pub fn start(tools: Tools, source: PathBuf, st: Settings, target: Target) -> Job {
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Mutex::new(Progress { fraction: 0.0, text: t("Les myndbandið…", "Reading the video…").into() }));
    let (tx, rx) = channel();
    let (c2, p2) = (cancel.clone(), progress.clone());
    let src = source.clone();
    std::thread::Builder::new()
        .name("rynir-compress".into())
        .spawn(move || {
            let r = crate::media::probe(&tools, &src).and_then(|info| run(&tools, &info, &st, &target, &c2, &p2));
            let _ = tx.send(r);
        })
        .ok();
    Job { source, cancel, progress, rx, started: Instant::now() }
}

/// Keyrir ffmpeg og uppfærir framvinduna út frá `out_time_us`.
fn run_ffmpeg(
    tools: &Tools,
    args: &[String],
    secs: f64,
    cancel: &AtomicBool,
    progress: &Mutex<Progress>,
    span: (f32, f32),
    prefix: &str,
) -> Result<(), String> {
    let mut child = command(&tools.ffmpeg)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| tf!("Gat ekki ræst ffmpeg: {e}", "Couldn't start ffmpeg: {e}"))?;
    let stderr = child.stderr.take();
    let err_text = Arc::new(Mutex::new(String::new()));
    let et = err_text.clone();
    let err_thread = std::thread::spawn(move || {
        if let Some(e) = stderr {
            for line in BufReader::new(e).lines().map_while(Result::ok) {
                let mut s = et.lock().unwrap();
                if s.len() < 4000 {
                    s.push_str(&line);
                    s.push('\n');
                }
            }
        }
    });
    let started = Instant::now();
    let mut speed = String::new();
    if let Some(out) = child.stdout.take() {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                break;
            }
            if let Some(v) = line.strip_prefix("speed=") {
                speed = v.trim().to_string();
            }
            let us = line
                .strip_prefix("out_time_us=")
                .or_else(|| line.strip_prefix("out_time_ms="))
                .and_then(|v| v.trim().parse::<f64>().ok());
            if let Some(us) = us {
                let f = (us / 1_000_000.0 / secs.max(0.01)).clamp(0.0, 1.0) as f32;
                let el = started.elapsed().as_secs_f64();
                let mut text = format!("{prefix}{:.0}%", f * 100.0);
                if f > 0.02 {
                    let left = el / f as f64 * (1.0 - f as f64);
                    text += &tf!(" · um {} eftir", " · about {} left", fmt_duration(left));
                }
                if !speed.is_empty() && speed != "N/A" {
                    text += &tf!(" · hraði {speed}", " · speed {speed}");
                }
                let mut p = progress.lock().unwrap();
                p.fraction = span.0 + (span.1 - span.0) * f;
                p.text = text;
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let _ = err_thread.join();
    if cancel.load(Ordering::Relaxed) {
        return Err(t("Hætt við þjöppun. Ekkert var vistað.", "Compression cancelled. Nothing was saved.").into());
    }
    if !status.success() {
        let e = err_text.lock().unwrap().trim().to_string();
        let e = if e.is_empty() { t("ffmpeg hætti með villu", "ffmpeg stopped with an error").to_string() } else { e };
        return Err(tf!("Þjöppun mistókst: {e}", "Compression failed: {e}"));
    }
    Ok(())
}

fn temp_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    dir.join(format!(".{stem}.{}.rynir-tmp.{ext}", std::process::id()))
}

fn run(
    tools: &Tools,
    info: &MediaInfo,
    st: &Settings,
    target: &Target,
    cancel: &AtomicBool,
    progress: &Mutex<Progress>,
) -> Result<Outcome, String> {
    if let Some(e) = validate(st) {
        return Err(e);
    }
    let source = info.path.clone();
    let before = std::fs::metadata(&source).map(|m| m.len()).unwrap_or(0);
    let overwrite = matches!(target, Target::Overwrite);
    if overwrite {
        can_overwrite(&source, st)?;
    }
    // Púls/hámarksstærð: ef skráin er þegar undir mörkunum (og ekki stytt eða minnkuð) er engu breytt.
    if let Rate::MaxSize(limit) = st.rate {
        if before > 0 && before <= limit && st.max_seconds.map(|m| info.duration <= m).unwrap_or(true) && st.max_height.map(|h| info.height <= h).unwrap_or(true) {
            return Ok(Outcome { source: source.clone(), output: source, before, after: before, overwritten: false, unchanged: true });
        }
    }
    let dir = source.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = source.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "video".into());
    let final_out = match target {
        Target::NewFile(p) => p.clone(),
        Target::Overwrite => source.clone(),
    };
    if !overwrite && final_out == source {
        return Err(t(
            "Nýja skráin má ekki heita það sama og upprunalega. Hakaðu frekar við „Yfirskrifa“.",
            "The new file can't have the same name as the original. Tick “Overwrite” instead.",
        )
        .into());
    }
    let out_dir = final_out.parent().map(Path::to_path_buf).unwrap_or(dir.clone());
    let tmp = temp_path(&out_dir, &stem, st.container.ext());
    let secs = out_duration(info, st);
    let result = (|| -> Result<u64, String> {
        match st.rate {
            Rate::MaxSize(limit) if !st.encoder.is_dnx() => {
                if secs <= 0.0 {
                    return Err(t("Lengd myndbandsins er óþekkt", "The video's length is unknown").into());
                }
                let akbps = if info.has_audio { st.audio.kbps(audio_channels(info, st)) } else { 0 };
                let mut kbps = video_kbps_for(limit, secs, akbps);
                let log = std::env::temp_dir().join(format!("rynir-2pass-{}-{}", std::process::id(), crate::review::now_secs()));
                let mut size = 0;
                // Þjappað aftur með lægri bitahraða ef skráin fer yfir mörkin.
                for attempt in 1..=3 {
                    let pre = if attempt > 1 { tf!("Tilraun {attempt} · ", "Attempt {attempt} · ") } else { String::new() };
                    let p1 = build_args(info, st, &source, &tmp, None, None, Some(kbps), Some((1, &log)), None);
                    run_ffmpeg(tools, &p1, secs, cancel, progress, (0.0, 0.5), &tf!("{pre}Umferð 1 af 2 · ", "{pre}Pass 1 of 2 · "))?;
                    let p2 = build_args(info, st, &source, &tmp, None, None, Some(kbps), Some((2, &log)), None);
                    run_ffmpeg(tools, &p2, secs, cancel, progress, (0.5, 1.0), &tf!("{pre}Umferð 2 af 2 · ", "{pre}Pass 2 of 2 · "))?;
                    size = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
                    if size <= limit || size == 0 {
                        break;
                    }
                    kbps = ((kbps as f64) * (limit as f64 / size as f64) * 0.95) as u32;
                }
                for ext in ["", "-0.log", "-0.log.mbtree", "-0.log.temp", "-0.log.mbtree.temp"] {
                    let mut f = log.as_os_str().to_owned();
                    f.push(ext);
                    let _ = std::fs::remove_file(PathBuf::from(f));
                }
                Ok(size)
            }
            _ => {
                // Skjákortið ef kveikt er á því; ef það bregst er þjappað aftur á örgjörvanum.
                let gpu = crate::hw::active(&tools.ffmpeg);
                let args = build_args(info, st, &source, &tmp, None, None, None, None, gpu);
                match run_ffmpeg(tools, &args, secs, cancel, progress, (0.0, 1.0), "") {
                    Err(_) if gpu.is_some() && !cancel.load(Ordering::Relaxed) => {
                        let _ = std::fs::remove_file(&tmp);
                        let args = build_args(info, st, &source, &tmp, None, None, None, None, None);
                        run_ffmpeg(tools, &args, secs, cancel, progress, (0.0, 1.0), "")?;
                    }
                    r => r?,
                }
                Ok(std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0))
            }
        }
    })();
    let after = match result {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    {
        let mut p = progress.lock().unwrap();
        p.fraction = 1.0;
        p.text = t("Vista…", "Saving…").into();
    }
    // Færa tímabundnu skrána á sinn stað (reynt aftur ef skráin er í notkun).
    let mut last_err = String::new();
    for attempt in 1..=20 {
        if overwrite || final_out.exists() {
            // rename yfirskrifar á Mac/Linux; á Windows þarf að eyða fyrst.
            #[cfg(windows)]
            {
                if final_out.exists() {
                    if let Err(e) = std::fs::remove_file(&final_out) {
                        last_err = e.to_string();
                        progress.lock().unwrap().text = tf!("Tilraun {attempt} · ", "Attempt {attempt} · ") + t("Vista…", "Saving…");
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        continue;
                    }
                }
            }
        }
        match std::fs::rename(&tmp, &final_out) {
            Ok(()) => {
                return Ok(Outcome { source, output: final_out, before, after, overwritten: overwrite, unchanged: false });
            }
            Err(e) => {
                last_err = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err(tf!(
        "Gat ekki vistað {} ({last_err}). Er skráin opin í öðru forriti?",
        "Couldn't save {} ({last_err}). Is the file open in another program?",
        final_out.display()
    ))
}

/// Áætlar stærð útkomunnar með því að þjappa þremur stuttum bútum með sömu
/// stillingum og framreikna. Keyrt í bakgrunni.
pub fn estimate(tools: &Tools, info: &MediaInfo, st: &Settings, cancel: &AtomicBool) -> Result<u64, String> {
    let secs = out_duration(info, st);
    if secs <= 0.0 {
        return Err(t("Lengd myndbandsins er óþekkt", "The video's length is unknown").into());
    }
    if let Rate::MaxSize(limit) = st.rate {
        let before = std::fs::metadata(&info.path).map(|m| m.len()).unwrap_or(0);
        return Ok(before.min(limit));
    }
    let mut est = st.clone();
    est.web_optimize = false;
    let clip = (secs / 10.0).clamp(0.5, 2.0);
    let starts: Vec<f64> = if secs <= clip * 3.0 {
        vec![0.0]
    } else {
        [0.15, 0.5, 0.85].iter().map(|f| (secs * f - clip / 2.0).max(0.0)).collect()
    };
    let mut total = 0u64;
    let mut covered = 0.0;
    let progress = Mutex::new(Progress::default());
    for (i, ss) in starts.iter().enumerate() {
        let len = if starts.len() == 1 { secs } else { clip };
        let tmp = std::env::temp_dir().join(format!("rynir-best-{}-{i}.{}", std::process::id(), est.container.ext()));
        let args = build_args(info, &est, &info.path, &tmp, Some(*ss), Some(len), None, None, crate::hw::active(&tools.ffmpeg));
        let r = run_ffmpeg(tools, &args, len, cancel, &progress, (0.0, 1.0), "");
        let size = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        let _ = std::fs::remove_file(&tmp);
        r.map_err(|_| t("Ekki tókst að áætla stærð með þessum stillingum", "Couldn't estimate the size with these settings").to_string())?;
        total += size;
        covered += len;
    }
    if covered <= 0.0 || total == 0 {
        return Err(t("Ekki tókst að áætla stærð", "Couldn't estimate the size").into());
    }
    Ok((total as f64 / covered * secs) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puls_preset_exists_and_targets_size() {
        let p = find_preset("Púls").expect("Púls");
        assert_eq!(p.name, PULS);
        assert_eq!(p.settings.rate, Rate::MaxSize(PULS_MAX_BYTES));
        assert_eq!(p.settings.container, Container::Mp4);
        assert!(p.settings.web_optimize);
        assert_eq!(p.settings.max_height, None);
    }

    #[test]
    fn bitrate_fits_target() {
        // 15 s undir 2,5 MB með 96 kb/s hljóði: myndin fær ~1184 kb/s.
        let k = video_kbps_for(PULS_MAX_BYTES, 15.0, 96);
        let total_bytes = (k + 96) as f64 * 1000.0 / 8.0 * 15.0;
        assert!(total_bytes < PULS_MAX_BYTES as f64, "{k}");
        assert!(k > 1000, "{k}");
    }

    #[test]
    fn dnx_needs_mov() {
        let mut st = find_preset("Production DNxHR SQ").unwrap().settings;
        assert!(validate(&st).is_none());
        st.container = Container::Mp4;
        assert!(validate(&st).is_some());
    }
}
