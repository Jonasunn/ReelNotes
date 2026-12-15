//! Afrita og líma skrár á milli ReelNotes og Explorer / Finder (klippiborð stýrikerfisins).
//!
//! * Afrita (Ctrl/Cmd+C eða „Afrita“ í valmyndinni): valdar skrár fara á klippiborðið eins og
//!   þegar þær eru afritaðar í Explorer/Finder, og má líma þær þar (eða í póst, Teams …).
//! * Líma (Ctrl/Cmd+V eða „Líma“): skrár sem voru afritaðar í Explorer/Finder eru afritaðar
//!   í möppuna sem er opin í safninu. Frumritin breytast aldrei (líka ef þær voru „klipptar“).

use std::path::{Path, PathBuf};

/// Setur skrárnar á klippiborð stýrikerfisins.
pub fn copy_files(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    #[cfg(windows)]
    {
        win::copy(paths)
    }
    #[cfg(target_os = "macos")]
    {
        use objc2::rc::Retained;
        use objc2::runtime::ProtocolObject;
        use objc2_app_kit::{NSPasteboard, NSPasteboardWriting};
        use objc2_foundation::{NSArray, NSString, NSURL};
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            pb.clearContents();
            let items: Vec<Retained<ProtocolObject<dyn NSPasteboardWriting>>> = paths
                .iter()
                .map(|p| ProtocolObject::from_retained(NSURL::fileURLWithPath(&NSString::from_str(&p.to_string_lossy()))))
                .collect();
            if pb.writeObjects(&NSArray::from_vec(items)) {
                Ok(())
            } else {
                Err("pasteboard".into())
            }
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Err("not supported on this system".into())
    }
}

/// Skrár (og möppur) sem eru á klippiborðinu, ef einhverjar.
pub fn clipboard_files() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        win::read()
    }
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSPasteboard, NSPasteboardTypeFileURL};
        let mut out = Vec::new();
        unsafe {
            let pb = NSPasteboard::generalPasteboard();
            if let Some(items) = pb.pasteboardItems() {
                for it in items.iter() {
                    if let Some(s) = it.stringForType(NSPasteboardTypeFileURL) {
                        out.push(PathBuf::from(crate::library::clean_pasted(&s.to_string())));
                    }
                }
            }
        }
        out
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        Vec::new()
    }
}

/// Windows: sama snið og Explorer notar við afrita/líma (CF_HDROP, listi af skráarslóðum),
/// beint á klippiborðið. Það helst þar þótt ReelNotes sé lokað.
#[cfg(windows)]
mod win {
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE};
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData};
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows_sys::Win32::UI::Shell::{DragQueryFileW, DROPFILES};

    const CF_HDROP: u32 = 15;
    const DROPEFFECT_COPY: u32 = 1;

    /// Opnar klippiborðið (annað forrit getur haft það opið í smástund: reynt aftur).
    fn open() -> bool {
        for _ in 0..10 {
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        false
    }

    /// Minnisbútur sem klippiborðið tekur við (og á eftir það).
    unsafe fn global(bytes: &[u8]) -> HANDLE {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if h.is_null() {
            return std::ptr::null_mut();
        }
        let p = GlobalLock(h) as *mut u8;
        if p.is_null() {
            GlobalFree(h);
            return std::ptr::null_mut();
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        GlobalUnlock(h);
        h
    }

    pub fn copy(paths: &[PathBuf]) -> Result<(), String> {
        // DROPFILES og svo slóðirnar sem UTF-16, hver endar á 0 og listinn á auka 0
        let head = std::mem::size_of::<DROPFILES>();
        let mut bytes = vec![0u8; head];
        let df = DROPFILES { pFiles: head as u32, pt: windows_sys::Win32::Foundation::POINT { x: 0, y: 0 }, fNC: 0, fWide: 1 };
        unsafe { std::ptr::write_unaligned(bytes.as_mut_ptr() as *mut DROPFILES, df) };
        for p in paths {
            let p = std::path::absolute(p).unwrap_or_else(|_| p.clone());
            let s = p.display().to_string();
            let s = s.strip_prefix(r"\\?\UNC\").map(|r| format!(r"\\{r}")).unwrap_or_else(|| s.strip_prefix(r"\\?\").unwrap_or(&s).to_string());
            for u in s.encode_utf16().chain(std::iter::once(0)) {
                bytes.extend_from_slice(&u.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0, 0]);
        if !open() {
            return Err(crate::i18n::t("klippiborðið er upptekið", "the clipboard is busy").into());
        }
        let r = unsafe {
            EmptyClipboard();
            let h = global(&bytes);
            let ok = !h.is_null() && !SetClipboardData(CF_HDROP, h).is_null();
            // „afrita“, ekki „klippa“: Explorer færir þá aldrei frumritin
            let name: Vec<u16> = "Preferred DropEffect".encode_utf16().chain(std::iter::once(0)).collect();
            let fmt = RegisterClipboardFormatW(name.as_ptr());
            if fmt != 0 {
                let e = global(&DROPEFFECT_COPY.to_le_bytes());
                if !e.is_null() {
                    SetClipboardData(fmt, e);
                }
            }
            CloseClipboard();
            ok
        };
        if r {
            Ok(())
        } else {
            Err("SetClipboardData".into())
        }
    }

    pub fn read() -> Vec<PathBuf> {
        let mut out = Vec::new();
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP) == 0 || !open() {
                return out;
            }
            let h = GetClipboardData(CF_HDROP);
            if !h.is_null() {
                let n = DragQueryFileW(h, u32::MAX, std::ptr::null_mut(), 0);
                for i in 0..n {
                    let len = DragQueryFileW(h, i, std::ptr::null_mut(), 0) as usize;
                    let mut buf = vec![0u16; len + 1];
                    let got = DragQueryFileW(h, i, buf.as_mut_ptr(), buf.len() as u32) as usize;
                    out.push(PathBuf::from(String::from_utf16_lossy(&buf[..got])));
                }
            }
            CloseClipboard();
        }
        out
    }
}

/// Windows: Explorer setur engan texta á klippiborðið þegar skrár eru afritaðar, svo egui
/// fær ekkert „líma“. Hér er því sjálft athugað hvort Ctrl+V var að fara niður (einu sinni
/// á hvert skipti sem ýtt er).
#[cfg(windows)]
pub fn ctrl_v_pressed() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL};
    static WAS_DOWN: AtomicBool = AtomicBool::new(false);
    let down = unsafe { (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0 && (GetAsyncKeyState(0x56) as u16 & 0x8000) != 0 };
    let was = WAS_DOWN.swap(down, Ordering::Relaxed);
    down && !was
}

