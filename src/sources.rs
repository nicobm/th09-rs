//! Local game directory and `th09.dat`/`thbgm.dat` access.

use std::path::{Path, PathBuf};

use crate::formats::archive::{Archive, ArchiveError};

/// Case-insensitive file lookup in a game folder (exact name wins).
pub fn find_file(dir: &Path, name: &str) -> PathBuf {
    let exact = dir.join(name);
    if exact.exists() {
        return exact;
    }
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(name))
        .map_or(exact, |e| e.path())
}

/// Assets loaded for a launch: the PBGZ archive and required BGM archive.
pub struct GameData {
    pub dir: PathBuf,
    pub archive: Archive,
    pub bgm_path: Option<PathBuf>,
}

impl GameData {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let dat = find_file(dir, "th09.dat");
        let bytes = std::fs::read(&dat)
            .map_err(|e| format!("cannot read {}: {e}", dat.display()))?;
        let archive = Archive::from_bytes(bytes)
            .map_err(|e: ArchiveError| format!("{}: {e}", dat.display()))?;
        let bgm = find_file(dir, "thbgm.dat");
        if !bgm.is_file() {
            return Err(format!("missing required BGM archive {}", bgm.display()));
        }
        let bgm_path = Some(bgm);
        Ok(Self {
            dir: dir.to_path_buf(),
            archive,
            bgm_path,
        })
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        self.archive
            .read(name)
            .map_err(|e| format!("{name}: {e}"))
    }

    pub fn has_bgm_dat(&self) -> bool {
        self.bgm_path.is_some()
    }

    pub fn read_save(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.dir.join(name)).ok()
    }

    pub fn write_save(&self, name: &str, data: &[u8]) -> std::io::Result<()> {
        crate::platform::write_atomic(&self.dir.join(name), data)
    }
}
