//! Top bar, media panel (left), inspector (right), export window.
use crate::cutline::app::{App, LeftTab};
use crate::cutline::icons;
use crate::cutline::model::*;
use crate::cutline::player::timecode;
use crate::cutline::raster;
use crate::cutline::theme;
use crate::cutline::tt::{tt, tt_owned};
use crate::cutline::timeline::media_thumb;
use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke, StrokeKind};

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).size(13.0).color(theme::TEXT_STRONG).strong());
    ui.add_space(2.0);
}

fn accent_button(ui: &mut egui::Ui, text: &str, size: egui::Vec2) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let col = if resp.hovered() { theme::ACCENT_HOVER } else { theme::ACCENT };
    ui.painter().rect_filled(r, 4.0, col);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), theme::ON_ACCENT);
    resp
}

pub fn top_bar(app: &mut App, ui: &mut egui::Ui) {
    egui::TopBottomPanel::top("cl_top").exact_height(40.0).frame(egui::Frame::new().fill(theme::PANEL_HEAD).inner_margin(egui::Margin::symmetric(10, 0))).show_inside(ui, |ui| {
        let full = ui.max_rect();
        ui.horizontal_centered(|ui| {
            ui.menu_button(tt("Menu"), |ui| {
                if ui.button(tt("New project")).clicked() {
                    ui.close_menu();
                    app.request(crate::cutline::app::Pending::New);
                }
                if ui.button(tt("Open project…   Ctrl+O")).clicked() {
                    ui.close_menu();
                    app.open_project();
                }
                if ui.button(tt("Save project   Ctrl+S")).clicked() {
                    ui.close_menu();
                    app.request_save(false);
                }
                if ui.button(tt("Save project as…   Ctrl+Shift+S")).clicked() {
                    ui.close_menu();
                    app.request_save(true);
                }
                ui.separator();
                if ui.button(tt("Import media   Ctrl+I")).clicked() {
                    ui.close_menu();
                    app.import_dialog(false);
                }
                if ui.button(tt("Auto captions…")).clicked() {
                    ui.close_menu();
                    app.left_tab = LeftTab::Text;
                    app.left_sub = 2;
                }
                if ui.button(tt("Export   Ctrl+E")).clicked() {
                    ui.close_menu();
                    app.open_export();
                }
                ui.separator();
                ui.label(RichText::new(tt("Shortcuts")).color(theme::TEXT_DIM));
                for (k, v) in [(tt("Space"), tt("Play / pause")), (tt("Ctrl+B"), tt("Split")), (tt("Del"), tt("Delete")), (tt("Ctrl+Z / Ctrl+Shift+Z"), tt("Undo / redo")), (tt("Ctrl+C / Ctrl+V"), tt("Copy / paste")), ("← →", tt("One frame")), (tt("Ctrl+= / Ctrl+-"), tt("Zoom timeline"))] {
                    ui.label(RichText::new(format!("{k}  —  {v}")).size(11.0).color(theme::TEXT_FAINT));
                }
            });
            ui.add_space(4.0);
            // Save is always in sight; it says when there are unsaved changes.
            let (label, tip) = match (&app.project_path, app.dirty) {
                (None, _) => (tt("Save…").to_string(), tt("Save this edit as a project file, e.g. on the shared server (Ctrl+S)").to_string()),
                (Some(p), true) => (tt("Save •").to_string(), crate::tf!("Vista breytingar í {} (Ctrl+S)", "Save changes to {} (Ctrl+S)", p.display())),
                (Some(p), false) => (tt("Saved ✔").to_string(), crate::tf!("Allt er vistað í {}", "Everything is saved in {}", p.display())),
            };
            let b = if app.dirty { egui::Button::new(RichText::new(label).color(theme::ON_ACCENT)).fill(theme::ACCENT) } else { egui::Button::new(label) };
            if ui.add(b).on_hover_text(tip).clicked() {
                app.request_save(false);
            }
            if ui.button(tt("Open…")).on_hover_text(tt("Open a saved edit project (Ctrl+O)")).clicked() {
                app.open_project();
            }
        });
        // project name in the middle
        let name_rect = Rect::from_center_size(full.center(), vec2(280.0, 26.0));
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(name_rect).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)));
        if app.rename_project {
            let r = cui.add(egui::TextEdit::singleline(&mut app.project.name).horizontal_align(egui::Align::Center));
            if r.lost_focus() {
                app.rename_project = false;
                app.export.settings.name = app.project.name.clone();
            } else {
                r.request_focus();
            }
        } else if cui.add(egui::Label::new(RichText::new(tt_owned(app.project.name.clone())).color(theme::TEXT)).sense(Sense::click())).on_hover_text(tt("Click to rename")).clicked() {
            app.rename_project = true;
        }
        // export on the right
        let er = Rect::from_min_size(pos2(full.right() - 92.0, full.center().y - 14.0), vec2(84.0, 28.0));
        let mut eui = ui.new_child(egui::UiBuilder::new().max_rect(er));
        if accent_button(&mut eui, tt("Export"), vec2(84.0, 28.0)).on_hover_text(tt("Export (Ctrl+E)")).clicked() {
            app.open_export();
        }
    });
}

fn tab_icon(t: LeftTab) -> &'static str {
    match t {
        LeftTab::Media => "media",
        LeftTab::Audio => "audio",
        LeftTab::Text => "text",
        LeftTab::Stickers => "stickers",
        LeftTab::Effects => "effects",
        LeftTab::Transitions => "transitions",
        LeftTab::Filters => "filters",
        LeftTab::Adjustment => "adjust",
        LeftTab::Web => "web",
    }
}

/// Hægri dálkurinn: verkfærin (Hljóð, Texti, Límmiðar …) efst og stillingar valins bútar
/// (Upplýsingar, Mynd, Maski …) fyrir neðan. Áður voru verkfærin í sér dálki vinstra megin;
/// nú fær spilarinn alla breiddina á milli. Dragðu skilin á milli til að breyta hlutföllunum.
pub fn side_column(app: &mut App, ui: &mut egui::Ui) {
    egui::SidePanel::right("cl_side")
        .resizable(true)
        .default_width(380.0)
        .min_width(300.0)
        .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::same(0)))
        .show_inside(ui, |ui| {
            let h = ui.available_height();
            egui::TopBottomPanel::top("cl_tools")
                .resizable(true)
                .default_height((h * 0.45).max(200.0))
                .height_range(150.0..=(h - 160.0).max(160.0))
                .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::same(0)))
                .show_inside(ui, |ui| tools_body(app, ui));
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(egui::Margin::same(0)))
                .show_inside(ui, |ui| inspector_body(app, ui));
        });
}

fn tools_body(app: &mut App, ui: &mut egui::Ui) {
    let ctx = &ui.ctx().clone();
    {
        {
            ui.expand_to_include_rect(ui.max_rect());
            let full = ui.max_rect();
            // category tabs
            let tabs_r = Rect::from_min_size(full.min, vec2(full.width(), 54.0));
            ui.painter().rect_filled(tabs_r, 0.0, theme::PANEL_HEAD);
            let n = LeftTab::ALL.len() as f32;
            let total = tabs_r.width() - 8.0;
            // Hver flipi fær breidd eftir heiti sínu (langt heiti eins og „Vefmyndbönd“ fær meira
            // pláss); afgangnum er skipt jafnt. Ef spjaldið er of mjótt minnkar letrið.
            let pad = 8.0;
            let lw: Vec<f32> = LeftTab::ALL.iter().map(|t| ui.painter().layout_no_wrap(t.label().to_string(), egui::FontId::proportional(10.0), Color32::WHITE).size().x).collect();
            let need: f32 = lw.iter().map(|w| w + pad).sum();
            let size = if need > total { (10.0 * total / need).max(7.5) } else { 10.0 };
            let extra = ((total - need) / n).max(0.0);
            let widths: Vec<f32> = lw.iter().map(|w| if need > total { (w + pad) * total / need } else { w + pad + extra }).collect();
            let mut x = tabs_r.left() + 4.0;
            for (i, t) in LeftTab::ALL.iter().enumerate() {
                let w = widths[i];
                let r = Rect::from_min_size(pos2(x, tabs_r.top() + 4.0), vec2(w, 46.0));
                x += w;
                let resp = ui.interact(r, ui.id().with(("tab", i)), Sense::click());
                let active = app.left_tab == *t;
                let col = if active { theme::ACCENT } else if resp.hovered() { Color32::WHITE } else { theme::TEXT_DIM };
                icons::draw(ui.painter(), Rect::from_center_size(r.center() - vec2(0.0, 8.0), vec2(18.0, 18.0)), tab_icon(*t), col);
                ui.painter().text(r.center() + vec2(0.0, 12.0), egui::Align2::CENTER_CENTER, t.label(), egui::FontId::proportional(size), col);
                if resp.clicked() {
                    app.left_tab = *t;
                    app.left_sub = 0;
                }
            }
            ui.painter().line_segment([tabs_r.left_bottom(), tabs_r.right_bottom()], Stroke::new(1.0, theme::GAP));
            // sub navigation
            let subs: &[&str] = match app.left_tab {
                LeftTab::Media => &[tt("Local"), tt("Library")],
                LeftTab::Audio => &[tt("Local")],
                LeftTab::Text => &[tt("Add text"), tt("Styles"), tt("Auto captions")],
                LeftTab::Stickers => &[tt("Shapes")],
                LeftTab::Effects => &[tt("Video effects")],
                LeftTab::Transitions => &[tt("Basic")],
                LeftTab::Filters => &[tt("Filters")],
                LeftTab::Adjustment => &[tt("Adjust")],
                LeftTab::Web => &[tt("Web videos")],
            };
            // Litlir flipar efst á fletinum (aðeins ef valið er um fleiri en eitt)
            let mut top = tabs_r.bottom() + 1.0;
            if subs.len() > 1 {
                let bar = Rect::from_min_size(pos2(full.left(), top), vec2(full.width(), 30.0));
                if let Some(i) = panel_tabs(ui, bar, subs, app.left_sub, "sub") {
                    app.left_sub = i;
                }
                top = bar.bottom() + 1.0;
            }
            let content = Rect::from_min_max(pos2(full.left() + 12.0, top + 8.0), pos2(full.right() - 8.0, full.bottom() - 4.0));
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(content).layout(egui::Layout::top_down(egui::Align::Min)));
            let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
            // Test: RYNIR_TEST_SCROLL=<px> scrolls this panel down (to check what's below).
            if let Some(px) = std::env::var("RYNIR_TEST_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
                scroll = scroll.vertical_scroll_offset(px);
            }
            scroll.show(&mut cui, |ui| match app.left_tab {
                LeftTab::Media => media_tab(app, ui, ctx),
                LeftTab::Audio => audio_tab(app, ui),
                LeftTab::Text => text_tab(app, ui),
                LeftTab::Stickers => sticker_tab(app, ui, ctx),
                LeftTab::Effects => effects_tab(app, ui),
                LeftTab::Transitions => transitions_tab(app, ui),
                LeftTab::Filters => filters_tab(app, ui, ctx),
                LeftTab::Adjustment => adjust_tab(app, ui),
                LeftTab::Web => web_tab(app, ui, ctx),
            });
        }
    }
}

