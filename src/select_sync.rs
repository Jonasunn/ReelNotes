//! Þegar spilarinn fer á næsta / fyrra myndband (⏮ / ⏭) færist valið í Explorer / Finder
//! með: ef gluggi sýnir möppu myndbandsins er myndbandið valið þar (án þess að glugginn
//! komi fram fyrir eða nýr gluggi opnist).

use std::path::{Path, PathBuf};

/// Velur `path` í Explorer- / Finder-glugga sem sýnir möppuna hans (í bakgrunni).
pub fn select_in_file_manager(path: &Path) {
    let path: PathBuf = path.to_path_buf();
    std::thread::spawn(move || {
        #[cfg(windows)]
        unsafe {
            let _ = windows_select(&path);
        }
        #[cfg(target_os = "macos")]
        finder_select(&path);
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = path;
    });
}

#[cfg(windows)]
fn same_folder(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.display().to_string().trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    norm(a) == norm(b)
}

/// Fer í gegnum opna Explorer-glugga; í þeim sem sýna möppu skrárinnar er hún valin ein.
#[cfg(windows)]
unsafe fn windows_select(path: &Path) -> windows::core::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{Interface, PCWSTR, VARIANT};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IServiceProvider, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        ILCreateFromPathW, ILFindLastID, ILFree, IFolderView, IPersistFolder2, IShellBrowser, IShellWindows, SHGetPathFromIDListW, ShellWindows, SID_STopLevelBrowser, SVSI_DESELECTOTHERS, SVSI_ENSUREVISIBLE, SVSI_FOCUSED,
        SVSI_SELECT,
    };
    let Some(dir) = path.parent() else { return Ok(()) };
    let inited = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
    let result = (|| -> windows::core::Result<()> {
        let shell: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL)?;
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        for i in 0..shell.Count()? {
            let Ok(disp) = shell.Item(&VARIANT::from(i)) else { continue };
            let Ok(sp) = disp.cast::<IServiceProvider>() else { continue };
            let Ok(browser) = sp.QueryService::<IShellBrowser>(&SID_STopLevelBrowser) else { continue };
            let Ok(view) = browser.QueryActiveShellView() else { continue };
            let Ok(fv) = view.cast::<IFolderView>() else { continue };
            let Ok(folder) = fv.GetFolder::<IPersistFolder2>() else { continue };
            let Ok(pidl) = folder.GetCurFolder() else { continue };
            let mut buf = [0u16; 260];
            let ok = SHGetPathFromIDListW(pidl, &mut buf).as_bool();
            CoTaskMemFree(Some(pidl as *const _));
            if !ok {
                continue;
            }
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            let shown = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
            if !same_folder(&shown, dir) {
                continue;
            }
            let full = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
            if full.is_null() {
                continue;
            }
            let child = ILFindLastID(full);
            let flags = (SVSI_SELECT.0 | SVSI_DESELECTOTHERS.0 | SVSI_ENSUREVISIBLE.0 | SVSI_FOCUSED.0) as u32;
            let _ = view.SelectItem(child, flags);
            ILFree(Some(full as *const _));
        }
        Ok(())
    })();
    if inited {
        CoUninitialize();
    }
    result
}

/// Finder: ef fremsti Finder-glugginn sýnir möppu skrárinnar er skráin valin þar.
#[cfg(target_os = "macos")]
fn finder_select(path: &Path) {
    let p = path.display().to_string().replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        r#"tell application "Finder"
    if (count of Finder windows) > 0 then
        set f to (POSIX file "{p}") as alias
        if ((target of front Finder window) as alias) is ((container of f) as alias) then
            set selection to {{f}}
        end if
    end if
end tell"#
    );
    let _ = std::process::Command::new("osascript").arg("-e").arg(script).output();
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn explorer_windows_can_be_listed() {
        // engin Explorer-gluggi sýnir þessa möppu: ekkert valið, engin villa
        let p = std::env::temp_dir().join("reelnotes-ekki-til").join("x.mp4");
        unsafe { super::windows_select(&p).expect("Explorer windows listed") };
    }
}
