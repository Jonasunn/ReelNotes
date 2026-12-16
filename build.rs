//! Smíðaskrifta: ef Rýnir er opinn á meðan forritið er smíðað aftur læsir Windows
//! skránni target\<snið>\rynir-desktop.exe og cargo getur ekki skipt henni út
//! ("Access is denied"). Windows leyfir þó að endurnefna forrit í gangi, svo hér er
//! gamla skráin færð til hliðar áður en cargo skrifar nýju útgáfuna.
//! Gamlar hliðarskrár sem eru ekki lengur í notkun eru hreinsaðar burt.

use std::path::PathBuf;

fn main() {
    // Útgáfunúmerið úr GitHub-útgáfunni (APP_VERSION) fer inn í forritið („Leita að uppfærslum“).
    println!("cargo:rerun-if-env-changed=APP_VERSION");
    // Keyra þessa skriftu í hvert sinn sem kóðinn breytist (annars keyrir cargo hana bara þegar
    // APP_VERSION breytist, og þá virkar ekki að færa læsta forritsskrá til hliðar hér að neðan).
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    // Lógóið sem tákn forritsins (Explorer, „Opna með“, verkstika) og nafn/útgáfa í eiginleikum.
    println!("cargo:rerun-if-changed=packaging/rynir.ico");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("packaging/rynir.ico");
    res.set("FileDescription", "ReelNotes");
    res.set("ProductName", "ReelNotes");
    res.set("CompanyName", "ReelNotes");
    if let Err(e) = res.compile() {
        println!("cargo:warning=Gat ekki sett táknið inn í forritið: {e}");
    }
    // OUT_DIR = target\<snið>\build\<pakki>[-<hash>|\<hash>]\out  →  target\<snið>
    // (dýptin er misjöfn eftir útgáfum cargo, svo leitað er að möppunni „build“).
    let Some(profile_dir) = std::env::var_os("OUT_DIR").map(PathBuf::from).and_then(|p| {
        p.ancestors()
            .find(|a| a.file_name().map(|n| n == "build").unwrap_or(false))
            .and_then(|b| b.parent())
            .map(|d| d.to_path_buf())
    }) else {
        return;
    };
    let name = std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "rynir-desktop".into());
    let exe = profile_dir.join(format!("{name}.exe"));

    // Hreinsa eldri hliðarskrár (þær sem eru enn í gangi standa eftir).
    if let Ok(entries) = std::fs::read_dir(&profile_dir) {
        for e in entries.flatten() {
            let file = e.file_name().to_string_lossy().to_string();
            if file.starts_with(&format!("{name}.old-")) && file.ends_with(".exe") {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    if !exe.exists() {
        return;
    }
    // Ef skráin er ekki læst er ekkert að gera; cargo skiptir henni sjálft út.
    if std::fs::OpenOptions::new().write(true).open(&exe).is_ok() {
        return;
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let aside = profile_dir.join(format!("{name}.old-{stamp}.exe"));
    match std::fs::rename(&exe, &aside) {
        Ok(()) => println!(
            "cargo:warning=Rýnir var opinn; gamla útgáfan var færð í {}",
            aside.display()
        ),
        Err(e) => println!("cargo:warning=Gat ekki fært læsta skrá {}: {e}", exe.display()),
    }
}
