//! Resamples each voice source to 16 kHz mono for the classifier. They stay
//! apart, so one person talking can't hide another one laughing.
//!
//! The WASAPI streams are the ones clips use (`audio::Source`), but opened a
//! second time on their own threads: this works while recording is paused, and
//! nothing here can hold up the recorder.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use anyhow::{bail, Result};
use serde::Serialize;

use crate::audio::{Source, SourceSpec, CH, MIX_LATENCY};
use crate::clock::{now_100ns, sample_at, SAMPLE_RATE};

/// Sample rate of the rings, in Hz.
pub const VOICE_RATE: u32 = 16_000;
const DECIMATE: usize = SAMPLE_RATE as usize / VOICE_RATE as usize;
const RING_SECS: usize = 5;
/// After a longer stall than this (the PC slept), skip ahead instead of
/// catching up on silence.
const MAX_BLOCK: i64 = SAMPLE_RATE;
/// Frames per entry of `SourceLevel::peaks`: 20 ms.
const PEAK_FRAMES: usize = SAMPLE_RATE as usize / 50;
const PEAKS_KEPT: usize = 50;

/// The newest few seconds of audio. Writing never waits for a reader: when
/// it's full, the oldest samples go.
pub struct SampleRing {
    data: VecDeque<f32>,
    capacity: usize,
    written: u64,
}

impl SampleRing {
    pub fn new(capacity: usize) -> Self {
        Self { data: VecDeque::with_capacity(capacity), capacity, written: 0 }
    }

    /// Samples written since the start, which is also the position after the newest one.
    pub fn written(&self) -> u64 {
        self.written
    }

    fn push(&mut self, samples: &[f32]) {
        self.written += samples.len() as u64;
        let samples = &samples[samples.len().saturating_sub(self.capacity)..];
        let excess = (self.data.len() + samples.len()).saturating_sub(self.capacity);
        self.data.drain(..excess);
        self.data.extend(samples);
    }

    /// Copies the samples right before position `end` into `out`. False, with
    /// `out` untouched, if they aren't all there yet or are already gone.
    pub fn read(&self, end: u64, out: &mut [f32]) -> bool {
        let oldest = self.written - self.data.len() as u64;
        let Some(start) = end.checked_sub(out.len() as u64) else { return false };
        if end > self.written || start < oldest {
            return false;
        }
        for (o, s) in out.iter_mut().zip(self.data.range((start - oldest) as usize..)) {
            *o = *s;
        }
        true
    }
}

/// 48 kHz to 16 kHz: a windowed-sinc low-pass, evaluated at every third
/// sample. Without it, everything above 8 kHz would fold into the voice range.
struct Decimator {
    taps: Vec<f32>,
    pending: Vec<f32>,
}

impl Decimator {
    const TAPS: usize = 127;
    const CUTOFF_HZ: f64 = 7_400.0;

    fn new() -> Self {
        use std::f64::consts::PI;
        let fc = Self::CUTOFF_HZ / SAMPLE_RATE as f64;
        let mid = (Self::TAPS - 1) as f64 / 2.0;
        let taps: Vec<f64> = (0..Self::TAPS)
            .map(|i| {
                let x = i as f64 - mid;
                let sinc = if x == 0.0 { 2.0 * fc } else { (2.0 * PI * fc * x).sin() / (PI * x) };
                sinc * (0.54 - 0.46 * (2.0 * PI * i as f64 / (Self::TAPS - 1) as f64).cos())
            })
            .collect();
        let gain: f64 = taps.iter().sum();
        Self { taps: taps.iter().map(|t| (t / gain) as f32).collect(), pending: vec![0.0; Self::TAPS - 1] }
    }

    /// Appends the resampled `input` to `out`. Blocks can be any length.
    fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.pending.extend_from_slice(input);
        let mut at = 0;
        while at + Self::TAPS <= self.pending.len() {
            out.push(self.pending[at..at + Self::TAPS].iter().zip(&self.taps).map(|(x, t)| x * t).sum());
            at += DECIMATE;
        }
        self.pending.drain(..at);
    }
}

/// Replaces `mono` with interleaved stereo mixed down, and returns its RMS level.
fn to_mono(stereo: &[f32], mono: &mut Vec<f32>) -> f32 {
    mono.clear();
    mono.extend(stereo.chunks_exact(CH).map(|frame| {
        let x = (frame[0] + frame[1]) * 0.5;
        // One bad sample from a driver would otherwise poison the filter.
        if x.is_finite() { x.clamp(-1.0, 1.0) } else { 0.0 }
    }));
    let energy: f64 = mono.iter().map(|x| (x * x) as f64).sum();
    (energy / mono.len().max(1) as f64).sqrt() as f32
}

