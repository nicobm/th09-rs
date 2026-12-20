//! `ZunTimer` (12-byte frame timer with fractional sub-frame).

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZunTimer {
    pub previous: i32,
    pub sub_frame: f32,
    pub current: i32,
}

impl Default for ZunTimer {
    fn default() -> Self {
        Self::new()
    }
}

impl ZunTimer {
    pub const fn new() -> Self {
        Self {
            previous: -999_999,
            sub_frame: 0.0,
            current: 0,
        }
    }

    pub fn initialize(&mut self) {
        self.current = 0;
        self.previous = -999_999;
        self.sub_frame = 0.0;
    }

    pub fn set_current(&mut self, value: i32) {
        self.current = value;
        self.sub_frame = value as f32;
        self.previous = -999_999;
    }

    /// `ZunTimer::Tick`: `Supervisor::TickTimer` with the current game speed.
    pub fn tick(&mut self, game_speed: f32) -> i32 {
        self.previous = self.current;
        if game_speed <= 0.99 {
            self.sub_frame += game_speed;
            self.current = self.sub_frame as i32;
        } else {
            self.current = self.current.wrapping_add(1);
            self.sub_frame += 1.0;
        }
        self.current
    }

    /// `ZunTimer::Increment(float)`.
    pub fn increment(&mut self, value: f32, game_speed: f32, volatile_flags: u32) {
        self.previous = self.current;
        if game_speed > 0.99 {
            self.sub_frame += value;
        } else {
            self.sub_frame += game_speed * value;
        }
        self.current = self.sub_frame as i32;
        if volatile_flags & 0x20 != 0 {
            self.previous = -999_999;
            self.sub_frame += self.current as f32;
        }
    }

    pub fn increment_i(&mut self, value: i32, game_speed: f32, volatile_flags: u32) {
        self.increment(value as f32, game_speed, volatile_flags);
    }

    pub fn decrement(&mut self, value: f32, game_speed: f32, volatile_flags: u32) {
        self.increment(-value, game_speed, volatile_flags);
    }

    pub fn decrement_i(&mut self, value: i32, game_speed: f32, volatile_flags: u32) {
        // The original i386 NEG wraps INT_MIN before converting to float.
        let neg = 0u32.wrapping_sub(value as u32) as i32;
        self.increment_i(neg, game_speed, volatile_flags);
    }

    pub const fn has_ticked(&self) -> bool {
        self.current != self.previous
    }

    /// `ZunTimer::HasTickedEvery(interval)`: current advanced and sits on a
    /// multiple of `interval`. Callers pass a non-zero interval.
    pub const fn has_ticked_every(&self, interval: i32) -> bool {
        self.current != self.previous && self.current % interval == 0
    }

    pub const fn value_i32(&self) -> i32 {
        self.current
    }

    pub const fn value_f32(&self) -> f32 {
        self.sub_frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tick_and_increment() {
        let mut t = ZunTimer::new();
        assert_eq!(t.current, 0);
        assert_eq!(t.previous, -999_999);
        assert_eq!(t.tick(1.0), 1);
        assert!(t.has_ticked());
        t.set_current(10);
        assert_eq!((t.current, t.sub_frame, t.previous), (10, 10.0, -999_999));
        t.increment(2.5, 1.0, 0);
        assert_eq!(t.current, 12);
        assert!((t.sub_frame - 12.5).abs() < f32::EPSILON);
        t.decrement_i(5, 1.0, 0);
        assert_eq!(t.current, 7);
        t.increment(0.5, 0.5, 0);
        assert_eq!(t.current, 7);
        assert!((t.sub_frame - 7.75).abs() < 0.001);
    }
}
