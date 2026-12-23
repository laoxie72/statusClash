use crate::traffic::{Meter, Traffic};
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub enabled: bool,
    pub stamp: u64,
    pub totals: Traffic,
    #[serde(default)]
    pub elapsed: Duration,
}
impl Saved {
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(self)?)?;
        fs::rename(tmp, path)
    }
}

#[derive(Clone)]
pub struct Point {
    pub at: Instant,
    pub elapsed: f64,
    pub bytes: Traffic,
}
#[derive(Default)]
pub struct Session {
    pub enabled: bool,
    pub meter: Meter,
    elapsed: Duration,
    since: Option<Instant>,
    pub history: VecDeque<Point>,
    last: Option<(Instant, Traffic, u64)>,
}
impl Session {
    pub fn start(enabled: bool, stamp: u64, saved: Option<Saved>) -> Self {
        let mut s = Self {
            enabled,
            since: enabled.then(Instant::now),
            ..Self::default()
        };
        if let Some(old) = saved.filter(|o| !enabled || (o.enabled && o.stamp == stamp)) {
            s.meter.totals = old.totals;
            s.elapsed = old.elapsed;
        }
        s
    }
    pub fn duration(&self) -> Duration {
        self.elapsed + self.since.map(|i| i.elapsed()).unwrap_or_default()
    }
    pub fn switch(&mut self, on: bool) {
        if self.enabled == on {
            return;
        }
        if on {
            *self = Self::start(true, 0, None)
        } else {
            self.elapsed = self.duration();
            self.since = None;
            self.enabled = false;
            self.last = None;
        }
    }
    pub fn record(&mut self, now: Instant, bucket: u64) -> Option<&Point> {
        self.history
            .retain(|p| now.duration_since(p.at) < Duration::from_secs(60));
        if !self.enabled {
            return None;
        }
        let totals = self.meter.totals;
        let (at, base, previous) = *self.last.get_or_insert((now, totals, bucket));
        let elapsed = now.duration_since(at);
        if bucket == previous || elapsed.is_zero() {
            return None;
        }
        self.last = Some((now, totals, bucket));
        if self.history.len() == 60 {
            self.history.pop_front();
        }
        self.history.push_back(Point {
            at: now,
            elapsed: elapsed.as_secs_f64(),
            bytes: totals.delta(base),
        });
        self.history.back()
    }
}
