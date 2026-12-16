//! Hægrismellsvalmynd Explorer á myndbandsskrám: „Opna með ReelNotes“ og „Þjappa fyrir Púls
//! Media“. ReelNotes skráir þetta sjálft fyrir notandann (HKCU) í hvert sinn sem það ræsist,
//! svo slóðin á forritið sé alltaf rétt (líka eftir uppfærslu eða í ferðaútgáfunni) og textinn
//! á völdu tungumáli. Uppsetningarforritið fjarlægir færslurnar við fjarlægingu.

/// Skráargerðirnar sem fá valmyndina.
pub const EXTENSIONS: [&str; 2] = [".mp4", ".mov"];
/// Myndir: „Opna með ReelNotes“ (athugasemdir) og „Fjarlægja lýsigögn“.
pub const IMAGE_EXTENSIONS: [&str; 7] = [".jpg", ".jpeg", ".png", ".webp", ".tif", ".tiff", ".bmp"];

/// Skráir valmyndina ef forritið er „ReelNotes.exe“ (ekki þróunarútgáfa). Skilar villu ef
/// ekki tókst að skrifa.
pub fn register(lang: crate::i18n::Lang) -> Result<bool, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name != "reelnotes.exe" {
        return Ok(false);
    }
    let (open, puls, clean) = match lang {
        crate::i18n::Lang::En => ("Open with ReelNotes", "Compress for Púls Media", "Remove metadata (ReelNotes)"),
        _ => ("Opna með ReelNotes", "Þjappa fyrir Púls Media", "Fjarlægja lýsigögn (ReelNotes)"),
    };
    let exe_s = exe.display().to_string();
    for ext in EXTENSIONS {
        let base = format!("Software\\Classes\\SystemFileAssociations\\{ext}\\shell");
        set(&format!("{base}\\ReelNotesOpen"), None, open)?;
        set(&format!("{base}\\ReelNotesOpen"), Some("Icon"), &exe_s)?;
        set(&format!("{base}\\ReelNotesOpen\\command"), None, &format!("\"{exe_s}\" --open \"%1\""))?;
        set(&format!("{base}\\ReelNotesPuls"), None, puls)?;
        set(&format!("{base}\\ReelNotesPuls"), Some("Icon"), &exe_s)?;
        set(&format!("{base}\\ReelNotesPuls\\command"), None, &format!("\"{exe_s}\" --compress-puls \"%1\""))?;
    }
    for ext in IMAGE_EXTENSIONS {
        let base = format!("Software\\Classes\\SystemFileAssociations\\{ext}\\shell");
        set(&format!("{base}\\ReelNotesOpen"), None, open)?;
        set(&format!("{base}\\ReelNotesOpen"), Some("Icon"), &exe_s)?;
        set(&format!("{base}\\ReelNotesOpen\\command"), None, &format!("\"{exe_s}\" --open \"%1\""))?;
        set(&format!("{base}\\ReelNotesClean"), None, clean)?;
        set(&format!("{base}\\ReelNotesClean"), Some("Icon"), &exe_s)?;
        set(&format!("{base}\\ReelNotesClean\\command"), None, &format!("\"{exe_s}\" --clean-metadata \"%1\""))?;
    }
    register_open_with(&exe_s)?;
    Ok(true)
}

/// Myndbönd sem fá ReelNotes í „Opna með“ (Open with) í Explorer.
pub const OPEN_WITH_VIDEO: [&str; 12] = [".mp4", ".mov", ".m4v", ".mkv", ".avi", ".webm", ".wmv", ".mpg", ".mpeg", ".mxf", ".mts", ".m2ts"];

/// Auðkenni ReelNotes sem forrits fyrir skráargerðir (ProgID).
pub const PROG_ID: &str = "ReelNotes.Media";

