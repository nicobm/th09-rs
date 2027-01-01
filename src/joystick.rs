//! Pure-Rust Linux joystick backend for TH09's two controller slots.
//!
//! Reads `/dev/input/js0..js7` directly with non-blocking `std::fs` — zero
//! external gamepad library, zero `libudev`, zero C dependencies, zero `unsafe`.

use std::fs::{File, OpenOptions};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

use crate::core::unsorted::input::PadState;
use crate::platform::padmap::{DPAD_DOWN, DPAD_LEFT, DPAD_RIGHT, DPAD_UP};

const O_NONBLOCK: i32 = 0o4000;
const JS_EVENT_BUTTON: u8 = 0x01;
const JS_EVENT_AXIS: u8 = 0x02;
const JS_EVENT_INIT: u8 = 0x80;
const JS_SCAN_INTERVAL: Duration = Duration::from_secs(1);

pub const SELECT_BUTTON: usize = 8;

const BTN_MISC: u16 = 0x100;
const BTN_JOYSTICK: u16 = 0x120;
const BTN_A: u16 = 0x130;
const BTN_B: u16 = 0x131;
const BTN_X: u16 = 0x133;
const BTN_Y: u16 = 0x134;
const BTN_TL: u16 = 0x136;
const BTN_TR: u16 = 0x137;
const BTN_TL2: u16 = 0x138;
const BTN_TR2: u16 = 0x139;
const BTN_SELECT: u16 = 0x13a;
const BTN_START: u16 = 0x13b;
const BTN_THUMBL: u16 = 0x13d;
const BTN_THUMBR: u16 = 0x13e;
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;
const KEY_MAX: u16 = 0x2ff;

fn parse_linux_bitmask(text: &str) -> Vec<u16> {
    let word_bits = usize::BITS as usize;
    let mut set_bits = Vec::new();
    let words: Vec<&str> = text.split_whitespace().collect();
    for (word_idx, word) in words.iter().rev().enumerate() {
        let Ok(val) = usize::from_str_radix(word, 16) else {
            continue;
        };
        if val == 0 {
            continue;
        }
        for bit in 0..word_bits {
            if (val & (1usize << bit)) != 0
                && let Ok(code) = u16::try_from(word_idx * word_bits + bit)
            {
                set_bits.push(code);
            }
        }
    }
    set_bits
}

fn joydev_button_map_from_key_bits(key_bits: &[u16]) -> Vec<u16> {
    let mut out = Vec::new();
    for &code in key_bits {
        if (BTN_JOYSTICK..=KEY_MAX).contains(&code) {
            out.push(code);
        }
    }
    for &code in key_bits {
        if (BTN_MISC..BTN_JOYSTICK).contains(&code) {
            out.push(code);
        }
    }
    out
}

/// True when the device exposes buttons in the Linux gamepad range
/// (`BTN_JOYSTICK` 0x120 .. `BTN_THUMBR` 0x13e). Pointer/tablet joydev nodes
/// expose only mouse/touch codes and must not drive game input.
fn has_gamepad_buttons(codes: &[u16]) -> bool {
    codes
        .iter()
        .any(|&code| (BTN_JOYSTICK..=BTN_THUMBR).contains(&code))
}

fn canonical_button(code: u16) -> Option<usize> {
    match code {
        BTN_A => Some(0),
        BTN_B => Some(1),
        BTN_X => Some(2),
        BTN_Y => Some(3),
        BTN_TL => Some(4),
        BTN_TR => Some(5),
        BTN_TL2 => Some(6),
        BTN_TR2 => Some(7),
        BTN_SELECT => Some(SELECT_BUTTON),
        BTN_START => Some(9),
        BTN_THUMBL => Some(10),
        BTN_THUMBR => Some(11),
        BTN_DPAD_UP => Some(DPAD_UP),
        BTN_DPAD_DOWN => Some(DPAD_DOWN),
        BTN_DPAD_LEFT => Some(DPAD_LEFT),
        BTN_DPAD_RIGHT => Some(DPAD_RIGHT),
        _ => None,
    }
}

