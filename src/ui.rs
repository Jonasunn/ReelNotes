//! Teikning viðmótsins: valmynd, safn, myndflötur, tímalína og athugasemdir.

use crate::app::*;
use crate::i18n::{t, Lang};
use crate::tf;
use crate::egui;
use crate::media::Tools;
use crate::review::{new_id, now_secs, Stroke, Tool, REVIEW_DIR_NAME};
use crate::settings::{PlayMode, TextSize, TimeDisplay};
use egui::{
    Align2, Color32, CornerRadius, FontId, Key, Pos2, Rect, RichText, Sense, Stroke as Line, StrokeKind,
    Vec2,
};
use std::collections::HashSet;
use std::time::{Duration, Instant};

pub fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::ThemePreference::Dark);
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(0x0F, 0x10, 0x12);
    v.faint_bg_color = PANEL_2;
    v.selection.bg_fill = HIGHLIGHT;
    v.selection.stroke = Line::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = Color32::from_rgb(0xC4, 0xC7, 0xCE);
    v.window_stroke = Line::new(1.0_f32, BORDER);
    v.widgets.noninteractive.bg_stroke = Line::new(1.0_f32, Color32::from_rgb(0x24, 0x25, 0x27));
    v.widgets.inactive.weak_bg_fill = PANEL_2;
    v.widgets.inactive.bg_fill = PANEL_2;
    v.widgets.hovered.weak_bg_fill = BORDER;
    v.widgets.hovered.bg_fill = BORDER;
    v.widgets.active.weak_bg_fill = HIGHLIGHT;
    v.widgets.active.bg_fill = HIGHLIGHT;
    v.window_corner_radius = CornerRadius::same(10);
    ctx.set_visuals(v);
    // tvísmellur eins og í Windows: seinni smellurinn má koma allt að hálfri sekúndu síðar
    ctx.options_mut(|o| o.input_options.max_double_click_delay = 0.5);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        s.spacing.button_padding = Vec2::new(8.0, 4.0);
    });
}

pub fn draw(app: &mut RynirApp, ctx: &egui::Context) {
    egui::TopBottomPanel::top("menu")
        .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin::symmetric(8, 5)))
        .show(ctx, |ui| ui_menu(app, ui, ctx));

    egui::TopBottomPanel::bottom("status")
        .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin::symmetric(10, 4)))
        .show(ctx, |ui| ui_status(app, ui));

    // Aðeins spurt um nafn í fyrsta skipti sem forritið er keyrt.
    let welcome = !app.settings.first_run_done && app.player.is_none();

    if app.settings.show_library && !app.fullscreen && !welcome {
        // Nánar-sýnin (tafla eins og „Details“ í Explorer) er breiðari og man sína eigin breidd.
        let (id, width, range) = if app.settings.lib_details { ("library_details", 560.0, 300.0..=1000.0) } else { ("library", 290.0, 200.0..=480.0) };
        egui::SidePanel::left(id)
            .default_width(width)
            .width_range(range)
            .frame(egui::Frame::default().fill(PANEL).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ctx, |ui| crate::browser::ui_library(app, ui, ctx));
    }
    // flipi viðbótar: hann fær allt svæðið hægra megin við safnið (eins og klippiflipinn)
    let plugin_tab = app.main_tab == MainTab::Plugin && !welcome;
    let editing = (app.main_tab == MainTab::Edit && !welcome) || plugin_tab;
    if app.settings.show_notes && !app.fullscreen && !welcome && !editing {
        egui::SidePanel::right("notes")
            .default_width(340.0)
            .width_range(260.0..=560.0)
            .frame(egui::Frame::default().fill(PANEL).inner_margin(egui::Margin::symmetric(10, 4)))
            .show(ctx, |ui| crate::panels::ui_notes(app, ui));
    }
    if !welcome && !app.fullscreen {
        egui::TopBottomPanel::top("tabs")
            .frame(egui::Frame::default().fill(BG).inner_margin(egui::Margin { left: 8, right: 8, top: 5, bottom: 0 }))
            .show(ctx, |ui| ui_tabs(app, ui));
    }
    if app.player.is_some() && !editing {
        egui::TopBottomPanel::bottom("transport")
            .frame(egui::Frame::default().fill(PANEL).inner_margin(egui::Margin::symmetric(8, 6)))
            .show(ctx, |ui| ui_transport(app, ui));
        egui::TopBottomPanel::top("toolbar")
            .frame(egui::Frame::default().fill(PANEL).inner_margin(egui::Margin::symmetric(8, 4)))
            .show(ctx, |ui| ui_toolbar(app, ui));
    }
    egui::CentralPanel::default()
        .frame(egui::Frame::default().fill(VIEWER_BG))
        .show(ctx, |ui| {
            if welcome {
                ui_welcome(app, ui, ctx);
            } else if plugin_tab {
                app.plugin_tab_ui(ui);
            } else if editing {
                // Myndband dregið úr safninu: á tímalínuna = þangað sem því er sleppt (tímalínan
                // tekur það fyrst); annars staðar í klippiflipanum = aftast á tímalínuna.
                let area = ui.max_rect();
                let dropped_here = ctx.input(|i| i.pointer.any_released() && i.pointer.latest_pos().map(|p| area.contains(p)).unwrap_or(false));
                app.editor_mut().ui(ui);
                if dropped_here {
                    if let Some(d) = egui::DragAndDrop::take_payload::<crate::edit::LibDrag>(ctx) {
                        app.add_to_editor(vec![d.0.clone()]);
                    }
                }
            } else if app.player.is_some() {
                ui_viewer(app, ui);
            } else {
                ui_empty(app, ui);
            }
        });

    if app.show_settings {
        ui_settings(app, ctx);
    }
    if app.show_help {
        ui_help(app, ctx);
    }
    if app.plugins.open {
        ui_plugins(app, ctx);
    }
    crate::compress_ui::ui_dialog(app, ctx);
    ui_delete_confirm(app, ctx);
    ui_delete_many(app, ctx);
    ui_new_folder(app, ctx);
    app.show_preview(ctx);
    crate::browser::drag_ghost(app, ctx);
    ui_updates(app, ctx);
    crate::panels::ui_toasts(app, ctx);
}

/// „Ný mappa“: nafn á nýju möppunni.
fn ui_new_folder(app: &mut RynirApp, ctx: &egui::Context) {
    let Some(parent) = app.new_folder_in.clone() else { return };
    let mut create = false;
    let mut cancel = false;
    egui::Modal::new(egui::Id::new("new_folder")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(t("Ný mappa", "New folder"));
        ui.label(RichText::new(crate::tf!("Í {}", "In {}", parent.display())).small().color(TEXT_DIM));
        ui.add_space(6.0);
        let r = ui.add(egui::TextEdit::singleline(&mut app.new_folder_name).desired_width(f32::INFINITY));
        // nafnið valið í byrjun svo það megi skrifa beint yfir það
        let first_id = egui::Id::new("new_folder_focused");
        if !ui.data(|d| d.get_temp::<bool>(first_id).unwrap_or(false)) {
            r.request_focus();
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(app.new_folder_name.chars().count()));
                st.cursor.set_char_range(Some(all));
                st.store(ui.ctx(), r.id);
            }
            ui.data_mut(|d| d.insert_temp(first_id, true));
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            create = true;
        }
        if let Some(e) = &app.new_folder_error {
            ui.label(RichText::new(e).small().color(OPEN_RED));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add(egui::Button::new(RichText::new(t("Búa til", "Create")).color(Color32::WHITE)).fill(HIGHLIGHT)).clicked() {
                create = true;
            }
            if ui.button(t("Hætta við", "Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                cancel = true;
            }
        });
    });
    if create && app.create_new_folder(ctx) {
        ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("new_folder_focused")));
    }
    if cancel {
        app.new_folder_in = None;
        app.new_folder_error = None;
        ctx.data_mut(|d| d.remove::<bool>(egui::Id::new("new_folder_focused")));
    }
}

/// „Eyða myndbandi?“ – staðfesting áður en skrá er eytt.
fn ui_delete_confirm(app: &mut RynirApp, ctx: &egui::Context) {
    let Some(path) = app.delete_confirm.clone() else { return };
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let permanent = crate::trash::is_network(&path);
    let notes = crate::review::review_file_for(&path).is_file();
    let mut choice: Option<bool> = None;
    egui::Modal::new(egui::Id::new("delete_confirm")).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.heading(crate::tf!("Eyða {name}?", "Delete {name}?"));
        ui.add_space(6.0);
        ui.label(RichText::new(path.display().to_string()).small().color(TEXT_DIM));
        ui.add_space(6.0);
        if permanent {
            ui.label(
                RichText::new(t(
                    "Skráin er á netdrifi, sem hefur enga ruslafötu: henni verður eytt varanlega og það er ekki hægt að afturkalla. Hún hverfur líka hjá öllum hinum.",
                    "The file is on a network drive, which has no Recycle Bin: it will be deleted permanently and this can't be undone. It disappears for everyone else too.",
                ))
                .color(OPEN_RED),
            );
        } else {
            ui.label(t(
                "Skráin fer í ruslafötuna, svo hægt er að sækja hana þangað aftur.",
                "The file goes to the Recycle Bin, so it can be restored from there.",
            ));
        }
        if notes {
            ui.label(RichText::new(t("Athugasemdir og teikningar við myndbandið fara með.", "Its notes and drawings go with it.")).small().color(TEXT_DIM));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let label = if permanent { t("Eyða varanlega", "Delete permanently") } else { t("Eyða", "Delete") };
            let b = egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(Color32::from_rgb(0xC6, 0x3B, 0x34));
            // Enter staðfestir (eins og í Explorer): Delete og svo Enter
            if ui.add(b).on_hover_text("Enter").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                choice = Some(true);
            }
            if ui.button(t("Hætta við", "Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                choice = Some(false);
            }
        });
    });
    match choice {
        Some(true) => {
            app.delete_confirm = None;
            app.delete_video(ctx, &path);
        }
        Some(false) => app.delete_confirm = None,
        None => {}
    }
}

/// Staðfesting á því að eyða mörgum skrám í einu.
fn ui_delete_many(app: &mut RynirApp, ctx: &egui::Context) {
    let Some(paths) = app.delete_many.clone() else { return };
    let permanent = paths.iter().any(|p| crate::trash::is_network(p));
    let mut choice: Option<bool> = None;
    egui::Modal::new(egui::Id::new("delete_many")).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.heading(crate::tf!("Eyða {} skrám?", "Delete {} files?", paths.len()));
        ui.add_space(6.0);
        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
            for p in &paths {
                ui.label(RichText::new(p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).small().color(TEXT_DIM));
            }
        });
        ui.add_space(6.0);
        if permanent {
            ui.label(
                RichText::new(t(
                    "Skrárnar eru á netdrifi, sem hefur enga ruslafötu: þeim verður eytt varanlega og það er ekki hægt að afturkalla.",
                    "The files are on a network drive, which has no Recycle Bin: they will be deleted permanently and this can't be undone.",
                ))
                .color(OPEN_RED),
            );
        } else {
            ui.label(t("Skrárnar fara í ruslafötuna (með athugasemdum sínum).", "The files go to the Recycle Bin (with their notes)."));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let label = if permanent { t("Eyða varanlega", "Delete permanently") } else { t("Eyða", "Delete") };
            let b = egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(Color32::from_rgb(0xC6, 0x3B, 0x34));
            if ui.add(b).on_hover_text("Enter").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                choice = Some(true);
            }
            if ui.button(t("Hætta við", "Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                choice = Some(false);
            }
        });
    });
    match choice {
        Some(true) => {
            app.delete_many = None;
            app.delete_videos(ctx, &paths);
        }
        Some(false) => app.delete_many = None,
        None => {}
    }
}