fn fmt_dur(d: f64) -> String {
    let s = d.round() as i64;
    format!("{:02}:{:02}", s / 60, s % 60)
}

fn import_card(app: &mut App, ui: &mut egui::Ui, audio_only: bool) {
    let w = ui.available_width();
    let (r, resp) = ui.allocate_exact_size(vec2(w, 74.0), Sense::click());
    ui.painter().rect_filled(r, 6.0, if resp.hovered() { theme::CARD_HOVER } else { theme::CARD });
    ui.painter().rect_stroke(r, 6.0, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
    icons::draw(ui.painter(), Rect::from_center_size(r.center() - vec2(0.0, 12.0), vec2(20.0, 20.0)), "import", theme::TEXT);
    ui.painter().text(r.center() + vec2(0.0, 10.0), egui::Align2::CENTER_CENTER, tt("Import"), egui::FontId::proportional(13.0), theme::TEXT_STRONG);
    ui.painter().text(r.center() + vec2(0.0, 26.0), egui::Align2::CENTER_CENTER, "or drop files on the window", egui::FontId::proportional(10.0), theme::TEXT_FAINT);
    if resp.on_hover_text(tt("Import videos, photos and sounds (Ctrl+I)")).clicked() {
        app.import_dialog(audio_only);
    }
    if !app.ffmpeg_ok {
        ui.label(RichText::new(tt("FFmpeg isn't installed, so only photos can be imported, and export is off.")).size(11.0).color(theme::DANGER));
    }
    if app.importing > 0 {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(crate::tf!("Les inn {}…", "Importing {}…", app.importing)).size(11.0));
        });
    }
}

fn media_card(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, m: &Media, w: f32) {
    let h = w * 9.0 / 16.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h + 18.0), Sense::click_and_drag());
    let img_r = Rect::from_min_size(r.min, vec2(w, h));
    ui.painter().rect_filled(img_r, 4.0, theme::CARD);
    if let Some((tex, aspect)) = media_thumb(app, ctx, m.id, 0.0) {
        let (mut iw, mut ih) = (w, w / aspect);
        if ih > h {
            ih = h;
            iw = h * aspect;
        }
        ui.painter().image(tex, Rect::from_center_size(img_r.center(), vec2(iw, ih)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    } else if m.kind == MediaKind::Audio {
        icons::draw(ui.painter(), Rect::from_center_size(img_r.center(), vec2(26.0, 26.0)), "audio", theme::ACCENT);
    } else {
        ui.painter().text(img_r.center(), egui::Align2::CENTER_CENTER, "…", egui::FontId::proportional(14.0), theme::TEXT_FAINT);
    }
    if m.kind != MediaKind::Image {
        let d = fmt_dur(m.duration);
        let dr = Rect::from_min_size(pos2(img_r.right() - 40.0, img_r.bottom() - 18.0), vec2(36.0, 15.0));
        ui.painter().rect_filled(dr, 3.0, Color32::from_black_alpha(150));
        ui.painter().text(dr.center(), egui::Align2::CENTER_CENTER, d, egui::FontId::proportional(10.0), Color32::WHITE);
    }
    let used = app.project.tracks.iter().flat_map(|t| t.clips.iter()).any(|c| c.media_id() == Some(m.id));
    if used {
        let ur = Rect::from_min_size(img_r.left_top() + vec2(4.0, 4.0), vec2(34.0, 15.0));
        ui.painter().rect_filled(ur, 3.0, Color32::from_black_alpha(150));
        ui.painter().text(ur.center(), egui::Align2::CENTER_CENTER, tt("Added"), egui::FontId::proportional(9.5), theme::TEXT);
    }
    if resp.hovered() {
        ui.painter().rect_stroke(img_r, 4.0, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
        let pr = Rect::from_min_size(pos2(img_r.right() - 24.0, img_r.top() + 4.0), vec2(20.0, 20.0));
        ui.painter().rect_filled(pr, 10.0, theme::ACCENT);
        icons::draw(ui.painter(), pr.shrink(5.0), "plus", theme::ON_ACCENT);
        if resp.clicked() {
            if let Some(p) = resp.interact_pointer_pos() {
                if pr.contains(p) {
                    app.add_media_to_timeline(m.id, None, None);
                }
            }
        }
    }
    let mut name = m.name.clone();
    if name.chars().count() > 22 {
        name = name.chars().take(20).collect::<String>() + "…";
    }
    ui.painter().text(pos2(r.left() + 2.0, img_r.bottom() + 9.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(10.5), theme::TEXT_DIM);
    if resp.double_clicked() {
        app.add_media_to_timeline(m.id, None, None);
    }
    if resp.drag_started() {
        app.media_drag = Some(m.id);
    }
    resp.on_hover_text(tt("Click + or double-click to add · drag onto the timeline"));
}

fn grid(ui: &mut egui::Ui, cols_min_w: f32) -> (usize, f32) {
    let avail = ui.available_width();
    let cols = ((avail + 8.0) / (cols_min_w + 8.0)).floor().max(1.0) as usize;
    let w = (avail - 8.0 * (cols as f32 - 1.0)) / cols as f32;
    (cols, w)
}

fn media_tab(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    if app.left_sub == 1 {
        section(ui, tt("Sample pictures"));
        ui.label(RichText::new(tt("Built-in pictures to try editing with.")).size(11.0).color(theme::TEXT_FAINT));
        ui.add_space(4.0);
        let samples: Vec<Media> = app.project.media.iter().filter(|m| m.sample.is_some()).cloned().collect();
        if samples.len() < 4 {
            for i in 0..4u8 {
                if !app.project.media.iter().any(|m| m.sample == Some(i)) {
                    let id = app.project.id();
                    let m = Media { id, name: raster::SAMPLE_NAMES[i as usize].into(), path: None, rel: None, sample: Some(i), kind: MediaKind::Image, duration: 0.0, width: 1280, height: 720, has_audio: false };
                    app.ensure_extras(&m);
                    app.project.media.push(m);
                }
            }
        }
        let samples: Vec<Media> = app.project.media.iter().filter(|m| m.sample.is_some()).cloned().collect();
        cards(app, ui, ctx, &samples);
        return;
    }
    import_card(app, ui, false);
    ui.add_space(8.0);
    let list: Vec<Media> = app.project.media.iter().filter(|m| m.kind != MediaKind::Audio).cloned().collect();
    cards(app, ui, ctx, &list);
}

fn cards(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, list: &[Media]) {
    let (cols, w) = grid(ui, 104.0);
    for chunk in list.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for m in chunk {
                media_card(app, ui, ctx, m, w);
            }
        });
        ui.add_space(6.0);
    }
}

fn audio_tab(app: &mut App, ui: &mut egui::Ui) {
    import_card(app, ui, true);
    ui.add_space(8.0);
    let list: Vec<Media> = app.project.media.iter().filter(|m| m.kind == MediaKind::Audio || (m.kind == MediaKind::Video && m.has_audio)).cloned().collect();
    if list.is_empty() {
        ui.label(RichText::new(tt("No sounds yet. Import music or sound effects.")).size(11.0).color(theme::TEXT_FAINT));
    }
    for m in list {
        let w = ui.available_width();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 44.0), Sense::click_and_drag());
        ui.painter().rect_filled(r, 4.0, if resp.hovered() { theme::CARD_HOVER } else { theme::CARD });
        icons::draw(ui.painter(), Rect::from_center_size(r.left_center() + vec2(22.0, 0.0), vec2(18.0, 18.0)), "audio", theme::ACCENT);
        let label = if m.kind == MediaKind::Video { format!("{} (sound only)", m.name) } else { m.name.clone() };
        ui.painter().text(r.left_center() + vec2(44.0, -7.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), theme::TEXT);
        ui.painter().text(r.left_center() + vec2(44.0, 9.0), egui::Align2::LEFT_CENTER, fmt_dur(m.duration), egui::FontId::proportional(10.0), theme::TEXT_FAINT);
        let pr = Rect::from_center_size(r.right_center() - vec2(20.0, 0.0), vec2(22.0, 22.0));
        ui.painter().rect_filled(pr, 11.0, if resp.hovered() { theme::ACCENT } else { theme::BUTTON });
        icons::draw(ui.painter(), pr.shrink(6.0), "plus", if resp.hovered() { theme::ON_ACCENT } else { theme::TEXT });
        if resp.clicked() || resp.double_clicked() {
            add_audio_from(app, &m);
        }
        if resp.drag_started() && m.kind == MediaKind::Audio {
            app.media_drag = Some(m.id);
        }
        ui.add_space(4.0);
    }
}

fn add_audio_from(app: &mut App, m: &Media) {
    if m.kind == MediaKind::Audio {
        app.add_media_to_timeline(m.id, Some(app.playhead), None);
    } else {
        // a video's sound alone on an audio track
        app.checkpoint();
        let id = app.project.id();
        let mut c = Clip::new(id, app.playhead, m.duration, Content::Media { media: m.id });
        c.tf = Transform::default();
        let ti = app.project.track_with_room(TrackKind::Audio, c.start, c.end());
        app.project.tracks[ti].clips.push(c);
        app.selected = Some(id);
    }
}

