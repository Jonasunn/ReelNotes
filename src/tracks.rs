//! Hljóðrásir (tungumál) og textar myndbanda: rásir inni í skránni (t.d. íslenskt og enskt tal,
//! íslenskur texti í mkv) og textaskrár við hlið myndbandsins (.srt, .ass, .vtt). Textinn er
//! lesinn með ffmpeg (breytt í SRT) og sýndur neðst á myndinni.

use crate::media::{command, Tools};
use std::path::{Path, PathBuf};
use std::process::Stdio;

#[derive(Clone, Debug, PartialEq)]
pub struct AudioTrack {
    /// Númer meðal hljóðrása skrárinnar (`-map 0:a:N`).
    pub n: usize,
    pub label: String,
    pub lang: String,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SubSource {
    /// Textarás inni í skránni (`-map 0:s:N`).
    Embedded(usize),
    /// Textaskrá við hlið myndbandsins.
    File(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SubTrack {
    pub source: SubSource,
    pub label: String,
    pub lang: String,
    /// Myndtextar (PGS / DVD) eru myndir en ekki texti og eru ekki studdir.
    pub text: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracks {
    pub audio: Vec<AudioTrack>,
    pub subs: Vec<SubTrack>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// Stutt nafn í lokuðum lista: bara tungumálið („Íslenska – Surround“ → „Íslenska“).
pub fn short_label(label: &str) -> String {
    let s = label.split(" – ").next().unwrap_or(label);
    let s = s.split(" (").next().unwrap_or(s);
    if s.chars().count() > 16 { format!("{}…", s.chars().take(15).collect::<String>()) } else { s.to_string() }
}

/// Val á hljóðrás og texta (í Rýna og forskoðunarglugganum). Skilar (ný hljóðrás, nýr texti),
/// þar sem nýr texti er Some(None) = enginn texti.
pub fn track_pickers(ui: &mut eframe::egui::Ui, salt: &str, tr: &Tracks, cur_audio: Option<usize>, cur_sub: Option<usize>) -> (Option<usize>, Option<Option<usize>>) {
    use crate::i18n::t;
    use eframe::egui;
    let mut pick_audio = None;
    let mut pick_sub = None;
    if tr.audio.len() > 1 {
        let shown = cur_audio.and_then(|n| tr.audio.iter().find(|a| a.n == n)).or_else(|| tr.audio.iter().find(|a| a.default)).or(tr.audio.first()).map(|a| short_label(&a.label)).unwrap_or_default();
        egui::ComboBox::from_id_salt((salt, "audio")).width(96.0).selected_text(crate::tf!("Tal: {shown}", "Audio: {shown}")).show_ui(ui, |ui| {
            for a in &tr.audio {
                let on = cur_audio == Some(a.n) || (cur_audio.is_none() && a.default);
                if ui.selectable_label(on, &a.label).clicked() {
                    pick_audio = Some(a.n);
                }
            }
        })
        .response
        .on_hover_text(t("Tungumál (hljóðrás)", "Language (audio track)"));
    }
    if !tr.subs.is_empty() {
        let shown = cur_sub.and_then(|i| tr.subs.get(i)).map(|s| short_label(&s.label)).unwrap_or_else(|| t("Enginn texti", "No subtitles").to_string());
        egui::ComboBox::from_id_salt((salt, "subs")).width(104.0).selected_text(format!("💬 {shown}")).show_ui(ui, |ui| {
            if ui.selectable_label(cur_sub.is_none(), t("Enginn texti", "No subtitles")).clicked() {
                pick_sub = Some(None);
            }
            for (i, s) in tr.subs.iter().enumerate() {
                let label = if s.text { s.label.clone() } else { crate::tf!("{} (mynd, ekki studdur)", "{} (picture, not supported)", s.label) };
                if ui.add_enabled(s.text, egui::SelectableLabel::new(cur_sub == Some(i), label)).clicked() {
                    pick_sub = Some(Some(i));
                }
            }
        })
        .response
        .on_hover_text(t("Texti á myndinni", "Subtitles on the picture"));
    }
    (pick_audio, pick_sub)
}

/// Tungumálskóði → nafn á tungumáli viðmótsins (is/isl/ice → Íslenska o.s.frv.).
pub fn lang_name(code: &str) -> String {
    let c = code.trim().to_lowercase();
    let (is, en) = match c.as_str() {
        "is" | "isl" | "ice" | "icelandic" | "islenska" | "íslenska" => ("Íslenska", "Icelandic"),
        "en" | "eng" | "english" | "enska" => ("Enska", "English"),
        "da" | "dan" | "danish" => ("Danska", "Danish"),
        "no" | "nor" | "nob" | "nno" | "norwegian" => ("Norska", "Norwegian"),
        "sv" | "swe" | "swedish" => ("Sænska", "Swedish"),
        "de" | "ger" | "deu" | "german" => ("Þýska", "German"),
        "fr" | "fre" | "fra" | "french" => ("Franska", "French"),
        "es" | "spa" | "spanish" => ("Spænska", "Spanish"),
        "it" | "ita" | "italian" => ("Ítalska", "Italian"),
        "pl" | "pol" | "polish" => ("Pólska", "Polish"),
        "fi" | "fin" | "finnish" => ("Finnska", "Finnish"),
        "ja" | "jpn" | "japanese" => ("Japanska", "Japanese"),
        _ => return code.to_string(),
    };
    crate::i18n::t(is, en).to_string()
}

/// Staðlaður tungumálskóði (svo „isl“, „ice“ og „is“ teljist sama tungumál).
pub fn lang_key(code: &str) -> String {
    match code.trim().to_lowercase().as_str() {
        "is" | "isl" | "ice" | "icelandic" => "is".into(),
        "en" | "eng" | "english" => "en".into(),
        other => other.to_string(),
    }
}

/// Tungumál giskað út frá nafni textaskrár: „Mynd - ICE.srt“, „mynd.is.srt“, „…Isl…“.
fn lang_from_name(name: &str) -> String {
    let lower = name.to_lowercase();
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    for w in words.iter().rev() {
        let k = lang_key(w);
        if k == "is" || k == "en" || ["da", "dan", "no", "nor", "sv", "swe", "de", "ger", "fr", "fre", "es", "spa"].contains(w) {
            return k;
        }
    }
    String::new()
}

const SUB_EXT: [&str; 4] = ["srt", "ass", "ssa", "vtt"];
const TEXT_CODECS: [&str; 8] = ["subrip", "srt", "ass", "ssa", "mov_text", "webvtt", "text", "microdvd"];

/// Rásir skrárinnar (ffprobe) og textaskrár í sömu möppu.
pub fn probe_tracks(tools: &Tools, video: &Path) -> Tracks {
    let mut t = Tracks::default();
    let out = command(&tools.ffprobe)
        .args(["-v", "error", "-print_format", "json", "-show_streams"])
        .arg(video)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    if let Ok(o) = out {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&o.stdout) {
            let streams = v["streams"].as_array().cloned().unwrap_or_default();
            let (mut na, mut ns) = (0usize, 0usize);
            for s in &streams {
                let kind = s["codec_type"].as_str().unwrap_or("");
                let lang = s["tags"]["language"].as_str().unwrap_or("").to_string();
                let title = s["tags"]["title"].as_str().unwrap_or("").to_string();
                let codec = s["codec_name"].as_str().unwrap_or("").to_string();
                let default = s["disposition"]["default"].as_i64() == Some(1);
                let name = |n: usize| -> String {
                    let l = if lang.is_empty() || lang == "und" { String::new() } else { lang_name(&lang) };
                    match (l.is_empty(), title.is_empty()) {
                        (false, true) => l,
                        (true, false) => title.clone(),
                        // titill sem er bara nafn tungumálsins („English“, „Íslenska“) er óþarfur
                        (false, false) if title.to_lowercase() == l.to_lowercase() || lang_key(&title) == lang_key(&lang) || lang_key(&title.to_lowercase().replace('í', "i")) == lang_key(&lang) => l,
                        (false, false) => format!("{l} – {title}"),
                        (true, true) => crate::tf!("Rás {}", "Track {}", n + 1),
                    }
                };
                match kind {
                    "audio" => {
                        t.audio.push(AudioTrack { n: na, label: name(na), lang: lang_key(&lang), default });
                        na += 1;
                    }
                    "subtitle" => {
                        let text = TEXT_CODECS.contains(&codec.as_str());
                        t.subs.push(SubTrack { source: SubSource::Embedded(ns), label: name(ns), lang: lang_key(&lang), text });
                        ns += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    // textaskrár í sömu möppu (bíómyndamöppur hafa oftast eina mynd og textana hennar)
    if let Some(dir) = video.parent() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| SUB_EXT.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)).collect())
            .unwrap_or_default();
        let videos_here = std::fs::read_dir(dir).map(|rd| rd.flatten().filter(|e| crate::media::is_video(&e.path())).count()).unwrap_or(1);
        let stem = video.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        // í möppu með mörg myndbönd: bara textar sem byrja eins og nafn myndbandsins
        if videos_here > 1 {
            let head: String = stem.chars().take(8).collect();
            files.retain(|f| f.file_stem().map(|s| s.to_string_lossy().to_lowercase().starts_with(&head)).unwrap_or(false));
        }
        files.sort();
        for f in files {
            let fname = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let lang = lang_from_name(&fname);
            let label = if lang.is_empty() { fname.clone() } else { format!("{} ({fname})", lang_name(&lang)) };
            t.subs.push(SubTrack { source: SubSource::File(f), label, lang, text: true });
        }
    }
    t
}

/// Les textann (rás inni í skránni eða textaskrá) sem lista af línum með tímum.
pub fn load_cues(tools: &Tools, video: &Path, sub: &SubTrack) -> Result<Vec<Cue>, String> {
    if !sub.text {
        return Err(crate::i18n::t("Þessi texti er mynd (PGS/DVD) og er ekki studdur.", "This subtitle is a picture (PGS/DVD) and isn't supported.").into());
    }
    let mut cmd = command(&tools.ffmpeg);
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"]);
    match &sub.source {
        SubSource::Embedded(n) => {
            cmd.arg("-i").arg(video).args(["-map", &format!("0:s:{n}")]);
        }
        SubSource::File(f) => {
            // gamlar íslenskar textaskrár eru oft ekki í UTF-8 (Windows-1252)
            let utf8 = std::fs::read(f).map(|b| std::str::from_utf8(&b).is_ok()).unwrap_or(true);
            if !utf8 {
                cmd.args(["-sub_charenc", "CP1252"]);
            }
            cmd.arg("-i").arg(f);
        }
    }
    let out = cmd.args(["-f", "srt", "-"]).stdout(Stdio::piped()).stderr(Stdio::piped()).output().map_err(|e| e.to_string())?;
    if !out.status.success() && out.stdout.is_empty() {
        return Err(String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("ffmpeg").to_string());
    }
    Ok(parse_srt(&String::from_utf8_lossy(&out.stdout)))
}

fn srt_time(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let mut it = s.split(':');
    let h: f64 = it.next()?.trim().parse().ok()?;
    let m: f64 = it.next()?.trim().parse().ok()?;
    let sec: f64 = it.next()?.trim().parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + sec)
}

/// Tekur burt sniðmerki eins og <i>, </b>, {\an8} og {\i1}.
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth_angle = false;
    let mut depth_brace = false;
    for c in s.chars() {
        match c {
            '<' => depth_angle = true,
            '>' if depth_angle => depth_angle = false,
            '{' => depth_brace = true,
            '}' if depth_brace => depth_brace = false,
            _ if depth_angle || depth_brace => {}
            _ => out.push(c),
        }
    }
    out.replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " ")
}

pub fn parse_srt(text: &str) -> Vec<Cue> {
    let text = text.replace("\r\n", "\n");
    let mut cues = vec![];
    for block in text.split("\n\n") {
        let lines: Vec<&str> = block.lines().filter(|l| !l.trim().is_empty()).collect();
        let Some(ti) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let mut parts = lines[ti].split("-->");
        let (Some(a), Some(b)) = (parts.next().and_then(srt_time), parts.next().and_then(|p| srt_time(p.split_whitespace().next().unwrap_or("")))) else { continue };
        let body: Vec<String> = lines[ti + 1..].iter().map(|l| strip_tags(l).trim().to_string()).filter(|l| !l.is_empty()).collect();
        if !body.is_empty() && b > a {
            cues.push(Cue { start: a, end: b, text: body.join("\n") });
        }
    }
    cues.sort_by(|x, y| x.start.total_cmp(&y.start));
    cues
}

/// Textinn sem á að sjást á tíma `t` (sekúndur), ef einhver.
pub fn cue_at(cues: &[Cue], t: f64) -> Option<&str> {
    // síðasta lína sem byrjar fyrir t (línurnar eru í tímaröð)
    let i = cues.partition_point(|c| c.start <= t);
    cues[..i].iter().rev().take(4).find(|c| t < c.end).map(|c| c.text.as_str())
}

/// Teiknar textann neðst á myndinni: hvítur texti með dökkum skugga, stærð eftir hæð myndar.
pub fn draw_cue(painter: &eframe::egui::Painter, img: eframe::egui::Rect, text: &str) {
    use eframe::egui::{Align2, Color32, FontId, Vec2};
    let size = (img.height() * 0.05).clamp(13.0, 46.0);
    let font = FontId::proportional(size);
    let galley = painter.layout(text.to_string(), font, Color32::WHITE, img.width() * 0.9);
    let pos = eframe::egui::pos2(img.center().x - galley.size().x / 2.0, img.bottom() - img.height() * 0.06 - galley.size().y);
    // dökkur skuggi í kring svo textinn sjáist á ljósri mynd
    let shadow = painter.layout(text.to_string(), FontId::proportional(size), Color32::from_black_alpha(230), img.width() * 0.9);
    let d = (size / 14.0).max(1.0);
    for off in [Vec2::new(-d, 0.0), Vec2::new(d, 0.0), Vec2::new(0.0, -d), Vec2::new(0.0, d), Vec2::new(d, d)] {
        painter.galley(pos + off, shadow.clone(), Color32::from_black_alpha(230));
    }
    painter.galley(pos, galley, Color32::WHITE);
    let _ = Align2::CENTER_BOTTOM;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_is_read_with_tags_removed() {
        let s = "1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Halló</i> heimur\r\n\r\n2\n00:01:02,000 --> 00:01:04,250 X1:0\n{\\an8}Önnur lína\nog þriðja\n\n";
        let c = parse_srt(s);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0], Cue { start: 1.5, end: 3.0, text: "Halló heimur".into() });
        assert_eq!(c[1].text, "Önnur lína\nog þriðja");
        assert!((c[1].end - 64.25).abs() < 1e-9);
        assert_eq!(cue_at(&c, 2.0), Some("Halló heimur"));
        assert_eq!(cue_at(&c, 10.0), None);
        assert_eq!(cue_at(&c, 63.0), Some("Önnur lína\nog þriðja"));
    }

    #[test]
    fn languages_from_codes_and_file_names() {
        assert_eq!(lang_key("ice"), "is");
        assert_eq!(lang_key("isl"), "is");
        assert_eq!(lang_from_name("The.Grinch.2018 - ICE.srt"), "is");
        assert_eq!(lang_from_name("The.Grinch.2018 - ENG.srt"), "en");
        assert_eq!(lang_from_name("Halloween.1978.1080p.BRrip.x264.YIFY.srt"), "");
    }
}
