//! Pure-Rust XDG base-directory helpers.
//!
//! Replaces the `directories`/`dirs-sys` dependency and its `libc`
//! `getpwuid_r` fallback for this Linux-only port: paths are derived from
//! environment variables only, with the XDG absolute-path validation rules.

use std::path::{Path, PathBuf};

/// Read an environment variable as an absolute path, ignoring empty or
/// relative values per the XDG Base Directory specification.
pub fn absolute_env_path(key: &str) -> Option<PathBuf> {
    let value = std::env::var_os(key)?;
    if value.is_empty() {
        return None;
    }
    let path = PathBuf::from(value);
    path.is_absolute().then_some(path)
}

/// Pure helper for `$XDG_DATA_HOME`, falling back to `$HOME/.local/share`.
pub fn data_home_from(home: Option<&Path>, xdg_data_home: Option<&Path>) -> Option<PathBuf> {
    if let Some(path) = xdg_data_home
        && path.is_absolute()
    {
        return Some(path.to_path_buf());
    }
    home.filter(|path| path.is_absolute())
        .map(|path| path.join(".local/share"))
}

/// `$XDG_DATA_HOME` or `$HOME/.local/share`.
pub fn data_home() -> Option<PathBuf> {
    let home = absolute_env_path("HOME");
    let xdg = absolute_env_path("XDG_DATA_HOME");
    data_home_from(home.as_deref(), xdg.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_data_home_prefers_absolute_override() {
        let home = Path::new("/home/player");
        assert_eq!(
            data_home_from(Some(home), Some(Path::new("/data/override"))),
            Some(PathBuf::from("/data/override"))
        );
        assert_eq!(
            data_home_from(Some(home), Some(Path::new("relative"))),
            Some(PathBuf::from("/home/player/.local/share"))
        );
        assert_eq!(
            data_home_from(None, Some(Path::new("/data/override"))),
            Some(PathBuf::from("/data/override"))
        );
        assert_eq!(data_home_from(None, None), None);
        assert_eq!(
            data_home_from(Some(Path::new("relative")), None),
            None
        );
    }
}
