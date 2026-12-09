//! Útflutningur á breytingalista sem ein HTML-skrá (myndir innbyggðar),
//! sem hægt er að senda klippara eða prenta.

use crate::media::{frame_png, MediaInfo, Tools};
use crate::review::{Note, Stroke, Tool};
use base64::Engine;
use std::collections::BTreeMap;
use std::path::Path;

pub struct ExportJob {
    pub tools: Tools,
    pub info: MediaInfo,
    pub notes: Vec<(Note, bool, Option<String>)>,
    pub strokes: Vec<Stroke>,
    pub timecode: Box<dyn Fn(i64) -> String + Send>,
    pub title: String,
    /// Staða í ferlinu, t.d. „Samþykkt af Önnu 03.12.2026 14:20“.
    pub status: String,
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\n', "<br>")
}

fn date(secs: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(secs, 0)
        .single()
        .map(|d| d.format("%d.%m.%Y %H:%M").to_string())
        .unwrap_or_default()
}

fn svg_for(strokes: &[&Stroke], w: f32, h: f32) -> String {
    let k = h / 1080.0;
    let mut s = format!(
        r#"<svg class="ov" viewBox="0 0 {w} {h}" xmlns="http://www.w3.org/2000/svg">"#
    );
    for st in strokes {
        let c = format!(
            "rgba({},{},{},{:.2})",
            st.colour[0],
            st.colour[1],
            st.colour[2],
            st.colour[3] as f32 / 255.0
        );
        let lw = (st.width * k).max(1.0);
        let p: Vec<(f32, f32)> = st.points.iter().map(|p| (p[0] * w, p[1] * h)).collect();
        if p.is_empty() {
            continue;
        }
        match st.tool {
            Tool::Brush | Tool::Line => {
                let pts: Vec<String> = p.iter().map(|(x, y)| format!("{x:.1},{y:.1}")).collect();
                s += &format!(
                    r#"<polyline points="{}" fill="none" stroke="{c}" stroke-width="{lw:.1}" stroke-linecap="round" stroke-linejoin="round"/>"#,
                    pts.join(" ")
                );
            }
            Tool::Arrow if p.len() >= 2 => {
                let (a, b) = (p[0], p[p.len() - 1]);
                let ang = (b.1 - a.1).atan2(b.0 - a.0);
                let head = (lw * 4.0).max(12.0);
                let l = (b.0 - head * (ang - 0.5).cos(), b.1 - head * (ang - 0.5).sin());
                let r = (b.0 - head * (ang + 0.5).cos(), b.1 - head * (ang + 0.5).sin());
                s += &format!(
                    r#"<polyline points="{:.1},{:.1} {:.1},{:.1}" stroke="{c}" stroke-width="{lw:.1}" stroke-linecap="round"/><polyline points="{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}" fill="none" stroke="{c}" stroke-width="{lw:.1}" stroke-linecap="round" stroke-linejoin="round"/>"#,
                    a.0, a.1, b.0, b.1, l.0, l.1, b.0, b.1, r.0, r.1
                );
            }
            Tool::Square if p.len() >= 2 => {
                let (a, b) = (p[0], p[p.len() - 1]);
                s += &format!(
                    r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="none" stroke="{c}" stroke-width="{lw:.1}"/>"#,
                    a.0.min(b.0),
                    a.1.min(b.1),
                    (a.0 - b.0).abs(),
                    (a.1 - b.1).abs()
                );
            }
            Tool::Circle if p.len() >= 2 => {
                let (a, b) = (p[0], p[p.len() - 1]);
                s += &format!(
                    r#"<ellipse cx="{:.1}" cy="{:.1}" rx="{:.1}" ry="{:.1}" fill="none" stroke="{c}" stroke-width="{lw:.1}"/>"#,
                    (a.0 + b.0) / 2.0,
                    (a.1 + b.1) / 2.0,
                    (a.0 - b.0).abs() / 2.0,
                    (a.1 - b.1).abs() / 2.0
                );
            }
            Tool::Text => {
                s += &format!(
                    r#"<text x="{:.1}" y="{:.1}" fill="{c}" font-family="Arial, sans-serif" font-size="{:.1}" dominant-baseline="hanging">{}</text>"#,
                    p[0].0,
                    p[0].1,
                    st.font_size * k,
                    esc(&st.text)
                );
            }
            _ => {}
        }
    }
    s += "</svg>";
    s
}

