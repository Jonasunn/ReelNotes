//! Safnið: öll myndbönd í sameiginlegu möppunni (og undirmöppum), með stöðu hvers og eins.

use crate::media::is_video;
use crate::review::{summarize_video, video_key, ReviewState, Summary, REVIEW_DIR_NAME};
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct LibItem {
    pub path: PathBuf,
    pub name: String,
    pub folder: String,
    /// Lykill fyrir „síðast skoðað“ (sami á Mac og Windows).
    pub key: String,
    pub summary: Summary,
    /// Stærð skrárinnar í bætum.
    pub size: u64,
}

impl LibItem {
    pub fn open_notes(&self) -> usize {
        match self.summary.state {
            ReviewState::Open(n) => n,
            _ => 0,
        }
    }
}

pub struct Scan {
    /// Mappan sem var leitað í.
    pub root: PathBuf,
    pub items: Vec<LibItem>,
    /// Allir sem hafa skrifað athugasemdir einhvers staðar (fyrir „Til:“-listann).
    pub users: Vec<String>,
}

const MAX_DEPTH: usize = 8;
const MAX_ITEMS: usize = 5000;

pub fn key_for(path: &Path, root: Option<&Path>) -> String {
    video_key(path, root)
}

fn walk(root: &Path, key_root: Option<&Path>, dir: &Path, depth: usize, me: &str, out: &mut Vec<LibItem>) {
    if depth > MAX_DEPTH || out.len() > MAX_ITEMS {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if hidden_name(&name) {
            continue;
        }
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            walk(root, key_root, &p, depth + 1, me, out);
        } else if is_video(&p) {
            let summary = summarize_video(&p, key_root, me);
            let folder = p
                .parent()
                .and_then(|d| d.strip_prefix(root).ok())
                .map(|d| d.display().to_string().replace('\\', "/"))
                .unwrap_or_default();
            let key = key_for(&p, key_root);
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            out.push(LibItem { path: p, name, folder, key, summary, size });
        }
    }
}

/// Leitar í `root` og öllum undirmöppum hennar. `key_root` er sameiginlega
/// heimamappan, svo „Nýtt“-merkin haldist þótt flakkað sé á milli mappa.
pub fn scan_library(root: PathBuf, key_root: Option<PathBuf>, me: String) -> Scan {
    let mut items = Vec::new();
    // Ekki leitað í öllum drifum tölvunnar í einu.
    if crate::drives::is_computer(&root) {
        return Scan { root, items, users: Vec::new() };
    }
    walk(&root, key_root.as_deref(), &root, 0, &me, &mut items);
    items.sort_by(|a, b| {
        a.folder
            .to_lowercase()
            .cmp(&b.folder.to_lowercase())
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let mut users: Vec<String> = items.iter().flat_map(|i| i.summary.users.iter().cloned()).collect();
    users.sort_by_key(|u| u.to_lowercase());
    users.dedup_by(|a, b| crate::review::same_user(a, b));
    Scan { root, items, users }
}

// ------------------------------------------------------- möppuskoðun (Explorer/Finder)

/// Undirmappa í núverandi möppu.
#[derive(Clone)]
pub struct FolderEntry {
    pub path: PathBuf,
    pub name: String,
}

/// Innihald einnar möppu: undirmöppur og myndbönd (ekki undirmöppur þeirra).
pub struct Listing {
    pub dir: PathBuf,
    pub folders: Vec<FolderEntry>,
    pub videos: Vec<LibItem>,
    pub error: Option<String>,
}

fn hidden_name(name: &str) -> bool {
    name.starts_with('.')
        || name == REVIEW_DIR_NAME
        || name == crate::review::OLD_REVIEW_DIR_NAME
        || name.starts_with('$')
        || name.starts_with("~$")
}

pub fn list_dir(dir: PathBuf, root: Option<PathBuf>, me: String) -> Listing {
    // „Þessi tölva“: drifin eru „möppurnar“.
    if crate::drives::is_computer(&dir) {
        return Listing { dir, folders: crate::drives::list(), videos: Vec::new(), error: None };
    }
    let mut folders = Vec::new();
    let mut videos = Vec::new();
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) => {
            return Listing { dir, folders, videos, error: Some(e.to_string()) };
        }
    };
    let root_ref = root.as_deref();
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if hidden_name(&name) {
            continue;
        }
        // Flýtileiðir á netdrifum geta vísað á möppur; fylgjum þeim.
        let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false) || (e.file_type().map(|t| t.is_symlink()).unwrap_or(false) && p.is_dir());
        if is_dir {
            folders.push(FolderEntry { path: p, name });
        } else if is_video(&p) {
            let summary = summarize_video(&p, root_ref, &me);
            let key = key_for(&p, root_ref);
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            videos.push(LibItem { path: p, name, folder: String::new(), key, summary, size });
        }
    }
    folders.sort_by_key(|f| natural_key(&f.name));
    videos.sort_by_key(|v| natural_key(&v.name));
    Listing { dir, folders, videos, error: None }
}

/// Röðun eins og í Explorer: „klippa 2“ á undan „klippa 10“.
pub fn natural_key(s: &str) -> Vec<(u8, u64, String)> {
    let mut out = Vec::new();
    let mut num = String::new();
    let mut text = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_digit() {
            if !text.is_empty() {
                out.push((1, 0, std::mem::take(&mut text)));
            }
            num.push(c);
        } else {
            if !num.is_empty() {
                out.push((0, num.parse().unwrap_or(u64::MAX), std::mem::take(&mut num)));
            }
            text.push(c);
        }
    }
    if !num.is_empty() {
        out.push((0, num.parse().unwrap_or(u64::MAX), num));
    }
    if !text.is_empty() {
        out.push((1, 0, text));
    }
    out
}