#[derive(Clone, Debug, Serialize)]
pub struct SourceLevel {
    pub title: String,
    /// False while the device is missing or the app isn't running.
    pub live: bool,
    /// RMS from 0 to 1, falling off smoothly.
    pub level: f32,
    /// Loudest sample of each 20 ms over the last second, oldest first.
    pub peaks: Vec<f32>,
    /// How many peaks there have been in total, to line up two readings.
    pub position: u64,
}

#[derive(Default)]
struct Peaks {
    done: VecDeque<f32>,
    position: u64,
    current: f32,
    frames: usize,
}

impl Peaks {
    fn push(&mut self, stereo: &[f32]) {
        for frame in stereo.chunks_exact(CH) {
            // `max` also ignores NaN.
            self.current = self.current.max(((frame[0] + frame[1]) * 0.5).abs());
            self.frames += 1;
            if self.frames == PEAK_FRAMES {
                if self.done.len() == PEAKS_KEPT {
                    self.done.pop_front();
                }
                self.done.push_back(self.current.min(1.0));
                self.position += 1;
                (self.current, self.frames) = (0.0, 0);
            }
        }
    }
}

struct Meter {
    title: String,
    live: Arc<AtomicBool>,
    level: AtomicU32,
    peaks: Mutex<Peaks>,
}

