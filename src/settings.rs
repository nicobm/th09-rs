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
}
