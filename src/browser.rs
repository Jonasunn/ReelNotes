//! Safnið sem möppuskoðari, eins og Windows Explorer / Finder: fram, til baka, upp,
//! slóðareitur til að líma slóð, möppuslóð (breadcrumbs), flýtileiðir og möppulisti.
//! Hvert myndband er sýnt eins og áður (smámynd, nafn, staða og merki).

use crate::app::*;
use crate::egui;
use crate::i18n::t;
use crate::panels::{state_colour, READY};
use crate::review::ReviewState;
use crate::tf;
use egui::{Align2, Color32, CornerRadius, FontId, Key, Pos2, Rect, RichText, Sense, Stroke as Line, Vec2};
use std::path::{Path, PathBuf};

/// Litur möppunnar í listanum (eins og möppur í Explorer/Finder).
const FOLDER_YELLOW: Color32 = Color32::from_rgb(0xE8, 0xB6, 0x4C);

#[derive(Clone, Copy, PartialEq)]
enum Icon {
    Back,
    Forward,
    Up,
    Home,
    Pin(bool),
    External,
    Refresh,
    Tree(bool),
}

/// Síustikan undir leitinni (Allt / Til mín / Opið / Bíður samþykkis / Samþykkt).
/// Falin í bili; setja `true` til að sýna hana aftur.
const SHOW_STATUS_FILTERS: bool = false;

/// Lítill hnappur með tákni teiknuðu með línum (óháð letri).
fn icon_button(ui: &mut egui::Ui, icon: Icon, enabled: bool, tip: &str) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), sense);
    let hovered = enabled && resp.hovered();
    let p = ui.painter();
    if hovered {
        p.rect_filled(r, CornerRadius::same(4), Color32::from_rgb(0x34, 0x34, 0x36));
    }
    let c = if !enabled {
        Color32::from_gray(80)
    } else if hovered {
        Color32::WHITE
    } else {
        Color32::from_gray(200)
    };
    let l = Line::new(1.7_f32, c);
    let k = r.center();
    let at = |x: f32, y: f32| Pos2::new(k.x + x, k.y + y);
    match icon {
        Icon::Back => {
            p.line_segment([at(5.0, 0.0), at(-5.0, 0.0)], l);
            p.line_segment([at(-5.0, 0.0), at(-1.0, -4.0)], l);
            p.line_segment([at(-5.0, 0.0), at(-1.0, 4.0)], l);
        }
        Icon::Forward => {
            p.line_segment([at(-5.0, 0.0), at(5.0, 0.0)], l);
            p.line_segment([at(5.0, 0.0), at(1.0, -4.0)], l);
            p.line_segment([at(5.0, 0.0), at(1.0, 4.0)], l);
        }
        Icon::Up => {
            p.line_segment([at(0.0, 5.0), at(0.0, -5.0)], l);
            p.line_segment([at(0.0, -5.0), at(-4.0, -1.0)], l);
            p.line_segment([at(0.0, -5.0), at(4.0, -1.0)], l);
        }
        Icon::Home => {
            p.add(egui::Shape::line(vec![at(-6.0, -0.5), at(0.0, -6.0), at(6.0, -0.5)], l));
            p.add(egui::Shape::line(vec![at(-4.5, -1.5), at(-4.5, 5.5), at(4.5, 5.5), at(4.5, -1.5)], l));
        }
        Icon::Pin(on) => {
            let pts: Vec<Pos2> = (0..10)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
                    let rr = if i % 2 == 0 { 7.0 } else { 3.0 };
                    at(a.cos() * rr, a.sin() * rr + 0.5)
                })
                .collect();
            if on {
                // Fyllt stjarna: þríhyrningar frá miðju.
                let mid = at(0.0, 0.5);
                for i in 0..10 {
                    let tri = vec![mid, pts[i], pts[(i + 1) % 10]];
                    p.add(egui::Shape::convex_polygon(tri, READY, Line::NONE));
                }
            } else {
                p.add(egui::Shape::closed_line(pts, l));
            }
        }
        Icon::External => {
            p.rect_stroke(
                Rect::from_center_size(at(-1.0, 1.0), Vec2::splat(9.0)),
                CornerRadius::same(1),
                l,
                egui::StrokeKind::Middle,
            );
            p.line_segment([at(0.0, 0.0), at(6.0, -6.0)], l);
            p.line_segment([at(6.0, -6.0), at(2.0, -6.0)], l);
            p.line_segment([at(6.0, -6.0), at(6.0, -2.0)], l);
        }
        Icon::Tree(on) => {
            let c2 = if on { ACCENT } else { c };
            let l2 = Line::new(1.5_f32, c2);
            p.line_segment([at(-5.0, -4.0), at(-5.0, 5.0)], l2);
            p.rect_filled(Rect::from_center_size(at(-3.0, -5.0), Vec2::new(7.0, 4.0)), CornerRadius::same(1), c2);
            for y in [0.0_f32, 5.0] {
                p.line_segment([at(-5.0, y), at(-1.0, y)], l2);
                p.rect_filled(Rect::from_center_size(at(3.0, y), Vec2::new(6.0, 4.0)), CornerRadius::same(1), c2);
            }
        }
        Icon::Refresh => {
            let pts: Vec<Pos2> = (0..=20)
                .map(|i| {
                    let a = 0.6 + i as f32 / 20.0 * 4.9;
                    at(a.cos() * 5.5, a.sin() * 5.5)
                })
                .collect();
            let end = *pts.last().unwrap();
            p.add(egui::Shape::line(pts, l));
            p.line_segment([end, end + Vec2::new(-0.5, -4.0)], l);
            p.line_segment([end, end + Vec2::new(3.8, -0.8)], l);
        }
    }
    resp.on_hover_text(tip).clicked()
}

/// Möpputákn eins og í Explorer/Finder.
fn draw_folder(p: &egui::Painter, r: Rect) {
    let tab = Rect::from_min_size(r.min, Vec2::new(r.width() * 0.45, r.height() * 0.3));
    p.rect_filled(tab, CornerRadius::same(2), FOLDER_YELLOW.linear_multiply(0.8));
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + r.height() * 0.18), r.max);
    p.rect_filled(body, CornerRadius::same(3), FOLDER_YELLOW);
    p.line_segment(
        [Pos2::new(body.left() + 1.0, body.top() + 3.0), Pos2::new(body.right() - 1.0, body.top() + 3.0)],
        Line::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 70)),
    );
}

/// Tákn fyrir drif (diskur, eða netdrif með „tengli“ undir) og fyrir „Þessa tölvu“ (skjár).
fn draw_place(p: &egui::Painter, r: Rect, path: &Path) -> bool {
    if crate::drives::is_computer(path) {
        let screen = Rect::from_min_max(r.min, Pos2::new(r.right(), r.bottom() - r.height() * 0.28));
        p.rect_filled(screen, CornerRadius::same(2), Color32::from_rgb(0x5A, 0xA9, 0xE6));
        p.rect_filled(screen.shrink(1.5), CornerRadius::same(1), Color32::from_rgb(0x1E, 0x4F, 0x7A));
        let foot = Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - r.height() * 0.12), Vec2::new(r.width() * 0.5, r.height() * 0.12));
        p.rect_filled(foot, CornerRadius::same(1), Color32::from_gray(170));
        return true;
    }
    let Some(label) = crate::drives::label_for(path) else { return false };
    let network = crate::drives::is_network_label(&label);
    let body = Rect::from_min_max(Pos2::new(r.left(), r.top() + r.height() * 0.25), Pos2::new(r.right(), r.bottom() - if network { r.height() * 0.22 } else { 0.0 }));
    p.rect_filled(body, CornerRadius::same(2), Color32::from_gray(185));
    p.rect_filled(Rect::from_min_size(Pos2::new(body.left() + 2.0, body.center().y - 1.0), Vec2::new(body.width() - 4.0, 2.0)), CornerRadius::ZERO, Color32::from_gray(110));
    let led = if label.contains(crate::i18n::t("ótengt", "disconnected")) { OPEN_RED } else { DONE };
    p.circle_filled(Pos2::new(body.right() - 3.0, body.bottom() - 3.0), 1.5, led);
    if network {
        let y = r.bottom() - 1.0;
        p.line_segment([Pos2::new(body.center().x, body.bottom()), Pos2::new(body.center().x, y)], Line::new(1.2_f32, Color32::from_gray(170)));
        p.line_segment([Pos2::new(r.left() + 2.0, y), Pos2::new(r.right() - 2.0, y)], Line::new(1.2_f32, Color32::from_gray(170)));
    }
    true
}

/// Nafn möppu í möppuslóðinni („Y:“ fyrir drifið sjálft).
pub fn crumb_label(p: &Path) -> String {
    // „Þessi tölva“ og drif („Local Disk (C:)“, „kassinn (\\192.168.8.129) (Y:)“)
    if let Some(l) = crate::drives::label_for(p) {
        return l;
    }
    match p.file_name() {
        Some(n) => n.to_string_lossy().to_string(),
        None => {
            let s = p.display().to_string();
            let tr = s.trim_end_matches(['\\', '/']).to_string();
            if tr.is_empty() {
                s
            } else {
                tr
            }
        }
    }
}

/// „Explorer“ á Windows, „Finder“ á Mac.
pub fn file_manager() -> &'static str {
    if cfg!(target_os = "macos") {
        "Finder"
    } else if cfg!(windows) {
        "Explorer"
    } else {
        t("skráarkerfi", "file manager")
    }
}

enum LibAction {
    Navigate(PathBuf),
    OpenVideo(PathBuf),
    AddToEdit(PathBuf),
    Reveal(PathBuf),
    Delete(PathBuf),
    /// Búa til nýja möppu inni í þessari möppu.
    NewFolder(PathBuf),
    /// Færa myndband (dregið) í möppu.
    MoveInto(PathBuf, PathBuf),
    Copy(String),
    TogglePin(String),
    GoInput,
    Back,
    Forward,
    Up,
    Refresh,
    PickFolder,
    CompressNow(PathBuf),
    /// Margar valdar skrár: þjappa öllum / eyða öllum.
    CompressMany(Vec<PathBuf>),
    DeleteMany(Vec<PathBuf>),
    /// Litli forskoðunarglugginn.
    Preview(PathBuf),
    /// Hreint afrit af mynd án lýsigagna (eins og Myndahreinsir).
    CleanMeta(PathBuf),
    CompressDialog(PathBuf),
    /// Opna skrá í forritinu sem stýrikerfið velur (aðrar skrár en myndbönd).
    OpenSystem(PathBuf),
    /// Smellt á aðra skrá: hún er valin (lituð).
    PickFile(PathBuf),
    /// Setja skrár á klippiborðið (líma í Explorer/Finder).
    CopyFiles(Vec<PathBuf>),
    /// Líma skrár af klippiborðinu inn í þessa möppu.
    PasteInto(PathBuf),
    /// Ctrl/Shift + smellur á möppu eða aðra skrá: bæta við valið (ctrl, shift).
    SelectClick(PathBuf, bool, bool),
    /// „Gera zip-skrá“ úr þessum skrám og möppum.
    MakeZip(Vec<PathBuf>),
    /// Afpakka zip-skrá (spurt hvert).
    Unzip(PathBuf),
    /// Opna klippiverkefni (.rnedit / .meditz) í klippiflipanum.
    OpenProject(PathBuf),
    /// Aðgerð viðbótar (auðkenni viðbótar, aðgerð, skrár).
    Plugin(String, String, Vec<PathBuf>),
}