#[cfg(not(windows))]
pub fn ctrl_v_pressed() -> bool {
    false
}

/// Nafn sem er ekki til í `dir`: „klippa.mp4“, svo „klippa - afrit.mp4“, „klippa - afrit (2).mp4“ …
fn free_name(dir: &Path, name: &std::ffi::OsStr, same_folder: bool) -> PathBuf {
    let first = dir.join(name);
    if !same_folder && !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let word = crate::i18n::t("afrit", "Copy");
    for n in 1.. {
        let cand = if n == 1 { dir.join(format!("{stem} - {word}{ext}")) } else { dir.join(format!("{stem} - {word} ({n}){ext}")) };
        if !cand.exists() {
            return cand;
        }
    }
    unreachable!()
}

fn copy_dir(src: &Path, dst: &Path, count: &mut usize) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)?.flatten() {
        let p = e.path();
        let to = dst.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &to, count)?;
        } else {
            std::fs::copy(&p, &to)?;
            *count += 1;
        }
    }
    Ok(())
}

/// Afritar skrárnar (og möppurnar) inn í `dir`. Skilar fjölda afritaðra skráa.
/// Keyrt í bakgrunni (stór myndbönd á netdrifi geta tekið smástund).
pub fn paste_into(files: &[PathBuf], dir: &Path) -> Result<usize, String> {
    let mut count = 0usize;
    for src in files {
        let Some(name) = src.file_name() else { continue };
        let same_folder = src.parent() == Some(dir);
        // mappa límd inn í sjálfa sig (eða undirmöppu sína) myndi aldrei klárast
        if src.is_dir() && dir.starts_with(src) {
            return Err(crate::tf!("Ekki hægt að líma möppuna {} inn í sjálfa sig", "Can't paste the folder {} into itself", src.display()));
        }
        let to = free_name(dir, name, same_folder);
        let r = if src.is_dir() {
            copy_dir(src, &to, &mut count)
        } else {
            std::fs::copy(src, &to).map(|_| {
                count += 1;
            })
        };
        r.map_err(|e| format!("{}: {e}", src.display()))?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("rn-paste-test-{}", std::process::id()));
        let into = dir.join("into");
        std::fs::create_dir_all(&into).unwrap();
        let a = dir.join("klippa.mp4");
        std::fs::write(&a, b"a").unwrap();
        std::fs::write(into.join("klippa.mp4"), b"old").unwrap();
        // sama nafn í annarri möppu: nýtt nafn, gamla skráin óbreytt
        assert_eq!(paste_into(&[a.clone()], &into).unwrap(), 1);
        assert_eq!(std::fs::read(into.join("klippa.mp4")).unwrap(), b"old");
        assert_eq!(std::fs::read_dir(&into).unwrap().count(), 2);
        // límt í sömu möppu: afrit við hliðina
        assert_eq!(paste_into(&[a.clone()], &dir).unwrap(), 1);
        assert!(std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(" - ")));
        // mappa inn í sjálfa sig er stöðvuð
        assert!(paste_into(&[dir.clone()], &into).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "uses the real clipboard; run with --ignored"]
    fn files_round_trip_through_the_clipboard() {
        let dir = std::env::temp_dir().join(format!("rn-clip-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let files: Vec<PathBuf> = ["a.mp4", "b.png"].iter().map(|n| dir.join(n)).collect();
        for f in &files {
            std::fs::write(f, b"x").unwrap();
        }
        copy_files(&files).unwrap();
        let back = clipboard_files();
        assert_eq!(back.len(), 2, "{back:?}");
        assert!(back.iter().any(|p| p.ends_with("a.mp4")) && back.iter().any(|p| p.ends_with("b.png")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
