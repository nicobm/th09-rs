//! Frame_Run 0x441E70 logic pacing (00 §2) without the window, plus debug turbo.

use std::time::{Duration, Instant};

// Frame_Run deadline step, 1/60 s.
pub const FRAME: f64 = 1.0 / 60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tick {
    // One present with this many logic frames (1, or `TH09_TURBO` frames).
    Run(u32),
    // Not yet due: seconds until the deadline.
    Wait(f64),
}

#[derive(Clone, Debug)]
pub struct Pacer {
    epoch: Instant,
    // Next-frame deadline, seconds since `epoch`.
    deadline: f64,
    // Debug `TH09_TURBO=<n>`: n logic frames per drawn frame, no pacing; 0 = off.
    turbo: u32,
    // Debug pace log: window start (s), logic frames and presents in it.
    stats: (f64, u64, u64),
}

impl Pacer {
    pub fn new(turbo: u32) -> Self {
        Self::with_epoch(Instant::now(), turbo)
    }

    pub fn with_epoch(epoch: Instant, turbo: u32) -> Self {
        Self {
            epoch,
            deadline: 0.0,
            turbo,
            stats: (0.0, 0, 0),
        }
    }

    // The game is loaded: the clock starts now, the first poll runs a frame.
    pub fn start(&mut self, now: Instant) {
        self.epoch = now;
        self.deadline = 0.0;
        self.stats = (0.0, 0, 0);
    }

    fn secs(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.epoch).as_secs_f64()
    }

    // Frame_Run 0x441E70: a frame due at or before the deadline waits (`now <= deadline`). Late frames are dropped:
    // the deadline advances past `now` in whole 1/60 s steps and only one frame runs. The monotonic clock never
    // runs backwards, so Frame_Run's timer-wrap reset is not needed.
    pub fn poll(&mut self, now: Instant) -> Tick {
        let now = self.secs(now);
        if self.turbo == 0 && now <= self.deadline {
            return Tick::Wait(self.deadline - now);
        }
        while self.deadline < now {
            self.deadline += FRAME;
        }
        let frames = self.turbo.max(1);
        self.stats.1 += u64::from(frames);
        self.stats.2 += 1;
        Tick::Run(frames)
    }

    // Every `every` s of pacing: (seconds, logic frames, presents) since the last report.
    pub fn take_stats(&mut self, now: Instant, every: f64) -> Option<(f64, u64, u64)> {
        let now = self.secs(now);
        let secs = now - self.stats.0;
        if secs < every {
            return None;
        }
        let (_, frames, runs) = std::mem::replace(&mut self.stats, (now, 0, 0));
        Some((secs, frames, runs))
    }

    pub fn turbo(&self) -> u32 {
        self.turbo
    }

    // For `ControlFlow::WaitUntil`: when the next frame is due.
    pub fn next_deadline(&self) -> Instant {
        self.epoch + Duration::from_secs_f64(self.deadline.max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(p: &Pacer, s: f64) -> Instant {
        p.epoch + Duration::from_secs_f64(s)
    }

    fn runs(t: Tick) -> u32 {
        match t {
            Tick::Run(frames) => frames,
            Tick::Wait(_) => 0,
        }
    }

    const ONE: Tick = Tick::Run(1);

    // One frame per 1/60 s; polls before the deadline wait.
    #[test]
    fn steps() {
        let mut p = Pacer::with_epoch(Instant::now(), 0);
        assert_eq!(p.poll(at(&p, 0.001)), ONE);
        assert!(
            matches!(p.poll(at(&p, 0.010)), Tick::Wait(w) if (w - (FRAME - 0.010)).abs() < 1e-9)
        );
        assert_eq!(p.poll(at(&p, 0.017)), ONE);
        assert!(matches!(p.poll(at(&p, 0.018)), Tick::Wait(_)));
        let total: u32 = (1..=600)
            .map(|i| runs(p.poll(at(&p, 0.017 + f64::from(i) * 0.001))))
            .sum();
        assert_eq!(total, 36);
    }

    // A late poll runs one frame and skips the missed deadlines (drop-late, not catch-up).
    #[test]
    fn late_frames_dropped() {
        let mut p = Pacer::with_epoch(Instant::now(), 0);
        assert_eq!(p.poll(at(&p, 0.001)), ONE);
        assert_eq!(p.poll(at(&p, 0.505)), ONE);
        assert!(matches!(p.poll(at(&p, 0.506)), Tick::Wait(_)));
        let d = (p.next_deadline() - p.epoch).as_secs_f64();
        assert!(d > 0.505 && d <= 0.505 + FRAME + 1e-9);
    }

    // Turbo never waits and runs n frames per poll.
    #[test]
    fn turbo() {
        let mut p = Pacer::with_epoch(Instant::now(), 8);
        let eight = Tick::Run(8);
        assert_eq!(p.poll(at(&p, 0.001)), eight);
        assert_eq!(p.poll(at(&p, 0.001)), eight);
        assert!(p.next_deadline() <= at(&p, 0.001 + FRAME));
    }
}