/// „Opna með → ReelNotes“: ReelNotes skráð sem forrit sem getur opnað myndbönd og myndir.
/// Breytir ekki sjálfgefnu forriti skránna; bætir ReelNotes bara við listann.
fn register_open_with(exe_s: &str) -> Result<(), String> {
    // „Opna með → ReelNotes“ opnar spilarann (forskoðunargluggann) einan; verkefni opnast í ReelNotes
    let cmd = format!("\"{exe_s}\" --preview \"%1\"");
    let open_cmd = format!("\"{exe_s}\" --open \"%1\"");
    let icon = format!("\"{exe_s}\",0");
    let mut changed = false;
    // ProgID: hvernig ReelNotes opnar skrána
    let prog = format!("Software\\Classes\\{PROG_ID}");
    changed |= set_changed(&prog, None, "ReelNotes")?;
    changed |= set_changed(&format!("{prog}\\DefaultIcon"), None, &icon)?;
    changed |= set_changed(&format!("{prog}\\shell\\open"), Some("FriendlyAppName"), "ReelNotes")?;
    changed |= set_changed(&format!("{prog}\\shell\\open\\command"), None, &cmd)?;
    // Applications\ReelNotes.exe: nafnið sem birtist í „Opna með“ og hvaða skrár það opnar
    let app = "Software\\Classes\\Applications\\ReelNotes.exe";
    changed |= set_changed(app, Some("FriendlyAppName"), "ReelNotes")?;
    changed |= set_changed(&format!("{app}\\DefaultIcon"), None, &icon)?;
    changed |= set_changed(&format!("{app}\\shell\\open\\command"), None, &cmd)?;
    for ext in OPEN_WITH_VIDEO.iter().chain(IMAGE_EXTENSIONS.iter()) {
        changed |= set_changed(&format!("{app}\\SupportedTypes"), Some(ext), "")?;
        changed |= set_changed(&format!("Software\\Classes\\{ext}\\OpenWithProgids"), Some(PROG_ID), "")?;
    }
    // Klippiverkefni (.rnedit) og verkefni með skrám (.meditz) eru skrár ReelNotes:
    // tvísmellur í Explorer opnar þau í ReelNotes.
    let proj = "Software\\Classes\\ReelNotes.Project";
    changed |= set_changed(proj, None, "ReelNotes project")?;
    changed |= set_changed(&format!("{proj}\\DefaultIcon"), None, &icon)?;
    changed |= set_changed(&format!("{proj}\\shell\\open\\command"), None, &open_cmd)?;
    for ext in [".rnedit", ".meditz"] {
        changed |= set_changed(&format!("Software\\Classes\\{ext}"), None, "ReelNotes.Project")?;
        changed |= set_changed(&format!("{app}\\SupportedTypes"), Some(ext), "")?;
    }
    if changed {
        notify_shell();
    }
    Ok(())
}

/// Lætur Explorer vita að skráartengingar breyttust (svo „Opna með“ uppfærist strax).
#[cfg(windows)]
fn notify_shell() {
    use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
}

#[cfg(not(windows))]
fn notify_shell() {}

/// Eins og `set`, en segir hvort einhverju var breytt.
fn set_changed(subkey: &str, value: Option<&str>, data: &str) -> Result<bool, String> {
    if get(subkey, value).as_deref() == Some(data) {
        return Ok(false);
    }
    set(subkey, value, data)?;
    Ok(true)
}

#[cfg(windows)]
fn get(subkey: &str, value: Option<&str>) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let key = w(subkey);
    let val = value.map(w);
    let val_ptr = val.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null());
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val_ptr, RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _, &mut len) };
    if rc != 0 {
        return None;
    }
    let n = (len as usize / 2).min(buf.len());
    let s = &buf[..n];
    let s = s.strip_suffix(&[0]).unwrap_or(s);
    Some(String::from_utf16_lossy(s))
}

#[cfg(not(windows))]
fn get(_subkey: &str, _value: Option<&str>) -> Option<String> {
    None
}

#[cfg(windows)]
fn set(subkey: &str, value: Option<&str>, data: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ};
    let w = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let key = w(subkey);
    let val = value.map(w);
    let val_ptr = val.as_ref().map(|v| v.as_ptr()).unwrap_or(std::ptr::null());
    let want = w(data);
    // Ekki skrifa ef gildið er þegar rétt.
    let mut buf = vec![0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val_ptr, RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr() as *mut _, &mut len) };
    if rc == 0 {
        let n = (len as usize / 2).min(buf.len());
        if buf[..n] == want[..] {
            return Ok(());
        }
    }
    let rc = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), val_ptr, REG_SZ, want.as_ptr() as *const _, (want.len() * 2) as u32) };
    if rc != 0 {
        return Err(format!("registry error {rc} ({subkey})"));
    }
    Ok(())
}

#[cfg(not(windows))]
fn set(_subkey: &str, _value: Option<&str>, _data: &str) -> Result<(), String> {
    Ok(())
}