fn text_tab(app: &mut App, ui: &mut egui::Ui) {
    if app.left_sub == 2 {
        captions_tab(app, ui);
        return;
    }
    let presets: Vec<(&str, TextStyle)> = if app.left_sub == 0 {
        vec![(tt("Default text"), TextStyle::default())]
    } else {
        vec![
            (tt("Bold title"), TextStyle { text: tt("Bold title").into(), size: 26, bold: true, ..Default::default() }),
            (tt("Outlined"), TextStyle { text: tt("Outlined").into(), size: 20, outline: true, bold: true, ..Default::default() }),
            (tt("Caption"), TextStyle { text: tt("Caption").into(), size: 11, color: [255, 230, 80, 255], outline: true, ..Default::default() }),
            (tt("Soft"), TextStyle { text: tt("Soft").into(), size: 18, color: [255, 190, 210, 255], ..Default::default() }),
            (tt("Mint"), TextStyle { text: tt("Mint").into(), size: 18, color: [120, 240, 210, 255], bold: true, ..Default::default() }),
            (tt("Dark"), TextStyle { text: tt("Dark").into(), size: 18, color: [30, 30, 30, 255], bold: true, ..Default::default() }),
        ]
    };
    let (cols, w) = grid(ui, 104.0);
    for chunk in presets.chunks(cols) {
        ui.horizontal(|ui| {
            for (name, style) in chunk {
                let (r, resp) = ui.allocate_exact_size(vec2(w, w * 0.62), Sense::click());
                ui.painter().rect_filled(r, 6.0, if resp.hovered() { theme::CARD_HOVER } else { theme::CARD });
                let c = style.color;
                let col = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                let font = if style.bold { egui::FontId::new(15.0, egui::FontFamily::Proportional) } else { egui::FontId::proportional(14.0) };
                if style.outline {
                    for d in [vec2(-1.0, 0.0), vec2(1.0, 0.0), vec2(0.0, -1.0), vec2(0.0, 1.0)] {
                        ui.painter().text(r.center() + d, egui::Align2::CENTER_CENTER, *name, font.clone(), Color32::BLACK);
                    }
                }
                ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, *name, font, col);
                if resp.hovered() {
                    ui.painter().rect_stroke(r, 6.0, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
                }
                if resp.on_hover_text(tt("Add at the playhead")).clicked() {
                    app.add_item(Content::Text(style.clone()), TrackKind::Text);
                }
            }
        });
        ui.add_space(6.0);
    }
}

const STICKER_COLORS: [[u8; 4]; 4] = [[255, 214, 74, 255], [255, 92, 120, 255], [90, 200, 255, 255], [255, 255, 255, 255]];

fn sticker_tab(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    let (cols, w) = grid(ui, 64.0);
    let mut items = vec![];
    for col in STICKER_COLORS {
        for s in StickerShape::ALL {
            items.push((s, col));
        }
    }
    for chunk in items.chunks(cols) {
        ui.horizontal(|ui| {
            for (shape, col) in chunk {
                let (r, resp) = ui.allocate_exact_size(vec2(w, w), Sense::click());
                ui.painter().rect_filled(r, 6.0, if resp.hovered() { theme::CARD_HOVER } else { theme::CARD });
                let name = format!("stk{:?}{:?}", shape, col);
                let (s, c) = (*shape, *col);
                let tex = app.ui_texture(ctx, &name, || raster::sticker_picture(s, c, 96));
                ui.painter().image(tex, r.shrink(8.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                if resp.on_hover_text(shape.name()).clicked() {
                    app.add_item(Content::Sticker { shape: *shape, color: *col }, TrackKind::Sticker);
                }
            }
        });
        ui.add_space(4.0);
    }
}

fn effects_tab(app: &mut App, ui: &mut egui::Ui) {
    let (cols, w) = grid(ui, 104.0);
    let list = EffectKind::ALL;
    for chunk in list.chunks(cols) {
        ui.horizontal(|ui| {
            for k in chunk {
                let (r, resp) = ui.allocate_exact_size(vec2(w, w * 0.7), Sense::click());
                let pr = Rect::from_min_size(r.min, vec2(w, w * 0.7 - 18.0));
                ui.painter().rect_filled(pr, 6.0, theme::TRACK_EFFECT);
                match k {
                    EffectKind::Vignette => {
                        ui.painter().circle_filled(pr.center(), pr.height() * 0.32, Color32::from_rgb(0xb0, 0x90, 0xc0));
                    }
                    EffectKind::Flash => {
                        ui.painter().rect_filled(pr.shrink(10.0), 4.0, Color32::from_white_alpha(200));
                    }
                    EffectKind::Mono => {
                        ui.painter().rect_filled(pr.shrink(10.0), 4.0, Color32::from_gray(150));
                    }
                }
                ui.painter().text(pos2(r.left() + 2.0, r.bottom() - 8.0), egui::Align2::LEFT_CENTER, k.name(), egui::FontId::proportional(11.0), theme::TEXT_DIM);
                if resp.hovered() {
                    ui.painter().rect_stroke(pr, 6.0, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
                }
                if resp.on_hover_text(tt("Add at the playhead")).clicked() {
                    app.add_item(Content::Effect { kind: *k, intensity: 70.0 }, TrackKind::Effect);
                }
            }
        });
        ui.add_space(6.0);
    }
}

fn transitions_tab(app: &mut App, ui: &mut egui::Ui) {
    ui.label(RichText::new(tt("Goes on the join nearest the playhead (or the selected clip's start).")).size(11.0).color(theme::TEXT_FAINT));
    ui.add_space(4.0);
    let (cols, w) = grid(ui, 104.0);
    let list = [TransitionKind::Dissolve, TransitionKind::BlackFade];
    for chunk in list.chunks(cols) {
        ui.horizontal(|ui| {
            for k in chunk {
                let (r, resp) = ui.allocate_exact_size(vec2(w, w * 0.7), Sense::click());
                let pr = Rect::from_min_size(r.min, vec2(w, w * 0.7 - 18.0));
                ui.painter().rect_filled(pr, 6.0, theme::CARD);
                let a = Rect::from_min_max(pr.min + vec2(10.0, 10.0), pos2(pr.center().x + 6.0, pr.bottom() - 10.0));
                let b = Rect::from_min_max(pos2(pr.center().x - 6.0, pr.top() + 10.0), pr.max - vec2(10.0, 10.0));
                ui.painter().rect_filled(a, 3.0, theme::TRACK_BLUE);
                let bc = if *k == TransitionKind::Dissolve { theme::ACCENT.linear_multiply(0.6) } else { Color32::BLACK };
                ui.painter().rect_filled(b, 3.0, bc);
                ui.painter().text(pos2(r.left() + 2.0, r.bottom() - 8.0), egui::Align2::LEFT_CENTER, k.name(), egui::FontId::proportional(11.0), theme::TEXT_DIM);
                if resp.hovered() {
                    ui.painter().rect_stroke(pr, 6.0, Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
                }
                if resp.clicked() {
                    app.apply_transition(*k);
                }
            }
        });
    }
}

fn filters_tab(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    let sel_visual = app.selected.and_then(|s| app.project.clip(s)).and_then(|c| c.media_id()).and_then(|m| app.project.media(m)).map(|m| m.kind != MediaKind::Audio).unwrap_or(false);
    ui.label(RichText::new(if sel_visual { tt("Click a filter to apply it to the selected clip.") } else { tt("Select a video or photo clip first.") }).size(11.0).color(theme::TEXT_FAINT));
    ui.add_space(4.0);
    let (cols, w) = grid(ui, 90.0);
    let mut list: Vec<Option<FilterKind>> = vec![None];
    list.extend(FilterKind::ALL.iter().map(|k| Some(*k)));
    for chunk in list.chunks(cols) {
        ui.horizontal(|ui| {
            for k in chunk {
                let (r, resp) = ui.allocate_exact_size(vec2(w, w * 0.56 + 18.0), Sense::click());
                let pr = Rect::from_min_size(r.min, vec2(w, w * 0.56));
                let kk = *k;
                let tex = app.ui_texture(ctx, &format!("filter{:?}", k), || {
                    let mut img = raster::sample_picture(0, 160, 90);
                    if let Some(f) = kk {
                        raster::apply_adjust(&mut img, &f.adjust());
                    }
                    img
                });
                ui.painter().image(tex, pr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                let current = app.selected.and_then(|s| app.project.clip(s)).map(|c| c.filter.map(|f| f.kind) == *k).unwrap_or(false);
                if current && sel_visual {
                    ui.painter().rect_stroke(pr, 4.0, Stroke::new(2.0, theme::ACCENT), StrokeKind::Inside);
                } else if resp.hovered() {
                    ui.painter().rect_stroke(pr, 4.0, Stroke::new(1.0, Color32::WHITE), StrokeKind::Inside);
                }
                ui.painter().text(pos2(r.left() + 2.0, r.bottom() - 8.0), egui::Align2::LEFT_CENTER, k.map(|k| k.name()).unwrap_or(tt("None")), egui::FontId::proportional(11.0), theme::TEXT_DIM);
                if resp.clicked() && sel_visual {
                    let kk = *k;
                    app.modify_selected(|c| c.filter = kk.map(|kind| FilterSel { kind, intensity: 100.0 }));
                    app.insp_goto = Some("Adjust");
                }
            }
        });
        ui.add_space(4.0);
    }
}

fn adjust_tab(app: &mut App, ui: &mut egui::Ui) {
    let sel_visual = app.selected.and_then(|s| app.project.clip(s)).and_then(|c| c.media_id()).and_then(|m| app.project.media(m)).map(|m| m.kind != MediaKind::Audio).unwrap_or(false);
    if sel_visual {
        ui.label(RichText::new(tt("Brightness, contrast, saturation and temperature of the selected clip:")).size(11.0).color(theme::TEXT_FAINT));
        ui.add_space(6.0);
        adjust_controls(app, ui);
    } else {
        ui.label(RichText::new(tt("Select a video or photo clip on the timeline to adjust its colours.")).size(11.0).color(theme::TEXT_FAINT));
    }
}

// ---------------- inspector ----------------

fn slider_row(ui: &mut egui::Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, suffix: &str, decimals: usize) -> egui::Response {
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(label).size(12.0).color(theme::TEXT_DIM)));
        let r = ui.add(egui::Slider::new(v, range).suffix(suffix).fixed_decimals(decimals));
        r
    })
    .inner
}

/// Edits on the selected clip: keep one undo step per gesture.
fn edit_clip(app: &mut App, ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui, &mut Clip, &Project) -> bool) {
    let Some(id) = app.selected else { return };
    let Some(mut c) = app.project.clip(id).cloned() else { return };
    let before = c.clone();
    let changed = f(ui, &mut c, &app.project);
    let interacting = ui.ctx().input(|i| i.pointer.any_down()) || ui.ctx().wants_keyboard_input();
    if changed || c != before {
        app.begin_gesture();
        let speed_changed = (c.speed - before.speed).abs() > 1e-9;
        if let Some(t) = app.project.clip_mut(id) {
            *t = c.clone();
            if speed_changed {
                t.speed = before.speed;
            }
        }
        if speed_changed {
            app.project.set_speed(id, c.speed);
        }
        app.project.pack_main();
    }
    if !interacting {
        app.end_gesture();
    }
}

