use std::collections::HashMap;
use std::time::{Duration, Instant};

const MAX_THREADS: usize = 256;
const MAX_GAP: Duration = Duration::from_secs(6);

#[derive(Default, Debug, PartialEq)]
pub struct Rates {
    pub recent: Option<f64>,
    pub last: Option<f64>,
    pub average: Option<f64>,
}

#[derive(Default)]
pub struct Tracker(HashMap<String, Sample>);

#[derive(PartialEq, Eq, Clone, Copy)]
enum Activity {
    Active,
    Ready,
    Waiting,
    Unknown,
}

struct Sample {
    at: Instant,
    total: Option<u64>,
    activity: Activity,
    tokens: u64,
    elapsed: Duration,
    unreported: Duration,
    last: Option<f64>,
}

impl Tracker {
    pub fn observe(
        &mut self,
        id: Option<&str>,
        total: Option<u64>,
        agent: Option<&str>,
        now: Instant,
    ) -> Rates {
        let Some(id) = id else {
            return Rates::default();
        };
        let activity = match agent {
            Some("working" | "thinking") => Activity::Active,
            Some("ready") => Activity::Ready,
            Some("waiting") => Activity::Waiting,
            _ => Activity::Unknown,
        };
        let Some(previous) = self.0.get_mut(id) else {
            if self.0.len() >= MAX_THREADS
                && let Some((oldest, _)) = self.0.iter().min_by_key(|(_, sample)| sample.at)
            {
                let oldest = oldest.clone();
                self.0.remove(&oldest);
            }
            self.0
                .insert(id.to_owned(), Sample::new(now, total, activity));
            return Rates::default();
        };
        let Some(interval) = now.checked_duration_since(previous.at) else {
            return Rates::default();
        };
        if interval.is_zero() {
            return Rates::default();
        }
        let delta = total
            .zip(previous.total)
            .and_then(|(new, old)| new.checked_sub(old));
        let baseline = Sample::new(now, total, activity);
        let Some(delta) = delta.filter(|_| {
            interval <= MAX_GAP
                && activity != Activity::Unknown
                && previous.activity != Activity::Unknown
        }) else {
            *previous = baseline;
            return Rates::default();
        };
        let mut sample = Sample {
            last: previous.last,
            ..baseline
        };
        if previous.activity != Activity::Ready || activity == Activity::Ready {
            sample.tokens = previous.tokens;
            sample.elapsed = previous.elapsed;
            sample.unreported = previous.unreported;
        }
        if previous.activity == Activity::Active {
            sample.elapsed += interval;
            sample.unreported += interval;
        }

        let mut recent = None;
        if delta > 0 {
            if !sample.unreported.is_zero() {
                // Codex can report a whole batch at once, including on the first
                // idle snapshot. Divide by observed active time since the last batch.
                let rate = delta as f64 / sample.unreported.as_secs_f64();
                sample.last = Some(rate);
                sample.tokens = sample.tokens.saturating_add(delta);
                sample.unreported = Duration::ZERO;
                if previous.activity == Activity::Active && activity == Activity::Active {
                    recent = Some(rate);
                }
            } else if previous.activity == Activity::Ready {
                // A short turn can finish between polls. Only the poll interval
                // is known in this case, so record an estimate without an active average.
                sample.last = Some(delta as f64 / interval.as_secs_f64());
            }
        }

        let rates = Rates {
            recent,
            last: sample.last,
            average: if sample.tokens > 0 {
                Some(sample.tokens as f64 / sample.elapsed.as_secs_f64())
            } else {
                None
            },
        };
        *previous = sample;
        rates
    }
}

