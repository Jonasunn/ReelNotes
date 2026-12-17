//! Spilarinn man hvar notandinn hætti að horfa á hvert myndband (líka eftir að ReelNotes
//! lokast og eftir uppfærslur). Geymt í resume.json við hlið stillinganna
//! (Windows: %APPDATA%\Rynir\resume.json), eitt skjal fyrir hvern notanda.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Styttra en þetta frá byrjun: byrjað frá upphafi næst (sekúndur).
pub const MIN_SECONDS: f64 = 5.0;
/// Nær endanum en þetta (sekúndur, eða 5 % af lengdinni ef það er meira): myndbandið telst
/// búið og byrjar frá upphafi næst.
pub const END_SECONDS: f64 = 10.0;
pub const END_FRACTION: f64 = 0.05;
/// Í mesta lagi svona mörg myndbönd munuð (þau elstu gleymast).
pub const MAX_ENTRIES: usize = 1000;
/// Staðan er vistuð á meðan spilað er, á þessu bili (sekúndur).
pub const SAVE_EVERY: f64 = 5.0;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    /// Hvar var hætt (sekúndur frá byrjun).
    secs: f64,
    /// Hvenær (sekúndur frá 1970), svo þau elstu gleymist fyrst.
    at: i64,
}

static STORE: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);
static OFF: AtomicBool = AtomicBool::new(false);

/// --screenshot: ekkert vistað (prófanir breyta ekki minni notandans).
pub fn disable() {
    OFF.store(true, Ordering::Relaxed);
}

fn file() -> PathBuf {
    crate::settings::settings_path().with_file_name("resume.json")
}

fn key(p: &Path) -> String {
    let s = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).display().to_string();
    if cfg!(windows) {
        s.replace('/', "\\").to_lowercase()
    } else {
        s
    }
}

fn with_store<R>(f: impl FnOnce(&mut HashMap<String, Entry>) -> R) -> R {
    let mut g = STORE.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(|| {
        std::fs::read_to_string(file())
            .ok()
            .and_then(|t| serde_json::from_str::<HashMap<String, Entry>>(&t).ok())
            .unwrap_or_default()
    });
    f(map)
}

/// Hvar var hætt síðast í þessu myndbandi (sekúndur), ef það er munað.
pub fn get(p: &Path) -> Option<f64> {
    with_store(|m| m.get(&key(p)).map(|e| e.secs)).filter(|s| *s >= MIN_SECONDS)
}

/// Er þetta svo nálægt endanum að myndbandið telst búið?
pub fn finished(secs: f64, duration: f64) -> bool {
    duration > 0.0 && secs >= duration - END_SECONDS.max(duration * END_FRACTION)
}

/// Man hvar var hætt. Nálægt byrjun eða enda: gleymt (byrjar frá upphafi næst).
pub fn set(p: &Path, secs: f64, duration: f64) {
    if OFF.load(Ordering::Relaxed) {
        return;
    }
    let k = key(p);
    let json = with_store(|m| {
        let forget = secs < MIN_SECONDS || finished(secs, duration);
        let before = m.get(&k).map(|e| e.secs);
        if forget {
            m.remove(&k)?;
        } else {
            if before.map_or(false, |b| (b - secs).abs() < 0.5) {
                return None;
            }
            m.insert(k.clone(), Entry { secs, at: chrono::Utc::now().timestamp() });
            if m.len() > MAX_ENTRIES {
                let mut by_age: Vec<(String, i64)> = m.iter().map(|(k, e)| (k.clone(), e.at)).collect();
                by_age.sort_by_key(|(_, at)| *at);
                for (old, _) in by_age.into_iter().take(m.len() - MAX_ENTRIES) {
                    m.remove(&old);
                }
            }
        }
        serde_json::to_string(m).ok()
    });
    if let Some(json) = json {
        let f = file();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        // í bráðabirgðaskrá fyrst, svo skráin skemmist aldrei þótt lokað sé í miðri vistun
        let tmp = f.with_file_name("resume.json.tmp");
        if std::fs::write(&tmp, json).is_ok() && std::fs::rename(&tmp, &f).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_is_kept_on_disk_and_forgotten_when_finished() {
        let dir = std::env::temp_dir().join(format!("reelnotes-resume-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("APPDATA", &dir);
        std::env::set_var("HOME", &dir);
        let video = dir.join("klippa.mp4");
        set(&video, 42.0, 120.0);
        // eins og ReelNotes hafi verið lokað og opnað aftur: lesið úr skránni
        *STORE.lock().unwrap() = None;
        assert_eq!(get(&video), Some(42.0));
        // horft til enda: byrjar frá upphafi næst
        set(&video, 117.0, 120.0);
        *STORE.lock().unwrap() = None;
        assert_eq!(get(&video), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn near_the_end_counts_as_finished() {
        assert!(finished(115.0, 120.0));
        assert!(!finished(60.0, 120.0));
        // langt myndband: 5 % af lengdinni
        assert!(finished(3500.0, 3600.0));
        assert!(!finished(3000.0, 3600.0));
    }
}
