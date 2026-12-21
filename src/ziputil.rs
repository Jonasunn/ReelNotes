//! Zip-skrár: „Gera zip-skrá“ úr völdum skrám og möppum, afpökkun, og verkefni með skrám
//! (.meditz = zip með verkefnisskránni og öllum skránum á tímalínunni).
//!
//! Myndbönd, myndir og hljóð eru þegar þjöppuð, svo þau eru geymd óbreytt í zip-skránni
//! (miklu fljótlegra); annað er þjappað.

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::path::{Component, Path, PathBuf};
use zip::write::SimpleFileOptions;
use zip::CompressionMethod;

/// Ending verkefnis með skrám.
pub const BUNDLE_EXT: &str = "meditz";

/// Skráargerðir sem eru þegar þjappaðar (geymdar óbreyttar í zip).
fn already_compressed(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(
        e.as_str(),
        "mp4" | "mov" | "m4v" | "mkv" | "avi" | "webm" | "wmv" | "mpg" | "mpeg" | "mxf" | "mts" | "m2ts" | "flv"
            | "jpg" | "jpeg" | "png" | "webp" | "gif" | "heic" | "tif" | "tiff"
            | "mp3" | "m4a" | "aac" | "ogg" | "opus" | "flac"
            | "zip" | "meditz" | "7z" | "rar" | "gz"
    )
}

fn options_for(p: &Path) -> SimpleFileOptions {
    let o = SimpleFileOptions::default().large_file(true);
    if already_compressed(p) {
        o.compression_method(CompressionMethod::Stored)
    } else {
        o.compression_method(CompressionMethod::Deflated)
    }
}

/// Nafn sem er ekki til: `dir/stem.ext`, svo `dir/stem (2).ext` …
pub fn unique(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let dot = if ext.is_empty() { String::new() } else { format!(".{ext}") };
    let first = dir.join(format!("{stem}{dot}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem} ({n}){dot}"))).find(|p| !p.exists()).unwrap()
}

/// Slóð innan zip-skrárinnar (alltaf með „/“).
fn zip_name(rel: &Path) -> String {
    rel.components().filter_map(|c| match c {
        Component::Normal(s) => Some(s.to_string_lossy().to_string()),
        _ => None,
    }).collect::<Vec<_>>().join("/")
}

fn add_file(zw: &mut zip::ZipWriter<BufWriter<File>>, src: &Path, name: &str) -> Result<(), String> {
    zw.start_file(name, options_for(src)).map_err(|e| e.to_string())?;
    let mut f = BufReader::new(File::open(src).map_err(|e| format!("{}: {e}", src.display()))?);
    std::io::copy(&mut f, zw).map_err(|e| format!("{}: {e}", src.display()))?;
    Ok(())
}

fn add_dir(zw: &mut zip::ZipWriter<BufWriter<File>>, dir: &Path, base: &Path, count: &mut usize) -> Result<(), String> {
    let rel = dir.strip_prefix(base).unwrap_or(dir);
    zw.add_directory(format!("{}/", zip_name(rel)), SimpleFileOptions::default()).map_err(|e| e.to_string())?;
    let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        if p.is_dir() {
            add_dir(zw, &p, base, count)?;
        } else {
            add_file(zw, &p, &zip_name(p.strip_prefix(base).unwrap_or(&p)))?;
            *count += 1;
        }
    }
    Ok(())
}

