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
    /// Síðast hreyfð mús á öllum skjánum (stýringar hverfa 5 s síðar).
    last_move: Instant,
    /// Opnað af myndbandinu í Rýna: þegar farið er úr öllum skjánum lokast þetta og Rýna
    /// heldur áfram á sama ramma.
    for_review: bool,
    /// Fara á allan skjáinn um leið og þetta er sýnt fyrst.
    want_full: bool,
    /// Hljóðrás (tungumál) og textalínur (frá Rýna).
    pub audio_track: Option<usize>,
    pub cues: std::sync::Arc<Vec<crate::tracks::Cue>>,
    /// Hljóðrásir og textar (lesið í bakgrunni) og valinn texti.
    pub tracks: Option<crate::tracks::Tracks>,
    pub sub: Option<usize>,
    tracks_rx: Option<std::sync::mpsc::Receiver<crate::tracks::Tracks>>,
    cues_rx: Option<std::sync::mpsc::Receiver<(usize, Result<Vec<crate::tracks::Cue>, String>)>>,
    sub_error: Option<String>,
    /// Síðasta val á tungumáli (sama og í Rýna; skilað aftur til forritsins).
    pub pref_audio_lang: Option<String>,
    pub pref_sub_lang: Option<String>,
    /// Sér spilari (opnaður úr Explorer/Finder → Opna með → ReelNotes): enginn
    /// „Setja á tímalínuna“-hnappur og Esc lokar ekki glugganum.
    pub standalone: bool,
}

