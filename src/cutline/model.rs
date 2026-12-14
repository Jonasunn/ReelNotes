//! The project: media, tracks and clips, plus the editing rules.
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use crate::cutline::tt::tt;

/// Smallest clip length (one frame at 30 fps).
pub const MIN_CLIP: f64 = 1.0 / 30.0;
/// Default length of a photo placed on the timeline (en.po "photo_shown_3_seconds").
pub const PHOTO_DEFAULT: f64 = 3.0;
/// Default length of text, stickers and effects (estimated).
pub const ITEM_DEFAULT: f64 = 3.0;
/// Default freeze-frame length (estimated).
pub const FREEZE_DEFAULT: f64 = 3.0;
/// Default transition length (estimated).
pub const TRANSITION_DEFAULT: f64 = 0.5;
/// Speed limits (0.1x from en.po "pc_slow_0.1x"; 100x estimated).
pub const SPEED_MIN: f64 = 0.1;
pub const SPEED_MAX: f64 = 100.0;
/// Volume limits in dB (step 0.1 dB from en.po "volume_plus_db"; range estimated).
pub const VOLUME_MIN_DB: f32 = -60.0;
pub const VOLUME_MAX_DB: f32 = 20.0;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum MediaKind {
    Video,
    Image,
    Audio,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Media {
    pub id: u64,
    pub name: String,
    pub path: Option<PathBuf>,
    /// The file's place relative to the saved project file ("../Klippur/a.mp4"), so a project
    /// saved on the shared server opens on every computer, Windows or Mac.
    #[serde(default)]
    pub rel: Option<String>,
    /// Built-in sample picture (generated, no file).
    pub sample: Option<u8>,
    pub kind: MediaKind,
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum TrackKind {
    Main,
    Overlay,
    Text,
    Sticker,
    Effect,
    Audio,
}

impl TrackKind {
    pub fn label(self) -> &'static str {
        match self {
            TrackKind::Main => tt("Main"),
            TrackKind::Overlay => tt("Overlay"),
            TrackKind::Text => tt("Text"),
            TrackKind::Sticker => tt("Sticker"),
            TrackKind::Effect => tt("Effect"),
            TrackKind::Audio => tt("Audio"),
        }
    }
    pub fn is_visual_media(self) -> bool {
        matches!(self, TrackKind::Main | TrackKind::Overlay)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Transform {
    /// 1.0 = fit inside the canvas.
    pub scale: f32,
    /// Offset from the centre in canvas widths / heights.
    pub x: f32,
    pub y: f32,
    pub rotation: f32,
    pub opacity: f32,
    pub mirror: bool,
    /// Extra width / height stretch from dragging a corner without Shift.
    #[serde(default = "one")]
    pub sx: f32,
    #[serde(default = "one")]
    pub sy: f32,
}

fn one() -> f32 {
    1.0
}

impl Default for Transform {
    fn default() -> Self {
        Transform { scale: 1.0, x: 0.0, y: 0.0, rotation: 0.0, opacity: 1.0, mirror: false, sx: 1.0, sy: 1.0 }
    }
}

/// Colour adjustment, each slider -50..50.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Default, Debug)]
pub struct Adjust {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub temperature: f32,
}

impl Adjust {
    pub fn is_neutral(&self) -> bool {
        self.brightness == 0.0 && self.contrast == 0.0 && self.saturation == 0.0 && self.temperature == 0.0
    }
    pub fn add(self, o: Adjust, k: f32) -> Adjust {
        Adjust {
            brightness: (self.brightness + o.brightness * k).clamp(-50.0, 50.0),
            contrast: (self.contrast + o.contrast * k).clamp(-50.0, 50.0),
            saturation: (self.saturation + o.saturation * k).clamp(-50.0, 50.0),
            temperature: (self.temperature + o.temperature * k).clamp(-50.0, 50.0),
        }
    }
    /// Values handed to both the preview and the export.
    pub fn factors(&self) -> AdjustFactors {
        AdjustFactors {
            brightness: self.brightness / 50.0 * 0.2,
            contrast: 1.0 + self.contrast / 50.0 * 0.5,
            saturation: 1.0 + self.saturation / 50.0,
            warm: self.temperature / 50.0 * 0.12,
        }
    }
}

pub struct AdjustFactors {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub warm: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum FilterKind {
    Vivid,
    Warm,
    Cool,
    Mono,
    Fade,
    Noir,
}

impl FilterKind {
    pub const ALL: [FilterKind; 6] =
        [FilterKind::Vivid, FilterKind::Warm, FilterKind::Cool, FilterKind::Mono, FilterKind::Fade, FilterKind::Noir];
    pub fn name(self) -> &'static str {
        match self {
            FilterKind::Vivid => tt("Vivid"),
            FilterKind::Warm => tt("Warm"),
            FilterKind::Cool => tt("Cool"),
            FilterKind::Mono => tt("Mono"),
            FilterKind::Fade => tt("Fade"),
            FilterKind::Noir => tt("Noir"),
        }
    }
    pub fn adjust(self) -> Adjust {
        let a = |b, c, s, t| Adjust { brightness: b, contrast: c, saturation: s, temperature: t };
        match self {
            FilterKind::Vivid => a(2.0, 12.0, 30.0, 0.0),
            FilterKind::Warm => a(3.0, 0.0, 8.0, 30.0),
            FilterKind::Cool => a(0.0, 4.0, 0.0, -30.0),
            FilterKind::Mono => a(0.0, 6.0, -50.0, 0.0),
            FilterKind::Fade => a(10.0, -25.0, -15.0, 0.0),
            FilterKind::Noir => a(-6.0, 30.0, -50.0, 0.0),
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct FilterSel {
    pub kind: FilterKind,
    /// 0..100
    pub intensity: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum TransitionKind {
    Dissolve,
    BlackFade,
}

impl TransitionKind {
    pub fn name(self) -> &'static str {
        match self {
            TransitionKind::Dissolve => tt("Dissolve"),
            TransitionKind::BlackFade => tt("Black fade"),
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct Transition {
    pub kind: TransitionKind,
    pub duration: f64,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Hash)]
pub enum StickerShape {
    Heart,
    Star,
    Circle,
    Arrow,
    Sparkle,
    Burst,
}

impl StickerShape {
    pub const ALL: [StickerShape; 6] = [
        StickerShape::Heart,
        StickerShape::Star,
        StickerShape::Circle,
        StickerShape::Arrow,
        StickerShape::Sparkle,
        StickerShape::Burst,
    ];
    pub fn name(self) -> &'static str {
        match self {
            StickerShape::Heart => tt("Heart"),
            StickerShape::Star => tt("Star"),
            StickerShape::Circle => tt("Dot"),
            StickerShape::Arrow => tt("Arrow"),
            StickerShape::Sparkle => tt("Sparkle"),
            StickerShape::Burst => tt("Burst"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum EffectKind {
    Vignette,
    Flash,
    Mono,
}

impl EffectKind {
    pub const ALL: [EffectKind; 3] = [EffectKind::Vignette, EffectKind::Flash, EffectKind::Mono];
    pub fn name(self) -> &'static str {
        match self {
            EffectKind::Vignette => tt("Vignette"),
            EffectKind::Flash => tt("Flash"),
            EffectKind::Mono => tt("Black & white"),
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct TextStyle {
    pub text: String,
    /// Font size; 15 is the default size (px = size * canvas_height / 270).
    pub size: u32,
    pub color: [u8; 4],
    pub bold: bool,
    pub outline: bool,
    /// Font: a name from `raster::FONTS`, a path to a .ttf/.otf file, or empty for the default.
    #[serde(default)]
    pub font: String,
    /// Made by automatic captions (so all captions can be restyled or removed together).
    #[serde(default)]
    pub caption: bool,
    /// Dark box behind the text, for readable captions.
    #[serde(default)]
    pub background: bool,
    /// Word by word: a coloured box moves under the word that is being said.
    #[serde(default)]
    pub highlight: bool,
    #[serde(default = "default_highlight_color")]
    pub highlight_color: [u8; 4],
    /// Show the text in CAPITALS.
    #[serde(default)]
    pub uppercase: bool,
    /// When each word is said (from speech recognition), relative to the start of the clip.
    #[serde(default)]
    pub words: Vec<WordTime>,
    /// Which word to draw highlighted (set while drawing; never saved).
    #[serde(skip)]
    pub render_word: Option<usize>,
}

/// One spoken word of a caption, with its time in milliseconds from the start of the clip.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Hash, Debug)]
pub struct WordTime {
    pub text: String,
    pub start_ms: u32,
    pub end_ms: u32,
}

pub fn default_highlight_color() -> [u8; 4] {
    [229, 57, 79, 255]
}

impl Default for TextStyle {
    fn default() -> Self {
        TextStyle {
            text: tt("Default text").into(),
            size: 15,
            color: [255, 255, 255, 255],
            bold: false,
            outline: false,
            font: String::new(),
            caption: false,
            background: false,
            highlight: false,
            highlight_color: default_highlight_color(),
            uppercase: false,
            words: Vec::new(),
            render_word: None,
        }
    }
}

impl TextStyle {
    /// Start and end (seconds from the start of the clip) of each word shown. Uses the times
    /// from speech recognition when they match the text; if the text was rewritten, the words
    /// are spread over the clip in proportion to their length.
    pub fn word_times(&self, dur: f64) -> Vec<(f64, f64)> {
        let shown: Vec<&str> = self.text.split_whitespace().collect();
        if shown.is_empty() {
            return vec![];
        }
        let same = self.words.len() == shown.len() && self.words.iter().zip(&shown).all(|(w, s)| w.text.trim().to_lowercase() == s.to_lowercase());
        if same {
            return self.words.iter().map(|w| (w.start_ms as f64 / 1000.0, (w.end_ms as f64 / 1000.0).min(dur.max(0.0)))).collect();
        }
        let total: usize = shown.iter().map(|s| s.chars().count().max(1)).sum();
        let mut t = 0.0;
        shown
            .iter()
            .map(|s| {
                let d = dur * s.chars().count().max(1) as f64 / total as f64;
                let r = (t, t + d);
                t += d;
                r
            })
            .collect()
    }

    /// The word being said at `t` seconds into the clip (the first one before it starts).
    pub fn active_word(&self, t: f64, dur: f64) -> Option<usize> {
        let times = self.word_times(dur);
        if times.is_empty() {
            return None;
        }
        Some(times.iter().rposition(|(a, _)| *a <= t).unwrap_or(0))
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub enum Content {
    Media { media: u64 },
    Text(TextStyle),
    Sticker { shape: StickerShape, color: [u8; 4] },
    Effect { kind: EffectKind, intensity: f32 },
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Clip {
    pub id: u64,
    pub start: f64,
    /// Length on the timeline.
    pub dur: f64,
    pub content: Content,
    pub tf: Transform,
    pub speed: f64,
    /// Where the clip starts inside its source.
    pub src_in: f64,
    pub reverse: bool,
    /// Some(t) = this clip shows a still of the source at time t.
    pub freeze: Option<f64>,
    pub volume_db: f32,
    pub muted: bool,
    pub fade_in: f64,
    pub fade_out: f64,
    pub adjust: Adjust,
    pub filter: Option<FilterSel>,
    pub transition_in: Option<Transition>,
    /// Maski teiknaður með Bezier-penna; aðeins það sem er innan hans sést.
    #[serde(default)]
    pub mask: Option<Mask>,
    /// Hljóðrás skráarinnar sem er spiluð (`-map 0:a:N`); None = sjálfgefin rás.
    #[serde(default)]
    pub audio_stream: Option<usize>,
    /// Fylgir myndbandsklippu (texti eða auka hljóðrás úr henni): færist með henni.
    #[serde(default)]
    pub link: Option<Link>,
}

/// Tenging við klippuna sem þetta kom úr: hvaða klippa og hvar í upprunanum þetta byrjar.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct Link {
    pub parent: u64,
    /// Sekúndur í upprunaskránni þar sem þessi bútur byrjar.
    pub src: f64,
}

/// Einn punktur á maska. Allt í hnitum myndarinnar sjálfrar (0..1 yfir breidd og hæð,
/// eins og hún birtist, á undan snúningi), svo maskinn fylgir myndinni þegar hún er
/// færð, stækkuð eða snúið.
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct MaskPoint {
    pub p: [f32; 2],
    /// Handföng sem fjarlægð frá punktinum (0,0 = skarpt horn).
    pub h_in: [f32; 2],
    pub h_out: [f32; 2],
}

impl MaskPoint {
    pub fn corner(x: f32, y: f32) -> MaskPoint {
        MaskPoint { p: [x, y], h_in: [0.0, 0.0], h_out: [0.0, 0.0] }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Mask {
    pub points: Vec<MaskPoint>,
    /// Lokaður (smellt á fyrsta punktinn). Opinn maski hefur engin áhrif enn.
    pub closed: bool,
    /// Mjúk brún í dílum á 1080 díla hárri mynd.
    pub feather: f32,
    /// Snúa við: allt sést nema það sem er innan maskans.
    pub invert: bool,
    /// Samanburðarmaski: bein lína yfir myndina; klippan sést öðrum megin við hana og
    /// klippan fyrir neðan á tímalínunni hinum megin. `points` eru reiknaðir úr þessu.
    #[serde(default)]
    pub split: Option<Split>,
}

/// Lína samanburðarmaskans, í hnitum myndarinnar (0..1).
#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct Split {
    /// Punktur sem línan fer í gegnum.
    pub pos: [f32; 2],
    /// Halli í gráðum: 0 = lóðrétt lína (klippan sést hægra megin), 90 = lárétt.
    pub angle: f32,
}

impl Default for Mask {
    fn default() -> Self {
        Mask { points: vec![], closed: false, feather: 0.0, invert: false, split: None }
    }
}

impl Mask {
    /// Hefur maskinn áhrif á myndina?
    pub fn active(&self) -> bool {
        self.closed && self.points.len() >= 3
    }
    pub fn rectangle() -> Mask {
        let (a, b) = (0.15, 0.85);
        Mask { points: vec![MaskPoint::corner(a, a), MaskPoint::corner(b, a), MaskPoint::corner(b, b), MaskPoint::corner(a, b)], closed: true, ..Default::default() }
    }
    pub fn ellipse() -> Mask {
        let r = 0.35;
        let k = r * 0.552_284_8;
        let pts = vec![
            MaskPoint { p: [0.5 + r, 0.5], h_in: [0.0, -k], h_out: [0.0, k] },
            MaskPoint { p: [0.5, 0.5 + r], h_in: [k, 0.0], h_out: [-k, 0.0] },
            MaskPoint { p: [0.5 - r, 0.5], h_in: [0.0, k], h_out: [0.0, -k] },
            MaskPoint { p: [0.5, 0.5 - r], h_in: [-k, 0.0], h_out: [k, 0.0] },
        ];
        Mask { points: pts, closed: true, ..Default::default() }
    }
    /// Samanburðarmaski: lóðrétt lína fyrir miðju, klippan sést hægra megin.
    pub fn split() -> Mask {
        let mut m = Mask { split: Some(Split { pos: [0.5, 0.5], angle: 0.0 }), ..Default::default() };
        m.sync_split();
        m
    }
    /// Stefna línunnar og þverstefnan (sú hlið sem sést) fyrir samanburðarmaska.
    pub fn split_dirs(s: &Split) -> ([f32; 2], [f32; 2]) {
        let a = s.angle.to_radians();
        // a = 0: línan liggur lóðrétt (niður), sýnilega hliðin er til hægri
        ([a.sin(), a.cos()], [a.cos(), -a.sin()])
    }
    /// Reiknar punkta maskans úr línunni: stór ferhyrningur öðrum megin við hana
    /// (nær langt út fyrir myndina, svo aðeins línan sjálf sker hana).
    pub fn sync_split(&mut self) {
        let Some(s) = self.split else { return };
        let (d, n) = Mask::split_dirs(&s);
        let l = 4.0;
        let c = s.pos;
        let at = |u: f32, v: f32| MaskPoint::corner(c[0] + d[0] * u + n[0] * v, c[1] + d[1] * u + n[1] * v);
        self.points = vec![at(-l, 0.0), at(l, 0.0), at(l, l), at(-l, l)];
        self.closed = true;
    }
    /// Lína maskans sem margir beinir bútar (hnit 0..1), `steps` á hvern Bezier-bút.
    pub fn flatten(&self, steps: usize) -> Vec<[f32; 2]> {
        let n = self.points.len();
        let mut out = vec![];
        if n == 0 {
            return out;
        }
        let segs = if self.closed { n } else { n - 1 };
        out.push(self.points[0].p);
        for i in 0..segs {
            let a = self.points[i];
            let b = self.points[(i + 1) % n];
            let p0 = a.p;
            let p1 = [a.p[0] + a.h_out[0], a.p[1] + a.h_out[1]];
            let p2 = [b.p[0] + b.h_in[0], b.p[1] + b.h_in[1]];
            let p3 = b.p;
            let straight = a.h_out == [0.0, 0.0] && b.h_in == [0.0, 0.0];
            let k = if straight { 1 } else { steps.max(1) };
            for s in 1..=k {
                out.push(bezier(p0, p1, p2, p3, s as f32 / k as f32));
            }
        }
        out
    }
    /// Fingrafar fyrir skyndiminni.
    pub fn hash(&self) -> u64 {
        let mut h: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut feed = |v: u32| h = (h ^ v as u64).wrapping_mul(1099511628211);
        for p in &self.points {
            for v in [p.p, p.h_in, p.h_out] {
                feed(v[0].to_bits());
                feed(v[1].to_bits());
            }
        }
        feed(self.closed as u32);
        feed(self.invert as u32 + 7);
        feed(self.feather.to_bits());
        h
    }
}

pub fn bezier(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], p3: [f32; 2], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0], a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1]]
}

impl Clip {
    pub fn new(id: u64, start: f64, dur: f64, content: Content) -> Clip {
        Clip {
            id,
            start,
            dur,
            content,
            tf: Transform::default(),
            speed: 1.0,
            src_in: 0.0,
            reverse: false,
            freeze: None,
            volume_db: 0.0,
            muted: false,
            fade_in: 0.0,
            fade_out: 0.0,
            adjust: Adjust::default(),
            filter: None,
            transition_in: None,
            mask: None,
            audio_stream: None,
            link: None,
        }
    }
    pub fn end(&self) -> f64 {
        self.start + self.dur
    }
    pub fn media_id(&self) -> Option<u64> {
        match self.content {
            Content::Media { media } => Some(media),
            _ => None,
        }
    }
    /// Length of source used.
    pub fn src_len(&self) -> f64 {
        self.dur * self.speed
    }
    /// Source time shown at timeline time `t`.
    pub fn src_time(&self, t: f64) -> f64 {
        if let Some(f) = self.freeze {
            return f;
        }
        let local = ((t - self.start).clamp(0.0, self.dur)) * self.speed;
        if self.reverse {
            (self.src_in + self.src_len() - local).max(self.src_in)
        } else {
            self.src_in + local
        }
    }
    pub fn contains(&self, t: f64) -> bool {
        t >= self.start && t < self.end()
    }
    /// Adjust with the filter folded in.
    pub fn effective_adjust(&self) -> Adjust {
        match self.filter {
            Some(f) => self.adjust.add(f.kind.adjust(), f.intensity / 100.0),
            None => self.adjust,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: u64,
    pub kind: TrackKind,
    pub clips: Vec<Clip>,
    pub muted: bool,
    pub hidden: bool,
    /// Nafn rásarinnar (t.d. „Íslenska“ fyrir texta eða hljóðrás úr myndbandi); tómt = ekkert.
    #[serde(default)]
    pub name: String,
}

impl Track {
    pub fn fits(&self, start: f64, end: f64, ignore: u64) -> bool {
        self.clips.iter().all(|c| c.id == ignore || c.end() <= start + 1e-6 || c.start >= end - 1e-6)
    }
}

/// Canvas ratios ("Original" = the first clip's own shape).
pub const RATIOS: [(&str, f32); 10] = [
    ("Original", 0.0),
    ("16:9", 1.78),
    ("9:16", 0.5625),
    ("1:1", 1.0),
    ("4:3", 1.3333),
    ("3:4", 0.75),
    ("2:1", 2.0),
    ("2.35:1", 2.35),
    ("1.85:1", 1.85),
    ("5.8\"", 0.4618),
];

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub name: String,
    /// Index into RATIOS.
    pub ratio: usize,
    pub background: [u8; 3],
    pub media: Vec<Media>,
    pub tracks: Vec<Track>,
    pub next_id: u64,
    pub main_magnet: bool,
    /// Eigin stærð myndar í dílum (breidd, hæð); kemur í stað sniðsins í `ratio` ef valin.
    #[serde(default)]
    pub custom_size: Option<[u32; 2]>,
}

impl Project {
    pub fn new(name: &str) -> Project {
        Project {
            name: name.into(),
            ratio: 1,
            background: [0, 0, 0],
            media: vec![],
            tracks: vec![Track { id: 1, kind: TrackKind::Main, clips: vec![], muted: false, hidden: false, name: String::new() }],
            next_id: 2,
            main_magnet: true,
            custom_size: None,
        }
    }
    pub fn id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
    pub fn media(&self, id: u64) -> Option<&Media> {
        self.media.iter().find(|m| m.id == id)
    }
    pub fn duration(&self) -> f64 {
        self.tracks.iter().flat_map(|t| t.clips.iter()).map(|c| c.end()).fold(0.0, f64::max)
    }
    /// Width / height of the canvas.
    pub fn aspect(&self) -> f32 {
        if let Some([w, h]) = self.custom_size.filter(|[w, h]| *w > 0 && *h > 0) {
            return w as f32 / h as f32;
        }
        let r = RATIOS[self.ratio.min(RATIOS.len() - 1)].1;
        if r > 0.0 {
            return r;
        }
        // Original: the first main clip's picture.
        for c in &self.tracks[0].clips {
            if let Some(m) = c.media_id().and_then(|id| self.media(id)) {
                if m.width > 0 && m.height > 0 {
                    return m.width as f32 / m.height as f32;
                }
            }
        }
        16.0 / 9.0
    }
    pub fn find_clip(&self, id: u64) -> Option<(usize, usize)> {
        for (ti, t) in self.tracks.iter().enumerate() {
            if let Some(ci) = t.clips.iter().position(|c| c.id == id) {
                return Some((ti, ci));
            }
        }
        None
    }
    pub fn clip(&self, id: u64) -> Option<&Clip> {
        self.find_clip(id).map(|(t, c)| &self.tracks[t].clips[c])
    }
    pub fn clip_mut(&mut self, id: u64) -> Option<&mut Clip> {
        let (t, c) = self.find_clip(id)?;
        Some(&mut self.tracks[t].clips[c])
    }
    pub fn track_of(&self, clip: u64) -> Option<&Track> {
        self.find_clip(clip).map(|(t, _)| &self.tracks[t])
    }

    /// Main-track magnet: clips sit end to end from 0 in their order.
    pub fn pack_main(&mut self) {
        let main = &mut self.tracks[0];
        main.clips.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
        if self.main_magnet {
            let mut t = 0.0;
            for c in main.clips.iter_mut() {
                c.start = t;
                t += c.dur;
            }
        }
        // the first clip can't have an incoming transition; clamp lengths
        for i in 0..main.clips.len() {
            let prev_dur = if i > 0 { Some(main.clips[i - 1].dur) } else { None };
            let adjacent = i > 0 && (main.clips[i - 1].end() - main.clips[i].start).abs() < 1e-3;
            let c = &mut main.clips[i];
            match (prev_dur, adjacent) {
                (Some(pd), true) => {
                    if let Some(tr) = c.transition_in.as_mut() {
                        tr.duration = tr.duration.min(pd.min(c.dur) * 0.5).max(0.1);
                    }
                }
                _ => c.transition_in = None,
            }
        }
        for t in self.tracks.iter_mut() {
            if t.kind != TrackKind::Main {
                t.clips.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
            }
        }
        // drop empty non-main tracks
        self.tracks.retain(|t| t.kind == TrackKind::Main || !t.clips.is_empty());
    }

    /// Find (or make) a track of `kind` with room for [start, end).
    pub fn track_with_room(&mut self, kind: TrackKind, start: f64, end: f64) -> usize {
        if let Some(i) = self.tracks.iter().position(|t| t.kind == kind && t.fits(start, end, 0)) {
            return i;
        }
        let id = self.id();
        self.tracks.push(Track { id, kind, clips: vec![], muted: false, hidden: false, name: String::new() });
        self.tracks.len() - 1
    }

    /// Split the clip at timeline time t. Returns the new right-hand clip id.
    pub fn split(&mut self, clip: u64, t: f64) -> Option<u64> {
        let (ti, ci) = self.find_clip(clip)?;
        let c = self.tracks[ti].clips[ci].clone();
        if t <= c.start + MIN_CLIP || t >= c.end() - MIN_CLIP {
            return None;
        }
        let nid = self.id();
        let left_dur = t - c.start;
        let mut right = c.clone();
        right.id = nid;
        right.start = t;
        right.dur = c.dur - left_dur;
        right.transition_in = None;
        right.fade_in = 0.0;
        let mut left = c;
        left.dur = left_dur;
        left.fade_out = 0.0;
        if left.freeze.is_none() {
            if left.reverse {
                // the left part shows the end of the source range
                right.src_in = left.src_in;
                left.src_in = left.src_in + right.dur * right.speed;
            } else {
                right.src_in = left.src_in + left_dur * left.speed;
            }
        }
        let track = &mut self.tracks[ti];
        track.clips[ci] = left;
        track.clips.insert(ci + 1, right);
        Some(nid)
    }

    pub fn delete(&mut self, clip: u64) {
        if let Some((ti, ci)) = self.find_clip(clip) {
            self.tracks[ti].clips.remove(ci);
            self.pack_main();
        }
    }

    /// Insert a still of the clip's frame at t (freeze frame), splitting the clip.
    pub fn freeze(&mut self, clip: u64, t: f64) -> Option<u64> {
        let (ti, _) = self.find_clip(clip)?;
        let c = self.clip(clip)?.clone();
        let mid = c.media_id()?;
        let m = self.media(mid)?;
        if m.kind != MediaKind::Video || c.freeze.is_some() {
            return None;
        }
        let src = c.src_time(t);
        let right = if t > c.start + MIN_CLIP && t < c.end() - MIN_CLIP { self.split(clip, t) } else { None };
        let insert_at = if right.is_some() || t >= c.end() - MIN_CLIP { c.start + (t - c.start).max(0.0) } else { c.start };
        let fid = self.id();
        let mut f = Clip::new(fid, insert_at, FREEZE_DEFAULT, Content::Media { media: mid });
        f.freeze = Some(src);
        f.tf = c.tf.clone();
        f.adjust = c.adjust;
        f.filter = c.filter;
        f.muted = true;
        let track = &mut self.tracks[ti];
        if track.kind == TrackKind::Main {
            // push later clips along
            for o in track.clips.iter_mut() {
                if o.start >= insert_at - 1e-6 {
                    o.start += FREEZE_DEFAULT;
                }
            }
            track.clips.push(f);
            self.pack_main();
        } else {
            for o in track.clips.iter_mut() {
                if o.start >= insert_at - 1e-6 {
                    o.start += FREEZE_DEFAULT;
                }
            }
            track.clips.push(f);
            track.clips.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
        }
        Some(fid)
    }

    /// Change speed keeping the same source range (length changes).
    pub fn set_speed(&mut self, clip: u64, speed: f64) {
        let speed = speed.clamp(SPEED_MIN, SPEED_MAX);
        if let Some(c) = self.clip_mut(clip) {
            let src = c.src_len();
            c.speed = speed;
            c.dur = (src / speed).max(MIN_CLIP);
        }
        self.pack_main();
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;

    #[test]
    fn old_projects_open_and_links_are_saved() {
        let mut c = Clip::new(5, 1.0, 2.0, Content::Media { media: 1 });
        c.audio_stream = Some(1);
        c.link = Some(Link { parent: 3, src: 12.5 });
        let back: Clip = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.audio_stream, Some(1));
        assert_eq!(back.link, Some(Link { parent: 3, src: 12.5 }));
        // a clip and a track saved by an older version (no new fields)
        let mut v = serde_json::to_value(&Clip::new(6, 0.0, 1.0, Content::Media { media: 1 })).unwrap();
        v.as_object_mut().unwrap().remove("audio_stream");
        v.as_object_mut().unwrap().remove("link");
        let old: Clip = serde_json::from_value(v).unwrap();
        assert_eq!((old.audio_stream, old.link), (None, None));
        let t: Track = serde_json::from_str(r#"{"id":1,"kind":"Main","clips":[],"muted":false,"hidden":false}"#).unwrap();
        assert_eq!(t.name, "");
    }
}
