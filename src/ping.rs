//! „Ping“: athugasemd send á ákveðna manneskju (Til: eða @nafn) lendir líka í pósthólfi
//! hennar á sameiginlega drifinu, `_ReelNotes/_pings/<nafn>.jsonl` (ein lína á hvert ping).
//! Hver tölva les sitt eigið pósthólf á nokkurra sekúndna fresti, óháð því hvaða möppu
//! er verið að skoða, og lætur vita með tilkynningu í Windows / macOS og bjöllu í forritinu.

use crate::review::{sanitize, same_user, REVIEW_DIR_NAME};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ping {
    pub id: String,
    pub from: String,
    pub to: String,
    /// Myndbandið (full slóð eins og sendandinn sá hana).
    pub video: String,
    /// Slóð myndbandsins miðað við sameiginlegu möppuna, með `/` (finnst þá líka á Mac/Windows).
    #[serde(default)]
    pub rel: Option<String>,
    pub frame: Option<i64>,
    pub text: String,
    pub created: i64,
}

impl Ping {
    pub fn video_name(&self) -> String {
        Path::new(&self.video.replace('\\', "/")).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| self.video.clone())
    }

    /// Myndbandið á þessari tölvu.
    pub fn video_path(&self, root: Option<&Path>) -> Option<PathBuf> {
        let p = PathBuf::from(&self.video);
        if p.is_file() {
            return Some(p);
        }
        if let (Some(r), Some(rel)) = (root, &self.rel) {
            let q = rel.split('/').fold(r.to_path_buf(), |a, s| a.join(s));
            if q.is_file() {
                return Some(q);
            }
        }
        crate::library::resolve_path(&self.video, root).filter(|p| p.is_file())
    }
}

pub fn inbox_dir(root: &Path) -> PathBuf {
    root.join(REVIEW_DIR_NAME).join("_pings")
}

fn inbox_file(root: &Path, user: &str) -> PathBuf {
    inbox_dir(root).join(format!("{}.jsonl", sanitize(user).to_lowercase()))
}

/// Eitt ping á hvern viðtakanda (nema mig). Sömu ping fara bæði beint á staðarnetinu og í
/// pósthólfin, með sama auðkenni, svo viðtakandinn sjái hvert þeirra bara einu sinni.
pub fn make(root: Option<&Path>, from: &str, to: &[String], video: &Path, frame: Option<i64>, text: &str) -> Vec<Ping> {
    let rel = root.and_then(|r| video.strip_prefix(r).ok()).map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/"));
    to.iter()
        .filter(|t| !same_user(t, from))
        .map(|t| Ping {
            id: crate::review::new_id(from),
            from: from.to_string(),
            to: t.clone(),
            video: video.display().to_string(),
            rel: rel.clone(),
            frame,
            text: text.chars().take(500).collect(),
            created: crate::review::now_secs(),
        })
        .collect()
}

/// Setur pingin í pósthólf viðtakendanna á sameiginlega drifinu.
pub fn write_inbox(root: &Path, pings: &[Ping]) -> Result<usize, String> {
    std::fs::create_dir_all(inbox_dir(root)).map_err(|e| e.to_string())?;
    for p in pings {
        let line = serde_json::to_string(p).map_err(|e| e.to_string())? + "\n";
        // Ein lína í einu með „append“: margir geta bætt við samtímis.
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(inbox_file(root, &p.to)).map_err(|e| e.to_string())?;
        f.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    }
    Ok(pings.len())
}

/// Setur ping í pósthólf hvers viðtakanda (nema mitt eigið).
pub fn send(root: &Path, from: &str, to: &[String], video: &Path, frame: Option<i64>, text: &str) -> Result<usize, String> {
    write_inbox(root, &make(Some(root), from, to, video, frame, text))
}

/// Ping sem bárust beint á staðarnetinu eru líka geymd á tölvunni, svo þau sjáist í bjöllunni
/// eftir að forritið er opnað aftur.
fn received_file() -> PathBuf {
    crate::settings::settings_path().with_file_name("ping-mottekin.jsonl")
}

pub fn load_received() -> Vec<Ping> {
    let Ok(s) = std::fs::read_to_string(received_file()) else { return vec![] };
    let mut v: Vec<Ping> = s.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    // bara síðustu 200
    let n = v.len();
    if n > 200 {
        v.drain(..n - 200);
    }
    v
}

/// Úthólf: ping sem hafa ekki náð til viðtakanda (hann er ekki með ReelNotes opið). Geymt á
/// tölvunni svo það lifi af að forritinu sé lokað.
fn outbox_file() -> PathBuf {
    crate::settings::settings_path().with_file_name("ping-outbox.json")
}