/// Aðgerðir viðbóta sem eiga við þessar skrár: (viðbót, aðgerð, texti, skrárnar sem passa).
fn plugin_items(app: &RynirApp, files: &[PathBuf]) -> Vec<(String, String, String, Vec<PathBuf>)> {
    let mut out = Vec::new();
    for p in &app.plugins.plugins {
        for a in &p.manifest.actions {
            let fit: Vec<PathBuf> = files.iter().filter(|f| a.fits(f)).cloned().collect();
            if !fit.is_empty() {
                let label = if fit.len() > 1 { format!("🔌 {} ({})", a.label(), fit.len()) } else { format!("🔌 {}", a.label()) };
                out.push((p.manifest.id.clone(), a.id.clone(), label, fit));
            }
        }
    }
    out
}

/// Hnappar viðbóta í hægrismellsvalmyndinni.
fn plugin_buttons(ui: &mut egui::Ui, items: &[(String, String, String, Vec<PathBuf>)], acts: &mut Vec<LibAction>) {
    if items.is_empty() {
        return;
    }
    ui.separator();
    for (id, action, label, files) in items {
        if ui.button(label).clicked() {
            acts.push(LibAction::Plugin(id.clone(), action.clone(), files.clone()));
            ui.close_menu();
        }
    }
}

fn zip_button(ui: &mut egui::Ui, items: Vec<PathBuf>, acts: &mut Vec<LibAction>) {
    if ui
        .button(t("🗜 Gera zip-skrá", "🗜 Make zip file"))
        .on_hover_text(t("Ein .zip-skrá í sömu möppu með öllu sem er valið", "One .zip file in the same folder with everything selected"))
        .clicked()
    {
        acts.push(LibAction::MakeZip(items));
        ui.close_menu();
    }
}

/// „Afrita“ og „Líma“ í hægrismellsvalmyndum safnsins.
fn copy_button(ui: &mut egui::Ui, files: Vec<PathBuf>, acts: &mut Vec<LibAction>) {
    let label = if files.len() > 1 { tf!("📋 Afrita {} skrár", "📋 Copy {} files", files.len()) } else { t("📋 Afrita", "📋 Copy").to_string() };
    if ui
        .button(label)
        .on_hover_text(tf!("Svo má líma í {} (Ctrl+V)", "Then paste in {} (Ctrl+V)", file_manager()))
        .clicked()
    {
        acts.push(LibAction::CopyFiles(files));
        ui.close_menu();
    }
}

fn paste_button(ui: &mut egui::Ui, dir: &Path, acts: &mut Vec<LibAction>) {
    if ui
        .button(t("📥 Líma hér", "📥 Paste here"))
        .on_hover_text(tf!("Límir skrár sem voru afritaðar í {} inn í þessa möppu", "Pastes files copied in {} into this folder", file_manager()))
        .clicked()
    {
        acts.push(LibAction::PasteInto(dir.to_path_buf()));
        ui.close_menu();
    }
}

/// Hæð línu í Nánar-sýninni.
const DROW_H: f32 = 24.0;

/// Dálkar Nánar-sýnarinnar (eins og „Details“ í Explorer): x-staða og breidd hvers.
#[derive(Clone, Copy)]
struct Cols {
    left: f32,
    name_w: f32,
    date: Option<(f32, f32)>,
    kind: Option<(f32, f32)>,
    size: (f32, f32),
}

impl Cols {
    fn new(left: f32, width: f32) -> Cols {
        let size_w = 74.0;
        let date_w = 112.0;
        let kind_w = 84.0;
        // mjótt spjald: tegund hverfur fyrst, svo dagsetningin
        let show_kind = width >= 440.0;
        let show_date = width >= 320.0;
        let fixed = size_w + if show_date { date_w } else { 0.0 } + if show_kind { kind_w } else { 0.0 };
        let name_w = (width - fixed).max(80.0);
        let mut x = left + name_w;
        let date = show_date.then(|| {
            let d = (x, date_w);
            x += date_w;
            d
        });
        let kind = show_kind.then(|| {
            let k = (x, kind_w);
            x += kind_w;
            k
        });
        Cols { left, name_w, date, kind, size: (x, size_w) }
    }
}

/// Hvers konar skrá er í línunni (fyrir litla táknið).
#[derive(Clone, Copy, PartialEq)]
enum FileKind {
    Video,
    Picture,
    Other,
}

/// Lítið skráartákn: filmubútur, mynd eða blað.
fn draw_file_icon(p: &egui::Painter, r: Rect, kind: FileKind) {
    match kind {
        FileKind::Video => {
            p.rect_filled(r, CornerRadius::same(2), Color32::from_rgb(0x5F, 0x62, 0x68));
            let tri = vec![
                Pos2::new(r.center().x - 2.5, r.center().y - 3.5),
                Pos2::new(r.center().x + 3.5, r.center().y),
                Pos2::new(r.center().x - 2.5, r.center().y + 3.5),
            ];
            p.add(egui::Shape::convex_polygon(tri, Color32::WHITE, Line::NONE));
        }
        FileKind::Picture => {
            p.rect_filled(r, CornerRadius::same(2), Color32::from_rgb(0x3E, 0x9E, 0x7A));
            let hill = vec![
                Pos2::new(r.left() + 2.0, r.bottom() - 2.0),
                Pos2::new(r.left() + r.width() * 0.45, r.top() + r.height() * 0.45),
                Pos2::new(r.right() - 2.0, r.bottom() - 2.0),
            ];
            p.add(egui::Shape::convex_polygon(hill, Color32::from_gray(235), Line::NONE));
            p.circle_filled(Pos2::new(r.right() - 4.0, r.top() + 4.0), 1.6, Color32::from_rgb(0xF5, 0xD0, 0x5E));
        }
        FileKind::Other => {
            let page = Rect::from_center_size(r.center(), Vec2::new(r.height() * 0.8, r.height()));
            let fold = 4.0;
            let pts = vec![
                page.left_top(),
                Pos2::new(page.right() - fold, page.top()),
                Pos2::new(page.right(), page.top() + fold),
                page.right_bottom(),
                page.left_bottom(),
            ];
            p.add(egui::Shape::convex_polygon(pts, Color32::from_gray(215), Line::NONE));
            p.line_segment([Pos2::new(page.right() - fold, page.top()), Pos2::new(page.right() - fold, page.top() + fold)], Line::new(1.0_f32, Color32::from_gray(140)));
            p.line_segment([Pos2::new(page.right() - fold, page.top() + fold), Pos2::new(page.right(), page.top() + fold)], Line::new(1.0_f32, Color32::from_gray(140)));
        }
    }
}

/// Dagsetning eins og í Explorer: 14/12/2026 19:15.
fn fmt_time(t: Option<std::time::SystemTime>) -> String {
    t.map(|t| chrono::DateTime::<chrono::Local>::from(t).format("%d/%m/%Y %H:%M").to_string()).unwrap_or_default()
}

/// Texti í dálki, styttur með „…“ ef hann kemst ekki fyrir.
fn cell_text(p: &egui::Painter, x: f32, w: f32, y: f32, text: &str, col: Color32, right: bool) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), FontId::proportional(12.5), col);
    job.wrap = egui::text::TextWrapping { max_width: (w - 10.0).max(10.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = p.layout_job(job);
    let gx = if right { x + w - 8.0 - g.size().x } else { x + 6.0 };
    p.galley(Pos2::new(gx, y - g.size().y / 2.0), g, col);
}

/// Ein lína í Nánar-sýninni: tákn og nafn, breytt, tegund og stærð.
#[allow(clippy::too_many_arguments)]
fn draw_detail_row(
    ui: &egui::Ui,
    rect: Rect,
    bg: Color32,
    icon: &dyn Fn(&egui::Painter, Rect),
    name: &str,
    time: Option<std::time::SystemTime>,
    kind: &str,
    size: Option<u64>,
    cols: &Cols,
    mark: Option<(Color32, String)>,
) {
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), bg);
    let y = rect.center().y;
    let ir = Rect::from_center_size(Pos2::new(cols.left + 14.0, y), Vec2::new(16.0, 13.0));
    icon(p, ir);
    let mut name_w = cols.name_w - 26.0;
    if let Some((c, txt)) = &mark {
        // staða myndbandsins: litaður kantur og (opnar athugasemdir) tala aftast í nafnadálkinum
        p.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), rect.top() + 4.0), Vec2::new(3.0, rect.height() - 8.0)), CornerRadius::same(1), *c);
        if !txt.is_empty() {
            let tr = Rect::from_center_size(Pos2::new(cols.left + cols.name_w - 14.0, y), Vec2::new(20.0, 15.0));
            p.rect_filled(tr, CornerRadius::same(7), *c);
            p.text(tr.center(), Align2::CENTER_CENTER, txt, FontId::proportional(10.5), Color32::BLACK);
            name_w -= 24.0;
        }
    }
    cell_text(p, cols.left + 20.0, name_w + 6.0, y, name, Color32::from_gray(228), false);
    if let Some((x, w)) = cols.date {
        cell_text(p, x, w, y, &fmt_time(time), TEXT_DIM, false);
    }
    if let Some((x, w)) = cols.kind {
        cell_text(p, x, w, y, kind, TEXT_DIM, false);
    }
    if let Some(s) = size {
        cell_text(p, cols.size.0, cols.size.1, y, &crate::compress::fmt_bytes(s), TEXT_DIM, true);
    }
}

