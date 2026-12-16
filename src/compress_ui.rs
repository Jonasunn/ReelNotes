//! Þjöppun í viðmótinu: röð verka („Þjappa strax“ á hverju myndbandi) og
//! glugginn „Þjappa myndbandi“ með forstillingum eins og í HandBrake.

use crate::app::*;
use crate::compress::{self, Audio, Container, Encoder, Outcome, Rate, Settings as CSettings, Target};
use crate::egui;
use crate::i18n::t;
use crate::media::MediaInfo;
use crate::tf;
use egui::{Color32, RichText, Vec2};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Instant;

/// Verk sem bíður í röð.
pub struct Queued {
    pub path: PathBuf,
    pub preset_name: String,
    pub settings: CSettings,
    /// None = ný skrá með sjálfgefnu nafni (_thjappad).
    pub target: Option<Target>,
}

/// Verk í gangi.
pub struct Running {
    pub job: compress::Job,
    pub preset_name: String,
    /// Opna myndbandið var lokað á meðan (yfirskrifað) og opnað aftur á eftir.
    pub reopen: bool,
}

#[derive(Default)]
pub struct CompressState {
    pub queue: VecDeque<Queued>,
    pub running: Option<Running>,
    pub dialog: Option<Dialog>,
    /// Síðasta niðurstaða fyrir hvert myndband („Opna nýju skrána“).
    pub done: std::collections::HashMap<PathBuf, Outcome>,
}

impl CompressState {
    pub fn is_running(&self, p: &Path) -> bool {
        self.running.as_ref().map(|r| r.job.source == p).unwrap_or(false)
    }
    pub fn is_queued(&self, p: &Path) -> bool {
        self.queue.iter().any(|q| q.path == p)
    }
    pub fn fraction(&self, p: &Path) -> Option<f32> {
        self.running
            .as_ref()
            .filter(|r| r.job.source == p)
            .map(|r| r.job.progress.lock().map(|g| g.fraction).unwrap_or(0.0))
    }
}

pub struct Dialog {
    pub path: PathBuf,
    info: Option<Result<MediaInfo, String>>,
    info_rx: Option<Receiver<Result<MediaInfo, String>>>,
    pub preset_name: String,
    pub settings: CSettings,
    pub overwrite: bool,
    pub out_name: String,
    pub out_dir: PathBuf,
    estimate: Option<Result<u64, String>>,
    est_rx: Option<Receiver<(CSettings, Result<u64, String>)>>,
    est_cancel: Option<Arc<AtomicBool>>,
    est_for: Option<CSettings>,
    changed_at: Instant,
    error: Option<String>,
}

fn preset_settings(name: &str) -> (String, CSettings) {
    let p = compress::find_preset(name).or_else(|| compress::find_preset(compress::PULS)).expect("Púls");
    (p.name.to_string(), p.settings)
}