fn adjust_controls(app: &mut App, ui: &mut egui::Ui) {
    edit_clip(app, ui, |ui, c, _| {
        let mut ch = false;
        section(ui, tt("Filter"));
        let mut fk = c.filter.map(|f| f.kind);
        egui::ComboBox::from_id_salt("filterkind").selected_text(fk.map(|f| f.name()).unwrap_or(tt("None"))).show_ui(ui, |ui| {
            ch |= ui.selectable_value(&mut fk, None, tt("None")).changed();
            for k in FilterKind::ALL {
                ch |= ui.selectable_value(&mut fk, Some(k), k.name()).changed();
            }
        });
        if ch {
            c.filter = fk.map(|kind| FilterSel { kind, intensity: c.filter.map(|f| f.intensity).unwrap_or(100.0) });
        }
        if let Some(f) = c.filter.as_mut() {
            slider_row(ui, tt("Strength"), &mut f.intensity, 0.0..=100.0, "", 0);
        }
        section(ui, tt("Adjust"));
        slider_row(ui, tt("Brightness"), &mut c.adjust.brightness, -50.0..=50.0, "", 0);
        slider_row(ui, tt("Contrast"), &mut c.adjust.contrast, -50.0..=50.0, "", 0);
        slider_row(ui, tt("Saturation"), &mut c.adjust.saturation, -50.0..=50.0, "", 0);
        slider_row(ui, tt("Temperature"), &mut c.adjust.temperature, -50.0..=50.0, "", 0);
        if ui.button(tt("Reset")).clicked() {
            c.adjust = Adjust::default();
            c.filter = None;
        }
        false
    });
}

/// Flipar spjalds eins og í PhotoCraft / VectorCraft (Properties | Layers): dökk rönd, sá virki
/// fær lit spjaldsins og rennur saman við það, hinir eru daufur texti. Skilar flipa sem smellt var á.
fn panel_tabs(ui: &mut egui::Ui, bar: Rect, labels: &[&str], selected: usize, salt: &str) -> Option<usize> {
    let p = ui.painter().clone();
    p.rect_filled(bar, 0.0, theme::PANEL_HEAD);
    let mut x = bar.left() + 4.0;
    let mut picked = None;
    let mut active_r = None;
    for (i, t) in labels.iter().enumerate() {
        let g = ui.fonts(|f| f.layout_no_wrap(tt_owned(t.to_string()), egui::FontId::proportional(12.5), Color32::WHITE));
        let r = Rect::from_min_size(pos2(x, bar.top() + 3.0), vec2(g.size().x + 24.0, bar.height() - 3.0));
        let resp = ui.interact(r, ui.id().with((salt, i)), Sense::click());
        let active = selected == i;
        if active {
            p.rect_filled(r, egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, theme::PANEL);
            active_r = Some(r);
        } else if resp.hovered() {
            p.rect_filled(r, egui::CornerRadius { nw: 3, ne: 3, sw: 0, se: 0 }, theme::PANEL.linear_multiply(0.5));
        }
        let col = if active { theme::TEXT_STRONG } else if resp.hovered() { theme::TEXT } else { theme::TEXT_DIM };
        p.galley(pos2(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, col);
        if resp.clicked() {
            picked = Some(i);
        }
        x = r.right() + 1.0;
    }
    // lína undir röndinni, nema undir virka flipanum (hann rennur saman við spjaldið)
    let y = bar.bottom() - 0.5;
    match active_r {
        Some(a) => {
            p.line_segment([pos2(bar.left(), y), pos2(a.left(), y)], Stroke::new(1.0, theme::LINE));
            p.line_segment([pos2(a.right(), y), pos2(bar.right(), y)], Stroke::new(1.0, theme::LINE));
        }
        None => {
            p.line_segment([pos2(bar.left(), y), pos2(bar.right(), y)], Stroke::new(1.0, theme::LINE));
        }
    }
    picked
}

fn inspector_tabs(app: &mut App, ui: &mut egui::Ui, tabs: &[&str]) {
    if app.insp_tab >= tabs.len() {
        app.insp_tab = 0;
    }
    let r = ui.max_rect();
    let bar = Rect::from_min_size(r.min, vec2(r.width(), 32.0));
    if let Some(i) = panel_tabs(ui, bar, tabs, app.insp_tab, "itab") {
        app.insp_tab = i;
    }
    ui.add_space(36.0);
}

fn inspector_body(app: &mut App, ui: &mut egui::Ui) {
    {
        {
            let sel = app.selected.and_then(|s| app.project.clip(s).cloned());
            let kind = sel.as_ref().map(|c| {
                let mk = c.media_id().and_then(|m| app.project.media(m)).map(|m| m.kind);
                let tk = app.project.track_of(c.id).map(|t| t.kind).unwrap_or(TrackKind::Main);
                (mk, tk)
            });
            let Some(c) = sel else {
                inspector_tabs(app, ui, &["Details"]);
                body(ui, |ui| project_details(app, ui));
                return;
            };
            match (&c.content, kind) {
                (Content::Media { .. }, Some((Some(MediaKind::Audio), _))) | (Content::Media { .. }, Some((_, TrackKind::Audio))) => {
                    inspector_tabs(app, ui, &["Basic", "Speed"]);
                    body(ui, |ui| match app.insp_tab {
                        0 => audio_basic(app, ui),
                        _ => speed_panel(app, ui),
                    });
                }
                (Content::Media { .. }, k) => {
                    let mk = k.and_then(|k| k.0);
                    let is_video = mk == Some(MediaKind::Video) && c.freeze.is_none();
                    let tabs: Vec<&str> = if is_video { vec!["Video", "Mask", "Audio", "Speed", "Adjust", "Transition"] } else { vec!["Video", "Mask", "Adjust", "Transition"] };
                    if let Some(want) = app.insp_goto.take() {
                        if let Some(i) = tabs.iter().position(|t| *t == want) {
                            app.insp_tab = i;
                        }
                    }
                    inspector_tabs(app, ui, &tabs);
                    let tab = tabs[app.insp_tab.min(tabs.len() - 1)];
                    body(ui, |ui| match tab {
                        "Video" => transform_panel(app, ui, true),
                        "Mask" => mask_panel(app, ui),
                        "Audio" => audio_basic(app, ui),
                        "Speed" => speed_panel(app, ui),
                        "Adjust" => adjust_controls(app, ui),
                        _ => transition_panel(app, ui),
                    });
                }
                (Content::Text(_), _) => {
                    inspector_tabs(app, ui, &["Text", "Basic"]);
                    body(ui, |ui| match app.insp_tab {
                        0 => text_panel(app, ui),
                        _ => transform_panel(app, ui, false),
                    });
                }
                (Content::Sticker { .. }, _) => {
                    inspector_tabs(app, ui, &["Sticker"]);
                    body(ui, |ui| {
                        sticker_panel(app, ui);
                        transform_panel(app, ui, false);
                    });
                }
                (Content::Effect { .. }, _) => {
                    inspector_tabs(app, ui, &["Effect"]);
                    body(ui, |ui| effect_panel(app, ui));
                }
            }
        }
    }
}

fn body(ui: &mut egui::Ui, f: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        egui::Frame::new().inner_margin(egui::Margin::symmetric(14, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            f(ui);
        });
    });
}

fn project_details(app: &mut App, ui: &mut egui::Ui) {
    section(ui, tt("Project"));
    let mut name = app.project.name.clone();
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Name")).size(12.0).color(theme::TEXT_DIM)));
        if ui.text_edit_singleline(&mut name).changed() {
            app.project.name = name.clone();
            app.export.settings.name = name.clone();
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Ratio")).size(12.0).color(theme::TEXT_DIM)));
        let cur = app.project.ratio;
        let custom = app.project.custom_size.is_some();
        let shown = if custom { tt("Custom size") } else { tt(RATIOS[cur].0) };
        egui::ComboBox::from_id_salt("ratio2").height(420.0).selected_text(shown).show_ui(ui, |ui| {
            for (i, (n, _)) in RATIOS.iter().enumerate() {
                if ui.selectable_label(!custom && cur == i, tt(n)).clicked() && (custom || cur != i) {
                    app.checkpoint();
                    app.project.ratio = i;
                    app.project.custom_size = None;
                    app.item_tex.clear();
                }
            }
            if ui.selectable_label(custom, tt("Custom size…")).clicked() && !custom {
                app.checkpoint();
                // byrjað á núverandi stærð, námundað að 8 dílum (t.d. 1920 × 1080)
                let (w, h) = crate::cutline::export::canvas_size(app.project.aspect(), 1080);
                let r8 = |v: u32| ((v + 4) / 8 * 8).max(16);
                app.project.custom_size = Some([r8(w), r8(h)]);
                app.item_tex.clear();
            }
        });
    });
    // Eigin stærð: breidd × hæð í dílum
    if let Some([w0, h0]) = app.project.custom_size {
        let (mut w, mut h) = (w0, h0);
        ui.horizontal(|ui| {
            ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Size")).size(12.0).color(theme::TEXT_DIM)));
            ui.add(egui::DragValue::new(&mut w).range(16..=8192).speed(2.0));
            ui.label(RichText::new("×").color(theme::TEXT_DIM));
            ui.add(egui::DragValue::new(&mut h).range(16..=8192).speed(2.0).suffix(" px"));
        })
        .response
        .on_hover_text(tt("Width × height of the video in pixels"));
        if (w, h) != (w0, h0) {
            app.begin_gesture();
            app.project.custom_size = Some([w, h]);
            app.item_tex.clear();
        }
        if !ui.ctx().input(|i| i.pointer.any_down()) && !ui.ctx().wants_keyboard_input() {
            app.end_gesture();
        }
    }
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Background")).size(12.0).color(theme::TEXT_DIM)));
        let mut c = app.project.background;
        if ui.color_edit_button_srgb(&mut c).changed() {
            app.begin_gesture();
            app.project.background = c;
        }
        if !ui.ctx().input(|i| i.pointer.any_down()) {
            app.end_gesture();
        }
    });
    let mut mag = app.project.main_magnet;
    if ui.checkbox(&mut mag, tt("Main track magnet (no gaps on the main track)")).changed() {
        app.checkpoint();
        app.project.main_magnet = mag;
        app.project.pack_main();
    }
    ui.checkbox(&mut app.snapping, tt("Auto snapping"));
    section(ui, tt("Information"));
    let info = [
        (tt("Length"), timecode(app.project.duration())),
        (tt("Media"), format!("{}", app.project.media.len())),
        (tt("Tracks"), format!("{}", app.project.tracks.len())),
        (tt("Clips"), format!("{}", app.project.tracks.iter().map(|t| t.clips.len()).sum::<usize>())),
    ];
    for (k, v) in info {
        ui.horizontal(|ui| {
            ui.add_sized([86.0, 20.0], egui::Label::new(RichText::new(k).size(12.0).color(theme::TEXT_DIM)));
            ui.label(RichText::new(v).size(12.0));
        });
    }
    ui.add_space(10.0);
    ui.label(RichText::new(tt("Select a clip on the timeline to edit it.")).size(11.0).color(theme::TEXT_FAINT));
}

