//! Safnlisti, athugasemdaspjald (með „Samþykkt“ og „Til:“) og tilkynningar.

use crate::app::*;
use crate::egui;
use crate::i18n::t;
use crate::review::{same_user, Note, ReviewState};
use crate::tf;
use egui::{Align2, Color32, CornerRadius, Key, RichText, Sense, Stroke as Line, Vec2};
use std::path::PathBuf;

pub const READY: Color32 = Color32::from_rgb(0xF5, 0xC2, 0x42);

/// „Ctrl“ á Windows, „Cmd“ á Mac.
pub fn cmd() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd"
    } else {
        "Ctrl"
    }
}

pub fn state_colour(s: &ReviewState) -> Color32 {
    match s {
        ReviewState::New => TEXT_DIM,
        ReviewState::Open(_) => OPEN_RED,
        ReviewState::Ready => READY,
        ReviewState::Approved(..) => DONE,
    }
}

pub fn pill(ui: &mut egui::Ui, text: &str, fill: Color32, fg: Color32) {
    egui::Frame::default()
        .fill(fill)
        .corner_radius(CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(7, 1))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().strong().color(fg));
        });
}

// ------------------------------------------------------------ athugasemdir

enum NoteAction {
    Jump(i64),
    SetDone(String, bool),
    Reply(String),
    Delete(String),
}

fn approval_card(app: &mut RynirApp, ui: &mut egui::Ui) {
    let Some(p) = &app.player else { return };
    let state = p.review.state();
    let total = p.notes.iter().filter(|n| n.reply_to.is_none()).count();
    let mut approve = false;
    let mut unapprove = false;
    let mut ask = false;
    let mut cancel = false;
    let confirm = app.approve_confirm;
    let col = match &state {
        ReviewState::Approved(..) => DONE,
        ReviewState::Ready => READY,
        ReviewState::Open(_) => OPEN_RED,
        ReviewState::New => Color32::from_gray(80),
    };
    egui::Frame::default()
        .fill(col.linear_multiply(0.12))
        .stroke(Line::new(1.0_f32, col))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            match &state {
                ReviewState::Approved(by, at) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(t("✔ Samþykkt", "✔ Approved")).size(18.0).strong().color(DONE));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button(t("Afturkalla", "Withdraw"))
                                .on_hover_text(t("Opna útgáfuna aftur", "Reopen this version"))
                                .clicked()
                            {
                                unapprove = true;
                            }
                        });
                    });
                    ui.label(RichText::new(tf!("af {by} · {}", "by {by} · {}", fmt_date(*at))).small().color(TEXT_DIM));
                }
                other => {
                    let done = total - match other {
                        ReviewState::Open(n) => *n,
                        _ => 0,
                    };
                    let title = match other {
                        ReviewState::Open(n) if *n == 1 => t("1 atriði eftir að laga", "1 item left to fix").to_string(),
                        ReviewState::Open(n) => tf!("{n} atriði eftir að laga", "{n} items left to fix"),
                        ReviewState::Ready => t("Allt lagað – tilbúið til samþykktar", "All fixed – ready for approval").to_string(),
                        _ => t("Engar athugasemdir enn", "No notes yet").to_string(),
                    };
                    ui.label(RichText::new(title).strong().color(col));
                    if total > 0 {
                        ui.add(
                            egui::ProgressBar::new(done as f32 / total as f32)
                                .desired_height(6.0)
                                .fill(if done == total { DONE } else { ACCENT }),
                        );
                        ui.label(RichText::new(tf!("{done} af {total} lokið", "{done} of {total} done")).small().color(TEXT_DIM));
                    }
                    if confirm {
                        ui.label(
                            RichText::new(t("Enn eru opnar athugasemdir. Viltu samþykkja samt?", "There are still open notes. Approve anyway?"))
                                .small()
                                .color(OPEN_RED),
                        );
                        ui.horizontal(|ui| {
                            let b = egui::Button::new(RichText::new(t("Já, samþykkja", "Yes, approve")).color(Color32::WHITE)).fill(DONE);
                            if ui.add(b).clicked() {
                                approve = true;
                            }
                            if ui.button(t("Hætta við", "Cancel")).clicked() {
                                cancel = true;
                            }
                        });
                    } else {
                        let ready = !matches!(other, ReviewState::Open(_));
                        let b = egui::Button::new(
                            RichText::new(t("✔  Samþykkt", "✔  Approve")).size(16.0).strong().color(Color32::WHITE),
                        )
                        .fill(if ready { DONE } else { DONE.linear_multiply(0.45) })
                        .min_size(Vec2::new(ui.available_width(), 34.0));
                        let hint = if ready {
                            t("Merkja útgáfuna samþykkta – allir sjá það strax", "Mark this version approved – everyone sees it at once")
                        } else {
                            t("Enn eru opnar athugasemdir", "There are still open notes")
                        };
                        if ui.add(b).on_hover_text(hint).clicked() {
                            if ready {
                                approve = true;
                            } else {
                                ask = true;
                            }
                        }
                    }
                }
            }
        });
    if approve {
        app.set_approved(true);
    }
    if unapprove {
        app.set_approved(false);
    }
    if ask {
        app.approve_confirm = true;
    }
    if cancel {
        app.approve_confirm = false;
    }
}