fn default_name(path: &Path, st: &CSettings) -> String {
    compress::default_output(path, st)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

impl RynirApp {
    /// „Þjappa strax“ með forstillingunni úr stillingum (sjálfgefið Púls).
    pub fn compress_now(&mut self, path: &Path) {
        if self.compress.is_running(path) {
            if let Some(r) = &self.compress.running {
                r.job.cancel.store(true, Ordering::Relaxed);
            }
            return;
        }
        if self.compress.is_queued(path) {
            self.compress.queue.retain(|q| q.path != path);
            return;
        }
        let (name, st) = preset_settings(&self.settings.compress_preset);
        let target = if self.settings.compress_overwrite { Some(Target::Overwrite) } else { None };
        if let Some(Target::Overwrite) = &target {
            if let Err(e) = compress::can_overwrite(path, &st) {
                self.toast(e, true, None);
                return;
            }
        }
        self.compress.queue.push_back(Queued { path: path.to_path_buf(), preset_name: name, settings: st, target });
    }

    /// „Þjappa fyrir Púls Media“ (úr hægrismellsvalmynd Explorer): Púls-forstillingin, sama
    /// hvaða forstilling er valin fyrir „Þjappa strax“. Yfirskrifar bara ef það er stillt svo.
    pub fn compress_for_puls(&mut self, path: &Path) {
        if self.compress.is_running(path) || self.compress.is_queued(path) {
            return;
        }
        let (name, st) = preset_settings(compress::PULS);
        let target = if self.settings.compress_overwrite { Some(Target::Overwrite) } else { None };
        if let Some(Target::Overwrite) = &target {
            if let Err(e) = compress::can_overwrite(path, &st) {
                self.toast(e, true, None);
                return;
            }
        }
        self.compress.queue.push_back(Queued { path: path.to_path_buf(), preset_name: name, settings: st, target });
    }

    pub fn open_compress_dialog(&mut self, path: &Path, ctx: &egui::Context) {
        let (name, st) = preset_settings(&self.settings.compress_preset);
        let (tx, rx) = channel();
        if let Some(tools) = self.tools.clone() {
            let p = path.to_path_buf();
            let c = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::media::probe(&tools, &p));
                c.request_repaint();
            });
        }
        self.compress.dialog = Some(Dialog {
            path: path.to_path_buf(),
            info: None,
            info_rx: Some(rx),
            out_name: default_name(path, &st),
            out_dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
            preset_name: name,
            settings: st,
            overwrite: self.settings.compress_overwrite,
            estimate: None,
            est_rx: None,
            est_cancel: None,
            est_for: None,
            changed_at: Instant::now(),
            error: None,
        });
    }

    /// Keyrir röðina: tekur við niðurstöðum og byrjar næsta verk.
    pub fn pump_compress(&mut self, ctx: &egui::Context) {
        let finished = self.compress.running.as_ref().and_then(|r| r.job.rx.try_recv().ok());
        if let Some(result) = finished {
            let r = self.compress.running.take().unwrap();
            match result {
                Ok(o) => {
                    self.toast(o.message(), false, Some((o.output.clone(), None)));
                    self.compress.done.insert(o.source.clone(), o);
                }
                Err(e) => self.toast(e, true, None),
            }
            if r.reopen {
                let p = r.job.source.clone();
                self.open_media(&p);
            }
            self.list_rx = None;
            self.start_list(ctx);
            self.lib_rx = None;
            self.start_scan(ctx);
        }
        if self.compress.running.is_none() {
            if let Some(q) = self.compress.queue.pop_front() {
                if let Some(tools) = self.tools.clone() {
                    let target = q.target.unwrap_or_else(|| Target::NewFile(compress::default_output(&q.path, &q.settings)));
                    // Opið myndband sem á að yfirskrifa er lokað á meðan (Windows læsir skrám í notkun).
                    let mut reopen = false;
                    if matches!(target, Target::Overwrite)
                        && self.player.as_ref().map(|p| p.info.path == q.path).unwrap_or(false)
                    {
                        self.stop_audio();
                        self.player = None;
                        reopen = true;
                    }
                    let job = compress::start(tools, q.path.clone(), q.settings, target);
                    self.compress.running = Some(Running { job, preset_name: q.preset_name, reopen });
                } else {
                    self.toast(t("ffmpeg fannst ekki", "ffmpeg not found").into(), true, None);
                }
            }
        }
        if self.compress.running.is_some() || !self.compress.queue.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    /// Stutt lýsing fyrir „Þjappa strax“-hnappinn.
    pub fn quick_compress_tip(&self, path: &Path) -> String {
        if self.compress.is_running(path) {
            let txt = self
                .compress
                .running
                .as_ref()
                .and_then(|r| r.job.progress.lock().ok().map(|p| p.text.clone()))
                .unwrap_or_default();
            return format!("{}\n{txt}", t("Þjappar… smelltu til að hætta við", "Compressing… click to cancel"));
        }
        if self.compress.is_queued(path) {
            return t("Bíður í röð – smelltu til að taka úr röð", "Queued – click to remove from the queue").into();
        }
        let (name, _) = preset_settings(&self.settings.compress_preset);
        let short = if name == compress::PULS { "Púls".to_string() } else { name };
        let dest = if self.settings.compress_overwrite {
            t("yfirskrifar skrána", "overwrites the file")
        } else {
            t("ný skrá (_thjappad)", "new file (_thjappad)")
        };
        tf!("Þjappa strax: {short} · {dest}", "Compress now: {short} · {dest}")
    }
}

