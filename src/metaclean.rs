//! „Fjarlægja lýsigögn“ (eins og Myndahreinsir): ný mynd er skrifuð úr mynddílunum einum, svo
//! C2PA-, XMP-, EXIF/GPS- og gervigreindarlýsigögn fylgja ekki með. Innbyggðu litasniði er
//! umbreytt í sRGB, snúningur úr EXIF er settur á dílana sjálfa (annars snerist myndin þegar
//! EXIF hverfur), og útkoman er sannreynd. Frumritið er óbreytt: afritið fær sama nafn og
//! sama snið í möppunni „Hreinsað“ við hlið þess. JPEG er vistað með gæðum 95, WebP án taps.

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::path::{Path, PathBuf};

/// Myndasnið sem hægt er að hreinsa (og gera athugasemdir við).
pub const IMAGE_EXTENSIONS: [&str; 7] = ["jpg", "jpeg", "png", "webp", "tif", "tiff", "bmp"];

/// Nafn möppunnar sem hreinsuð afrit fara í (við hlið frumritsins).
pub const OUT_FOLDER: &str = "Hreinsað";

pub fn is_image(p: &Path) -> bool {
    p.extension().map(|e| IMAGE_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

/// Hvert hreinsaða afritið fer.
pub fn out_path(src: &Path) -> Option<PathBuf> {
    Some(src.parent()?.join(OUT_FOLDER).join(src.file_name()?))
}

/// Hreinsar eina mynd í „Hreinsað“ við hlið hennar og skilar slóð afritsins.
pub fn clean(src: &Path) -> Result<PathBuf, String> {
    let out = out_path(src).ok_or_else(|| crate::i18n::t("Ógild slóð.", "Invalid path.").to_string())?;
    clean_to(src, &out)?;
    Ok(out)
}

fn tr(is: &'static str, en: &'static str) -> String {
    crate::i18n::t(is, en).to_string()
}

pub fn clean_to(src: &Path, out: &Path) -> Result<(), String> {
    if !is_image(src) {
        return Err(tr("Þetta snið er ekki stutt (JPEG, PNG, WebP, TIFF og BMP).", "This format isn't supported (JPEG, PNG, WebP, TIFF and BMP)."));
    }
    if out.exists() {
        return Err(crate::tf!(
            "{} er þegar til í möppunni „{}“ og var ekki breytt.",
            "{} already exists in the “{}” folder and was not changed.",
            out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
            OUT_FOLDER
        ));
    }
    let reader = ImageReader::open(src).map_err(|e| e.to_string())?.with_guessed_format().map_err(|e| e.to_string())?;
    let format = reader.format().ok_or_else(|| tr("Óþekkt myndasnið.", "Unknown image format."))?;
    let mut dec = reader.into_decoder().map_err(|e| e.to_string())?;
    let icc = dec.icc_profile().ok().flatten();
    let orientation = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
    let high_depth = matches!(dec.color_type(), image::ColorType::L16 | image::ColorType::La16 | image::ColorType::Rgb16 | image::ColorType::Rgba16 | image::ColorType::Rgb32F | image::ColorType::Rgba32F);
    if high_depth {
        return Err(tr("Myndir með mikilli bitadýpt (16/32 bita) eru ekki studdar.", "High bit depth images (16/32 bit) aren't supported."));
    }
    let mut img = DynamicImage::from_decoder(dec).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    let img = to_srgb(img, icc.as_deref());

    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    // skrifað í bráðabirgðaskrá fyrst, svo hálfskrifuð mynd verði aldrei eftir
    let tmp = out.with_extension(format!("{}.tmp", out.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()));
    let write = || -> Result<(), String> {
        let f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut w = std::io::BufWriter::new(f);
        match format {
            ImageFormat::Jpeg => {
                let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, 95);
                img.to_rgb8().write_with_encoder(enc).map_err(|e| e.to_string())?;
            }
            ImageFormat::WebP => {
                let enc = image::codecs::webp::WebPEncoder::new_lossless(&mut w);
                if img.color().has_alpha() {
                    img.to_rgba8().write_with_encoder(enc).map_err(|e| e.to_string())?;
                } else {
                    img.to_rgb8().write_with_encoder(enc).map_err(|e| e.to_string())?;
                }
            }
            ImageFormat::Png | ImageFormat::Tiff | ImageFormat::Bmp => {
                img.write_to(&mut w, format).map_err(|e| e.to_string())?;
            }
            _ => return Err(tr("Þetta snið er ekki stutt.", "This format isn't supported.")),
        }
        use std::io::Write;
        w.flush().map_err(|e| e.to_string())
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    // sannreyna: sama stærð, engin EXIF eða litasnið eftir
    let check = verify(&tmp, format, img.width(), img.height());
    if let Err(e) = check {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    std::fs::rename(&tmp, out).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

fn verify(p: &Path, format: ImageFormat, w: u32, h: u32) -> Result<(), String> {
    let r = ImageReader::open(p).map_err(|e| e.to_string())?;
    let mut r = r;
    r.set_format(format);
    let mut dec = r.into_decoder().map_err(|e| e.to_string())?;
    let (dw, dh) = dec.dimensions();
    let exif = dec.exif_metadata().ok().flatten();
    let icc = dec.icc_profile().ok().flatten();
    if (dw, dh) != (w, h) || exif.is_some() || icc.is_some() {
        return Err(crate::i18n::t("Hreinsaða myndin stóðst ekki skoðun.", "The cleaned image failed the check.").to_string());
    }
    Ok(())
}

/// Umbreytir myndinni í sRGB eftir innbyggða litasniðinu (ef það er til og er ekki þegar sRGB).
fn to_srgb(img: DynamicImage, icc: Option<&[u8]>) -> DynamicImage {
    let Some(icc) = icc else { return img };
    let Ok(src) = moxcms::ColorProfile::new_from_slice(icc) else { return img };
    let dst = moxcms::ColorProfile::new_srgb();
    let alpha = img.color().has_alpha();
    let layout = if alpha { moxcms::Layout::Rgba } else { moxcms::Layout::Rgb };
    let Ok(t) = src.create_transform_8bit(layout, &dst, layout, moxcms::TransformOptions::default()) else { return img };
    if alpha {
        let mut buf = img.to_rgba8();
        let src_px = buf.as_raw().clone();
        if t.transform(&src_px, &mut buf).is_ok() {
            return DynamicImage::ImageRgba8(buf);
        }
    } else {
        let mut buf = img.to_rgb8();
        let src_px = buf.as_raw().clone();
        if t.transform(&src_px, &mut buf).is_ok() {
            return DynamicImage::ImageRgb8(buf);
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    /// JPEG með EXIF-blokk (GPS-texta) og snúningi 6 (90° réttsælis).
    fn jpeg_with_exif(path: &Path) {
        let img = image::RgbImage::from_fn(40, 20, |x, _| if x < 20 { image::Rgb([255, 0, 0]) } else { image::Rgb([0, 0, 255]) });
        let mut jpg = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 90).encode_image(&img).unwrap();
        // EXIF (big-endian TIFF) með Orientation = 6 og ImageDescription "GPS 64.1N"
        let mut tiff: Vec<u8> = b"MM\x00\x2a\x00\x00\x00\x08".to_vec();
        tiff.extend([0x00, 0x02]); // 2 færslur
        tiff.extend([0x01, 0x12, 0x00, 0x03, 0x00, 0x00, 0x00, 0x01, 0x00, 0x06, 0x00, 0x00]);
        let desc = b"GPS 64.1N\x00";
        let off = 8 + 2 + 12 * 2 + 4;
        tiff.extend([0x01, 0x0e, 0x00, 0x02, 0x00, 0x00, 0x00, desc.len() as u8]);
        tiff.extend((off as u32).to_be_bytes());
        tiff.extend([0, 0, 0, 0]);
        tiff.extend(desc);
        let mut app1 = b"Exif\x00\x00".to_vec();
        app1.extend(&tiff);
        let len = (app1.len() + 2) as u16;
        let mut out = jpg[..2].to_vec();
        out.extend([0xFF, 0xE1]);
        out.extend(len.to_be_bytes());
        out.extend(&app1);
        out.extend(&jpg[2..]);
        std::fs::write(path, out).unwrap();
    }

    #[test]
    fn jpeg_metadata_is_removed_and_rotation_kept() {
        let dir = std::env::temp_dir().join(format!("reelnotes_clean_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("mynd með bili.jpg");
        jpeg_with_exif(&src);
        let before = std::fs::read(&src).unwrap();
        assert!(before.windows(9).any(|w| w == b"GPS 64.1N"));
        let out = clean(&src).unwrap();
        assert_eq!(out, dir.join(OUT_FOLDER).join("mynd með bili.jpg"));
        let after = std::fs::read(&out).unwrap();
        assert!(!after.windows(4).any(|w| w == b"Exif"), "EXIF left in the copy");
        assert!(!after.windows(9).any(|w| w == b"GPS 64.1N"));
        // snúið 90°: 40×20 verður 20×40, og frumritið er óbreytt
        let img = image::open(&out).unwrap();
        assert_eq!((img.width(), img.height()), (20, 40));
        assert_eq!(std::fs::read(&src).unwrap(), before);
        // aftur: afritið er til, því er ekki breytt
        assert!(clean(&src).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn png_keeps_format_and_pixels() {
        let dir = std::env::temp_dir().join(format!("reelnotes_clean_png_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("a.png");
        let img = image::RgbaImage::from_fn(8, 8, |x, y| image::Rgba([x as u8 * 30, y as u8 * 30, 7, 200]));
        img.save(&src).unwrap();
        let out = clean(&src).unwrap();
        let back = image::open(&out).unwrap().to_rgba8();
        assert_eq!(back, img);
        assert_eq!(image::ImageFormat::from_path(&out).unwrap(), image::ImageFormat::Png);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