fn transform_panel(app: &mut App, ui: &mut egui::Ui, media: bool) {
    edit_clip(app, ui, |ui, c, p| {
        if media {
            if let Some(m) = c.media_id().and_then(|id| p.media(id)) {
                ui.add_space(4.0);
                ui.label(RichText::new(&m.name).size(11.0).color(theme::TEXT_FAINT));
            }
        }
        section(ui, tt("Transform"));
        let mut scale = c.tf.scale * 100.0;
        if slider_row(ui, tt("Scale"), &mut scale, 10.0..=400.0, "%", 0).changed() {
            c.tf.scale = scale / 100.0;
        }
        let mut sw = c.tf.sx * 100.0;
        let mut sh = c.tf.sy * 100.0;
        ui.horizontal(|ui| {
            ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Stretch")).size(12.0).color(theme::TEXT_DIM)));
            ui.label(RichText::new(tt("W")).size(11.0).color(theme::TEXT_FAINT));
            if ui.add(egui::DragValue::new(&mut sw).speed(0.5).range(2.0..=2000.0).suffix("%").fixed_decimals(0)).changed() {
                c.tf.sx = sw / 100.0;
            }
            ui.label(RichText::new(tt("H")).size(11.0).color(theme::TEXT_FAINT));
            if ui.add(egui::DragValue::new(&mut sh).speed(0.5).range(2.0..=2000.0).suffix("%").fixed_decimals(0)).changed() {
                c.tf.sy = sh / 100.0;
            }
        })
        .response
        .on_hover_text(tt("Drag a corner in the player to resize; hold Shift to keep proportions"));
        let mut x = c.tf.x * 100.0 + 0.0;
        let mut y = -c.tf.y * 100.0 + 0.0;
        ui.horizontal(|ui| {
            ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Position")).size(12.0).color(theme::TEXT_DIM)));
            ui.label(RichText::new(tt("X")).size(11.0).color(theme::TEXT_FAINT));
            if ui.add(egui::DragValue::new(&mut x).speed(0.5).range(-200.0..=200.0).fixed_decimals(0)).changed() {
                c.tf.x = x / 100.0;
            }
            ui.label(RichText::new(tt("Y")).size(11.0).color(theme::TEXT_FAINT));
            if ui.add(egui::DragValue::new(&mut y).speed(0.5).range(-200.0..=200.0).fixed_decimals(0)).changed() {
                c.tf.y = -y / 100.0;
            }
        });
        slider_row(ui, tt("Rotate"), &mut c.tf.rotation, -180.0..=180.0, "°", 0);
        let mut op = c.tf.opacity * 100.0;
        if slider_row(ui, tt("Opacity"), &mut op, 0.0..=100.0, "%", 0).changed() {
            c.tf.opacity = op / 100.0;
        }
        ui.horizontal(|ui| {
            ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Mirror")).size(12.0).color(theme::TEXT_DIM)));
            ui.checkbox(&mut c.tf.mirror, "");
        });
        if ui.button(tt("Reset transform")).clicked() {
            c.tf = Transform::default();
        }
        false
    });
}

/// Maski: teiknaður með Bezier-penna í spilaranum, með mjúkri brún (feather).
fn mask_panel(app: &mut App, ui: &mut egui::Ui) {
    let Some(id) = app.selected else { return };
    // meðan þessi flipi er opinn teikna smellir í spilaranum maskann
    app.mask_edit = Some(id);
    let mask = app.project.clip(id).and_then(|c| c.mask.clone());
    section(ui, tt("Mask"));
    let help = match &mask {
        None => tt("Click in the picture to add points. Click and drag to make a curve. Click the first point to close the mask: only what is inside it is shown."),
        Some(m) if m.split.is_some() => tt("Compare: drag the line across the picture. This clip shows on one side of it and the clip below it on the timeline on the other. Drag the round handle to tilt the line."),
        Some(m) if !m.closed => tt("Keep clicking to add points (drag for a curve), or click on the line to add one in between. Click the first point to close the mask."),
        Some(_) => tt("Click on the line to add a point. Drag points or handles to change the shape. Shift + click selects several points to move together. Double-click a point: sharp corner / smooth curve. Right-click a point to remove it. Alt + drag a handle to break the curve."),
    };
    ui.label(RichText::new(help).size(11.0).color(theme::TEXT_DIM));
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tt("Start from")).size(12.0).color(theme::TEXT_DIM));
        if ui.button(tt("Rectangle")).clicked() {
            app.checkpoint();
            let keep = mask.as_ref().map(|m| (m.feather, m.invert)).unwrap_or((0.0, false));
            if let Some(c) = app.project.clip_mut(id) {
                c.mask = Some(Mask { feather: keep.0, invert: keep.1, ..Mask::rectangle() });
            }
            app.mask_point = None;
            app.mask_sel.clear();
        }
        if ui.button(tt("Ellipse")).clicked() {
            app.checkpoint();
            let keep = mask.as_ref().map(|m| (m.feather, m.invert)).unwrap_or((0.0, false));
            if let Some(c) = app.project.clip_mut(id) {
                c.mask = Some(Mask { feather: keep.0, invert: keep.1, ..Mask::ellipse() });
            }
            app.mask_point = None;
            app.mask_sel.clear();
        }
    });
    // Samanburðarmaski: lína sem er dregin yfir myndina (klippan öðrum megin, sú fyrir neðan hinum megin)
    ui.horizontal(|ui| {
        ui.label(RichText::new(tt("Or")).size(12.0).color(theme::TEXT_DIM));
        let on = mask.as_ref().map(|m| m.split.is_some()).unwrap_or(false);
        if ui
            .selectable_label(on, tt("Compare (split line)"))
            .on_hover_text(tt("A line across the picture: this clip on one side, the clip below it on the timeline on the other. Drag the line to wipe between them."))
            .clicked()
            && !on
        {
            app.checkpoint();
            let keep = mask.as_ref().map(|m| (m.feather, m.invert)).unwrap_or((0.0, false));
            if let Some(c) = app.project.clip_mut(id) {
                c.mask = Some(Mask { feather: keep.0, invert: keep.1, ..Mask::split() });
            }
            app.mask_point = None;
            app.mask_sel.clear();
        }
    });
    if app.project.tracks.iter().position(|t| t.clips.iter().any(|c| c.id == id)) == Some(0) && mask.as_ref().map(|m| m.split.is_some()).unwrap_or(false) {
        ui.label(RichText::new(tt("Tip: put this clip on an overlay track above another clip to compare the two.")).size(11.0).color(theme::DANGER));
    }
    let Some(_) = mask else { return };
    edit_clip(app, ui, |ui, c, _| {
        let Some(m) = c.mask.as_mut() else { return false };
        if let Some(mut s) = m.split {
            // staða og halli línunnar (líka hægt að draga í myndinni)
            let mut pos = s.pos[0] * 100.0;
            if slider_row(ui, tt("Position"), &mut pos, 0.0..=100.0, " %", 0).changed() {
                s.pos = [pos / 100.0, 0.5];
            }
            slider_row(ui, tt("Tilt"), &mut s.angle, -90.0..=90.0, "°", 0).on_hover_text(tt("0° = upright line, 90° = level line"));
            if Some(s) != m.split {
                m.split = Some(s);
                m.sync_split();
            }
        }
        slider_row(ui, tt("Feather"), &mut m.feather, 0.0..=300.0, " px", 0).on_hover_text(tt("Soft edge: how far the mask fades out"));
        ui.horizontal(|ui| {
            let (label, tip) = if m.split.is_some() {
                (tt("Swap sides"), tt("Show this clip on the other side of the line"))
            } else {
                (tt("Invert"), tt("Show everything except what is inside the mask"))
            };
            ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(label).size(12.0).color(theme::TEXT_DIM)));
            ui.checkbox(&mut m.invert, "").on_hover_text(tip);
        });
        ui.add_space(4.0);
        if m.split.is_none() {
            ui.label(RichText::new(format!("{} points{}", m.points.len(), if m.closed { "" } else { " — not closed yet" })).size(11.0).color(theme::TEXT_FAINT));
        }
        ui.add_space(4.0);
        if ui.button(tt("Remove mask")).clicked() {
            c.mask = None;
        }
        false
    });
}

fn audio_basic(app: &mut App, ui: &mut egui::Ui) {
    edit_clip(app, ui, |ui, c, p| {
        let has = c.media_id().and_then(|id| p.media(id)).map(|m| m.has_audio).unwrap_or(false);
        section(ui, tt("Sound"));
        if !has {
            ui.label(RichText::new(tt("This clip has no sound.")).size(11.0).color(theme::TEXT_FAINT));
            return false;
        }
        ui.checkbox(&mut c.muted, tt("Mute this clip"));
        ui.horizontal(|ui| {
            ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Volume")).size(12.0).color(theme::TEXT_DIM)));
            ui.add(egui::Slider::new(&mut c.volume_db, VOLUME_MIN_DB..=VOLUME_MAX_DB).suffix(" dB").step_by(0.1).fixed_decimals(1));
        });
        let max = (c.dur / 2.0) as f32;
        let mut fi = c.fade_in as f32;
        let mut fo = c.fade_out as f32;
        if slider_row(ui, tt("Fade in"), &mut fi, 0.0..=max.max(0.1), "s", 1).changed() {
            c.fade_in = fi as f64;
        }
        if slider_row(ui, tt("Fade out"), &mut fo, 0.0..=max.max(0.1), "s", 1).changed() {
            c.fade_out = fo as f64;
        }
        false
    });
}