/// Fyrirsagnir dálkanna; smellur raðar eftir dálkinum (aftur = öfug röð).
fn details_header(app: &mut RynirApp, ui: &mut egui::Ui, cols: &Cols) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
    let mut heads: Vec<(u8, f32, f32, &str, bool)> = vec![(0, cols.left, cols.name_w, t("Nafn", "Name"), false)];
    if let Some((x, w)) = cols.date {
        heads.push((1, x, w, t("Breytt", "Date modified"), false));
    }
    if let Some((x, w)) = cols.kind {
        heads.push((2, x, w, t("Tegund", "Type"), false));
    }
    heads.push((3, cols.size.0, cols.size.1, t("Stærð", "Size"), true));
    for (i, (key, x, w, label, right)) in heads.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(*x, rect.top()), Vec2::new(*w, rect.height()));
        let resp = ui.interact(r, ui.id().with(("details_head", i)), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(r, CornerRadius::same(3), PANEL_2);
        }
        let sorted = app.settings.lib_sort == *key;
        cell_text(p, *x, *w, r.center().y, label, if sorted { Color32::WHITE } else { Color32::from_gray(200) }, *right);
        if sorted {
            // lítil ör efst fyrir miðju, eins og í Explorer
            let c = Pos2::new(r.center().x, r.top() + 3.5);
            let tri = if app.settings.lib_sort_desc {
                vec![c + Vec2::new(-3.5, -1.5), c + Vec2::new(3.5, -1.5), c + Vec2::new(0.0, 2.0)]
            } else {
                vec![c + Vec2::new(0.0, -1.5), c + Vec2::new(3.5, 2.0), c + Vec2::new(-3.5, 2.0)]
            };
            p.add(egui::Shape::convex_polygon(tri, TEXT_DIM, Line::NONE));
        }
        if i > 0 {
            p.line_segment([Pos2::new(*x, r.top() + 4.0), Pos2::new(*x, r.bottom() - 4.0)], Line::new(1.0_f32, Color32::from_gray(70)));
        }
        if resp.clicked() {
            if sorted {
                app.settings.lib_sort_desc = !app.settings.lib_sort_desc;
            } else {
                app.settings.lib_sort = *key;
                // dagsetning og stærð: nýjast / stærst efst fyrst (eins og í Explorer)
                app.settings.lib_sort_desc = matches!(key, 1 | 3);
            }
        }
    }
    ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Line::new(1.0_f32, Color32::from_gray(60)));
}

/// Röðun lína í Nánar-sýn: (nafn, tími, tegund, stærð).
fn sort_rows<T>(rows: &mut [T], key: u8, desc: bool, f: impl Fn(&T) -> (String, Option<std::time::SystemTime>, String, u64)) {
    use std::cmp::Ordering;
    rows.sort_by(|a, b| {
        let (an, at, ak, asz) = f(a);
        let (bn, bt, bk, bsz) = f(b);
        let by_name = || crate::library::natural_key(&an).cmp(&crate::library::natural_key(&bn));
        let o = match key {
            1 => at.cmp(&bt).then_with(by_name),
            2 => ak.to_lowercase().cmp(&bk.to_lowercase()).then_with(by_name),
            3 => asz.cmp(&bsz).then_with(by_name),
            _ => by_name(),
        };
        if desc {
            o.reverse()
        } else if o == Ordering::Equal {
            Ordering::Equal
        } else {
            o
        }
    });
}

/// Ein lína í safninu: myndband/mynd eða önnur skrá (í Nánar-sýn eru þær í einni röð).
enum FileRow {
    Media(LibItem),
    Other(crate::library::OtherFile),
}