pub fn load_outbox() -> Vec<Ping> {
    std::fs::read_to_string(outbox_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn save_outbox(v: &[Ping]) {
    let f = outbox_file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let Ok(s) = serde_json::to_string(v) {
        let _ = std::fs::write(f, s);
    }
}

pub fn store_received(p: &Ping) {
    let f = received_file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    if let (Ok(line), Ok(mut file)) = (serde_json::to_string(p), std::fs::OpenOptions::new().create(true).append(true).open(&f)) {
        let _ = file.write_all((line + "\n").as_bytes());
    }
}

/// Pingin mín, nýjust síðast. Ólæsilegar línur (t.d. hálfskrifaðar) eru hunsaðar.
pub fn read(root: &Path, me: &str) -> Vec<Ping> {
    let Ok(s) = std::fs::read_to_string(inbox_file(root, me)) else { return vec![] };
    let mut v: Vec<Ping> = s.lines().filter_map(|l| serde_json::from_str::<Ping>(l).ok()).collect();
    v.sort_by_key(|p| p.created);
    v
}

/// Nöfn sem nefnd eru með @ í textanum (af lista þekktra notenda; nöfn mega hafa bil).
pub fn mentions(text: &str, users: &[String]) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut out: Vec<String> = vec![];
    // lengstu nöfnin fyrst, svo „@Anna María“ grípi ekki bara „Anna“
    let mut sorted: Vec<&String> = users.iter().collect();
    sorted.sort_by_key(|u| std::cmp::Reverse(u.chars().count()));
    let mut taken = vec![false; lower.len()];
    for u in sorted {
        let needle = format!("@{}", u.to_lowercase());
        let mut from = 0;
        while let Some(i) = lower[from..].find(&needle).map(|i| i + from) {
            let end = i + needle.len();
            let boundary = lower[end..].chars().next().map(|c| !c.is_alphanumeric()).unwrap_or(true);
            if boundary && !taken[i] {
                for t in taken.iter_mut().take(end).skip(i) {
                    *t = true;
                }
                if !out.iter().any(|o| same_user(o, u)) {
                    out.push(u.clone());
                }
            }
            from = end;
        }
    }
    out
}

/// Nöfn skrifuð með @ sem eru ekki á neinum lista (t.d. einhver sem hefur aldrei verið með
/// ReelNotes opið): eitt orð á eftir @, við upphaf orðs. Nöfn sem `mentions` fann þegar eru
/// ekki tekin aftur.
pub fn loose_mentions(text: &str, already: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if *c != '@' || (i > 0 && !chars[i - 1].is_whitespace() && !"([{\"'„“".contains(chars[i - 1])) {
            continue;
        }
        let word: String = chars[i + 1..].iter().take_while(|c| c.is_alphanumeric() || **c == '-' || **c == '_' || **c == '.').collect();
        let word = word.trim_end_matches(['.', '-', '_']).to_string();
        if word.chars().count() < 2 {
            continue;
        }
        let taken = already.iter().chain(out.iter()).any(|a| {
            let first = a.split_whitespace().next().unwrap_or("");
            same_user(first, &word) || same_user(a, &word)
        });
        if !taken {
            out.push(word);
        }
    }
    out
}

/// Orðið sem verið er að skrifa með @ (t.d. „@jó“ → „jó“), ef textinn endar á slíku.
pub fn typing_mention(text: &str) -> Option<&str> {
    let at = text.rfind('@')?;
    let after = &text[at + 1..];
    let before_ok = text[..at].chars().last().map(|c| c.is_whitespace()).unwrap_or(true);
    (before_ok && !after.contains('\n') && after.chars().count() <= 24).then_some(after)
}

/// Les pósthólfið mitt í bakgrunni á `secs` sekúndna fresti og sendir listann þegar hann breytist.
pub struct Poller {
    pub rx: Receiver<Vec<Ping>>,
    pub target: Arc<Mutex<(Option<PathBuf>, String)>>,
}