/// Glugginn „Leita að uppfærslum“.
fn ui_updates(app: &mut RynirApp, ctx: &egui::Context) {
    use crate::updater::Stage;
    if !app.updater.open {
        return;
    }
    let mut open = true;
    let mut action: Option<u8> = None; // 0 = sækja, 1 = setja upp, 2 = reyna aftur, 3 = loka
    egui::Window::new(t("Uppfærslur", "Updates"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(420.0)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(crate::tf!("Þú ert með ReelNotes {}", "You have ReelNotes {}", crate::updater::current_version())).color(TEXT_DIM));
            ui.add_space(6.0);
            match &app.updater.stage {
                Stage::Idle | Stage::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t("Leita að nýrri útgáfu á GitHub…", "Looking for a new version on GitHub…"));
                    });
                }
                Stage::UpToDate(v) => {
                    ui.label(RichText::new(crate::tf!("✔ Þú ert með nýjustu útgáfuna ({v}).", "✔ You have the newest version ({v}).")).color(DONE));
                    if ui.button(t("Loka", "Close")).clicked() {
                        action = Some(3);
                    }
                }
                Stage::Available(r) => {
                    ui.label(RichText::new(crate::tf!("Ný útgáfa er komin: {}", "A new version is available: {}", r.version())).strong().color(Color32::WHITE));
                    if let Some(b) = r.body.as_ref().map(|b| b.split("\n---").next().unwrap_or("").trim().to_string()).filter(|b| !b.is_empty()) {
                        egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                            ui.label(RichText::new(b).small());
                        });
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let b = egui::Button::new(RichText::new(t("Sækja og setja upp", "Download and install")).color(Color32::WHITE)).fill(HIGHLIGHT);
                        if ui.add(b).clicked() {
                            action = Some(0);
                        }
                        ui.hyperlink_to(t("Sjá á GitHub", "See on GitHub"), &r.html_url);
                    });
                }
                Stage::Downloading(r, f) => {
                    ui.label(crate::tf!("Sæki útgáfu {}…", "Downloading version {}…", r.version()));
                    ui.add(egui::ProgressBar::new(*f).show_percentage());
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
                Stage::Ready(r, _) => {
                    ui.label(RichText::new(crate::tf!("Útgáfa {} er tilbúin.", "Version {} is ready.", r.version())).strong().color(Color32::WHITE));
                    ui.label(
                        RichText::new(t(
                            "ReelNotes lokast, nýja útgáfan er sett upp í bakgrunni með sömu stillingum og opnast svo sjálf. Óvistuð klipping: þú verður spurð(ur) fyrst.",
                            "ReelNotes closes, the new version is installed in the background with the same settings and then opens by itself. Unsaved edit: you'll be asked first.",
                        ))
                        .small()
                        .color(TEXT_DIM),
                    );
                    ui.add_space(6.0);
                    let b = egui::Button::new(RichText::new(t("Setja upp og endurræsa", "Install and restart")).color(Color32::WHITE)).fill(HIGHLIGHT);
                    if ui.add(b).clicked() {
                        action = Some(1);
                    }
                }
                Stage::Failed(e) => {
                    ui.label(RichText::new(e).color(OPEN_RED));
                    ui.horizontal(|ui| {
                        if ui.button(t("Reyna aftur", "Try again")).clicked() {
                            action = Some(2);
                        }
                        ui.hyperlink_to(t("Sækja af GitHub", "Download from GitHub"), format!("https://github.com/{}/releases/latest", crate::updater::REPO));
                    });
                }
            }
            ui.add_space(6.0);
            ui.separator();
            ui.checkbox(&mut app.settings.auto_update_check, t("Leita sjálfkrafa þegar ReelNotes ræsist", "Check automatically when ReelNotes starts"))
                .on_hover_text(t("Spyr GitHub um nýjustu útgáfu við hverja ræsingu", "Asks GitHub for the newest version at each start"));
        });
    match action {
        Some(0) => {
            if let Stage::Available(r) = std::mem::take(&mut app.updater.stage) {
                app.updater.download(r);
                app.updater.install_when_ready = true;
            }
        }
        Some(1) => {
            if let Stage::Ready(_, p) = &app.updater.stage {
                app.update_install = Some(p.clone());
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        Some(2) => {
            app.updater.check(false);
            app.plugins.check_web(ctx, true);
        }
        Some(3) => open = false,
        _ => {}
    }
    if !open {
        app.updater.open = false;
    }
}

/// Útlit flipa eins og í PhotoCraft / VectorCraft: lágir, ferkantaðir flipar; sá virki er ljósari
/// (sami litur og flöturinn undir honum) með mjórri áherslulínu efst, hinir eru bara texti.
const TAB_H: f32 = 28.0;
const TAB_FONT: f32 = 12.5;
const TAB_MAX_W: f32 = 230.0;

/// Einn flipi. Skilar (smellt, loka) – loka = smellt á × eða miðhnapp (ef flipanum má loka).
fn doc_tab(ui: &mut egui::Ui, id: egui::Id, label: &str, tip: &str, on: bool, closable: bool) -> (bool, bool) {
    let font = FontId::proportional(TAB_FONT);
    let close_w = if closable { 20.0 } else { 0.0 };
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_string(), font.clone(), Color32::WHITE);
    job.wrap = egui::text::TextWrapping::truncate_at_width(TAB_MAX_W - 24.0 - close_w);
    let g = ui.painter().layout_job(job);
    let size = Vec2::new(g.size().x + 24.0 + close_w, TAB_H);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let close_r = Rect::from_center_size(Pos2::new(r.right() - 14.0, r.center().y), Vec2::splat(16.0));
    let close_resp = if closable { Some(ui.interact(close_r, id.with("x"), Sense::click())) } else { None };
    let hot = resp.hovered() || close_resp.as_ref().map(|c| c.hovered()).unwrap_or(false);
    let p = ui.painter();
    if on {
        p.rect_filled(r, CornerRadius::ZERO, PANEL);
        p.line_segment([r.left_top() + Vec2::new(0.0, 1.0), r.right_top() + Vec2::new(0.0, 1.0)], Line::new(2.0_f32, ACCENT));
    } else if hot {
        p.rect_filled(r, CornerRadius::ZERO, PANEL_2.linear_multiply(0.7));
    }
    let col = if on { Color32::WHITE } else if hot { Color32::from_gray(210) } else { TEXT_DIM };
    p.galley_with_override_text_color(Pos2::new(r.left() + 12.0, r.center().y - g.size().y / 2.0), g, col);
    let mut close = false;
    if let Some(c) = &close_resp {
        // × sést dauft á öllum flipum, skýrt þegar músin er yfir því
        if c.hovered() {
            p.rect_filled(close_r, CornerRadius::same(3), Color32::from_white_alpha(28));
        }
        let xc = if c.hovered() { Color32::WHITE } else if on || hot { Color32::from_gray(170) } else { Color32::from_gray(110) };
        let k = close_r.center();
        p.line_segment([k + Vec2::new(-3.5, -3.5), k + Vec2::new(3.5, 3.5)], Line::new(1.2_f32, xc));
        p.line_segment([k + Vec2::new(-3.5, 3.5), k + Vec2::new(3.5, -3.5)], Line::new(1.2_f32, xc));
        close = c.clicked() || resp.middle_clicked();
    }
    let clicked = resp.on_hover_text(tip).clicked() && !close;
    (clicked, close)
}

/// Flipar efst í miðjunni: „Rýna“ og „Klippa“, í útliti PhotoCraft / VectorCraft.
fn ui_tabs(app: &mut RynirApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        let on = app.main_tab == MainTab::Review;
        let (clicked, _) = doc_tab(ui, ui.id().with("tab_review"), t("▶  Rýna", "▶  Review"), t("Skoða myndbönd og skrifa athugasemdir (Ctrl+1)", "Watch videos and write notes (Ctrl+1)"), on, false);
        if clicked {
            app.set_tab(MainTab::Review);
        }
        let n = app.edit_clip_count();
        let edit_label = if n > 0 { tf!("✂  Klippa ({n})", "✂  Edit ({n})") } else { t("✂  Klippa", "✂  Edit").to_string() };
        let on = app.main_tab == MainTab::Edit;
        let (clicked, _) = doc_tab(ui, ui.id().with("tab_edit"), &edit_label, t("Setja klippur saman og flytja út (Ctrl+2)", "Put clips together and render them (Ctrl+2)"), on, false);
        if clicked {
            app.set_tab(MainTab::Edit);
        }
        // Viðbætur sem vilja flipa: smellur opnar viðbótina (í eigin glugga) eða færir hana fram
        let tabs: Vec<(String, String)> = app.plugins.plugins.iter().filter(|p| p.manifest.tab || p.manifest.is_tab_library()).map(|p| (p.manifest.id.clone(), p.manifest.name.clone())).collect();
        for (id, name) in tabs {
            let in_window = app.plugins.is_tab(&id);
            let tip = if in_window { tf!("{name} (viðbót)", "{name} (plugin)") } else { tf!("Opna {name} (viðbót, opnast í eigin glugga)", "Open {name} (plugin, opens in its own window)") };
            let on = in_window && app.main_tab == MainTab::Plugin && app.plugin_tab.as_deref() == Some(id.as_str());
            let (clicked, _) = doc_tab(ui, ui.id().with(("tab_plugin", &id)), &format!("🔌  {name}"), &tip, on, false);
            if clicked {
                let ctx = ui.ctx().clone();
                app.plugin_show(&ctx, &id);
            }
        }
    });
}