pub fn ui_library(app: &mut RynirApp, ui: &mut egui::Ui, ctx: &egui::Context) {
    let mut acts: Vec<LibAction> = Vec::new();
    app.lib_rect = Some(ui.max_rect());
    // röð skránna eins og hún var teiknuð síðast (fyrir Shift-val)
    app.lib_order_prev = std::mem::take(&mut app.lib_order);
    let cur_dir = app.browse_root();
    let at_computer = cur_dir.as_deref().map(crate::drives::is_computer).unwrap_or(false);
    let cur_str = match &cur_dir {
        Some(_) if at_computer => crate::drives::computer_label().to_string(),
        Some(d) => d.display().to_string(),
        None => String::new(),
    };
    let pinned_now = !cur_str.is_empty() && app.settings.pinned_folders.iter().any(|p| p == &cur_str);

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.heading(RichText::new(t("Safn", "Library")).size(17.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, Icon::Refresh, true, t("Endurnýja", "Refresh")) {
                acts.push(LibAction::Refresh);
            }
            let tip = if app.settings.show_tree {
                t("Fela möpputré", "Hide folder tree")
            } else {
                t("Sýna möpputré", "Show folder tree")
            };
            if icon_button(ui, Icon::Tree(app.settings.show_tree), true, tip) {
                app.settings.show_tree = !app.settings.show_tree;
            }
            if ui
                .small_button(t("Mappa…", "Folder…"))
                .on_hover_text(t("Velja sameiginlega möppu", "Choose the shared folder"))
                .clicked()
            {
                acts.push(LibAction::PickFolder);
            }
            if let Some(d) = cur_dir.as_ref().filter(|_| !at_computer) {
                let tip = tf!("Opna möppuna í {}", "Open the folder in {}", file_manager());
                if icon_button(ui, Icon::External, true, &tip) {
                    acts.push(LibAction::Reveal(d.clone()));
                }
            }
        });
    });

    // Til baka / áfram / upp og slóðareitur, eins og í Explorer/Finder.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if icon_button(ui, Icon::Back, !app.lib_back.is_empty(), t("Til baka  (Alt+←)", "Back  (Alt+←)")) {
            acts.push(LibAction::Back);
        }
        if icon_button(ui, Icon::Forward, !app.lib_fwd.is_empty(), t("Áfram  (Alt+→)", "Forward  (Alt+→)")) {
            acts.push(LibAction::Forward);
        }
        // Upp: frá rót drifs í „Þessa tölvu“ (öll drifin).
        let can_up = app.can_go_up();
        if icon_button(ui, Icon::Up, can_up, t("Upp um möppu  (Alt+↑)", "Up one folder  (Alt+↑)")) {
            acts.push(LibAction::Up);
        }
        ui.add_space(3.0);
        let edit = egui::TextEdit::singleline(&mut app.address)
            .id_salt("address_bar")
            .hint_text(t("Límdu slóð hér…", "Paste a path here…"))
            // Reiturinn bætir eigin spássíu (2×4 px) við breiddina; án frádráttar
            // stækkar spjaldið um nokkra punkta í hverjum ramma.
            .desired_width((ui.available_width() - 24.0 - 2.0 - 12.0).max(60.0));
        let resp = ui.add(edit).on_hover_text(t(
            "Límdu slóð á möppu eða myndband og ýttu á Enter  (Alt+D)",
            "Paste a path to a folder or video and press Enter  (Alt+D)",
        ));
        if app.focus_address {
            app.focus_address = false;
            resp.request_focus();
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), resp.id) {
                let all = egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(app.address.chars().count()),
                );
                st.cursor.set_char_range(Some(all));
                st.store(ui.ctx(), resp.id);
            }
        }
        if resp.lost_focus() {
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                acts.push(LibAction::GoInput);
            } else {
                // Hætt við: sýna aftur slóð opnu möppunnar.
                app.address = cur_str.clone();
            }
        } else if !resp.has_focus() && app.address != cur_str && !cur_str.is_empty() {
            app.address = cur_str.clone();
        }
        let tip = if pinned_now {
            t("Fjarlægja úr flýtileiðum", "Remove from favourites")
        } else {
            t("Bæta möppunni í flýtileiðir", "Add this folder to favourites")
        };
        if icon_button(ui, Icon::Pin(pinned_now), cur_dir.is_some() && !at_computer, tip) {
            acts.push(LibAction::TogglePin(cur_str.clone()));
        }
    });
    if let Some(e) = &app.address_error {
        ui.label(RichText::new(e).small().color(OPEN_RED));
    }

    // Möppuslóð: smelltu á möppu til að fara þangað.
    if let Some(dir) = &cur_dir {
        // Slóðin byrjar alltaf á „Þessi tölva“ (eins og í Explorer).
        let mut chain: Vec<PathBuf> = if at_computer {
            vec![]
        } else {
            let drive = crate::drives::drive_of(dir);
            dir.ancestors()
                .map(Path::to_path_buf)
                .filter(|a| !a.as_os_str().is_empty())
                // á Mac: /Volumes/Gogn er drif, ekki sýna „/“ og „Volumes“ fyrir ofan það
                .filter(|a| drive.as_ref().map(|d| a.starts_with(d)).unwrap_or(true))
                .collect()
        };
        chain.push(crate::drives::computer());
        chain.reverse();
        let home = app.shared_root();
        let home_idx = home.as_ref().and_then(|h| chain.iter().position(|c| c == h));
        // Möppur fyrir ofan heimamöppuna (eða fremst í langri slóð) fara í „…“-valmynd.
        let split = match home_idx {
            Some(i) => i,
            None => chain.len().saturating_sub(3),
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(1.0, 2.0);
            if let Some(h) = &home {
                let tip = tf!("Heimamappa: {}", "Home folder: {}", h.display());
                if icon_button(ui, Icon::Home, true, &tip) {
                    acts.push(LibAction::Navigate(h.clone()));
                }
            }
            if split > 0 {
                ui.menu_button(RichText::new("…").color(TEXT_DIM), |ui| {
                    for c in chain[..split].iter().rev() {
                        let label = if crate::drives::is_computer(c) { crate::drives::computer_label().to_string() } else { c.display().to_string() };
                        if ui.button(label).clicked() {
                            acts.push(LibAction::Navigate(c.clone()));
                            ui.close_menu();
                        }
                    }
                });
            }
            for (i, c) in chain.iter().enumerate().skip(split) {
                if i > split || split > 0 || home.is_some() {
                    ui.label(RichText::new("›").color(TEXT_DIM));
                }
                let last = i + 1 == chain.len();
                let txt = RichText::new(crumb_label(c)).small();
                let txt = if last { txt.strong().color(Color32::WHITE) } else { txt.color(Color32::from_gray(190)) };
                let r = ui.add(egui::Button::new(txt).frame(false)).on_hover_text(c.display().to_string());
                if r.clicked() && !last {
                    acts.push(LibAction::Navigate(c.clone()));
                }
                r.context_menu(|ui| {
                    if ui.button(t("Afrita slóð", "Copy path")).clicked() {
                        acts.push(LibAction::Copy(c.display().to_string()));
                        ui.close_menu();
                    }
                });
            }
        });
    }

    // Flýtileiðir (festar möppur), eins og hliðarstikan í Finder.
    if !app.settings.pinned_folders.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            for pf in app.settings.pinned_folders.clone() {
                let path = PathBuf::from(&pf);
                let here = pf == cur_str;
                let label = format!("★ {}", crumb_label(&path));
                let b = egui::Button::new(RichText::new(label).small().color(if here { Color32::WHITE } else { READY }))
                    .fill(if here { HIGHLIGHT } else { PANEL_2 })
                    .corner_radius(CornerRadius::same(9));
                let r = ui.add(b).on_hover_text(&pf);
                if r.clicked() {
                    acts.push(LibAction::Navigate(path.clone()));
                }
                r.context_menu(|ui| {
                    if ui.button(t("Fjarlægja úr flýtileiðum", "Remove from favourites")).clicked() {
                        acts.push(LibAction::TogglePin(pf.clone()));
                        ui.close_menu();
                    }
                    if ui.button(t("Afrita slóð", "Copy path")).clicked() {
                        acts.push(LibAction::Copy(pf.clone()));
                        ui.close_menu();
                    }
                });
            }
        });
    }

    // Möpputré, eins og vinstra megin í Explorer/Finder.
    if app.settings.show_tree && cur_dir.is_some() {
        ui.add_space(2.0);
        tree_ui(app, ui, ctx, &mut acts);
    }

    ui.add_space(4.0);
    ui.add(
        egui::TextEdit::singleline(&mut app.lib_filter)
            .hint_text(t("🔍 Leita…", "🔍 Search…"))
            .desired_width(f32::INFINITY),
    )
    .on_hover_text(t(
        "Leitar í þessari möppu og öllum undirmöppum hennar",
        "Searches this folder and all its subfolders",
    ));
    // Hvað er sýnt (margmiðlun eða allar skrár) og hvernig (listi eða tafla eins og „Details“).
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        let small = |s: &str| RichText::new(s.to_string()).size(12.0);
        if ui
            .selectable_label(!app.settings.lib_all_files, small(t("Margmiðlun", "Media")))
            .on_hover_text(t("Aðeins myndbönd og myndir", "Only videos and pictures"))
            .clicked()
        {
            app.settings.lib_all_files = false;
        }
        if ui
            .selectable_label(app.settings.lib_all_files, small(t("Allar skrár", "All files")))
            .on_hover_text(t("Allar skrár í möppunni, eins og í Explorer", "Every file in the folder, as in Explorer"))
            .clicked()
        {
            app.settings.lib_all_files = true;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .selectable_label(app.settings.lib_details, small(t("Nánar", "Details")))
                .on_hover_text(t(
                    "Tafla með nafni, dagsetningu, tegund og stærð, eins og „Details“ í Explorer. Smelltu á dálkheiti til að raða.",
                    "A table with name, date, type and size, like “Details” in Explorer. Click a column heading to sort.",
                ))
                .clicked()
            {
                app.settings.lib_details = true;
            }
            if ui
                .selectable_label(!app.settings.lib_details, small(t("Listi", "List")))
                .on_hover_text(t("Smámyndir og staða hvers myndbands", "Thumbnails and the status of each video"))
                .clicked()
            {
                app.settings.lib_details = false;
            }
        });
    });
    let for_me = app
        .library
        .iter()
        .filter(|i| i.summary.for_me > 0 || app.is_new(i))
        .count();
    // Síustikan (Allt / Til mín / Opið / …) er falin í bili að ósk notanda; kóðinn er geymdur.
    if !SHOW_STATUS_FILTERS {
        app.lib_view = LibView::All;
    }
    if SHOW_STATUS_FILTERS {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        ui.selectable_value(&mut app.lib_view, LibView::All, t("Allt", "All"));
        let fm = if for_me > 0 {
            tf!("Til mín ({for_me})", "For me ({for_me})")
        } else {
            t("Til mín", "For me").to_string()
        };
        ui.selectable_value(&mut app.lib_view, LibView::ForMe, fm).on_hover_text(t(
            "Athugasemdir stílaðar á þig og myndbönd með nýrri virkni",
            "Notes addressed to you and videos with new activity",
        ));
        ui.selectable_value(&mut app.lib_view, LibView::Open, t("Opið", "Open"));
        ui.selectable_value(&mut app.lib_view, LibView::Ready, t("Bíður samþykkis", "Awaiting approval"));
        ui.selectable_value(&mut app.lib_view, LibView::Approved, t("Samþykkt", "Approved"));
    });
    }
    ui.add_space(2.0);

    if cur_dir.is_none() {
        ui.add_space(8.0);
        ui.label(
            RichText::new(t(
                "Límdu slóð á möppu í reitinn hér að ofan, veldu möppu með „Mappa…“ eða opnaðu myndband með Skrá → Opna myndband (Ctrl+O).",
                "Paste a folder path into the box above, choose a folder with “Folder…”, or open a video with File → Open video (Ctrl+O).",
            ))
            .color(TEXT_DIM),
        );
    }

    // Í klippiflipanum er valið í safninu sér (einn smellur), annars opna myndbandið í Rýna.
    let current = if app.main_tab == MainTab::Edit { app.edit_pick.clone() } else { app.player.as_ref().map(|p| p.info.path.clone()) };
    if app.lib_searching() {
        // Leit eða sía: myndbönd úr þessari möppu og öllum undirmöppum, flokkuð eftir möppu.
        if app.lib_rx.is_some() && app.library.is_empty() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(t("Leita í undirmöppum…", "Searching subfolders…")).color(TEXT_DIM));
            });
        }
        let list = app.filtered_library();
        if list.is_empty() && app.lib_rx.is_none() && cur_dir.is_some() {
            ui.add_space(8.0);
            let msg = if app.library.is_empty() {
                t("Engin myndbönd fundust.", "No videos found.")
            } else {
                t("Ekkert passar við síuna.", "Nothing matches the filter.")
            };
            ui.label(RichText::new(msg).color(TEXT_DIM));
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut last_folder: Option<String> = None;
            for item in &list {
                if last_folder.as_deref() != Some(item.folder.as_str()) {
                    ui.add_space(6.0);
                    let label = if item.folder.is_empty() {
                        cur_dir.as_deref().map(crumb_label).unwrap_or_else(|| t("(rót)", "(root)").to_string())
                    } else {
                        item.folder.clone()
                    };
                    let r = ui.add(
                        egui::Label::new(RichText::new(label.to_uppercase()).small().strong().color(TEXT_DIM))
                            .sense(Sense::click()),
                    );
                    if r.on_hover_text(t("Opna möppuna", "Open the folder")).clicked() {
                        if let Some(parent) = item.path.parent() {
                            acts.push(LibAction::Navigate(parent.to_path_buf()));
                        }
                    }
                    last_folder = Some(item.folder.clone());
                }
                video_row(app, ui, item, current.as_ref(), &mut acts, None);
            }
        });
    } else {
        // Venjuleg skoðun: möppur fyrst, svo myndböndin í þessari möppu.
        let listing = app.listing.as_ref();
        if listing.is_none() && cur_dir.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(t("Les möppuna…", "Reading the folder…")).color(TEXT_DIM));
            });
        }
        if let Some(l) = listing {
            if let Some(e) = &l.error {
                ui.add_space(6.0);
                ui.label(RichText::new(tf!("Gat ekki opnað möppuna: {e}", "Couldn't open the folder: {e}")).color(OPEN_RED));
            } else if l.folders.is_empty() && l.videos.is_empty() && (!app.settings.lib_all_files || l.others.is_empty()) {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t(
                        "Engin myndbönd eða möppur hér.",
                        "No videos or folders here.",
                    ))
                    .color(TEXT_DIM),
                );
            }
        }
        let mut folders = listing.map(|l| l.folders.clone()).unwrap_or_default();
        let videos = listing.map(|l| l.videos.clone()).unwrap_or_default();
        let others = if app.settings.lib_all_files { listing.map(|l| l.others.clone()).unwrap_or_default() } else { Vec::new() };
        let folder_times = listing.map(|l| l.folder_times.clone()).unwrap_or_default();
        let here = cur_dir.clone().filter(|d| !crate::drives::is_computer(d));
        let details = app.settings.lib_details;
        let cols = Cols::new(ui.max_rect().left(), ui.available_width() - 10.0);
        if details {
            details_header(app, ui, &cols);
        }
        // Nánar-sýn: möppur fyrst, svo allar skrár saman, raðað eftir völdum dálki.
        let (key, desc) = (app.settings.lib_sort, app.settings.lib_sort_desc);
        let mut files: Vec<FileRow> = videos.iter().cloned().map(FileRow::Media).chain(others.iter().cloned().map(FileRow::Other)).collect();
        if details {
            let in_drive_list = cur_dir.as_deref().map(crate::drives::is_computer).unwrap_or(false);
            if !in_drive_list {
                sort_rows(&mut folders, key, desc, |f| (f.name.clone(), folder_times.get(&f.path).copied(), String::new(), 0));
            }
            sort_rows(&mut files, key, desc, |r| match r {
                FileRow::Media(i) => (i.name.clone(), i.modified, crate::library::type_label(&i.path, false), i.size),
                FileRow::Other(o) => (o.name.clone(), o.modified, crate::library::type_label(&o.path, false), o.size),
            });
        }
        // röðin sem spilarinn flakkar eftir (⏮ / ⏭): sömu myndbönd og myndir og sjást hér
        app.play_order = files
            .iter()
            .filter_map(|r| match r {
                FileRow::Media(i) if crate::media::is_reviewable(&i.path) => Some(i.path.clone()),
                _ => None,
            })
            .collect();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if details {
                // þétt tafla eins og í Explorer
                ui.spacing_mut().item_spacing.y = 1.0;
            }
            for f in &folders {
                let det = details.then(|| (cols, folder_times.get(&f.path).copied()));
                folder_row(app, ui, f, &mut acts, det);
            }
            if !details && !folders.is_empty() && !files.is_empty() {
                ui.add_space(4.0);
            }
            for row in &files {
                match row {
                    FileRow::Media(item) => video_row(app, ui, item, current.as_ref(), &mut acts, details.then_some(cols)),
                    FileRow::Other(o) => other_row(app, ui, o, &mut acts, details.then_some(cols)),
                }
            }
            // Autt svæði fyrir neðan: hægrismella → Ný mappa (eins og í Explorer/Finder)
            if let Some(dir) = &here {
                let rest = ui.available_size().max(Vec2::new(ui.available_width(), 40.0));
                let (_, r) = ui.allocate_exact_size(rest, Sense::click());
                r.context_menu(|ui| {
                    if ui.button(t("📁 Ný mappa…", "📁 New folder…")).clicked() {
                        acts.push(LibAction::NewFolder(dir.clone()));
                        ui.close_menu();
                    }
                    paste_button(ui, dir, &mut acts);
                });
            }
        });
    }

    for a in acts {
        match a {
            LibAction::Plugin(id, action, files) => app.plugin_action(ctx, &id, &action, &files),
            LibAction::Navigate(d) => {
                app.lib_filter.clear();
                app.lib_view = LibView::All;
                app.navigate(ctx, d, true);
            }
            LibAction::OpenVideo(p) => {
                app.set_tab(MainTab::Review);
                app.open_media(&p)
            }
            LibAction::AddToEdit(p) => {
                app.set_tab(MainTab::Edit);
                app.add_to_editor(vec![p]);
            }
            LibAction::Reveal(p) if crate::drives::is_computer(&p) => {}
            LibAction::Reveal(p) => crate::media::reveal_in_system(&p),
            LibAction::Delete(p) => app.delete_confirm = Some(p),
            LibAction::MoveInto(file, dir) => app.move_video(ctx, &file, &dir),
            LibAction::NewFolder(p) => {
                app.new_folder_in = Some(p);
                app.new_folder_name = t("Ný mappa", "New folder").to_string();
                app.new_folder_error = None;
            }
            LibAction::Copy(s) => {
                ctx.copy_text(s);
                app.say(t("Slóð afrituð", "Path copied"));
            }
            LibAction::TogglePin(s) => {
                if let Some(i) = app.settings.pinned_folders.iter().position(|p| p == &s) {
                    app.settings.pinned_folders.remove(i);
                } else if !s.is_empty() {
                    app.settings.pinned_folders.push(s);
                }
            }
            LibAction::GoInput => {
                let text = app.address.clone();
                app.go_to_input(ctx, &text);
            }
            LibAction::Back => app.go_back(ctx),
            LibAction::Forward => app.go_forward(ctx),
            LibAction::Up => app.go_up(ctx),
            LibAction::Refresh => {
                app.list_rx = None;
                app.start_list(ctx);
                app.lib_rx = None;
                app.start_scan(ctx);
                let known: Vec<PathBuf> = app.tree_children.keys().cloned().collect();
                for d in known {
                    app.tree_request(ctx, &d, true);
                }
            }
            LibAction::PickFolder => app.pick_folder(ctx),
            LibAction::CompressNow(p) => app.compress_now(&p),
            LibAction::CompressMany(v) => app.compress_many(&v),
            LibAction::DeleteMany(v) => app.delete_many = Some(v),
            LibAction::Preview(p) => app.open_preview(&p),
            LibAction::CleanMeta(p) => app.clean_metadata(ctx, &p),
            LibAction::CompressDialog(p) => app.open_compress_dialog(&p, ctx),
            LibAction::OpenSystem(p) => crate::media::open_in_system(&p),
            LibAction::PickFile(p) => {
                app.lib_multi.clear();
                app.lib_file_pick = Some(p);
            }
            LibAction::CopyFiles(v) => app.copy_files_to_clipboard(&v),
            LibAction::SelectClick(p, ctrl, shift) => app.select_click(&p, ctrl, shift),
            LibAction::MakeZip(v) => app.make_zip(ctx, v),
            LibAction::Unzip(p) => app.unzip_ask(ctx, &p),
            LibAction::OpenProject(p) => {
                app.set_tab(MainTab::Edit);
                app.editor_mut().request(crate::cutline::app::Pending::Open(Some(p)));
            }
            LibAction::PasteInto(d) => {
                if !app.paste_files_into(ctx, Some(d)) {
                    app.say(tf!("Engar skrár á klippiborðinu. Afritaðu fyrst skrár í {}.", "No files on the clipboard. Copy files in {} first.", file_manager()));
                }
            }
        }
    }
}

