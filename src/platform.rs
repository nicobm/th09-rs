//! Platform services: Wayland keyboard state, Linux joystick polling, save
//! storage, clocks and atomic writes.

pub mod csd_font;
pub mod game_window;
pub mod keymap;
pub mod padmap;

use std::path::{Path, PathBuf};
use std::time::Instant;
use winit::keyboard::KeyCode;

use crate::core::unsorted::input::PadState;

#[cfg(test)]
pub fn map_key(k: KeyCode) -> u16 {
    keymap::table()
        .iter()
        .find(|e| e.0 == k)
        .map_or(0, |e| e.1)
}

/// Keyboard device over the fixed `keymap.rs` table. Focus loss models a
/// failing device read (all keys released).
#[derive(Clone, Debug)]
pub struct Keyboard {
    table: &'static [(KeyCode, u16)],
    keys: u64,
    failed: bool,
}

impl Default for Keyboard {
    fn default() -> Self {
        Self {
            table: keymap::table(),
            keys: 0,
            failed: false,
        }
    }
}

impl Keyboard {
    pub fn key(&mut self, k: KeyCode, down: bool) {
        let Some(i) = self.table.iter().position(|e| e.0 == k) else {
            return;
        };
        if down {
            self.keys |= 1 << i;
        } else {
            self.keys &= !(1 << i);
        }
    }

    pub fn set_focus(&mut self, focused: bool) {
        self.failed = !focused;
        if !focused {
            self.keys = 0;
        }
    }

    pub fn word(&mut self) -> u16 {
        if self.failed {
            return 0;
        }
        self.table
            .iter()
            .enumerate()
            .filter(|(i, _)| self.keys >> i & 1 != 0)
            .fold(0, |w, (_, e)| w | e.1)
    }
}

#[derive(Clone, Debug, Default)]
pub struct InputMux {
    pub keyboard: Keyboard,
}

impl InputMux {
    pub fn set_focus(&mut self, focused: bool) {
        self.keyboard.set_focus(focused);
    }
    pub fn poll(&mut self) -> u16 {
        self.keyboard.word()
    }
}

/// Raw host poll for one frame.
#[derive(Clone, Debug, Default)]
pub struct RawInput {
    pub keys: u16,
    pub pads: [PadState; 2],
    pub pad_start: [bool; 2],
}

/// Save storage rooted at the resolved game data directory.
#[derive(Clone, Debug, Default)]
pub struct Storage {
    save_dir: Option<PathBuf>,
}

impl Storage {
    pub fn new(save_dir: Option<PathBuf>) -> Self {
        Self { save_dir }
    }
    pub fn set_save_dir(&mut self, dir: Option<PathBuf>) {
        self.save_dir = dir;
    }
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.save_dir.as_ref()?.join(name)).ok()
    }
    pub fn write(&self, name: &str, data: &[u8]) {
        let Some(dir) = &self.save_dir else { return };
        let path = dir.join(name);
        if let Err(e) = write_atomic(&path, data) {
            log::warn!("{}: {e}", path.display());
        }
    }
    pub fn mkdir(&self, name: &str) {
        if let Some(dir) = &self.save_dir
            && let Err(e) = std::fs::create_dir_all(dir.join(name))
        {
            log::warn!("{}: {e}", dir.join(name).display());
        }
    }
    pub fn list(&self, prefix: &str) -> Vec<String> {
        let Some(dir) = &self.save_dir else {
            return Vec::new();
        };
        let (sub, file) = prefix.rsplit_once('/').unwrap_or(("", prefix));
        let Ok(rd) = std::fs::read_dir(dir.join(sub)) else {
            return Vec::new();
        };
        rd.filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.starts_with(file) && !n.ends_with(".tmp"))
            .map(|n| if sub.is_empty() { n } else { format!("{sub}/{n}") })
            .collect()
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    write_atomic_with(path, |f| std::io::Write::write_all(f, data))
}

fn write_atomic_with(
    path: &Path,
    fill: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty());
    if let Some(d) = dir {
        std::fs::create_dir_all(d)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    let res = std::fs::File::create(&tmp).and_then(|mut f| {
        fill(&mut f)?;
        f.sync_all()
    });
    let res = res.and_then(|()| std::fs::rename(&tmp, path));
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
        return res;
    }
    if let Some(d) = dir {
        let _ = std::fs::File::open(d).and_then(|f| f.sync_all());
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

#[derive(Clone, Debug)]
pub struct Clock {
    epoch: Instant,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
        }
    }
}

impl Clock {
    pub fn boot_ms(&self) -> u32 {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        ms as u32
    }
    pub fn ticks_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }
    pub fn local_time(&self) -> LocalTime {
        let t = crate::datetime::local_time_now();
        LocalTime {
            year: t.year,
            month: t.month,
            day: t.day,
            hour: t.hour,
            minute: t.minute,
            second: t.second,
        }
    }
}

#[derive(Default)]
pub struct AppHost {
    pub input: InputMux,
    pub joystick: crate::joystick::Joystick,
    pub storage: Storage,
    pub clock: Clock,
}

impl AppHost {
    pub fn new(storage: Storage) -> Self {
        Self {
            input: InputMux::default(),
            joystick: crate::joystick::Joystick::new(),
            storage,
            clock: Clock::default(),
        }
    }

    pub fn poll_input(&mut self) -> RawInput {
        let mut r = RawInput {
            keys: self.input.poll(),
            ..Default::default()
        };
        let (pads, start) = self.joystick.poll();
        r.pads = pads;
        r.pad_start = start;
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::unsorted::input::*;

    #[test]
    fn key_table() {
        assert_eq!(map_key(KeyCode::Numpad8), UP);
        assert_eq!(map_key(KeyCode::Numpad3), DOWN | RIGHT);
        assert_eq!(map_key(KeyCode::Numpad7), 0x50);
        assert_eq!(map_key(KeyCode::Numpad9), 0x90);
        assert_eq!(map_key(KeyCode::Numpad1), 0x60);
        assert_eq!(map_key(KeyCode::Numpad3), 0xA0);
        assert_eq!(map_key(KeyCode::NumpadEnter), 0);
        assert_eq!(map_key(KeyCode::Enter), ENTER);
        assert_eq!(map_key(KeyCode::KeyR), RESET);
        let mut k = Keyboard::default();
        k.key(KeyCode::KeyZ, true);
        assert_eq!(k.word(), SHOT);
        k.set_focus(false);
        assert_eq!(k.word(), 0);
        k.set_focus(true);
        assert_eq!(k.word(), 0);
        k.key(KeyCode::KeyZ, true);
        assert_eq!(k.word(), SHOT);
    }

    #[test]
    fn atomic_write_failure_keeps_old_file() {
        let dir = std::env::temp_dir().join(format!("th09-atomic-{}", std::process::id()));
        let path = dir.join("score.dat");
        write_atomic(&path, b"old").expect("write old");
        let err = write_atomic_with(&path, |f| {
            std::io::Write::write_all(f, b"ne")?;
            Err(std::io::Error::other("disk full"))
        });
        assert!(err.is_err());
        assert_eq!(std::fs::read(&path).expect("read"), b"old");
        assert!(!dir.join("score.dat.tmp").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
