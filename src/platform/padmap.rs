//! Fixed Xbox-layout gamepad mapping matching th06-rs / th07-rs / th08-rs.
//!
//! Linux joystick buttons are translated to the virtual DirectInput button
//! indexes stored in `th09.cfg`'s controller mappings, so Key Config and
//! pad polling behave like the original.

use crate::core::unsorted::input::PadState;

pub const DPAD_UP: usize = 12;
pub const DPAD_DOWN: usize = 13;
pub const DPAD_LEFT: usize = 14;
pub const DPAD_RIGHT: usize = 15;

fn virtual_button(code: usize) -> Option<usize> {
    Some(match code {
        0 => 0,  // South / A -> Shot
        1 => 1,  // East / B -> Bomb
        2 => 3,  // West / X -> Skip
        3 => 5,  // North / Y
        4 => 6,  // LB
        5 => 2,  // RB -> Focus
        6 => 7,  // LT
        7 => 8,  // RT
        8 => 9,  // Select
        9 => 4,  // Start -> Pause
        10 => 10,
        11 => 11,
        _ => return None,
    })
}

pub fn map(phys: u32, axis: [i32; 2], semantic: bool) -> PadState {
    let buttons = if semantic {
        (0..32).filter(|&code| phys >> code & 1 != 0).fold(0, |b, code| {
            virtual_button(code).map_or(b, |v| b | 1 << v)
        })
    } else {
        phys & 0xFFFF
    };
    PadState { buttons, axis }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::unsorted::input::*;
    use crate::formats::cfg::GameConfig;

    #[test]
    fn xbox_layout_maps_buttons_and_dpad() {
        let cfg = GameConfig::initialize();
        let bits = |phys, axis| {
            let pad = map(phys, axis, true);
            joystick_bits(&cfg, &pad, &DEFAULT_PAD_MAPPING)
        };
        let b = |code| 1u32 << code;
        assert_eq!(bits(b(0), [0, 0]), SHOT);
        assert_eq!(bits(b(1), [0, 0]), BOMB);
        assert_eq!(bits(b(5), [0, 0]), FOCUS);
        assert_eq!(bits(b(9), [0, 0]), PAUSE);
        assert_eq!(bits(b(2), [0, 0]), SKIP);
        assert_eq!(bits(b(3) | b(4), [0, 0]), 0);
        assert_eq!(bits(0, [1000, -1000]), RIGHT | UP);
        assert_eq!(bits(b(DPAD_LEFT), [0, 0]), 0);
    }

    #[test]
    fn raw_buttons_pass_through() {
        let pad = map(0b1_0101, [0, 0], false);
        assert_eq!(pad.buttons, 0b1_0101);
        let cfg = GameConfig::initialize();
        let mapping = [0i16, 1, 2, 3, 4, 5, 6, 7, 8];
        let mut c = 0;
        let _ = &mut c;
        let word = joystick_bits(&cfg, &pad, &mapping);
        assert_eq!(word, SHOT | FOCUS | UP);
    }
}