/// Mappa sem tekur við myndbandi sem er dregið á hana: lýsist upp og færir það við slepping.
fn drop_target(ui: &egui::Ui, resp: &egui::Response, rect: Rect, dir: &Path, acts: &mut Vec<LibAction>) {
    if crate::drives::is_computer(dir) {
        return;
    }
    let Some(p) = resp.dnd_hover_payload::<crate::edit::LibDrag>() else { return };
    // ekki í möppuna sem það er þegar í
    if p.0.parent() == Some(dir) {
        return;
    }
    ui.painter().rect_stroke(rect.shrink(1.0), CornerRadius::same(6), Line::new(2.0_f32, ACCENT), egui::StrokeKind::Inside);
    ui.painter().rect_filled(rect, CornerRadius::same(6), HIGHLIGHT);
    if let Some(p) = resp.dnd_release_payload::<crate::edit::LibDrag>() {
        acts.push(LibAction::MoveInto(p.0.clone(), dir.to_path_buf()));
    }
}

/// Merki við músina á meðan myndband er dregið („færa í …“ þegar yfir möppu).
pub fn drag_ghost(app: &RynirApp, ctx: &egui::Context) {
    let Some(p) = egui::DragAndDrop::payload::<crate::edit::LibDrag>(ctx) else { return };
    let Some(pos) = ctx.pointer_latest_pos() else { return };
    // margar valdar skrár fara allar út saman
    let n = app.drag_selection(&p.0).len();
    let name = if n > 1 { tf!("{n} skrár", "{n} files") } else { p.0.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() };
    egui::Area::new(egui::Id::new("lib_drag_ghost"))
        .order(egui::Order::Tooltip)
        .fixed_pos(pos + Vec2::new(14.0, 10.0))
        .interactable(false)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(RichText::new(format!("🎞 {name}")).small());
            });
        });
}

