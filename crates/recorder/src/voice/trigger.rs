//! Decides when scores are worth a clip: smoothing, threshold, a wait for the
//! rest of the moment, then a cooldown. No audio or clock in here; times come
//! in on the recorder clock (100 ns), so it can be tested directly.

use serde::{Deserialize, Serialize};

/// What to clip, in the order of `Scores`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sound {
    Laughter,
    Cheering,
    Shout,
    Screaming,
    /// Also matches plain breathing close to a microphone.
    Gasp,
}

impl Sound {
    pub const ALL: [Sound; 5] = [Sound::Laughter, Sound::Cheering, Sound::Shout, Sound::Screaming, Sound::Gasp];

    /// The same as in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Sound::Laughter => "laughter",
            Sound::Cheering => "cheering",
            Sound::Shout => "shout",
            Sound::Screaming => "screaming",
            Sound::Gasp => "gasp",
        }
    }

    /// Goes at the end of the clip's file name.
    pub fn label(self) -> &'static str {
        match self {
            Sound::Laughter => "Laugh",
            Sound::Cheering => "Cheer",
            Sound::Shout => "Shout",
            Sound::Screaming => "Scream",
            Sound::Gasp => "Gasp",
        }
    }
}

/// One confidence from 0 to 1 per `Sound::ALL`.
pub type Scores = [f32; Sound::ALL.len()];

/// Weight of the newest score. Low enough that one odd reading isn't a peak,
/// high enough that a laugh of a second or two still is.
const SMOOTHING: f32 = 0.6;
/// The encoder and the audio mixer run a little behind; saving any earlier
/// would cut off the end of the clip.
const SETTLE: i64 = 3_000_000;

/// Kept after the last of a long laugh, if the delay is at least this long.
const TAIL: i64 = 2 * SECOND;
/// The longest a clip waits for one to end, on top of the delay.
const LONGER: u32 = 20;
/// It has ended once its score is below this much of the threshold. Lower than
/// the threshold, so a breath in between doesn't count as the end.
const FADED: f32 = 0.5;

const SECOND: i64 = 10_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct TriggerConfig {
    pub sounds: Vec<Sound>,
    /// What each sound has to score.
    pub thresholds: Scores,
    pub pre_secs: u32,
    pub delay_secs: u32,
    pub cooldown_secs: u32,
    /// The longest clip there can be.
    pub max_secs: u32,
}

impl TriggerConfig {
    /// Where a clip ends if it was `last` heard then: after the delay, or once
    /// it's over. Never so late that the lead-up no longer fits.
    fn end(&self, peak: i64, last: i64) -> i64 {
        let delay = self.delay_secs as i64 * SECOND;
        let longest = self.max_secs.saturating_sub(self.pre_secs).min(self.delay_secs + LONGER) as i64 * SECOND;
        (last + TAIL.min(delay)).clamp(peak + delay, peak + longest.max(delay))
    }
}