fn speed_panel(app: &mut App, ui: &mut egui::Ui) {
    edit_clip(app, ui, |ui, c, _| {
        section(ui, tt("Speed"));
        ui.horizontal(|ui| {
            ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Speed")).size(12.0).color(theme::TEXT_DIM)));
            ui.add(egui::Slider::new(&mut c.speed, SPEED_MIN..=SPEED_MAX).logarithmic(true).suffix("x").fixed_decimals(1));
        });
        ui.horizontal_wrapped(|ui| {
            for s in [0.1, 0.2, 0.5, 1.0, 1.5, 2.0, 5.0, 10.0] {
                if ui.selectable_label((c.speed - s).abs() < 1e-6, format!("{s}x")).clicked() {
                    c.speed = s;
                }
            }
        });
        ui.add_space(4.0);
        let src = c.src_len();
        ui.label(RichText::new(crate::tf!("Lengd: {:.1} s → {:.1} s", "Length: {:.1}s → {:.1}s", src, src / c.speed)).size(11.0).color(theme::TEXT_FAINT));
        ui.label(RichText::new(tt("Pitch is kept when the speed changes.")).size(11.0).color(theme::TEXT_FAINT));
        false
    });
}

fn transition_panel(app: &mut App, ui: &mut egui::Ui) {
    let Some(id) = app.selected else { return };
    let first = app.project.tracks[0].clips.first().map(|c| c.id) == Some(id);
    let on_main = app.project.track_of(id).map(|t| t.kind == TrackKind::Main).unwrap_or(false);
    if !on_main || first {
        section(ui, tt("Transition"));
        ui.label(RichText::new(tt("Transitions go between two clips on the main track. Select the second clip of the pair.")).size(11.0).color(theme::TEXT_FAINT));
        return;
    }
    edit_clip(app, ui, |ui, c, _| {
        section(ui, tt("Transition into this clip"));
        let mut kind = c.transition_in.map(|t| t.kind);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut kind, None, tt("None"));
            ui.selectable_value(&mut kind, Some(TransitionKind::Dissolve), tt("Dissolve"));
            ui.selectable_value(&mut kind, Some(TransitionKind::BlackFade), tt("Black fade"));
        });
        let d = c.transition_in.map(|t| t.duration).unwrap_or(TRANSITION_DEFAULT);
        c.transition_in = kind.map(|k| Transition { kind: k, duration: d });
        if let Some(t) = c.transition_in.as_mut() {
            let mut dd = t.duration as f32;
            if slider_row(ui, tt("Duration"), &mut dd, 0.1..=(c.dur as f32 / 2.0).max(0.2), "s", 1).changed() {
                t.duration = dd as f64;
            }
        }
        false
    });
}

fn text_panel(app: &mut App, ui: &mut egui::Ui) {
    let mut open_captions = false;
    edit_clip(app, ui, |ui, c, _| {
        let Content::Text(s) = &mut c.content else { return false };
        section(ui, if s.caption { tt("Caption") } else { tt("Text") });
        ui.add(egui::TextEdit::multiline(&mut s.text).desired_rows(3).desired_width(f32::INFINITY));
        section(ui, tt("Style"));
        style_rows(ui, s, "text");
        if s.caption {
            ui.add_space(8.0);
            ui.label(RichText::new(tt("This only changes this caption.")).size(11.0).color(theme::TEXT_FAINT));
            if ui.button(tt("Change all captions…")).clicked() {
                open_captions = true;
            }
        }
        false
    });
    if open_captions {
        app.left_tab = LeftTab::Text;
        app.left_sub = 2;
    }
}

/// Font, size, colour, bold, outline and background rows for a text style.
fn style_rows(ui: &mut egui::Ui, s: &mut TextStyle, id: &str) {
    // fit the sliders into narrow panels (label 86 px + number box)
    let w = (ui.available_width() - 86.0 - 74.0).clamp(60.0, 150.0);
    ui.spacing_mut().slider_width = w;
    font_row(ui, &mut s.font, id);
    let mut size = s.size as f32;
    if slider_row(ui, tt("Font size"), &mut size, 4.0..=100.0, "", 0).changed() {
        s.size = size as u32;
    }
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Colour")).size(12.0).color(theme::TEXT_DIM)));
        let mut col = [s.color[0], s.color[1], s.color[2]];
        if ui.color_edit_button_srgb(&mut col).changed() {
            s.color = [col[0], col[1], col[2], s.color[3]];
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Bold")).size(12.0).color(theme::TEXT_DIM)));
        ui.checkbox(&mut s.bold, "");
    });
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Outline")).size(12.0).color(theme::TEXT_DIM)));
        ui.checkbox(&mut s.outline, "");
    });
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Background")).size(12.0).color(theme::TEXT_DIM)));
        ui.checkbox(&mut s.background, "").on_hover_text(tt("Dark box behind the text"));
    });
    // Orð fyrir orð: litaður kassi undir orðinu sem er sagt
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Highlight")).size(12.0).color(theme::TEXT_DIM)));
        ui.checkbox(&mut s.highlight, "").on_hover_text(tt("A coloured box moves under each word as it is said"));
        let mut col = [s.highlight_color[0], s.highlight_color[1], s.highlight_color[2]];
        if s.highlight && ui.color_edit_button_srgb(&mut col).on_hover_text(tt("Colour of the box")).changed() {
            s.highlight_color = [col[0], col[1], col[2], 255];
        }
    });
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("CAPITALS")).size(12.0).color(theme::TEXT_DIM)));
        ui.checkbox(&mut s.uppercase, "").on_hover_text(tt("Show the text in capital letters"));
    });
}

/// Choose a font: the common ones on this computer, or any font file.
fn font_row(ui: &mut egui::Ui, font: &mut String, id: &str) {
    ui.horizontal(|ui| {
        ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Font")).size(12.0).color(theme::TEXT_DIM)));
        let mut pick_file = false;
        egui::ComboBox::from_id_salt(("font", id)).width((ui.available_width() - 8.0).clamp(80.0, 150.0)).selected_text(tt_owned(raster::font_label(font))).show_ui(ui, |ui| {
            for n in raster::available_fonts() {
                let val = if n == "Default" { "" } else { n };
                if ui.selectable_label(font.as_str() == val, tt(n)).clicked() {
                    *font = val.to_string();
                }
            }
            ui.separator();
            if ui.button(tt("Font file…")).clicked() {
                pick_file = true;
            }
        });
        if pick_file {
            if let Some(p) = rfd::FileDialog::new().set_title(tt("Choose a font")).add_filter(tt("Fonts"), &["ttf", "otf", "ttc"]).pick_file() {
                *font = p.to_string_lossy().to_string();
            }
        }
    });
}

/// Text → Auto captions: make captions from speech, restyle them all, and edit each line.
fn captions_tab(app: &mut App, ui: &mut egui::Ui) {
    use crate::cutline::captions::{missing, LANGUAGES, MODELS};
    section(ui, tt("Auto captions"));
    ui.label(RichText::new(tt("Turns what is said in the video into captions on the timeline. Speech is recognised on this computer.")).size(11.0).color(theme::TEXT_DIM));
    ui.add_space(4.0);
    let running = app.captions.running.is_some();
    ui.add_enabled_ui(!running, |ui| {
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 22.0], egui::Label::new(RichText::new(tt("Language")).size(12.0).color(theme::TEXT_DIM)));
            egui::ComboBox::from_id_salt("cap_lang").width(140.0).selected_text(tt(LANGUAGES[app.captions.language].0)).show_ui(ui, |ui| {
                for (i, (n, _)) in LANGUAGES.iter().enumerate() {
                    // íslenska valin: íslenska líkanið valið með (það gerir langfæstar villur)
                    if ui.selectable_value(&mut app.captions.language, i, tt(n)).clicked() && i == 1 {
                        app.captions.quality = crate::cutline::captions::ICELANDIC;
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 22.0], egui::Label::new(RichText::new(tt("Accuracy")).size(12.0).color(theme::TEXT_DIM)));
            egui::ComboBox::from_id_salt("cap_q").width(140.0).selected_text(tt(MODELS[app.captions.quality].0)).show_ui(ui, |ui| {
                for (i, (n, _, _)) in MODELS.iter().enumerate() {
                    if ui.selectable_value(&mut app.captions.quality, i, tt(n)).clicked() && i == crate::cutline::captions::ICELANDIC {
                        app.captions.language = 1;
                    }
                }
            });
        });
        if app.captions.quality == crate::cutline::captions::ICELANDIC {
            ui.label(RichText::new(tt("Trained on Icelandic speech – far fewer mistakes in Icelandic (only understands Icelandic).")).size(11.0).color(theme::TEXT_FAINT));
            ui.label(RichText::new(tt(crate::cutline::captions::ICELANDIC_CREDIT)).size(10.0).color(theme::TEXT_FAINT));
        } else if app.captions.language == 1 {
            ui.label(RichText::new(tt("Tip: \"Icelandic – best\" understands Icelandic much better.")).size(11.0).color(theme::TEXT_FAINT));
        }
        // Útlit: heilar línur, eða fá orð í einu með lituðum kassa undir orðinu sem er sagt
        ui.horizontal(|ui| {
            ui.add_sized([70.0, 22.0], egui::Label::new(RichText::new(tt("Look")).size(12.0).color(theme::TEXT_DIM)));
            egui::ComboBox::from_id_salt("cap_look").width(140.0).selected_text(tt(crate::cutline::captions::LOOKS[app.captions.look])).show_ui(ui, |ui| {
                for (i, n) in crate::cutline::captions::LOOKS.iter().enumerate() {
                    ui.selectable_value(&mut app.captions.look, i, tt(n));
                }
            });
        });
        if app.captions.look == 1 {
            ui.horizontal(|ui| {
                ui.add_sized([70.0, 22.0], egui::Label::new(RichText::new(tt("Words")).size(12.0).color(theme::TEXT_DIM)));
                ui.add(egui::Slider::new(&mut app.captions.words_per_caption, 1..=6).show_value(false));
            });
            // talan undir stikunni (komst ekki fyrir við hliðina á henni)
            ui.horizontal(|ui| {
                ui.add_space(78.0);
                ui.add(egui::DragValue::new(&mut app.captions.words_per_caption).range(1..=6).suffix(tt(" per caption")));
            });
            ui.label(RichText::new(tt("Short captions in CAPITALS; a coloured box moves under each word as it is said.")).size(11.0).color(theme::TEXT_FAINT));
        }
    });
    let need = missing(&app.data_dir, app.captions.quality);
    if !need.is_empty() && !running {
        ui.label(RichText::new(crate::tf!("Í fyrsta skipti er sótt: {}.", "The first time, this downloads {}.", need.join(tt(" and ")))).size(11.0).color(theme::TEXT_FAINT));
    }
    let target = match app.selected.and_then(|s| app.project.clip(s)) {
        Some(c) if c.media_id().and_then(|m| app.project.media(m)).map(|m| m.has_audio).unwrap_or(false) => tt("the selected clip"),
        _ => tt("the whole timeline"),
    };
    ui.add_space(4.0);
    if running {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(&app.captions.status).size(12.0));
        });
        ui.add(egui::ProgressBar::new(app.captions.progress).desired_width(ui.available_width()).show_percentage());
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    } else if accent_button(ui, tt("Create captions"), vec2(ui.available_width().min(220.0), 30.0)).on_hover_text(crate::tf!("Hlusta á {target}", "Listen to {target}")).clicked() {
        app.start_captions();
    } else {
        ui.label(RichText::new(crate::tf!("Hlustar á {target}.", "Listens to {target}.")).size(11.0).color(theme::TEXT_FAINT));
    }
    if let Some(e) = &app.captions.error {
        ui.label(RichText::new(e).size(11.0).color(theme::DANGER));
    }

    let ids = app.caption_ids();
    if ids.is_empty() {
        return;
    }
    // ---- the look of all captions ----
    section(ui, tt("Style of all captions"));
    let (mut style, tf) = app.caption_template();
    let before = style.clone();
    let mut y = tf.y;
    style_rows(ui, &mut style, "captions");
    let mut pos = ((0.5 - y) * 100.0).clamp(0.0, 100.0);
    if slider_row(ui, tt("Height"), &mut pos, 0.0..=100.0, "%", 0).on_hover_text(tt("0% = bottom edge, 100% = top edge")).changed() {
        y = 0.5 - pos / 100.0;
    }
    if style != before || (y - tf.y).abs() > 1e-6 {
        app.begin_gesture();
        style.caption = true;
        app.restyle_captions(&style, y);
    }
    if !ui.ctx().input(|i| i.pointer.any_down()) && !ui.ctx().wants_keyboard_input() {
        app.end_gesture();
    }

    // ---- every line, to rewrite ----
    section(ui, &crate::tf!("Myndatextar ({})", "Captions ({})", ids.len()));
    ui.label(RichText::new(tt("Click a time to jump there. Type to fix the words.")).size(11.0).color(theme::TEXT_FAINT));
    let mut remove = None;
    for id in ids {
        let Some(c) = app.project.clip(id).cloned() else { continue };
        let Content::Text(s) = &c.content else { continue };
        let mut text = s.text.clone();
        let selected = app.selected == Some(id);
        ui.horizontal(|ui| {
            let t = timecode(c.start);
            let short = t.get(3..11).unwrap_or(&t).to_string();
            let tr = ui.add(egui::Button::new(RichText::new(short).size(10.5).monospace().color(if selected { theme::ACCENT } else { theme::TEXT_DIM })).frame(false));
            if tr.on_hover_text(tt("Go to this caption")).clicked() {
                app.seek(c.start + 0.01);
                app.selected = Some(id);
                app.insp_tab = 0;
            }
            let w = (ui.available_width() - 26.0).max(60.0);
            let r = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(1).desired_width(w).font(egui::FontId::proportional(12.0)));
            if r.gained_focus() {
                app.selected = Some(id);
                app.seek(c.start + 0.01);
            }
            if ui.add(egui::Button::new(RichText::new("×").size(15.0)).frame(false)).on_hover_text(tt("Remove this caption")).clicked() {
                remove = Some(id);
            }
        });
        if text != s.text {
            app.begin_gesture();
            if let Some(Content::Text(t)) = app.project.clip_mut(id).map(|c| &mut c.content) {
                t.text = text;
            }
        }
    }
    if let Some(id) = remove {
        app.selected = Some(id);
        app.delete_selected();
    }
    ui.add_space(8.0);
    if ui.button(tt("Remove all captions")).clicked() {
        app.remove_captions();
    }
    ui.add_space(12.0);
}