/// Ein mappa í listanum: tákn, nafn og (þegar leitinni í bakgrunni er lokið)
/// fjöldi myndbanda og opinna athugasemda í henni og undirmöppum hennar.
fn folder_row(app: &mut RynirApp, ui: &mut egui::Ui, f: &crate::library::FolderEntry, acts: &mut Vec<LibAction>, det: Option<(Cols, Option<std::time::SystemTime>)>) {
    let h = if det.is_some() { DROW_H } else { 38.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click());
    // einn smellur velur möppuna (lituð), tvísmellur opnar hana, eins og í Explorer;
    // Ctrl/Shift + smellur bætir henni við valið (með skrám og öðrum möppum)
    let is_drive = crate::drives::is_computer(&f.path) || crate::drives::label_for(&f.path).is_some();
    if !is_drive {
        app.lib_order.push(f.path.clone());
    }
    let picked = app.lib_file_pick.as_ref() == Some(&f.path) || app.lib_multi.contains(&f.path);
    if let Some((cols, time)) = det.filter(|_| ui.is_rect_visible(rect)) {
        let bg = if picked { HIGHLIGHT } else if resp.hovered() { PANEL_2 } else { Color32::TRANSPARENT };
        let path = f.path.clone();
        let icon = move |p: &egui::Painter, r: Rect| {
            if !draw_place(p, r, &path) {
                draw_folder(p, r);
            }
        };
        let kind = if crate::drives::label_for(&f.path).is_some() { t("Drif", "Drive").to_string() } else { crate::library::type_label(&f.path, true) };
        draw_detail_row(ui, rect, bg, &icon, &f.name, time, &kind, None, &cols, None);
    } else if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if picked {
            painter.rect_filled(rect, CornerRadius::same(6), HIGHLIGHT);
        } else if resp.hovered() {
            painter.rect_filled(rect, CornerRadius::same(6), PANEL_2);
        }
        let icon = Rect::from_min_size(rect.min + Vec2::new(12.0, 10.0), Vec2::new(24.0, 18.0));
        if !draw_place(painter, icon, &f.path) {
            draw_folder(painter, icon);
        }
        let inside: Vec<&LibItem> = app.library.iter().filter(|i| i.path.starts_with(&f.path)).collect();
        let open: usize = inside.iter().map(|i| i.open_notes()).sum();
        let for_me: usize = inside.iter().map(|i| i.summary.for_me).sum();
        // Í „Þessari tölvu“ er ekki leitað að myndböndum í öllum drifum: enginn fjöldi sýndur.
        let at_computer = app.browse_root().map(|d| crate::drives::is_computer(&d)).unwrap_or(false);
        let known = !at_computer && (app.lib_rx.is_none() || !inside.is_empty());
        let tx = rect.left() + 48.0;
        // Ein lína: of langt nafn er stytt með „…“ aftast (allt nafnið sést þegar músin er yfir)
        let mut job = egui::text::LayoutJob::single_section(f.name.clone(), egui::TextFormat::simple(FontId::proportional(13.5), Color32::from_gray(225)));
        job.wrap = egui::text::TextWrapping::truncate_at_width((rect.right() - tx - 44.0).max(40.0));
        let galley = painter.layout_job(job);
        let name_y = if known { rect.top() + 4.0 } else { rect.center().y - galley.size().y / 2.0 };
        painter.galley(Pos2::new(tx, name_y), galley, Color32::WHITE);
        if known {
            let pics = inside.iter().filter(|i| crate::metaclean::is_image(&i.path)).count();
            let n = inside.len() - pics;
            let vids = match n {
                0 => String::new(),
                1 => t("1 myndband", "1 video").to_string(),
                _ => tf!("{n} myndbönd", "{n} videos"),
            };
            let imgs = match pics {
                0 => String::new(),
                1 => t("1 mynd", "1 picture").to_string(),
                _ => tf!("{pics} myndir", "{pics} pictures"),
            };
            let sub = match (vids.is_empty(), imgs.is_empty()) {
                (true, true) => t("Engin myndbönd", "No videos").to_string(),
                (false, true) => vids,
                (true, false) => imgs,
                (false, false) => format!("{vids} · {imgs}"),
            };
            let sub = if open > 0 { tf!("{sub} · {open} opnar", "{sub} · {open} open") } else { sub };
            painter.text(
                Pos2::new(tx, rect.bottom() - 4.0),
                Align2::LEFT_BOTTOM,
                sub,
                FontId::proportional(11.5),
                if open > 0 { OPEN_RED } else { TEXT_DIM },
            );
        }
        if for_me > 0 {
            painter.text(
                Pos2::new(rect.right() - 32.0, rect.center().y),
                Align2::CENTER_CENTER,
                format!("@{for_me}"),
                FontId::proportional(10.5),
                ACCENT,
            );
        }
        let c = Pos2::new(rect.right() - 12.0, rect.center().y);
        let l = Line::new(1.5_f32, Color32::from_gray(if resp.hovered() { 220 } else { 110 }));
        painter.line_segment([c + Vec2::new(-3.0, -5.0), c + Vec2::new(2.0, 0.0)], l);
        painter.line_segment([c + Vec2::new(2.0, 0.0), c + Vec2::new(-3.0, 5.0)], l);
    }
    // Myndband dregið hingað: færa það í þessa möppu.
    drop_target(ui, &resp, rect, &f.path, acts);
    let resp = resp.on_hover_text(format!("{}
{}", f.name, f.path.display()));
    let mods = ui.input(|i| i.modifiers);
    if resp.double_clicked() {
        acts.push(LibAction::Navigate(f.path.clone()));
    } else if resp.clicked() && (mods.command || mods.shift) && !is_drive {
        acts.push(LibAction::SelectClick(f.path.clone(), mods.command, mods.shift));
    } else if resp.clicked() {
        acts.push(LibAction::PickFile(f.path.clone()));
    }
    let many: Vec<PathBuf> = if app.lib_multi.len() > 1 && app.lib_multi.contains(&f.path) { app.selection_in_order() } else { Vec::new() };
    resp.context_menu(|ui| {
        if !many.is_empty() {
            ui.label(RichText::new(tf!("{} valin", "{} selected", many.len())).small().color(TEXT_DIM));
            copy_button(ui, many.clone(), acts);
            zip_button(ui, many.clone(), acts);
            ui.separator();
        }
        if ui.button(t("Opna", "Open")).clicked() {
            acts.push(LibAction::Navigate(f.path.clone()));
            ui.close_menu();
        }
        if many.is_empty() && !is_drive {
            zip_button(ui, vec![f.path.clone()], acts);
        }
        if ui.button(t("📁 Ný mappa hér inni…", "📁 New folder inside…")).clicked() {
            acts.push(LibAction::NewFolder(f.path.clone()));
            ui.close_menu();
        }
        if !crate::drives::is_computer(&f.path) {
            if many.is_empty() {
                copy_button(ui, vec![f.path.clone()], acts);
            }
            paste_button(ui, &f.path, acts);
        }
        if ui.button(tf!("Opna í {}", "Open in {}", file_manager())).clicked() {
            acts.push(LibAction::Reveal(f.path.clone()));
            ui.close_menu();
        }
        if ui.button(t("Afrita slóð", "Copy path")).clicked() {
            acts.push(LibAction::Copy(f.path.display().to_string()));
            ui.close_menu();
        }
        let s = f.path.display().to_string();
        let pinned = app.settings.pinned_folders.iter().any(|p| p == &s);
        let label = if pinned {
            t("Fjarlægja úr flýtileiðum", "Remove from favourites")
        } else {
            t("Bæta í flýtileiðir", "Add to favourites")
        };
        if ui.button(label).clicked() {
            acts.push(LibAction::TogglePin(s));
            ui.close_menu();
        }
    });
}

/// Eitt myndband í listanum – sama útlit og áður: smámynd, nafn, staða og merki.
fn video_row(app: &mut RynirApp, ui: &mut egui::Ui, item: &LibItem, current: Option<&PathBuf>, acts: &mut Vec<LibAction>, det: Option<Cols>) {
    // Myndband sem ping vísaði á („Fara í möppu“) er merkt og flett að því einu sinni.
    let pinged = app.lib_select.as_ref() == Some(&item.path);
    app.lib_order.push(item.path.clone());
    let selected = current == Some(&item.path) || pinged || app.lib_multi.contains(&item.path);
    let h = if det.is_some() { DROW_H } else { 52.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click_and_drag());
    if pinged && app.lib_select_scroll {
        resp.scroll_to_me(Some(egui::Align::Center));
        app.lib_select_scroll = false;
    }
    // spilarinn fór á þetta myndband (⏮ / ⏭): fletta að því
    if app.lib_scroll_to.as_ref() == Some(&item.path) {
        resp.scroll_to_me(None);
        app.lib_scroll_to = None;
    }
    if let Some(cols) = det.filter(|_| ui.is_rect_visible(rect)) {
        let bg = if selected {
            HIGHLIGHT
        } else if resp.hovered() {
            PANEL_2
        } else {
            Color32::TRANSPARENT
        };
        let kind = if crate::metaclean::is_image(&item.path) { FileKind::Picture } else { FileKind::Video };
        let icon = move |p: &egui::Painter, r: Rect| draw_file_icon(p, r, kind);
        let st = &item.summary.state;
        let mark = match st {
            ReviewState::New => None,
            ReviewState::Open(n) => Some((state_colour(st), n.to_string())),
            _ => Some((state_colour(st), String::new())),
        };
        draw_detail_row(ui, rect, bg, &icon, &item.name, item.modified, &crate::library::type_label(&item.path, false), Some(item.size), &cols, mark);
    } else if ui.is_rect_visible(rect) {
        if !app.thumbs.contains_key(&item.path) {
            if let Some(tl) = &app.tools {
                app.thumbs.insert(item.path.clone(), None);
                let _ = app.thumb_tx.send((tl.clone(), item.path.clone()));
            }
        }
        let painter = ui.painter();
        let bg = if selected {
            HIGHLIGHT
        } else if resp.hovered() {
            PANEL_2
        } else {
            Color32::TRANSPARENT
        };
        painter.rect_filled(rect, CornerRadius::same(6), bg);
        let th = Rect::from_min_size(rect.min + Vec2::new(4.0, 6.0), Vec2::new(71.0, 40.0));
        painter.rect_filled(th, CornerRadius::same(4), Color32::from_gray(18));
        if let Some(Some(tex)) = app.thumbs.get(&item.path) {
            let sz = tex.size_vec2();
            let s = (th.width() / sz.x).min(th.height() / sz.y);
            let r = Rect::from_center_size(th.center(), sz * s);
            painter.image(tex.id(), r, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        } else {
            painter.text(th.center(), Align2::CENTER_CENTER, "▶", FontId::proportional(14.0), Color32::from_gray(70));
        }
        // Litaður kantur = staða í ferlinu.
        let st = &item.summary.state;
        painter.rect_filled(
            Rect::from_min_size(rect.min + Vec2::new(0.0, 6.0), Vec2::new(3.0, 40.0)),
            CornerRadius::same(1),
            state_colour(st),
        );
        if app.is_new(item) && !selected {
            painter.circle_filled(th.left_top() + Vec2::new(5.0, 5.0), 5.0, ACCENT);
            painter.circle_stroke(th.left_top() + Vec2::new(5.0, 5.0), 5.0, Line::new(1.5_f32, Color32::BLACK));
        }
        let tx = th.right() + 8.0;
        // Ein lína; of löng nöfn styttast með „…“ (fullt nafn birtist þegar bendillinn er yfir).
        let mut job = egui::text::LayoutJob::simple_singleline(
            item.name.clone(),
            FontId::proportional(13.5),
            Color32::from_gray(225),
        );
        job.wrap = egui::text::TextWrapping {
            max_width: (rect.right() - tx - 44.0).max(40.0),
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let galley = painter.layout_job(job);
        painter.galley(Pos2::new(tx, rect.top() + 7.0), galley, Color32::WHITE);
        let sub = match st {
            ReviewState::New => st.label(),
            ReviewState::Approved(by, _) => tf!("Samþykkt · {by}", "Approved · {by}"),
            other => tf!("{} · {} alls", "{} · {} total", other.label(), item.summary.total),
        };
        let sub_rect = painter.text(
            Pos2::new(tx, rect.bottom() - 7.0),
            Align2::LEFT_BOTTOM,
            sub,
            FontId::proportional(11.5),
            state_colour(st),
        );
        // Skráarstærð; appelsínugul ef hún er yfir Púls-mörkunum (2,5 MB).
        if item.size > 0 {
            let too_big = item.size > crate::compress::PULS_MAX_BYTES && !crate::metaclean::is_image(&item.path);
            painter.text(
                Pos2::new(sub_rect.right() + 10.0, rect.bottom() - 7.0),
                Align2::LEFT_BOTTOM,
                crate::compress::fmt_bytes(item.size),
                FontId::proportional(11.5),
                if too_big { crate::compress_ui::READY_ORANGE } else { TEXT_DIM },
            );
        }
        let c = Pos2::new(rect.right() - 18.0, rect.center().y);
        match st {
            ReviewState::Approved(..) => {
                painter.circle_filled(c, 10.0, DONE);
                painter.text(c, Align2::CENTER_CENTER, "✔", FontId::proportional(12.0), Color32::WHITE);
            }
            ReviewState::Open(n) => {
                painter.circle_filled(c, 10.0, OPEN_RED);
                painter.text(c, Align2::CENTER_CENTER, n.to_string(), FontId::proportional(11.0), Color32::BLACK);
            }
            ReviewState::Ready => {
                painter.circle_stroke(c, 9.0, Line::new(2.0_f32, READY));
            }
            ReviewState::New => {}
        }
        if item.summary.for_me > 0 {
            let pc = Pos2::new(rect.right() - 18.0, rect.top() + 9.0);
            painter.text(pc, Align2::CENTER_CENTER, format!("@{}", item.summary.for_me), FontId::proportional(10.5), ACCENT);
        }
    }
    let hover = format!(
        "{}\n{}",
        item.path.display(),
        if item.summary.users.is_empty() {
            String::new()
        } else {
            tf!("Athugasemdir frá: {}", "Notes from: {}", item.summary.users.join(", "))
        }
    );
    let picture = crate::metaclean::is_image(&item.path);
    let hover = if item.size > crate::compress::PULS_MAX_BYTES && !picture {
        format!(
            "{hover}\n{}",
            tf!(
                "⚠ Of stór fyrir Púls (hámark {}). Hægrismelltu → Þjappa myndbandi.",
                "⚠ Too big for Púls (max {}). Right-click → Compress video.",
                crate::compress::fmt_bytes(crate::compress::PULS_MAX_BYTES)
            )
        )
    } else {
        hover
    };
    // Draga myndbandið: á möppu í safninu = færa það þangað; á tímalínuna í klippiflipanum;
    // út fyrir gluggann = afhent stýrikerfinu (Explorer, Finder, póstur, Premiere…).
    if resp.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), crate::edit::LibDrag(item.path.clone()));
    }
    let resp = resp.on_hover_text(hover);

    // „Þjappa strax“-hnappur (sjálfgefið Púls). Teiknaður ofan á línuna svo hann fái smellinn.
    let b = Rect::from_center_size(Pos2::new(rect.right() - 46.0, rect.center().y), Vec2::splat(24.0));
    // (myndir eru ekki þjappaðar: enginn hnappur)
    // (ekki heldur í Nánar-sýn: þar er bara tafla)
    let no_button = picture || det.is_some();
    let bresp = ui.interact(if no_button { Rect::NOTHING } else { b }, ui.id().with(("quick_compress", &item.path)), Sense::click());
    if ui.is_rect_visible(b) && !no_button {
        let running = app.compress.is_running(&item.path);
        let queued = app.compress.is_queued(&item.path);
        let p = ui.painter();
        let fill = if bresp.hovered() {
            Color32::from_rgb(0x44, 0x45, 0x48)
        } else if running || queued {
            HIGHLIGHT
        } else {
            Color32::from_rgb(0x34, 0x34, 0x36)
        };
        p.rect_filled(b, CornerRadius::same(5), fill);
        let col = if queued { Color32::from_gray(150) } else { Color32::from_gray(230) };
        let l = Line::new(1.6_f32, col);
        let k = b.center();
        // Tvær örvar sem vísa að miðlínu = þjappa.
        p.line_segment([k + Vec2::new(-6.0, 0.0), k + Vec2::new(6.0, 0.0)], l);
        p.line_segment([k + Vec2::new(0.0, -8.0), k + Vec2::new(0.0, -2.5)], l);
        p.line_segment([k + Vec2::new(-3.0, -5.0), k + Vec2::new(0.0, -2.5)], l);
        p.line_segment([k + Vec2::new(3.0, -5.0), k + Vec2::new(0.0, -2.5)], l);
        p.line_segment([k + Vec2::new(0.0, 8.0), k + Vec2::new(0.0, 2.5)], l);
        p.line_segment([k + Vec2::new(-3.0, 5.0), k + Vec2::new(0.0, 2.5)], l);
        p.line_segment([k + Vec2::new(3.0, 5.0), k + Vec2::new(0.0, 2.5)], l);
        if let Some(f) = app.compress.fraction(&item.path) {
            // Framvinduhringur utan um hnappinn.
            let n = 40;
            let pts: Vec<Pos2> = (0..=((n as f32 * f.clamp(0.02, 1.0)) as usize))
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + i as f32 / n as f32 * std::f32::consts::TAU;
                    k + Vec2::new(a.cos(), a.sin()) * 15.0
                })
                .collect();
            p.add(egui::Shape::line(pts, Line::new(2.5_f32, ACCENT)));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
    }
    let tip = app.quick_compress_tip(&item.path);
    let mods = ui.input(|i| i.modifiers);
    if bresp.on_hover_text(tip).clicked() {
        acts.push(LibAction::CompressNow(item.path.clone()));
    } else if resp.clicked() && (mods.command || mods.shift) {
        // Ctrl: bæta við / taka af. Shift: allar skrár á milli. (Eins og í Explorer/Finder.)
        if app.lib_multi.is_empty() {
            // það sem var valið fyrir verður hluti af valinu
            let before = if app.main_tab == MainTab::Edit { app.edit_pick.clone() } else { current.cloned() };
            if let Some(b) = before.filter(|b| b != &item.path) {
                app.lib_multi.push(b.clone());
                if app.lib_anchor.is_none() {
                    app.lib_anchor = Some(b);
                }
            }
        }
        if mods.shift {
            let order = &app.lib_order_prev;
            let anchor = app.lib_anchor.clone().unwrap_or_else(|| item.path.clone());
            let (a, b) = (order.iter().position(|p| *p == anchor), order.iter().position(|p| *p == item.path));
            let range: Vec<PathBuf> = match (a, b) {
                (Some(a), Some(b)) => order[a.min(b)..=a.max(b)].to_vec(),
                _ => vec![item.path.clone()],
            };
            if !mods.command {
                app.lib_multi.clear();
            }
            for p in range {
                if !app.lib_multi.contains(&p) {
                    app.lib_multi.push(p);
                }
            }
        } else if let Some(i) = app.lib_multi.iter().position(|p| *p == item.path) {
            app.lib_multi.remove(i);
            app.lib_anchor = Some(item.path.clone());
        } else {
            app.lib_multi.push(item.path.clone());
            app.lib_anchor = Some(item.path.clone());
        }
    } else if resp.clicked() && !app.lib_multi.is_empty() && !resp.double_clicked() {
        // venjulegur smellur: valið hreinsað, svo eins og áður
        app.lib_multi.clear();
        app.lib_anchor = Some(item.path.clone());
        if app.main_tab == MainTab::Edit {
            app.edit_pick = Some(item.path.clone());
        } else {
            acts.push(LibAction::OpenVideo(item.path.clone()));
        }
    } else if app.main_tab == MainTab::Edit {
        // einn smellur velur skrána; tvísmellt: lítill forskoðunargluggi spilar hana
        if resp.clicked() || resp.drag_started() {
            app.edit_pick = Some(item.path.clone());
        }
        if resp.double_clicked() {
            acts.push(LibAction::Preview(item.path.clone()));
        }
    } else if resp.double_clicked() {
        // tvísmellt í Rýna líka: litli forskoðunarglugginn (fyrri smellurinn opnaði það í spilaranum)
        acts.push(LibAction::Preview(item.path.clone()));
    } else if resp.clicked() {
        acts.push(LibAction::OpenVideo(item.path.clone()));
    }
    if resp.clicked() && !(mods.command || mods.shift) {
        app.lib_anchor = Some(item.path.clone());
        // myndband valið: Ctrl+C afritar það (ekki möppu eða skrá sem var smellt á áður)
        app.lib_file_pick = None;
    }
    let many: Vec<PathBuf> = if app.lib_multi.len() > 1 && app.lib_multi.contains(&item.path) { app.lib_multi.clone() } else { Vec::new() };
    let plug = if app.plugins.plugins.is_empty() { Vec::new() } else { plugin_items(app, if many.is_empty() { std::slice::from_ref(&item.path) } else { &many }) };
    resp.context_menu(|ui| {
        if !many.is_empty() {
            // margar valdar: aðgerðir fyrir þær allar
            let vids = many.iter().filter(|p| crate::media::is_video(p)).count();
            ui.label(RichText::new(tf!("{} skrár valdar", "{} files selected", many.len())).small().color(TEXT_DIM));
            copy_button(ui, many.clone(), acts);
            zip_button(ui, many.clone(), acts);
            if vids > 0 && ui.button(tf!("Þjappa {vids} myndböndum", "Compress {vids} videos")).clicked() {
                acts.push(LibAction::CompressMany(many.clone()));
                ui.close_menu();
            }
            if ui.button(RichText::new(tf!("🗑 Eyða {} skrám…", "🗑 Delete {} files…", many.len())).color(OPEN_RED)).clicked() {
                acts.push(LibAction::DeleteMany(many.clone()));
                ui.close_menu();
            }
            ui.separator();
        }
        if ui.button(t("Opna", "Open")).clicked() {
            acts.push(LibAction::OpenVideo(item.path.clone()));
            ui.close_menu();
        }
        if ui.button(t("✂ Setja á tímalínuna", "✂ Add to timeline")).clicked() {
            acts.push(LibAction::AddToEdit(item.path.clone()));
            ui.close_menu();
        }
        if picture {
            if ui
                .button(t("🧹 Fjarlægja lýsigögn", "🧹 Remove metadata"))
                .on_hover_text(t(
                    "Hreint afrit með sama nafni í möppunni „Hreinsað“: án EXIF/GPS, XMP, C2PA og gervigreindarmerkinga. Frumritið er óbreytt.",
                    "A clean copy with the same name in the “Hreinsað” folder: without EXIF/GPS, XMP, C2PA and AI labels. The original is unchanged.",
                ))
                .clicked()
            {
                acts.push(LibAction::CleanMeta(item.path.clone()));
                ui.close_menu();
            }
        } else {
            if ui.button(t("Þjappa myndbandi…", "Compress video…")).clicked() {
                acts.push(LibAction::CompressDialog(item.path.clone()));
                ui.close_menu();
            }
            let quick = app.quick_compress_tip(&item.path);
            if ui.button(quick).clicked() {
                acts.push(LibAction::CompressNow(item.path.clone()));
                ui.close_menu();
            }
        }
        plugin_buttons(ui, &plug, acts);
        ui.separator();
        if ui.button(tf!("Sýna í {}", "Show in {}", file_manager())).clicked() {
            acts.push(LibAction::Reveal(item.path.clone()));
            ui.close_menu();
        }
        if many.is_empty() {
            copy_button(ui, vec![item.path.clone()], acts);
            zip_button(ui, vec![item.path.clone()], acts);
        }
        if ui.button(t("Afrita slóð", "Copy path")).clicked() {
            acts.push(LibAction::Copy(item.path.display().to_string()));
            ui.close_menu();
        }
        if let Some(dir) = item.path.parent() {
            if ui.button(t("📁 Ný mappa…", "📁 New folder…")).clicked() {
                acts.push(LibAction::NewFolder(dir.to_path_buf()));
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.button(RichText::new(t("🗑 Eyða…", "🗑 Delete…")).color(OPEN_RED)).clicked() {
            acts.push(LibAction::Delete(item.path.clone()));
            ui.close_menu();
        }
    });
}

/// Önnur skrá (ekki myndband eða mynd), sýnd þegar „Allar skrár“ er valið.
/// Smellur velur hana, tvísmellur opnar hana í forritinu sem stýrikerfið velur.
fn other_row(app: &mut RynirApp, ui: &mut egui::Ui, o: &crate::library::OtherFile, acts: &mut Vec<LibAction>, det: Option<Cols>) {
    app.lib_order.push(o.path.clone());
    let selected = app.lib_file_pick.as_ref() == Some(&o.path) || app.lib_multi.contains(&o.path);
    let h = if det.is_some() { DROW_H } else { 32.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::click_and_drag());
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            HIGHLIGHT
        } else if resp.hovered() {
            PANEL_2
        } else {
            Color32::TRANSPARENT
        };
        let icon = |p: &egui::Painter, r: Rect| draw_file_icon(p, r, FileKind::Other);
        if let Some(cols) = det {
            draw_detail_row(ui, rect, bg, &icon, &o.name, o.modified, &crate::library::type_label(&o.path, false), Some(o.size), &cols, None);
        } else {
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(6), bg);
            icon(p, Rect::from_center_size(Pos2::new(rect.left() + 18.0, rect.center().y), Vec2::new(18.0, 18.0)));
            let size = crate::compress::fmt_bytes(o.size);
            let size_g = p.layout_no_wrap(size, FontId::proportional(11.5), TEXT_DIM);
            let tx = rect.left() + 38.0;
            let mut job = egui::text::LayoutJob::simple_singleline(o.name.clone(), FontId::proportional(13.0), Color32::from_gray(200));
            job.wrap = egui::text::TextWrapping { max_width: (rect.right() - tx - size_g.size().x - 16.0).max(40.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
            let g = p.layout_job(job);
            p.galley(Pos2::new(tx, rect.center().y - g.size().y / 2.0), g, Color32::WHITE);
            p.galley(Pos2::new(rect.right() - 8.0 - size_g.size().x, rect.center().y - size_g.size().y / 2.0), size_g, TEXT_DIM);
        }
    }
    // Má líka draga út í Explorer/Finder eða önnur forrit
    if resp.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), crate::edit::LibDrag(o.path.clone()));
    }
    let resp = resp.on_hover_text(format!("{}\n{} · {}", o.path.display(), crate::compress::fmt_bytes(o.size), fmt_time(o.modified)));
    let mods = ui.input(|i| i.modifiers);
    // zip: spurt hvert á að afpakka; verkefni (.rnedit / .meditz): opnað í klippiflipanum
    let ext = o.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let open_act = if ext == "zip" {
        LibAction::Unzip(o.path.clone())
    } else if crate::app::is_edit_project(&o.path) {
        LibAction::OpenProject(o.path.clone())
    } else {
        LibAction::OpenSystem(o.path.clone())
    };
    let many: Vec<PathBuf> = if app.lib_multi.len() > 1 && app.lib_multi.contains(&o.path) { app.selection_in_order() } else { Vec::new() };
    if resp.double_clicked() {
        acts.push(open_act);
    } else if resp.clicked() && (mods.command || mods.shift) {
        acts.push(LibAction::SelectClick(o.path.clone(), mods.command, mods.shift));
    } else if resp.clicked() {
        acts.push(LibAction::PickFile(o.path.clone()));
    }
    let plug = if app.plugins.plugins.is_empty() { Vec::new() } else { plugin_items(app, if many.is_empty() { std::slice::from_ref(&o.path) } else { &many }) };
    resp.context_menu(|ui| {
        if !many.is_empty() {
            ui.label(RichText::new(tf!("{} valin", "{} selected", many.len())).small().color(TEXT_DIM));
            copy_button(ui, many.clone(), acts);
            zip_button(ui, many.clone(), acts);
            ui.separator();
        }
        if ext == "zip" {
            if ui.button(t("📦 Afpakka…", "📦 Extract…")).on_hover_text(t("Velja möppu til að afpakka í", "Choose a folder to extract into")).clicked() {
                acts.push(LibAction::Unzip(o.path.clone()));
                ui.close_menu();
            }
        } else if crate::app::is_edit_project(&o.path) {
            if ui.button(t("✂ Opna í klippiflipanum", "✂ Open in the Edit tab")).clicked() {
                acts.push(LibAction::OpenProject(o.path.clone()));
                ui.close_menu();
            }
        }
        if ui.button(t("Opna", "Open")).clicked() {
            acts.push(LibAction::OpenSystem(o.path.clone()));
            ui.close_menu();
        }
        plugin_buttons(ui, &plug, acts);
        if many.is_empty() {
            zip_button(ui, vec![o.path.clone()], acts);
        }
        if ui.button(tf!("Sýna í {}", "Show in {}", file_manager())).clicked() {
            acts.push(LibAction::Reveal(o.path.clone()));
            ui.close_menu();
        }
        if many.is_empty() {
            copy_button(ui, vec![o.path.clone()], acts);
        }
        if ui.button(t("Afrita slóð", "Copy path")).clicked() {
            acts.push(LibAction::Copy(o.path.display().to_string()));
            ui.close_menu();
        }
        if let Some(dir) = o.path.parent() {
            if ui.button(t("📁 Ný mappa…", "📁 New folder…")).clicked() {
                acts.push(LibAction::NewFolder(dir.to_path_buf()));
                ui.close_menu();
            }
        }
        ui.separator();
        if ui.button(RichText::new(t("🗑 Eyða…", "🗑 Delete…")).color(OPEN_RED)).clicked() {
            acts.push(LibAction::Delete(o.path.clone()));
            ui.close_menu();
        }
    });
}

