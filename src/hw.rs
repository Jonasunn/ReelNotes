//! Vélbúnaðarhröðun: skjákortið (GPU) kóðar myndbandið við útflutning og þjöppun.
//!
//! NVIDIA (NVENC), Intel (Quick Sync) og AMD (AMF) á Windows, Apple VideoToolbox á Mac.
//! Hvaða kort virkar er prófað einu sinni með stuttri prufukóðun; ef kóðun á skjákortinu
//! mistekst seinna er sjálfkrafa kóðað á örgjörvanum í staðinn (eins og áður).

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gpu {
    Nvidia,
    Intel,
    Amd,
    Apple,
}

impl Gpu {
    pub fn label(self) -> &'static str {
        match self {
            Gpu::Nvidia => "NVIDIA (NVENC)",
            Gpu::Intel => "Intel Quick Sync",
            Gpu::Amd => "AMD (AMF)",
            Gpu::Apple => "Apple VideoToolbox",
        }
    }
    fn encoder(self, hevc: bool) -> &'static str {
        match (self, hevc) {
            (Gpu::Nvidia, false) => "h264_nvenc",
            (Gpu::Nvidia, true) => "hevc_nvenc",
            (Gpu::Intel, false) => "h264_qsv",
            (Gpu::Intel, true) => "hevc_qsv",
            (Gpu::Amd, false) => "h264_amf",
            (Gpu::Amd, true) => "hevc_amf",
            (Gpu::Apple, false) => "h264_videotoolbox",
            (Gpu::Apple, true) => "hevc_videotoolbox",
        }
    }
    /// Dílasnið sem kóðarinn tekur við (8 bita).
    fn pix_fmt(self) -> &'static str {
        match self {
            Gpu::Intel | Gpu::Amd => "nv12",
            Gpu::Nvidia | Gpu::Apple => "yuv420p",
        }
    }
}

static ENABLED: AtomicBool = AtomicBool::new(false);
/// None = ekki prófað enn; Some(None) = ekkert skjákort virkaði; Some(Some(g)) = þetta virkar.
static FOUND: Mutex<Option<Option<Gpu>>> = Mutex::new(None);
static PROBING: AtomicBool = AtomicBool::new(false);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Niðurstaða prófunarinnar, ef hún liggur fyrir.
pub fn found() -> Option<Option<Gpu>> {
    *FOUND.lock().unwrap()
}

pub fn probing() -> bool {
    PROBING.load(Ordering::Relaxed)
}

fn candidates() -> &'static [Gpu] {
    if cfg!(target_os = "macos") {
        &[Gpu::Apple]
    } else if cfg!(windows) {
        &[Gpu::Nvidia, Gpu::Intel, Gpu::Amd]
    } else {
        &[Gpu::Nvidia, Gpu::Intel]
    }
}

/// Stutt prufukóðun: virkar þessi kóðari á þessari tölvu (rekill, kort)?
fn works(ffmpeg: &Path, g: Gpu) -> bool {
    let mut c = crate::cutline::media::command(ffmpeg);
    c.args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=640x360:r=30", "-frames:v", "10", "-c:v", g.encoder(false), "-pix_fmt", g.pix_fmt(), "-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c.status().map(|s| s.success()).unwrap_or(false)
}

/// Finnur skjákort sem getur kóðað (prófað einu sinni, svo munað). Bíður eftir niðurstöðu.
pub fn detect_now(ffmpeg: &Path) -> Option<Gpu> {
    if let Some(r) = found() {
        return r;
    }
    let r = candidates().iter().copied().find(|g| works(ffmpeg, *g));
    *FOUND.lock().unwrap() = Some(r);
    r
}

/// Prófar í bakgrunni (svo stillingaglugginn geti sagt hvaða kort fannst).
pub fn detect_in_background(ffmpeg: PathBuf) {
    if found().is_some() || PROBING.swap(true, Ordering::Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        detect_now(&ffmpeg);
        PROBING.store(false, Ordering::Relaxed);
    });
}

/// Skjákortið sem á að nota núna: kveikt á valkostinum og kort fannst.
pub fn active(ffmpeg: &Path) -> Option<Gpu> {
    if !enabled() {
        return None;
    }
    detect_now(ffmpeg)
}