struct LinuxJsDevice {
    path: String,
    file: File,
    name: String,
    button_map: Vec<u16>,
    semantic_gamepad: bool,
    buttons: u32,
    axis: [i32; 2],
    dpad: [i32; 2],
}

impl LinuxJsDevice {
    fn try_open_path(path: &str, idx: usize) -> Option<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(O_NONBLOCK)
            .open(path)
            .ok()?;
        let name = std::fs::read_to_string(format!("/sys/class/input/js{idx}/device/name"))
            .map(|s| s.trim().to_owned())
            .unwrap_or_else(|_| format!("Gamepad {idx}"));
        let button_map = std::fs::read_to_string(format!(
            "/sys/class/input/js{idx}/device/capabilities/key"
        ))
        .map(|s| joydev_button_map_from_key_bits(&parse_linux_bitmask(&s)))
        .unwrap_or_default();
        let semantic_gamepad = button_map.contains(&BTN_A);
        if !has_gamepad_buttons(&button_map) {
            log::info!("ignoring non-gamepad js device: {name} ({path})");
            return None;
        }
        log::info!("gamepad connected: {name} ({path})");
        Some(Self {
            path: path.to_owned(),
            file,
            name,
            button_map,
            semantic_gamepad,
            buttons: 0,
            axis: [0, 0],
            dpad: [0, 0],
        })
    }

    fn map_button(&self, num: usize) -> Option<usize> {
        if self.semantic_gamepad {
            let code = *self.button_map.get(num)?;
            canonical_button(code)
        } else if num < 16 {
            Some(num)
        } else {
            None
        }
    }

    /// Drain all queued 8-byte `js_event` packets; true = disconnected.
    fn drain(&mut self) -> bool {
        let mut buf = [0u8; 8 * 16];
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => return true,
                Ok(n) => {
                    for ev in buf[..n].as_chunks::<8>().0 {
                        let val = i16::from_le_bytes([ev[4], ev[5]]);
                        let kind = ev[6];
                        let num = ev[7] as usize;
                        match kind & !JS_EVENT_INIT {
                            JS_EVENT_BUTTON => {
                                if let Some(btn) = self.map_button(num) {
                                    if val != 0 {
                                        self.buttons |= 1 << btn;
                                    } else {
                                        self.buttons &= !(1 << btn);
                                    }
                                }
                            }
                            JS_EVENT_AXIS => {
                                let scaled = (i32::from(val) * 1000) / 32767;
                                match num {
                                    0 => self.axis[0] = scaled,
                                    1 => self.axis[1] = scaled,
                                    6 => self.dpad[0] = scaled,
                                    7 => self.dpad[1] = scaled,
                                    _ => {}
                                }
                            }
                            _ => {}
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return false,
                Err(_) => return true,
            }
        }
    }

    fn pad_state(&self) -> PadState {
        let mut axis = self.axis;
        let (mut dx, mut dy) = (self.dpad[0], self.dpad[1]);
        if self.semantic_gamepad {
            if self.buttons & (1 << DPAD_LEFT) != 0 {
                dx = -1000;
            }
            if self.buttons & (1 << DPAD_RIGHT) != 0 {
                dx = 1000;
            }
            if self.buttons & (1 << DPAD_UP) != 0 {
                dy = -1000;
            }
            if self.buttons & (1 << DPAD_DOWN) != 0 {
                dy = 1000;
            }
        }
        if dx < -300 {
            axis[0] = -1000;
        } else if dx > 300 {
            axis[0] = 1000;
        }
        if dy < -300 {
            axis[1] = -1000;
        } else if dy > 300 {
            axis[1] = 1000;
        }
        crate::platform::padmap::map(self.buttons, axis, self.semantic_gamepad)
    }

    fn start_held(&self) -> bool {
        self.semantic_gamepad && self.buttons & (1 << 9) != 0
    }
}