/// Viðbætur: uppsettar, í boði á sameiginlega svæðinu, setja upp úr skrá.
fn ui_plugins(app: &mut RynirApp, ctx: &egui::Context) {
    let mut open = app.plugins.open;
    let mut do_show: Option<String> = None;
    let mut do_remove: Option<String> = None;
    let mut do_install: Option<std::path::PathBuf> = None;
    let mut rescan = false;
    let mut do_update: Option<crate::plugins::WebOffer> = None;
    let mut check_web = false;
    let mut restart = false;
    let web = app.plugins.web_updates();
    let shared_root = app.shared_root();
    let mut do_offer: Option<Option<String>> = None;
    let people = app.ping_candidates();
    egui::Window::new(t("Viðbætur", "Plugins"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.label(RichText::new(t(
                "Viðbætur bæta við ReelNotes, t.d. eigin flipa, og geta tekið við skrám úr safninu. Settu aðeins upp viðbætur sem þú treystir.",
                "Plugins add to ReelNotes, for example their own tab, and can take files from the library. Only install plugins you trust.",
            )).small().color(TEXT_DIM));
            ui.add_space(8.0);
            ui.label(RichText::new(t("Uppsettar", "Installed")).strong());
            let installed = app.plugins.plugins.clone();
            if installed.is_empty() {
                ui.label(RichText::new(t("Engin viðbót er uppsett.", "No plugins are installed.")).color(TEXT_DIM));
            }
            for p in &installed {
                let m = &p.manifest;
                let running = app.plugins.is_running(&m.id);
                egui::Frame::default().fill(PANEL_2).corner_radius(6.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("🔌 {}", m.name)).strong());
                        ui.label(RichText::new(m.version.clone()).small().color(TEXT_DIM));
                        if running {
                            ui.label(RichText::new(t("● opin", "● open")).small().color(DONE));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(RichText::new(t("Fjarlægja", "Remove")).color(OPEN_RED)).clicked() {
                                do_remove = Some(m.id.clone());
                            }
                            if ui.button(t("Opna", "Open")).clicked() {
                                do_show = Some(m.id.clone());
                            }
                            // ný útgáfa á netinu: einn smellur sækir og setur upp
                            if let Some(o) = web.iter().find(|o| o.id == m.id) {
                                let downloading = app.plugins.downloading.as_deref() == Some(m.id.as_str());
                                let label = if downloading { t("Sæki…", "Downloading…").to_string() } else { tf!("Uppfæra í {}", "Update to {}", o.version) };
                                if ui.add_enabled(app.plugins.downloading.is_none(), egui::Button::new(RichText::new(label).color(ACCENT))).clicked() {
                                    do_update = Some(o.clone());
                                }
                            }
                        });
                    });
                    if !m.description().is_empty() {
                        ui.label(RichText::new(m.description()).small().color(TEXT_DIM));
                    }
                    if !m.actions.is_empty() {
                        let names: Vec<&str> = m.actions.iter().map(|a| a.label()).collect();
                        ui.label(RichText::new(tf!("Í safninu (hægrismella): {}", "In the library (right-click): {}", names.join(" · "))).small().color(TEXT_DIM));
                    }
                });
                ui.add_space(4.0);
            }
            let offers = app.plugins.offers();
            if shared_root.is_some() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("Á sameiginlega svæðinu", "On the shared server")).strong());
                    if ui.small_button("⟳").on_hover_text(t("Leita aftur", "Look again")).clicked() {
                        rescan = true;
                    }
                });
                if offers.is_empty() {
                    ui.label(RichText::new(t("Ekkert nýtt þar.", "Nothing new there.")).small().color(TEXT_DIM));
                }
                for (file, m, update) in offers {
                    ui.horizontal(|ui| {
                        ui.label(format!("🔌 {} {}", m.name, m.version));
                        if crate::plugins::is_personal(&file) {
                            ui.label(RichText::new(t("(boðin þér)", "(offered to you)")).small().color(ACCENT));
                        }
                        let label = if update { t("Uppfæra", "Update") } else { t("Setja upp", "Install") };
                        if ui.button(label).clicked() {
                            do_install = Some(file.clone());
                        }
                    });
                }
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button(t("Setja upp úr skrá…", "Install from file…")).clicked() {
                    if let Some(f) = rfd::FileDialog::new().set_title(t("Veldu viðbót", "Choose a plugin")).add_filter("ReelNotes plugin", &[crate::plugins::EXT]).pick_file() {
                        do_install = Some(f);
                    }
                }
                if shared_root.is_some() {
                    // bjóða öllum eða einum ákveðnum (@nafn)
                    let resp = ui.menu_button(t("Bjóða…", "Offer…"), |ui| {
                        ui.set_min_width(220.0);
                        if ui
                            .button(t("Öllum á vinnustaðnum", "Everyone at work"))
                            .on_hover_text(t("Allir sjá viðbótina hér og geta sett hana upp.", "Everyone sees the plugin here and can install it."))
                            .clicked()
                        {
                            do_offer = Some(None);
                            ui.close_menu();
                        }
                        let names = people.clone();
                        if !names.is_empty() {
                            ui.separator();
                            ui.label(RichText::new(t("Bara einum:", "Just one person:")).small().color(TEXT_DIM));
                            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                                for n in &names {
                                    if ui.button(format!("@{n}")).clicked() {
                                        do_offer = Some(Some(n.clone()));
                                        ui.close_menu();
                                    }
                                }
                            });
                        }
                        ui.separator();
                        let id = egui::Id::new("plugin-offer-name");
                        let mut other: String = ui.ctx().data_mut(|d| d.get_temp::<String>(id).unwrap_or_default());
                        ui.horizontal(|ui| {
                            ui.label("@");
                            let r = ui.add(egui::TextEdit::singleline(&mut other).desired_width(130.0).hint_text(t("annað nafn", "another name")));
                            let go = ui.add_enabled(!other.trim().is_empty(), egui::Button::new(t("Bjóða", "Offer"))).clicked()
                                || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && !other.trim().is_empty());
                            if go {
                                do_offer = Some(Some(other.trim().to_string()));
                                other.clear();
                                ui.close_menu();
                            }
                        });
                        ui.ctx().data_mut(|d| d.insert_temp(id, other));
                    });
                    resp.response.on_hover_text(t(
                        "Afrita viðbótarskrá á sameiginlega svæðið, fyrir alla eða bara einn.",
                        "Copy a plugin file to the shared server, for everyone or just one person.",
                    ));
                }
            });
            ui.horizontal(|ui| {
                if ui.button(t("Leita að uppfærslum", "Check for updates")).on_hover_text(t("Nýjar útgáfur viðbótanna á netinu", "New versions of the plugins online")).clicked() {
                    check_web = true;
                }
                if app.plugins.restart_needed && ui.button(RichText::new(t("Endurræsa ReelNotes (klárar uppfærslu)", "Restart ReelNotes (finishes the update)")).color(ACCENT)).clicked() {
                    restart = true;
                }
            });
            if let Some((msg, err)) = &app.plugins.message {
                ui.add_space(4.0);
                ui.label(RichText::new(msg.clone()).small().color(if *err { OPEN_RED } else { DONE }));
            }
        });
    app.plugins.open = open;
    if let Some(o) = do_update {
        app.plugin_update(ctx, &o);
    }
    if check_web {
        app.plugins.check_web(ctx, true);
        app.plugins.message = Some((t("Leita að uppfærslum viðbóta…", "Checking for plugin updates…").to_string(), false));
    }
    if restart {
        app.restart(ctx);
    }
    if let Some(id) = do_show {
        app.plugin_show(ctx, &id);
    }
    if let Some(id) = do_remove {
        app.plugins.stop(&id);
        app.plugins.message = Some(match crate::plugins::remove(&id) {
            Ok(()) => (t("Viðbótin var fjarlægð.", "The plugin was removed.").to_string(), false),
            Err(e) => (e, true),
        });
        app.plugins.rescan();
    }
    if let Some(f) = do_install {
        app.plugin_install(&f);
    }
    if let (Some(to), Some(root)) = (do_offer, &shared_root) {
        let title = match &to {
            Some(n) => tf!("Veldu viðbót til að bjóða {}", "Choose a plugin to offer {}", n),
            None => t("Veldu viðbót til að bjóða öllum", "Choose a plugin to offer everyone").to_string(),
        };
        if let Some(f) = rfd::FileDialog::new().set_title(title).add_filter("ReelNotes plugin", &[crate::plugins::EXT]).pick_file() {
            app.plugins.message = Some(match crate::plugins::offer(root, &f, to.as_deref()) {
                Ok(m) => match &to {
                    Some(n) => (tf!("{} {} er nú í boði fyrir @{}.", "{} {} is now offered to @{}.", m.name, m.version, n), false),
                    None => (tf!("{} {} er nú í boði fyrir alla.", "{} {} is now offered to everyone.", m.name, m.version), false),
                },
                Err(e) => (e, true),
            });
            rescan = true;
        }
    }
    if rescan {
        let me = app.settings.user_name.clone();
        app.plugins.scan_shared_bg(shared_root, &me, ctx);
    }
}

fn ui_status(app: &mut RynirApp, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        if app.tools.is_none() {
            ui.label(
                RichText::new(
                    t(
                        "✖ ffmpeg fannst ekki – settu ffmpeg.exe og ffprobe.exe við hlið forritsins eða veldu möppu í Stillingum.",
                        "✖ ffmpeg wasn't found – put ffmpeg.exe and ffprobe.exe next to the program or choose a folder in Settings.",
                    ),
                )
                .small()
                .color(OPEN_RED),
            );
        } else if let Some(p) = &app.player {
            if let Some(e) = &p.review.last_error {
                ui.label(RichText::new(e).small().color(OPEN_RED));
            } else {
                let t_ = p
                    .review
                    .last_refresh
                    .map(|t| t.format("%H:%M:%S").to_string())
                    .unwrap_or_default();
                let name = p
                    .info
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                ui.label(
                    RichText::new(tf!(
                        "{name} · {}×{} · {:.3} r/s · {} · athugasemdir uppfærðar {t_}",
                        "{name} · {}×{} · {:.3} fps · {} · notes updated {t_}",
                        p.info.width, p.info.height, p.info.fps, p.info.codec
                    ))
                    .small()
                    .color(TEXT_DIM),
                );
            }
        } else {
            let pics = app.library.iter().filter(|i| crate::metaclean::is_image(&i.path)).count();
            let vids = app.library.len() - pics;
            let text = if pics == 0 {
                tf!("{vids} myndbönd í möppunni og undirmöppum", "{vids} videos in this folder and subfolders")
            } else {
                tf!("{vids} myndbönd og {pics} myndir í möppunni og undirmöppum", "{vids} videos and {pics} pictures in this folder and subfolders")
            };
            ui.label(
                RichText::new(text)
                    .small()
                    .color(TEXT_DIM),
            );
        }
        if let Some((msg, at)) = &app.status {
            if at.elapsed() < Duration::from_secs(8) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(msg).small().color(ACCENT));
                });
            }
        }
    });
}