fn sticker_panel(app: &mut App, ui: &mut egui::Ui) {
    edit_clip(app, ui, |ui, c, _| {
        let Content::Sticker { shape, color } = &mut c.content else { return false };
        section(ui, tt("Sticker"));
        egui::ComboBox::from_id_salt("shape").selected_text(shape.name()).show_ui(ui, |ui| {
            for s in StickerShape::ALL {
                ui.selectable_value(shape, s, s.name());
            }
        });
        ui.horizontal(|ui| {
            ui.add_sized([86.0, 22.0], egui::Label::new(RichText::new(tt("Colour")).size(12.0).color(theme::TEXT_DIM)));
            let mut col = [color[0], color[1], color[2]];
            if ui.color_edit_button_srgb(&mut col).changed() {
                *color = [col[0], col[1], col[2], 255];
            }
        });
        false
    });
}

fn effect_panel(app: &mut App, ui: &mut egui::Ui) {
    edit_clip(app, ui, |ui, c, _| {
        let Content::Effect { kind, intensity } = &mut c.content else { return false };
        section(ui, tt("Effect"));
        egui::ComboBox::from_id_salt("effk").selected_text(kind.name()).show_ui(ui, |ui| {
            for k in EffectKind::ALL {
                ui.selectable_value(kind, k, k.name());
            }
        });
        slider_row(ui, tt("Strength"), intensity, 0.0..=100.0, "", 0);
        ui.label(RichText::new(tt("Effects change everything under them while they're on the timeline.")).size(11.0).color(theme::TEXT_FAINT));
        false
    });
}

// ---------------- export ----------------

pub fn export_window(app: &mut App, ctx: &egui::Context) {
    if !app.export.open {
        return;
    }
    let mut open = true;
    egui::Window::new(tt("Export"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .default_width(440.0)
        .show(ctx, |ui| {
            let running = app.export.running.is_some();
            let custom_size = app.project.custom_size;
            ui.add_enabled_ui(!running, |ui| {
                let s = &mut app.export.settings;
                egui::Grid::new("exp").num_columns(2).spacing([16.0, 10.0]).show(ui, |ui| {
                    ui.label(RichText::new(tt("Name")).color(theme::TEXT_DIM));
                    ui.add(egui::TextEdit::singleline(&mut s.name).desired_width(260.0));
                    ui.end_row();
                    ui.label(RichText::new(tt("Export to")).color(theme::TEXT_DIM));
                    ui.horizontal(|ui| {
                        let f = s.folder.to_string_lossy().to_string();
                        let short = if f.chars().count() > 30 { format!("…{}", f.chars().rev().take(28).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { f };
                        ui.label(RichText::new(short).size(11.0));
                        if ui.button(tt("Browse")).clicked() {
                            if let Some(d) = rfd::FileDialog::new().set_directory(&s.folder).pick_folder() {
                                s.folder = d;
                            }
                        }
                    });
                    ui.end_row();
                    // mp4 / mov: a video; mp3 / wav: only the sound of the timeline
                    ui.label(RichText::new(tt("Format")).color(theme::TEXT_DIM));
                    ui.horizontal(|ui| {
                        for c in crate::cutline::export::Container::ALL {
                            let r = ui.selectable_value(&mut s.container, c, c.ext());
                            if c.audio_only() {
                                r.on_hover_text(crate::i18n::t("Bara hljóðið af tímalínunni, engin mynd", "Only the timeline's sound, no picture"));
                            }
                        }
                    });
                    ui.end_row();
                    // the picture settings don't apply to a sound file
                    let video = !s.container.audio_only();
                    ui.label(RichText::new(tt("Resolution")).color(theme::TEXT_DIM));
                    ui.add_enabled_ui(video, |ui| {
                        if let Some([w, h]) = custom_size {
                            ui.label(crate::tf!("{w} × {h} px (eigin stærð)", "{w} × {h} px (custom size)"));
                        } else {
                            egui::ComboBox::from_id_salt("res").selected_text(res_name(s.resolution)).show_ui(ui, |ui| {
                                for r in [480, 720, 1080, 1440, 2160] {
                                    ui.selectable_value(&mut s.resolution, r, res_name(r));
                                }
                            });
                        }
                    });
                    ui.end_row();
                    ui.label(RichText::new(tt("Bit rate")).color(theme::TEXT_DIM));
                    ui.add_enabled_ui(video, |ui| {
                        egui::ComboBox::from_id_salt("q").selected_text(tt(["Lower", "Recommended", "Higher"][s.quality as usize])).show_ui(ui, |ui| {
                            for (i, n) in [tt("Lower"), tt("Recommended"), tt("Higher")].iter().enumerate() {
                                ui.selectable_value(&mut s.quality, i as u8, *n);
                            }
                        });
                    });
                    ui.end_row();
                    ui.label(RichText::new(tt("Codec")).color(theme::TEXT_DIM));
                    ui.add_enabled_ui(video, |ui| {
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut s.hevc, false, tt("H.264"));
                            ui.selectable_value(&mut s.hevc, true, tt("HEVC"));
                        });
                    });
                    ui.end_row();
                    ui.label(RichText::new(tt("Frame rate")).color(theme::TEXT_DIM));
                    ui.add_enabled_ui(video, |ui| {
                        egui::ComboBox::from_id_salt("fps").selected_text(format!("{}fps", s.fps)).show_ui(ui, |ui| {
                            for f in [24, 25, 30, 50, 60] {
                                ui.selectable_value(&mut s.fps, f, format!("{f}fps"));
                            }
                        });
                    });
                    ui.end_row();
                });
            });
            ui.add_space(6.0);
            // skjákortið (sama stilling og í Stillingum)
            crate::hw::ui_toggle(ui, crate::cutline::media::tool("ffmpeg").as_deref());
            ui.add_space(4.0);
            let (w, h) = crate::cutline::export::output_size(&app.project, app.export.settings.resolution);
            let summary = match app.export.settings.container {
                c if c.audio_only() => format!("{} · {}", c.ext(), timecode(app.project.duration())),
                _ => format!("{w}×{h} · {}", timecode(app.project.duration())),
            };
            ui.label(RichText::new(summary).size(11.0).color(theme::TEXT_FAINT));
            if !app.ffmpeg_ok {
                ui.label(RichText::new(tt("FFmpeg isn't installed on this computer, so videos can't be written.")).color(theme::DANGER));
            }
            ui.add_space(6.0);
            if running {
                ui.add(egui::ProgressBar::new(app.export.progress).show_percentage().fill(theme::ACCENT));
            }
            match &app.export.result {
                Some(Ok(p)) => {
                    ui.label(RichText::new(tt("Export finished")).color(theme::ACCENT));
                    ui.label(RichText::new(p.to_string_lossy()).size(11.0));
                    let p = p.clone();
                    if ui.button(tt("Show in folder")).clicked() {
                        #[cfg(windows)]
                        {
                            let _ = std::process::Command::new("explorer").arg(format!("/select,{}", p.to_string_lossy())).spawn();
                        }
                        #[cfg(not(windows))]
                        {
                            if let Some(d) = p.parent() {
                                let _ = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" }).arg(d).spawn();
                            }
                        }
                    }
                }
                Some(Err(e)) => {
                    ui.label(RichText::new(tt("Export failed")).color(theme::DANGER));
                    ui.label(RichText::new(e).size(11.0));
                }
                None => {}
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if !running && accent_button(ui, tt("Export"), vec2(100.0, 30.0)).clicked() {
                    // ffmpeg may have been set up (Settings) after the editor opened: look again
                    app.ffmpeg_ok = crate::cutline::media::tool("ffmpeg").is_some();
                    let started = if app.ffmpeg_ok {
                        crate::cutline::export::start(&app.project, &app.export.settings)
                    } else {
                        Err(tt("FFmpeg wasn't found, so the video can't be written. Choose the ffmpeg folder in Settings.").to_string())
                    };
                    match started {
                        Ok(rx) => {
                            app.export.running = Some(rx);
                            app.export.progress = 0.0;
                            app.export.result = None;
                        }
                        Err(e) => app.export.result = Some(Err(e)),
                    }
                }
                if running {
                    ui.spinner();
                    ui.label(tt("Exporting…"));
                }
            });
        });
    if !open && app.export.running.is_none() {
        app.export.open = false;
    }
}