pub fn start_poller(ctx: eframe::egui::Context, secs: f32) -> Poller {
    let (tx, rx) = channel();
    let target: Arc<Mutex<(Option<PathBuf>, String)>> = Arc::new(Mutex::new((None, String::new())));
    let t2 = target.clone();
    std::thread::Builder::new()
        .name("reelnotes-pings".into())
        .spawn(move || {
            let mut last: Option<(Option<PathBuf>, String, u64, Option<std::time::SystemTime>)> = None;
            loop {
                let (root, me) = t2.lock().unwrap().clone();
                if let Some(r) = &root {
                    let meta = std::fs::metadata(inbox_file(r, &me)).ok();
                    let stamp = (root.clone(), me.clone(), meta.as_ref().map(|m| m.len()).unwrap_or(0), meta.and_then(|m| m.modified().ok()));
                    if last.as_ref() != Some(&stamp) {
                        last = Some(stamp);
                        if tx.send(read(r, &me)).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                }
                // bíða, en lesa strax ef skipt er um möppu eða notanda
                let want = t2.lock().unwrap().clone();
                let steps = (secs.max(1.0) / 0.25) as usize;
                for _ in 0..steps {
                    std::thread::sleep(Duration::from_millis(250));
                    if *t2.lock().unwrap() != want {
                        break;
                    }
                }
            }
        })
        .ok();
    Poller { rx, target }
}

/// Tilkynning frá stýrikerfinu (sést líka þótt ReelNotes sé falið á bak við annan glugga).
pub fn os_notify(title: &str, body: &str) {
    #[cfg(target_os = "windows")]
    win::notify(title, body);
    #[cfg(target_os = "macos")]
    {
        let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("display notification \"{}\" with title \"{}\"", esc(body), esc(title));
        let _ = std::process::Command::new("osascript").arg("-e").arg(script).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = std::process::Command::new("notify-send").arg(title).arg(body).spawn();
    }
}

#[cfg(target_os = "windows")]
mod win {
    //! Tilkynning um tákn í tilkynningasvæðinu (Shell_NotifyIcon). Windows 10/11 sýnir hana
    //! sem venjulega tilkynningu neðst til hægri og geymir hana í tilkynningamiðstöðinni.
    use std::sync::Mutex;
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_MODIFY, NOTIFYICONDATAW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{LoadIconW, IDI_APPLICATION};

    static ADDED: Mutex<bool> = Mutex::new(false);

    fn fill(dst: &mut [u16], s: &str) {
        let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
        dst[..w.len()].copy_from_slice(&w);
        dst[w.len()] = 0;
    }

    pub fn notify(title: &str, body: &str) {
        unsafe {
            let mut d: NOTIFYICONDATAW = std::mem::zeroed();
            d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            d.hWnd = std::ptr::null_mut();
            d.uID = 0x524E; // "RN"
            d.uFlags = NIF_ICON | NIF_TIP | NIF_INFO;
            d.hIcon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION);
            fill(&mut d.szTip, "ReelNotes");
            fill(&mut d.szInfoTitle, title);
            fill(&mut d.szInfo, body);
            d.dwInfoFlags = NIIF_INFO;
            let mut added = ADDED.lock().unwrap();
            if !*added {
                *added = Shell_NotifyIconW(NIM_ADD, &d) != 0;
            } else if Shell_NotifyIconW(NIM_MODIFY, &d) == 0 {
                *added = Shell_NotifyIconW(NIM_ADD, &d) != 0;
            }
        }
    }

    /// Fjarlægir táknið þegar forritinu er lokað.
    pub fn remove() {
        use windows_sys::Win32::UI::Shell::NIM_DELETE;
        let mut added = ADDED.lock().unwrap();
        if *added {
            unsafe {
                let mut d: NOTIFYICONDATAW = std::mem::zeroed();
                d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                d.uID = 0x524E;
                Shell_NotifyIconW(NIM_DELETE, &d);
            }
            *added = false;
        }
    }
}

/// Tekur tilkynningatáknið burt (kallað þegar forritinu er lokað).
pub fn os_cleanup() {
    #[cfg(target_os = "windows")]
    win::remove();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_mentions_with_spaces_and_case() {
        let users = vec!["Anna".to_string(), "Anna María".to_string(), "Jón".to_string(), "jonas".to_string()];
        let m = mentions("@anna maría getur þú lagað litinn? cc @Jón, @jonasx", &users);
        assert_eq!(m, vec!["Anna María".to_string(), "Jón".to_string()]);
        assert!(mentions("netfang anna@firma.is", &users).is_empty());
        assert_eq!(typing_mention("Laga þetta @jó"), Some("jó"));
        // nöfn sem eru ekki á listanum
        let found = mentions("@Anna María og @Gunnar, sjáið þetta. Póstur: x@y.is", &users);
        assert_eq!(found, vec!["Anna María".to_string()]);
        assert_eq!(loose_mentions("@Anna María og @Gunnar, sjáið þetta. Póstur: x@y.is", &found), vec!["Gunnar".to_string()]);
        assert!(loose_mentions("@ og @a", &[]).is_empty());
        assert_eq!(typing_mention("netfang anna@fi"), None);
    }

    #[test]
    fn inbox_round_trip() {
        let root = std::env::temp_dir().join(format!("rn-ping-test-{}", std::process::id()));
        let video = root.join("Verk").join("klippa.mp4");
        let n = send(&root, "Anna", &["Jón".into(), "Anna".into()], &video, Some(42), "Of dökkt").unwrap();
        assert_eq!(n, 1);
        let got = read(&root, "jón");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].from, "Anna");
        assert_eq!(got[0].frame, Some(42));
        assert_eq!(got[0].rel.as_deref(), Some("Verk/klippa.mp4"));
        assert!(read(&root, "Anna").is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }
}