/// Glugginn „Þjappa myndbandi“.
pub fn ui_dialog(app: &mut RynirApp, ctx: &egui::Context) {
    // Glugginn er tekinn úr ástandinu á meðan hann er teiknaður og settur aftur á eftir.
    let Some(mut dlg) = app.compress.dialog.take() else { return };
    let d = &mut dlg;
    if let Some(rx) = &d.info_rx {
        if let Ok(r) = rx.try_recv() {
            d.info = Some(r);
            d.info_rx = None;
            d.changed_at = Instant::now() - std::time::Duration::from_secs(5);
        }
    }
    if let Some(rx) = &d.est_rx {
        if let Ok((for_st, r)) = rx.try_recv() {
            if Some(&for_st) == d.est_for.as_ref() {
                d.estimate = Some(r);
            }
            d.est_rx = None;
        }
    }
    // Áætla stærð þegar stillingarnar hafa staðið óbreyttar í smástund.
    let info_ok = matches!(d.info, Some(Ok(_)));
    if info_ok && d.est_for.as_ref() != Some(&d.settings) && d.changed_at.elapsed().as_secs_f32() > 0.8 && compress::validate(&d.settings).is_none() {
        if let (Some(tools), Some(Ok(info))) = (app.tools.clone(), d.info.clone()) {
            if let Some(c) = &d.est_cancel {
                c.store(true, Ordering::Relaxed);
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let (tx, rx) = channel();
            let st = d.settings.clone();
            let c2 = cancel.clone();
            let cx = ctx.clone();
            std::thread::spawn(move || {
                let r = compress::estimate(&tools, &info, &st, &c2);
                let _ = tx.send((st, r));
                cx.request_repaint();
            });
            d.est_for = Some(d.settings.clone());
            d.estimate = None;
            d.est_rx = Some(rx);
            d.est_cancel = Some(cancel);
        }
    }
    if d.est_rx.is_some() || d.info_rx.is_some() || d.est_for.as_ref() != Some(&d.settings) {
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
    }

    let mut open = true;
    let mut start = false;
    let mut close = false;
    let mut cancel_job = false;
    let mut open_new: Option<PathBuf> = None;
    let running_here = app.compress.is_running(&d.path);
    let queued_here = app.compress.is_queued(&d.path);
    let progress = app
        .compress
        .running
        .as_ref()
        .filter(|r| r.job.source == d.path)
        .and_then(|r| r.job.progress.lock().ok().map(|p| p.clone()));
    let done = app.compress.done.get(&d.path).cloned();
    let before = std::fs::metadata(&d.path).map(|m| m.len()).unwrap_or(0);

    egui::Window::new(t("Þjappa myndbandi", "Compress video"))
        .id(egui::Id::new("compress_window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(480.0)
        .show(ctx, |ui| {
            let name = d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            ui.label(RichText::new(&name).strong().size(15.0));
            match &d.info {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(t("Les myndbandið…", "Reading the video…")).color(TEXT_DIM));
                    });
                }
                Some(Err(e)) => {
                    ui.label(RichText::new(e).color(OPEN_RED));
                }
                Some(Ok(info)) => {
                    ui.label(
                        RichText::new(tf!(
                            "núna {} · {}×{} · {:.2} r/s · {} sek.",
                            "now {} · {}×{} · {:.2} fps · {} s",
                            compress::fmt_bytes(before),
                            info.width,
                            info.height,
                            info.fps,
                            compress::fmt_duration(info.duration)
                        ))
                        .small()
                        .color(TEXT_DIM),
                    );
                }
            }
            if before > compress::PULS_MAX_BYTES {
                ui.label(
                    RichText::new(tf!(
                        "{} – of stór fyrir Púls (hámark {})",
                        "{} – too big for Púls (max {})",
                        compress::fmt_bytes(before),
                        compress::fmt_bytes(compress::PULS_MAX_BYTES)
                    ))
                    .small()
                    .color(READY_ORANGE),
                );
            }
            ui.add_space(6.0);

            // Forstilling
            let preset_default = compress::find_preset(&d.preset_name).map(|p| p.settings);
            let edited = preset_default.as_ref() != Some(&d.settings);
            let shown = if edited { format!("{}  {}", d.preset_name, t("(breytt)", "(edited)")) } else { d.preset_name.clone() };
            ui.horizontal(|ui| {
                ui.label(t("Forstilling", "Preset"));
                egui::ComboBox::from_id_salt("cmp_preset").width(320.0).selected_text(shown).show_ui(ui, |ui| {
                    ui.set_min_width(320.0);
                    for g in compress::groups() {
                        ui.label(RichText::new(g).small().strong().color(ACCENT));
                        for p in compress::presets().into_iter().filter(|p| p.group == g) {
                            if ui.selectable_label(p.name == d.preset_name && !edited, p.name).clicked() {
                                d.preset_name = p.name.to_string();
                                d.settings = p.settings.clone();
                                d.changed_at = Instant::now();
                                if !d.overwrite {
                                    d.out_name = default_name(&d.path, &d.settings);
                                }
                            }
                        }
                        ui.separator();
                    }
                });
            });
            ui.label(RichText::new(compress::summary(&d.settings)).small().color(TEXT_DIM));

            // Sérstillingar
            let before_st = d.settings.clone();
            egui::CollapsingHeader::new(t("Sérstillingar", "Custom settings")).id_salt("cmp_custom").show(ui, |ui| {
                let st = &mut d.settings;
                egui::Grid::new("cmp_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(t("Kóðari", "Encoder"));
                    egui::ComboBox::from_id_salt("cmp_enc").width(240.0).selected_text(st.encoder.label()).show_ui(ui, |ui| {
                        for e in Encoder::ALL {
                            if ui.selectable_value(&mut st.encoder, e, e.label()).clicked() {
                                let sp = e.speeds();
                                if !sp.is_empty() && !sp.contains(&st.speed.as_str()) {
                                    st.speed = if e == Encoder::Av1 { "6".into() } else { "medium".into() };
                                }
                                if e.is_dnx() && st.container == Container::Mp4 {
                                    st.container = Container::Mov;
                                }
                            }
                        }
                    });
                    ui.end_row();
                    if !st.encoder.speeds().is_empty() {
                        ui.label(t("Hraði", "Speed"));
                        egui::ComboBox::from_id_salt("cmp_speed").width(240.0).selected_text(st.speed.clone()).show_ui(ui, |ui| {
                            for sp in st.encoder.speeds() {
                                ui.selectable_value(&mut st.speed, sp.to_string(), *sp);
                            }
                        });
                        ui.end_row();
                        ui.label(t("Gæði", "Quality"));
                        ui.vertical(|ui| {
                            let mut kind = match st.rate {
                                Rate::Quality(_) => 0,
                                Rate::Bitrate(_) => 1,
                                Rate::MaxSize(_) => 2,
                            };
                            let old = kind;
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut kind, 0, t("Föst gæði (RF)", "Constant quality (RF)"));
                                ui.radio_value(&mut kind, 1, t("Meðalbitahraði", "Average bitrate"));
                                ui.radio_value(&mut kind, 2, t("Hámarksstærð", "Max size"));
                            });
                            if kind != old {
                                st.rate = match kind {
                                    0 => Rate::Quality(if st.encoder == Encoder::Av1 { 30.0 } else { 22.0 }),
                                    1 => Rate::Bitrate(5000),
                                    _ => Rate::MaxSize(compress::PULS_MAX_BYTES),
                                };
                            }
                            match &mut st.rate {
                                Rate::Quality(rf) => {
                                    let max = if st.encoder == Encoder::Av1 { 63.0 } else { 51.0 };
                                    ui.add(egui::Slider::new(rf, 0.0..=max).step_by(1.0).text("RF"));
                                    ui.label(
                                        RichText::new(t(
                                            "Lægri tala = meiri gæði og stærri skrá. 18–22 er gott fyrir rýni.",
                                            "Lower number = better quality and a bigger file. 18–22 is good for review.",
                                        ))
                                        .small()
                                        .color(TEXT_DIM),
                                    );
                                }
                                Rate::Bitrate(k) => {
                                    ui.add(egui::DragValue::new(k).range(100..=200_000).speed(50).suffix(" kb/s"));
                                }
                                Rate::MaxSize(b) => {
                                    let mut mb = *b as f64 / 1_000_000.0;
                                    if ui.add(egui::DragValue::new(&mut mb).range(0.1..=10_000.0).speed(0.1).max_decimals(2).suffix(" MB")).changed() {
                                        *b = (mb * 1_000_000.0) as u64;
                                    }
                                    ui.label(
                                        RichText::new(t(
                                            "Bitahraðinn er reiknaður út frá lengdinni og þjappað aftur ef skráin fer yfir, svo hún endar undir mörkunum en sem næst þeim.",
                                            "The bitrate is worked out from the length and the video is compressed again if the file goes over, so it ends up under the limit but as close to it as possible.",
                                        ))
                                        .small()
                                        .color(TEXT_DIM),
                                    );
                                }
                            }
                        });
                        ui.end_row();
                    }
                    ui.label(t("Stærð", "Size"));
                    let size_label = |h: Option<u32>| match h {
                        None => t("Óbreytt stærð", "Original size").to_string(),
                        Some(h) => tf!("Mest {h}p ({}×{h})", "At most {h}p ({}×{h})", compress::width_for(h)),
                    };
                    egui::ComboBox::from_id_salt("cmp_size").width(240.0).selected_text(size_label(st.max_height)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut st.max_height, None, size_label(None));
                        for h in compress::HEIGHTS {
                            ui.selectable_value(&mut st.max_height, Some(h), size_label(Some(h)));
                        }
                    });
                    ui.end_row();
                    ui.label(t("Rammatíðni", "Frame rate"));
                    let fps_label = |f: Option<u32>| match f {
                        None => t("Sama og upprunalega", "Same as original").to_string(),
                        Some(f) => tf!("Mest {f} r/s", "At most {f} fps"),
                    };
                    egui::ComboBox::from_id_salt("cmp_fps").width(240.0).selected_text(fps_label(st.max_fps)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut st.max_fps, None, fps_label(None));
                        for f in compress::FPS_CAPS {
                            ui.selectable_value(&mut st.max_fps, Some(f), fps_label(Some(f)));
                        }
                    });
                    ui.end_row();
                    ui.label(t("Hljóð", "Audio"));
                    ui.vertical(|ui| {
                        egui::ComboBox::from_id_salt("cmp_audio").width(240.0).selected_text(st.audio.label()).show_ui(ui, |ui| {
                            for a in [Audio::Keep, Audio::Aac(96), Audio::Aac(128), Audio::Aac(160), Audio::Aac(256), Audio::Aac(320), Audio::Pcm, Audio::None] {
                                ui.selectable_value(&mut st.audio, a, a.label());
                            }
                        });
                        if matches!(st.audio, Audio::Aac(_)) {
                            ui.checkbox(&mut st.keep_surround, t("Halda víðóma (5.1) rásum", "Keep surround (5.1) channels"));
                        }
                    });
                    ui.end_row();
                    ui.label(t("Skráarsnið", "Format"));
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            for c in Container::ALL {
                                ui.selectable_value(&mut st.container, c, c.ext());
                            }
                        });
                        if st.container != Container::Mkv {
                            ui.checkbox(
                                &mut st.web_optimize,
                                t("Vefbestilla (byrjar strax að spila af netþjóni)", "Web optimise (starts playing straight away from a server)"),
                            );
                        }
                    });
                    ui.end_row();
                });
            });
            if d.settings != before_st {
                d.changed_at = Instant::now();
                if d.settings.container != before_st.container && !d.overwrite {
                    d.out_name = default_name(&d.path, &d.settings);
                }
            }
            if let (Some(Ok(info)), Some(f)) = (&d.info, d.settings.max_fps) {
                if info.fps > f as f64 + 0.01 {
                    ui.label(
                        RichText::new(tf!(
                            "Rammatíðni lækkar úr {:.2} í {f} r/s, svo athugasemdir á ákveðnum römmum gætu færst til. Veldu „Sama og upprunalega“ í sérstillingum til að halda þeim á réttum stað.",
                            "The frame rate drops from {:.2} to {f} fps, so notes on particular frames may shift. Choose “Same as original” in custom settings to keep them in place.",
                            info.fps
                        ))
                        .small()
                        .color(READY_ORANGE),
                    );
                }
            }
            if let Some(e) = compress::validate(&d.settings) {
                ui.label(RichText::new(e).color(OPEN_RED));
            }

            ui.separator();
            // Áfangastaður
            ui.checkbox(&mut d.overwrite, t("Yfirskrifa núverandi skrá", "Overwrite the current file"));
            if d.overwrite {
                ui.label(
                    RichText::new(t(
                        "Upprunalegu skránni er skipt út fyrir þjöppuðu útgáfuna þegar þjöppun er lokið. Það er ekki hægt að afturkalla. Athugasemdir og teikningar haldast.",
                        "The original file is replaced by the compressed version when compression is done. This can't be undone. Notes and drawings are kept.",
                    ))
                    .small()
                    .color(READY_ORANGE),
                );
                if let Err(e) = compress::can_overwrite(&d.path, &d.settings) {
                    ui.label(RichText::new(e).small().color(OPEN_RED));
                }
            } else {
                ui.horizontal(|ui| {
                    ui.label(t("Nafn", "Name"));
                    ui.add(egui::TextEdit::singleline(&mut d.out_name).desired_width(300.0));
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(tf!("Í möppunni {}", "In the folder {}", d.out_dir.display()))
                            .small()
                            .color(TEXT_DIM),
                    );
                    if ui.small_button(t("Velja staðsetningu…", "Choose location…")).clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .set_title(t("Vista þjappað myndband", "Save compressed video"))
                            .set_directory(&d.out_dir)
                            .set_file_name(&d.out_name)
                            .add_filter(d.settings.container.ext(), &[d.settings.container.ext()])
                            .save_file()
                        {
                            if let Some(dir) = p.parent() {
                                d.out_dir = dir.to_path_buf();
                            }
                            d.out_name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        }
                    }
                });
            }

            // Áætluð stærð
            ui.add_space(4.0);
            let est_resp = ui.horizontal(|ui| {
                ui.label(t("Áætluð stærð:", "Estimated size:"));
                match (&d.estimate, d.est_rx.is_some()) {
                    (_, true) | (None, false) if info_ok => {
                        ui.spinner();
                        ui.label(RichText::new(t("Áætla… (þjappa sýnishornum)", "Estimating… (compressing samples)")).color(TEXT_DIM));
                    }
                    (Some(Ok(b)), _) => {
                        let pct = if before > 0 { (*b as f64 / before as f64 - 1.0) * 100.0 } else { 0.0 };
                        let change = if pct > 0.0 {
                            tf!("um {:.0}% stærri", "about {:.0}% larger", pct)
                        } else {
                            tf!("um {:.0}% minni", "about {:.0}% smaller", -pct)
                        };
                        let txt = match d.settings.rate {
                            Rate::MaxSize(limit) => tf!("undir {}", "under {}", compress::fmt_bytes(limit)),
                            _ => format!("~{}", compress::fmt_bytes(*b)),
                        };
                        ui.label(RichText::new(txt).strong());
                        ui.label(
                            RichText::new(tf!("(núna {} · {change})", "(now {} · {change})", compress::fmt_bytes(before)))
                                .color(TEXT_DIM),
                        );
                    }
                    (Some(Err(e)), _) => {
                        ui.label(RichText::new(e).small().color(OPEN_RED));
                    }
                    _ => {}
                }
            });
            est_resp.response.on_hover_text(t(
                "Reiknað með því að þjappa þremur stuttum bútum með sömu stillingum og framreikna. Raunstærð getur vikið frá, sérstaklega ef myndbandið er mjög misjafnt.",
                "Worked out by compressing three short clips with the same settings and extrapolating. The real size can differ, especially if the video varies a lot.",
            ));

            if let Some(e) = &d.error {
                ui.label(RichText::new(e).color(OPEN_RED));
            }
            ui.add_space(6.0);
            if running_here {
                if let Some(p) = &progress {
                    ui.add(egui::ProgressBar::new(p.fraction).desired_height(10.0).fill(ACCENT));
                    ui.label(RichText::new(&p.text).small().color(TEXT_DIM));
                }
                if ui.button(t("Hætta við", "Cancel")).clicked() {
                    cancel_job = true;
                }
            } else if queued_here {
                ui.label(RichText::new(t("Bíður í röð…", "Queued…")).color(TEXT_DIM));
            } else {
                ui.horizontal(|ui| {
                    let ok = info_ok
                        && compress::validate(&d.settings).is_none()
                        && (!d.overwrite || compress::can_overwrite(&d.path, &d.settings).is_ok());
                    let b = egui::Button::new(
                        RichText::new(t("Byrja að þjappa myndbandinu", "Start compressing the video")).color(Color32::WHITE),
                    )
                    .fill(HIGHLIGHT)
                    .min_size(Vec2::new(0.0, 30.0));
                    if ui.add_enabled(ok, b).clicked() {
                        start = true;
                    }
                    if ui.button(t("Hætta við", "Cancel")).clicked() {
                        close = true;
                    }
                    if let Some(o) = &done {
                        if !o.unchanged && o.output.exists() && ui.button(t("Opna nýju skrána", "Open the new file")).clicked() {
                            open_new = Some(o.output.clone());
                        }
                    }
                });
                if let Some(o) = &done {
                    ui.label(RichText::new(o.message()).small().color(DONE));
                }
            }
        });

    if start {
        d.error = None;
        let target = if d.overwrite {
            Target::Overwrite
        } else {
            let name = d.out_name.trim().to_string();
            if name.is_empty() {
                d.error = Some(t("Gefðu nýju skránni nafn.", "Give the new file a name.").into());
                app.compress.dialog = Some(dlg);
                return;
            }
            let mut out = d.out_dir.join(&name);
            if out.extension().is_none() {
                out.set_extension(d.settings.container.ext());
            }
            if out == d.path {
                d.error = Some(
                    t(
                        "Nýja skráin má ekki heita það sama og upprunalega. Hakaðu frekar við „Yfirskrifa“.",
                        "The new file can't have the same name as the original. Tick “Overwrite” instead.",
                    )
                    .into(),
                );
                app.compress.dialog = Some(dlg);
                return;
            }
            if out.exists() {
                d.error = Some(tf!("{name} er þegar til í möppunni. Veldu annað nafn.", "{name} already exists in the folder. Choose another name."));
                app.compress.dialog = Some(dlg);
                return;
            }
            Target::NewFile(out)
        };
        let edited = compress::find_preset(&d.preset_name).map(|p| p.settings) != Some(d.settings.clone());
        if !edited {
            app.settings.compress_preset = d.preset_name.clone();
        }
        app.settings.compress_overwrite = d.overwrite;
        let q = Queued { path: d.path.clone(), preset_name: d.preset_name.clone(), settings: d.settings.clone(), target: Some(target) };
        app.compress.done.remove(&q.path);
        app.compress.queue.push_back(q);
    }
    if cancel_job {
        if let Some(r) = &app.compress.running {
            r.job.cancel.store(true, Ordering::Relaxed);
        }
    }
    if let Some(p) = open_new {
        app.open_media(&p);
    }
    if close || !open {
        if let Some(c) = &dlg.est_cancel {
            c.store(true, Ordering::Relaxed);
        }
    } else if app.compress.dialog.is_none() {
        app.compress.dialog = Some(dlg);
    }
}