fn ui_menu(app: &mut RynirApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    egui::menu::bar(ui, |ui| {
        // (lógóið og nafnið eru í titilstiku gluggans, svo valmyndirnar byrja lengst til vinstri)
        ui.menu_button(t("Skrá", "File"), |ui| {
            if ui.button(t("Opna myndband…   Ctrl+O", "Open video…   Ctrl+O")).clicked() {
                ui.close_menu();
                app.open_file_dialog();
            }
            if ui.button(t("Velja sameiginlega möppu…", "Choose shared folder…")).clicked() {
                ui.close_menu();
                app.pick_folder(ctx);
            }
            if ui.button(t("Fara á slóð…   Alt+D", "Go to path…   Alt+D")).clicked() {
                ui.close_menu();
                app.settings.show_library = true;
                app.focus_address = true;
            }
            if ui.button(t("Endurnýja safn", "Refresh library")).clicked() {
                ui.close_menu();
                app.start_scan(ctx);
            }
            ui.separator();
            if ui.button(t("Opna klippiverkefni…", "Open edit project…")).clicked() {
                ui.close_menu();
                app.set_tab(MainTab::Edit);
                app.editor_mut().open_project();
            }
            let has_edit = app.edit_clip_count() > 0;
            if ui.add_enabled(has_edit, egui::Button::new(t("Vista klippiverkefni   Ctrl+S", "Save edit project   Ctrl+S"))).clicked() {
                ui.close_menu();
                app.set_tab(MainTab::Edit);
                app.editor_mut().request_save(false);
            }
            if ui.add_enabled(has_edit, egui::Button::new(t("Vista klippiverkefni sem…", "Save edit project as…"))).clicked() {
                ui.close_menu();
                app.set_tab(MainTab::Edit);
                app.editor_mut().request_save(true);
            }
            ui.separator();
            let can = app.player.is_some() && app.tools.is_some();
            if ui
                .add_enabled(can, egui::Button::new(t("Flytja út breytingalista (HTML)…", "Export change list (HTML)…")))
                .clicked()
            {
                ui.close_menu();
                app.export();
            }
            let cur = app.player.as_ref().map(|p| p.info.path.clone());
            if ui
                .add_enabled(cur.is_some() && app.tools.is_some(), egui::Button::new(t("Þjappa myndbandi…   Ctrl+Shift+E", "Compress video…   Ctrl+Shift+E")))
                .on_hover_text(t("Minnka skrána með forstillingum eins og í HandBrake", "Shrink the file with presets like in HandBrake"))
                .clicked()
            {
                ui.close_menu();
                if let Some(p) = cur {
                    app.open_compress_dialog(&p, ctx);
                }
            }
            ui.separator();
            if ui.button(t("Stillingar…", "Settings…")).clicked() {
                ui.close_menu();
                app.show_settings = true;
            }
            if ui.button(t("Hætta   Ctrl+Q", "Quit   Ctrl+Q")).clicked() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ui.menu_button(t("Spilun", "Playback"), |ui| {
            let m = &mut app.settings.play_mode;
            ui.radio_value(m, PlayMode::Loop, t("Lykkja   Ctrl+L", "Loop   Ctrl+L"));
            ui.radio_value(m, PlayMode::PingPong, t("Fram og til baka   Ctrl+P", "Ping-pong   Ctrl+P"));
            ui.radio_value(m, PlayMode::Once, t("Einu sinni   Ctrl+Shift+O", "Play once   Ctrl+Shift+O"));
            ui.separator();
            if ui.button(t("Næsta myndband   PgDn", "Next video   PgDn")).clicked() {
                ui.close_menu();
                app.move_in_library(1);
            }
            if ui.button(t("Fyrra myndband   PgUp", "Previous video   PgUp")).clicked() {
                ui.close_menu();
                app.move_in_library(-1);
            }
        });
        ui.menu_button(t("Teikning", "Draw"), |ui| {
            for t in TOOLS {
                let label = format!("{}   {}", t.label(), t.shortcut());
                if ui.selectable_label(app.tool == Some(t), label).clicked() {
                    app.tool = if app.tool == Some(t) { None } else { Some(t) };
                    ui.close_menu();
                }
            }
            ui.separator();
            if ui.button(t("Afturkalla   Ctrl+Z", "Undo   Ctrl+Z")).clicked() {
                app.do_undo(false);
                ui.close_menu();
            }
            if ui.button(t("Endurgera   Ctrl+Shift+Z", "Redo   Ctrl+Shift+Z")).clicked() {
                app.do_undo(true);
                ui.close_menu();
            }
            if ui.button(t("Hreinsa mínar teikningar á ramma   Ctrl+E", "Clear my drawings on frame   Ctrl+E")).clicked() {
                app.clear_frame();
                ui.close_menu();
            }
            ui.separator();
            if ui.button(t("Næsti merkti rammi   Ctrl+→", "Next marked frame   Ctrl+→")).clicked() {
                app.jump_marked(true);
                ui.close_menu();
            }
            if ui.button(t("Fyrri merkti rammi   Ctrl+←", "Previous marked frame   Ctrl+←")).clicked() {
                app.jump_marked(false);
                ui.close_menu();
            }
        });
        ui.menu_button(t("Skoða", "View"), |ui| {
            ui.checkbox(&mut app.settings.show_library, t("Safn   Ctrl+Shift+L", "Library   Ctrl+Shift+L"));
            ui.checkbox(&mut app.settings.show_notes, t("Athugasemdir   Ctrl+N", "Notes   Ctrl+N"));
            ui.separator();
            let td = &mut app.settings.time_display;
            ui.radio_value(td, TimeDisplay::Timecode, crate::i18n::t("Tímakóði", "Timecode"));
            ui.radio_value(td, TimeDisplay::Frames, crate::i18n::t("Rammanúmer", "Frame number"));
            ui.radio_value(td, TimeDisplay::Seconds, crate::i18n::t("Sekúndur", "Seconds"));
            ui.separator();
            if ui.button(t("Passa í glugga   Ctrl+4", "Fit to window   Ctrl+4")).clicked() {
                app.zoom = 1.0;
                app.pan = Vec2::ZERO;
                ui.close_menu();
            }
            if ui.button(t("Allur skjárinn   Ctrl+F", "Full screen   Ctrl+F")).clicked() {
                app.fullscreen = !app.fullscreen;
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(app.fullscreen));
                ui.close_menu();
            }
        });
        ui.menu_button(t("Viðbætur", "Plugins"), |ui| {
            let installed: Vec<(String, String)> = app.plugins.plugins.iter().map(|p| (p.manifest.id.clone(), p.manifest.name.clone())).collect();
            for (id, name) in &installed {
                if ui.button(tf!("🔌 Opna {name}", "🔌 Open {name}")).clicked() {
                    ui.close_menu();
                    app.plugin_show(ctx, id);
                }
            }
            let offers = app.plugins.offers();
            for (file, m, update) in &offers {
                let label = if *update { tf!("Uppfæra {} í {}", "Update {} to {}", m.name, m.version) } else { tf!("Setja upp {} {}", "Install {} {}", m.name, m.version) };
                let personal = crate::plugins::is_personal(file);
                let label = if personal { format!("{label} {}", t("(boðin þér)", "(offered to you)")) } else { label };
                let hover = if personal { t("Boðin þér á sameiginlega svæðinu", "Offered to you on the shared server") } else { t("Í boði á sameiginlega svæðinu", "Offered on the shared server") };
                if ui.button(label).on_hover_text(hover).clicked() {
                    ui.close_menu();
                    app.plugin_install(file);
                }
            }
            // nýjar útgáfur á netinu: einn smellur sækir og setur upp
            let web = app.plugins.web_updates();
            let busy = app.plugins.downloading.is_some();
            for o in &web {
                let label = if app.plugins.downloading.as_deref() == Some(o.id.as_str()) { tf!("Sæki {} {}…", "Downloading {} {}…", o.name, o.version) } else { tf!("Uppfæra {} í {}", "Update {} to {}", o.name, o.version) };
                if ui.add_enabled(!busy, egui::Button::new(label)).clicked() {
                    ui.close_menu();
                    app.plugin_update(ctx, o);
                }
            }
            if app.plugins.restart_needed {
                if ui.button(RichText::new(t("Endurræsa ReelNotes (klárar uppfærslu)", "Restart ReelNotes (finishes the update)")).color(ACCENT)).clicked() {
                    ui.close_menu();
                    app.restart(ctx);
                }
            }
            if !installed.is_empty() || !offers.is_empty() || !web.is_empty() || app.plugins.restart_needed {
                ui.separator();
            }
            if ui.button(t("Leita að uppfærslum viðbóta", "Check for plugin updates")).clicked() {
                ui.close_menu();
                app.plugins.check_web(ctx, true);
                app.say(t("Leita að uppfærslum viðbóta…", "Checking for plugin updates…"));
            }
            if ui.button(t("Stjórna viðbótum…", "Manage plugins…")).clicked() {
                ui.close_menu();
                app.plugins.open = true;
                app.plugins.message = None;
            }
        });
        ui.menu_button(t("Hjálp", "Help"), |ui| {
            if ui.button(t("Flýtilyklar", "Keyboard shortcuts")).clicked() {
                app.show_help = true;
                ui.close_menu();
            }
            if ui.button(t("Leita að uppfærslum…", "Check for updates…")).clicked() {
                ui.close_menu();
                app.updater.open = true;
                if !app.updater.busy() && !matches!(app.updater.stage, crate::updater::Stage::Ready(..) | crate::updater::Stage::Downloading(..)) {
                    app.updater.check(false);
                    app.plugins.check_web(ctx, true);
                }
            }
            ui.label(RichText::new(crate::tf!("ReelNotes {}", "ReelNotes {}", crate::updater::current_version())).small().color(TEXT_DIM));
            ui.separator();
            // Tungumál: alltaf sýnt á báðum málum svo auðvelt sé að finna það.
            ui.menu_button("🌐 Íslenska / English", |ui| {
                if ui.radio_value(&mut app.settings.language, Lang::Is, Lang::Is.native_name()).clicked() {
                    ui.close_menu();
                }
                if ui.radio_value(&mut app.settings.language, Lang::En, Lang::En.native_name()).clicked() {
                    ui.close_menu();
                }
            });
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let name = app.settings.user_name.clone();
            if ui
                .button(RichText::new(format!("👤 {name}")).color(TEXT_DIM))
                .on_hover_text(t("Nafnið sem birtist með athugasemdunum þínum", "The name shown with your notes"))
                .clicked()
            {
                app.show_settings = true;
            }
            // Bjallan: ping til mín.
            let unread = app.unread_pings();
            let (label, col) = if unread > 0 { (format!("🔔 {unread}"), Color32::WHITE) } else { ("🔔".to_string(), TEXT_DIM) };
            let mut b = egui::Button::new(RichText::new(label).color(col));
            if unread > 0 {
                b = b.fill(HIGHLIGHT);
            }
            let r = ui.add(b).on_hover_text(t("Ping til þín", "Pings for you"));
            if r.clicked() {
                app.show_pings = !app.show_pings;
            }
            if app.show_pings {
                ui_pings(app, ctx, r.rect);
            }
        });
    });
}

/// Listi yfir ping til mín, undir bjöllunni.
fn ui_pings(app: &mut RynirApp, ctx: &egui::Context, anchor: Rect) {
    let mut open = None;
    let mut close = false;
    let mut dismiss: Option<String> = None;
    let mut dismiss_all = false;
    // Listinn lagar stærð sína í næsta ramma þegar efnið breytist: teikna reglulega á meðan
    // hann er opinn, svo hann skerist aldrei.
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
    let area = egui::Area::new(egui::Id::new("pings_popup"))
        .order(egui::Order::Foreground)
        .fixed_pos(Pos2::new(anchor.right() - 380.0, anchor.bottom() + 4.0))
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(PANEL).show(ui, |ui| {
                ui.set_width(372.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t("Ping til þín", "Pings for you")).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("✖").clicked() {
                            close = true;
                        }
                        if !app.pings.is_empty() && ui.small_button(t("🗑 Eyða öllum", "🗑 Delete all")).on_hover_text(t("Eyða öllum tilkynningum úr bjöllunni", "Remove all notifications from the bell")).clicked() {
                            dismiss_all = true;
                        }
                        if app.unread_pings() > 0 && ui.small_button(t("Merkja öll lesin", "Mark all read")).clicked() {
                            app.settings.pings_read = app.pings.iter().map(|p| p.created).max().unwrap_or(0);
                        }
                    });
                });
                // Hverjir eru með ReelNotes opið á staðarnetinu núna.
                let online = app.online_users();
                if app.lan.is_some() {
                    let txt = if online.is_empty() {
                        t("Enginn annar með ReelNotes opið á netinu núna.", "Nobody else has ReelNotes open on the network right now.").to_string()
                    } else {
                        crate::tf!("• Á netinu núna: {}", "• On the network now: {}", online.join(", "))
                    };
                    ui.label(RichText::new(txt).small().color(if online.is_empty() { TEXT_DIM } else { DONE }));
                } else {
                    ui.label(
                        RichText::new(t(
                            "Staðarnetið er ekki tiltækt (eldveggur?). Ping fara bara um sameiginlegu möppuna.",
                            "The local network isn't available (firewall?). Pings only go through the shared folder.",
                        ))
                        .small()
                        .color(OPEN_RED),
                    );
                }
                ui.separator();
                if app.pings.is_empty() {
                    ui.label(
                        RichText::new(t(
                            "Engin ping enn. Þegar einhver skrifar @nafnið þitt í athugasemd (eða velur þig í „Til:“) birtist það hér og þú færð tilkynningu.",
                            "No pings yet. When someone writes @your-name in a note (or picks you in \"To:\") it shows here and you get a notification.",
                        ))
                        .small()
                        .color(TEXT_DIM),
                    );
                    if app.ping_root().is_none() {
                        ui.label(RichText::new(t("Veldu sameiginlega möppu svo ping virki.", "Choose a shared folder so pings work.")).small().color(OPEN_RED));
                    }
                }
                let pings: Vec<crate::ping::Ping> = app.pings.iter().rev().take(50).cloned().collect();
                egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                    for p in &pings {
                        let unread = p.created > app.settings.pings_read;
                        let found = app.ping_video_path(p);
                        let folder = app.ping_folder_label(p, found.as_deref());
                        egui::Frame::default()
                            .fill(if unread { PANEL_2 } else { PANEL })
                            .stroke(Line::new(1.0_f32, if unread { ACCENT } else { Color32::from_gray(60) }))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                // Hver sendi og hvenær (og ✕ til að eyða tilkynningunni)
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(crate::tf!("Frá {}", "From {}", p.from)).strong().color(if unread { Color32::WHITE } else { TEXT_DIM }));
                                    ui.label(RichText::new(format!("· {}", crate::app::fmt_date(p.created))).small().color(TEXT_DIM));
                                    if unread {
                                        crate::panels::pill(ui, t("NÝTT", "NEW"), ACCENT, Color32::WHITE);
                                    }
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if ui.add(egui::Button::new(RichText::new("×").size(16.0).color(TEXT_DIM)).frame(false)).on_hover_text(t("Eyða tilkynningu", "Delete notification")).clicked() {
                                            dismiss = Some(p.id.clone());
                                        }
                                    });
                                });
                                ui.add(egui::Label::new(RichText::new(crate::app::short(&p.text, 200))).wrap());
                                ui.add_space(2.0);
                                // Hvar myndbandið er
                                ui.add(egui::Label::new(RichText::new(format!("📁 {folder}")).small().color(TEXT_DIM)).wrap());
                                let frame_txt = p.frame.map(|f| crate::tf!(" · rammi {f}", " · frame {f}")).unwrap_or_default();
                                ui.label(RichText::new(format!("🎞 {}{frame_txt}", p.video_name())).small().color(ACCENT));
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    let ok = found.is_some();
                                    let b = egui::Button::new(RichText::new(t("▶ Opna myndband", "▶ Open video")).color(Color32::WHITE)).fill(HIGHLIGHT);
                                    if ui.add_enabled(ok, b).on_hover_text(t("Opnar myndbandið á réttum ramma", "Opens the video at the right frame")).clicked() {
                                        open = Some((p.clone(), false));
                                    }
                                    if ui.add_enabled(ok, egui::Button::new(t("📁 Fara í möppu", "📁 Go to folder"))).on_hover_text(t("Opnar möppuna í safninu", "Opens the folder in the library")).clicked() {
                                        open = Some((p.clone(), true));
                                    }
                                    if !ok {
                                        ui.label(RichText::new(t("Fannst ekki á þessari tölvu", "Not found on this computer")).small().color(OPEN_RED))
                                            .on_hover_text(&p.video);
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
                });
            });
        });
    // Smellt utan við listann (en ekki á bjölluna sjálfa, sem opnar og lokar honum): loka.
    let on_bell = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.latest_pos()).map(|p| anchor.contains(p)).unwrap_or(false));
    if area.response.clicked_elsewhere() && !on_bell {
        close = true;
    }
    if let Some(id) = dismiss {
        app.dismiss_ping(&id);
        // listinn breytir um stærð: teikna aftur svo hann birtist rétt
        ctx.request_repaint();
    }
    if dismiss_all {
        app.dismiss_all_pings();
        ctx.request_repaint();
    }
    if let Some((p, folder)) = open {
        app.settings.pings_read = app.settings.pings_read.max(p.created);
        app.show_pings = false;
        if folder {
            app.go_to_ping_folder(ctx, &p);
        } else {
            app.open_ping(&p);
        }
    }
    if close {
        app.show_pings = false;
    }
}

