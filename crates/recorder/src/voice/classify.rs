//! The sound model on the CPU, about twice a second, on its own low-priority thread.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{anyhow, ensure, Context, Result};
use ort::session::Session;
use ort::value::TensorRef;
use serde::Serialize;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};

use super::trigger::{Moment, Phase, Scores, Trigger, TriggerConfig};
use super::SampleRing;
use crate::clock::now_100ns;

/// What the model hears at once: 2 s at 16 kHz.
pub const WINDOW: usize = 32_000;
/// How often it listens: every 0.48 s.
pub const HOP: usize = 7_680;
/// Scores kept for `Detector::peaks_since`, about half a minute.
const HISTORY: usize = 64;
/// The model's own answer where each sound is worth a clip, in the order of
/// `Sound::ALL`. Measured on recordings it wasn't trained on.
const LINES: Scores = [0.65, 0.5, 0.5, 0.58, 0.2];
/// Where those lines are put: the default sensitivity.
const DEFAULT: f32 = 0.2;
/// Peak below this (-60 dB) is silence; nothing to classify.
const SILENCE: f32 = 0.001;

/// Moves a probability so that `line` becomes the default threshold. Sounds the
/// model is more careful about can then share one sensitivity.
fn calibrated(p: f32, line: f32) -> f32 {
    let odds = |x: f32| x.clamp(1e-6, 1.0 - 1e-6) / (1.0 - x.clamp(1e-6, 1.0 - 1e-6));
    let o = odds(p) / odds(line) * odds(DEFAULT);
    o / (1.0 + o)
}

pub struct Classifier {
    session: Session,
}

