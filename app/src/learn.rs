//! Remembers which voice clips were worth saving, to set the threshold of each
//! sound. Only scores and file names are kept, never audio. It belongs to the
//! recorder process; the window reports what the user does over IPC.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use outburst_recorder::voice::{tune, Example, Scores, Sound};
use outburst_recorder::Settings;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What a clip told us, from weakest to strongest.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sign {
    /// Saved with the hotkey, right after a sound that scored too low.
    Missed,
    /// Kept when going through the clips after a game.
    Kept,
    /// Deleted soon after it was saved.
    Deleted,
    /// Shared, exported, trimmed, joined, copied or made a favourite.
    Used,
    /// Rated by hand.
    Bad,
    Good,
}

impl Sign {
    fn good(self) -> bool {
        !matches!(self, Self::Deleted | Self::Bad)
    }

    fn weight(self) -> f32 {
        match self {
            Self::Missed => 0.4,
            Self::Kept | Self::Deleted => 0.6,
            Self::Used => 0.8,
            Self::Bad | Self::Good => 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Entry {
    /// File name.
    clip: String,
    sound: Sound,
    score: f32,
    /// Unix time in seconds.
    at: u64,
    sign: Option<Sign>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
struct Memory(Vec<Entry>);

/// The file. Scores of another sound model mean something else, so those
/// examples are left behind.
#[derive(Serialize, Deserialize)]
struct Stored<M> {
    model: u32,
    clips: M,
}

/// Goes up with every new sound model. The first one's file had no number.
const MODEL: u32 = 2;

fn read(file: &[u8]) -> Option<Memory> {
    serde_json::from_slice::<Stored<Memory>>(file).ok().filter(|s| s.model == MODEL).map(|s| s.clips)
}

/// Clips to remember. The oldest go first, so it follows changing habits.
const KEEP: usize = 200;
/// Newest examples used for each sound.
const RECENT: usize = 40;
/// Deleting an older clip is tidying up, not an opinion.
const SOON: u64 = 7 * 24 * 3600;
/// A missed moment scored at least this much of the threshold...
const NEAR: f32 = 0.5;
/// ...and this much on its own; talking gets close to it.
const FAINT: f32 = 0.08;

fn name(clip: &Path) -> String {
    clip.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

impl Memory {
    fn add(&mut self, clip: &Path, sound: Sound, score: f32, at: u64, sign: Option<Sign>) {
        self.0.push(Entry { clip: name(clip), sound, score, at, sign });
        let extra = self.0.len().saturating_sub(KEEP);
        self.0.drain(..extra);
    }

    /// True if that changed anything.
    fn rate(&mut self, clip: &Path, sign: Sign, now: u64) -> bool {
        let clip = name(clip);
        let Some(i) = self.0.iter().rposition(|e| e.clip == clip) else { return false };
        let e = &mut self.0[i];
        if sign == Sign::Deleted {
            if e.sign == Some(Sign::Missed) {
                self.0.remove(i);
                return true;
            }
            if now.saturating_sub(e.at) > SOON {
                return false;
            }
        }
        // A rating by hand can be changed by hand; otherwise the stronger one stays.
        let by_hand = matches!(sign, Sign::Bad | Sign::Good);
        if e.sign == Some(sign) || (!by_hand && e.sign.is_some_and(|old| old > sign)) {
            return false;
        }
        e.sign = Some(sign);
        true
    }

    fn forget(&mut self) {
        self.0.retain(|e| e.sign != Some(Sign::Missed));
        self.0.iter_mut().for_each(|e| e.sign = None);
    }

    fn examples(&self, sound: Sound) -> Vec<Example> {
        self.0
            .iter()
            .rev()
            .filter(|e| e.sound == sound)
            .filter_map(|e| e.sign.map(|s| Example { score: e.score, good: s.good(), weight: s.weight() }))
            .take(RECENT)
            .collect()
    }

    fn thresholds(&self, s: &Settings) -> Scores {
        Sound::ALL.map(|sound| {
            if s.voice_learn {
                tune(s.voice_threshold, &self.examples(sound))
            } else {
                s.voice_threshold
            }
        })
    }
}

/// The sound a hotkey clip suggests was missed: the one that got closest.
fn near_miss(peaks: &Scores, thresholds: &Scores, wanted: &[Sound]) -> Option<(Sound, f32)> {
    let mut best: Option<(Sound, f32, f32)> = None;
    for (i, sound) in Sound::ALL.into_iter().enumerate().filter(|(_, s)| wanted.contains(s)) {
        let (peak, close) = (peaks[i], peaks[i] / thresholds[i]);
        if close >= 1.0 {
            // It was heard, and the cooldown was the reason.
            return None;
        }
        if peak >= FAINT && close >= NEAR && best.is_none_or(|(_, _, c)| close > c) {
            best = Some((sound, peak, close));
        }
    }
    best.map(|(sound, peak, _)| (sound, peak))
}

static MEMORY: Mutex<Option<Memory>> = Mutex::new(None);

fn path() -> PathBuf {
    outburst_recorder::data_dir().join("voice_learning.json")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// `change` also returns whether there's something to write.
fn with<T>(change: impl FnOnce(&mut Memory) -> (T, bool)) -> T {
    let mut guard = MEMORY.lock().unwrap();
    let m = guard.get_or_insert_with(|| {
        std::fs::read(path()).ok().and_then(|b| read(&b)).unwrap_or_default()
    });
    let (out, changed) = change(m);
    if changed {
        let json = serde_json::to_vec(&Stored { model: MODEL, clips: &*m }).unwrap_or_default();
        if let Err(e) = std::fs::write(path(), json) {
            log::warn!("voice learning: {e}");
        }
    }
    out
}

/// A voice clip was saved.
pub fn saved(clip: &Path, sound: Sound, score: f32) {
    with(|m| (m.add(clip, sound, score, now(), None), true));
}

/// The user saved a clip themselves; `peaks` is what was heard just before.
pub fn saved_by_hand(clip: &Path, peaks: &Scores, s: &Settings) {
    if !s.voice_learn {
        return;
    }
    with(|m| match near_miss(peaks, &m.thresholds(s), &s.voice_sounds) {
        Some((sound, score)) => (m.add(clip, sound, score, now(), Some(Sign::Missed)), true),
        None => ((), false),
    });
}

pub fn rate(clip: &Path, sign: Sign) {
    with(|m| ((), m.rate(clip, sign, now())));
}

pub fn renamed(from: &Path, to: &Path) {
    let old = name(from);
    with(|m| {
        let mut changed = false;
        for e in m.0.iter_mut().filter(|e| e.clip == old) {
            e.clip = name(to);
            changed = true;
        }
        ((), changed)
    });
}

/// The clips stay known, so they can still be rated afterwards.
pub fn forget() {
    with(|m| (m.forget(), true));
}

/// What each sound has to score.
pub fn thresholds(s: &Settings) -> Scores {
    with(|m| (m.thresholds(s), false))
}

/// The user's own rating, if there is one.
pub fn rating(clip: &Path) -> Option<bool> {
    let clip = name(clip);
    let sign = with(|m| (m.0.iter().rev().find(|e| e.clip == clip).and_then(|e| e.sign), false))?;
    matches!(sign, Sign::Bad | Sign::Good).then(|| sign.good())
}

/// For the Voice page.
pub fn status(s: &Settings) -> Value {
    with(|m| {
        let clips: Vec<usize> = Sound::ALL.iter().map(|sound| m.examples(*sound).len()).collect();
        (json!({ "thresholds": m.thresholds(s), "clips": clips }), false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(n: usize) -> PathBuf {
        PathBuf::from(format!("C:\\clips\\Game {n} Laugh.mp4"))
    }

    fn with_clips(n: usize, score: f32) -> Memory {
        let mut m = Memory::default();
        (0..n).for_each(|i| m.add(&clip(i), Sound::Laughter, score, 1000, None));
        m
    }

    #[test]
    fn deleting_teaches_one_sound_only() {
        let (mut m, s) = (with_clips(4, 0.25), Settings::default());
        assert_eq!(m.thresholds(&s), [0.2; 5], "just saving says nothing");
        (0..4).for_each(|i| assert!(m.rate(&clip(i), Sign::Deleted, 1100)));
        let t = m.thresholds(&s);
        assert!(t[0] > 0.2);
        assert_eq!(t[1..], [0.2; 4]);
        assert_eq!(m.thresholds(&Settings { voice_learn: false, ..s }), [0.2; 5]);
    }

    #[test]
    fn stronger_signs_win() {
        let mut m = with_clips(1, 0.3);
        assert!(m.rate(&clip(0), Sign::Used, 1000));
        assert!(!m.rate(&clip(0), Sign::Deleted, 1000), "shared, then tidied up");
        assert!(m.rate(&clip(0), Sign::Good, 1000) && m.rate(&clip(0), Sign::Bad, 1000));
        assert!(!m.rate(&clip(0), Sign::Used, 1000));
        assert!(!m.rate(&clip(9), Sign::Bad, 1000), "not a voice clip");
    }

    #[test]
    fn deleting_an_old_clip_says_nothing() {
        let mut m = with_clips(1, 0.3);
        assert!(!m.rate(&clip(0), Sign::Deleted, 1000 + SOON + 1));
        assert_eq!(m.0[0].sign, None);
    }

    #[test]
    fn a_deleted_hotkey_clip_is_forgotten() {
        let mut m = Memory::default();
        m.add(&clip(0), Sound::Shout, 0.15, 1000, Some(Sign::Missed));
        assert!(m.rate(&clip(0), Sign::Deleted, 1000) && m.0.is_empty());
    }

    #[test]
    fn hotkey_clips_only_count_when_a_sound_was_close() {
        let t = [0.2; 5];
        let all = [Sound::Laughter, Sound::Cheering, Sound::Shout, Sound::Screaming];
        assert_eq!(near_miss(&[0.05, 0.0, 0.15, 0.0, 0.0], &t, &all), Some((Sound::Shout, 0.15)));
        assert_eq!(near_miss(&[0.05, 0.0, 0.0, 0.0, 0.0], &t, &all), None, "just talking");
        assert_eq!(near_miss(&[0.5, 0.0, 0.15, 0.0, 0.0], &t, &all), None, "heard, but cooling down");
        assert_eq!(near_miss(&[0.0, 0.0, 0.0, 0.0, 0.15], &t, &all), None, "gasps are off");
    }

    #[test]
    fn starting_over_keeps_the_clips_ratable() {
        let mut m = with_clips(1, 0.3);
        m.add(&clip(1), Sound::Shout, 0.15, 1000, Some(Sign::Missed));
        m.rate(&clip(0), Sign::Bad, 1000);
        m.forget();
        assert!(m.examples(Sound::Laughter).is_empty() && m.0.len() == 1);
        assert!(m.rate(&clip(0), Sign::Good, 1000));
    }

    #[test]
    fn forgets_the_oldest() {
        let m = with_clips(KEEP + 5, 0.3);
        assert_eq!((m.0.len(), m.0[0].clip.as_str()), (KEEP, "Game 5 Laugh.mp4"));
    }

    #[test]
    fn survives_a_restart() {
        let mut m = with_clips(1, 0.3);
        m.rate(&clip(0), Sign::Good, 1000);
        let file = |model| serde_json::to_vec(&Stored { model, clips: &m }).unwrap();
        let back = read(&file(MODEL)).unwrap();
        assert_eq!((back.0[0].sign, back.0[0].sound), (Some(Sign::Good), Sound::Laughter));
        assert!(read(&file(MODEL - 1)).is_none() && read(&serde_json::to_vec(&m).unwrap()).is_none(), "another model's scores");
    }
}