fn ui_toolbar(app: &mut RynirApp, ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if tool_button(
            ui,
            app.tool.is_none(),
            None,
            t("Skoða – smelltu á myndina til að spila/stöðva  (Esc)", "View – click the picture to play/pause  (Esc)"),
        ) {
            app.tool = None;
        }
        for t in TOOLS {
            let tip = format!("{}  ({})", t.label(), t.shortcut());
            if tool_button(ui, app.tool == Some(t), Some(t), &tip) {
                app.tool = if app.tool == Some(t) { None } else { Some(t) };
            }
        }
        ui.separator();
        for c in PRESET_COLOURS {
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
            let selected = app.settings.colour == c;
            ui.painter().circle_filled(r.center(), 9.0, c32(c));
            if selected {
                ui.painter().circle_stroke(r.center(), 11.0, Line::new(2.0_f32, Color32::WHITE));
            } else {
                ui.painter().circle_stroke(r.center(), 9.0, Line::new(1.0_f32, Color32::from_gray(90)));
            }
            if resp.on_hover_text(t("Litur", "Colour")).clicked() {
                app.settings.colour = c;
            }
        }
        ui.separator();
        for w in LINE_WIDTHS {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(26.0, 26.0), Sense::click());
            let selected = (app.settings.line_width - w).abs() < 0.1;
            if selected {
                ui.painter().rect_filled(r, CornerRadius::same(4), PANEL_2);
            }
            ui.painter().circle_filled(r.center(), (w / 32.0 * 9.0).max(1.5), Color32::from_gray(220));
            if resp.on_hover_text(tf!("Línubreidd {w}", "Line width {w}")).clicked() {
                app.settings.line_width = w;
            }
        }
        if app.tool == Some(Tool::Text) {
            ui.separator();
            for s in [TextSize::Small, TextSize::Medium, TextSize::Large] {
                ui.selectable_value(&mut app.settings.text_size, s, s.label());
            }
        }
        ui.separator();
        if ui.add_enabled(!app.undo.is_empty(), egui::Button::new(t("Afturkalla", "Undo"))).on_hover_text("Ctrl+Z").clicked() {
            app.do_undo(false);
        }
        if ui.add_enabled(!app.redo.is_empty(), egui::Button::new(t("Endurgera", "Redo"))).on_hover_text("Ctrl+Shift+Z").clicked() {
            app.do_undo(true);
        }
        ui.separator();
        // Mynd: „Fjarlægja lýsigögn“ í stað þjöppunar (hún er fyrir myndbönd)
        let picture = app.player.as_ref().map(|p| p.info.path.clone()).filter(|p| crate::metaclean::is_image(p));
        if let Some(p) = picture {
            if ui
                .button(t("Fjarlægja lýsigögn", "Remove metadata"))
                .on_hover_text(t("Hreint afrit (án EXIF/GPS, XMP, C2PA og gervigreindarmerkinga) í möppuna „Hreinsað“", "Clean copy (without EXIF/GPS, XMP, C2PA and AI labels) in the “Hreinsað” folder"))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                app.clean_metadata(&ctx, &p);
            }
        } else if ui
            .button(t("Þjappa…", "Compress…"))
            .on_hover_text(t("Þjappa myndbandinu með HandBrake-forstillingum  Ctrl+Shift+E", "Compress the video with HandBrake presets  Ctrl+Shift+E"))
            .clicked()
        {
            if let Some(p) = app.player.as_ref().map(|p| p.info.path.clone()) {
                let ctx = ui.ctx().clone();
                app.open_compress_dialog(&p, &ctx);
            }
        }
        if ui.button("🗑").on_hover_text(t("Hreinsa mínar teikningar á þessum ramma  Ctrl+E", "Clear my drawings on this frame  Ctrl+E")).clicked() {
            app.clear_frame();
        }
    });
}

