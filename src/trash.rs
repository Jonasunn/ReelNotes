//! Eyða myndbandi úr safninu: í ruslafötuna (Windows) / ruslið (Mac) þegar það er hægt, svo
//! hægt sé að sækja það aftur. Skrár á netdrifi fara ekki í ruslafötu í Windows, svo þeim er
//! eytt varanlega (og notandinn er varaður við því fyrirfram).

use std::path::{Path, PathBuf};

/// Er skráin á netdrifi (eða öðru drifi sem hefur enga ruslafötu)?
pub fn is_network(p: &Path) -> bool {
    let s = p.to_string_lossy();
    if s.starts_with("\\\\") || s.starts_with("//") {
        return true;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
        const DRIVE_REMOTE: u32 = 4;
        let root: String = s.chars().take(2).collect();
        if root.ends_with(':') {
            let w: Vec<u16> = format!("{root}\\").encode_utf16().chain(std::iter::once(0)).collect();
            return unsafe { GetDriveTypeW(w.as_ptr()) } == DRIVE_REMOTE;
        }
        false
    }
    #[cfg(target_os = "macos")]
    {
        // /Volumes/… eru netdrif eða utanáliggjandi drif
        return s.starts_with("/Volumes/");
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    false
}

/// Skrárnar sem fylgja myndbandinu: athugasemdaskráin (og hennar læsing) við hlið þess.
pub fn companions(video: &Path) -> Vec<PathBuf> {
    let notes = crate::review::review_file_for(video);
    let mut v = vec![];
    if notes.is_file() {
        v.push(notes.clone());
    }
    let lock = notes.with_extension("json.lock");
    if lock.is_file() {
        v.push(lock);
    }
    v
}

/// Eyðir skránum: í ruslafötuna ef `permanent` er ekki sett, annars varanlega.
pub fn delete(files: &[PathBuf], permanent: bool) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    if permanent {
        for f in files {
            std::fs::remove_file(f).map_err(|e| format!("{}: {e}", f.display()))?;
        }
        return Ok(());
    }
    to_trash(files)
}

#[cfg(windows)]
fn to_trash(files: &[PathBuf]) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHFILEOPSTRUCTW};
    // Listi af slóðum, hver endar á 0 og listinn á tveimur 0.
    let mut from: Vec<u16> = vec![];
    for f in files {
        let abs = std::path::absolute(f).unwrap_or_else(|_| f.clone());
        from.extend(abs.as_os_str().to_string_lossy().encode_utf16());
        from.push(0);
    }
    from.push(0);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16;
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted != 0 {
        return Err(crate::tf!("Windows gat ekki sett skrána í ruslafötuna (villa {r}). Er hún í notkun?", "Windows couldn't move the file to the Recycle Bin (error {r}). Is it in use?"));
    }
    if let Some(f) = files.iter().find(|f| f.exists()) {
        return Err(crate::tf!("Skráin er enn til: {}", "The file is still there: {}", f.display()));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn to_trash(files: &[PathBuf]) -> Result<(), String> {
    for f in files {
        let abs = std::path::absolute(f).unwrap_or_else(|_| f.clone());
        let esc = abs.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("tell application \"Finder\" to delete POSIX file \"{esc}\"");
        let out = std::process::Command::new("osascript").arg("-e").arg(script).output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
    }
    Ok(())
}

#[cfg(not(any(windows, target_os = "macos")))]
fn to_trash(files: &[PathBuf]) -> Result<(), String> {
    for f in files {
        let ok = std::process::Command::new("gio").arg("trash").arg(f).status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            return Err(format!("Couldn't move {} to the trash", f.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deletes_video_and_its_notes() {
        let dir = std::env::temp_dir().join(format!("rn-trash-test-{}", std::process::id()));
        let video = dir.join("klippa.mp4");
        let notes = crate::review::review_file_for(&video);
        std::fs::create_dir_all(notes.parent().unwrap()).unwrap();
        std::fs::write(&video, b"x").unwrap();
        std::fs::write(&notes, b"{}").unwrap();
        let mut files = vec![video.clone()];
        files.extend(companions(&video));
        assert_eq!(files.len(), 2);
        assert!(!is_network(&video));
        delete(&files, false).unwrap();
        assert!(!video.exists() && !notes.exists());
        // varanleg eyðing
        std::fs::write(&video, b"x").unwrap();
        delete(&[video.clone()], true).unwrap();
        assert!(!video.exists());
        assert!(is_network(Path::new(r"\\server\share\a.mp4")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
