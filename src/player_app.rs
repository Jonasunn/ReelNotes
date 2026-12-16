//! Sér myndbandaspilari: Explorer/Finder → Opna með → ReelNotes. Þetta er forskoðunarglugginn
//! (sá sem opnast við tvísmell í safninu) einn og sér, án safnsins og athugasemdanna.

use crate::media::Tools;
use crate::preview::Preview;
use eframe::egui;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub struct PlayerApp {
    preview: Option<Preview>,
    tools: Option<Tools>,
    error: Option<String>,
    volume: f32,
    styled: bool,
    /// --screenshot: vista mynd af glugganum eftir um 120 ramma og loka.
    screenshot: Option<PathBuf>,
    frames: u32,
    started: Instant,
    shot_sent: bool,
}

impl PlayerApp {
    pub fn new(path: PathBuf, screenshot: Option<PathBuf>) -> PlayerApp {
        let settings = crate::settings::Settings::load();
        crate::i18n::set(settings.language);
        let tools = Tools::find(&settings.ffmpeg_dir);
        let (preview, error) = match &tools {
            None => (None, Some(crate::i18n::t("ffmpeg fannst ekki, svo ekki er hægt að spila myndbandið.", "ffmpeg wasn't found, so the video can't be played.").to_string())),
            Some(t) => match Preview::open(t, path.clone()) {
                Ok(mut p) => {
                    p.standalone = true;
                    // ⏮ / ⏭ flakka á milli myndbandanna í sömu möppu
                    p.playlist = crate::preview::folder_playlist(&path);
                    p.load_tracks(t);
                    (Some(p), None)
                }
                Err(e) => (None, Some(e)),
            },
        };
        PlayerApp { preview, tools, error, volume: settings.volume, styled: false, screenshot, frames: 0, started: Instant::now(), shot_sent: false }
    }

    /// Gluggastærð sem passar myndinni (eins og forskoðunarglugginn).
    pub fn window_size(&self) -> [f32; 2] {
        let (w, h) = self.preview.as_ref().map(|p| p.size()).unwrap_or((16, 9));
        let aspect = w.max(1) as f32 / h.max(1) as f32;
        let win_w = if aspect >= 1.0 { 900.0 } else { 460.0 };
        [win_w, (win_w / aspect).min(820.0) + 90.0]
    }

    pub fn title(&self) -> String {
        let name = self.preview.as_ref().and_then(|p| p.path.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if name.is_empty() { "ReelNotes".into() } else { format!("{name} – ReelNotes") }
    }
}

impl eframe::App for PlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.styled {
            crate::ui::style(ctx);
            self.styled = true;
        }
        self.frames += 1;
        match (&mut self.preview, &self.tools) {
            (Some(p), Some(t)) => {
                if !p.show_standalone(ctx, t, self.volume) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            _ => {
                let msg = self.error.clone().unwrap_or_default();
                egui::CentralPanel::default().frame(egui::Frame::new().fill(crate::app::BG)).show(ctx, |ui| {
                    ui.centered_and_justified(|ui| {
                        ui.label(egui::RichText::new(msg).color(crate::app::OPEN_RED));
                    });
                });
            }
        }
        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            if self.frames >= 120 && self.started.elapsed() > Duration::from_secs(2) && !self.shot_sent {
                self.shot_sent = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            let shot = ctx.input(|i| i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            }));
            if let Some(img) = shot {
                let [w, h] = img.size;
                let mut buf = Vec::with_capacity(w * h * 4);
                for p in &img.pixels {
                    buf.extend_from_slice(&p.to_array());
                }
                if let Some(d) = path.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = image::save_buffer(&path, &buf, w as u32, h as u32, image::ExtendedColorType::Rgba8);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            if self.started.elapsed() > Duration::from_secs(60) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
}

/// Opnar spilarann fyrir `path` í eigin glugga.
pub fn run(path: PathBuf, screenshot: Option<PathBuf>) -> eframe::Result<()> {
    let shot_mode = screenshot.is_some();
    let app = PlayerApp::new(path, screenshot);
    let mut viewport = egui::ViewportBuilder::default().with_title(app.title()).with_inner_size(app.window_size()).with_min_inner_size([320.0, 240.0]).with_icon(crate::logo::icon_data());
    if shot_mode {
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let options = eframe::NativeOptions { viewport, vsync: !shot_mode, ..Default::default() };
    eframe::run_native("ReelNotes player", options, Box::new(move |_cc| Ok(Box::new(app))))
}
