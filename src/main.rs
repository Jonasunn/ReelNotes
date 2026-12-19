#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod browser;
mod clip;
mod compress;
mod compress_ui;
mod drives;
mod cutline;
#[allow(dead_code)]
mod edit;
mod edit_fx;
mod hw;
mod i18n;
mod lan;
mod logo;
mod player_app;
mod select_sync;
mod resume;
mod plugins;
#[cfg(target_os = "macos")]
mod mac_open;
mod export;
mod library;
mod media;
mod tracks;
mod metaclean;
mod panels;
mod preview;
mod ping;
mod review;
mod settings;
mod shell_menu;
mod trash;
mod ui;
mod updater;
mod webdl;
mod ziputil;

use std::path::PathBuf;

pub use eframe::egui;

pub struct Args {
    pub screenshot: Option<PathBuf>,
    pub open: Option<PathBuf>,
    pub frame: Option<i64>,
    pub folder: Option<String>,
    pub user: Option<String>,
    pub play: bool,
    pub export: Option<PathBuf>,
    /// `--lang en` eða `--lang is`: tungumál fyrir þessa keyrslu.
    pub lang: Option<i18n::Lang>,
    /// `--browse <mappa>`: opna þessa möppu í safninu (heimamappan helst óbreytt).
    pub browse: Option<PathBuf>,
    /// `--compress <forstilling>`: þjappa `--open` myndbandinu án glugga.
    pub compress: Option<String>,
    pub out: Option<PathBuf>,
    pub overwrite: bool,
    /// `--show-compress`: opna gluggann „Þjappa myndbandi“ fyrir `--open` myndbandið.
    pub show_compress: bool,
    /// `--show-plugins`: opna gluggann „Viðbætur“ (með því sem er í boði á sameiginlega svæðinu).
    pub show_plugins: bool,
    /// `--edit <myndband>` (má endurtaka): opnar klippiflipann með þessum klippum.
    pub edit: Vec<PathBuf>,
    /// `--render <út.mp4>` með `--edit`: setur klippurnar saman án glugga.
    pub render: Option<PathBuf>,
    /// `--project <verkefni.json>`: opnar klippiflipann með þessu verkefni (eða flytur það út með `--render`).
    pub project: Option<PathBuf>,
    /// `--at <sekúndur>`: spilunarlínan í klippiflipanum byrjar hér.
    pub at: Option<f64>,
    /// `--compress-puls <myndband>`: „Þjappa fyrir Púls Media“ úr hægrismellsvalmynd Explorer.
    pub compress_puls: Option<PathBuf>,
    /// `--clean-metadata <mynd>`: „Fjarlægja lýsigögn“ úr hægrismellsvalmynd Explorer (án glugga).
    pub clean_metadata: Option<PathBuf>,
    /// `--preview <skrá>`: aðeins spilarinn (Explorer/Finder → Opna með → ReelNotes).
    pub preview: Option<PathBuf>,
    /// `--plugin-tab <id>`: opnar flipa þessarar viðbótar við ræsingu.
    pub plugin_tab: Option<String>,
}

fn parse_args() -> Args {
    let mut args = Args {
        screenshot: None,
        open: None,
        frame: None,
        folder: None,
        user: None,
        play: false,
        export: None,
        lang: None,
        browse: None,
        compress: None,
        out: None,
        overwrite: false,
        show_compress: false,
        show_plugins: false,
        edit: Vec::new(),
        render: None,
        project: None,
        at: None,
        compress_puls: None,
        clean_metadata: None,
        preview: None,
        plugin_tab: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--screenshot" => args.screenshot = it.next().map(PathBuf::from),
            // `-o <skrá>` opnar skrá.
            "-o" | "--open" => args.open = it.next().map(PathBuf::from),
            "--frame" => args.frame = it.next().and_then(|s| s.parse().ok()),
            // Fyrir uppsetningu á vinnustað: flýtileið getur gefið möppu og nafn.
            "--folder" => args.folder = it.next(),
            "--play" => args.play = true,
            // Býr til breytingalista án glugga: --open <myndband> --export <skrá.html>
            "--export" => args.export = it.next().map(PathBuf::from),
            "--user" => args.user = it.next(),
            "--lang" => {
                args.lang = it.next().map(|l| if l.eq_ignore_ascii_case("en") { i18n::Lang::En } else { i18n::Lang::Is })
            }
            "--browse" => args.browse = it.next().map(PathBuf::from),
            "--compress" => args.compress = it.next(),
            "--out" => args.out = it.next().map(PathBuf::from),
            "--overwrite" => args.overwrite = true,
            "--show-compress" => args.show_compress = true,
            "--show-plugins" => args.show_plugins = true,
            "--edit" => {
                if let Some(p) = it.next() {
                    args.edit.push(PathBuf::from(p));
                }
            }
            "--render" => args.render = it.next().map(PathBuf::from),
            "--project" => args.project = it.next().map(PathBuf::from),
            "--at" => args.at = it.next().and_then(|s| s.parse().ok()),
            "--compress-puls" => args.compress_puls = it.next().map(PathBuf::from),
            "--clean-metadata" => args.clean_metadata = it.next().map(PathBuf::from),
            "--preview" => args.preview = it.next().map(PathBuf::from),
            "--plugin-tab" => args.plugin_tab = it.next(),
            // `--profile <mappa>`: stillingar og viðbætur úr þessari möppu (t.d. fyrir myndir á vefsíðu)
            "--profile" => {
                if let Some(d) = it.next() {
                    settings::set_profile(std::path::absolute(&d).unwrap_or_else(|_| PathBuf::from(&d)));
                }
            }
            other if !other.starts_with('-') => args.open = Some(PathBuf::from(other)),
            _ => {}
        }
    }
    args
}