/// Býr til zip-skrána `out` úr skránum og möppunum (möppur með öllu innihaldi). Slóðirnar
/// inni í zip-skránni eru miðaðar við `base` (mappan sem þær eru í). Skilar fjölda skráa.
pub fn make_zip(items: &[PathBuf], base: &Path, out: &Path) -> Result<usize, String> {
    let tmp = out.with_extension("zip.part");
    let r = (|| {
        let mut zw = zip::ZipWriter::new(BufWriter::new(File::create(&tmp).map_err(|e| e.to_string())?));
        let mut count = 0;
        for p in items {
            if p == out {
                continue;
            }
            if p.is_dir() {
                add_dir(&mut zw, p, base, &mut count)?;
            } else {
                let name = p.strip_prefix(base).map(zip_name).unwrap_or_else(|_| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
                add_file(&mut zw, p, &name)?;
                count += 1;
            }
        }
        zw.finish().map_err(|e| e.to_string())?;
        Ok(count)
    })();
    match r {
        Ok(n) => {
            std::fs::rename(&tmp, out).map_err(|e| e.to_string())?;
            Ok(n)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Afpakkar zip-skrána í möppuna `dest`. Slóðir sem myndu lenda utan hennar („../“) eru
/// hunsaðar. Skilar fjölda skráa.
pub fn extract(zipfile: &Path, dest: &Path) -> Result<usize, String> {
    let f = File::open(zipfile).map_err(|e| e.to_string())?;
    let mut za = zip::ZipArchive::new(BufReader::new(f)).map_err(|e| crate::tf!("Ekki gild zip-skrá ({e})", "Not a valid zip file ({e})"))?;
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let mut count = 0;
    for i in 0..za.len() {
        let mut entry = za.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { continue };
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(d) = out.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let mut w = BufWriter::new(File::create(&out).map_err(|e| format!("{}: {e}", out.display()))?);
        std::io::copy(&mut entry, &mut w).map_err(|e| format!("{}: {e}", out.display()))?;
        drop(w);
        // Mac/Linux: programs in the zip stay programs (e.g. a plugin's helper)
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode().filter(|m| m & 0o111 != 0) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode & 0o777));
        }
        count += 1;
    }
    Ok(count)
}

/// Verkefni með skrám: verkefnisskráin (`project.rnedit`) og skrárnar undir `media/`.
/// `files` = (skráin á diskinum, nafnið undir media/).
pub fn write_bundle(project_json: &str, project_name: &str, files: &[(PathBuf, String)], out: &Path) -> Result<(), String> {
    let tmp = out.with_extension(format!("{BUNDLE_EXT}.part"));
    let r = (|| {
        let mut zw = zip::ZipWriter::new(BufWriter::new(File::create(&tmp).map_err(|e| e.to_string())?));
        zw.start_file(format!("{project_name}.{}", crate::cutline::app::PROJECT_EXT), SimpleFileOptions::default().compression_method(CompressionMethod::Deflated))
            .map_err(|e| e.to_string())?;
        std::io::Write::write_all(&mut zw, project_json.as_bytes()).map_err(|e| e.to_string())?;
        for (src, name) in files {
            add_file(&mut zw, src, &format!("media/{name}"))?;
        }
        zw.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();
    match r {
        Ok(()) => {
            let _ = std::fs::remove_file(out);
            std::fs::rename(&tmp, out).map_err(|e| e.to_string())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Afpakkar verkefni með skrám í nýja möppu við hlið þess og skilar verkefnisskránni.
pub fn open_bundle(bundle: &Path) -> Result<PathBuf, String> {
    let dir = bundle.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = bundle.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "project".into());
    let dest = unique(&dir, &stem, "");
    extract(bundle, &dest)?;
    std::fs::read_dir(&dest)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().map(|e| e == crate::cutline::app::PROJECT_EXT || e == "cutline").unwrap_or(false))
        .ok_or_else(|| crate::i18n::t("Engin verkefnisskrá fannst í skránni.", "No project file was found inside.").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_and_unzip_folders_and_files() {
        let root = std::env::temp_dir().join(format!("rn-zip-test-{}", std::process::id()));
        let src = root.join("src");
        std::fs::create_dir_all(src.join("Klippur").join("djúpt")).unwrap();
        std::fs::write(src.join("a.mp4"), vec![7u8; 5000]).unwrap();
        std::fs::write(src.join("notes.txt"), "halló").unwrap();
        std::fs::write(src.join("Klippur").join("djúpt").join("b.mov"), b"bbb").unwrap();
        let out = src.join("safn.zip");
        let n = make_zip(&[src.join("a.mp4"), src.join("notes.txt"), src.join("Klippur")], &src, &out).unwrap();
        assert_eq!(n, 3);
        let dest = root.join("ut");
        assert_eq!(extract(&out, &dest).unwrap(), 3);
        assert_eq!(std::fs::read(dest.join("a.mp4")).unwrap(), vec![7u8; 5000]);
        assert_eq!(std::fs::read_to_string(dest.join("notes.txt")).unwrap(), "halló");
        assert_eq!(std::fs::read(dest.join("Klippur").join("djúpt").join("b.mov")).unwrap(), b"bbb");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn bundle_round_trip() {
        let root = std::env::temp_dir().join(format!("rn-bundle-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let clip = root.join("klippa.mp4");
        std::fs::write(&clip, b"video").unwrap();
        let out = root.join("Verkefni.meditz");
        write_bundle("{}", "Verkefni", &[(clip, "klippa.mp4".into())], &out).unwrap();
        let proj = open_bundle(&out).unwrap();
        assert!(proj.ends_with("Verkefni.rnedit"), "{proj:?}");
        assert_eq!(std::fs::read(proj.parent().unwrap().join("media").join("klippa.mp4")).unwrap(), b"video");
        let _ = std::fs::remove_dir_all(&root);
    }
}
