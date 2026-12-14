//! Safnið: öll myndbönd í sameiginlegu möppunni (og undirmöppum), með stöðu hvers og eins.

use crate::review::{summarize_video, video_key, ReviewState, Summary, REVIEW_DIR_NAME};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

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
    /// Hvenær skránni var síðast breytt (dálkurinn „Breytt“ í Nánar-sýn).
    pub modified: Option<SystemTime>,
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
        } else if crate::media::is_reviewable(&p) {
            let summary = summarize_video(&p, key_root, me);
            let folder = p
                .parent()
                .and_then(|d| d.strip_prefix(root).ok())
                .map(|d| d.display().to_string().replace('\\', "/"))
                .unwrap_or_default();
            let key = key_for(&p, key_root);
            let meta = e.metadata().ok();
            let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified = meta.and_then(|m| m.modified().ok());
            out.push(LibItem { path: p, name, folder, key, summary, size, modified });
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

/// Skrá sem er hvorki myndband né mynd (sést þegar „Allar skrár“ er valið).
#[derive(Clone)]
pub struct OtherFile {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Innihald einnar möppu: undirmöppur, myndbönd og myndir, og aðrar skrár (ekki undirmöppur þeirra).
pub struct Listing {
    pub dir: PathBuf,
    pub folders: Vec<FolderEntry>,
    pub videos: Vec<LibItem>,
    /// Allar aðrar skrár í möppunni.
    pub others: Vec<OtherFile>,
    /// Hvenær hverri undirmöppu var breytt.
    pub folder_times: HashMap<PathBuf, SystemTime>,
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
        return Listing { dir, folders: crate::drives::list(), videos: Vec::new(), others: Vec::new(), folder_times: HashMap::new(), error: None };
    }
    let mut folders = Vec::new();
    let mut videos = Vec::new();
    let mut others = Vec::new();
    let mut folder_times = HashMap::new();
    let rd = match std::fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(e) => {
            return Listing { dir, folders, videos, others, folder_times, error: Some(e.to_string()) };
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
        let meta = e.metadata().ok();
        let modified = meta.as_ref().and_then(|m| m.modified().ok());
        if is_dir {
            if let Some(t) = modified {
                folder_times.insert(p.clone(), t);
            }
            folders.push(FolderEntry { path: p, name });
        } else if crate::media::is_reviewable(&p) {
            let summary = summarize_video(&p, root_ref, &me);
            let key = key_for(&p, root_ref);
            let size = meta.map(|m| m.len()).unwrap_or(0);
            videos.push(LibItem { path: p, name, folder: String::new(), key, summary, size, modified });
        } else if !is_system_file(&name) {
            let size = meta.map(|m| m.len()).unwrap_or(0);
            others.push(OtherFile { path: p, name, size, modified });
        }
    }
    folders.sort_by_key(|f| natural_key(&f.name));
    videos.sort_by_key(|v| natural_key(&v.name));
    others.sort_by_key(|v| natural_key(&v.name));
    Listing { dir, folders, videos, others, folder_times, error: None }
}

/// Kerfisskrár sem Explorer og Finder fela líka.
fn is_system_file(name: &str) -> bool {
    let l = name.to_lowercase();
    l == "desktop.ini" || l == "thumbs.db" || l == ".ds_store"
}

/// Tegund skrár eins og í Explorer („MKV-skrá“ / „MKV File“, „Skráarmappa“ / „File folder“).
pub fn type_label(path: &Path, is_dir: bool) -> String {
    if is_dir {
        return crate::i18n::t("Skráarmappa", "File folder").to_string();
    }
    match path.extension().map(|e| e.to_string_lossy().to_uppercase()) {
        Some(e) if !e.is_empty() => crate::tf!("{e}-skrá", "{e} File"),
        _ => crate::i18n::t("Skrá", "File").to_string(),
    }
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
    fn moves_never_leave_a_copy() {
        let dir = std::env::temp_dir().join(format!("rn-move-test-{}", std::process::id()));
        let into = dir.join("compressed");
        std::fs::create_dir_all(&into).unwrap();
        let src = dir.join("teaser_cut1_thjappa.mp4");
        std::fs::write(&src, b"video").unwrap();
        let notes = crate::review::review_file_for(&src);
        std::fs::create_dir_all(notes.parent().unwrap()).unwrap();
        std::fs::write(&notes, b"{}").unwrap();
        let dst = into.join("teaser_cut1_thjappa.mp4");
        move_video_file(&src, &dst).unwrap();
        assert!(dst.is_file() && !src.exists(), "the video must be moved, not copied");
        assert!(crate::review::review_file_for(&dst).is_file() && !notes.exists(), "notes go with it");

        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            // Í notkun í smástund (eins og spilarinn að loka): fært þegar hún losnar.
            let back = dir.join("teaser_cut1_thjappa.mp4");
            let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&dst).unwrap();
            let t = std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(600));
                drop(lock);
            });
            move_file(&dst, &back).unwrap();
            t.join().unwrap();
            assert!(back.is_file() && !dst.exists());
            // Í notkun allan tímann: ekkert fært og ekkert afrit skilið eftir.
            let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&back).unwrap();
            assert!(move_file(&back, &dst).is_err());
            assert!(back.is_file() && !dst.exists(), "no copy may be left behind");
            drop(lock);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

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

