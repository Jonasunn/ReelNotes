//! Teiknar tákn ReelNotes (lógóið úr Themes/Reelnotes icon.svg) í hvaða stærð sem er.
//!   cargo run --release --example make_icon -- <stærð> <skrá.png>   (Mac, build-mac.sh)
//!   cargo run --release --example make_icon -- ico <skrá.ico>       (Windows: packaging/rynir.ico)

#[path = "../src/logo.rs"]
#[allow(dead_code)]
mod logo;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s == "ico").unwrap_or(false) {
        let out = args.get(2).cloned().unwrap_or_else(|| "rynir.ico".into());
        let frames: Vec<image::codecs::ico::IcoFrame> = [16u32, 20, 24, 32, 40, 48, 64, 96, 128, 256]
            .iter()
            .map(|&s| image::codecs::ico::IcoFrame::as_png(&logo::render(s, 0.0), s, s, image::ExtendedColorType::Rgba8).expect("ico frame"))
            .collect();
        let f = std::fs::File::create(&out).expect("create ico");
        image::codecs::ico::IcoEncoder::new(f).encode_images(&frames).expect("write ico");
        println!("{out}");
        return;
    }
    let size: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let out = args.get(2).cloned().unwrap_or_else(|| "icon.png".into());
    // macOS-tákn: myndflöturinn er um 80 % af striganum
    let rgba = logo::render(size, 0.098);
    image::save_buffer(&out, &rgba, size, size, image::ExtendedColorType::Rgba8).expect("save png");
}