pub fn write_html(job: ExportJob, out: &Path) -> Result<usize, String> {
    let img_w: u32 = 960;
    let img_h = ((job.info.height as f32) * img_w as f32 / job.info.width.max(1) as f32).round();
    let mut by_frame: BTreeMap<i64, (Vec<&(Note, bool, Option<String>)>, Vec<&Stroke>)> =
        BTreeMap::new();
    let mut movie_notes = Vec::new();
    let replies: Vec<&(Note, bool, Option<String>)> =
        job.notes.iter().filter(|n| n.0.reply_to.is_some()).collect();
    for n in job.notes.iter().filter(|n| n.0.reply_to.is_none()) {
        match n.0.frame {
            Some(f) => by_frame.entry(f).or_default().0.push(n),
            None => movie_notes.push(n),
        }
    }
    for s in &job.strokes {
        if s.tool != Tool::Laser && s.tool != Tool::Eraser {
            by_frame.entry(s.frame).or_default().1.push(s);
        }
    }
    let open = job.notes.iter().filter(|n| n.0.reply_to.is_none() && !n.1).count();

    let mut html = String::new();
    html += crate::i18n::t(
        "<!DOCTYPE html><html lang=\"is\"><head><meta charset=\"utf-8\">",
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">",
    );
    html += &crate::tf!("<title>Breytingalisti – {}</title>", "<title>Change list – {}</title>", esc(&job.title));
    html += r#"<style>
body{font-family:Segoe UI,Arial,sans-serif;background:#f4f5f7;color:#1d2026;margin:0;padding:32px}
h1{margin:0 0 4px;font-size:26px}.meta{color:#667;margin-bottom:24px}
.card{background:#fff;border-radius:10px;box-shadow:0 1px 3px rgba(0,0,0,.12);padding:18px;margin-bottom:18px;page-break-inside:avoid}
.tc{display:inline-block;background:#3DA7EB;color:#fff;border-radius:6px;padding:2px 8px;font-family:Consolas,monospace;font-weight:600}
.frame{position:relative;display:inline-block;margin-top:12px;max-width:100%}.frame img{display:block;max-width:100%;border-radius:6px}
.ov{position:absolute;left:0;top:0;width:100%;height:100%}
.note{border-left:4px solid #3DA7EB;padding:6px 10px;margin:10px 0;background:#f7fbfe}
.note.done{border-color:#4caf50;background:#f4fbf4;color:#556}.who{font-size:12px;color:#778}
.reply{margin-left:22px;border-left:3px solid #c9d3dc;padding:4px 10px;margin-top:6px;font-size:14px}
.badge{font-size:12px;border-radius:10px;padding:1px 8px;margin-left:6px}.b-open{background:#ffe7e5;color:#b3261e}.b-done{background:#e3f4e4;color:#1e7a26}
</style></head><body>"#;
    html += &crate::tf!("<h1>Breytingalisti: {}</h1>", "<h1>Change list: {}</h1>", esc(&job.title));
    let approved = job.status.starts_with("Samþykkt") || job.status.starts_with("Approved");
    html += &format!(
        "<div style=\"display:inline-block;margin:6px 0 10px;padding:4px 12px;border-radius:14px;font-weight:600;{}\">{}</div>",
        if approved { "background:#e3f4e4;color:#1e7a26" } else { "background:#fff3d6;color:#8a5a00" },
        esc(&job.status)
    );
    html += &crate::tf!(
        "<div class=\"meta\">{} · {} x {} · {:.3} rammar/s · {} opnar athugasemdir af {} · útbúið {}</div>",
        "<div class=\"meta\">{} · {} x {} · {:.3} fps · {} open notes of {} · created {}</div>",
        esc(&job.info.path.display().to_string()),
        job.info.width,
        job.info.height,
        job.info.fps,
        open,
        job.notes.iter().filter(|n| n.0.reply_to.is_none()).count(),
        date(crate::review::now_secs())
    );

    let note_html = |n: &(Note, bool, Option<String>)| -> String {
        let mut h = format!(
            "<div class=\"note{}\"><div>{}</div><div class=\"who\">{} · {}<span class=\"badge {}\">{}</span></div>",
            if n.1 { " done" } else { "" },
            esc(&n.0.text),
            esc(&n.0.author),
            date(n.0.created),
            if n.1 { "b-done" } else { "b-open" },
            if n.1 {
                format!(
                    "{}{}",
                    crate::i18n::t("Lokið", "Done"),
                    n.2.as_ref().map(|b| format!(" ({})", esc(b))).unwrap_or_default()
                )
            } else {
                crate::i18n::t("Opið", "Open").to_string()
            }
        );
        for r in replies.iter().filter(|r| r.0.reply_to.as_deref() == Some(n.0.id.as_str())) {
            h += &format!(
                "<div class=\"reply\">{}<div class=\"who\">{} · {}</div></div>",
                esc(&r.0.text),
                esc(&r.0.author),
                date(r.0.created)
            );
        }
        h += "</div>";
        h
    };

    if !movie_notes.is_empty() {
        html += crate::i18n::t(
            "<div class=\"card\"><h2>Almennt um myndbandið</h2>",
            "<div class=\"card\"><h2>About the whole video</h2>",
        );
        for n in &movie_notes {
            html += &note_html(n);
        }
        html += "</div>";
    }
    let count = by_frame.len();
    for (frame, (notes, strokes)) in &by_frame {
        html += "<div class=\"card\">";
        html += &crate::tf!(
            "<span class=\"tc\">{}</span> &nbsp;Rammi {}",
            "<span class=\"tc\">{}</span> &nbsp;Frame {}",
            esc(&(job.timecode)(*frame)),
            frame + 1
        );
        for n in notes {
            html += &note_html(n);
        }
        if let Some(png) = frame_png(&job.tools, &job.info, *frame, img_w) {
            let b64 = base64::engine::general_purpose::STANDARD.encode(png);
            html += &format!(
                "<div class=\"frame\"><img src=\"data:image/png;base64,{b64}\">{}</div>",
                svg_for(strokes, img_w as f32, img_h)
            );
        }
        html += "</div>";
    }
    html += "</body></html>";
    std::fs::write(out, html).map_err(|e| crate::tf!("Gat ekki vistað {}: {e}", "Couldn't save {}: {e}", out.display()))?;
    Ok(count + movie_notes.len())
}
