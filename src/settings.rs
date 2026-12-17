//! Stillingar hvers notanda, geymdar í %APPDATA%\Rynir\settings.json.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayMode {
    Loop,
    PingPong,
    Once,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeDisplay {
    Timecode,
    Frames,
    Seconds,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextSize {
    Small,
    Medium,
    Large,
}

impl TextSize {
    /// Leturstærð í pixlum miðað við 1080 punkta háa mynd (áætlað).
    pub fn px(self) -> f32 {
        match self {
            TextSize::Small => 32.0,
            TextSize::Medium => 48.0,
            TextSize::Large => 72.0,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            TextSize::Small => crate::i18n::t("Lítill", "Small"),
            TextSize::Medium => crate::i18n::t("Miðlungs", "Medium"),
            TextSize::Large => crate::i18n::t("Stór", "Large"),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub user_name: String,
    pub shared_folder: String,
    pub ffmpeg_dir: String,
    pub play_mode: PlayMode,
    pub time_display: TimeDisplay,
    pub volume: f32,
    pub muted: bool,
    pub colour: [u8; 4],
    pub line_width: f32,
    pub text_size: TextSize,
    pub show_library: bool,
    pub show_notes: bool,
    pub refresh_seconds: f32,
    pub first_run_done: bool,
    /// Hvenær ég skoðaði hvert myndband síðast (lykill → sekúndur), fyrir „Nýtt“-merkið.
    pub last_seen: std::collections::HashMap<String, i64>,
    /// Leturstærð athugasemda; sleði 8–32, sjálfgefið 13.
    pub note_font_size: f32,
    /// Hámarkshæð athugasemdar; sleði 150–250, sjálfgefið 169.
    pub note_cell_height: f32,
    /// Tungumál viðmótsins (íslenska eða enska).
    pub language: crate::i18n::Lang,
    /// Mappan sem var síðast opin í safninu (eins og í Explorer/Finder).
    pub last_folder: String,
    /// Möppur sem notandinn hefur fest í safninu („Flýtileiðir“).
    pub pinned_folders: Vec<String>,
    /// Sýna möpputré í safninu.
    pub show_tree: bool,
    /// Hæð möpputrésins í punktum.
    pub tree_height: f32,
    /// „Þjappa strax“: yfirskrifa skrána í stað þess að búa til nýja (_thjappad).
    pub compress_overwrite: bool,
    /// Forstillingin sem „Þjappa strax“ notar (sjálfgefið Púls).
    pub compress_preset: String,
    /// Ping sem eru eldri en þetta (sekúndur) teljast lesin.
    pub pings_read: i64,
    /// Leita að nýrri útgáfu á GitHub þegar ReelNotes ræsist (sjálfgefið af: ekkert er sent
    /// á netið nema notandinn biðji um það).
    pub auto_update_check: bool,
    /// Tilkynningar sem notandinn eyddi úr bjöllunni (auðkenni pinga).
    pub pings_dismissed: Vec<String>,
    /// Fólk sem hefur sést á netinu eða skipst á pingum við mig: hægt að pinga það síðar,
    /// líka þegar það er ekki með ReelNotes opið.
    pub known_people: Vec<String>,
    /// Safnið sýnir allar skrár (ekki bara myndbönd og myndir).
    pub lib_all_files: bool,
    /// Safnið sem tafla eins og „Details“ í Explorer (Nafn, Breytt, Tegund, Stærð).
    pub lib_details: bool,
    /// Röðun í töflunni: 0 nafn, 1 breytt, 2 tegund, 3 stærð.
    pub lib_sort: u8,
    pub lib_sort_desc: bool,
    /// Nota skjákortið (GPU) til að flytja út og þjappa.
    pub gpu: bool,
}

pub const NOTE_FONT_MIN: f32 = 8.0;
pub const NOTE_FONT_MAX: f32 = 32.0;
pub const NOTE_HEIGHT_MIN: f32 = 150.0;
pub const NOTE_HEIGHT_MAX: f32 = 250.0;

impl Default for Settings {
    fn default() -> Self {
        Settings {
            user_name: std::env::var("USERNAME")
                .or_else(|_| std::env::var("USER"))
                .unwrap_or_else(|_| "Einhver".into()),
            shared_folder: String::new(),
            ffmpeg_dir: String::new(),
            // Sjálfgefið: lykkja.
            play_mode: PlayMode::Loop,
            time_display: TimeDisplay::Timecode,
            volume: 1.0,
            muted: false,
            // Sjálfgefinn teiknilitur.
            colour: [255, 122, 115, 255],
            // Valkostir 2/4/8/16/32 í valmynd.
            line_width: 8.0,
            text_size: TextSize::Medium,
            show_library: true,
            show_notes: true,
            refresh_seconds: 3.0,
            first_run_done: false,
            last_seen: Default::default(),
            note_font_size: crate::app::NOTE_FONT_SIZE,
            note_cell_height: crate::app::NOTE_CELL_HEIGHT,
            language: crate::i18n::Lang::Is,
            last_folder: String::new(),
            pinned_folders: Vec::new(),
            show_tree: true,
            tree_height: 200.0,
            compress_overwrite: false,
            compress_preset: crate::compress::PULS.to_string(),
            pings_read: 0,
            auto_update_check: false,
            pings_dismissed: Vec::new(),
            known_people: Vec::new(),
            lib_all_files: false,
            lib_details: false,
            lib_sort: 0,
            lib_sort_desc: false,
            gpu: false,
        }
    }
}

/// `--profile <mappa>`: stillingar, viðbætur o.fl. í þessari möppu í stað þeirra venjulegu
/// (t.d. myndir fyrir vefsíðu með tilbúnum stillingum, án stillinga notandans).
static PROFILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn set_profile(dir: PathBuf) {
    let _ = PROFILE.set(dir);
}

/// Windows: %APPDATA%\Rynir. Mac: ~/Library/Application Support/Rynir. Linux: ~/.config/Rynir.
pub fn settings_path() -> PathBuf {
    if let Some(dir) = PROFILE.get() {
        return dir.join("settings.json");
    }
    let home = || std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(home)
    } else if cfg!(target_os = "macos") {
        home().join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".config"))
    };
    base.join("Rynir").join("settings.json")
}