/// Ein lína í möpputrénu.
struct TreeRow {
    path: PathBuf,
    name: String,
    depth: usize,
}

/// Efsta mappa trésins fyrir slóð: drifið/netdrifið sem hún er á.
fn tree_root(cur: &Path) -> PathBuf {
    // Skjámyndir fyrir lýsinguna: RYNIR_DEMO_TREE_ROOT=<mappa> lætur tréð byrja þar (eins og
    // netdrif), svo aðrar möppur tölvunnar sjáist ekki.
    if let Some(r) = std::env::var_os("RYNIR_DEMO_TREE_ROOT").map(PathBuf::from) {
        if cur.starts_with(&r) {
            return r;
        }
    }
    // Tréð byrjar í „Þessari tölvu“, svo öll drifin sjáist og hægt sé að fara alla leið niður.
    if crate::drives::is_computer(cur) || crate::drives::drive_of(cur).is_some() {
        return crate::drives::computer();
    }
    let top = cur
        .ancestors()
        .filter(|a| !a.as_os_str().is_empty())
        .last()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| cur.to_path_buf());
    if !cfg!(windows) {
        // /Volumes/<drif>/… (Mac) eða /mnt/<drif>/… (Linux) → byrja í drifinu sjálfu.
        let parts: Vec<_> = cur.components().collect();
        if parts.len() >= 3 {
            let second = parts[1].as_os_str().to_string_lossy().to_string();
            if second == "Volumes" || second == "mnt" || second == "media" {
                return parts[..3].iter().collect();
            }
        }
    }
    top
}