pub fn ui_notes(app: &mut RynirApp, ui: &mut egui::Ui) {
    ui.add_space(6.0);
    if app.player.is_none() {
        ui.heading(RichText::new(t("Athugasemdir", "Notes")).size(17.0));
        ui.add_space(8.0);
        ui.label(RichText::new(t("Opnaðu myndband til að sjá og skrifa athugasemdir.", "Open a video to see and write notes.")).color(TEXT_DIM));
        return;
    }
    ui.heading(RichText::new(t("Athugasemdir", "Notes")).size(17.0));
    ui.add_space(4.0);
    approval_card(app, ui);
    ui.add_space(6.0);

    let Some(p) = &app.player else { return };
    let users = p.review.users();
    let me = app.settings.user_name.clone();
    let mode = app.settings.time_display;
    let seen_before = p.seen_before;
    let font = app.settings.note_font_size;
    let cell_h = app.settings.note_cell_height;
    if !users.is_empty() {
        ui.label(RichText::new(tf!("Frá: {}", "From: {}", users.join(", "))).small().color(TEXT_DIM));
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.selectable_value(&mut app.note_filter, NoteFilter::All, t("Allar", "All"));
        ui.selectable_value(&mut app.note_filter, NoteFilter::Open, t("Opnar", "Open"));
        ui.selectable_value(&mut app.note_filter, NoteFilter::ForMe, t("Til mín", "For me"));
        ui.selectable_value(&mut app.note_filter, NoteFilter::Done, t("Lokið", "Done"));
    });
    ui.separator();

    let mut actions: Vec<NoteAction> = Vec::new();
    let frame_now = p.frame;
    let tc_now = fmt_frame(frame_now, &p.info, mode);
    let reply_text = app
        .reply_to
        .as_ref()
        .and_then(|r| p.notes.iter().find(|n| &n.id == r))
        .map(|n| format!("{}: {}", n.author, n.text.lines().next().unwrap_or("")));
    let mut submit = false;
    let mut cancel_reply = false;
    let filter = app.note_filter;
    // Fólk sem hægt er að pinga: þeir sem eru með ReelNotes opið á netinu (fyrst) og þeir
    // sem hafa skrifað athugasemdir.
    let online = app.online_users();
    let candidates: Vec<String> = app
        .ping_candidates()
        .into_iter()
        .chain(users.iter().cloned())
        .filter(|u| !same_user(u, &me))
        .fold(Vec::new(), |mut v, u| {
            if !v.iter().any(|x: &String| same_user(x, &u)) {
                v.push(u);
            }
            v
        });
    let label_for = |u: &str| if online.iter().any(|o| same_user(o, u)) { format!("• {u}") } else { u.to_string() };
    let draft = &mut app.note_draft;
    let on_frame = &mut app.note_on_frame;
    let note_to = &mut app.note_to;
    egui::TopBottomPanel::bottom("composer")
        .frame(egui::Frame::default().fill(PANEL).inner_margin(egui::Margin::symmetric(0, 8)))
        .show_inside(ui, |ui| {
            if let Some(rt) = &reply_text {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tf!("↪ Svar við {rt}", "↪ Reply to {rt}")).small().color(ACCENT));
                    if ui.small_button("✖").clicked() {
                        cancel_reply = true;
                    }
                });
            } else {
                ui.checkbox(on_frame, tf!("Á ramma {tc_now}", "On frame {tc_now}"))
                    .on_hover_text(t("Án haks á athugasemdin við allt myndbandið", "Unticked, the note applies to the whole video"));
            }
            // Viðtakendur
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.label(RichText::new(t("Til:", "To:")).color(TEXT_DIM));
                if note_to.is_empty() {
                    ui.label(RichText::new(t("allra", "everyone")).color(TEXT_DIM));
                }
                let mut remove = None;
                for (i, u) in note_to.iter().enumerate() {
                    let b = egui::Button::new(RichText::new(format!("{u}  ✖")).small().color(Color32::WHITE))
                        .fill(ACCENT.linear_multiply(0.8))
                        .corner_radius(CornerRadius::same(9));
                    if ui.add(b).on_hover_text(t("Fjarlægja", "Remove")).clicked() {
                        remove = Some(i);
                    }
                }
                if let Some(i) = remove {
                    note_to.remove(i);
                }
                let left: Vec<&String> = candidates
                    .iter()
                    .filter(|c| !note_to.iter().any(|t| same_user(t, c)))
                    .collect();
                egui::ComboBox::from_id_salt("note_to")
                    .selected_text(t("+ Bæta við", "+ Add"))
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for c in left {
                            let lbl = label_for(c);
                            let txt = if lbl.starts_with('•') { RichText::new(lbl).color(DONE) } else { RichText::new(lbl) };
                            if ui.selectable_label(false, txt).on_hover_text(if online.iter().any(|o| same_user(o, c)) { t("Með ReelNotes opið á netinu núna", "Has ReelNotes open on the network now") } else { t("Ekki með ReelNotes opið – fær pingið um leið og það er opnað", "Doesn't have ReelNotes open – gets the ping as soon as they open it") }).clicked() {
                                note_to.push(c.clone());
                            }
                        }
                        // Nafn sem er ekki á listanum (t.d. einhver sem hefur aldrei verið á netinu)
                        ui.separator();
                        let id = egui::Id::new("note_to_new_name");
                        let mut name: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                        let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text(t("Annað nafn…", "Other name…")).desired_width(150.0));
                        let add = (r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) || ui.add_enabled(!name.trim().is_empty(), egui::Button::new(t("Bæta við", "Add"))).clicked();
                        if add && !name.trim().is_empty() {
                            let n = name.trim().to_string();
                            if !note_to.iter().any(|x| same_user(x, &n)) {
                                note_to.push(n);
                            }
                            name.clear();
                            ui.close_menu();
                        }
                        ui.data_mut(|d| d.insert_temp(id, name));
                    });
            });
            let resp = ui.add(
                egui::TextEdit::multiline(draft)
                    .hint_text(t("Skrifaðu hvað þarf að breyta… (@nafn pingar viðkomandi)", "Write what needs to change… (@name pings them)"))
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            // @nafn: tillögur að fólki til að pinga.
            if let Some(part) = crate::ping::typing_mention(draft).map(|s| s.to_lowercase()) {
                let hits: Vec<String> = candidates.iter().filter(|c| c.to_lowercase().starts_with(&part)).take(6).cloned().collect();
                if !hits.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(t("Pinga:", "Ping:")).small().color(TEXT_DIM));
                        for h in hits {
                            let dot = if online.iter().any(|o| same_user(o, &h)) { "• " } else { "" };
                            let b = egui::Button::new(RichText::new(format!("{dot}@{h}")).color(Color32::WHITE)).fill(ACCENT.linear_multiply(0.8));
                            if ui.add(b).clicked() {
                                if let Some(at) = draft.rfind('@') {
                                    draft.truncate(at);
                                }
                                draft.push_str(&format!("@{h} "));
                                if !note_to.iter().any(|x| same_user(x, &h)) {
                                    note_to.push(h.clone());
                                }
                                // halda áfram að skrifa aftast í textanum
                                if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                                    let end = egui::text::CCursor::new(draft.chars().count());
                                    st.cursor.set_char_range(Some(egui::text::CCursorRange::one(end)));
                                    st.store(ui.ctx(), resp.id);
                                }
                                resp.request_focus();
                            }
                        }
                    });
                }
            }
            if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.command) {
                submit = true;
            }
            ui.horizontal(|ui| {
                let label = if note_to.is_empty() {
                    t("Senda", "Send").to_string()
                } else {
                    tf!("Senda til {}", "Send to {}", note_to.join(", "))
                };
                let btn = egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(ACCENT);
                if ui.add_enabled(!draft.trim().is_empty(), btn).clicked() {
                    submit = true;
                }
                ui.label(RichText::new(format!("{}+Enter", cmd())).small().color(TEXT_DIM));
            });
        });

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let roots: Vec<&Note> = p.notes.iter().filter(|n| n.reply_to.is_none()).collect();
        let mut shown = 0;
        for n in roots {
            let (done, by) = p.review.note_status(&n.id);
            let to_me = n.to.iter().any(|t| same_user(t, &me));
            match filter {
                NoteFilter::Open if done => continue,
                NoteFilter::Done if !done => continue,
                NoteFilter::ForMe if !to_me || done => continue,
                _ => {}
            }
            shown += 1;
            let here = n.frame == Some(frame_now);
            let is_new = !same_user(&n.author, &me)
                && (n.created > seen_before
                    || p.notes
                        .iter()
                        .any(|r| r.reply_to.as_deref() == Some(n.id.as_str()) && r.created > seen_before && !same_user(&r.author, &me)));
            let edge = if done {
                DONE
            } else if here {
                ACCENT
            } else if to_me {
                ACCENT.linear_multiply(0.6)
            } else {
                Color32::from_gray(70)
            };
            egui::Frame::default()
                .fill(if here { PANEL_2 } else { BG })
                .stroke(Line::new(if to_me && !done { 1.5_f32 } else { 1.0_f32 }, edge))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        match n.frame {
                            Some(f) => {
                                let tc = fmt_frame(f, &p.info, mode);
                                let b = egui::Button::new(RichText::new(format!("▶ {tc}")).monospace().color(Color32::WHITE))
                                    .fill(ACCENT.linear_multiply(0.8))
                                    .small();
                                if ui.add(b).on_hover_text(t("Fara á rammann", "Go to the frame")).clicked() {
                                    actions.push(NoteAction::Jump(f));
                                }
                            }
                            None => {
                                ui.label(RichText::new(t("Allt myndbandið", "Whole video")).small().strong().color(ACCENT));
                            }
                        }
                        if is_new {
                            pill(ui, t("NÝTT", "NEW"), ACCENT, Color32::WHITE);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let mut d = done;
                            if ui
                                .checkbox(&mut d, t("Lokið", "Done"))
                                .on_hover_text(t("Merkja breytinguna sem lokið", "Mark the change as done"))
                                .changed()
                            {
                                actions.push(NoteAction::SetDone(n.id.clone(), d));
                            }
                        });
                    });
                    egui::ScrollArea::vertical()
                        .id_salt(("note", n.id.as_str()))
                        .max_height(cell_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.add(egui::Label::new(RichText::new(&n.text).size(font)).wrap());
                        });
                    ui.horizontal_wrapped(|ui| {
                        let to = if n.to.is_empty() { String::new() } else { tf!(" til {}", " to {}", n.to.join(", ")) };
                        ui.label(
                            RichText::new(format!("{}{} · {}", n.author, to, fmt_date(n.created)))
                                .small()
                                .color(if to_me { ACCENT } else { TEXT_DIM }),
                        );
                        if done {
                            if let Some(b) = &by {
                                ui.label(RichText::new(format!("✔ {b}")).small().color(DONE));
                            }
                        }
                    });
                    for r in p.notes.iter().filter(|r| r.reply_to.as_deref() == Some(n.id.as_str())) {
                        ui.horizontal(|ui| {
                            ui.add_space(12.0);
                            ui.vertical(|ui| {
                                ui.add(egui::Label::new(RichText::new(format!("↪ {}", r.text)).size(font - 1.0)).wrap());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} · {}", r.author, fmt_date(r.created)))
                                            .small()
                                            .color(TEXT_DIM),
                                    );
                                    if same_user(&r.author, &me) && ui.small_button("🗑").on_hover_text(t("Eyða svari", "Delete reply")).clicked() {
                                        actions.push(NoteAction::Delete(r.id.clone()));
                                    }
                                });
                            });
                        });
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button(t("↪ Svara", "↪ Reply")).clicked() {
                            actions.push(NoteAction::Reply(n.id.clone()));
                        }
                        if same_user(&n.author, &me) && ui.small_button(t("🗑 Eyða", "🗑 Delete")).clicked() {
                            actions.push(NoteAction::Delete(n.id.clone()));
                        }
                    });
                });
            ui.add_space(6.0);
        }
        if shown == 0 {
            ui.add_space(10.0);
            let msg = match filter {
                NoteFilter::ForMe => t("Engar opnar athugasemdir til þín.", "No open notes for you."),
                NoteFilter::Open => t("Engar opnar athugasemdir.", "No open notes."),
                _ => t("Engar athugasemdir hér enn.", "No notes here yet."),
            };
            ui.label(RichText::new(msg).color(TEXT_DIM));
            if filter == NoteFilter::All {
                ui.label(
                    RichText::new(t(
                        "Stöðvaðu á ramma, teiknaðu á myndina og skrifaðu hvað þarf að breyta.",
                        "Stop on a frame, draw on the picture and write what needs to change.",
                    ))
                        .small()
                        .color(TEXT_DIM),
                );
            }
        }
    });

    if cancel_reply {
        app.reply_to = None;
    }
    if submit {
        // Svar fer sjálfkrafa til höfundar upprunalegu athugasemdarinnar.
        if let (Some(r), true) = (app.reply_to.clone(), app.note_to.is_empty()) {
            if let Some(author) = app
                .player
                .as_ref()
                .and_then(|p| p.notes.iter().find(|n| n.id == r))
                .map(|n| n.author.clone())
            {
                if !same_user(&author, &app.settings.user_name) {
                    app.note_to.push(author);
                }
            }
        }
        app.add_note();
        app.note_to.clear();
    }
    for a in actions {
        match a {
            NoteAction::Jump(f) => {
                app.set_playing(false);
                app.seek(f);
            }
            NoteAction::SetDone(id, d) => {
                if let Some(p) = &mut app.player {
                    p.review.set_done(&id, d);
                    p.rebuild();
                }
                app.refresh_current_item();
            }
            NoteAction::Reply(id) => app.reply_to = Some(id),
            NoteAction::Delete(id) => {
                if let Some(p) = &mut app.player {
                    p.review.delete_note(&id);
                    p.rebuild();
                }
                app.refresh_current_item();
            }
        }
    }
}