impl Classifier {
    /// `dir` holds onnxruntime.dll and voice.onnx. The full path matters:
    /// Windows has an older onnxruntime.dll of its own in System32.
    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_from(&dir.join("onnxruntime.dll"), &dir.join("voice.onnx"))
    }

    pub fn load_from(dll: &Path, model: &Path) -> Result<Self> {
        for f in [dll, model] {
            ensure!(f.is_file(), "{} is missing", f.display());
        }
        // Only the first call in a process does anything.
        ort::init_from(dll).map_err(|e| anyhow!("onnxruntime.dll: {e}"))?.with_telemetry(false).commit();
        // One thread, which is this one: no pool that could compete with a game.
        let session = (|| Session::builder()?.with_intra_threads(1)?.with_inter_threads(1)?.commit_from_file(model))()
            .map_err(|e: ort::Error| anyhow!("voice.onnx: {e}"))?;
        Ok(Self { session })
    }

    /// Scores for exactly `WINDOW` samples of 16 kHz mono.
    pub fn scores(&mut self, window: &[f32]) -> Result<Scores> {
        ensure!(window.len() == WINDOW, "window of {} samples", window.len());
        if window.iter().all(|x| x.abs() < SILENCE) {
            return Ok(Scores::default());
        }
        let input = TensorRef::from_array_view(([WINDOW], window))?;
        let out = self.session.run(ort::inputs![input])?;
        let (_, all) = out[0].try_extract_tensor::<f32>()?;
        ensure!(all.len() == LINES.len(), "expected {} scores, got {}", LINES.len(), all.len());
        Ok(std::array::from_fn(|i| calibrated(all[i], LINES[i])))
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DetectorStatus {
    /// False until the model has loaded.
    pub ready: bool,
    pub error: Option<String>,
    /// Smoothed, from whichever source is the most confident. This is what
    /// the threshold is compared with.
    pub scores: Scores,
    #[serde(flatten)]
    pub phase: Phase,
    /// How long classifying every source took last time.
    pub took_ms: f32,
    /// Smoothed scores and when they were heard, oldest first.
    #[serde(skip)]
    history: VecDeque<(i64, Scores)>,
}

/// Watches every source until dropped.
pub struct Detector {
    status: Arc<Mutex<DetectorStatus>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Detector {
    /// `config` is asked every time, so changes apply right away. `on_moment`
    /// runs on the detector's thread and shouldn't block it.
    pub fn start(
        dir: PathBuf,
        rings: Arc<Mutex<Vec<SampleRing>>>,
        config: impl Fn() -> TriggerConfig + Send + 'static,
        on_moment: impl Fn(Moment) + Send + 'static,
    ) -> Result<Self> {
        let status = Arc::new(Mutex::new(DetectorStatus {
            ready: false,
            error: None,
            scores: Scores::default(),
            phase: Phase::Watching,
            took_ms: 0.0,
            history: VecDeque::new(),
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let (st, s) = (status.clone(), stop.clone());
        let thread = std::thread::Builder::new().name("voice-detector".into()).spawn(move || {
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            if let Err(e) = watch(&dir, &rings, &config, &on_moment, &st, &s) {
                log::error!("voice detector: {e:#}");
                st.lock().unwrap().error = Some(format!("{e:#}"));
            }
        })?;
        Ok(Self { status, stop, thread: Some(thread) })
    }

    /// The highest score of each sound in the last `secs`.
    pub fn peaks(&self, secs: i64) -> Scores {
        let from = now_100ns() - secs * 10_000_000;
        let st = self.status.lock().unwrap();
        std::array::from_fn(|i| st.history.iter().filter(|(t, _)| *t >= from).map(|(_, s)| s[i]).fold(0.0, f32::max))
    }

    pub fn status(&self) -> DetectorStatus {
        self.status.lock().unwrap().clone()
    }
}

impl Drop for Detector {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn watch(
    dir: &Path,
    rings: &Mutex<Vec<SampleRing>>,
    config: &dyn Fn() -> TriggerConfig,
    on_moment: &dyn Fn(Moment),
    status: &Mutex<DetectorStatus>,
    stop: &AtomicBool,
) -> Result<()> {
    let mut classifier = Classifier::load(dir).context("couldn't load the sound model")?;
    log::info!("voice detector ready");
    status.lock().unwrap().ready = true;
    let mut trigger = Trigger::default();
    let mut windows = vec![vec![0.0; WINDOW]; rings.lock().unwrap().len()];
    let mut end = WINDOW as u64;
    while !stop.load(Ordering::Relaxed) {
        let ready = {
            let r = rings.lock().unwrap();
            let written = r.iter().map(SampleRing::written).min().unwrap_or(0);
            // After a stall, carry on with the newest audio.
            if written > end + HOP as u64 * 2 {
                end = written;
            }
            for (ring, window) in r.iter().zip(&mut windows).filter(|_| written >= end) {
                if !ring.read(end, window) {
                    window.fill(0.0);
                }
            }
            written >= end
        };
        if !ready {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        end += HOP as u64;

        let t = Instant::now();
        let scores = windows.iter().map(|w| classifier.scores(w)).collect::<Result<Vec<_>>>()?;
        let took_ms = t.elapsed().as_secs_f32() * 1000.0;
        let (now, cfg) = (now_100ns(), config());
        let moment = trigger.step(now, &scores, &cfg);
        {
            let mut st = status.lock().unwrap();
            (st.scores, st.phase, st.took_ms) = (trigger.smoothed(), trigger.phase(now, &cfg), took_ms);
            let heard = (now, st.scores);
            st.history.push_back(heard);
            if st.history.len() > HISTORY {
                st.history.pop_front();
            }
        }
        if let Some(m) = moment {
            on_moment(m);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_becomes_the_default_sensitivity() {
        for line in [0.05, 0.5, 0.9] {
            assert!((calibrated(line, line) - DEFAULT).abs() < 1e-4);
            assert!(calibrated(line * 0.9, line) < DEFAULT && calibrated(1.0, line) > 0.99 && calibrated(0.0, line) < 0.01);
        }
        assert!((calibrated(0.37, DEFAULT) - 0.37).abs() < 1e-4, "same line, same score");
    }

    /// Needs vendor\\ from scripts\\setup.ps1, like the build itself.
    #[test]
    fn the_model_loads_and_ignores_noise() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut c = Classifier::load_from(&root.join("vendor/voice/onnxruntime.dll"), &root.join("models/voice.onnx")).unwrap();
        assert_eq!(c.scores(&vec![0.0; WINDOW]).unwrap(), Scores::default());
        let mut seed = 1u32;
        let hiss: Vec<f32> = (0..WINDOW).map(|_| { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seed >> 16) as f32 / 65_536.0 * 0.04 - 0.02 }).collect();
        let s = c.scores(&hiss).unwrap();
        assert!(s.iter().all(|x| x.is_finite() && *x < DEFAULT), "{s:?}");
        assert!(c.scores(&[0.0; 10]).is_err());
    }
}