/// Hreinsar slóð sem var límd inn: gæsalappir (Explorer „Afrita sem slóð“),
/// `file://`-slóðir, `%20` og bil eða línuskil í endann.
pub fn clean_pasted(input: &str) -> String {
    let mut s = input.trim().trim_matches(|c| c == '"' || c == '\'' || c == '\u{201C}' || c == '\u{201D}').trim().to_string();
    // Ef margar línur voru límdar notum við þá fyrstu.
    if let Some(first) = s.lines().map(str::trim).find(|l| !l.is_empty()) {
        s = first.trim_matches('"').to_string();
    }
    let lower = s.to_lowercase();
    if lower.starts_with("file://") {
        let rest = &s[7..];
        let decoded = percent_decode(rest);
        // file:///C:/x → C:/x ; file://server/share → \\server\share
        s = if decoded.len() > 3 && decoded.starts_with('/') && decoded.as_bytes()[2] == b':' {
            decoded[1..].to_string()
        } else if cfg!(windows) && !decoded.starts_with('/') {
            format!("//{decoded}")
        } else {
            decoded
        };
    } else if lower.starts_with("smb://") {
        // smb://server/share/a/b → á Windows \\server\share\a\b, á Mac /Volumes/share/a/b
        let rest = percent_decode(&s[6..]);
        s = if cfg!(windows) {
            format!("//{rest}")
        } else {
            let mut parts = rest.splitn(2, '/');
            let _server = parts.next();
            format!("/Volumes/{}", parts.next().unwrap_or(""))
        };
    }
    if cfg!(windows) {
        s = s.replace('/', "\\");
    }
    // Fjarlægja skástrik í endann (en ekki af „C:\“ eða „/“).
    while (s.ends_with('\\') || s.ends_with('/')) && s.len() > 3 {
        s.pop();
    }
    s
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = |c: u8| (c as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parts_of(p: &str) -> Vec<String> {
    p.split(['\\', '/']).filter(|x| !x.is_empty() && *x != ".").map(|x| x.to_string()).collect()
}

/// Finnur möppuna eða skrána sem slóðin vísar á. Ef hún er ekki til eins og hún er
/// (t.d. Windows-slóð „Y:\Verk\…“ límd inn á Mac, eða Mac-slóð „/Volumes/Gogn/Verk/…“
/// á Windows) er reynt að finna sama hlutann undir sameiginlegu möppunni.
pub fn resolve_path(input: &str, home: Option<&Path>) -> Option<PathBuf> {
    let cleaned = clean_pasted(input);
    if cleaned.is_empty() {
        return None;
    }
    let direct = PathBuf::from(&cleaned);
    if direct.exists() {
        return Some(direct);
    }
    let home = home?;
    let pasted = parts_of(&cleaned);
    let home_str = home.to_string_lossy().to_string();
    let home_parts = parts_of(&home_str);
    // Slóð sem byrjar á heimamöppu-nafni: „Verk/a/b“ → <heima>/a/b, o.s.frv.
    for (j, hp) in home_parts.iter().enumerate().rev() {
        for (i, pp) in pasted.iter().enumerate() {
            if pp.eq_ignore_ascii_case(hp) {
                // Grunnur = heimamappan upp að og með hluta j.
                let mut base = home.to_path_buf();
                for _ in (j + 1)..home_parts.len() {
                    base.pop();
                }
                let mut cand = base;
                for rest in &pasted[i + 1..] {
                    cand.push(rest);
                }
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
    }
    // Afstæð slóð innan heimamöppunnar.
    let rel = pasted.iter().fold(home.to_path_buf(), |mut acc, x| {
        acc.push(x);
        acc
    });
    if rel.exists() {
        return Some(rel);
    }
    None
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn cleans_pasted_paths() {
        let s = clean_pasted("  \"Y:\\Verk\\Klippur\\\"  ");
        assert!(s.ends_with("Klippur"), "{s}");
        let f = clean_pasted("file:///C:/Gogn/Mitt%20verk/a.mp4");
        assert!(f.replace('\\', "/").ends_with("C:/Gogn/Mitt verk/a.mp4"), "{f}");
    }

    #[test]
    fn natural_order() {
        let mut v = vec!["klippa 10", "klippa 2", "Klippa 1"];
        v.sort_by_key(|s| natural_key(s));
        assert_eq!(v, vec!["Klippa 1", "klippa 2", "klippa 10"]);
    }

    #[test]
    fn maps_foreign_path_into_home() {
        let root = std::env::temp_dir().join("reelnotes-path-test").join("Vinna");
        let deep = root.join("Verkefni").join("Export");
        std::fs::create_dir_all(&deep).unwrap();
        let got = resolve_path("/Volumes/Gogn/Vinna/Verkefni/Export", Some(&root)).unwrap();
        assert_eq!(got, deep);
        // Drif sem er ekki til á þessari tölvu (Y: getur verið raunverulegt netdrif).
        let got = resolve_path("Q:\\Vinna\\Verkefni", Some(&root)).unwrap();
        assert_eq!(got, root.join("Verkefni"));
    }
}

/// Undirmöppur einnar möppu (fyrir möpputréð), í sömu röð og í Explorer.
pub fn list_subfolders(dir: &Path) -> Vec<FolderEntry> {
    if crate::drives::is_computer(dir) {
        return crate::drives::list();
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<FolderEntry> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            if hidden_name(&name) {
                return None;
            }
            let p = e.path();
            let ft = e.file_type().ok()?;
            (ft.is_dir() || (ft.is_symlink() && p.is_dir())).then_some(FolderEntry { path: p, name })
        })
        .collect();
    out.sort_by_key(|f| natural_key(&f.name));
    out
}