pub enum PreviewAction {
    None,
    Close,
    AddToTimeline(PathBuf),
    /// Úr öllum skjánum aftur í Rýna: á þennan ramma, og var verið að spila.
    BackToReview(i64, bool),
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
            last_move: Instant::now(),
            for_review: false,
            want_full: false,
            audio_track: None,
            cues: std::sync::Arc::new(Vec::new()),
            tracks: None,
            sub: None,
            tracks_rx: None,
            cues_rx: None,
            sub_error: None,
            pref_audio_lang: None,
            pref_sub_lang: None,
            standalone: false,
        })
    }

    /// Stærð myndarinnar (breidd, hæð) í dílum.
    pub fn size(&self) -> (u32, u32) {
        (self.info.width, self.info.height)
    }

    /// Myndbandið í Rýna á öllum skjánum, frá þessum ramma.
    pub fn open_full(tools: &Tools, path: PathBuf, frame: i64, playing: bool) -> Result<Preview, String> {
        let mut p = Preview::open(tools, path)?;
        p.frame = frame.clamp(0, p.last());
        p.clock_frame = p.frame;
        p.playing = playing && p.info.frames > 1;
        p.for_review = true;
        p.want_full = true;
        Ok(p)
    }

    /// Les hljóðrásir og texta myndbandsins í bakgrunni (velur svo eftir síðasta vali).
    pub fn load_tracks(&mut self, tools: &Tools) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (tools, path) = (tools.clone(), self.path.clone());
        std::thread::spawn(move || {
            let _ = tx.send(crate::tracks::probe_tracks(&tools, &path));
        });
        self.tracks_rx = Some(rx);
    }

    fn choose_sub(&mut self, tools: &Tools, idx: Option<usize>) {
        self.sub = idx;
        self.cues = std::sync::Arc::new(Vec::new());
        self.sub_error = None;
        let Some(i) = idx else {
            self.pref_sub_lang = None;
            return;
        };
        let Some(sub) = self.tracks.as_ref().and_then(|t| t.subs.get(i)).cloned() else { return };
        self.pref_sub_lang = Some(sub.lang.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let (tools, path) = (tools.clone(), self.path.clone());
        std::thread::spawn(move || {
            let _ = tx.send((i, crate::tracks::load_cues(&tools, &path, &sub)));
        });
        self.cues_rx = Some(rx);
    }

    fn choose_audio(&mut self, tools: &Tools, volume: f32, n: usize) {
        self.audio_track = Some(n);
        self.pref_audio_lang = self.tracks.as_ref().and_then(|t| t.audio.iter().find(|a| a.n == n)).map(|a| a.lang.clone());
        if self.playing {
            self.start_audio(tools, volume);
        }
    }

    fn poll_tracks(&mut self, ctx: &egui::Context, tools: &Tools, volume: f32) {
        if let Some(t) = self.tracks_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.tracks_rx = None;
            if t.audio.len() > 1 && self.audio_track.is_none() {
                let pref = self.pref_audio_lang.clone().filter(|l| !l.is_empty());
                let pick = pref.and_then(|l| t.audio.iter().find(|a| a.lang == l)).or_else(|| t.audio.iter().find(|a| a.default)).map(|a| a.n);
                if pick.is_some() && pick != self.audio_track {
                    self.audio_track = pick;
                    if self.playing {
                        self.start_audio(tools, volume);
                    }
                }
            }
            let want = self.pref_sub_lang.clone().filter(|l| !l.is_empty()).and_then(|l| t.subs.iter().position(|s| s.text && s.lang == l));
            self.tracks = Some(t);
            if want.is_some() && self.sub.is_none() {
                self.choose_sub(tools, want);
            }
        }
        if let Some((i, r)) = self.cues_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.cues_rx = None;
            if self.sub == Some(i) {
                match r {
                    Ok(c) => self.cues = std::sync::Arc::new(c),
                    Err(e) => {
                        self.sub = None;
                        self.sub_error = Some(e);
                    }
                }
            }
        }
        if self.tracks_rx.is_some() || self.cues_rx.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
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
            a.start_track(tools, &self.path, secs, volume, self.audio_track);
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

    /// Sér spilari: myndin og stýringarnar fylla aðalgluggann. Skilar `false` þegar á að loka.
    pub fn show_standalone(&mut self, ctx: &egui::Context, tools: &Tools, volume: f32) -> bool {
        self.standalone = true;
        let volume = self.tick(ctx, tools, volume);
        let aspect = self.info.width.max(1) as f32 / self.info.height.max(1) as f32;
        let mut action = PreviewAction::None;
        let mut toggle_full = false;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(crate::app::BG).inner_margin(egui::Margin::same(if self.full { 0 } else { 8 })))
            .show(ctx, |ui| {
                if self.full {
                    let all = ui.max_rect();
                    self.full_view(ui, ctx, all, tools, volume, aspect, &mut action, &mut toggle_full);
                } else {
                    let max_h = (ui.available_height() - 66.0).max(80.0);
                    self.contents(ui, tools, volume, aspect, max_h, &mut action, &mut toggle_full);
                }
            });
        // Bil = spila / stöðva, F = allur skjárinn, Esc = út úr öllum skjánum
        let still = self.info.frames <= 1;
        if ctx.input(|i| i.key_pressed(egui::Key::Space)) && !still {
            let p = !self.playing;
            self.set_playing(p, tools, volume);
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F)) || (self.full && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            toggle_full = true;
        }
        if toggle_full {
            self.set_full(ctx, !self.full);
        }
        !matches!(action, PreviewAction::Close)
    }

    /// Klukkan, hljóðið og næsti rammi. Skilar hljóðstyrknum sem á að nota.
    fn tick(&mut self, ctx: &egui::Context, tools: &Tools, volume: f32) -> f32 {
        if self.want_full {
            self.want_full = false;
            self.set_full(ctx, true);
        }
        let vol = *self.vol.get_or_insert(volume);
        let volume = if self.muted { 0.0 } else { vol };
        self.poll_tracks(ctx, tools, volume);
        if !self.first_frame_done && self.playing {
            self.first_frame_done = true;
            self.start_audio(tools, volume);
        }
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
        volume
    }

    pub fn show(&mut self, ctx: &egui::Context, tools: &Tools, volume: f32) -> PreviewAction {
        if self.want_full {
            self.want_full = false;
            self.set_full(ctx, true);
        }
        let vol = *self.vol.get_or_insert(volume);
        let volume = if self.muted { 0.0 } else { vol };
        self.poll_tracks(ctx, tools, volume);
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
        // Úr safninu: sér gluggi (má draga út úr forritinu, t.d. yfir á annan skjá).
        // Úr Rýna (allur skjárinn): ofan á aðalglugganum eins og áður.
        if !self.for_review && !ctx.embed_viewports() {
            let w = if aspect >= 1.0 { 640.0 } else { 380.0 };
            let h = (w / aspect).min(720.0) + 86.0;
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("{name} – ReelNotes"))
                .with_inner_size([w, h])
                .with_min_inner_size([320.0, 240.0]);
            ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("reelnotes_preview"), builder, |vctx, class| {
                let area = vctx.screen_rect();
                // (prófun: RYNIR_TEST_LOG_VP segir hvers konar gluggi forskoðunin fékk)
                if std::env::var_os("RYNIR_TEST_LOG_VP").is_some() {
                    static ONCE: std::sync::Once = std::sync::Once::new();
                    ONCE.call_once(|| eprintln!("preview window: own={} {:?}", class == egui::ViewportClass::Immediate, vctx.input(|i| i.viewport().outer_rect)));
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(crate::app::BG).inner_margin(egui::Margin::same(if self.full { 0 } else { 8 })))
                    .show(vctx, |ui| {
                        if self.full {
                            let all = ui.max_rect();
                            self.full_view(ui, vctx, all, tools, volume, aspect, &mut action, &mut toggle_full);
                        } else {
                            let max_h = (ui.available_height() - 66.0).max(80.0);
                            self.contents(ui, tools, volume, aspect, max_h, &mut action, &mut toggle_full);
                        }
                    });
                let _ = area;
                if vctx.input(|i| i.viewport().close_requested()) {
                    open = false;
                }
                if vctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                    if self.full {
                        toggle_full = true;
                    } else {
                        open = false;
                    }
                }
                if toggle_full {
                    self.set_full(vctx, !self.full);
                    toggle_full = false;
                }
                if !open || !matches!(action, PreviewAction::None) {
                    self.set_full(vctx, false);
                }
            });
            if !open {
                self.stop();
                return PreviewAction::Close;
            }
            return action;
        }
        if self.full {
            egui::Area::new(egui::Id::new("lib_preview_full"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    ui.set_min_size(screen.size());
                    self.full_view(ui, ctx, screen, tools, volume, aspect, &mut action, &mut toggle_full);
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
            // opnað úr Rýna: til baka í Rýna á sama stað (enginn lítill gluggi)
            if self.for_review && !self.full {
                let playing = self.playing;
                self.stop();
                return PreviewAction::BackToReview(self.frame, playing);
            }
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

    /// Allur skjárinn: myndin fyllir flötinn fyrir miðju; stýringarnar liggja ofan á neðst og
    /// hverfa 5 s eftir að músin hreyfðist síðast (birtast aftur þegar hún hreyfist).
    #[allow(clippy::too_many_arguments)]
    fn full_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, all_rect: egui::Rect, tools: &Tools, volume: f32, aspect: f32, action: &mut PreviewAction, toggle_full: &mut bool) {
        let moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO || i.pointer.any_pressed() || i.raw_scroll_delta != egui::Vec2::ZERO);
        if moved {
            self.last_move = Instant::now();
        }
        let idle = self.last_move.elapsed();
        let show_ui = idle < std::time::Duration::from_secs(5);
        let (all, resp) = ui.allocate_exact_size(all_rect.size(), egui::Sense::click());
        ui.painter().rect_filled(all, 0.0, egui::Color32::BLACK);
        // myndin eins stór og kemst, fyrir miðju
        let fit = (all.width() / aspect).min(all.height());
        let rect = egui::Rect::from_center_size(all.center(), egui::vec2(fit * aspect, fit));
        self.draw_picture(ui, rect);
        let still = self.info.frames <= 1;
        if resp.double_clicked() {
            *toggle_full = true;
        } else if resp.clicked() && !still {
            let p = !self.playing;
            self.set_playing(p, tools, volume);
        }
        if show_ui {
            // dökk rönd neðst með stýringunum
            let bar = egui::Rect::from_min_max(egui::pos2(all.left(), all.bottom() - 84.0), all.max);
            ui.painter().rect_filled(bar, 0.0, egui::Color32::from_black_alpha(170));
            if ui.rect_contains_pointer(bar) {
                self.last_move = Instant::now();
            }
            let b = egui::Rect::from_min_size(egui::pos2(bar.right() - 40.0, bar.top() + 10.0), egui::vec2(28.0, 28.0));
            self.full_button(ui, b, toggle_full);
            let inner = egui::Rect::from_min_max(bar.min + egui::vec2(16.0, 10.0), bar.max - egui::vec2(56.0, 6.0));
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
            self.controls(&mut cui, tools, volume, action);
            // hverfa á réttum tíma þótt ekkert annað gerist
            ctx.request_repaint_after(std::time::Duration::from_secs(5).saturating_sub(idle) + std::time::Duration::from_millis(30));
        } else {
            ctx.set_cursor_icon(egui::CursorIcon::None);
        }
    }

    /// Hvar spilunin er (rammi), svo hægt sé að halda áfram þar næst.
    pub fn position(&self) -> i64 {
        self.frame
    }

    /// Byrjar á þessum ramma (þar sem síðast var hætt).
    pub fn start_at(&mut self, frame: i64) {
        self.frame = frame.clamp(0, self.last());
        self.clock_frame = self.frame;
        self.clock_start = Instant::now();
    }

    /// Á allan skjáinn eða til baka í litla gluggann (forritið fer líka á allan skjáinn).
    fn set_full(&mut self, ctx: &egui::Context, on: bool) {
        if on == self.full {
            return;
        }
        if on {
            self.last_move = Instant::now();
            self.was_fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        } else if !self.was_fullscreen {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        self.full = on;
    }

    /// Myndin (eða villa ef ekki tókst að lesa hana).
    fn draw_picture(&self, ui: &egui::Ui, rect: egui::Rect) {
        if let Some(tex) = &self.texture {
            ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
            // texti (valinn í Rýna) neðst á myndinni
            if let Some(c) = crate::tracks::cue_at(&self.cues, self.frame as f64 / self.info.fps.max(1.0)) {
                crate::tracks::draw_cue(ui.painter(), rect, c);
            }
        } else if let Some(e) = self.decoder.error() {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, e, egui::FontId::proportional(13.0), egui::Color32::LIGHT_RED);
        }
    }

    /// Litli ferningurinn: allur skjárinn / til baka.
    fn full_button(&mut self, ui: &mut egui::Ui, b: egui::Rect, toggle_full: &mut bool) {
        let bresp = ui.interact(b, ui.id().with("preview_full"), egui::Sense::click());
        let hot = bresp.hovered();
        let p = ui.painter();
        p.rect_filled(b, 4.0, egui::Color32::from_black_alpha(if hot { 200 } else { 130 }));
        let col = if hot { egui::Color32::WHITE } else { egui::Color32::from_gray(210) };
        let st = egui::Stroke::new(1.5, col);
        let k = b.shrink(6.0);
        for (c, dx, dy) in [(k.left_top(), 1.0, 1.0), (k.right_top(), -1.0, 1.0), (k.right_bottom(), -1.0, -1.0), (k.left_bottom(), 1.0, -1.0)] {
            if self.full {
                // fjögur horn sem vísa inn = til baka
                let m = c + egui::vec2(dx * 4.0, dy * 4.0);
                p.line_segment([m, m - egui::vec2(dx * 4.0, 0.0)], st);
                p.line_segment([m, m - egui::vec2(0.0, dy * 4.0)], st);
            } else {
                // fjögur horn sem vísa út = allur skjárinn
                p.line_segment([c, c + egui::vec2(dx * 4.0, 0.0)], st);
                p.line_segment([c, c + egui::vec2(0.0, dy * 4.0)], st);
            }
        }
        let tip = if self.full { t("Hætta í fullum skjá (Esc)", "Exit full screen (Esc)") } else { t("Fullur skjár", "Full screen") };
        if bresp.on_hover_text(tip).clicked() {
            *toggle_full = true;
        }
    }

    /// Myndin og stýringarnar í litla glugganum.
    #[allow(clippy::too_many_arguments)]
    fn contents(&mut self, ui: &mut egui::Ui, tools: &Tools, volume: f32, aspect: f32, max_h: f32, action: &mut PreviewAction, toggle_full: &mut bool) {
        let w = ui.available_width().max(160.0);
        let h = (w / aspect).min(max_h);
        let (area, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
        ui.painter().rect_filled(area, 4.0, egui::Color32::BLACK);
        // myndin fyllir hæðina og er fyrir miðju (lóðrétt myndbönd líka)
        let rect = egui::Rect::from_center_size(area.center(), egui::vec2((h * aspect).min(w), (h * aspect).min(w) / aspect));
        self.draw_picture(ui, rect);
        // lítill ferningur neðst í hægra horni: allur skjárinn
        let b = egui::Rect::from_min_size(area.right_bottom() - egui::vec2(30.0, 30.0), egui::vec2(24.0, 24.0));
        self.full_button(ui, b, toggle_full);
        let still = self.info.frames <= 1;
        // smellt á myndina = spila / stöðva; tvísmellt = allur skjárinn
        if resp.double_clicked() {
            *toggle_full = true;
        } else if resp.clicked() && !still {
            let p = !self.playing;
            self.set_playing(p, tools, volume);
        }
        self.controls(ui, tools, volume, action);
    }

    /// Spila / tímastika og hljóð / setja á tímalínuna.
    fn controls(&mut self, ui: &mut egui::Ui, tools: &Tools, volume: f32, action: &mut PreviewAction) {
        let still = self.info.frames <= 1;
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
            // tungumál og texti (eins og í Rýna)
            if let Some(tr) = self.tracks.clone() {
                let (pick_audio, pick_sub) = crate::tracks::track_pickers(ui, "preview", &tr, self.audio_track, self.sub);
                if let Some(n) = pick_audio {
                    self.choose_audio(tools, volume, n);
                }
                if let Some(i) = pick_sub {
                    self.choose_sub(tools, i);
                }
                if let Some(e) = &self.sub_error {
                    ui.label(egui::RichText::new("⚠").color(egui::Color32::LIGHT_RED)).on_hover_text(e.clone());
                }
                if tr.audio.len() > 1 || !tr.subs.is_empty() {
                    ui.separator();
                }
            }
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
            if self.standalone {
                ui.label(egui::RichText::new(t("Bil = spila · F = allur skjárinn", "Space = play · F = full screen")).size(11.0).weak());
                return;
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