fn ui_viewer(app: &mut RynirApp, ui: &mut egui::Ui) {
    let avail = ui.available_rect_before_wrap();
    let (resp, painter) = ui.allocate_painter(avail.size(), Sense::click_and_drag());
    let area = resp.rect;
    painter.rect_filled(area, CornerRadius::ZERO, VIEWER_BG);

    let Some(p) = &app.player else { return };
    let iw = p.info.width.max(1) as f32;
    let ih = p.info.height.max(1) as f32;
    // Sjálfgefið 100% (einn myndpunktur á einn skjápunkt), nema myndbandið sé of stórt
    // fyrir gluggann – þá er það minnkað svo það passi.
    let ppp = ui.ctx().pixels_per_point().max(0.1);
    let actual = 1.0 / ppp;
    let fit = ((area.width() - 16.0) / iw).min((area.height() - 16.0) / ih).max(0.01).min(actual);
    let scale = fit * app.zoom;
    let percent = scale / actual * 100.0;
    let img = Rect::from_center_size(area.center() + app.pan, Vec2::new(iw * scale, ih * scale));
    let painter = painter.with_clip_rect(area);
    if let Some(t) = &p.texture {
        painter.image(t.id(), img, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
    } else {
        painter.rect_filled(img, CornerRadius::ZERO, Color32::from_gray(10));
        painter.text(img.center(), Align2::CENTER_CENTER, t("Hleð…", "Loading…"), FontId::proportional(18.0), TEXT_DIM);
    }
    if let Some(e) = p.decoder.error() {
        painter.text(img.center(), Align2::CENTER_CENTER, e, FontId::proportional(16.0), OPEN_RED);
    }

    // Texti (valinn neðst) á myndinni.
    if let Some(c) = crate::tracks::cue_at(&p.cues, p.frame as f64 / p.info.fps.max(1.0)) {
        crate::tracks::draw_cue(&painter, img, c);
    }
    // Teikningar allra notenda á þessum ramma.
    let strokes = p.review.strokes_on(p.frame);
    let me = app.settings.user_name.clone();
    for s in &strokes {
        draw_stroke(&painter, img, s);
    }
    if let Some(s) = &app.drawing {
        draw_stroke(&painter, img, s);
    }
    // Leysibendill dofnar.
    app.laser.retain(|(_, t)| t.elapsed().as_secs_f32() < LASER_FADE);
    if app.laser.len() >= 2 {
        for w in app.laser.windows(2) {
            let a = img.min + Vec2::new(w[0].0[0] * img.width(), w[0].0[1] * img.height());
            let b = img.min + Vec2::new(w[1].0[0] * img.width(), w[1].0[1] * img.height());
            let alpha = 1.0 - w[1].1.elapsed().as_secs_f32() / LASER_FADE;
            painter.line_segment([a, b], Line::new(5.0_f32, Color32::from_rgb(255, 40, 40).linear_multiply(alpha.max(0.0))));
        }
        ui.ctx().request_repaint();
    }
    let mut authors: Vec<String> = strokes.iter().map(|s| s.author.clone()).collect();
    authors.sort();
    authors.dedup();
    if !authors.is_empty() {
        painter.text(
            img.left_top() + Vec2::new(8.0, 8.0),
            Align2::LEFT_TOP,
            format!("✏ {}", authors.join(", ")),
            FontId::proportional(SCREEN_NOTE_FONT_SIZE),
            Color32::from_white_alpha(200),
        );
    }

    let to_norm = |pos: Pos2| -> [f32; 2] {
        [
            ((pos.x - img.min.x) / img.width()).clamp(-0.5, 1.5),
            ((pos.y - img.min.y) / img.height()).clamp(-0.5, 1.5),
        ]
    };

    // Aðdráttur með Ctrl+músarhjóli, færsla með mið- eða hægri hnappi.
    if resp.hovered() {
        let (scroll, ctrl) = ui.input(|i| (i.raw_scroll_delta.y, i.modifiers.ctrl));
        if scroll.abs() > 0.0 && ctrl {
            app.zoom = (app.zoom * (1.0 + scroll * 0.002)).clamp(0.25, 8.0);
        }
    }
    if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged_by(egui::PointerButton::Secondary) {
        app.pan += resp.drag_delta();
    }

    let playing = p.playing;
    let frame = p.frame;
    match app.tool {
        None => {
            if resp.clicked() {
                app.toggle_play();
            }
        }
        Some(Tool::Laser) => {
            if resp.dragged_by(egui::PointerButton::Primary) {
                if let Some(pos) = resp.interact_pointer_pos() {
                    app.laser.push((to_norm(pos), Instant::now()));
                }
            }
        }
        Some(Tool::Text) => {
            if resp.clicked() {
                if playing {
                    app.set_playing(false);
                }
                if let Some(pos) = resp.interact_pointer_pos() {
                    app.pending_text = Some((to_norm(pos), String::new()));
                }
            }
        }
        Some(Tool::Eraser) => {
            if resp.dragged_by(egui::PointerButton::Primary) || resp.clicked() {
                if playing {
                    app.set_playing(false);
                }
                if let Some(pos) = resp.interact_pointer_pos() {
                    let n = to_norm(pos);
                    let aspect = img.width() / img.height().max(1.0);
                    let ids: Vec<String> = strokes
                        .iter()
                        .filter(|s| s.author == me && stroke_hit(s, n, aspect, 0.015))
                        .map(|s| s.id.clone())
                        .collect();
                    if !ids.is_empty() {
                        app.remove_strokes(&ids);
                    }
                }
            }
        }
        Some(t) => {
            if resp.drag_started_by(egui::PointerButton::Primary) {
                if playing {
                    app.set_playing(false);
                }
                if let Some(pos) = resp.interact_pointer_pos() {
                    let n = to_norm(pos);
                    app.drawing = Some(Stroke {
                        id: new_id(&me),
                        author: me.clone(),
                        frame,
                        tool: t,
                        colour: app.settings.colour,
                        width: app.settings.line_width,
                        points: vec![n, n],
                        text: String::new(),
                        font_size: 0.0,
                        created: now_secs(),
                    });
                }
            }
            if resp.dragged_by(egui::PointerButton::Primary) {
                if let (Some(d), Some(pos)) = (&mut app.drawing, resp.interact_pointer_pos()) {
                    let n = to_norm(pos);
                    if d.tool == Tool::Brush {
                        let last = *d.points.last().unwrap();
                        let dx = (n[0] - last[0]) * img.width();
                        let dy = (n[1] - last[1]) * img.height();
                        if dx * dx + dy * dy > 4.0 {
                            d.points.push(n);
                        }
                    } else {
                        d.points = vec![d.points[0], n];
                    }
                }
            }
            if resp.drag_stopped() {
                if let Some(mut d) = app.drawing.take() {
                    d.frame = app.player.as_ref().map(|p| p.frame).unwrap_or(d.frame);
                    let a = d.points[0];
                    let b = *d.points.last().unwrap();
                    let len = ((a[0] - b[0]) * img.width()).hypot((a[1] - b[1]) * img.height());
                    if d.points.len() > 2 || len > 3.0 {
                        app.commit_stroke(d);
                    }
                }
            }
        }
    }

    // Textareitur fyrir textaverkfærið.
    let mut commit_text: Option<([f32; 2], String)> = None;
    let mut cancel_text = false;
    if let Some((pos, text)) = &mut app.pending_text {
        let screen = img.min + Vec2::new(pos[0] * img.width(), pos[1] * img.height());
        egui::Area::new(egui::Id::new("text_entry"))
            .fixed_pos(screen)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let r = ui.add(egui::TextEdit::singleline(text).hint_text(t("Texti á mynd", "Text on picture")).desired_width(220.0));
                    r.request_focus();
                    ui.horizontal(|ui| {
                        if ui.button(t("Setja inn", "Insert")).clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                            commit_text = Some((*pos, text.clone()));
                        }
                        if ui.button(t("Hætta við", "Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                            cancel_text = true;
                        }
                    });
                });
            });
    }
    if cancel_text {
        app.pending_text = None;
    }
    if let Some((pos, text)) = commit_text {
        app.pending_text = None;
        if !text.trim().is_empty() {
            let frame = app.player.as_ref().map(|p| p.frame).unwrap_or(0);
            app.commit_stroke(Stroke {
                id: new_id(&me),
                author: me.clone(),
                frame,
                tool: Tool::Text,
                colour: app.settings.colour,
                width: app.settings.line_width,
                points: vec![pos],
                text: text.trim().to_string(),
                font_size: app.settings.text_size.px(),
                created: now_secs(),
            });
        }
    }

    if let Some(t) = app.tool {
        painter.text(
            area.right_top() + Vec2::new(-10.0, 10.0),
            Align2::RIGHT_TOP,
            tf!("Verkfæri: {}", "Tool: {}", t.label()),
            FontId::proportional(13.0),
            ACCENT,
        );
    }
    // Lítill ferningur neðst í hægra horni: myndbandið á allan skjáinn
    let fb = Rect::from_min_size(area.right_bottom() - Vec2::new(34.0, 32.0), Vec2::new(26.0, 26.0));
    let fresp = ui.interact(fb, ui.id().with("review_full"), Sense::click());
    let hot = fresp.hovered();
    painter.rect_filled(fb, CornerRadius::same(4), Color32::from_black_alpha(if hot { 200 } else { 150 }));
    let st = Line::new(1.5_f32, if hot { Color32::WHITE } else { Color32::from_gray(210) });
    let k = fb.shrink(7.0);
    for (c, dx, dy) in [(k.left_top(), 1.0, 1.0), (k.right_top(), -1.0, 1.0), (k.right_bottom(), -1.0, -1.0), (k.left_bottom(), 1.0, -1.0)] {
        painter.line_segment([c, c + Vec2::new(dx * 4.0, 0.0)], st);
        painter.line_segment([c, c + Vec2::new(0.0, dy * 4.0)], st);
    }
    if fresp.on_hover_text(t("Allur skjárinn (Esc til baka)", "Full screen (Esc to go back)")).clicked() {
        app.review_fullscreen();
    }
    // Stærð myndbandsins í prósentum (100% = raunstærð), alltaf sýnd.
    let label = if percent >= 10.0 { format!("{percent:.0}%") } else { format!("{percent:.1}%") };
    let galley = painter.layout_no_wrap(label, FontId::proportional(12.0), Color32::from_gray(200));
    let pos = area.right_bottom() + Vec2::new(-44.0 - galley.size().x, -12.0 - galley.size().y);
    painter.rect_filled(
        Rect::from_min_size(pos, galley.size()).expand2(Vec2::new(5.0, 2.0)),
        CornerRadius::same(4),
        Color32::from_black_alpha(150),
    );
    painter.galley(pos, galley, Color32::from_gray(200));
}

/// Hversu nálægt merki á tímalínunni (í punktum) músin þarf að vera til að grípa það.
const SNAP_PX: f32 = 8.0;

fn ui_transport(app: &mut RynirApp, ui: &mut egui::Ui) {
    let mode = app.settings.time_display;
    let Some(p) = &app.player else { return };
    let last = p.last();
    let (lo, hi) = p.range();
    let width = ui.available_width();
    let (resp, painter) = ui.allocate_painter(Vec2::new(width, 34.0), Sense::click_and_drag());
    let r = resp.rect.shrink2(Vec2::new(6.0, 4.0));
    let x_of = |f: i64| r.left() + (f as f32 + 0.5) / (last + 1).max(1) as f32 * r.width();
    painter.rect_filled(r, CornerRadius::same(4), Color32::from_gray(22));
    // Merki: gult = teikning, rautt = opin athugasemd, grænt = lokið.
    let note_frames: HashSet<i64> = p.notes.iter().filter_map(|n| n.frame).collect();
    for f in &p.marked {
        let x = x_of(*f);
        let has_note = note_frames.contains(f);
        let open = p
            .notes
            .iter()
            .any(|n| n.frame == Some(*f) && n.reply_to.is_none() && !p.review.note_status(&n.id).0);
        let col = if !has_note {
            Color32::from_rgb(255, 214, 10)
        } else if open {
            OPEN_RED
        } else {
            DONE
        };
        painter.line_segment([Pos2::new(x, r.top() + 2.0), Pos2::new(x, r.bottom() - 2.0)], Line::new(2.0_f32, col));
        painter.circle_filled(Pos2::new(x, r.top() + 3.0), 3.0, col);
    }
    let px = x_of(p.frame);
    painter.line_segment([Pos2::new(px, r.top() - 2.0), Pos2::new(px, r.bottom() + 2.0)], Line::new(2.0_f32, Color32::WHITE));
    // Grip: nálægt merki (athugasemd eða teikning) festist hvíta línan á merkinu.
    // Shift heldur músinni frjálsri.
    let no_snap = ui.input(|i| i.modifiers.shift);
    let frame_at = |x: f32| -> (i64, Option<i64>) {
        let raw = ((((x - r.left()) / r.width()) * (last + 1) as f32).floor() as i64).clamp(0, last);
        if no_snap {
            return (raw, None);
        }
        let near = p
            .marked
            .iter()
            .map(|f| (*f, (x_of(*f) - x).abs()))
            .filter(|(_, d)| *d <= SNAP_PX)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(f, _)| f);
        match near {
            Some(f) => (f, Some(f)),
            None => (raw, None),
        }
    };
    let mut seek_to: Option<i64> = None;
    if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            seek_to = Some(frame_at(pos.x).0);
        }
    }
    if let Some(h) = resp.hover_pos() {
        let (f, snapped) = frame_at(h.x);
        if let Some(sf) = snapped {
            // Sýna að músin grípur merkið.
            let sx = x_of(sf);
            painter.circle_stroke(Pos2::new(sx, r.top() + 3.0), 6.0, Line::new(1.5_f32, Color32::WHITE));
            painter.line_segment(
                [Pos2::new(sx, r.top() + 2.0), Pos2::new(sx, r.bottom() - 2.0)],
                Line::new(1.0_f32, Color32::from_white_alpha(160)),
            );
        }
        let label = fmt_frame(f, &p.info, mode);
        let galley = painter.layout_no_wrap(label, FontId::monospace(11.0), Color32::WHITE);
        let pos = Pos2::new((h.x - galley.size().x / 2.0).clamp(r.left(), r.right() - galley.size().x), r.center().y - galley.size().y / 2.0);
        painter.rect_filled(Rect::from_min_size(pos, galley.size()).expand(3.0), CornerRadius::same(3), Color32::from_black_alpha(200));
        painter.galley(pos, galley, Color32::WHITE);
    }
    let drag_start = resp.drag_started();
    let drag_end = resp.drag_stopped();
    let clicked = resp.clicked();

    let playing = p.playing;
    let tc = fmt_frame(p.frame, &p.info, mode);
    let dur = fmt_frame(last, &p.info, mode);
    let fps = p.info.fps;
    let mut act_play = false;
    let mut act_step: i64 = 0;
    let mut act_seek: Option<i64> = None;
    let mut vol_changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let big = |s: &str| egui::Button::new(RichText::new(s).size(16.0)).min_size(Vec2::new(34.0, 28.0));
        if ui.add(big("⏮")).on_hover_text(t("Fara á byrjun  Home", "Go to start  Home")).clicked() {
            act_seek = Some(lo);
        }
        if ui.add(big("⏴")).on_hover_text(t("Rammi til baka  ←", "Frame back  ←")).clicked() {
            act_step = -1;
        }
        let pb = egui::Button::new(RichText::new(if playing { "⏸" } else { "▶" }).size(18.0).color(Color32::WHITE))
            .fill(HIGHLIGHT)
            .min_size(Vec2::new(44.0, 28.0));
        if ui.add(pb).on_hover_text(t("Spila / stöðva  Bil", "Play / pause  Space")).clicked() {
            act_play = true;
        }
        if ui.add(big("⏵")).on_hover_text(t("Rammi áfram  →", "Frame forward  →")).clicked() {
            act_step = 1;
        }
        if ui.add(big("⏭")).on_hover_text(t("Fara á enda  End", "Go to end  End")).clicked() {
            act_seek = Some(hi);
        }
        ui.add_space(8.0);
        let tc_resp = ui
            .add(egui::Label::new(RichText::new(format!("{tc} / {dur}")).monospace().size(14.0)).sense(Sense::click()))
            .on_hover_text(t("Smelltu til að skipta um tímasnið (Ctrl+T)", "Click to change the time format (Ctrl+T)"));
        if tc_resp.clicked() {
            app.settings.time_display = next_time_display(app.settings.time_display);
        }
        tc_resp.on_hover_text(tf!("{fps:.3} rammar á sekúndu", "{fps:.3} frames per second"));
        ui.add_space(6.0);
        egui::ComboBox::from_id_salt("playmode")
            .width(128.0)
            .selected_text(match app.settings.play_mode {
                PlayMode::Loop => t("Lykkja", "Loop"),
                PlayMode::PingPong => t("Fram og til baka", "Ping-pong"),
                PlayMode::Once => t("Einu sinni", "Play once"),
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.settings.play_mode, PlayMode::Loop, t("Lykkja", "Loop"));
                ui.selectable_value(&mut app.settings.play_mode, PlayMode::PingPong, t("Fram og til baka", "Ping-pong"));
                ui.selectable_value(&mut app.settings.play_mode, PlayMode::Once, t("Einu sinni", "Play once"));
            });
        ui.add_space(6.0);
        // Tungumál (hljóðrás) og texti, ef myndbandið býður upp á það
        let tracks = app.player.as_ref().and_then(|p| p.tracks.clone());
        if let Some(tr) = tracks {
            let (cur_audio, cur_sub) = app.player.as_ref().map(|p| (p.audio_track, p.sub)).unwrap_or((None, None));
            let (pick_audio, pick_sub) = crate::tracks::track_pickers(ui, "review", &tr, cur_audio, cur_sub);
            if let Some(n) = pick_audio {
                app.choose_audio(n);
            }
            if let Some(i) = pick_sub {
                app.choose_sub(i);
            }
            if let Some(e) = &app.sub_error {
                ui.label(RichText::new("⚠").color(OPEN_RED)).on_hover_text(e.clone());
            }
        }
        let icon = if app.settings.muted || app.settings.volume == 0.0 { "🔇" } else { "🔊" };
        let mute = ui.button(icon).on_hover_text(t("Hljóð af/á", "Sound off/on")).clicked();
        if mute {
            app.settings.muted = !app.settings.muted;
        }
        ui.spacing_mut().slider_width = 80.0;
        let changed = ui
            .add(egui::Slider::new(&mut app.settings.volume, 0.0..=1.0).show_value(false))
            .on_hover_text(t("Hljóðstyrkur", "Volume"))
            .changed();
        vol_changed = changed || mute;
    });

    if vol_changed {
        let v = app.volume();
        if let Some(a) = &app.audio {
            a.set_volume(v);
        }
    }
    if drag_start {
        app.scrubbing = true;
        app.stop_audio();
    }
    if let Some(f) = seek_to {
        if let Some(p) = &mut app.player {
            p.frame = f.clamp(0, last);
        }
    }
    if drag_end || clicked {
        app.scrubbing = false;
        if let Some(p) = &app.player {
            let f = p.frame;
            app.seek(f);
        }
    }
    if act_play {
        app.toggle_play();
    }
    if act_step != 0 {
        app.step(act_step);
    }
    if let Some(f) = act_seek {
        app.seek(f);
    }
}

