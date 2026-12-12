//! Lítill forskoðunargluggi: tvísmellt á myndband í safninu (í klippiflipanum) spilar það hér,
//! með hljóði, svo hægt sé að skoða það áður en það fer á tímalínuna.

use crate::audio::AudioOut;
use crate::i18n::t;
use crate::media::{probe, Decoder, MediaInfo, Tools};
use eframe::egui;
use std::path::PathBuf;
use std::time::Instant;

pub struct Preview {
    pub path: PathBuf,
    info: MediaInfo,
    decoder: Decoder,
    texture: Option<egui::TextureHandle>,
    shown: i64,
    frame: i64,
    playing: bool,
    clock_start: Instant,
    clock_frame: i64,
    audio: Option<AudioOut>,
    audio_tried: bool,
    /// Myndin sem var síðast sýnd (svo glugginn blikki ekki á meðan næsti rammi er lesinn).
    first_frame_done: bool,
}

pub enum PreviewAction {
    None,
    Close,
    AddToTimeline(PathBuf),
}

impl Preview {
    pub fn open(tools: &Tools, path: PathBuf) -> Result<Preview, String> {
        let info = probe(tools, &path)?;
        let decoder = Decoder::new(tools.clone(), info.clone());
        let still = info.frames <= 1;
        Ok(Preview {
            path,
            info,
            decoder,
            texture: None,
            shown: -1,
            frame: 0,
            playing: !still,
            clock_start: Instant::now(),
            clock_frame: 0,
            audio: None,
            audio_tried: false,
            first_frame_done: false,
        })
    }

    fn last(&self) -> i64 {
        (self.info.frames - 1).min(self.decoder.limit()).max(0)
    }

    fn start_audio(&mut self, tools: &Tools, volume: f32) {
        if !self.playing || !self.info.has_audio {
            return;
        }
        if self.audio.is_none() && !self.audio_tried {
            self.audio_tried = true;
            self.audio = AudioOut::new();
        }
        let secs = self.frame as f64 / self.info.fps;
        if let Some(a) = &mut self.audio {
            a.start(tools, &self.path, secs, volume);
        }
    }

    fn set_playing(&mut self, play: bool, tools: &Tools, volume: f32) {
        if play && self.frame >= self.last() {
            self.frame = 0;
        }
        self.playing = play;
        self.clock_start = Instant::now();
        self.clock_frame = self.frame;
        if play {
            self.start_audio(tools, volume);
        } else if let Some(a) = &mut self.audio {
            a.stop();
        }
    }

    pub fn stop(&mut self) {
        self.playing = false;
        if let Some(a) = &mut self.audio {
            a.stop();
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, tools: &Tools, volume: f32) -> PreviewAction {
        // fyrsta skipti: hljóðið byrjar með myndinni
        if !self.first_frame_done && self.playing {
            self.first_frame_done = true;
            self.start_audio(tools, volume);
        }
        // spilun: rammi eftir klukkunni
        if self.playing {
            let f = self.clock_frame + (self.clock_start.elapsed().as_secs_f64() * self.info.fps) as i64;
            if f >= self.last() {
                self.frame = self.last();
                self.stop();
            } else {
                self.frame = f;
            }
            ctx.request_repaint();
        }
        self.decoder.request(self.frame, self.playing, true);
        if self.shown != self.frame {
            if let Some(img) = self.decoder.get(self.frame) {
                let ci = egui::ColorImage::from_rgba_unmultiplied([img.w as usize, img.h as usize], &img.rgba);
                match &mut self.texture {
                    Some(t) => t.set(ci, egui::TextureOptions::LINEAR),
                    None => self.texture = Some(ctx.load_texture("lib_preview", ci, egui::TextureOptions::LINEAR)),
                }
                self.shown = self.frame;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(15));
            }
        }

        let mut open = true;
        let mut action = PreviewAction::None;
        let name = self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let aspect = self.info.width.max(1) as f32 / self.info.height.max(1) as f32;
        egui::Window::new(format!("▶ {name}"))
            .id(egui::Id::new("lib_preview_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(if aspect >= 1.0 { 480.0 } else { 300.0 })
            .default_pos(ctx.screen_rect().center() - egui::vec2(240.0, 200.0))
            .show(ctx, |ui| {
                let w = ui.available_width().max(160.0);
                let h = (w / aspect).min(ctx.screen_rect().height() * 0.6);
                let (area, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
                ui.painter().rect_filled(area, 4.0, egui::Color32::BLACK);
                // myndin fyllir hæðina og er fyrir miðju (lóðrétt myndbönd líka)
                let rect = egui::Rect::from_center_size(area.center(), egui::vec2(h * aspect, h));
                if let Some(tex) = &self.texture {
                    ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                } else if let Some(e) = self.decoder.error() {
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, e, egui::FontId::proportional(13.0), egui::Color32::LIGHT_RED);
                }
                let still = self.info.frames <= 1;
                // smellt á myndina = spila / stöðva
                if resp.clicked() && !still {
                    let p = !self.playing;
                    self.set_playing(p, tools, volume);
                }
                if !still {
                    ui.horizontal(|ui| {
                        let icon = if self.playing { "⏸" } else { "▶" };
                        if ui.button(icon).on_hover_text(t("Spila / stöðva", "Play / pause")).clicked() {
                            let p = !self.playing;
                            self.set_playing(p, tools, volume);
                        }
                        let fps = self.info.fps.max(1.0);
                        let fmt = |f: i64| {
                            let s = (f as f64 / fps) as i64;
                            format!("{}:{:02}", s / 60, s % 60)
                        };
                        ui.label(egui::RichText::new(format!("{} / {}", fmt(self.frame), fmt(self.last()))).monospace().size(11.0));
                        let mut f = self.frame as f64;
                        ui.spacing_mut().slider_width = (ui.available_width() - 8.0).max(60.0);
                        let r = ui.add(egui::Slider::new(&mut f, 0.0..=self.last().max(1) as f64).show_value(false));
                        if r.changed() {
                            self.frame = f.round() as i64;
                            self.clock_frame = self.frame;
                            self.clock_start = Instant::now();
                        }
                        if r.drag_stopped() && self.playing {
                            self.start_audio(tools, volume);
                        }
                    });
                }
                ui.horizontal(|ui| {
                    if ui.button(t("✂ Setja á tímalínuna", "✂ Add to timeline")).clicked() {
                        action = PreviewAction::AddToTimeline(self.path.clone());
                    }
                    ui.label(egui::RichText::new(t("…eða dragðu það úr safninu á tímalínuna", "…or drag it from the library onto the timeline")).size(11.0).weak());
                });
            });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        if !open {
            self.stop();
            return PreviewAction::Close;
        }
        action
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop();
    }
}