/// A clip to save now, `secs` long and ending at `end`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub sound: Sound,
    /// More than one source got loud: everyone reacted, not just one person.
    pub together: bool,
    /// The highest it got.
    pub score: f32,
    /// When it started.
    pub peak: i64,
    pub end: i64,
    pub secs: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Watching,
    /// Something happened at `peak` and was heard until `last` so far; waiting
    /// for the rest of it.
    /// `heard` has a bit for each source that reacted.
    Waiting { sound: Sound, score: f32, peak: i64, last: i64, heard: u32 },
    Cooldown { until: i64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase", tag = "phase")]
pub enum Phase {
    Watching,
    Waiting { sound: Sound, secs: f64 },
    Cooldown { secs: f64 },
}

pub struct Trigger {
    /// Per source, so blips from two people don't add up to a peak.
    smoothed: Vec<Scores>,
    state: State,
    /// One long laugh is one moment: it has to drop below the threshold
    /// before the next can start.
    armed: bool,
}

impl Default for Trigger {
    fn default() -> Self {
        Self { smoothed: Vec::new(), state: State::Watching, armed: true }
    }
}

impl Trigger {
    /// For each sound, the highest smoothed score of any source.
    pub fn smoothed(&self) -> Scores {
        std::array::from_fn(|i| self.smoothed.iter().map(|s| s[i]).fold(0.0, f32::max))
    }

    /// `sources` has the newest scores of each source, always in the same order.
    pub fn step(&mut self, now: i64, sources: &[Scores], cfg: &TriggerConfig) -> Option<Moment> {
        self.smoothed.resize(sources.len(), Scores::default());
        for (s, x) in self.smoothed.iter_mut().flatten().zip(sources.iter().flatten()) {
            *s += SMOOTHING * (x - *s);
        }
        let best = Sound::ALL
            .into_iter()
            .zip(self.smoothed())
            .zip(cfg.thresholds)
            .filter(|((sound, score), threshold)| cfg.sounds.contains(sound) && score >= threshold)
            .map(|(heard, _)| heard)
            .max_by(|a, b| a.1.total_cmp(&b.1));

        if matches!(self.state, State::Cooldown { until } if now >= until) {
            self.state = State::Watching;
        }
        match (&mut self.state, best) {
            (State::Watching, Some((sound, score))) if self.armed => {
                self.state = State::Waiting { sound, score, peak: now, last: now, heard: 0 };
                self.armed = false;
            }
            // Named after its clearest sound, but timed from the first.
            (State::Waiting { sound, score, .. }, Some((s, x))) if x > *score => (*sound, *score) = (s, x),
            (_, None) => self.armed = true,
            _ => {}
        }

        let still_going = Sound::ALL
            .into_iter()
            .zip(self.smoothed())
            .zip(cfg.thresholds)
            .any(|((sound, score), threshold)| cfg.sounds.contains(&sound) && score >= threshold * FADED);
        if let State::Waiting { last, heard, .. } = &mut self.state {
            if still_going {
                *last = now;
            }
            for (i, source) in self.smoothed.iter().enumerate() {
                let reacted = Sound::ALL.iter().zip(source.iter().zip(cfg.thresholds)).any(|(sound, (x, t))| cfg.sounds.contains(sound) && *x >= t);
                *heard |= (reacted as u32) << i;
            }
        }
        let State::Waiting { sound, score, peak, last, heard } = self.state else { return None };
        let end = cfg.end(peak, last);
        if now < end + SETTLE {
            return None;
        }
        self.state = State::Cooldown { until: now + cfg.cooldown_secs as i64 * SECOND };
        Some(Moment { sound, together: heard.count_ones() > 1, score, peak, end, secs: cfg.pre_secs as f64 + (end - peak) as f64 / SECOND as f64 })
    }

    pub fn phase(&self, now: i64, cfg: &TriggerConfig) -> Phase {
        let left = |t: i64| ((t - now) as f64 / SECOND as f64).max(0.0);
        match self.state {
            State::Watching => Phase::Watching,
            State::Waiting { sound, peak, last, .. } => Phase::Waiting { sound, secs: left(cfg.end(peak, last)) },
            State::Cooldown { until } => Phase::Cooldown { secs: left(until) },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOP: i64 = SECOND * 48 / 100;

    fn cfg() -> TriggerConfig {
        TriggerConfig {
            sounds: vec![Sound::Laughter, Sound::Cheering, Sound::Shout, Sound::Screaming],
            thresholds: [0.2; 5],
            pre_secs: 20,
            delay_secs: 5,
            cooldown_secs: 30,
            max_secs: 60,
        }
    }

    fn score(sound: Sound, x: f32) -> Scores {
        let mut s = Scores::default();
        s[Sound::ALL.iter().position(|a| *a == sound).unwrap()] = x;
        s
    }

    /// Feeds a score for each hop and returns (time, moment) for each clip.
    fn run(cfg: &TriggerConfig, secs: i64, at: impl Fn(f64) -> Scores) -> Vec<(i64, Moment)> {
        let mut t = Trigger::default();
        (0..secs * SECOND / HOP).filter_map(|i| t.step(i * HOP, &[at((i * HOP) as f64 / 1e7)], cfg).map(|m| (i * HOP, m))).collect()
    }

    #[test]
    fn a_laugh_is_saved_once_after_the_delay() {
        let clips = run(&cfg(), 60, |t| score(Sound::Laughter, if (10.0..11.5).contains(&t) { 0.9 } else { 0.0 }));
        assert_eq!(clips.len(), 1);
        let (saved, m) = clips[0];
        let first = (10.0f64 / 0.48).ceil() as i64 * HOP;
        assert_eq!((m.sound, m.end, m.secs), (Sound::Laughter, first + 5 * SECOND, 25.0));
        assert!(saved >= m.end + SETTLE && saved < m.end + SETTLE + HOP);
    }

    #[test]
    fn a_single_weak_blip_is_smoothed_away() {
        assert!(run(&cfg(), 30, |t| score(Sound::Shout, if (5.0..5.4).contains(&t) { 0.3 } else { 0.0 })).is_empty());
        assert_eq!(run(&cfg(), 30, |t| score(Sound::Shout, if (5.0..7.0).contains(&t) { 0.3 } else { 0.0 })).len(), 1);
    }

    #[test]
    fn cooldown_swallows_the_same_fight() {
        // Bursts at 5, 20 and 60 s; the second is within the cooldown.
        let at = |t: f64| score(Sound::Cheering, if [5.0, 20.0, 60.0].iter().any(|b| (*b..b + 2.0).contains(&t)) { 0.9 } else { 0.0 });
        assert_eq!(run(&cfg(), 90, at).len(), 2);
        assert_eq!(run(&TriggerConfig { cooldown_secs: 0, ..cfg() }, 90, at).len(), 3);
    }

    #[test]
    fn a_laugh_longer_than_the_cooldown_is_still_one_clip() {
        assert_eq!(run(&cfg(), 100, |t| score(Sound::Laughter, if (5.0..80.0).contains(&t) { 0.9 } else { 0.0 })).len(), 1);
    }

    #[test]
    fn a_long_laugh_is_kept_whole() {
        let laugh = |secs: f64| move |t: f64| score(Sound::Laughter, if (10.0..10.0 + secs).contains(&t) { 0.9 } else { 0.0 });
        let after = |c: &TriggerConfig, secs| run(c, 90, laugh(secs)).first().map(|(_, m)| (m.end - m.peak) as f64 / 1e7).unwrap();
        assert_eq!(after(&cfg(), 1.0), 5.0, "short: just the delay");
        assert!((13.0..16.0).contains(&after(&cfg(), 12.0)), "{}", after(&cfg(), 12.0));
        assert_eq!(after(&cfg(), 60.0), 25.0, "but not forever");
        assert_eq!(after(&TriggerConfig { max_secs: 30, ..cfg() }, 60.0), 10.0, "the 20 s before still fit");
        assert_eq!(after(&TriggerConfig { max_secs: 15, ..cfg() }, 60.0), 5.0);
        let (_, m) = run(&cfg(), 90, laugh(12.0))[0];
        assert!((m.secs - 20.0 - (m.end - m.peak) as f64 / 1e7).abs() < 1e-6);
    }

    #[test]
    fn a_breath_doesnt_end_the_laugh() {
        let at = |t: f64| score(Sound::Laughter, if (10.0..14.0).contains(&t) || (15.0..19.0).contains(&t) { 0.9 } else { 0.0 });
        let clips = run(&cfg(), 60, at);
        assert_eq!(clips.len(), 1);
        assert!(clips[0].1.end >= 21 * SECOND);
    }

    #[test]
    fn only_chosen_sounds_count() {
        let at = |t: f64| score(Sound::Gasp, if t > 5.0 { 0.9 } else { 0.0 });
        assert!(run(&cfg(), 30, at).is_empty());
        assert_eq!(run(&TriggerConfig { sounds: vec![Sound::Gasp], ..cfg() }, 40, at).len(), 1);
        assert!(run(&TriggerConfig { sounds: vec![], ..cfg() }, 30, at).is_empty());
    }

    #[test]
    fn each_sound_has_its_own_threshold() {
        let mut c = cfg();
        c.thresholds[0] = 0.5;
        let burst = |sound| move |t: f64| score(sound, if (5.0..8.0).contains(&t) { 0.4 } else { 0.0 });
        assert!(run(&c, 30, burst(Sound::Laughter)).is_empty());
        let clips = run(&c, 30, burst(Sound::Shout));
        assert_eq!(clips.len(), 1);
        assert!(clips[0].1.score > 0.39, "the peak, not the first score over the line");
    }

    #[test]
    fn named_after_the_clearest_sound() {
        let clips = run(&cfg(), 30, |t| match t {
            t if (5.0..6.0).contains(&t) => score(Sound::Shout, 0.4),
            t if (6.0..8.0).contains(&t) => score(Sound::Laughter, 0.9),
            _ => Scores::default(),
        });
        assert_eq!(clips.iter().map(|c| c.1.sound).collect::<Vec<_>>(), [Sound::Laughter]);
    }

    #[test]
    fn the_most_confident_source_counts() {
        let (quiet, laugh) = (Scores::default(), score(Sound::Laughter, 0.9));
        for sources in [[laugh, quiet], [quiet, laugh], [laugh, laugh]] {
            let mut t = Trigger::default();
            t.step(0, &sources, &cfg());
            assert!((t.smoothed()[0] - 0.54).abs() < 1e-6, "neither averaged nor added up");
            assert!(matches!(t.phase(0, &cfg()), Phase::Waiting { sound: Sound::Laughter, .. }));
        }
    }

    #[test]
    fn knows_when_everyone_reacts() {
        // The second person joins in later, or with another sound, or not at all.
        let clip = |second: Sound, from: f64, x: f32| {
            let mut t = Trigger::default();
            let at = |s, a: f64, b: f64, now: f64, x| score(s, if (a..b).contains(&now) { x } else { 0.0 });
            (0..60).find_map(|i| {
                let now = (i * HOP) as f64 / 1e7;
                t.step(i * HOP, &[at(Sound::Laughter, 5.0, 8.0, now, 0.9), at(second, from, from + 2.0, now, x)], &cfg())
            })
        };
        assert!(clip(Sound::Laughter, 5.0, 0.6).unwrap().together);
        assert!(clip(Sound::Shout, 8.0, 0.6).unwrap().together);
        assert!(!clip(Sound::Laughter, 6.0, 0.1).unwrap().together, "only talking");
        assert!(!clip(Sound::Gasp, 6.0, 0.9).unwrap().together, "gasps are off");
        assert!(!clip(Sound::Laughter, 20.0, 0.9).unwrap().together, "long after");
    }

    #[test]
    fn blips_from_two_people_dont_add_up() {
        // Either one twice in a row would be enough.
        let (quiet, blip) = (Scores::default(), score(Sound::Shout, 0.3));
        let mut t = Trigger::default();
        t.step(0, &[blip, quiet], &cfg());
        t.step(HOP, &[quiet, blip], &cfg());
        assert_eq!(t.phase(HOP, &cfg()), Phase::Watching);
        t.step(2 * HOP, &[quiet, blip], &cfg());
        assert!(matches!(t.phase(2 * HOP, &cfg()), Phase::Waiting { .. }));
    }

    #[test]
    fn reports_what_it_is_doing() {
        let (mut t, c) = (Trigger::default(), cfg());
        assert_eq!(t.phase(0, &c), Phase::Watching);
        t.step(0, &[score(Sound::Laughter, 0.9)], &c);
        assert_eq!(t.phase(SECOND, &c), Phase::Waiting { sound: Sound::Laughter, secs: 4.0 });
        // Fades out first, which moves the end by nothing here.
        (1..5).for_each(|i| assert!(t.step(i * HOP, &[Scores::default()], &c).is_none()));
        assert!(t.step(6 * SECOND, &[Scores::default()], &c).is_some());
        assert_eq!(t.phase(16 * SECOND, &c), Phase::Cooldown { secs: 20.0 });
    }
}
