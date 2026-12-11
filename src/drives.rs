//! „Þessi tölva“: efsta stig safnsins, eins og í Explorer. Þaðan sjást öll drif tölvunnar –
//! staðbundnir diskar og netdrif (líka ótengd netdrif sem Windows man eftir). Á Mac eru það
//! aðaldiskurinn og allt í /Volumes.
//!
//! Í forritinu er „Þessi tölva“ táknuð með gervislóðinni `COMPUTER`; hún er aldrei lesin af
//! diski heldur sýnir lista drifanna.

use crate::library::FolderEntry;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Gervislóð fyrir „Þessa tölvu“.
pub const COMPUTER: &str = "::computer";

pub fn computer() -> PathBuf {
    PathBuf::from(COMPUTER)
}

pub fn is_computer(p: &Path) -> bool {
    p.as_os_str() == COMPUTER
}

pub fn computer_label() -> &'static str {
    if cfg!(target_os = "macos") {
        crate::i18n::t("Tölvan", "Computer")
    } else {
        crate::i18n::t("Þessi tölva", "This PC")
    }
}

/// Merki drifanna síðan þau voru síðast lesin (rót → nafn), svo tréð og slóðin sýni nöfn.
fn labels() -> &'static Mutex<HashMap<PathBuf, String>> {
    static L: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Nafn drifs („Local Disk (C:)“) ef það er þekkt.
pub fn label_for(p: &Path) -> Option<String> {
    if is_computer(p) {
        return Some(computer_label().to_string());
    }
    labels().lock().unwrap().get(p).cloned()
}