impl Sample {
    fn new(at: Instant, total: Option<u64>, activity: Activity) -> Self {
        Self {
            at,
            total,
            activity,
            tokens: 0,
            elapsed: Duration::ZERO,
            unreported: Duration::ZERO,
            last: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separates_interval_rate_from_time_weighted_average() {
        let mut tracker = Tracker::default();
        let t = Instant::now();
        let mut sample = |seconds, total, agent| {
            tracker.observe(
                Some("a"),
                Some(total),
                Some(agent),
                t + Duration::from_secs(seconds),
            )
        };
        assert_eq!(sample(0, 1000, "working"), Rates::default());
        assert_eq!(
            sample(1, 1010, "thinking"),
            Rates {
                recent: Some(10.0),
                last: Some(10.0),
                average: Some(10.0)
            }
        );
        assert_eq!(
            sample(3, 1010, "working"),
            Rates {
                recent: None,
                last: Some(10.0),
                average: Some(10.0 / 3.0)
            }
        );
        assert_eq!(
            sample(4, 1020, "ready"),
            Rates {
                recent: None,
                last: Some(10.0 / 3.0),
                average: Some(5.0)
            }
        );
        assert_eq!(
            sample(5, 1020, "ready"),
            Rates {
                recent: None,
                last: Some(10.0 / 3.0),
                average: Some(5.0)
            }
        );
        assert_eq!(
            sample(6, 1020, "working"),
            Rates {
                last: Some(10.0 / 3.0),
                ..Rates::default()
            }
        );
    }

    #[test]
    fn isolates_threads_and_rebaselines_on_gaps_and_resets() {
        let mut tracker = Tracker::default();
        let t = Instant::now();
        let mut sample = |id, seconds, total| {
            tracker.observe(id, total, Some("working"), t + Duration::from_secs(seconds))
        };
        assert_eq!(sample(Some("a"), 0, Some(100)), Rates::default());
        assert_eq!(sample(Some("b"), 1, Some(4000)), Rates::default());
        assert_eq!(sample(None, 2, Some(4001)), Rates::default());
        assert_eq!(sample(Some("a"), 2, Some(120)).recent, Some(10.0));
        assert_eq!(sample(Some("b"), 3, Some(4040)).recent, Some(20.0));
        assert_eq!(sample(Some("a"), 3, Some(2)), Rates::default());
        assert_eq!(sample(Some("a"), 4, Some(6)).recent, Some(4.0));
        assert_eq!(sample(Some("a"), 5, None), Rates::default());
        assert_eq!(sample(Some("a"), 6, Some(100)), Rates::default());
        assert_eq!(sample(Some("a"), 13, Some(500)), Rates::default());
        assert_eq!(sample(Some("a"), 14, Some(520)).recent, Some(20.0));
        assert_eq!(sample(Some("a"), 14, Some(530)), Rates::default());
    }

    #[test]
    fn excludes_waiting_from_average() {
        let mut tracker = Tracker::default();
        let t = Instant::now();
        let mut sample = |seconds, total, agent| {
            tracker.observe(
                Some("a"),
                Some(total),
                Some(agent),
                t + Duration::from_secs(seconds),
            )
        };
        sample(0, 160, "working");
        assert_eq!(sample(1, 170, "waiting").average, Some(10.0));
        assert_eq!(sample(4, 170, "waiting").average, Some(10.0));
        assert_eq!(
            sample(5, 175, "working"),
            Rates {
                recent: None,
                last: Some(10.0),
                average: Some(10.0)
            }
        );
        assert_eq!(
            sample(6, 195, "working"),
            Rates {
                recent: Some(20.0),
                last: Some(20.0),
                average: Some(15.0)
            }
        );
    }

    #[test]
    fn uses_active_time_for_a_batch_reported_after_the_reply() {
        let mut tracker = Tracker::default();
        let t = Instant::now();
        let mut sample = |seconds, total, agent| {
            tracker.observe(
                Some("a"),
                Some(total),
                Some(agent),
                t + Duration::from_secs(seconds),
            )
        };
        assert_eq!(sample(0, 1000, "ready"), Rates::default());
        for second in 1..=8 {
            assert_eq!(sample(second, 1000, "working"), Rates::default());
        }
        assert_eq!(sample(9, 1000, "ready"), Rates::default());
        let measured = Rates {
            recent: None,
            last: Some(20.0),
            average: Some(20.0),
        };
        assert_eq!(sample(10, 1160, "ready"), measured);
        assert_eq!(sample(11, 1160, "ready"), measured);
        assert_eq!(
            sample(12, 1160, "waiting"),
            Rates {
                last: Some(20.0),
                ..Rates::default()
            }
        );
        assert_eq!(sample(20, 1160, "ready"), Rates::default());
    }

    #[test]
    fn estimates_a_short_turn_but_never_assumes_an_unknown_total_is_zero() {
        let mut tracker = Tracker::default();
        let t = Instant::now();
        let mut sample = |seconds, total, agent| {
            tracker.observe(
                Some("a"),
                total,
                Some(agent),
                t + Duration::from_secs(seconds),
            )
        };
        assert_eq!(sample(0, None, "ready"), Rates::default());
        assert_eq!(sample(1, None, "working"), Rates::default());
        assert_eq!(sample(2, Some(1000), "ready"), Rates::default());
        assert_eq!(
            sample(4, Some(1034), "ready"),
            Rates {
                last: Some(17.0),
                ..Rates::default()
            }
        );
        assert_eq!(sample(5, Some(10), "ready"), Rates::default());
    }
}
