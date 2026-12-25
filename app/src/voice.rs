//! Runs the voice listener while the settings ask for it, and saves a clip for
//! each moment it finds.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use outburst_recorder::voice::{Detector, Moment, Sound, TriggerConfig, VoiceCapture};
use outburst_recorder::{foreground_title, Recorder, Settings, SourceSpec};
use serde_json::{json, Value};

use crate::{learn, moments};

struct Running {
    sources: Vec<SourceSpec>,
    // Before `capture`, so it's dropped first.
    detector: Detector,
    capture: VoiceCapture,
}

struct Saved {
    sound: Sound,
    /// Unix time in seconds.
    at: u64,
    clip: Option<PathBuf>,
    error: Option<String>,
}

const KEEP: usize = 5;

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);
/// Newest first.
static RECENT: Mutex<VecDeque<Saved>> = Mutex::new(VecDeque::new());

/// Starts, stops or restarts the listener, if the settings changed what it
/// listens to. Off means the microphone is really closed, not just ignored.
pub fn apply(rec: &Arc<Recorder>) {
    let s = rec.settings();
    let wanted = s.voice_enabled.then(|| s.voice_sources());
    let mut running = RUNNING.lock().unwrap();
    if running.as_ref().map(|r| &r.sources) == wanted.as_ref() {
        return;
    }
    *running = None;
    let Some(sources) = wanted else { return };
    match start(rec, sources) {
        Ok(r) => *running = Some(r),
        Err(e) => log::error!("voice listener: {e:#}"),
    }
}

fn start(rec: &Arc<Recorder>, sources: Vec<SourceSpec>) -> Result<Running> {
    let dir = std::env::current_exe()?.parent().context("program folder")?.to_path_buf();
    let capture = VoiceCapture::start(sources.clone())?;
    let (settings, saver) = (rec.clone(), rec.clone());
    let detector = Detector::start(
        dir,
        capture.rings(),
        move || {
            let s = settings.settings();
            TriggerConfig { thresholds: learn::thresholds(&s), ..s.voice_trigger() }
        },
        move |m| {
            let rec = saver.clone();
            // Writing a big clip takes a moment; keep listening meanwhile.
            std::thread::spawn(move || save(&rec, m));
        },
    )?;
    Ok(Running { sources, detector, capture })
}

fn save(rec: &Recorder, m: Moment) {
    let result = rec.save_event_clip(&foreground_title(), m.sound.label(), m.end, m.secs);
    match &result {
        Ok(p) => {
            log::info!("voice clip: {} ({:.2})", p.display(), m.score);
            let line = learn::thresholds(&rec.settings())[m.sound as usize];
            learn::saved(p, m.sound, m.score);
            moments::saved(p, m.sound.id(), m.together, Some((m.end - m.peak) as f64 / 1e7), (m.score / line).ln().max(0.0));
        }
        Err(e) => log::warn!("voice clip: {e:#}"),
    }
    let at = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let mut recent = RECENT.lock().unwrap();
    recent.push_front(Saved { sound: m.sound, at, error: result.as_ref().err().map(|e| format!("{e:#}")), clip: result.ok() });
    recent.truncate(KEEP);
}

pub fn renamed(from: &Path, to: &Path) {
    for s in RECENT.lock().unwrap().iter_mut().filter(|s| s.clip.as_deref() == Some(from)) {
        s.clip = Some(to.to_path_buf());
    }
    learn::renamed(from, to);
    moments::renamed(from, to);
}

/// Saving by hand hints at a missed moment, if one of the sounds came close.
pub fn saved_by_hand(clip: &Path) {
    let peaks = RUNNING.lock().unwrap().as_ref().map(|r| r.detector.peaks(20));
    if let Some(p) = peaks {
        learn::saved_by_hand(clip, &p, &Settings::load());
    }
}

/// For the Voice page. The first source is always the microphone.
pub fn status(rec: &Recorder) -> Value {
    let recent: Vec<Value> = RECENT
        .lock()
        .unwrap()
        .iter()
        .map(|s| json!({ "sound": s.sound, "at": s.at, "clip": s.clip, "error": s.error, "good": s.clip.as_deref().and_then(learn::rating) }))
        .collect();
    let running = RUNNING.lock().unwrap();
    json!({
        "listening": running.is_some(),
        "sources": running.as_ref().map(|r| r.capture.levels()).unwrap_or_default(),
        "detector": running.as_ref().map(|r| r.detector.status()),
        "recent": recent,
        "learning": learn::status(&rec.settings()),
    })
}
