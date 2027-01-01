//! Developer/test switches from `TH09_*` environment variables. Player
//! settings are the original `th09.cfg` edited in-game under Options.

use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub game_dir: Option<PathBuf>,
    pub save_dir: Option<PathBuf>,
    pub font: Option<String>,
    pub seed: Option<u16>,
    pub turbo: u32,
    pub input: Option<String>,
    pub no_audio: bool,
    /// Verification harness only: create a hidden non-fullscreen Wayland
    /// window and render offscreen at capture time.
    pub headless: bool,
    /// Verification harness only: advance 60 Hz logic frames without pacing
    /// and skip swapchain acquisition/presentation on non-capture frames.
    pub fast_frames: bool,
    /// Accepted for harness compatibility; TH09 has no boot delay stage.
    pub fast_boot: bool,
    /// Debug `TH09_SHOT=<frame>`: capture the rendered frame and exit.
    pub shot: Option<u64>,
    pub shot_path: Option<PathBuf>,
}

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn env_bool(name: &str) -> bool {
    env(name).is_some_and(|v| matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "on" | "yes"))
}

fn env_parse<T: std::str::FromStr>(name: &str) -> Option<T> {
    let v = env(name)?;
    match v.parse() {
        Ok(x) => Some(x),
        Err(_) => {
            log::warn!("{name}={v}: invalid value; ignored");
            None
        }
    }
}

/// Scripted debug input (`TH09_INPUT`): semicolon-separated
/// `FRAME[-END]:KEYS_HEX` entries; `KEYS_HEX` is the TH09 input word added
/// to the host poll on those logic frames (inclusive range).
#[derive(Clone, Debug, Default)]
pub struct InputScript {
    entries: Vec<(u64, u64, u16)>,
}

impl InputScript {
    pub fn parse(s: &str) -> Option<Self> {
        let mut entries = Vec::new();
        for part in s.split(';') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (frames, keys) = part.split_once(':')?;
            let keys = u16::from_str_radix(keys.trim().trim_start_matches("0x"), 16).ok()?;
            let (start, end) = match frames.trim().split_once('-') {
                Some((a, b)) => (a.trim().parse::<u64>().ok()?, b.trim().parse::<u64>().ok()?),
                None => {
                    let f = frames.trim().parse::<u64>().ok()?;
                    (f, f)
                }
            };
            entries.push((start, end.max(start), keys));
        }
        Some(Self { entries })
    }

    pub fn keys_at(&self, frame: u64) -> u16 {
        self.entries
            .iter()
            .filter(|&&(start, end, _)| frame >= start && frame <= end)
            .fold(0, |acc, &(_, _, keys)| acc | keys)
    }
}

impl Settings {
    pub fn from_env() -> Self {
        Self {
            game_dir: env("TH09_DIR").map(PathBuf::from),
            save_dir: None,
            font: env("TH09_FONT"),
            seed: env_parse("TH09_SEED"),
            turbo: env_parse("TH09_TURBO").unwrap_or(0),
            input: env("TH09_INPUT"),
            no_audio: env_bool("TH09_NO_AUDIO"),
            headless: env_bool("TH09_HEADLESS"),
            fast_frames: env_bool("TH09_FAST_FRAMES"),
            fast_boot: env_bool("TH09_FAST_BOOT"),
            shot: env_parse("TH09_SHOT"),
            shot_path: env("TH09_SHOT_PATH").map(PathBuf::from),
        }
    }

    pub fn for_game(dir: PathBuf) -> Self {
        let mut s = Self::from_env();
        s.game_dir = Some(dir.clone());
        s.save_dir = Some(dir);
        s
    }

    pub fn storage(&self) -> crate::platform::Storage {
        crate::platform::Storage::new(self.save_dir.clone())
    }

    pub fn is_tool_run(&self) -> bool {
        self.shot.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_script_parses_ranges_and_single_frames() {
        let s = InputScript::parse("10:20; 12-13:1000; 15:0x80").expect("script");
        assert_eq!(s.keys_at(9), 0);
        assert_eq!(s.keys_at(10), 0x20);
        assert_eq!(s.keys_at(11), 0);
        assert_eq!(s.keys_at(12), 0x1000);
        assert_eq!(s.keys_at(13), 0x1000);
        assert_eq!(s.keys_at(15), 0x80);
        assert!(InputScript::parse("bad").is_none());
    }
}
