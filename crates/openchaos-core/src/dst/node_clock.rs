//! Per-node clocks with constant skew and drift over global logical time.

use crate::sim::{Clock, SimRng};

const PPM: i128 = 1_000_000;

/// Largest drift magnitude accepted, so every local clock still moves forward.
pub const MAX_DRIFT_PPM: u32 = 999_999;

/// Bounds for per-node clock faults. Zero means a perfect clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClockConfig {
    /// Each node's offset is drawn uniformly from `-max_skew..=max_skew` ticks.
    /// A clock that starts `n` ticks behind reads 0 until `n` ticks have passed,
    /// and timers set on it wait that long as well.
    pub max_skew: u64,
    /// Each node's rate error is drawn uniformly from `-max_drift_ppm..=max_drift_ppm`
    /// parts per million, capped at [`MAX_DRIFT_PPM`].
    pub max_drift_ppm: u32,
}

/// `local = max(0, floor(global * (1e6 + drift_ppm) / 1e6) + skew)`, monotonic in `global`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NodeClock {
    skew: i128,
    rate_ppm: i128,
}

impl NodeClock {
    pub(crate) fn draw(config: ClockConfig, rng: &mut SimRng) -> Self {
        let skew = draw_signed(rng, config.max_skew);
        let drift = draw_signed(rng, u64::from(config.max_drift_ppm.min(MAX_DRIFT_PPM)));
        Self {
            skew,
            rate_ppm: PPM + drift,
        }
    }

    /// Local reading at global time `global`.
    #[must_use]
    pub fn local(self, global: Clock) -> Clock {
        let scaled = (i128::from(global.ticks()) * self.rate_ppm).div_euclid(PPM);
        saturate(scaled + self.skew)
    }

    /// When a timer set at `now` fires: once the local reading has advanced by `delay`.
    /// `None` if the clock doesn't get there by global time `u64::MAX`.
    pub(crate) fn due(self, now: Clock, delay: u64) -> Option<Clock> {
        let target = Clock::new(self.local(now).ticks().checked_add(delay)?);
        let at = self.global_at(target, now);
        (self.local(at) >= target).then_some(at)
    }

    /// Earliest global time at or after `now` whose local reading is at least `target`.
    /// Gives `u64::MAX` if no representable time is late enough.
    pub(crate) fn global_at(self, target: Clock, now: Clock) -> Clock {
        let needed = i128::from(target.ticks()) - self.skew;
        let global = if needed <= 0 || target == Clock::default() {
            0
        } else {
            (needed * PPM + self.rate_ppm - 1).div_euclid(self.rate_ppm)
        };
        saturate(global).max(now)
    }
}

fn draw_signed(rng: &mut SimRng, max: u64) -> i128 {
    let span = i128::from(max) * 2 + 1;
    let offset = match u64::try_from(span) {
        Ok(span) => i128::from(rng.gen_range(span)),
        Err(_) => draw_65_bits_below(rng, span),
    };
    offset - i128::from(max)
}

/// Uniform in `0..bound`, for a `bound` above `u64::MAX` that fits in 65 bits.
fn draw_65_bits_below(rng: &mut SimRng, bound: i128) -> i128 {
    loop {
        let wide = i128::from(rng.next_u64()) * 2 + i128::from(rng.gen_bool());
        if wide < bound {
            return wide;
        }
    }
}