/// Rætur drifanna, fljótlegt (án nafna). Munað í nokkrar sekúndur, því þetta er spurt um í
/// hverjum ramma (tré og slóð).
pub fn roots() -> Vec<PathBuf> {
    static CACHE: OnceLock<Mutex<Option<(std::time::Instant, Vec<PathBuf>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    let mut c = cache.lock().unwrap();
    if let Some((at, v)) = c.as_ref() {
        if at.elapsed() < std::time::Duration::from_secs(5) {
            return v.clone();
        }
    }
    let v: Vec<PathBuf> = list_impl(false).into_iter().map(|f| f.path).collect();
    *c = Some((std::time::Instant::now(), v.clone()));
    v
}

/// Er þetta netdrif (eftir nafninu sem Windows gaf því)?
pub fn is_network_label(name: &str) -> bool {
    name.contains("(\\\\")
}

/// Drifin með nöfnum (getur tekið smástund ef netdrif svarar hægt; kallað í bakgrunni).
pub fn list() -> Vec<FolderEntry> {
    let v = list_impl(true);
    let mut l = labels().lock().unwrap();
    for f in &v {
        l.insert(f.path.clone(), f.name.clone());
    }
    v
}

/// Drifið sem slóðin er á (lengsta rótin sem hún byrjar á).
pub fn drive_of(p: &Path) -> Option<PathBuf> {
    roots().into_iter().filter(|r| p.starts_with(r)).max_by_key(|r| r.components().count())
}

/// Er slóðin rót drifs (þá er „upp“ = „Þessi tölva“)?
pub fn is_drive_root(p: &Path) -> bool {
    p.parent().is_none() || roots().iter().any(|r| r == p)
}

#[cfg(windows)]
fn list_impl(with_labels: bool) -> Vec<FolderEntry> {
    use windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW;
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_CDROM: u32 = 5;
    const NO_ERROR: u32 = 0;
    const ERROR_CONNECTION_UNAVAIL: u32 = 1201;
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let from_wide = |b: &[u16]| -> String {
        let n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
        String::from_utf16_lossy(&b[..n])
    };
    let mask = unsafe { GetLogicalDrives() };
    let mut local = vec![];
    let mut network = vec![];
    for i in 0..26u32 {
        let letter = (b'A' + i as u8) as char;
        let root = format!("{letter}:\\");
        let present = mask & (1 << i) != 0;
        // Netdrif: \\þjónn\deild – líka ótengd netdrif sem Windows man eftir.
        let mut remote = [0u16; 512];
        let mut len = remote.len() as u32;
        let rc = unsafe { WNetGetConnectionW(wide(&format!("{letter}:")).as_ptr(), remote.as_mut_ptr(), &mut len) };
        let remote_name = (rc == NO_ERROR || rc == ERROR_CONNECTION_UNAVAIL).then(|| from_wide(&remote));
        if !present && remote_name.is_none() {
            continue;
        }
        let path = PathBuf::from(&root);
        if !with_labels {
            if remote_name.is_some() {
                network.push(FolderEntry { path, name: root.clone() });
            } else {
                local.push(FolderEntry { path, name: root.clone() });
            }
            continue;
        }
        let kind = if present { unsafe { GetDriveTypeW(wide(&root).as_ptr()) } } else { DRIVE_REMOTE };
        if let Some(r) = remote_name.filter(|_| kind == DRIVE_REMOTE || !present) {
            // „\\192.168.8.129\kassinn“ → „kassinn (\\192.168.8.129) (Y:)“, eins og í Explorer
            let t = r.trim_end_matches('\\');
            let (server, share) = t.rsplit_once('\\').unwrap_or((t, t));
            let mut name = format!("{share} ({server}) ({letter}:)");
            if rc == ERROR_CONNECTION_UNAVAIL {
                name.push_str(crate::i18n::t(" – ótengt", " – disconnected"));
            }
            network.push(FolderEntry { path, name });
            continue;
        }
        // Staðbundinn diskur: nafn disksins, annars „Local Disk“. Ekki spurt um geisladrif eða
        // útskiptanleg drif án disks (það getur tafið).
        let mut vol = [0u16; 261];
        let label = if kind == DRIVE_CDROM || kind == DRIVE_REMOVABLE && !Path::new(&root).exists() {
            String::new()
        } else {
            let ok = unsafe {
                GetVolumeInformationW(wide(&root).as_ptr(), vol.as_mut_ptr(), vol.len() as u32, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0)
            };
            if ok != 0 { from_wide(&vol) } else { String::new() }
        };
        let label = if !label.is_empty() {
            label
        } else if kind == DRIVE_REMOVABLE {
            crate::i18n::t("USB-drif", "USB Drive").to_string()
        } else if kind == DRIVE_CDROM {
            crate::i18n::t("Geisladrif", "CD Drive").to_string()
        } else {
            crate::i18n::t("Staðbundinn diskur", "Local Disk").to_string()
        };
        local.push(FolderEntry { path, name: format!("{label} ({letter}:)") });
    }
    local.extend(network);
    local
}

#[cfg(target_os = "macos")]
fn list_impl(_with_labels: bool) -> Vec<FolderEntry> {
    // Aðaldiskurinn er „/“; í /Volumes er tákn fyrir hann (vísar á /) og öll önnur drif.
    let mut boot_name = "Macintosh HD".to_string();
    let mut others = vec![];
    if let Ok(rd) = std::fs::read_dir("/Volumes") {
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if std::fs::read_link(&p).map(|t| t == Path::new("/")).unwrap_or(false) {
                boot_name = name;
                continue;
            }
            others.push(FolderEntry { path: p, name });
        }
    }
    others.sort_by_key(|f| f.name.to_lowercase());
    let mut v = vec![FolderEntry { path: PathBuf::from("/"), name: boot_name }];
    v.extend(others);
    v
}

#[cfg(not(any(windows, target_os = "macos")))]
fn list_impl(_with_labels: bool) -> Vec<FolderEntry> {
    let mut v = vec![FolderEntry { path: PathBuf::from("/"), name: crate::i18n::t("Kerfisdiskur", "File System").to_string() }];
    for base in ["/media", "/mnt"] {
        if let Ok(rd) = std::fs::read_dir(base) {
            for e in rd.flatten() {
                let p = e.path();
                // /media/<notandi>/<drif>
                if base == "/media" {
                    if let Ok(rd2) = std::fs::read_dir(&p) {
                        for e2 in rd2.flatten() {
                            v.push(FolderEntry { path: e2.path(), name: e2.file_name().to_string_lossy().to_string() });
                        }
                    }
                } else {
                    v.push(FolderEntry { path: p, name: e.file_name().to_string_lossy().to_string() });
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_this_computers_drives() {
        let v = list();
        assert!(!v.is_empty());
        let home = std::env::temp_dir();
        let d = drive_of(&home).expect("the temp folder is on a drive");
        assert!(v.iter().any(|f| f.path == d));
        assert!(label_for(&d).is_some());
        assert!(is_drive_root(&d));
        assert!(!is_drive_root(&home));
        assert!(is_computer(&computer()));
        if cfg!(windows) {
            assert!(v.iter().any(|f| f.name.contains("(C:)")), "{:?}", v.iter().map(|f| &f.name).collect::<Vec<_>>());
        }
    }
}