/// Síðasta góða afrit stillinganna (við hlið settings.json).
fn backup_path() -> PathBuf {
    settings_path().with_file_name("settings.backup.json")
}

/// Les stillingar úr texta. Ef ein stilling er á sniði sem þessi útgáfa skilur ekki (t.d. eftir
/// uppfærslu eða niðurfærslu) er aðeins sú stilling sett á sjálfgefið gildi, hinar haldast
/// (flýtileiðir, nafn, sameiginleg mappa o.s.frv.).
fn parse_lenient(text: &str) -> Option<Settings> {
    let text = text.trim_start_matches('\u{feff}');
    if let Ok(s) = serde_json::from_str::<Settings>(text) {
        return Some(s);
    }
    let serde_json::Value::Object(saved) = serde_json::from_str::<serde_json::Value>(text).ok()? else {
        return None;
    };
    let mut merged = serde_json::to_value(Settings::default()).ok()?;
    for (key, value) in saved {
        let mut trial = merged.clone();
        if let Some(obj) = trial.as_object_mut() {
            obj.insert(key, value);
        }
        if serde_json::from_value::<Settings>(trial.clone()).is_ok() {
            merged = trial;
        }
    }
    serde_json::from_value::<Settings>(merged).ok()
}

impl Settings {
    pub fn load() -> Settings {
        let main = settings_path();
        let from_main = std::fs::read_to_string(&main).ok().map(|t| (parse_lenient(&t), t));
        let loaded = match from_main {
            Some((Some(s), _)) => Some(s),
            Some((None, text)) => {
                // Skráin var ólæsileg: geyma hana óbreytta svo ekkert glatist, nota svo afritið.
                if !text.trim().is_empty() {
                    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
                    let _ = std::fs::write(main.with_file_name(format!("settings-olaesilegt-{stamp}.json")), &text);
                }
                std::fs::read_to_string(backup_path()).ok().and_then(|t| parse_lenient(&t))
            }
            None => std::fs::read_to_string(backup_path()).ok().and_then(|t| parse_lenient(&t)),
        };
        loaded
            .map(|mut s| {
                // Eldri útgáfa: sá sem hafði valið möppu hefur þegar gefið upp nafn.
                if !s.shared_folder.trim().is_empty() {
                    s.first_run_done = true;
                }
                s
            })
            .unwrap_or_default()
            .with_installed_folder()
    }

    /// Uppsetningarforritið getur skrifað sameiginlegu möppuna í
    /// `sameiginleg-mappa.txt` við hlið forritsins. Hún er notuð þar til
    /// notandinn velur sjálfur aðra möppu.
    fn with_installed_folder(mut self) -> Settings {
        if self.shared_folder.trim().is_empty() {
            let file = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("sameiginleg-mappa.txt")));
            if let Some(text) = file.and_then(|f| std::fs::read_to_string(f).ok()) {
                let folder = text.trim_start_matches('\u{feff}').trim().to_string();
                if !folder.is_empty() {
                    self.shared_folder = folder;
                }
            }
        }
        self
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
    /// Vistar örugglega: fyrst í bráðabirgðaskrá sem kemur svo í stað settings.json í einu skrefi,
    /// svo að lokun í miðri vistun (t.d. þegar uppfærsla lokar ReelNotes) skemmir aldrei
    /// stillingarnar. Fyrri útgáfan er geymd sem afrit (settings.backup.json).
    pub fn save_json(json: &str) {
        if json.trim().is_empty() || serde_json::from_str::<Settings>(json).is_err() {
            return;
        }
        let p = settings_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = p.with_file_name("settings.json.tmp");
        if std::fs::write(&tmp, json).is_err() {
            let _ = std::fs::write(&p, json);
            return;
        }
        // geyma síðustu góðu útgáfuna sem afrit áður en henni er skipt út
        if let Ok(old) = std::fs::read_to_string(&p) {
            if serde_json::from_str::<Settings>(old.trim_start_matches('\u{feff}')).is_ok() {
                let _ = std::fs::write(backup_path(), old);
            }
        }
        if std::fs::rename(&tmp, &p).is_err() {
            let _ = std::fs::write(&p, json);
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favourites_survive_unknown_or_changed_settings() {
        // ný stilling sem þessi útgáfa þekkir ekki + stilling á röngu sniði
        let text = r#"{"pinned_folders":["S:/verk"],"user_name":"Anna","volume":"hátt","something_new":42}"#;
        let s = parse_lenient(text).expect("parsed");
        assert_eq!(s.pinned_folders, vec!["S:/verk".to_string()]);
        assert_eq!(s.user_name, "Anna");
        assert_eq!(s.volume, Settings::default().volume);
    }
}