fn saturate(ticks: i128) -> Clock {
    Clock::new(u64::try_from(ticks.max(0)).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(skew: i128, drift: i128) -> NodeClock {
        NodeClock {
            skew,
            rate_ppm: PPM + drift,
        }
    }

    #[test]
    fn perfect_clock_is_identity() {
        let c = clock(0, 0);
        assert_eq!(c.local(Clock::new(42)), Clock::new(42));
        assert_eq!(c.global_at(Clock::new(42), Clock::new(0)), Clock::new(42));
    }

    #[test]
    fn global_at_is_the_earliest_matching_time() {
        for (skew, drift) in [(-50, -400_000), (30, 250_000), (0, -999_999), (7, 3)] {
            let c = clock(skew, drift);
            for target in 0..300 {
                let g = c.global_at(Clock::new(target), Clock::new(0));
                assert!(c.local(g).ticks() >= target);
                if g.ticks() > 0 {
                    assert!(c.local(Clock::new(g.ticks() - 1)).ticks() < target);
                }
            }
        }
    }

    #[test]
    fn negative_skew_clamps_at_zero() {
        let c = clock(-10, 0);
        assert_eq!(c.local(Clock::new(3)), Clock::new(0));
        assert_eq!(c.local(Clock::new(15)), Clock::new(5));
    }

    /// `global_at` reaches its target exactly when some representable time does.
    #[test]
    fn global_at_reaches_the_target_iff_u64_max_does() {
        let samples = [
            0,
            1,
            2,
            999_999,
            1 << 44,
            u64::MAX / 2,
            u64::MAX - 1,
            u64::MAX,
        ];
        for rate_ppm in [1, 2, 999_999, 1_000_000, 1_000_001, 1_999_999] {
            for skew in [-i128::from(u64::MAX), -7, 0, 7, i128::from(u64::MAX)] {
                let c = NodeClock { skew, rate_ppm };
                for target in samples.map(Clock::new) {
                    for now in samples.map(Clock::new) {
                        let reached = c.local(c.global_at(target, now)) >= target;
                        assert_eq!(reached, c.local(Clock::new(u64::MAX)) >= target);
                    }
                }
            }
        }
    }

    /// Counterexample to `local(global_at(t, now)) >= t`: the answer saturates short of `t`.
    #[test]
    fn slow_clock_never_reaches_a_far_target() {
        let c = clock(0, -999_999);
        let target = Clock::new(18_446_744_073_710);
        let g = c.global_at(target, Clock::new(0));
        assert_eq!(g, Clock::new(u64::MAX));
        assert_eq!(c.local(g), Clock::new(18_446_744_073_709));
        assert_eq!(c.due(Clock::new(0), target.ticks()), None);
    }

    /// Alone, `global_at` would fire this timer at once: the local clock is stuck at `u64::MAX`.
    #[test]
    fn saturated_local_clock_is_never_due() {
        let c = clock(0, 999_999);
        let now = Clock::new(u64::MAX / 2 + 10_000_000_000_000);
        let target = c.local(now).after(1_000);
        assert_eq!(c.global_at(target, now), now);
        assert_eq!(c.due(now, 1_000), None);
        assert_eq!(c.due(now, 0), Some(now));
    }

    /// `skew rate global target now local(global) global_at(target, now)`, one case per line.
    fn vectors() -> String {
        let mut rng = SimRng::from_seed(crate::sim::Seed::new(0x000C_1A05));
        let mut cases = Vec::new();
        for rate_ppm in [1, 999_999, 1_000_000, 1_999_999] {
            for skew in [-i128::from(u64::MAX), -1, 0, 1, i128::from(u64::MAX)] {
                for [global, target, now] in [
                    [0, 0, 0],
                    [1, 1, 0],
                    [1_000_001, u64::MAX, 7],
                    [u64::MAX, 18_446_744_073_710, u64::MAX / 2],
                    [u64::MAX / 2 + 1, 18_446_744_073_709, 0],
                ] {
                    cases.push((skew, rate_ppm, global, target, now));
                }
            }
        }
        for shift in 0..64 {
            let skew = draw_signed(&mut rng, (u64::MAX >> 1) >> shift);
            let rate_ppm = i128::from(rng.gen_range(1_999_999)) + 1;
            let [global, target, now] = [0; 3].map(|_: u8| rng.next_u64() >> shift);
            cases.push((skew, rate_ppm, global, target, now));
        }
        let line = |(skew, rate_ppm, global, target, now): (i128, i128, u64, u64, u64)| {
            let c = NodeClock { skew, rate_ppm };
            let local = c.local(Clock::new(global)).ticks();
            let at = c.global_at(Clock::new(target), Clock::new(now)).ticks();
            format!("{skew}\t{rate_ppm}\t{global}\t{target}\t{now}\t{local}\t{at}\n")
        };
        cases.into_iter().map(line).collect()
    }

    /// `verify/node_clock/check-math.sh` holds the verified model to the same file.
    #[test]
    fn vectors_match_the_verified_model() {
        let golden = include_str!("../../testdata/node_clock_vectors.tsv");
        let actual = vectors();
        assert!(actual == golden, "node_clock_vectors.tsv should be:\n{actual}<end>");
    }
}
