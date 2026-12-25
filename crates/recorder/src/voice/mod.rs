//! Listens to voices only (the microphone and one voice chat app), separately
//! from what clips record, so laughter and shouting can trigger a clip.

mod capture;
mod classify;
mod trigger;
mod tune;

pub use capture::{SampleRing, SourceLevel, VoiceCapture, VOICE_RATE};
pub use classify::{Classifier, Detector, DetectorStatus, HOP, WINDOW};
pub use trigger::{Moment, Phase, Scores, Sound, Trigger, TriggerConfig};
pub use tune::{tune, Example};