/// Einföld skilaboð án glugga forritsins (t.d. ef ekki tókst að hreinsa mynd úr Explorer).
fn message_box(title: &str, text: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};
        let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
        let (t, m) = (w(title), w(text));
        unsafe {
            MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONWARNING);
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (title, text);
    }
}

fn headless_export(args: &Args, out: &std::path::Path) -> Result<(), String> {
    let video = args.open.as_ref().ok_or("--export þarf --open <myndband>")?;
    let s = settings::Settings::load();
    i18n::set(s.language);
    let tools = media::Tools::find(&s.ffmpeg_dir).ok_or("ffmpeg fannst ekki")?;
    let info = media::probe(&tools, video)?;
    let folder = args.folder.clone().unwrap_or(s.shared_folder.clone());
    let root = if folder.trim().is_empty() { None } else { Some(PathBuf::from(folder)) };
    let me = args.user.clone().unwrap_or(s.user_name.clone());
    let review = review::Review::open(video, root.as_deref(), &me);
    let notes = review
        .all_notes()
        .into_iter()
        .map(|n| {
            let (d, by) = review.note_status(&n.id);
            (n, d, by)
        })
        .collect();
    let info2 = info.clone();
    let mode = s.time_display;
    let job = export::ExportJob {
        tools,
        title: video.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default(),
        status: app::status_text(&review.state()),
        info,
        notes,
        strokes: review.all_strokes(),
        timecode: Box::new(move |f| app::fmt_frame(f, &info2, mode)),
    };
    export::write_html(job, out).map(|_| ())
}

/// Skráir villur sem fella forritið í `crash.log` við hlið stillinganna
/// (Windows: %APPDATA%\Rynir\crash.log), svo hægt sé að sjá hvað gerðist.
fn install_crash_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = settings::settings_path().with_file_name("crash.log");
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let bt = std::backtrace::Backtrace::force_capture();
        let line = format!(
            "---- {} · ReelNotes {} ({})\n{info}\n{bt}\n",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS
        );
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            use std::io::Write;
            let _ = f.write_all(line.as_bytes());
        }
        default(info);
    }));
}