fn disabled() -> bool {
    std::env::var_os("TH09_NO_GAMEPAD").is_some()
}

/// Up to two hot-pluggable controllers (TH09 supports P1/P2 pads).
#[derive(Default)]
pub struct Joystick {
    devs: Vec<LinuxJsDevice>,
    next_scan: Option<Instant>,
}

impl Joystick {
    pub fn new() -> Self {
        if disabled() {
            return Self::default();
        }
        let mut j = Self {
            devs: Vec::new(),
            next_scan: None,
        };
        j.scan();
        j
    }

    fn scan(&mut self) {
        if self.devs.len() >= 2 {
            self.next_scan = Some(Instant::now() + JS_SCAN_INTERVAL);
            return;
        }
        for idx in 0..8 {
            if self.devs.len() >= 2 {
                break;
            }
            let path = format!("/dev/input/js{idx}");
            if self.devs.iter().any(|d| d.path == path) {
                continue;
            }
            if let Some(dev) = LinuxJsDevice::try_open_path(&path, idx) {
                self.devs.push(dev);
            }
        }
        self.next_scan = Some(Instant::now() + JS_SCAN_INTERVAL);
    }

    /// Number of verified gamepads currently opened by the hotplug monitor.
    #[must_use]
    pub fn connected_count(&self) -> usize {
        self.devs.len()
    }

    pub fn pump(&mut self) {
        if disabled() {
            return;
        }
        let mut i = 0;
        while i < self.devs.len() {
            if self.devs[i].drain() {
                log::info!("gamepad disconnected: {}", self.devs[i].name);
                self.devs.remove(i);
            } else {
                i += 1;
            }
        }
        let now = Instant::now();
        if self.devs.len() < 2 && self.next_scan.is_none_or(|t| now >= t) {
            self.scan();
        }
    }

    /// One poll for both controller slots and physical Start-held flags.
    pub fn poll(&mut self) -> ([PadState; 2], [bool; 2]) {
        self.pump();
        let mut pads = [PadState::default(); 2];
        let mut starts = [false; 2];
        for (slot, dev) in self.devs.iter().take(2).enumerate() {
            pads[slot] = dev.pad_state();
            starts[slot] = dev.start_held();
        }
        (pads, starts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_button_index_matches_xbox_layout() {
        assert_eq!(SELECT_BUTTON, 8);
    }

    #[test]
    fn non_gamepad_pointer_devices_are_rejected() {
        const BTN_LEFT: u16 = 0x110;
        const BTN_EXTRA: u16 = 0x114;
        const BTN_TOUCH: u16 = 0x14a;
        let pointer_codes: Vec<u16> = (BTN_LEFT..=BTN_EXTRA).chain([BTN_TOUCH]).collect();
        assert!(!has_gamepad_buttons(&pointer_codes));
        assert!(!has_gamepad_buttons(&[]));
        assert!(has_gamepad_buttons(&[BTN_LEFT, BTN_A]));
        assert!(has_gamepad_buttons(&[BTN_JOYSTICK]));
        assert!(has_gamepad_buttons(&[BTN_THUMBR]));
    }

    #[test]
    fn xpad_semantic_mapping() {
        const BTN_MODE: u16 = 0x13c;
        let map = joydev_button_map_from_key_bits(&[
            BTN_A, BTN_B, BTN_X, BTN_Y, BTN_TL, BTN_TR, BTN_SELECT, BTN_START, BTN_MODE,
            BTN_THUMBL, BTN_THUMBR,
        ]);
        let mapped: Vec<Option<usize>> = map.iter().copied().map(canonical_button).collect();
        assert_eq!(
            mapped,
            vec![
                Some(0),
                Some(1),
                Some(2),
                Some(3),
                Some(4),
                Some(5),
                Some(SELECT_BUTTON),
                Some(9),
                None,
                Some(10),
                Some(11),
            ]
        );
    }
}
