//! Finds a threshold that suits one user, from what they did with their clips.
//!
//! YAMNet's scores aren't calibrated between sounds, so each sound gets its
//! own. There are only ever a few examples, so this fits a single number and
//! the slider in Settings is the starting point: it takes several clips that
//! agree to move away from it, and there's a limit to how far.

/// A clip the user has shown an opinion about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Example {
    /// Highest smoothed score of the moment.
    pub score: f32,
    /// Whether it was worth a clip.
    pub good: bool,
    /// How sure that is, up to 1.
    pub weight: f32,
}

/// Fewer than this say nothing yet.
pub const ENOUGH: usize = 3;
/// Furthest from the slider, in its own percent.
const REACH: i32 = 25;
/// How far the slider's percent can move for the cost of one example.
const EASE: f32 = 18.0;
/// Scores this close to the threshold, in percent, count partly either way.
const BLUR: f32 = 3.0;

/// The slider's scale: 0% is a score of 0.8 and 100% is 0.05, evenly spaced as
/// ratios. The same as `toSensitivity` in ui/voice.js.
fn to_percent(score: f32) -> f32 {
    100.0 * (score.max(1e-6) / 0.8).ln() / 0.0625f32.ln()
}

fn to_score(percent: f32) -> f32 {
    0.8 * 0.0625f32.powf(percent / 100.0)
}

/// The threshold with the fewest wrong clips and missed moments among the
/// examples, weighed against staying close to `chosen`.
pub fn tune(chosen: f32, examples: &[Example]) -> f32 {
    if examples.len() < ENOUGH {
        return chosen;
    }
    let start = to_percent(chosen);
    let cost = |step: i32| {
        let p = start + step as f32;
        let wrong: f32 = examples
            .iter()
            .map(|e| {
                let saved = 1.0 / (1.0 + ((to_percent(e.score) - p) / BLUR).exp());
                e.weight * if e.good { 1.0 - saved } else { saved }
            })
            .sum();
        wrong + (step as f32 / EASE).powi(2)
    };
    let step = (-REACH..=REACH)
        .filter(|s| (-0.01..=100.01).contains(&(start + *s as f32)))
        .min_by(|a, b| cost(*a).total_cmp(&cost(*b)).then(a.abs().cmp(&b.abs())))
        .unwrap_or(0);
    if step == 0 { chosen } else { to_score(start + step as f32) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(n: usize, score: f32, good: bool) -> Vec<Example> {
        vec![Example { score, good, weight: 1.0 }; n]
    }

    #[test]
    fn needs_a_few_examples() {
        assert_eq!(tune(0.2, &[]), 0.2);
        assert_eq!(tune(0.2, &some(ENOUGH - 1, 0.25, false)), 0.2);
    }

    #[test]
    fn bad_clips_make_it_stricter_and_missed_ones_looser() {
        assert!(tune(0.2, &some(4, 0.25, false)) > 0.25);
        assert!(tune(0.2, &some(4, 0.15, true)) < 0.15);
    }

    #[test]
    fn stays_put_when_it_already_works() {
        let mut e = some(6, 0.5, true);
        e.extend(some(6, 0.08, false));
        assert!((tune(0.2, &e) - 0.2).abs() < 0.02);
    }

    #[test]
    fn settles_between_bad_and_good() {
        let mut e = some(5, 0.24, false);
        e.extend(some(5, 0.45, true));
        let t = tune(0.2, &e);
        assert!(t > 0.24 && t < 0.45, "{t}");
    }

    #[test]
    fn keeps_good_clips_when_bad_ones_score_the_same() {
        let mut e = some(4, 0.3, false);
        e.extend(some(8, 0.3, true));
        assert!(tune(0.2, &e) < 0.25);
    }

    #[test]
    fn never_goes_far_from_the_slider() {
        for (score, good) in [(0.79, false), (0.051, true)] {
            for chosen in [0.05, 0.2, 0.8] {
                let moved = to_percent(tune(chosen, &some(100, score, good))) - to_percent(chosen);
                assert!(moved.abs() <= REACH as f32 + 0.01, "{moved}");
            }
        }
    }

    #[test]
    fn percent_is_the_sliders() {
        assert!((to_percent(0.2) - 50.0).abs() < 1e-3 && (to_score(100.0) - 0.05).abs() < 1e-6);
    }
}