/// Rök fyrir kóðun á skjákortinu: kóðari, dílasnið og gæði sambærileg við x264/x265 `crf`.
/// `crf = None` þýðir að bitahraði er gefinn sér (`-b:v`).
pub fn video_args(g: Gpu, hevc: bool, crf: Option<u32>) -> Vec<String> {
    let mut a: Vec<String> = vec!["-c:v".into(), g.encoder(hevc).into()];
    match g {
        Gpu::Nvidia => a.extend(["-preset", "p5", "-tune", "hq"].map(String::from)),
        Gpu::Intel => a.extend(["-preset", "medium"].map(String::from)),
        Gpu::Amd => a.extend(["-quality", "balanced"].map(String::from)),
        Gpu::Apple => {}
    }
    if let Some(q) = crf {
        match g {
            // Jafngæði. Sama tala gefur stærri skrá á skjákortinu en með x264, svo hún er hækkuð
            // (mælt á NVIDIA: crf 22 → cq 22 gaf 60 % stærri skrá; +4 gefur svipaða stærð).
            Gpu::Nvidia => a.extend(["-rc".into(), "vbr".into(), "-cq".into(), (q + 4).to_string(), "-b:v".into(), "0".into(), "-spatial-aq".into(), "1".into()]),
            Gpu::Intel => a.extend(["-global_quality".into(), (q + 2).to_string()]),
            Gpu::Amd => a.extend(["-rc".into(), "cqp".into(), "-qp_i".into(), (q + 3).to_string(), "-qp_p".into(), (q + 5).to_string()]),
            // VideoToolbox: 1–100, hærra = betra
            Gpu::Apple => a.extend(["-q:v".into(), (105i32 - q as i32 * 2).clamp(35, 85).to_string()]),
        }
    }
    a.extend(["-pix_fmt".into(), g.pix_fmt().into()]);
    if hevc {
        a.extend(["-tag:v".into(), "hvc1".into()]);
    }
    a
}

/// Hakið „Nota skjákortið (GPU)“ með stöðu (hvaða kort fannst), fyrir Stillingar og
/// útflutningsgluggann. Skilar `true` ef hakinu var breytt.
pub fn ui_toggle(ui: &mut eframe::egui::Ui, ffmpeg: Option<&Path>) -> bool {
    use crate::i18n::t;
    use eframe::egui::{Color32, RichText};
    let mut on = enabled();
    let changed = ui
        .checkbox(&mut on, t("Nota skjákortið (GPU) til að flytja út og þjappa hraðar", "Use the graphics card (GPU) for faster export and compression"))
        .on_hover_text(t(
            "Skjákortið les myndböndin og kóðar útkomuna (NVIDIA, Intel, AMD eða Apple). Oft margfalt hraðara; skráin getur orðið aðeins stærri við sömu gæði. Ef það gengur ekki er notaður örgjörvinn eins og áður.",
            "The graphics card reads the videos and encodes the result (NVIDIA, Intel, AMD or Apple). Often several times faster; the file can be a little larger at the same quality. If it doesn't work, the processor is used as before.",
        ))
        .changed();
    if changed {
        set_enabled(on);
    }
    if on {
        if let Some(ff) = ffmpeg {
            detect_in_background(ff.to_path_buf());
        }
        let (txt, col) = match found() {
            Some(Some(g)) => (crate::tf!("✔ Notar {}", "✔ Using {}", g.label()), Color32::from_rgb(0x5C, 0xC9, 0x7B)),
            Some(None) => (
                t("✖ Ekkert skjákort sem ffmpeg getur notað fannst: örgjörvinn er notaður.", "✖ No graphics card that ffmpeg can use was found: the processor is used.").to_string(),
                Color32::from_rgb(0xFF, 0x7A, 0x73),
            ),
            None => (t("Leita að skjákorti…", "Looking for a graphics card…").to_string(), Color32::GRAY),
        };
        ui.label(RichText::new(txt).small().color(col));
        if probing() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_name_the_right_encoder() {
        let a = video_args(Gpu::Nvidia, false, Some(21));
        assert_eq!(&a[0..2], &["-c:v".to_string(), "h264_nvenc".to_string()]);
        assert!(a.windows(2).any(|w| w[0] == "-cq" && w[1] == "25"));
        let q = video_args(Gpu::Intel, true, None);
        assert!(q.contains(&"hevc_qsv".to_string()) && q.contains(&"nv12".to_string()) && q.contains(&"hvc1".to_string()));
        let m = video_args(Gpu::Apple, false, Some(17));
        assert!(m.windows(2).any(|w| w[0] == "-q:v" && w[1] == "71"));
    }
}