fn ui_welcome(app: &mut RynirApp, ui: &mut egui::Ui, _ctx: &egui::Context) {
    let area = ui.available_rect_before_wrap();
    ui.painter().rect_filled(area, CornerRadius::ZERO, VIEWER_BG);
    let card = Rect::from_center_size(area.center(), Vec2::new(560.0_f32.min(area.width() - 40.0), 320.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(card));
    egui::Frame::default()
        .fill(PANEL)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(24))
        .stroke(Line::new(1.0_f32, Color32::from_gray(55)))
        .show(&mut child, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("▶").size(40.0).color(ACCENT));
                ui.heading(RichText::new(t("Velkomin í ReelNotes", "Welcome to ReelNotes")).size(24.0).strong());
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t(
                        "Skoðaðu myndbönd úr sameiginlegri möppu, teiknaðu á ramma og skrifaðu hvað þarf að breyta. Allir á vinnustaðnum sjá athugasemdirnar.",
                        "Watch videos from a shared folder, draw on frames and write what needs to change. Everyone at work sees the notes.",
                    ))
                    .color(TEXT_DIM),
                );
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("🌐").color(TEXT_DIM));
                ui.selectable_value(&mut app.settings.language, Lang::Is, Lang::Is.native_name());
                ui.selectable_value(&mut app.settings.language, Lang::En, Lang::En.native_name());
            });
            ui.add_space(6.0);
            ui.label(RichText::new(t("Nafnið þitt", "Your name")).strong());
            let name = ui.add(
                egui::TextEdit::singleline(&mut app.settings.user_name)
                    .hint_text(t("t.d. Anna", "e.g. Anna"))
                    .desired_width(f32::INFINITY),
            );
            ui.label(
                RichText::new(t(
                    "Nafnið birtist við athugasemdirnar þínar. ReelNotes man það og spyr ekki aftur.",
                    "Your name is shown with your notes. ReelNotes remembers it and won't ask again.",
                ))
                    .small()
                    .color(TEXT_DIM),
            );
            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                let ok = !app.settings.user_name.trim().is_empty();
                let enter = name.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let b = egui::Button::new(RichText::new(t("Byrja", "Start")).size(16.0).color(Color32::WHITE))
                    .fill(HIGHLIGHT)
                    .min_size(Vec2::new(160.0, 34.0));
                if (ui.add_enabled(ok, b).clicked() || enter) && ok {
                    app.settings.user_name = app.settings.user_name.trim().to_string();
                    app.settings.first_run_done = true;
                }
            });
        });
}

fn ui_empty(app: &mut RynirApp, ui: &mut egui::Ui) {
    let area = ui.available_rect_before_wrap();
    let painter = ui.painter();
    painter.rect_filled(area, CornerRadius::ZERO, VIEWER_BG);
    let c = area.center();
    painter.text(c + Vec2::new(0.0, -30.0), Align2::CENTER_CENTER, "▶", FontId::proportional(56.0), Color32::from_gray(60));
    let (msg, col) = match &app.open_error {
        Some(e) => (e.clone(), OPEN_RED),
        None if app.settings.shared_folder.trim().is_empty() => {
            (t("Opnaðu myndband með Ctrl+O eða límdu slóð á möppu í safnið", "Open a video with Ctrl+O or paste a folder path into the library").to_string(), TEXT_DIM)
        }
        None => (t("Veldu myndband úr safninu vinstra megin", "Pick a video from the library on the left").to_string(), TEXT_DIM),
    };
    painter.text(c + Vec2::new(0.0, 30.0), Align2::CENTER_CENTER, msg, FontId::proportional(17.0), col);
    painter.text(
        c + Vec2::new(0.0, 58.0),
        Align2::CENTER_CENTER,
        t(
            "Bil = spila · örvalyklar = rammi · Alt+1 = pensill · Ctrl+N = athugasemdir",
            "Space = play · arrow keys = frame · Alt+1 = brush · Ctrl+N = notes",
        ),
        FontId::proportional(13.0),
        Color32::from_gray(90),
    );
}

fn ui_settings(app: &mut RynirApp, ctx: &egui::Context) {
    let mut open = app.show_settings;
    let mut apply_folder = false;
    let mut find_tools = false;
    egui::Window::new(t("Stillingar", "Settings"))
        .id(egui::Id::new("settings_window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .show(ctx, |ui| {
            egui::Grid::new("settings").num_columns(2).spacing([12.0, 10.0]).show(ui, |ui| {
                ui.label("Tungumál / Language");
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut app.settings.language, Lang::Is, Lang::Is.native_name());
                    ui.selectable_value(&mut app.settings.language, Lang::En, Lang::En.native_name());
                });
                ui.end_row();
                ui.label(t("Nafnið mitt", "My name"));
                ui.add(egui::TextEdit::singleline(&mut app.settings.user_name).desired_width(280.0));
                ui.end_row();
                ui.label(t("Heimamappa (sameiginleg)", "Home folder (shared)"));
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut app.folder_input).desired_width(220.0));
                    if ui.button(t("Nota", "Use")).clicked() {
                        apply_folder = true;
                    }
                });
                ui.end_row();
                ui.label(t("Mappa með ffmpeg", "ffmpeg folder"));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.settings.ffmpeg_dir)
                            .hint_text(t("sjálfvirkt", "automatic"))
                            .desired_width(220.0),
                    );
                    if ui.button(t("Leita", "Find")).clicked() {
                        find_tools = true;
                    }
                });
                ui.end_row();
                ui.label(t("Leturstærð athugasemda", "Note font size"));
                ui.add(egui::Slider::new(
                    &mut app.settings.note_font_size,
                    crate::settings::NOTE_FONT_MIN..=crate::settings::NOTE_FONT_MAX,
                ));
                ui.end_row();
                ui.label(t("Hæð athugasemda", "Note height"));
                ui.add(
                    egui::Slider::new(
                        &mut app.settings.note_cell_height,
                        crate::settings::NOTE_HEIGHT_MIN..=crate::settings::NOTE_HEIGHT_MAX,
                    )
                    .suffix(" px"),
                );
                ui.end_row();
                ui.label(t("Uppfæra athugasemdir á", "Refresh notes every"));
                ui.add(egui::Slider::new(&mut app.settings.refresh_seconds, 2.0..=30.0).suffix(" s"));
                ui.end_row();
            });
            ui.separator();
            // Vélbúnaðarhröðun (skjákortið) við útflutning og þjöppun
            let ff = app.tools.as_ref().map(|t| t.ffmpeg.clone());
            if crate::hw::ui_toggle(ui, ff.as_deref()) {
                app.settings.gpu = crate::hw::enabled();
            }
            ui.separator();
            match &app.tools {
                Some(t) => ui.label(RichText::new(format!("✔ ffmpeg: {}", t.ffmpeg.display())).small().color(DONE)),
                None => ui.label(RichText::new(t("✖ ffmpeg fannst ekki", "✖ ffmpeg not found")).small().color(OPEN_RED)),
            };
            ui.label(
                RichText::new(tf!(
                    "Athugasemdir eru geymdar í möppunni „{REVIEW_DIR_NAME}“ við hlið hvers myndbands, ein sameiginleg skrá á hvert myndband.",
                    "Notes are stored in the “{REVIEW_DIR_NAME}” folder next to each video, one shared file per video."
                ))
                .small()
                .color(TEXT_DIM),
            );
        });
    if find_tools {
        app.tools = Tools::find(&app.settings.ffmpeg_dir);
    }
    if apply_folder {
        let f = app.folder_input.clone();
        app.set_folder(ctx, f);
        app.reopen_if_renamed();
    }
    if !open {
        app.reopen_if_renamed();
    }
    app.show_settings = open;
}

