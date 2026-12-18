//! „Leita að uppfærslum“: ber útgáfuna saman við nýjustu útgáfu á GitHub
//! (github.com/Jonasunn/ReelNotes/releases) og setur hana upp ef hún er nýrri.
//!
//! * Windows, uppsett (unins000.exe við hlið forritsins): ReelNotes-Setup.exe er sótt og keyrt
//!   hljóðlaust þegar ReelNotes lokast; nýja útgáfan opnast svo sjálf.
//! * Windows, ferðaútgáfa (zip): nýju skránum er skipt inn (forritið í gangi er endurnefnt fyrst,
//!   sem Windows leyfir) og nýja útgáfan opnuð.
//! * Mac: ReelNotes.dmg er sótt, nýja ReelNotes.app afrituð yfir þá gömlu og hún opnuð.
//! Allt er sótt með `curl` (fylgir Windows 10+ og macOS); engu er sent annað.

use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, Sender};

pub const REPO: &str = "Jonasunn/ReelNotes";

/// Útgáfan sem er í gangi: úr GitHub-útgáfunni sem smíðaði hana, annars úr Cargo.toml.
pub fn current_version() -> &'static str {
    // Prófun: RYNIR_TEST_VERSION=0.1.0 lætur sem eldri útgáfa sé í gangi.
    static TEST: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    if let Some(v) = TEST.get_or_init(|| std::env::var("RYNIR_TEST_VERSION").ok().filter(|v| !v.is_empty())) {
        return v.as_str();
    }
    match option_env!("APP_VERSION") {
        Some(v) if !v.is_empty() && v != "0.0.0" => v,
        _ => env!("CARGO_PKG_VERSION"),
    }
}

/// "v0.10.2" → [0, 10, 2].
pub fn parse_version(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches(['v', 'V']).split(['.', '-', '+']).map_while(|p| p.parse::<u64>().ok()).collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let (mut a, mut b) = (parse_version(latest), parse_version(current));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    !a.is_empty() && a > b
}

#[derive(Clone, Debug, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn version(&self) -> String {
        self.tag_name.trim_start_matches(['v', 'V']).to_string()
    }
}

/// Hvernig þetta eintak var sett upp, og þar með hvaða skrá þarf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    WinInstalled,
    WinPortable,
    Mac,
    Other,
}

pub fn install_kind() -> Kind {
    if cfg!(target_os = "macos") {
        return Kind::Mac;
    }
    if cfg!(windows) {
        let dir = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.to_path_buf()));
        return match dir {
            Some(d) if d.join("unins000.exe").is_file() => Kind::WinInstalled,
            _ => Kind::WinPortable,
        };
    }
    Kind::Other
}

pub fn asset_for(r: &Release, kind: Kind) -> Option<&Asset> {
    let want = match kind {
        Kind::WinInstalled => "ReelNotes-Setup.exe",
        Kind::WinPortable => "ReelNotes-Windows-portable.zip",
        Kind::Mac => "ReelNotes.dmg",
        Kind::Other => return None,
    };
    r.assets.iter().find(|a| a.name.eq_ignore_ascii_case(want))
}

pub enum Msg {
    Checked(Result<Release, String>),
    Progress(f32),
    Downloaded(Result<PathBuf, String>),
}

#[derive(Default)]
pub enum Stage {
    #[default]
    Idle,
    Checking,
    UpToDate(String),
    Available(Release),
    Downloading(Release, f32),
    /// Tilbúið til uppsetningar: skráin sem var sótt.
    Ready(Release, PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    pub stage: Stage,
    pub rx: Option<Receiver<Msg>>,
    pub open: bool,
    /// Athugað í bakgrunni við ræsingu: segja bara frá ef ný útgáfa er komin.
    pub quiet: bool,
    /// „Sækja og setja upp“ var valið: setja upp og endurræsa um leið og niðurhalinu lýkur.
    pub install_when_ready: bool,
}

fn curl() -> Command {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.stdin(Stdio::null());
    c
}

impl Updater {
    pub fn check(&mut self, quiet: bool) {
        if self.rx.is_some() {
            return;
        }
        self.quiet = quiet;
        self.stage = Stage::Checking;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Checked(fetch_latest()));
        });
        self.rx = Some(rx);
    }

    pub fn download(&mut self, r: Release) {
        let Some(a) = asset_for(&r, install_kind()).cloned() else {
            self.stage = Stage::Failed(crate::i18n::t("Engin uppsetningarskrá fyrir þessa tölvu í útgáfunni.", "The release has no install file for this computer.").into());
            return;
        };
        self.stage = Stage::Downloading(r, 0.0);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let r = download_to(&a, &tx);
            let _ = tx.send(Msg::Downloaded(r));
        });
        self.rx = Some(rx);
    }

    /// Les skilaboð úr bakgrunni. Skilar nýrri útgáfu ef hún fannst í hljóðlausri athugun.
    pub fn poll(&mut self) -> Option<Release> {
        let mut found = None;
        let Some(rx) = &self.rx else { return None };
        let mut done = false;
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Checked(Ok(r)) => {
                    done = true;
                    if is_newer(&r.tag_name, current_version()) {
                        if self.quiet {
                            found = Some(r.clone());
                        }
                        self.stage = Stage::Available(r);
                    } else {
                        self.stage = Stage::UpToDate(r.version());
                    }
                }
                Msg::Checked(Err(e)) => {
                    done = true;
                    self.stage = Stage::Failed(e);
                }
                Msg::Progress(p) => {
                    if let Stage::Downloading(_, f) = &mut self.stage {
                        *f = p;
                    }
                }
                Msg::Downloaded(res) => {
                    done = true;
                    let rel = match std::mem::take(&mut self.stage) {
                        Stage::Downloading(r, _) => Some(r),
                        _ => None,
                    };
                    self.stage = match (res, rel) {
                        (Ok(p), Some(r)) => Stage::Ready(r, p),
                        (Err(e), _) => Stage::Failed(e),
                        (Ok(_), None) => Stage::Idle,
                    };
                }
            }
        }
        if done {
            self.rx = None;
        }
        found
    }

    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
}