// ------------------------------------------------------------ tilkynningar

pub fn ui_toasts(app: &mut RynirApp, ctx: &egui::Context) {
    if app.toasts.is_empty() {
        return;
    }
    let mut go: Option<(PathBuf, Option<i64>)> = None;
    let mut close: Option<usize> = None;
    egui::Area::new(egui::Id::new("toasts"))
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -96.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_max_width(340.0);
            for (i, t) in app.toasts.iter().enumerate() {
                let age = t.at.elapsed().as_secs_f32();
                let alpha = ((TOAST_SECONDS - age) / 1.0).clamp(0.0, 1.0);
                let edge = if t.important { ACCENT } else { Color32::from_gray(90) };
                let resp = egui::Frame::default()
                    .fill(PANEL_2.linear_multiply(alpha.max(0.3)))
                    .stroke(Line::new(1.5_f32, edge.linear_multiply(alpha)))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(egui::Margin::same(10))
                    .shadow(egui::epaint::Shadow { offset: [0, 3], blur: 12, spread: 0, color: Color32::from_black_alpha(120) })
                    .show(ui, |ui| {
                        ui.set_width(320.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::Label::new(RichText::new(&t.text).color(Color32::from_gray(235).linear_multiply(alpha)))
                                    .wrap(),
                            );
                        });
                        if t.target.is_some() {
                            ui.label(RichText::new(crate::i18n::t("Smelltu til að skoða", "Click to view")).small().color(ACCENT.linear_multiply(alpha)));
                        }
                    })
                    .response
                    .interact(Sense::click());
                if resp.clicked() {
                    go = t.target.clone();
                    close = Some(i);
                }
                ui.add_space(6.0);
            }
        });
    if let Some(i) = close {
        if i < app.toasts.len() {
            app.toasts.remove(i);
        }
    }
    if let Some((path, frame)) = go {
        let same = app.player.as_ref().map(|p| p.info.path == path).unwrap_or(false);
        if !same {
            app.open_media(&path);
        }
        if let Some(f) = frame {
            app.set_playing(false);
            app.seek(f);
        }
    }
}
