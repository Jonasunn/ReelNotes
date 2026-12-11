//! Sound while previewing: each audible clip is decoded by ffmpeg and played through rodio.
use crate::cutline::media::{command, tool};
use rodio::{OutputStream, OutputStreamHandle, Sink, Source};
use std::collections::HashMap;
use std::io::{BufReader, Read};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc::{sync_channel, Receiver};
use std::time::Duration;

struct PipeSource {
    rx: Receiver<Vec<i16>>,
    buf: Vec<i16>,
    pos: usize,
}

impl Iterator for PipeSource {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        while self.pos >= self.buf.len() {
            self.buf = self.rx.recv().ok()?;
            self.pos = 0;
        }
        let s = self.buf[self.pos];
        self.pos += 1;
        Some(s)
    }
}

impl Source for PipeSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        44100
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub struct AudioEngine {
    out: Option<(OutputStream, OutputStreamHandle)>,
    playing: HashMap<u64, (Sink, Child)>,
}

/// What one clip needs to sound right.
pub struct ClipSound<'a> {
    pub clip: u64,
    pub path: &'a Path,
    pub src_in: f64,
    pub src_len: f64,
    pub speed: f64,
    pub reverse: bool,
    pub volume_db: f32,
    pub fade_in: f64,
    pub fade_out: f64,
    pub dur: f64,
    /// Seconds into the clip (timeline time) to start from.
    pub offset: f64,
}

pub fn atempo_chain(speed: f64) -> String {
    let mut s = speed;
    let mut parts = vec![];
    while s > 2.0 {
        parts.push("atempo=2.0".to_string());
        s /= 2.0;
    }
    while s < 0.5 {
        parts.push("atempo=0.5".to_string());
        s /= 0.5;
    }
    if (s - 1.0).abs() > 1e-6 {
        parts.push(format!("atempo={s:.6}"));
    }
    parts.join(",")
}

/// The sound filters of a clip in clip-local time (shared with the export).
pub fn clip_audio_filters(reverse: bool, speed: f64, volume_db: f32, fade_in: f64, fade_out: f64, dur: f64) -> Vec<String> {
    let mut f = vec![];
    if reverse {
        f.push("areverse".to_string());
    }
    let at = atempo_chain(speed);
    if !at.is_empty() {
        f.push(at);
    }
    if volume_db.abs() > 0.01 {
        f.push(format!("volume={volume_db:.1}dB"));
    }
    if fade_in > 0.0 {
        f.push(format!("afade=t=in:st=0:d={fade_in:.3}"));
    }
    if fade_out > 0.0 {
        f.push(format!("afade=t=out:st={:.3}:d={fade_out:.3}", (dur - fade_out).max(0.0)));
    }
    f
}

impl AudioEngine {
    pub fn new() -> AudioEngine {
        AudioEngine { out: None, playing: HashMap::new() }
    }
    pub fn is_playing(&self, clip: u64) -> bool {
        self.playing.contains_key(&clip)
    }
    pub fn stop_all(&mut self) {
        for (_, (sink, mut child)) in self.playing.drain() {
            sink.stop();
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    /// Stop clips that aren't in `keep`.
    pub fn retain(&mut self, keep: &[u64]) {
        let gone: Vec<u64> = self.playing.keys().filter(|k| !keep.contains(k)).cloned().collect();
        for k in gone {
            if let Some((sink, mut child)) = self.playing.remove(&k) {
                sink.stop();
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
    pub fn start(&mut self, s: ClipSound) {
        let Some(ff) = tool("ffmpeg") else { return };
        if self.out.is_none() {
            self.out = OutputStream::try_default().ok();
        }
        let Some((_, handle)) = self.out.as_ref() else { return };
        let mut filters = clip_audio_filters(s.reverse, s.speed, s.volume_db, s.fade_in, s.fade_out, s.dur);
        if s.offset > 0.001 {
            filters.push(format!("atrim=start={:.3}", s.offset));
        }
        let mut cmd = command(&ff);
        cmd.args(["-v", "error", "-ss", &format!("{:.3}", s.src_in), "-t", &format!("{:.3}", s.src_len)])
            .arg("-i")
            .arg(s.path)
            .arg("-vn");
        if !filters.is_empty() {
            cmd.args(["-af", &filters.join(",")]);
        }
        cmd.args(["-f", "s16le", "-ac", "2", "-ar", "44100", "-"]).stdout(Stdio::piped()).stderr(Stdio::null());
        let Ok(mut child) = cmd.spawn() else { return };
        let Some(stdout) = child.stdout.take() else { return };
        let (tx, rx) = sync_channel::<Vec<i16>>(32);
        std::thread::spawn(move || {
            let mut r = BufReader::with_capacity(1 << 16, stdout);
            loop {
                let mut b = vec![0u8; 8820];
                let mut got = 0;
                while got < b.len() {
                    match r.read(&mut b[got..]) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => got += n,
                    }
                }
                if got < 2 {
                    return;
                }
                let v: Vec<i16> = b[..got - got % 2].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect();
                if tx.send(v).is_err() {
                    return;
                }
                if got < b.len() {
                    return;
                }
            }
        });
        let Ok(sink) = Sink::try_new(handle) else { return };
        sink.append(PipeSource { rx, buf: vec![], pos: 0 });
        self.playing.insert(s.clip, (sink, child));
    }
}
