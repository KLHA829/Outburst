//! Runs recordings through the detector with the default settings and prints
//! the highest score of each sound and when a clip would have been saved.
//! Needs vendor\ from scripts\setup.ps1 and 16 kHz mono 16-bit WAVs:
//!
//!   ffmpeg -i in.mp4 -ac 1 -ar 16000 out.wav
//!   cargo run -p outburst-recorder --example voice_file -- out.wav
//!
//! Join files with + to play them as separate sources: me.wav+friends.wav
use std::path::Path;

use outburst_recorder::voice::{Classifier, Sound, Trigger, HOP, VOICE_RATE, WINDOW};
use outburst_recorder::Settings;

fn samples(path: &str) -> anyhow::Result<Vec<f32>> {
    let b = std::fs::read(path)?;
    anyhow::ensure!(b.len() > 44 && b[22..24] == [1, 0] && b[24..28] == VOICE_RATE.to_le_bytes() && b[34..36] == [16, 0], "{path} isn't 16 kHz mono 16-bit");
    let data = b.windows(4).position(|w| w == b"data").map_or(b.len(), |i| i + 8);
    Ok(b[data.min(b.len())..].chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).collect())
}

fn main() -> anyhow::Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut classifier = Classifier::load_from(&root.join("vendor/voice/onnxruntime.dll"), &root.join("models/voice.onnx"))?;
    let cfg = Settings::default().voice_trigger();
    for path in std::env::args().skip(1) {
        let mut sources = path.split('+').map(samples).collect::<anyhow::Result<Vec<_>>>()?;
        // Room for the wait after a sound near the end.
        let len = sources.iter().map(Vec::len).max().unwrap_or(0) + VOICE_RATE as usize * 8;
        sources.iter_mut().for_each(|s| s.resize(len, 0.0));
        let (mut trigger, mut top, mut clips) = (Trigger::default(), [0.0f32; Sound::ALL.len()], Vec::new());
        for end in (WINDOW..=len).step_by(HOP) {
            let now = end as i64 * 10_000_000 / VOICE_RATE as i64;
            let scores = sources.iter().map(|s| classifier.scores(&s[end - WINDOW..end])).collect::<anyhow::Result<Vec<_>>>()?;
            for s in &scores {
                top.iter_mut().zip(s).for_each(|(t, s)| *t = t.max(*s));
            }
            if let Some(m) = trigger.step(now, &scores, &cfg) {
                clips.push(format!("{} at {:.1}s", m.sound.label(), m.end as f64 / 1e7 - cfg.delay_secs as f64));
            }
        }
        println!("{path}: {top:.4?} {}", if clips.is_empty() { "no clip".into() } else { clips.join(", ") });
    }
    Ok(())
}
