//! What happened in each clip and where, so the player can go straight to it,
//! and which clips are still waiting to be looked at after a game.
//!
//! The recorder process writes the file; the window only reads it.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use outburst_recorder::{data_dir, fullscreen_app, Program, Settings};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    /// File name.
    clip: String,
    /// Seconds into the clip. Not known for clips saved with the hotkey.
    pub at: Option<f64>,
    /// A sound like "laughter", an event like "Double kill", or empty.
    pub what: String,
    /// The user and the call both reacted.
    #[serde(default)]
    pub together: bool,
    /// For picking highlights: 0 is barely worth a clip, 1 is good.
    strength: f32,
    /// Unix time in seconds.
    saved: u64,
    reviewed: bool,
}

/// Saving it yourself says a lot, but a really loud laugh can still beat it.
pub const BY_HAND: f32 = 1.0;
/// One person can laugh at anything. Everyone at once rarely does.
const TOGETHER: f32 = 1.0;
const KEEP: usize = 500;
/// A longer break than this starts another evening.
const BREAK: u64 = 4 * 3600;
/// After this long, nobody wants to be reminded.
const STALE: u64 = 3 * 24 * 3600;
/// Shown first, when there are more clips than this.
const HIGHLIGHTS: usize = 3;

static FILE: Mutex<()> = Mutex::new(());

fn path() -> PathBuf {
    data_dir().join("moments.json")
}

fn name(clip: &Path) -> String {
    clip.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn load() -> Vec<Moment> {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn change(f: impl FnOnce(&mut Vec<Moment>)) {
    let _one_at_a_time = FILE.lock().unwrap();
    let mut all = load();
    f(&mut all);
    let extra = all.len().saturating_sub(KEEP);
    all.drain(..extra);
    // The window may be reading it right now, so replace it in one go.
    let tmp = path().with_extension("tmp");
    let json = serde_json::to_vec(&all).unwrap_or_default();
    if let Err(e) = std::fs::write(&tmp, json).and_then(|()| std::fs::rename(&tmp, path())) {
        log::warn!("moments: {e}");
    }
}

/// A clip was saved. `before_end` is how long before its end the moment was;
/// a clip can start later than asked, so counting from the end is exact.
pub fn saved(clip: &Path, what: &str, together: bool, before_end: Option<f64>, strength: f32) {
    let at = before_end.and_then(|b| Some((outburst_encode::probe_duration(clip)? - b).max(0.0)));
    let strength = strength + if together { TOGETHER } else { 0.0 };
    let m = Moment { clip: name(clip), at, what: what.into(), together, strength, saved: now(), reviewed: false };
    change(|all| all.push(m));
}

pub fn renamed(from: &Path, to: &Path) {
    let from = name(from);
    change(|all| all.iter_mut().filter(|m| m.clip == from).for_each(|m| m.clip = name(to)));
}

pub fn reviewed(clips: &[PathBuf]) {
    let names: Vec<String> = clips.iter().map(|c| name(c)).collect();
    change(|all| all.iter_mut().filter(|m| names.contains(&m.clip)).for_each(|m| m.reviewed = true));
}

/// For the library: finds a clip's moment and its place in the review.
pub struct Moments {
    all: Vec<Moment>,
    review: Vec<String>,
}

impl Moments {
    pub fn read(dir: &Path) -> Self {
        let all = load();
        let review = to_review(&all, now(), |clip| dir.join(clip).is_file());
        Self { all, review }
    }

    pub fn of(&self, clip: &Path) -> Option<&Moment> {
        let clip = name(clip);
        self.all.iter().rev().find(|m| m.clip == clip)
    }

    pub fn place(&self, clip: &Path) -> Option<usize> {
        let clip = name(clip);
        self.review.iter().position(|c| *c == clip)
    }
}

/// The last evening's clips nobody has looked at, highlights first and the
/// rest in order.
fn to_review(all: &[Moment], now: u64, exists: impl Fn(&str) -> bool) -> Vec<String> {
    let Some(last) = all.last().filter(|m| now.saturating_sub(m.saved) < STALE) else { return Vec::new() };
    let mut later = last.saved;
    let evening = all.iter().rev().take_while(|m| {
        let same = later.saturating_sub(m.saved) < BREAK;
        later = m.saved;
        same
    });
    let mut out: Vec<&Moment> = evening.filter(|m| !m.reviewed && exists(&m.clip)).collect();
    out.reverse();
    if out.len() > HIGHLIGHTS {
        let mut best = out.clone();
        best.sort_by(|a, b| b.strength.total_cmp(&a.strength));
        best.truncate(HIGHLIGHTS);
        out.retain(|m| !best.contains(m));
        best.append(&mut out);
        out = best;
    }
    out.into_iter().map(|m| m.clip.clone()).collect()
}

/// Games with new clips that are still running.
static PLAYING: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Called for every clip. If it's from a game, or anything fullscreen, offers a
/// review once that's closed. Never during another one.
pub fn watch_game() {
    let Some(pid) = crate::games::in_front(&Settings::load()).or_else(fullscreen_app) else { return };
    {
        let mut playing = PLAYING.lock().unwrap();
        if playing.contains(&pid) {
            return;
        }
        playing.push(pid);
    }
    std::thread::spawn(move || {
        let game = Program::open(pid);
        while game.as_ref().is_some_and(Program::running) {
            std::thread::sleep(Duration::from_secs(1));
        }
        PLAYING.lock().unwrap().retain(|p| *p != pid);
        if game.is_none() {
            return;
        }
        std::thread::sleep(Duration::from_secs(4));
        while crate::games::busy(&Settings::load()) {
            std::thread::sleep(Duration::from_secs(5));
        }
        let s = Settings::load();
        if s.review_popup && PLAYING.lock().unwrap().is_empty() {
            let n = Moments::read(&s.output_dir).review.len();
            if n > 0 {
                crate::tray::offer_review(n);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 1_000_000;

    fn clips(list: &[(u64, f32)]) -> Vec<Moment> {
        list.iter()
            .enumerate()
            .map(|(i, (saved, strength))| Moment { clip: i.to_string(), at: None, what: String::new(), together: false, strength: *strength, saved: DAY + saved, reviewed: false })
            .collect()
    }

    fn order(all: &[Moment]) -> String {
        to_review(all, DAY + 40_000, |_| true).concat()
    }

    #[test]
    fn highlights_first_then_in_order() {
        assert_eq!(order(&clips(&[(0, 0.1), (60, 0.9), (120, 0.2), (180, 1.5), (240, 0.5)])), "31402");
        assert_eq!(order(&clips(&[(0, 0.1), (60, 0.9), (120, 0.2)])), "012", "few enough to just watch in order");
    }

    #[test]
    fn only_the_last_evening() {
        // Five hours apart, then three: the second break doesn't split it.
        assert_eq!(order(&clips(&[(0, 0.5), (18_000, 0.5), (28_800, 0.5)])), "12");
        assert!(to_review(&clips(&[(0, 0.5)]), DAY + STALE, |_| true).is_empty());
    }

    #[test]
    fn skips_what_was_seen_or_deleted() {
        let mut all = clips(&[(0, 0.5), (60, 0.5), (120, 0.5)]);
        all[2].reviewed = true;
        assert_eq!(to_review(&all, DAY + 200, |c| c != "0"), ["1"]);
        all.iter_mut().for_each(|m| m.reviewed = true);
        assert_eq!(order(&all), "");
    }
}