fn fetch_latest() -> Result<Release, String> {
    fetch_release(REPO)
}

/// The newest release of a public GitHub repository (also for plugins' updates).
pub fn fetch_release(repo: &str) -> Result<Release, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let out = curl()
        .args(["-sSL", "--fail", "--max-time", "20", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: ReelNotes-updater"])
        .arg(&url)
        .output()
        .map_err(|e| crate::tf!("Gat ekki leitað að uppfærslum (curl): {e}", "Couldn't check for updates (curl): {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(crate::tf!("Gat ekki leitað að uppfærslum. Er nettenging? {err}", "Couldn't check for updates. Is there an internet connection? {err}"));
    }
    serde_json::from_slice::<Release>(&out.stdout).map_err(|e| e.to_string())
}

/// Downloads a release file (a plugin update) into the temp folder.
pub fn download_asset(a: &Asset) -> Result<PathBuf, String> {
    let (tx, _rx) = channel();
    download_to(a, &tx)
}

fn download_to(a: &Asset, tx: &Sender<Msg>) -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join("reelnotes-update");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let to = dir.join(&a.name);
    let part = dir.join(format!("{}.part", a.name));
    let mut child = curl()
        .args(["-sSL", "--fail", "-o"])
        .arg(&part)
        .arg(&a.browser_download_url)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            if !st.success() {
                return Err(crate::tf!("Niðurhal mistókst ({})", "Download failed ({})", a.name));
            }
            break;
        }
        if a.size > 0 {
            let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            let _ = tx.send(Msg::Progress((got as f32 / a.size as f32).min(1.0)));
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if a.size > 0 && std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0) != a.size {
        return Err(crate::tf!("Niðurhalið var ófullkomið ({})", "The download was incomplete ({})", a.name));
    }
    let _ = std::fs::remove_file(&to);
    std::fs::rename(&part, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// Setur sóttu útgáfuna upp. Kallað þegar ReelNotes er að loka; ræsir ferli sem lifir
/// lokunina af og opnar nýju útgáfuna að því loknu.
pub fn install(file: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    match install_kind() {
        Kind::WinInstalled => {
            // Uppfærslan er ósýnileg: enginn uppsetningargluggi og engar spurningar. Sama mappa,
            // sami uppsetningarháttur (bara ég / allir) og sömu flýtileiðir og síðast; stillingar
            // (í %APPDATA%\Rynir) og sameiginlega mappan haldast óbreyttar.
            let dir = exe.parent().map(|d| d.to_path_buf()).unwrap_or_default();
            let cmdline = format!(
                // bíða í 2 sek. svo ReelNotes sé örugglega lokað, setja upp, opna svo nýju útgáfuna
                "ping -n 3 127.0.0.1 >nul & start \"\" /wait \"{}\" {} && start \"\" \"{}\"",
                file.display(),
                silent_args(&dir),
                exe.display()
            );
            let mut c = Command::new("cmd");
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                c.creation_flags(0x0800_0000);
                c.raw_arg(format!("/C \"{cmdline}\""));
            }
            #[cfg(not(windows))]
            c.arg("/C").arg(cmdline);
            c.spawn().map_err(|e| e.to_string())?;
            Ok(())
        }
        Kind::WinPortable => install_portable(file, &exe),
        Kind::Mac => install_mac(file, &exe),
        Kind::Other => Err("Not supported on this system".into()),
    }
}

/// Rök fyrir uppsetningarforritið (Inno Setup) svo það spyrji einskis og sýni engan glugga.
/// Sett upp fyrir notandann einan (undir notandamöppunni) → /CURRENTUSER, annars /ALLUSERS,
/// svo það spyrji ekki „bara fyrir mig eða alla?“.
pub fn silent_args(dir: &Path) -> String {
    let lower = dir.display().to_string().to_lowercase();
    let in_user = ["LOCALAPPDATA", "APPDATA", "USERPROFILE"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .any(|p| !p.is_empty() && lower.starts_with(&p.to_lowercase()));
    let mode = if in_user { "/CURRENTUSER" } else { "/ALLUSERS" };
    format!(
        "/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL /CLOSEAPPLICATIONS {mode} /DIR=\"{}\"",
        dir.display()
    )
}

fn install_portable(zip: &Path, exe: &Path) -> Result<(), String> {
    let dir = exe.parent().ok_or("no folder")?.to_path_buf();
    let unpack = zip.with_extension("unpacked");
    let _ = std::fs::remove_dir_all(&unpack);
    std::fs::create_dir_all(&unpack).map_err(|e| e.to_string())?;
    let ok = Command::new("tar").arg("-xf").arg(zip).arg("-C").arg(&unpack).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err("Couldn't unpack the update".into());
    }
    // Forritið í gangi er endurnefnt (Windows leyfir það) svo nýja skráin komist í staðinn.
    let old = exe.with_extension("old.exe");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| crate::tf!("Mátti ekki skipta um forritið í {}: {e}", "Not allowed to replace the program in {}: {e}", dir.display()))?;
    let mut new_exe = None;
    for e in std::fs::read_dir(&unpack).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.is_file() {
            let name = e.file_name();
            let target = if p.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false) && name.to_string_lossy().to_lowercase().starts_with("reelnotes") {
                new_exe = Some(exe.to_path_buf());
                exe.to_path_buf()
            } else {
                dir.join(&name)
            };
            if let Err(err) = std::fs::copy(&p, &target) {
                // ffmpeg o.fl. gætu verið í notkun; þá er gamla skráin látin standa
                if target == exe {
                    let _ = std::fs::rename(&old, exe);
                    return Err(err.to_string());
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&unpack);
    let start = new_exe.unwrap_or_else(|| {
        let _ = std::fs::rename(&old, exe);
        exe.to_path_buf()
    });
    Command::new(start).current_dir(&dir).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn install_mac(dmg: &Path, exe: &Path) -> Result<(), String> {
    // …/ReelNotes.app/Contents/MacOS/rynir → …/ReelNotes.app
    let bundle = exe.ancestors().find(|a| a.extension().map(|e| e == "app").unwrap_or(false)).ok_or("Not running from an .app")?.to_path_buf();
    let mount = std::env::temp_dir().join("reelnotes-update-mount");
    let _ = std::fs::create_dir_all(&mount);
    let ok = Command::new("hdiutil").args(["attach", "-nobrowse", "-quiet", "-mountpoint"]).arg(&mount).arg(dmg).status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err("Couldn't open the update (.dmg)".into());
    }
    let src = mount.join("ReelNotes.app");
    // ditto skrifar yfir pakkann í heilu lagi; forritið í gangi heldur áfram úr minni.
    let copied = Command::new("ditto").arg(&src).arg(&bundle).status().map(|s| s.success()).unwrap_or(false);
    let _ = Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mount).status();
    if !copied {
        return Err(format!("Not allowed to replace {}. Drag ReelNotes from the downloaded .dmg into Applications instead: {}", bundle.display(), dmg.display()));
    }
    // opna nýju útgáfuna eftir að þessi hefur lokað
    Command::new("sh").arg("-c").arg(format!("sleep 1; open -n \"{}\"", bundle.display())).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Hreinsar eftir uppfærslu ferðaútgáfunnar (gamla forritið sem var endurnefnt).
pub fn cleanup_after_update() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("old.exe"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v0.3.0", "0.2.3"));
        assert!(is_newer("v0.2.10", "0.2.9"));
        assert!(is_newer("v1.0", "0.9.9"));
        assert!(!is_newer("v0.2.3", "0.2.3"));
        assert!(!is_newer("v0.2.3", "0.2.3.0"));
        assert!(!is_newer("v0.2.2", "0.2.3"));
        assert!(!is_newer("nightly", "0.2.3"));
    }

    #[test]
    fn reads_github_release() {
        let j = r#"{"tag_name":"v0.3.0","name":"ReelNotes 0.3.0","body":"Nýtt","html_url":"https://x",
            "assets":[{"name":"ReelNotes-Setup.exe","browser_download_url":"https://x/s.exe","size":10},
                      {"name":"ReelNotes.dmg","browser_download_url":"https://x/r.dmg","size":20}]}"#;
        let r: Release = serde_json::from_str(j).unwrap();
        assert_eq!(r.version(), "0.3.0");
        assert_eq!(asset_for(&r, Kind::WinInstalled).unwrap().size, 10);
        assert_eq!(asset_for(&r, Kind::Mac).unwrap().name, "ReelNotes.dmg");
        assert!(asset_for(&r, Kind::WinPortable).is_none());
    }
}
