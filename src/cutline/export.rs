//! Export: turn the timeline into one ffmpeg command and run it in the background.
use crate::cutline::audio::clip_audio_filters;
use crate::cutline::media::{command, tool};
use crate::cutline::model::*;
use crate::cutline::raster;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::mpsc::{channel, Receiver};
use crate::cutline::tt::tt;

#[derive(Clone)]
pub struct ExportSettings {
    pub name: String,
    pub folder: PathBuf,
    /// Short side in pixels: 480, 720, 1080, 1440, 2160.
    pub resolution: u32,
    pub fps: u32,
    pub hevc: bool,
    /// What file comes out: a video (mp4, mov) or only the sound (mp3, wav).
    pub container: Container,
    /// 0 lower, 1 recommended, 2 higher
    pub quality: u8,
}

/// The exported file's kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Container {
    Mp4,
    Mov,
    /// Only the sound, as mp3 (320 kbit/s).
    Mp3,
    /// Only the sound, as wav (16-bit PCM).
    Wav,
}

impl Container {
    pub const ALL: [Container; 4] = [Container::Mp4, Container::Mov, Container::Mp3, Container::Wav];

    pub fn ext(self) -> &'static str {
        match self {
            Container::Mp4 => "mp4",
            Container::Mov => "mov",
            Container::Mp3 => "mp3",
            Container::Wav => "wav",
        }
    }

    /// Only the sound is written (no picture).
    pub fn audio_only(self) -> bool {
        matches!(self, Container::Mp3 | Container::Wav)
    }
}

pub enum ExportMsg {
    Progress(f32),
    Done(PathBuf),
    Failed(String),
}

pub fn canvas_size(aspect: f32, short: u32) -> (u32, u32) {
    let even = |v: f32| ((v.round() as u32).max(2) + 1) & !1;
    if aspect >= 1.0 {
        (even(short as f32 * aspect), even(short as f32))
    } else {
        (even(short as f32), even(short as f32 / aspect))
    }
}

/// Size of the exported video: the project's own size if it has one, otherwise the shape at
/// this resolution (short side in pixels).
pub fn output_size(p: &Project, short: u32) -> (u32, u32) {
    match p.custom_size.filter(|[w, h]| *w > 0 && *h > 0) {
        Some([w, h]) => (even(w as f32), even(h as f32)),
        None => canvas_size(p.aspect(), short),
    }
}

/// Picture size of a media clip at scale 1 (fit inside the canvas).
pub fn fit_size(src_w: f32, src_h: f32, cw: f32, ch: f32) -> (f32, f32) {
    let s = (cw / src_w).min(ch / src_h);
    (src_w * s, src_h * s)
}

fn even(v: f32) -> u32 {
    ((v.round().max(2.0) as u32) + 1) & !1
}

/// Orð fyrir orð: hver texti með litaðan kassa undir orðinu er skipt í einn bút á hvert orð
/// (sama texti, kassinn undir því orði), svo kassinn færist með talinu í útfluttu myndbandi.
pub fn expand_word_highlights(p: &Project) -> Project {
    let mut p = p.clone();
    let mut next_id = 1u64 << 40;
    for track in p.tracks.iter_mut() {
        let mut out: Vec<Clip> = Vec::with_capacity(track.clips.len());
        for c in track.clips.drain(..) {
            let Content::Text(style) = &c.content else {
                out.push(c);
                continue;
            };
            if !style.highlight {
                out.push(c);
                continue;
            }
            let times = style.word_times(c.dur);
            if times.is_empty() {
                out.push(c);
                continue;
            }
            let n = times.len();
            for i in 0..n {
                let a = if i == 0 { 0.0 } else { times[i].0.clamp(0.0, c.dur) };
                let b = if i + 1 == n { c.dur } else { times[i + 1].0.clamp(0.0, c.dur) };
                if b - a < 0.02 {
                    continue;
                }
                let mut part = c.clone();
                next_id += 1;
                part.id = next_id;
                part.start = c.start + a;
                part.dur = b - a;
                part.transition_in = if i == 0 { c.transition_in } else { None };
                part.fade_in = if i == 0 { c.fade_in } else { 0.0 };
                part.fade_out = if i + 1 == n { c.fade_out } else { 0.0 };
                if let Content::Text(st) = &mut part.content {
                    st.render_word = Some(i);
                }
                out.push(part);
            }
        }
        track.clips = out;
    }
    p
}

