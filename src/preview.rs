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
    /// Fylla allan skjáinn (ferningurinn neðst í hægra horni myndarinnar).
    full: bool,
    /// Hljóðstyrkur forskoðunarinnar (byrjar í styrk forritsins) og hvort þaggað er.
    vol: Option<f32>,
    muted: bool,
    /// Var forritið þegar á öllum skjánum áður (þá er því ekki breytt til baka).
    was_fullscreen: bool,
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
            full: false,
            vol: None,
            muted: false,
            was_fullscreen: false,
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
        let vol = *self.vol.get_or_insert(volume);
        let volume = if self.muted { 0.0 } else { vol };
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
        let mut toggle_full = false;
        let name = self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let aspect = self.info.width.max(1) as f32 / self.info.height.max(1) as f32;
        let screen = ctx.screen_rect();
        if self.full {
            // allur skjárinn: svartur flötur, myndin eins stór og kemst, stýringar neðst
            egui::Area::new(egui::Id::new("lib_preview_full"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    ui.set_min_size(screen.size());
                    ui.painter().rect_filled(screen, 0.0, egui::Color32::BLACK);
                    egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 10)).show(ui, |ui| {
                        ui.set_width(screen.width() - 32.0);
                        let max_h = screen.height() - 90.0;
                        self.contents(ui, tools, volume, aspect, max_h, &mut action, &mut toggle_full);
                    });
                });
        } else {
            egui::Window::new(format!("▶ {name}"))
                .id(egui::Id::new("lib_preview_window"))
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_width(if aspect >= 1.0 { 480.0 } else { 300.0 })
                .default_pos(screen.center() - egui::vec2(240.0, 200.0))
                .show(ctx, |ui| {
                    let max_h = screen.height() * 0.6;
                    self.contents(ui, tools, volume, aspect, max_h, &mut action, &mut toggle_full);
                });
        }
        // Esc: fyrst út úr öllum skjánum, svo lokast glugginn
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            if self.full {
                toggle_full = true;
            } else {
                open = false;
            }
        }
        if toggle_full {
            self.set_full(ctx, !self.full);
        }
        if !open || !matches!(action, PreviewAction::None) {
            self.set_full(ctx, false);
        }
        if !open {
            self.stop();
            return PreviewAction::Close;
        }
        action
    }

    /// Á allan skjáinn eða til baka í litla gluggann (forritið fer líka á allan skjáinn).
    fn set_full(&mut self, ctx: &egui::Context, on: bool) {
        if on == self.full {
            return;
        }
        if on {
            self.was_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        } else if !self.was_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.full = on;
    }

    /// Myndin og stýringarnar (í litla glugganum og á öllum skjánum).
    #[allow(clippy::too_many_arguments)]
    fn contents(&mut self, ui: &mut egui::Ui, tools: &Tools, volume: f32, aspect: f32, max_h: f32, action: &mut PreviewAction, toggle_full: &mut bool) {
        let w = ui.available_width().max(160.0);
        let h = (w / aspect).min(max_h);
        let (area, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
        ui.painter().rect_filled(area, 4.0, egui::Color32::BLACK);
        // myndin fyllir hæðina og er fyrir miðju (lóðrétt myndbönd líka)
        let rect = egui::Rect::from_center_size(area.center(), egui::vec2((h * aspect).min(w), (h * aspect).min(w) / aspect));
        if let Some(tex) = &self.texture {
            ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
        } else if let Some(e) = self.decoder.error() {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, e, egui::FontId::proportional(13.0), egui::Color32::LIGHT_RED);
        }
        // lítill ferningur neðst í hægra horni: allur skjárinn / til baka
        let b = egui::Rect::from_min_size(area.right_bottom() - egui::vec2(30.0, 30.0), egui::vec2(24.0, 24.0));
        let bresp = ui.interact(b, ui.id().with("preview_full"), egui::Sense::click());
        let hot = bresp.hovered();
        let p = ui.painter();
        p.rect_filled(b, 4.0, egui::Color32::from_black_alpha(if hot { 200 } else { 130 }));
        let col = if hot { egui::Color32::WHITE } else { egui::Color32::from_gray(210) };
        let st = egui::Stroke::new(1.5, col);
        let k = b.shrink(6.0);
        if self.full {
            // fjögur horn sem vísa inn = til baka
            for (c, dx, dy) in [(k.left_top(), 1.0, 1.0), (k.right_top(), -1.0, 1.0), (k.right_bottom(), -1.0, -1.0), (k.left_bottom(), 1.0, -1.0)] {
                let m = c + egui::vec2(dx * 4.0, dy * 4.0);
                p.line_segment([m, m - egui::vec2(dx * 4.0, 0.0)], st);
                p.line_segment([m, m - egui::vec2(0.0, dy * 4.0)], st);
            }
        } else {
            // fjögur horn sem vísa út = allur skjárinn
            for (c, dx, dy) in [(k.left_top(), 1.0, 1.0), (k.right_top(), -1.0, 1.0), (k.right_bottom(), -1.0, -1.0), (k.left_bottom(), 1.0, -1.0)] {
                p.line_segment([c, c + egui::vec2(dx * 4.0, 0.0)], st);
                p.line_segment([c, c + egui::vec2(0.0, dy * 4.0)], st);
            }
        }
        let tip = if self.full { t("Hætta í fullum skjá (Esc)", "Exit full screen (Esc)") } else { t("Fullur skjár", "Full screen") };
        if bresp.on_hover_text(tip).clicked() {
            *toggle_full = true;
        }
        let still = self.info.frames <= 1;
        // smellt á myndina = spila / stöðva; tvísmellt = allur skjárinn
        if resp.double_clicked() {
            *toggle_full = true;
        } else if resp.clicked() && !still {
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
            if self.info.has_audio {
                // hljóð: hátalari = þagga / kveikja, sleði = hækka / lækka
                let mut v = self.vol.unwrap_or(volume);
                let speaker = if self.muted || v <= 0.001 { "🔇" } else if v < 0.5 { "🔉" } else { "🔊" };
                if ui.button(speaker).on_hover_text(t("Þagga / kveikja á hljóði", "Mute / unmute")).clicked() {
                    self.muted = !self.muted;
                    let now = if self.muted { 0.0 } else { v };
                    if let Some(a) = &self.audio {
                        a.set_volume(now);
                    }
                }
                ui.spacing_mut().slider_width = 90.0;
                if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false)).on_hover_text(t("Hljóðstyrkur", "Volume")).changed() {
                    self.vol = Some(v);
                    self.muted = false;
                    if let Some(a) = &self.audio {
                        a.set_volume(v);
                    }
                }
                ui.separator();
            }
            if ui.button(t("✂ Setja á tímalínuna", "✂ Add to timeline")).clicked() {
                *action = PreviewAction::AddToTimeline(self.path.clone());
            }
            ui.label(egui::RichText::new(t("…eða dragðu það úr safninu á tímalínuna", "…or drag it from the library onto the timeline")).size(11.0).weak());
        });
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop();
    }
}