/// Appelsínugulur viðvörunarlitur.
pub const READY_ORANGE: Color32 = Color32::from_rgb(0xF5, 0xA6, 0x23);

/// `--compress <forstilling> --open <myndband> (--out <skrá> | --overwrite)` án glugga.
pub fn headless(preset: &str, video: &Path, out: Option<PathBuf>, overwrite: bool) -> Result<String, String> {
    let s = crate::settings::Settings::load();
    // Prófun: RYNIR_TEST_FFMPEG_DIR=<mappa> notar ffmpeg úr þessari möppu.
    let ff_dir = std::env::var("RYNIR_TEST_FFMPEG_DIR").ok().filter(|d| !d.is_empty()).unwrap_or(s.ffmpeg_dir.clone());
    let tools = crate::media::Tools::find(&ff_dir).ok_or("ffmpeg fannst ekki")?;
    let p = compress::find_preset(preset).ok_or_else(|| tf!("Óþekkt forstilling: {preset}", "Unknown preset: {preset}"))?;
    let target = match (out, overwrite) {
        (_, true) => Target::Overwrite,
        (Some(o), false) => Target::NewFile(o),
        (None, false) => Target::NewFile(compress::default_output(video, &p.settings)),
    };
    let job = compress::start(tools, video.to_path_buf(), p.settings, target);
    let mut last = String::new();
    loop {
        if let Ok(r) = job.rx.recv_timeout(std::time::Duration::from_millis(500)) {
            return r.map(|o| o.message());
        }
        let txt = job.progress.lock().map(|p| p.text.clone()).unwrap_or_default();
        if txt != last {
            eprintln!("{txt}");
            last = txt;
        }
    }
}
