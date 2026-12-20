//! Neutral start-up and game-folder helpers.

use std::fs;
use std::path::{Path, PathBuf};

pub fn version_line() -> String {
    env!("CARGO_PKG_VERSION").to_owned()
}

// A game folder holds both th09.dat and thbgm.dat (any letter case).
pub fn is_game_dir(dir: &Path) -> bool {
    crate::sources::find_file(dir, "th09.dat").is_file()
        && crate::sources::find_file(dir, "thbgm.dat").is_file()
}

// Standard system SoundFont search directories (MIDI music mode).
pub fn soundfont_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = [
        "/usr/share/soundfonts",
        "/usr/share/sounds/sf2",
        "/usr/share/sf2",
        "/usr/local/share/soundfonts",
        "/usr/local/share/sounds/sf2",
    ]
    .iter()
    .map(Into::into)
    .collect();
    if let Some(base) = directories::BaseDirs::new() {
        dirs.push(base.data_dir().join("soundfonts"));
    }
    dirs
}

fn canonical_game_dir(path: &Path, label: &str) -> Result<PathBuf, String> {
    if !is_game_dir(path) {
        return Err(format!(
            "{label} {}: no th09.dat/thbgm.dat in this folder",
            path.display()
        ));
    }
    fs::canonicalize(path)
        .map_err(|e| format!("cannot resolve {label} {}: {e}", path.display()))
}

/// Resolve the folder to run directly, without any chooser:
/// explicit `--assets`, `TH09_ASSETS_DIR`, installed `$XDG_DATA_HOME/th09-rs`, then the current directory.
/// The returned path is canonical.
pub fn resolve_game_dir(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(dir) = explicit {
        return canonical_game_dir(dir, "assets directory");
    }
    if let Some(dir) = std::env::var_os("TH09_ASSETS_DIR").filter(|v| !v.is_empty()) {
        return canonical_game_dir(Path::new(&dir), "TH09_ASSETS_DIR");
    }
    if let Some(dir) = crate::installer::installed_data_dir() {
        return canonical_game_dir(&dir, "installed assets directory");
    }
    if let Ok(cwd) = std::env::current_dir()
        && is_game_dir(&cwd)
    {
        return canonical_game_dir(&cwd, "current directory");
    }
    Err(
        "no game assets found (need both th09.dat and thbgm.dat)"
            .to_owned(),
    )
}