pub fn start(p: &Project, s: &ExportSettings) -> Result<Receiver<ExportMsg>, String> {
    let ff = tool("ffmpeg").ok_or(tt("FFmpeg wasn't found on this computer, so the video can't be written."))?;
    let expanded = expand_word_highlights(p);
    let p = &expanded;
    let total = p.duration();
    if total <= 0.0 {
        return Err(tt("The timeline is empty.").into());
    }
    let (cw, ch) = output_size(p, s.resolution);
    let fps = s.fps;
    // mp3 / wav: only the sound is made; the pictures aren't read or drawn at all
    let audio_only = s.container.audio_only();
    let tmp = std::env::temp_dir().join(format!("cutline_export_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let mut args: Vec<String> = vec!["-v".into(), "error".into(), "-y".into()];
    // Skjákortið (ef kveikt er á því í Stillingum): les myndböndin og kóðar útkomuna.
    let gpu = if audio_only { None } else { crate::hw::active(&ff) };
    let hwaccel: Vec<String> = if gpu.is_some() { vec!["-hwaccel".into(), "auto".into()] } else { vec![] };
    let mut graph: Vec<String> = vec![];
    let mut n_in = 0usize;
    let bg = p.background;
    if !audio_only {
        graph.push(format!("color=c=0x{:02x}{:02x}{:02x}:s={cw}x{ch}:r={fps}:d={total:.3}[base0]", bg[0], bg[1], bg[2]));
    }
    let mut cur = "base0".to_string();
    let mut layer = 0usize;
    let mut audio_labels: Vec<String> = vec![];
    // silent bed so the sound lasts the whole video
    args.extend(["-f".into(), "lavfi".into(), "-t".into(), format!("{total:.3}"), "-i".into(), "anullsrc=r=44100:cl=stereo".into()]);
    audio_labels.push(format!("[{n_in}:a]"));
    n_in += 1;

    // render order: main, overlays, stickers, text (bottom to top)
    let order = [TrackKind::Main, TrackKind::Overlay, TrackKind::Sticker, TrackKind::Text];
    for kind in order {
        for track in p.tracks.iter().filter(|t| t.kind == kind) {
            for (ci, c) in track.clips.iter().enumerate() {
                // sound only: just the videos (their sound) on these tracks
                if audio_only && !matches!(c.content, Content::Media { .. }) {
                    continue;
                }
                let next_dissolve = track.clips.get(ci + 1).and_then(|n| n.transition_in).filter(|t| t.kind == TransitionKind::Dissolve && kind == TrackKind::Main);
                let next_black = track.clips.get(ci + 1).and_then(|n| n.transition_in).filter(|t| t.kind == TransitionKind::BlackFade && kind == TrackKind::Main);
                // ---- picture input
                let mut chain: Vec<String> = vec![];
                let (pw, ph): (f32, f32);
                let input_idx = n_in;
                let mut hold = 0.0;
                match &c.content {
                    Content::Media { media } => {
                        let Some(m) = p.media(*media) else { continue };
                        let path = match (&m.path, m.sample) {
                            (Some(pth), _) => std::path::absolute(pth).unwrap_or_else(|_| pth.clone()),
                            (None, Some(i)) => {
                                let f = tmp.join(format!("sample{i}.png"));
                                if !f.exists() {
                                    raster::sample_picture(i, 1280, 720).save_png(&f)?;
                                }
                                f
                            }
                            _ => continue,
                        };
                        match m.kind {
                            MediaKind::Audio => continue,
                            MediaKind::Image if audio_only => continue,
                            MediaKind::Image => {
                                args.extend(["-loop".into(), "1".into(), "-framerate".into(), fps.to_string(), "-t".into(), format!("{:.3}", c.dur + 1.0), "-i".into(), path.to_string_lossy().into()]);
                                chain.push("setpts=PTS-STARTPTS".into());
                            }
                            // a still frame has no sound
                            MediaKind::Video if audio_only && c.freeze.is_some() => continue,
                            MediaKind::Video => {
                                if let Some(f) = c.freeze {
                                    args.extend(["-ss".into(), format!("{f:.3}"), "-t".into(), "1".into(), "-i".into(), path.to_string_lossy().into()]);
                                    chain.push(format!("trim=end_frame=1,setpts=PTS-STARTPTS,fps={fps},tpad=stop_mode=clone:stop_duration={:.3}", c.dur + 1.0));
                                } else {
                                    args.extend(hwaccel.iter().cloned());
                                    args.extend(["-ss".into(), format!("{:.3}", c.src_in), "-t".into(), format!("{:.3}", c.src_len()), "-i".into(), path.to_string_lossy().into()]);
                                    if c.reverse {
                                        chain.push("reverse".into());
                                    }
                                    chain.push(format!("setpts=(PTS-STARTPTS)/{:.6},fps={fps}", c.speed));
                                }
                                // sound of the video
                                if m.has_audio && c.freeze.is_none() && !c.muted && !track.muted {
                                    let mut af = clip_audio_filters(c.reverse, c.speed, c.volume_db, c.fade_in, c.fade_out, c.dur);
                                    af.push(format!("atrim=end={:.3}", c.dur));
                                    af.push(format!("adelay={}:all=1", (c.start * 1000.0).round() as i64));
                                    let sel = c.audio_stream.map(|n| format!(":{n}")).unwrap_or_default();
                                    graph.push(format!("[{input_idx}:a{sel}]{}[a{input_idx}]", af.join(",")));
                                    audio_labels.push(format!("[a{input_idx}]"));
                                }
                            }
                        }
                        let (fw, fh) = fit_size(m.width.max(1) as f32, m.height.max(1) as f32, cw as f32, ch as f32);
                        pw = fw * c.tf.scale * c.tf.sx;
                        ph = fh * c.tf.scale * c.tf.sy;
                        if let Some(tr) = next_dissolve {
                            hold = tr.duration;
                        }
                    }
                    Content::Text(style) => {
                        let img = raster::text_picture(style, ch as f32, raster::text_max_width(cw as f32, &c.tf));
                        // short name, relative to the work folder ffmpeg runs in: keeps the
                        // command line short even with hundreds of captions (Windows limit)
                        let name = format!("t{}.png", c.id);
                        img.save_png(&tmp.join(&name))?;
                        args.extend(["-loop".into(), "1".into(), "-framerate".into(), fps.to_string(), "-t".into(), format!("{:.3}", c.dur + 1.0), "-i".into(), name]);
                        chain.push("setpts=PTS-STARTPTS".into());
                        pw = img.w as f32 * c.tf.scale * c.tf.sx;
                        ph = img.h as f32 * c.tf.scale * c.tf.sy;
                    }
                    Content::Sticker { shape, color } => {
                        let size = (ch as f32 * 0.3) as usize;
                        let img = raster::sticker_picture(*shape, *color, size);
                        let name = format!("s{}.png", c.id);
                        img.save_png(&tmp.join(&name))?;
                        args.extend(["-loop".into(), "1".into(), "-framerate".into(), fps.to_string(), "-t".into(), format!("{:.3}", c.dur + 1.0), "-i".into(), name]);
                        chain.push("setpts=PTS-STARTPTS".into());
                        pw = img.w as f32 * c.tf.scale * c.tf.sx;
                        ph = img.h as f32 * c.tf.scale * c.tf.sy;
                    }
                    Content::Effect { .. } => continue,
                }
                if audio_only {
                    // the video's sound is taken above; no picture is made
                    n_in += 1;
                    continue;
                }
                if track.hidden {
                    n_in += 1;
                    continue;
                }
                n_in += 1;
                let len = c.dur + hold;
                chain.push(format!("trim=duration={len:.3}"));
                if hold > 0.0 {
                    chain.push(format!("tpad=stop_mode=clone:stop_duration={hold:.3}"));
                    chain.push(format!("trim=duration={len:.3}"));
                }
                chain.push(format!("scale={}:{}", even(pw), even(ph)));
                if c.tf.mirror {
                    chain.push("hflip".into());
                }
                let adj = c.effective_adjust();
                // effects of type Mono apply to every picture under them
                if !adj.is_neutral() {
                    let f = adj.factors();
                    chain.push(format!("eq=brightness={:.4}:contrast={:.4}:saturation={:.4}", f.brightness, f.contrast, f.saturation));
                    if f.warm.abs() > 1e-4 {
                        chain.push(format!("colorchannelmixer=rr={:.4}:bb={:.4}", 1.0 + f.warm, 1.0 - f.warm));
                    }
                }
                chain.push("format=rgba".into());
                // Maski: gegnsæismynd í sömu stærð og klippan, sett á með alphamerge (eftir
                // speglun, á undan snúningi), sama mynd og forskoðunin notar.
                let split = chain.len();
                let mut mask_in = None;
                if let (Content::Media { .. }, Some(mk)) = (&c.content, c.mask.as_ref().filter(|m| m.active())) {
                    let (mw, mh) = (even(pw), even(ph));
                    if let Some(a) = raster::mask_alpha(mk, mw as usize, mh as usize, mk.feather * ch as f32 / 1080.0, false) {
                        let name = format!("m{}.png", c.id);
                        image::save_buffer(tmp.join(&name), &a, mw, mh, image::ColorType::L8).map_err(|e| e.to_string())?;
                        args.extend(["-loop".into(), "1".into(), "-framerate".into(), fps.to_string(), "-t".into(), format!("{:.3}", len + 1.0), "-i".into(), name]);
                        mask_in = Some(n_in);
                        n_in += 1;
                    }
                }
                if c.tf.rotation.abs() > 0.01 {
                    chain.push(format!("rotate={:.6}:c=none:ow=rotw({:.6}):oh=roth({:.6})", c.tf.rotation.to_radians(), c.tf.rotation.to_radians(), c.tf.rotation.to_radians()));
                }
                if c.tf.opacity < 0.999 {
                    chain.push(format!("colorchannelmixer=aa={:.3}", c.tf.opacity));
                }
                if let Some(tr) = c.transition_in {
                    let d = if tr.kind == TransitionKind::BlackFade { tr.duration / 2.0 } else { tr.duration };
                    chain.push(format!("fade=t=in:st=0:d={d:.3}:alpha=1"));
                }
                if let Some(tr) = next_black {
                    let d = tr.duration / 2.0;
                    chain.push(format!("fade=t=out:st={:.3}:d={d:.3}:alpha=1", (c.dur - d).max(0.0)));
                }
                chain.push(format!("setpts=PTS+{:.4}/TB", c.start));
                if let Some(mi) = mask_in {
                    graph.push(format!("[{input_idx}:v]{}[pre{layer}]", chain[..split].join(",")));
                    graph.push(format!("[{mi}:v]format=gray,setpts=PTS-STARTPTS[mk{layer}]"));
                    let rest = if chain.len() > split { chain[split..].join(",") } else { "null".into() };
                    graph.push(format!("[pre{layer}][mk{layer}]alphamerge,{rest}[v{layer}]"));
                } else {
                    graph.push(format!("[{input_idx}:v]{}[v{layer}]", chain.join(",")));
                }
                let x = format!("(W-w)/2+{:.2}", c.tf.x * cw as f32);
                let y = format!("(H-h)/2+{:.2}", c.tf.y * ch as f32);
                let next = format!("c{layer}");
                graph.push(format!(
                    "[{cur}][v{layer}]overlay=x={x}:y={y}:enable='between(t,{:.4},{:.4})':eof_action=pass[{next}]",
                    c.start,
                    c.end() + hold - 0.0001
                ));
                cur = next;
                layer += 1;
            }
        }
    }
    // effects on the whole picture
    for track in p.tracks.iter().filter(|t| t.kind == TrackKind::Effect && !t.hidden && !audio_only) {
        for c in &track.clips {
            if let Content::Effect { kind, intensity } = c.content {
                let k = intensity / 100.0;
                let en = format!("enable='between(t,{:.4},{:.4})'", c.start, c.end());
                let f = match kind {
                    EffectKind::Vignette => format!("vignette=angle={:.4}:{en}", 0.2 + 0.6 * k),
                    EffectKind::Flash => format!("eq=brightness='{:.3}*abs(sin((t-{:.3})*5))':eval=frame:{en}", 0.45 * k, c.start),
                    EffectKind::Mono => format!("hue=s={:.3}:{en}", 1.0 - k),
                };
                let next = format!("e{layer}");
                graph.push(format!("[{cur}]{f}[{next}]"));
                cur = next;
                layer += 1;
            }
        }
    }
    if !audio_only {
        graph.push(format!("[{cur}]format=yuv420p[vout]"));
    }
    // separate sound clips
    for track in p.tracks.iter().filter(|t| t.kind == TrackKind::Audio && !t.muted) {
        for c in &track.clips {
            let Some(m) = c.media_id().and_then(|id| p.media(id)) else { continue };
            let Some(path) = m.path.as_ref().map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone())) else { continue };
            if c.muted || !m.has_audio {
                continue;
            }
            args.extend(["-ss".into(), format!("{:.3}", c.src_in), "-t".into(), format!("{:.3}", c.src_len()), "-i".into(), path.to_string_lossy().into()]);
            let mut af = clip_audio_filters(c.reverse, c.speed, c.volume_db, c.fade_in, c.fade_out, c.dur);
            af.push(format!("atrim=end={:.3}", c.dur));
            af.push(format!("adelay={}:all=1", (c.start * 1000.0).round() as i64));
            let sel = c.audio_stream.map(|n| format!(":{n}")).unwrap_or_default();
            graph.push(format!("[{n_in}:a{sel}]{}[a{n_in}]", af.join(",")));
            audio_labels.push(format!("[a{n_in}]"));
            n_in += 1;
        }
    }
    graph.push(format!("{}amix=inputs={}:duration=first:normalize=0[aout]", audio_labels.join(""), audio_labels.len()));

    let script = tmp.join("graph.txt");
    std::fs::write(&script, graph.join(";\n")).map_err(|e| e.to_string())?;
    args.extend([crate::cutline::media::filter_file_option(&ff).into(), "graph.txt".into()]);
    if !audio_only {
        args.extend(["-map".into(), "[vout]".into()]);
    }
    args.extend(["-map".into(), "[aout]".into()]);
    let crf = match (s.quality, s.hevc) {
        (0, false) => 26,
        (1, false) => 21,
        (_, false) => 17,
        (0, true) => 30,
        (1, true) => 25,
        (_, true) => 21,
    };
    // kóðun á örgjörvanum (x264/x265), eins og alltaf áður
    let mut sw_codec: Vec<String> = if s.hevc {
        vec!["-c:v".into(), "libx265".into(), "-tag:v".into(), "hvc1".into()]
    } else {
        vec!["-c:v".into(), "libx264".into()]
    };
    sw_codec.extend(["-preset".into(), "medium".into(), "-crf".into(), crf.to_string(), "-pix_fmt".into(), "yuv420p".into()]);
    let codec_at = args.len();
    if !audio_only {
        match gpu {
            Some(g) => args.extend(crate::hw::video_args(g, s.hevc, Some(crf))),
            None => args.extend(sw_codec.iter().cloned()),
        }
    }
    let codec_end = args.len();
    if !audio_only {
        args.extend(["-r".into(), fps.to_string()]);
    }
    let audio_codec: [&str; 4] = match s.container {
        Container::Mp3 => ["-c:a", "libmp3lame", "-b:a", "320k"],
        Container::Wav => ["-c:a", "pcm_s16le", "-ar", "48000"],
        _ => ["-c:a", "aac", "-b:a", "192k"],
    };
    args.extend(audio_codec.iter().map(|a| a.to_string()));
    args.extend(["-t".into(), format!("{total:.3}")]);
    let ext = s.container.ext();
    let _ = std::fs::create_dir_all(&s.folder);
    let mut out = s.folder.join(format!("{}.{ext}", sanitize(&s.name)));
    let mut n = 1;
    while out.exists() {
        out = s.folder.join(format!("{} ({n}).{ext}", sanitize(&s.name)));
        n += 1;
    }
    if s.container == Container::Mp4 {
        args.extend(["-movflags".into(), "+faststart".into()]);
    }
    args.extend(["-progress".into(), "pipe:1".into(), "-nostats".into()]);
    // ffmpeg runs in the work folder (see below), so every other path must be absolute
    let out = std::path::absolute(&out).unwrap_or(out);
    args.push(out.to_string_lossy().into());

    // Ef skjákortið bregst (rekill, of stór mynd o.s.frv.) er reynt aftur á örgjörvanum.
    let sw_args: Option<Vec<String>> = gpu.map(|_| {
        let mut v: Vec<String> = Vec::with_capacity(args.len());
        let mut it = args[..codec_at].iter();
        while let Some(a) = it.next() {
            if a == "-hwaccel" {
                it.next();
                continue;
            }
            v.push(a.clone());
        }
        v.extend(sw_codec.iter().cloned());
        v.extend(args[codec_end..].iter().cloned());
        v
    });

    let (tx, rx) = channel();
    let run_once = {
        let (ff, tmp, tx) = (ff.clone(), tmp.clone(), tx.clone());
        move |args: &[String]| -> Result<(bool, String), String> {
            let mut child = command(&ff).current_dir(&tmp).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
            let stdout = child.stdout.take().unwrap();
            let stderr = child.stderr.take().unwrap();
            let err_thread = std::thread::spawn(move || {
                let mut s = String::new();
                for l in BufReader::new(stderr).lines().map_while(Result::ok) {
                    s.push_str(&l);
                    s.push('\n');
                }
                s
            });
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some(v) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
                    if let Ok(us) = v.trim().parse::<f64>() {
                        let _ = tx.send(ExportMsg::Progress(((us / 1e6) / total).clamp(0.0, 1.0) as f32));
                    }
                }
            }
            let ok = child.wait().map(|s| s.success()).unwrap_or(false);
            Ok((ok, err_thread.join().unwrap_or_default()))
        }
    };
    std::thread::spawn(move || {
        let mut result = run_once(&args);
        if let (Ok((false, _)), Some(sw)) = (&result, &sw_args) {
            let _ = std::fs::remove_file(&out);
            let _ = tx.send(ExportMsg::Progress(0.0));
            result = run_once(sw);
        }
        let _ = std::fs::remove_dir_all(&tmp);
        let (ok, err) = result.unwrap_or_else(|e| (false, e));
        match ok {
            true => {
                let _ = tx.send(ExportMsg::Done(out));
            }
            false => {
                let short: String = err.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n");
                let _ = tx.send(ExportMsg::Failed(if short.is_empty() { tt("FFmpeg stopped with an error.").into() } else { short }));
            }
        }
    });
    Ok(rx)
}