fn ui_help(app: &mut RynirApp, ctx: &egui::Context) {
    let mut open = app.show_help;
    egui::Window::new(t("Flýtilyklar", "Keyboard shortcuts")).id(egui::Id::new("help_window")).open(&mut open).collapsible(false).show(ctx, |ui| {
        egui::Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
            for (k, d) in [
                (t("Bil", "Space"), t("Spila / stöðva", "Play / pause")),
                ("← / →", t("Einn rammi til baka / áfram", "One frame back / forward")),
                ("Shift+← / →", t("10 rammar", "10 frames")),
                ("Home / End", t("Byrjun / endir", "Start / end")),
                ("Ctrl+← / →", t("Fyrri / næsti merkti rammi", "Previous / next marked frame")),
                ("PgUp / PgDn", t("Fyrra / næsta myndband", "Previous / next video")),
                ("Ctrl+L / Ctrl+P / Ctrl+Shift+O", t("Lykkja / fram og til baka / einu sinni", "Loop / ping-pong / play once")),
                ("Ctrl+T", t("Skipta um tímasnið", "Change time format")),
                (t("Shift + draga á tímalínu", "Shift + drag on timeline"), t("Fara framhjá merkjum án þess að grípa þau", "Move past markers without snapping to them")),
                ("Ctrl+1 / Ctrl+2", t("Flipinn Rýna / Klippa", "Review / Edit tab")),
                (t("S (í Klippa)", "S (in Edit)"), t("Skera klippu í tvennt við spilunarlínuna", "Split the clip at the playhead")),
                (t("Delete (í Klippa)", "Delete (in Edit)"), t("Fjarlægja valda klippu", "Remove the selected clip")),
                (t("Delete (í Rýna)", "Delete (in Review)"), t("Eyða opna myndbandinu (spyr fyrst; á Mac Cmd+Backspace)", "Delete the open video (asks first; on a Mac Cmd+Backspace)")),
                (t("Draga myndband úr safninu", "Drag a video from the library"), t("Afrita það í Explorer/Finder, tölvupóst eða annað forrit", "Copy it into Explorer/Finder, an email or another app")),
                ("Alt+1..6, 9, 0", t("Pensill, ör, hringur, ferningur, strokleður, texti, lína, leysir", "Brush, arrow, circle, square, eraser, text, line, laser")),
                ("Ctrl+Z / Ctrl+Shift+Z", t("Afturkalla / endurgera", "Undo / redo")),
                ("Ctrl+E", t("Hreinsa mínar teikningar á ramma", "Clear my drawings on frame")),
                ("= / - / Backspace", t("Aðdráttur inn / út / passa", "Zoom in / out / fit")),
                ("Ctrl+N / Ctrl+Shift+L", t("Athugasemdir / safn", "Notes / library")),
                ("Ctrl+F", t("Allur skjárinn", "Full screen")),
                ("Ctrl+O", t("Opna myndband", "Open video")),
                ("Alt+← / → / ↑", t("Safn: til baka / áfram / upp um möppu", "Library: back / forward / up a folder")),
                ("Alt+D", t("Safn: fara í slóðareitinn", "Library: go to the path box")),
                ("Ctrl+V", t("Líma slóð á möppu eða myndband og fara þangað", "Paste a folder or video path and go there")),
            ] {
                ui.label(RichText::new(k).monospace().color(ACCENT));
                ui.label(d);
                ui.end_row();
            }
        });
        if cfg!(target_os = "macos") {
            ui.add_space(6.0);
            ui.label(
                RichText::new(t(
                    "Á Mac: notaðu Cmd í stað Ctrl og Option í stað Alt.",
                    "On a Mac: use Cmd instead of Ctrl and Option instead of Alt.",
                ))
                .color(TEXT_DIM),
            );
        }
    });
    app.show_help = open;
}

fn tool_button(ui: &mut egui::Ui, selected: bool, tool: Option<Tool>, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let bg = if selected {
        ACCENT
    } else if resp.hovered() {
        BORDER
    } else {
        PANEL_2
    };
    let c = if selected { Color32::WHITE } else { Color32::from_gray(215) };
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(5), bg);
    draw_tool_icon(p, r.shrink(8.0), tool, c);
    resp.on_hover_text(tip).clicked()
}

/// Einföld tákn teiknuð með línum, svo þau birtist óháð letri.
fn draw_tool_icon(p: &egui::Painter, r: Rect, tool: Option<Tool>, c: Color32) {
    let at = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
    let thin = Line::new(1.6_f32, c);
    match tool {
        None => {
            let pts = vec![
                at(0.2, 0.0),
                at(0.2, 0.85),
                at(0.4, 0.66),
                at(0.56, 1.0),
                at(0.7, 0.93),
                at(0.54, 0.6),
                at(0.82, 0.6),
            ];
            p.add(egui::Shape::closed_line(pts, thin));
        }
        Some(Tool::Brush) => {
            p.line_segment([at(0.15, 0.85), at(0.8, 0.2)], Line::new(4.0_f32, c));
            p.line_segment([at(0.8, 0.2), at(0.92, 0.08)], Line::new(2.0_f32, c));
            p.circle_filled(at(0.12, 0.88), 1.8, c);
        }
        Some(Tool::Arrow) => {
            p.line_segment([at(0.1, 0.9), at(0.9, 0.1)], thin);
            p.line_segment([at(0.9, 0.1), at(0.45, 0.12)], thin);
            p.line_segment([at(0.9, 0.1), at(0.88, 0.55)], thin);
        }
        Some(Tool::Circle) => {
            p.circle_stroke(r.center(), r.width() / 2.0, thin);
        }
        Some(Tool::Square) => {
            p.rect_stroke(r.shrink(1.0), CornerRadius::ZERO, thin, StrokeKind::Middle);
        }
        Some(Tool::Line) => {
            p.line_segment([at(0.05, 0.95), at(0.95, 0.05)], Line::new(2.0_f32, c));
        }
        Some(Tool::Text) => {
            p.text(r.center(), Align2::CENTER_CENTER, "T", FontId::proportional(17.0), c);
        }
        Some(Tool::Eraser) => {
            let body = vec![at(0.05, 0.62), at(0.5, 0.15), at(0.95, 0.55), at(0.52, 0.98)];
            p.add(egui::Shape::closed_line(body, thin));
            p.add(egui::Shape::convex_polygon(
                vec![at(0.05, 0.62), at(0.28, 0.38), at(0.73, 0.78), at(0.52, 0.98)],
                c,
                Line::NONE,
            ));
        }
        Some(Tool::Laser) => {
            p.circle_filled(r.center(), 3.5, Color32::from_rgb(255, 70, 70));
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let d = Vec2::new(a.cos(), a.sin());
                p.line_segment([r.center() + d * 6.0, r.center() + d * (r.width() / 2.0)], Line::new(1.3_f32, c));
            }
        }
    }
}

fn ellipse_points(a: Pos2, b: Pos2) -> Vec<Pos2> {
    let c = Pos2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let rx = (a.x - b.x).abs() / 2.0;
    let ry = (a.y - b.y).abs() / 2.0;
    (0..=64)
        .map(|i| {
            let t = i as f32 / 64.0 * std::f32::consts::TAU;
            Pos2::new(c.x + rx * t.cos(), c.y + ry * t.sin())
        })
        .collect()
}

fn draw_stroke(painter: &egui::Painter, img: Rect, s: &Stroke) {
    let col = c32(s.colour);
    let w = (s.width * img.height() / 1080.0).max(1.0);
    let pts: Vec<Pos2> = s
        .points
        .iter()
        .map(|p| Pos2::new(img.min.x + p[0] * img.width(), img.min.y + p[1] * img.height()))
        .collect();
    if pts.is_empty() {
        return;
    }
    let line = Line::new(w, col);
    match s.tool {
        Tool::Brush | Tool::Line => {
            for p in &pts {
                painter.circle_filled(*p, w / 2.0, col);
            }
            if pts.len() > 1 {
                painter.add(egui::Shape::line(pts, line));
            }
        }
        Tool::Arrow => {
            let (a, b) = (pts[0], *pts.last().unwrap());
            painter.line_segment([a, b], line);
            let d = b - a;
            if d.length() > 1.0 {
                let ang = d.y.atan2(d.x);
                let head = (w * 4.0).max(12.0);
                for off in [-0.5f32, 0.5] {
                    let q = Pos2::new(b.x - head * (ang + off).cos(), b.y - head * (ang + off).sin());
                    painter.line_segment([b, q], line);
                    painter.circle_filled(q, w / 2.0, col);
                }
                painter.circle_filled(b, w / 2.0, col);
            }
        }
        Tool::Square => {
            let r = Rect::from_two_pos(pts[0], *pts.last().unwrap());
            painter.rect_stroke(r, CornerRadius::ZERO, line, StrokeKind::Middle);
        }
        Tool::Circle => {
            painter.add(egui::Shape::line(ellipse_points(pts[0], *pts.last().unwrap()), line));
        }
        Tool::Text => {
            let size = (s.font_size * img.height() / 1080.0).max(8.0);
            let galley = painter.layout_no_wrap(s.text.clone(), FontId::proportional(size), col);
            let bg = Rect::from_min_size(pts[0], galley.size()).expand(3.0);
            painter.rect_filled(bg, CornerRadius::same(3), Color32::from_black_alpha(110));
            painter.galley(pts[0], galley, col);
        }
        Tool::Eraser | Tool::Laser => {}
    }
}

fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2], aspect: f32) -> f32 {
    let (px, py) = (p[0] * aspect, p[1]);
    let (ax, ay) = (a[0] * aspect, a[1]);
    let (bx, by) = (b[0] * aspect, b[1]);
    let (dx, dy) = (bx - ax, by - ay);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((px - ax) * dx + (py - ay) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (cx, cy) = (ax + t * dx, ay + t * dy);
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

fn stroke_hit(s: &Stroke, p: [f32; 2], aspect: f32, tol: f32) -> bool {
    let tol = tol + s.width / 1080.0 / 2.0;
    let pts = &s.points;
    if pts.is_empty() {
        return false;
    }
    let a = pts[0];
    let b = *pts.last().unwrap();
    match s.tool {
        Tool::Brush | Tool::Line => {
            if pts.len() == 1 {
                return seg_dist(p, a, a, aspect) < tol;
            }
            pts.windows(2).any(|w| seg_dist(p, w[0], w[1], aspect) < tol)
        }
        Tool::Arrow => seg_dist(p, a, b, aspect) < tol,
        Tool::Square => {
            let c = [[a[0], a[1]], [b[0], a[1]], [b[0], b[1]], [a[0], b[1]], [a[0], a[1]]];
            c.windows(2).any(|w| seg_dist(p, w[0], w[1], aspect) < tol)
        }
        Tool::Circle => {
            let e: Vec<[f32; 2]> = (0..=48)
                .map(|i| {
                    let t = i as f32 / 48.0 * std::f32::consts::TAU;
                    [
                        (a[0] + b[0]) / 2.0 + (a[0] - b[0]).abs() / 2.0 * t.cos(),
                        (a[1] + b[1]) / 2.0 + (a[1] - b[1]).abs() / 2.0 * t.sin(),
                    ]
                })
                .collect();
            e.windows(2).any(|w| seg_dist(p, w[0], w[1], aspect) < tol)
        }
        Tool::Text => {
            let h = s.font_size / 1080.0;
            let w = h * 0.55 * s.text.chars().count() as f32 / aspect;
            p[0] >= a[0] - tol && p[0] <= a[0] + w + tol && p[1] >= a[1] - tol && p[1] <= a[1] + h + tol
        }
        _ => false,
    }
}