/// Captures until dropped.
pub struct VoiceCapture {
    rings: Arc<Mutex<Vec<SampleRing>>>,
    meters: Arc<Vec<Meter>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl VoiceCapture {
    /// A source that isn't available yet is silent and picked up once it is.
    pub fn start(specs: Vec<SourceSpec>) -> Result<Self> {
        if specs.is_empty() {
            bail!("no voice sources");
        }
        let origin = now_100ns();
        let sources: Vec<Source> = specs.into_iter().map(|s| Source::start(s, origin)).collect();
        let meters: Arc<Vec<Meter>> = Arc::new(
            sources.iter().map(|s| Meter { title: s.title.clone(), live: s.live.clone(), level: AtomicU32::new(0), peaks: Mutex::default() }).collect(),
        );
        let rings = Arc::new(Mutex::new(sources.iter().map(|_| SampleRing::new(VOICE_RATE as usize * RING_SECS)).collect()));
        let stop = Arc::new(AtomicBool::new(false));
        let (r, m, s) = (rings.clone(), meters.clone(), stop.clone());
        let thread = std::thread::Builder::new().name("voice-resampler".into()).spawn(move || resample_loop(&sources, origin, &r, &m, &s))?;
        Ok(Self { rings, meters, stop, thread: Some(thread) })
    }

    /// 16 kHz mono, one per source in the order given to `start` and always
    /// equally far along. Lock them only to copy samples out.
    pub fn rings(&self) -> Arc<Mutex<Vec<SampleRing>>> {
        self.rings.clone()
    }

    pub fn levels(&self) -> Vec<SourceLevel> {
        self.meters
            .iter()
            .map(|m| {
                let peaks = m.peaks.lock().unwrap();
                SourceLevel {
                    title: m.title.clone(),
                    live: m.live.load(Ordering::Relaxed),
                    level: f32::from_bits(m.level.load(Ordering::Relaxed)),
                    peaks: peaks.done.iter().copied().collect(),
                    position: peaks.position,
                }
            })
            .collect()
    }
}

impl Drop for VoiceCapture {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn resample_loop(sources: &[Source], origin: i64, rings: &Mutex<Vec<SampleRing>>, meters: &[Meter], stop: &AtomicBool) {
    let mut cursor = sample_at(now_100ns(), origin) - MIX_LATENCY;
    let mut decimators: Vec<Decimator> = sources.iter().map(|_| Decimator::new()).collect();
    let mut outs = vec![Vec::new(); sources.len()];
    let (mut stereo, mut mono) = (Vec::new(), Vec::new());
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(20));
        let target = sample_at(now_100ns(), origin) - MIX_LATENCY;
        if target <= cursor {
            continue;
        }
        cursor = cursor.max(target - MAX_BLOCK);
        let frames = (target - cursor) as usize;
        // About 300 ms for a meter to fall to a third.
        let decay = (-(frames as f32) / (SAMPLE_RATE as f32 * 0.3)).exp();
        for (((src, meter), decimator), out) in sources.iter().zip(meters).zip(&mut decimators).zip(&mut outs) {
            src.timeline.lock().unwrap().take(cursor, target, &mut stereo);
            let level = to_mono(&stereo, &mut mono);
            let shown = level.max(f32::from_bits(meter.level.load(Ordering::Relaxed)) * decay);
            meter.level.store(shown.to_bits(), Ordering::Relaxed);
            meter.peaks.lock().unwrap().push(&stereo);
            out.clear();
            decimator.process(&mono, out);
        }
        cursor = target;
        for (ring, out) in rings.lock().unwrap().iter_mut().zip(&outs) {
            ring.push(out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f64, len: usize) -> Vec<f32> {
        (0..len).map(|i| (2.0 * std::f64::consts::PI * hz * i as f64 / SAMPLE_RATE as f64).sin() as f32).collect()
    }

    /// RMS of a full-scale tone after resampling, past the filter's start-up.
    fn resampled_rms(hz: f64) -> f32 {
        let mut out = Vec::new();
        Decimator::new().process(&tone(hz, 48_000), &mut out);
        let s = &out[200..];
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn a_second_in_is_a_second_out() {
        let mut out = Vec::new();
        Decimator::new().process(&vec![0.5; 48_000], &mut out);
        assert_eq!(out.len(), VOICE_RATE as usize);
        assert!((out[8_000] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn keeps_voices_and_removes_what_would_alias() {
        for hz in [200.0, 1_000.0, 4_000.0, 6_500.0] {
            assert!((resampled_rms(hz) - 0.7071).abs() < 0.01, "{hz} Hz");
        }
        for hz in [8_500.0, 12_000.0, 15_000.0, 20_000.0] {
            assert!(resampled_rms(hz) < 0.005, "{hz} Hz");
        }
    }

    #[test]
    fn block_sizes_dont_change_the_result() {
        let input = tone(700.0, 10_000);
        let mut whole = Vec::new();
        Decimator::new().process(&input, &mut whole);
        let (mut d, mut parts) = (Decimator::new(), Vec::new());
        for block in input.chunks(961) {
            d.process(block, &mut parts);
        }
        assert_eq!(whole, parts);
    }

    #[test]
    fn ring_keeps_the_newest_and_knows_what_is_gone() {
        let mut r = SampleRing::new(4);
        r.push(&[1.0, 2.0, 3.0]);
        let mut out = [0.0; 2];
        assert!(r.read(3, &mut out));
        assert_eq!(out, [2.0, 3.0]);
        r.push(&[4.0, 5.0, 6.0]);
        assert_eq!((r.data.len(), r.written()), (4, 6));
        assert!(r.read(4, &mut out));
        assert_eq!(out, [3.0, 4.0]);
        assert!(!r.read(3, &mut out), "overwritten");
        assert!(!r.read(7, &mut out), "not written yet");
        assert!(!r.read(1, &mut out), "before the start");
        assert_eq!(out, [3.0, 4.0]);
        r.push(&[0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        assert_eq!((r.data.len(), r.written()), (4, 12));
        assert!(r.read(12, &mut out));
        assert_eq!(out, [4.0, 5.0]);
    }

    #[test]
    fn peaks_are_per_20_ms_whatever_the_block_size() {
        let mut p = Peaks::default();
        let mut audio = vec![0.0; PEAK_FRAMES * CH * 60];
        audio[PEAK_FRAMES * CH * 59 + 4..][..2].copy_from_slice(&[-0.5, -0.5]);
        for block in audio.chunks(700 * CH) {
            p.push(block);
        }
        assert_eq!((p.position, p.done.len(), p.frames), (60, PEAKS_KEPT, 0));
        assert_eq!((p.done[PEAKS_KEPT - 1], p.done[PEAKS_KEPT - 2]), (0.5, 0.0));
    }

    #[test]
    fn mono_survives_bad_and_too_loud_samples() {
        let mut mono = vec![9.0];
        let level = to_mono(&[0.2, 0.4, f32::NAN, 0.0, -0.3, -0.3, 3.0, 3.0], &mut mono);
        assert!((mono[0] - 0.3).abs() < 1e-6 && (mono[2] + 0.3).abs() < 1e-6);
        assert_eq!((mono.len(), mono[1], mono[3]), (4, 0.0, 1.0));
        assert!((level - 0.295f32.sqrt()).abs() < 1e-6);
    }
}