fn sanitize(s: &str) -> String {
    let t: String = s.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    if t.trim().is_empty() { "video".into() } else { t.trim().to_string() }
}

#[cfg(test)]
mod format_tests {
    use super::*;

    /// shots/speech/speech.mp4 (if there, and ffmpeg is found) exported as mp3, wav and mp4.
    #[test]
    fn sound_only_and_video_exports() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let src = root.join("shots").join("speech").join("speech.mp4");
        // the ffmpeg that ships with the Windows build, when it's there
        let bundled = root.join("dist").join("ReelNotes-Windows");
        if bundled.join("ffmpeg.exe").is_file() {
            crate::cutline::media::set_tools(bundled.join("ffmpeg.exe"), bundled.join("ffprobe.exe"));
        }
        if !src.is_file() || tool("ffmpeg").is_none() {
            return;
        }
        let mut m = crate::cutline::media::probe(&src, 1).expect("probe");
        m.id = 1;
        let mut p = Project::new("prufa");
        let dur = m.duration.min(3.0);
        p.media.push(m);
        let main = p.tracks.iter_mut().find(|t| t.kind == TrackKind::Main).expect("main track");
        main.clips.push(Clip::new(2, 0.0, dur, Content::Media { media: 1 }));
        p.next_id = 10;
        let folder = std::env::temp_dir().join(format!("reelnotes-export-{}", std::process::id()));
        for (c, magic) in [(Container::Mp3, &b""[..]), (Container::Wav, &b"RIFF"[..]), (Container::Mp4, &b""[..])] {
            let s = ExportSettings { name: format!("prufa-{}", c.ext()), folder: folder.clone(), resolution: 480, fps: 25, hevc: false, container: c, quality: 1 };
            let rx = start(&p, &s).expect("start");
            let out = loop {
                match rx.recv().expect("an answer") {
                    ExportMsg::Done(f) => break f,
                    ExportMsg::Failed(e) => panic!("{} failed: {e}", c.ext()),
                    ExportMsg::Progress(_) => {}
                }
            };
            assert_eq!(out.extension().and_then(|e| e.to_str()), Some(c.ext()));
            let bytes = std::fs::read(&out).unwrap();
            assert!(bytes.len() > 1000, "{} is too small", c.ext());
            assert!(bytes.starts_with(magic));
            if c == Container::Mp3 {
                // an ID3 tag or an MPEG frame
                assert!(bytes.starts_with(b"ID3") || (bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0));
            }
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn custom_size_is_used_for_export_and_shape() {
        let mut p = Project::new("x");
        assert_eq!(output_size(&p, 1080), canvas_size(p.aspect(), 1080));
        p.custom_size = Some([1080, 1350]);
        assert_eq!(output_size(&p, 1080), (1080, 1350));
        assert!((p.aspect() - 0.8).abs() < 1e-6);
        // odd numbers are made even (video encoders need that)
        p.custom_size = Some([1001, 777]);
        assert_eq!(output_size(&p, 1080), (1002, 778));
        // older project files without the field still open
        let mut v = serde_json::to_value(Project::new("old")).unwrap();
        v.as_object_mut().unwrap().remove("custom_size");
        let back: Project = serde_json::from_value(v).unwrap();
        assert_eq!(back.custom_size, None);
    }
}
