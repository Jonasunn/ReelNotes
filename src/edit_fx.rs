//! Litastilling, litasíur og millifærslur fyrir klippiflipann.
//!
//! Sama reikniregla er notuð í forskoðuninni (á pixlum rammans) og í útflutningnum
//! (ffmpeg-síurnar `eq` og `colorchannelmixer`), svo útkoman líti eins út.

use crate::i18n::t;
use serde::{Deserialize, Serialize};

/// Litastilling klippu; hver sleði frá −50 til +50 (0 = óbreytt).
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Default, Debug)]
#[serde(default)]
pub struct Adjust {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub warmth: f32,
}

impl Adjust {
    pub fn is_neutral(&self) -> bool {
        self.brightness == 0.0 && self.contrast == 0.0 && self.saturation == 0.0 && self.warmth == 0.0
    }
    fn plus(self, o: Adjust, k: f32) -> Adjust {
        let c = |a: f32, b: f32| (a + b * k).clamp(-50.0, 50.0);
        Adjust {
            brightness: c(self.brightness, o.brightness),
            contrast: c(self.contrast, o.contrast),
            saturation: c(self.saturation, o.saturation),
            warmth: c(self.warmth, o.warmth),
        }
    }
    /// (birta +, birtuskil ×, mettun ×, hlýja ±) – notað bæði í forskoðun og útflutningi.
    pub fn factors(&self) -> (f32, f32, f32, f32) {
        (self.brightness / 50.0 * 0.2, 1.0 + self.contrast / 50.0 * 0.5, 1.0 + self.saturation / 50.0, self.warmth / 50.0 * 0.12)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum Look {
    Vivid,
    Warm,
    Cool,
    Mono,
    Faded,
    Noir,
}

impl Look {
    pub const ALL: [Look; 6] = [Look::Vivid, Look::Warm, Look::Cool, Look::Mono, Look::Faded, Look::Noir];
    pub fn name(self) -> &'static str {
        match self {
            Look::Vivid => t("Líflegt", "Vivid"),
            Look::Warm => t("Hlýtt", "Warm"),
            Look::Cool => t("Svalt", "Cool"),
            Look::Mono => t("Svarthvítt", "B&W"),
            Look::Faded => t("Fölt", "Faded"),
            Look::Noir => t("Dimmt", "Noir"),
        }
    }
    fn adjust(self) -> Adjust {
        let a = |brightness, contrast, saturation, warmth| Adjust { brightness, contrast, saturation, warmth };
        match self {
            Look::Vivid => a(3.0, 10.0, 35.0, 4.0),
            Look::Warm => a(4.0, 2.0, 10.0, 35.0),
            Look::Cool => a(0.0, 6.0, -5.0, -35.0),
            Look::Mono => a(0.0, 8.0, -50.0, 0.0),
            Look::Faded => a(12.0, -28.0, -20.0, 5.0),
            Look::Noir => a(-8.0, 32.0, -50.0, -5.0),
        }
    }
}

/// Litasía með styrk 0–100 %.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct LookSel {
    pub look: Look,
    pub strength: f32,
}

/// Endanleg litastilling klippu: eigin sleðar + sía.
pub fn effective(adj: Adjust, look: Option<LookSel>) -> Adjust {
    match look {
        Some(l) => adj.plus(l.look.adjust(), l.strength / 100.0),
        None => adj,
    }
}

/// Breytir RGBA-pixlum á staðnum (forskoðun).
pub fn apply_rgba(px: &mut [u8], a: Adjust) {
    if a.is_neutral() {
        return;
    }
    let (br, co, sa, wa) = a.factors();
    let lut: Vec<f32> = (0..256).map(|v| ((v as f32 / 255.0 - 0.5) * co + 0.5 + br)).collect();
    for p in px.chunks_exact_mut(4) {
        let (mut r, mut g, mut b) = (lut[p[0] as usize], lut[p[1] as usize], lut[p[2] as usize]);
        let l = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        r = l + (r - l) * sa;
        g = l + (g - l) * sa;
        b = l + (b - l) * sa;
        r *= 1.0 + wa;
        b *= 1.0 - wa;
        p[0] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
        p[1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
        p[2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
}

/// ffmpeg-sía fyrir sömu litastillingu (tóm ef óbreytt). Byrjar á kommu.
pub fn ffmpeg_filter(a: Adjust) -> String {
    if a.is_neutral() {
        return String::new();
    }
    let (br, co, sa, wa) = a.factors();
    let mut s = format!(",eq=brightness={br:.4}:contrast={co:.4}:saturation={sa:.4}");
    if wa != 0.0 {
        s += &format!(",colorchannelmixer=rr={:.4}:bb={:.4}", 1.0 + wa, 1.0 - wa);
    }
    s
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum TransKind {
    Dissolve,
    Black,
    Wipe,
    Slide,
}

impl TransKind {
    pub const ALL: [TransKind; 4] = [TransKind::Dissolve, TransKind::Black, TransKind::Wipe, TransKind::Slide];
    pub fn name(self) -> &'static str {
        match self {
            TransKind::Dissolve => t("Blöndun", "Dissolve"),
            TransKind::Black => t("Gegnum svart", "Through black"),
            TransKind::Wipe => t("Þurrka", "Wipe"),
            TransKind::Slide => t("Renna", "Slide"),
        }
    }
    /// Nafn í ffmpeg-síunni `xfade`.
    pub fn xfade(self) -> &'static str {
        match self {
            TransKind::Dissolve => "fade",
            TransKind::Black => "fadeblack",
            TransKind::Wipe => "wipeleft",
            TransKind::Slide => "slideleft",
        }
    }
}

/// Millifærsla inn í klippu (frá þeirri á undan). Fyrri klippan heldur síðasta rammanum
/// á meðan, svo heildarlengdin breytist ekki.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct Trans {
    pub kind: TransKind,
    pub dur: f64,
}

pub const TRANS_DEFAULT: f64 = 0.5;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_adjust_changes_nothing() {
        let mut px = vec![10, 128, 250, 255];
        apply_rgba(&mut px, Adjust::default());
        assert_eq!(px, vec![10, 128, 250, 255]);
        assert_eq!(ffmpeg_filter(Adjust::default()), "");
    }

    #[test]
    fn mono_look_removes_colour() {
        let mut px = vec![200, 40, 40, 255];
        apply_rgba(&mut px, effective(Adjust::default(), Some(LookSel { look: Look::Mono, strength: 100.0 })));
        assert!((px[0] as i32 - px[1] as i32).abs() <= 2 && (px[1] as i32 - px[2] as i32).abs() <= 2);
    }
}
