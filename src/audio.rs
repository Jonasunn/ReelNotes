//! Hljóð: ffmpeg afkóðar hljóðrásina í 16 bita PCM sem rodio spilar.

use crate::media::{command, Tools};
use rodio::{OutputStream, OutputStreamHandle, Sink, Source};
use std::io::{BufReader, Read};
use std::path::Path;
use std::process::{Child, ChildStdout, Stdio};
use std::time::Duration;

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;

struct PcmSource {
    reader: BufReader<ChildStdout>,
}

impl Iterator for PcmSource {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        let mut b = [0u8; 2];
        self.reader.read_exact(&mut b).ok()?;
        Some(i16::from_le_bytes(b))
    }
}

impl Source for PcmSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        CHANNELS
    }
    fn sample_rate(&self) -> u32 {
        RATE
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

pub struct AudioOut {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Option<Sink>,
    child: Option<Child>,
}

impl AudioOut {
    pub fn new() -> Option<AudioOut> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        Some(AudioOut { _stream: stream, handle, sink: None, child: None })
    }

    pub fn start(&mut self, tools: &Tools, path: &Path, seconds: f64, volume: f32) {
        self.start_filtered(tools, path, seconds, volume, None);
    }

    /// Eins og `start`, úr þessari hljóðrás skráarinnar (tungumál), ef valin.
    pub fn start_track(&mut self, tools: &Tools, path: &Path, seconds: f64, volume: f32, track: Option<usize>) {
        self.start_full(tools, path, seconds, volume, None, track);
    }

    /// Eins og `start`, með ffmpeg-hljóðsíu (t.d. `atempo=2.0` fyrir hraða klippu).
    pub fn start_filtered(&mut self, tools: &Tools, path: &Path, seconds: f64, volume: f32, filter: Option<&str>) {
        self.start_full(tools, path, seconds, volume, filter, None);
    }

    fn start_full(&mut self, tools: &Tools, path: &Path, seconds: f64, volume: f32, filter: Option<&str>, track: Option<usize>) {
        self.stop();
        let mut cmd = command(&tools.ffmpeg);
        cmd.args(["-hide_banner", "-loglevel", "error", "-nostdin"])
            .args(["-ss", &format!("{:.4}", seconds.max(0.0))])
            .arg("-i")
            .arg(path)
            .args(["-vn", "-sn"]);
        if let Some(n) = track {
            cmd.args(["-map", &format!("0:a:{n}")]);
        }
        if let Some(f) = filter {
            cmd.args(["-af", f]);
        }
        let child = cmd
            .args(["-f", "s16le", "-acodec", "pcm_s16le"])
            .args(["-ac", &CHANNELS.to_string(), "-ar", &RATE.to_string(), "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let Ok(mut child) = child else { return };
        let Some(out) = child.stdout.take() else { return };
        let Ok(sink) = Sink::try_new(&self.handle) else { return };
        sink.set_volume(volume);
        sink.append(PcmSource { reader: BufReader::with_capacity(64 * 1024, out) });
        self.sink = Some(sink);
        self.child = Some(child);
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    pub fn set_volume(&self, v: f32) {
        if let Some(s) = &self.sink {
            s.set_volume(v);
        }
    }
}

impl Drop for AudioOut {
    fn drop(&mut self) {
        self.stop();
    }
}