/// Möpputré: byrjar efst á drifinu og opnast sjálfkrafa niður að opnu möppunni.
/// Undirmöppur eru lesnar í bakgrunni þegar grein er opnuð.
fn tree_ui(app: &mut RynirApp, ui: &mut egui::Ui, ctx: &egui::Context, acts: &mut Vec<LibAction>) {
    let Some(cur) = app.browse_root() else { return };
    // Eins og í Explorer: tréð byrjar efst á drifinu (t.d. „Y:“ eða „\\netthjonn\gogn“), svo
    // möppurnar fyrir ofan og við hlið opnu möppunnar sjáist líka. Á Mac byrjar það í
    // netdrifinu sjálfu (/Volumes/<drif>) en ekki í rót tölvunnar.
    let root = tree_root(&cur);
    // Þegar flakkað er: opna greinarnar niður að opnu möppunni og skruna að henni.
    let sync_id = egui::Id::new("tree_synced_for");
    let synced: Option<PathBuf> = ui.data(|d| d.get_temp(sync_id));
    let scroll_id = egui::Id::new("tree_scroll_pending");
    let just_synced = synced.as_ref() != Some(&cur);
    if just_synced {
        // Opna greinarnar frá rótinni (eða drifinu, þegar tréð byrjar í „Þessari tölvu“)
        // niður að opnu möppunni.
        let base = if crate::drives::is_computer(&root) { crate::drives::drive_of(&cur) } else { Some(root.clone()) };
        if let Some(base) = base {
            for a in cur.ancestors() {
                if !a.starts_with(&base) {
                    break;
                }
                app.tree_open.insert(a.to_path_buf());
            }
        }
        ui.data_mut(|d| d.insert_temp(sync_id, cur.clone()));
        // Skruna þegar lína opnu möppunnar er komin (möppurnar hlaðast í bakgrunni).
        ui.data_mut(|d| d.insert_temp(scroll_id, true));
    }
    let want_scroll: bool = ui.data(|d| d.get_temp(scroll_id)).unwrap_or(false);
    let mut scrolled = false;
    app.tree_open.insert(root.clone());

    // Fletja tréð út í línur.
    let mut rows = vec![TreeRow { path: root.clone(), name: crumb_label(&root), depth: 0 }];
    let mut i = 0;
    let mut wanted: Vec<PathBuf> = Vec::new();
    while i < rows.len() {
        let p = rows[i].path.clone();
        if app.tree_open.contains(&p) {
            match app.tree_children.get(&p) {
                Some(Some(kids)) => {
                    let d = rows[i].depth + 1;
                    let new: Vec<TreeRow> =
                        kids.iter().map(|k| TreeRow { path: k.path.clone(), name: k.name.clone(), depth: d }).collect();
                    let at = i + 1;
                    rows.splice(at..at, new);
                }
                Some(None) => {}
                None => wanted.push(p),
            }
        }
        i += 1;
    }
    for w in wanted {
        app.tree_request(ctx, &w, false);
    }

    let row_h = 21.0;
    let mut toggle: Option<PathBuf> = None;
    egui::Frame::default()
        .fill(Color32::from_rgb(0x22, 0x25, 0x2A))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(2, 3))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("folder_tree")
                .max_height(app.settings.tree_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for r in &rows {
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), row_h), Sense::click());
                        let here = r.path == cur;
                        if want_scroll && here {
                            resp.scroll_to_me(Some(egui::Align::Center));
                            scrolled = true;
                        }
                        let x = rect.left() + 4.0 + r.depth as f32 * 14.0;
                        if ui.is_rect_visible(rect) {
                            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                            if here {
                                painter.rect_filled(rect, CornerRadius::same(4), HIGHLIGHT);
                            } else if resp.hovered() {
                                painter.rect_filled(rect, CornerRadius::same(4), PANEL_2);
                            }
                            let cy = rect.center().y;
                            let open = app.tree_open.contains(&r.path);
                            let leaf = matches!(app.tree_children.get(&r.path), Some(Some(k)) if k.is_empty());
                            if !leaf {
                                let col = Color32::from_gray(150);
                                let tri = if open {
                                    vec![Pos2::new(x, cy - 2.5), Pos2::new(x + 8.0, cy - 2.5), Pos2::new(x + 4.0, cy + 2.5)]
                                } else {
                                    vec![Pos2::new(x + 2.0, cy - 4.0), Pos2::new(x + 7.0, cy), Pos2::new(x + 2.0, cy + 4.0)]
                                };
                                painter.add(egui::Shape::convex_polygon(tri, col, Line::NONE));
                            }
                            let icon = Rect::from_min_size(Pos2::new(x + 12.0, cy - 6.0), Vec2::new(15.0, 12.0));
                            if !draw_place(&painter, icon, &r.path) {
                                draw_folder(&painter, icon);
                            }
                            painter.text(
                                Pos2::new(x + 32.0, cy),
                                Align2::LEFT_CENTER,
                                &r.name,
                                FontId::proportional(13.0),
                                if here { Color32::WHITE } else { Color32::from_gray(205) },
                            );
                        }
                        drop_target(ui, &resp, rect, &r.path, acts);
                        let resp = resp.on_hover_text(r.path.display().to_string());
                        if resp.double_clicked() {
                            toggle = Some(r.path.clone());
                        } else if resp.clicked() {
                            let on_arrow = resp.interact_pointer_pos().map(|p| p.x < x + 11.0).unwrap_or(false);
                            if on_arrow {
                                toggle = Some(r.path.clone());
                            } else {
                                app.tree_open.insert(r.path.clone());
                                if !here {
                                    acts.push(LibAction::Navigate(r.path.clone()));
                                }
                            }
                        }
                        resp.context_menu(|ui| {
                            if !crate::drives::is_computer(&r.path) && ui.button(t("📁 Ný mappa hér inni…", "📁 New folder inside…")).clicked() {
                                acts.push(LibAction::NewFolder(r.path.clone()));
                                ui.close_menu();
                            }
                            if ui.button(tf!("Opna í {}", "Open in {}", file_manager())).clicked() {
                                acts.push(LibAction::Reveal(r.path.clone()));
                                ui.close_menu();
                            }
                            if ui.button(t("Afrita slóð", "Copy path")).clicked() {
                                acts.push(LibAction::Copy(r.path.display().to_string()));
                                ui.close_menu();
                            }
                        });
                    }
                });
        });
    if scrolled {
        ui.data_mut(|d| d.insert_temp(scroll_id, false));
    }
    if let Some(p) = toggle {
        if !app.tree_open.remove(&p) {
            app.tree_open.insert(p);
        }
    }
    // Dragðu til að breyta hæð trésins.
    let (handle, hresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), Sense::drag());
    let hc = if hresp.hovered() || hresp.dragged() { Color32::from_gray(140) } else { Color32::from_gray(70) };
    ui.painter().line_segment(
        [
            Pos2::new(handle.center().x - 14.0, handle.center().y),
            Pos2::new(handle.center().x + 14.0, handle.center().y),
        ],
        Line::new(2.0_f32, hc),
    );
    if hresp.dragged() {
        app.settings.tree_height = (app.settings.tree_height + hresp.drag_delta().y).clamp(60.0, 700.0);
    }
    hresp.on_hover_cursor(egui::CursorIcon::ResizeVertical);
}