fn res_name(r: u32) -> &'static str {
    match r {
        480 => "480p",
        720 => "720p",
        1080 => "1080p",
        1440 => "2K",
        _ => "4K",
    }
}

pub fn media_drag_ghost(app: &mut App, ctx: &egui::Context) {
    let Some(mid) = app.media_drag else { return };
    if let Some(p) = ctx.pointer_latest_pos() {
        let name = app.project.media(mid).map(|m| m.name.clone()).unwrap_or_default();
        egui::Area::new(egui::Id::new("ghost")).fixed_pos(p + vec2(12.0, 8.0)).order(egui::Order::Tooltip).show(ctx, |ui| {
            egui::Frame::new().fill(theme::BUTTON).corner_radius(4).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                ui.label(RichText::new(name).size(11.0));
            });
        });
    }
    if !ctx.input(|i| i.pointer.primary_down()) {
        app.media_drag = None;
    }
}


// ---------------------------------------------------------------- Vefmyndbönd

/// Vefmyndbönd: líma slóð (YouTube, TikTok …) og sækja myndbandið í opnu möppuna í safninu.
fn web_tab(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context) {
    use crate::i18n::t;
    use crate::webdl::{Status, QUALITIES};
    let w = ui.available_width();
    ui.label(RichText::new(t(
        "Límdu slóð á myndband, t.d. af YouTube, TikTok, Vimeo, Instagram eða Facebook. Það er sótt í möppuna sem er opin í safninu.",
        "Paste a link to a video, e.g. from YouTube, TikTok, Vimeo, Instagram or Facebook. It is saved in the folder that is open in the library.",
    )).size(11.5).color(theme::TEXT_DIM));
    ui.add_space(6.0);
    let edit = egui::TextEdit::multiline(&mut app.web.url)
        .id_salt("web_url")
        .hint_text("https://www.youtube.com/watch?v=…")
        .desired_rows(2)
        .desired_width(w);
    let resp = ui.add(edit);
    let enter = resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
    if enter {
        // Enter sækir (Shift+Enter = ný lína fyrir fleiri slóðir)
        app.web.url = app.web.url.trim_end_matches(['\n', '\r']).to_string();
    }
    let n_urls = crate::webdl::urls_in(&app.web.url).len();
    let dir = app.default_dir.clone().filter(|d| d.is_dir());

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(t("Gæði:", "Quality:")).size(11.5).color(theme::TEXT_DIM));
        let cur = QUALITIES[app.web.quality.min(QUALITIES.len() - 1)];
        egui::ComboBox::from_id_salt("web_quality").selected_text(t(cur.0, cur.1)).width(w - 60.0).show_ui(ui, |ui| {
            for (i, q) in QUALITIES.iter().enumerate() {
                ui.selectable_value(&mut app.web.quality, i, t(q.0, q.1));
            }
        });
    });
    ui.add_space(4.0);
    // Mappan sem myndbandið fer í
    let folder_txt = match &dir {
        Some(d) => crate::tf!("Þú velur möppu þegar þú smellir á Sækja (byrjar í {}).", "You choose the folder when you click Download (starting in {}).", d.display()),
        None => t("Þú velur möppu þegar þú smellir á Sækja.", "You choose the folder when you click Download.").to_string(),
    };
    ui.label(RichText::new(folder_txt).size(11.0).color(theme::TEXT_FAINT));
    ui.add_space(6.0);
    let can = n_urls > 0;
    let label = if n_urls > 1 { crate::tf!("⬇  Sækja {n_urls} myndbönd", "⬇  Download {n_urls} videos") } else { t("⬇  Sækja", "⬇  Download").to_string() };
    let (r, bresp) = ui.allocate_exact_size(vec2(w, 32.0), if can { Sense::click() } else { Sense::hover() });
    let fill = if !can { theme::BUTTON } else if bresp.hovered() { theme::ACCENT_HOVER } else { theme::ACCENT };
    ui.painter().rect_filled(r, 4.0, fill);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(13.5), if can { theme::ON_ACCENT } else { theme::TEXT_FAINT });
    let bresp = if !can && n_urls == 0 && !app.web.url.trim().is_empty() {
        bresp.on_hover_text(t("Þetta er ekki vefslóð (á að byrja á https://)", "That isn't a web link (it should start with https://)"))
    } else {
        bresp
    };
    if can && (bresp.clicked() || enter) {
        // Spurt hvar myndbandið á að vistast (byrjar í möppunni sem er opin í safninu)
        let mut d = rfd::FileDialog::new().set_title(t("Hvar á að vista myndbandið?", "Where should the video be saved?"));
        if let Some(start) = dir.clone() {
            d = d.set_directory(start);
        }
        if let Some(chosen) = d.pick_folder() {
            app.web.start(ctx, chosen);
        }
    }

    // Listi yfir það sem er verið að sækja eða var sótt
    if !app.web.jobs.is_empty() {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(t("Niðurhal", "Downloads")).size(13.0).color(theme::TEXT_STRONG).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if app.web.jobs.iter().any(|j| !j.active()) && ui.small_button(t("Hreinsa lokið", "Clear finished")).clicked() {
                    app.web.clear_finished();
                }
            });
        });
        ui.add_space(2.0);
    }
    let mut cancel = None;
    let mut remove = None;
    let mut retry = None;
    let mut place = None;
    for j in &app.web.jobs {
        egui::Frame::new().fill(theme::CARD).corner_radius(6).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let name = if j.title.is_empty() { j.url.clone() } else { j.title.clone() };
            ui.add(egui::Label::new(RichText::new(name).size(12.0).color(theme::TEXT)).truncate()).on_hover_text(&j.url);
            match &j.status {
                Status::Waiting => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(t("Bíður…", "Waiting…")).size(11.0).color(theme::TEXT_DIM));
                    });
                }
                Status::Running | Status::Finishing => {
                    let finishing = j.status == Status::Finishing;
                    ui.add(egui::ProgressBar::new(if finishing { 1.0 } else { j.progress }).desired_height(6.0).fill(theme::ACCENT));
                    ui.horizontal(|ui| {
                        let txt = if finishing {
                            t("Set saman mynd og hljóð…", "Joining picture and sound…").to_string()
                        } else {
                            let what = if j.quality == 3 { t("Hljóð", "Sound") } else if j.part == 0 { t("Mynd", "Picture") } else { t("Hljóð", "Sound") };
                            let mut s = format!("{what} {:.0}%", j.progress * 100.0);
                            if !j.speed.is_empty() {
                                s.push_str(&format!(" · {}", j.speed));
                            }
                            if !j.eta.is_empty() {
                                s.push_str(&crate::tf!(" · {} eftir", " · {} left", j.eta));
                            }
                            s
                        };
                        ui.label(RichText::new(txt).size(11.0).color(theme::TEXT_DIM));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(t("Hætta við", "Cancel")).clicked() {
                                cancel = Some(j.id);
                            }
                        });
                    });
                }
                Status::Done(p) => {
                    ui.label(RichText::new(crate::tf!("✔ Sótt: {}", "✔ Downloaded: {}", p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())).size(11.0).color(theme::WAVE));
                    ui.horizontal(|ui| {
                        if ui.small_button(t("✂ Setja á tímalínuna", "✂ Add to timeline")).clicked() {
                            place = Some(p.clone());
                        }
                        if ui.small_button(crate::tf!("Sýna í {}", "Show in {}", crate::browser::file_manager())).clicked() {
                            crate::media::reveal_in_system(p);
                        }
                        if ui.small_button("✕").on_hover_text(t("Taka af listanum", "Remove from the list")).clicked() {
                            remove = Some(j.id);
                        }
                    });
                }
                Status::Failed(e) => {
                    ui.label(RichText::new(format!("⚠ {e}")).size(11.0).color(theme::DANGER));
                    ui.horizontal(|ui| {
                        if ui.small_button(t("Reyna aftur", "Try again")).clicked() {
                            retry = Some(j.id);
                        }
                        if ui.small_button("✕").on_hover_text(t("Taka af listanum", "Remove from the list")).clicked() {
                            remove = Some(j.id);
                        }
                    });
                }
                Status::Cancelled => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("Hætt við", "Cancelled")).size(11.0).color(theme::TEXT_FAINT));
                        if ui.small_button("✕").on_hover_text(t("Taka af listanum", "Remove from the list")).clicked() {
                            remove = Some(j.id);
                        }
                    });
                }
            }
        });
        ui.add_space(4.0);
    }
    if let Some(id) = cancel {
        app.web.cancel(id);
    }
    if let Some(id) = remove {
        app.web.remove(id);
    }
    if let Some(id) = retry {
        app.web.retry(ctx, id);
    }
    if let Some(p) = place {
        app.import_and_place(vec![p]);
    }

    ui.add_space(10.0);
    ui.label(RichText::new(app.web.tool_note()).size(10.0).color(theme::TEXT_FAINT));
    ui.label(RichText::new(t(
        "Sæktu aðeins efni sem þú eða vinnustaðurinn hefur leyfi til að nota.",
        "Only download material that you or your workplace has permission to use.",
    )).size(10.0).color(theme::TEXT_FAINT));
}