/// Er villan „ekki sama drif“ (þá þarf að afrita í stað þess að endurnefna)?
fn crosses_devices(e: &std::io::Error) -> bool {
    // Windows: ERROR_NOT_SAME_DEVICE (17); Mac/Linux: EXDEV (18)
    matches!(e.raw_os_error(), Some(17) if cfg!(windows)) || matches!(e.raw_os_error(), Some(18) if !cfg!(windows))
}

/// Færir skrá: endurnefnt á sama drifi (reynt aftur í allt að 4 sekúndur ef hún er í notkun),
/// afritað og frumritinu eytt á milli drifa. Skráin er aldrei skilin eftir á tveimur stöðum.
pub fn move_file(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.exists() {
        return Err(crate::i18n::t("skrá með sama nafni er þegar þar", "a file with the same name is already there").into());
    }
    let mut last = None;
    for _ in 0..20 {
        match std::fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(e) if crosses_devices(&e) => {
                std::fs::copy(src, dst).map_err(|e| e.to_string())?;
                let same = std::fs::metadata(src).map(|m| m.len()).ok() == std::fs::metadata(dst).map(|m| m.len()).ok();
                if same && std::fs::remove_file(src).is_ok() {
                    return Ok(());
                }
                // frumritið stendur: afritið tekið burt aftur
                let _ = std::fs::remove_file(dst);
                return Err(crate::i18n::t("frumritið er í notkun og var ekki fært", "the original is in use and was not moved").into());
            }
            Err(e) => {
                // t.d. „skráin er í notkun“: bíða aðeins og reyna aftur
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        }
    }
    Err(match last {
        Some(e) if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) => {
            crate::i18n::t("skráin er opin í öðru forriti – lokaðu henni og reyndu aftur", "the file is open in another program – close it and try again").into()
        }
        Some(e) => e.to_string(),
        None => "?".into(),
    })
}

/// Færir myndband og athugasemdir þess (`_ReelNotes/<nafn>.json`) í aðra möppu.
pub fn move_video_file(src: &Path, dst: &Path) -> Result<(), String> {
    move_file(src, dst)?;
    let notes_src = crate::review::review_file_for(src);
    if notes_src.is_file() {
        let notes_dst = crate::review::review_file_for(dst);
        if let Some(d) = notes_dst.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if !notes_dst.exists() {
            let _ = move_file(&notes_src, &notes_dst);
        }
    }
    Ok(())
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