fn main() -> eframe::Result<()> {
    install_crash_log();
    let mut args = parse_args();
    // prófanir (--screenshot) breyta ekki minni notandans um hvar var hætt að horfa
    if args.screenshot.is_some() {
        resume::disable();
    }
    // Explorer/Finder → Opna með → ReelNotes: bara spilarinn (forskoðunarglugginn) opnast.
    // Klippiverkefni (.rnedit / .meditz) opnast þó í ReelNotes sjálfu.
    if let Some(p) = args.preview.take() {
        let p = std::path::absolute(&p).unwrap_or(p);
        if app::is_edit_project(&p) {
            args.open = Some(p);
        } else {
            return player_app::run(p, args.screenshot.clone());
        }
    }
    // Hægrismellt á mynd í Explorer → „Fjarlægja lýsigögn“: hreint afrit í „Hreinsað“ og
    // Explorer sýnir það; enginn ReelNotes-gluggi opnast.
    if let Some(p) = args.clean_metadata.clone() {
        i18n::set(args.lang.unwrap_or(settings::Settings::load().language));
        let p = std::path::absolute(&p).unwrap_or(p);
        match metaclean::clean(&p) {
            Ok(out) => {
                println!("{}", out.display());
                if std::env::var_os("RYNIR_TEST_NO_REVEAL").is_none() {
                    media::reveal_in_system(&out);
                }
                return Ok(());
            }
            Err(e) => {
                eprintln!("{e}");
                if std::env::var_os("RYNIR_TEST_NO_REVEAL").is_none() {
                    message_box("ReelNotes", &e);
                }
                std::process::exit(1);
            }
        }
    }
    if let Some(preset) = args.compress.clone() {
        // sama stilling og í glugganum: skjákortið ef kveikt er á því (prófun: RYNIR_TEST_GPU=1)
        hw::set_enabled(settings::Settings::load().gpu || std::env::var_os("RYNIR_TEST_GPU").is_some());
        let Some(video) = args.open.clone() else {
            eprintln!("Notkun: --compress <forstilling> --open <myndband> (--out <skrá> | --overwrite)");
            std::process::exit(2);
        };
        match compress_ui::headless(&preset, &video, args.out.clone(), args.overwrite) {
            Ok(m) => {
                println!("{m}");
                return Ok(());
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    if let Some(out) = args.render.clone() {
        let s = settings::Settings::load();
        let r = media::Tools::find(&s.ffmpeg_dir)
            .ok_or_else(|| "ffmpeg fannst ekki".to_string())
            .and_then(|tl| {
                let project = match &args.project {
                    Some(p) => {
                        let s = std::fs::read_to_string(p).map_err(|e| e.to_string())?;
                        Some(edit::parse_project(&s).ok_or_else(|| "Ólæsilegt verkefni (--project)".to_string())?)
                    }
                    None => None,
                };
                edit::headless_render(&tl, &args.edit, project, &out)
            });
        match r {
            Ok(()) => {
                println!("{}", out.display());
                return Ok(());
            }
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }
    if let Some(out) = args.export.clone() {
        if let Err(e) = headless_export(&args, &out) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    // Hægrismellt á myndband í Explorer („Opna með ReelNotes“ / „Þjappa fyrir Púls Media“):
    // ef ReelNotes er þegar opið fær það skipunina og ekkert nýtt gluggi opnast.
    if args.screenshot.is_none() && args.frame.is_none() && !args.play && !args.show_compress {
        let fwd = match (&args.compress_puls, &args.open) {
            (Some(p), _) => Some(("puls", p.clone())),
            (None, Some(p)) => Some(("open", p.clone())),
            _ => None,
        };
        if let Some((cmd, p)) = fwd {
            let abs = std::path::absolute(&p).unwrap_or(p);
            // (prófun: RYNIR_LAN_PORT velur annað port, eins og í forritinu sjálfu)
            let port = std::env::var("RYNIR_LAN_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(lan::PORT);
            if lan::Lan::forward_to(port, cmd, &abs.to_string_lossy()) {
                return Ok(());
            }
        }
    }
    let screenshot_mode = args.screenshot.is_some();
    let mut viewport = egui::ViewportBuilder::default()
            .with_title(if args.lang.unwrap_or(settings::Settings::load().language) == i18n::Lang::En { "ReelNotes – video review" } else { "ReelNotes – myndbandarýni" })
            .with_inner_size([1440.0, 880.0])
            .with_min_inner_size([900.0, 560.0])
            .with_icon(logo::icon_data());
    if screenshot_mode {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        { viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom); }
    }
    let options = eframe::NativeOptions {
        viewport,
        // Á Mac bíður lóðrétt samstilling (vsync) endalaust ef glugginn er hulinn öðrum
        // gluggum, svo skjámyndaprófið slekkur á henni til að halda áfram að teikna.
        vsync: !screenshot_mode,
        #[cfg(target_os = "macos")]
        event_loop_builder: Some(Box::new(move |builder| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            if screenshot_mode { builder.with_activate_ignoring_other_apps(false); }
        })),
        ..Default::default()
    };
    // Mac: taka við skrám úr Finder („Opna með → ReelNotes“)
    #[cfg(target_os = "macos")]
    mac_open::install();
    eframe::run_native(
        "Rýnir",
        options,
        Box::new(move |cc| Ok(Box::new(app::RynirApp::new(cc, args)))),
    )
}
