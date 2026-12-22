//! Headless asset verification and rootless user installation.
//!
//! The installer never opens a window and never mutates the process environment.  Tests inject
//! their own destination paths through [`InstallPaths`] and [`install_from_source_at`], so they
//! can never touch the real home directory.  Both directory trees and `.zip` archives are scanned
//! for the expected filenames (`th09.dat`, `thbgm.dat`), ignoring extra
//! files while rejecting unsafe archive paths, symlinks, duplicates, and oversized entries.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};

/// Files an archive may contain. Both the game archive and the BGM archive are
/// required; settings and scores are optional user saves.
const ASSET_NAMES: [&str; 4] = ["th09.dat", "thbgm.dat", "th09.cfg", "score.dat"];
const SAVE_NAMES: [&str; 2] = ["th09.cfg", "score.dat"];
const CONTENT_NAMES: [&str; 2] = ["th09.dat", "thbgm.dat"];
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_DIR_DEPTH: usize = 4;

/// The embedded icon used by the desktop entry.
pub const ICON_SVG: &str = include_str!("../assets/th09-rs.svg");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallPaths {
    pub data_dir: PathBuf,
    pub bin_path: PathBuf,
    pub desktop_path: PathBuf,
    pub icon_path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifyReport {
    pub source: PathBuf,
    pub from_zip: bool,
    pub files: Vec<FileInfo>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallReport {
    pub source: PathBuf,
    pub from_zip: bool,
    pub binary: FileInfo,
    pub files: Vec<FileInfo>,
    pub warnings: Vec<String>,
    pub paths: InstallPaths,
}

fn absolute_env_path(key: &str) -> Option<PathBuf> {
    let value = std::env::var_os(key)?;
    if value.is_empty() {
        return None;
    }
    let path = PathBuf::from(value);
    path.is_absolute().then_some(path)
}

/// Destination paths derived from an explicit home and XDG overrides.  This is deliberately pure
/// so tests can use temporary paths without touching `HOME` or any other process-wide state.
pub fn install_paths_from(
    home: Option<&Path>,
    xdg_data_home: Option<&Path>,
    xdg_bin_home: Option<&Path>,
) -> Result<InstallPaths, String> {
    if let Some(home) = home
        && !home.is_absolute()
    {
        return Err("HOME must be an absolute path".into());
    }
    let data_base = match xdg_data_home {
        Some(p) if p.is_absolute() => p.to_path_buf(),
        Some(_) => {
            return Err("XDG_DATA_HOME must be an absolute path".into());
        }
        None => home
            .filter(|p| p.is_absolute())
            .ok_or_else(|| "HOME must be set to an absolute path (or set XDG_DATA_HOME)".to_owned())?
            .join(".local/share"),
    };
    let bin_base = match xdg_bin_home {
        Some(p) if p.is_absolute() => p.to_path_buf(),
        Some(_) => {
            return Err("XDG_BIN_HOME must be an absolute path".into());
        }
        None => home
            .filter(|p| p.is_absolute())
            .ok_or_else(|| "HOME must be set to an absolute path (or set XDG_BIN_HOME)".to_owned())?
            .join(".local/bin"),
    };
    let data_dir = data_base.join("th09-rs");
    Ok(InstallPaths {
        bin_path: bin_base.join("th09"),
        icon_path: data_base.join("icons/hicolor/scalable/apps/th09-rs.svg"),
        desktop_path: data_base.join("applications/th09-rs.desktop"),
        data_dir,
    })
}

/// Paths for a normal per-user install, honouring `XDG_DATA_HOME` and `XDG_BIN_HOME` when they
/// are absolute, and otherwise using `$HOME/.local/{share,bin}`.
pub fn user_install_paths() -> Result<InstallPaths, String> {
    let home = absolute_env_path("HOME");
    let xdg_data = absolute_env_path("XDG_DATA_HOME");
    let xdg_bin = absolute_env_path("XDG_BIN_HOME");
    // Relative XDG variables are rejected instead of being resolved against an arbitrary CWD.
    // If HOME is absent we still allow an install when both XDG overrides are usable.
    if let Some(path) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(path);
        if p.is_relative() {
            return Err("XDG_DATA_HOME must be an absolute path".into());
        }
    }
    if let Some(path) = std::env::var_os("XDG_BIN_HOME").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(path);
        if p.is_relative() {
            return Err("XDG_BIN_HOME must be an absolute path".into());
        }
    }
    install_paths_from(home.as_deref(), xdg_data.as_deref(), xdg_bin.as_deref())
}

/// The installed XDG data directory, if it exists and holds main content.
pub fn installed_data_dir() -> Option<PathBuf> {
    let dir = crate::xdg::data_home()?.join("th09-rs");
    crate::startup::is_game_dir(&dir).then_some(dir)
}

fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    if let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) {
        return ma.dev() == mb.dev() && ma.ino() == mb.ino();
    }
    false
}

/// Report a source read back to the caller using `[OK]`, `[WARN]`, and `[INFO]`.
pub fn print_verify_report(report: &VerifyReport) {
    println!("Source: {} ({})", report.source.display(), if report.from_zip { "ZIP" } else { "directory" });
    for file in &report.files {
        println!(
            "[OK] {} — {} bytes — SHA-256 {}",
            file.name, file.size, file.sha256
        );
    }
    for warning in &report.warnings {
        println!("[WARN] {warning}");
    }
    println!("[INFO] No official hash baseline is enforced; SHA-256 values are informational.");
}

fn print_install_warnings(warnings: &[String]) {
    for warning in warnings {
        println!("[WARN] {warning}");
    }
}

pub fn print_install_report(report: &InstallReport) {
    println!("Binary: {}", report.paths.bin_path.display());
    println!("Assets: {}", report.paths.data_dir.display());
    println!("Icon: {}", report.paths.icon_path.display());
    println!("Desktop: {}", report.paths.desktop_path.display());
    println!("Checksums:");
    println!(
        "  [OK] th09 — {} bytes — SHA-256 {}",
        report.binary.size, report.binary.sha256
    );
    for file in &report.files {
        println!(
            "  [OK] {} — {} bytes — SHA-256 {}",
            file.name, file.size, file.sha256
        );
    }
    print_install_warnings(&report.warnings);
}

/// Verify a directory or ZIP without writing anything.
pub fn verify_source(source: &Path) -> Result<VerifyReport, String> {
    read_source(source, None)
}

#[derive(Clone, Debug)]
enum SourceKind {
    Directory,
    Zip,
}

#[derive(Debug)]
struct Candidate {
    /// Canonical installed filename.
    name: String,
    /// Original path for directory input, index in the archive for ZIP input.
    source: CandidateSource,
    size: u64,
}

#[derive(Debug)]
enum CandidateSource {
    Path(PathBuf),
    ZipIndex(usize),
}

fn validate_zip_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("ZIP contains an entry with an empty name".into());
    }
    if name.starts_with('/') || name.starts_with('\\') || name.contains(':') {
        return Err(format!("ZIP entry has an absolute path: {name:?}"));
    }
    if name.split(['/', '\\']).any(|part| part == "..") {
        return Err(format!("ZIP entry escapes the archive root: {name:?}"));
    }
    Ok(())
}

fn has_main_content(names: &[String]) -> bool {
    CONTENT_NAMES
        .iter()
        .all(|required| names.iter().any(|n| n == required))
}

fn classify_source(source: &Path) -> Result<SourceKind, String> {
    let meta = fs::metadata(source)
        .map_err(|e| format!("cannot access source {}: {e}", source.display()))?;
    if meta.is_dir() {
        return Ok(SourceKind::Directory);
    }
    if meta.is_file()
        && source
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        return Ok(SourceKind::Zip);
    }
    Err(format!(
        "source {} is not a directory or .zip archive",
        source.display()
    ))
}

fn directory_candidates(root: &Path) -> Result<Vec<Candidate>, String> {
    let mut best: [Option<(usize, Candidate)>; ASSET_NAMES.len()] = std::array::from_fn(|_| None);
    let mut queue = std::collections::VecDeque::new();
    queue.push_back((root.to_path_buf(), 0usize));
    while let Some((dir, depth)) = queue.pop_front() {
        let entries = fs::read_dir(&dir)
            .map_err(|e| format!("cannot read directory {}: {e}", dir.display()))?;
        for entry in entries.flatten() {
            let Ok(ftype) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if ftype.is_dir() {
                if depth < MAX_DIR_DEPTH {
                    queue.push_back((path, depth + 1));
                }
                continue;
            }
            // Allow symlinks only when they point to a regular file; directory symlinks are not
            // descended to avoid loops or escaping the root.
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Some((slot_idx, &canonical)) = ASSET_NAMES
                .iter()
                .enumerate()
                .find(|(_, n)| file_name.eq_ignore_ascii_case(n))
            else {
                continue;
            };
            let candidate = Candidate {
                name: canonical.to_string(),
                source: CandidateSource::Path(path),
                size: meta.len(),
            };
            match &best[slot_idx] {
                Some((best_depth, _)) if *best_depth < depth => {}
                Some((best_depth, _)) if *best_depth == depth => {
                    return Err(format!(
                        "{}: multiple files match {canonical} at depth {depth}",
                        root.display()
                    ));
                }
                _ => best[slot_idx] = Some((depth, candidate)),
            }
        }
    }
    let mut candidates: Vec<Candidate> = best.into_iter().flatten().map(|(_, c)| c).collect();
    sort_candidates(&mut candidates);
    Ok(candidates)
}

fn sort_candidates(candidates: &mut [Candidate]) {
    candidates.sort_by_key(|c| ASSET_NAMES.iter().position(|n| *n == c.name).unwrap_or(usize::MAX));
}

fn zip_candidates(archive: &mut zip::ZipArchive<File>) -> Result<Vec<Candidate>, String> {
    if archive.metadata().has_duplicate_names() {
        return Err("ZIP contains duplicate entry names".into());
    }
    let mut candidates = Vec::new();
    let mut seen = Vec::new();
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("cannot read ZIP entry {i}: {e}"))?;
        let name = entry
            .name()
            .map_err(|e| format!("ZIP entry {i} has an invalid name: {e}"))?
            .into_owned();
        validate_zip_name(&name)?;
        if entry.is_symlink() {
            return Err(format!("ZIP contains a symlink entry: {name:?}"));
        }
        if let Some(mode) = entry.unix_mode() {
            let kind = mode & 0o170_000;
            if !entry.is_dir() && kind != 0 && kind != 0o100_000 {
                return Err(format!("ZIP contains a non-regular entry: {name:?}"));
            }
        }
        if entry.is_dir() || name.ends_with('/') || name.ends_with('\\') {
            continue;
        }
        let base = name.rsplit(['/', '\\']).next().unwrap_or(&name);
        let Some(&canonical) = ASSET_NAMES
            .iter()
            .find(|n| base.eq_ignore_ascii_case(n))
        else {
            continue;
        };
        if entry.encrypted() {
            return Err(format!("ZIP contains an encrypted entry: {name:?}"));
        }
        if seen.iter().any(|n: &String| n == canonical) {
            return Err(format!("ZIP contains duplicate entries for {canonical:?}"));
        }
        let size = entry.size();
        if size > MAX_FILE_BYTES {
            return Err(format!(
                "ZIP entry {canonical:?} is too large ({size} bytes; limit {MAX_FILE_BYTES})"
            ));
        }
        total = total
            .checked_add(size)
            .ok_or_else(|| "ZIP uncompressed size overflows".to_owned())?;
        if total > MAX_TOTAL_BYTES {
            return Err(format!(
                "ZIP expands to too much data (limit {MAX_TOTAL_BYTES} bytes)"
            ));
        }
        seen.push(canonical.to_string());
        candidates.push(Candidate {
            name: canonical.to_string(),
            source: CandidateSource::ZipIndex(i),
            size,
        });
    }
    sort_candidates(&mut candidates);
    Ok(candidates)
}

struct DigestWriter<W: Write> {
    inner: W,
    hasher: Sha256,
    written: u64,
    limit: u64,
}

impl<W: Write> Write for DigestWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let next = self.written.saturating_add(buf.len() as u64);
        if next > self.limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "source file exceeds the size limit",
            ));
        }
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.written += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn digest_reader<R: Read, W: Write>(
    mut reader: R,
    writer: W,
    limit: u64,
    label: &str,
) -> Result<(u64, String), String> {
    let mut sink = DigestWriter {
        inner: writer,
        hasher: Sha256::new(),
        written: 0,
        limit,
    };
    io::copy(&mut reader, &mut sink)
        .map_err(|e| format!("cannot read {label}: {e}"))?;
    sink.inner
        .flush()
        .map_err(|e| format!("cannot write {label}: {e}"))?;
    Ok((sink.written, hex(&sink.hasher.finalize())))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_path(parent: &Path, label: &str) -> PathBuf {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(".{label}.{}.{n}.tmp", std::process::id()))
}

struct TempDir(PathBuf);
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn make_temp_dir() -> Result<TempDir, String> {
    for _ in 0..32 {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("th09-install-{}-{n}", std::process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(TempDir(dir)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(format!(
                    "cannot create temporary staging directory {}: {e}",
                    dir.display()
                ));
            }
        }
    }
    Err("cannot create a unique temporary staging directory".into())
}

enum OpenSource {
    Directory,
    Zip(zip::ZipArchive<File>),
}

fn read_candidate(
    open_source: &mut OpenSource,
    candidate: &Candidate,
    stage: Option<&Path>,
    total: &mut u64,
) -> Result<(Option<PathBuf>, FileInfo), String> {
    if candidate.size > MAX_FILE_BYTES {
        return Err(format!(
            "{} is too large ({} bytes; limit {MAX_FILE_BYTES})",
            candidate.name, candidate.size
        ));
    }
    *total = total
        .checked_add(candidate.size)
        .ok_or_else(|| "source size overflows".to_owned())?;
    if *total > MAX_TOTAL_BYTES {
        return Err(format!(
            "source contains too much data (limit {MAX_TOTAL_BYTES} bytes)"
        ));
    }
    let staged_path = stage.map(|d| d.join(&candidate.name));
    let mut staged_file = match &staged_path {
        Some(path) => {
            let file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)
                .map_err(|e| format!("cannot create staging file {}: {e}", path.display()))?;
            Some(file)
        }
        None => None,
    };
    let (written, sha256) = match (open_source, &candidate.source) {
        (OpenSource::Directory, CandidateSource::Path(path)) => {
            let file = File::open(path)
                .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
            let writer: Box<dyn Write> = match staged_file.take() {
                Some(f) => Box::new(f),
                None => Box::new(io::sink()),
            };
            digest_reader(file, writer, MAX_FILE_BYTES, &candidate.name)?
        }
        (OpenSource::Zip(archive), CandidateSource::ZipIndex(index)) => {
            let entry = archive
                .by_index(*index)
                .map_err(|e| format!("cannot read ZIP entry {}: {e}", candidate.name))?;
            let writer: Box<dyn Write> = match staged_file.take() {
                Some(f) => Box::new(f),
                None => Box::new(io::sink()),
            };
            digest_reader(entry, writer, MAX_FILE_BYTES, &candidate.name)?
        }
        _ => return Err("internal source mismatch".into()),
    };
    if written != candidate.size {
        return Err(format!(
            "{}: expected {} bytes but read {written}",
            candidate.name, candidate.size
        ));
    }
    Ok((
        staged_path,
        FileInfo {
            name: candidate.name.clone(),
            size: written,
            sha256,
        },
    ))
}

fn read_source(source: &Path, stage: Option<&Path>) -> Result<VerifyReport, String> {
    let kind = classify_source(source)?;
    let from_zip = matches!(kind, SourceKind::Zip);
    let (mut open_source, mut candidates) = match kind {
        SourceKind::Directory => (OpenSource::Directory, directory_candidates(source)?),
        SourceKind::Zip => {
            let file = File::open(source)
                .map_err(|e| format!("cannot open {}: {e}", source.display()))?;
            let mut archive = zip::ZipArchive::new(file)
                .map_err(|e| format!("invalid ZIP {}: {e}", source.display()))?;
            let candidates = zip_candidates(&mut archive)?;
            (OpenSource::Zip(archive), candidates)
        }
    };
    sort_candidates(&mut candidates);
    let names: Vec<String> = candidates.iter().map(|c| c.name.clone()).collect();
    if !has_main_content(&names) {
        return Err(format!(
            "{}: missing required game archives (need th09.dat and thbgm.dat)",
            source.display()
        ));
    }
    let mut total = 0u64;
    let mut files = Vec::with_capacity(candidates.len());
    for candidate in &candidates {
        let (_, info) = read_candidate(&mut open_source, candidate, stage, &mut total)?;
        files.push(info);
    }
    Ok(VerifyReport {
        source: source.to_path_buf(),
        from_zip,
        files,
        warnings: Vec::new(),
    })
}

fn desktop_escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
}

fn exec_quote(value: &str) -> String {
    let safe = !value.is_empty()
        && value.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '/' | '.' | '_' | '-' | ':' | '@' | '+')
        });
    if safe {
        return value.to_owned();
    }
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '"' | '\\' | '`' | '$' => {
                out.push('\\');
                out.push(c);
            }
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

pub fn desktop_entry(paths: &InstallPaths) -> String {
    let exec = exec_quote(&paths.bin_path.to_string_lossy());
    let title = crate::app::WINDOW_TITLE;
    format!(
        "[Desktop Entry]\nType=Application\nName={title}\nComment=Pure-Rust Wayland/Vulkan port of {title}\nExec={exec}\nPath={}\nIcon=th09-rs\nStartupWMClass=th09\nTerminal=false\nCategories=Game;ArcadeGame;\n",
        desktop_escape(&paths.data_dir.to_string_lossy())
    )
}

fn ensure_parent(dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create directory {}: {e}", parent.display()))?;
    }
    Ok(())
}

fn set_mode(file: &File, dest: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(fs::Permissions::from_mode(mode))
        .map_err(|e| format!("cannot set permissions on {}: {e}", dest.display()))?;
    Ok(())
}

fn atomic_write<R: Read>(dest: &Path, mut data: R, mode: u32, label: &str) -> Result<(), String> {
    ensure_parent(dest)?;
    let tmp = temp_path(dest.parent().unwrap_or_else(|| Path::new(".")), label);
    let result = (|| -> Result<(), String> {
        let mut out = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| format!("cannot create {}: {e}", tmp.display()))?;
        io::copy(&mut data, &mut out)
            .map_err(|e| format!("cannot write {}: {e}", dest.display()))?;
        out.sync_all()
            .map_err(|e| format!("cannot sync {}: {e}", dest.display()))?;
        set_mode(&out, dest, mode)?;
        drop(out);
        if let Ok(meta) = fs::metadata(dest)
            && meta.is_dir()
        {
            return Err(format!("{} is a directory", dest.display()));
        }
        fs::rename(&tmp, dest)
            .map_err(|e| format!("cannot install {}: {e}", dest.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn install_bytes(dest: &Path, data: &[u8], mode: u32, label: &str) -> Result<(), String> {
    atomic_write(dest, data, mode, label)
}

fn install_staged(dest: &Path, staged: &Path, mode: u32, label: &str) -> Result<(), String> {
    let file = File::open(staged)
        .map_err(|e| format!("cannot open staged {}: {e}", staged.display()))?;
    atomic_write(dest, file, mode, label)
}

fn install_binary(binary: &Path, dest: &Path, staged: &Path) -> Result<(), String> {
    if same_file(binary, dest) {
        return Ok(());
    }
    install_staged(dest, staged, 0o755, "binary")
}

/// Validate all inputs and build the install report and staging files without touching any
/// destination.  Returns the staging directory so the caller can commit it.
fn stage_install(
    source: &Path,
    binary: &Path,
) -> Result<(TempDir, VerifyReport, FileInfo), String> {
    let staging = make_temp_dir()?;
    let report = read_source(source, Some(&staging.0))?;

    let meta = fs::metadata(binary)
        .map_err(|e| format!("cannot access running binary {}: {e}", binary.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a regular file", binary.display()));
    }
    let binary_staged = staging.0.join("th09");
    let file = File::open(binary)
        .map_err(|e| format!("cannot open running binary {}: {e}", binary.display()))?;
    let mut out = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&binary_staged)
        .map_err(|e| format!("cannot create staged binary: {e}"))?;
    let (size, sha256) = digest_reader(file, &mut out, u64::MAX, "th09")?;
    out.sync_all()
        .map_err(|e| format!("cannot sync staged binary: {e}"))?;
    drop(out);
    Ok((
        staging,
        report,
        FileInfo {
            name: "th09".into(),
            size,
            sha256,
        },
    ))
}

/// Install the game data, the embedded icon and desktop entry, and the running binary into user
/// paths.  All input validation and staging happen before any destination is written.
pub fn install_from_source(source: &Path, paths: &InstallPaths) -> Result<InstallReport, String> {
    let binary = std::env::current_exe()
        .map_err(|e| format!("cannot locate the running binary: {e}"))?;
    install_from_source_at(source, paths, &binary)
}

/// As [`install_from_source`], with an explicit binary source.  Useful for tests that must never
/// depend on the real running executable.
pub fn install_from_source_at(
    source: &Path,
    paths: &InstallPaths,
    binary: &Path,
) -> Result<InstallReport, String> {
    let (staging, report, binary_info) = stage_install(source, binary)?;

    fs::create_dir_all(&paths.data_dir)
        .map_err(|e| format!("cannot create {}: {e}", paths.data_dir.display()))?;
    fs::create_dir_all(paths.data_dir.join("replay"))
        .map_err(|e| format!("cannot create {}: {e}", paths.data_dir.join("replay").display()))?;
    for file in &report.files {
        let dest = paths.data_dir.join(&file.name);
        if SAVE_NAMES.contains(&file.name.as_str()) && dest.exists() {
            continue;
        }
        let staged = staging.0.join(&file.name);
        install_staged(&dest, &staged, 0o644, "asset")?;
    }
    let staged_binary = staging.0.join("th09");
    install_binary(binary, &paths.bin_path, &staged_binary)?;
    install_bytes(&paths.icon_path, ICON_SVG.as_bytes(), 0o644, "icon")?;
    install_bytes(
        &paths.desktop_path,
        desktop_entry(paths).as_bytes(),
        0o644,
        "desktop",
    )?;
    Ok(InstallReport {
        source: report.source,
        from_zip: report.from_zip,
        binary: binary_info,
        files: report.files,
        warnings: report.warnings,
        paths: paths.clone(),
    })
}

/// Returns the one-line version banner printed by `th09 --version`.
#[must_use]
pub fn version_line() -> String {
    crate::version::label()
}

/// Prints the version banner for `th09 --version` / `-V` / `version`.
pub fn print_cli_version() {
    println!("{}", version_line());
}

pub fn print_cli_help() {
    println!(
        "th09-rs — Pure-Rust Wayland/Vulkan port of {}\n\
         \n\
         USAGE:\n\
           th09 [--assets <DIR>]              Launch the game\n\
           th09 install <DIR_OR_ZIP>          Verify & install assets + .desktop to ~/.local\n\
           th09 verify <DIR_OR_ZIP>           Verify assets without writing anything\n\
           th09 --version                     Show version and build commit\n\
           th09 --help                        Show this help message",
        crate::app::WINDOW_TITLE
    );
}

pub fn print_missing_assets_help() {
    let data_hint = crate::installer::install_paths_from(
        std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .as_deref(),
        std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .as_deref(),
        std::env::var_os("XDG_BIN_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .as_deref(),
    )
    .map_or_else(|_| "~/.local/share/th09-rs".to_owned(), |p| p.data_dir.display().to_string());
    eprintln!(
        "{} assets were not found.\n\
         \n\
         This repository contains NO game data. Provide your own legal Japanese copy\n\
         (a folder containing both th09.dat and thbgm.dat).\n\
         \n\
         How to install or run:\n\
         1. Install assets + desktop shortcut to ~/.local (no sudo required):\n\
              th09 install /path/to/touhou9_folder_or_archive.zip\n\
            (installs data and saves to {data_hint})\n\
         \n\
         2. Verify a folder or .zip without installing:\n\
              th09 verify /path/to/touhou9_folder_or_archive.zip\n\
         \n\
         3. Or run directly from an extracted folder without installing:\n\
              th09 --assets /path/to/touhou9_folder\n\
              TH09_ASSETS_DIR=/path/to/touhou9_folder th09",
        crate::app::WINDOW_TITLE
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;
    use std::time::{SystemTime, UNIX_EPOCH};

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(label: &str) -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let path = std::env::temp_dir().join(format!(
                "th09-installer-{label}-{}-{stamp}-{}",
                std::process::id(),
                TEST_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn options() -> SimpleFileOptions {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    }

    fn make_source(root: &Path, entries: &[(&str, &[u8])]) -> PathBuf {
        let source = root.join("source");
        fs::create_dir_all(&source).unwrap();
        for (name, bytes) in entries {
            write(&source.join(name), bytes);
        }
        source
    }

    fn make_zip(path: &Path, add: impl FnOnce(&mut ZipWriter<File>)) {
        let file = File::create(path).unwrap();
        let mut writer = ZipWriter::new(file);
        add(&mut writer);
        writer.finish().unwrap();
    }

    fn write_entry(writer: &mut ZipWriter<File>, name: &str, bytes: &[u8]) {
        writer.start_file(name, options()).unwrap();
        writer.write_all(bytes).unwrap();
    }

    fn install_paths(root: &Path) -> InstallPaths {
        install_paths_from(Some(root), None, None).unwrap()
    }

    #[test]
    fn paths_follow_home_and_absolute_xdg_overrides() {
        let home = Path::new("/home/tester");
        let defaults = install_paths_from(Some(home), None, None).unwrap();
        assert_eq!(defaults.bin_path, Path::new("/home/tester/.local/bin/th09"));
        assert_eq!(
            defaults.data_dir,
            Path::new("/home/tester/.local/share/th09-rs")
        );
        assert_eq!(
            defaults.icon_path,
            Path::new("/home/tester/.local/share/icons/hicolor/scalable/apps/th09-rs.svg")
        );
        assert_eq!(
            defaults.desktop_path,
            Path::new("/home/tester/.local/share/applications/th09-rs.desktop")
        );

        let xdg = install_paths_from(
            Some(home),
            Some(Path::new("/data/base")),
            Some(Path::new("/bin/base")),
        )
        .unwrap();
        assert_eq!(xdg.bin_path, Path::new("/bin/base/th09"));
        assert_eq!(xdg.data_dir, Path::new("/data/base/th09-rs"));
        assert_eq!(
            xdg.desktop_path,
            Path::new("/data/base/applications/th09-rs.desktop")
        );
        assert_eq!(
            xdg.icon_path,
            Path::new("/data/base/icons/hicolor/scalable/apps/th09-rs.svg")
        );

        let xdg_only = install_paths_from(
            None,
            Some(Path::new("/data/base")),
            Some(Path::new("/bin/base")),
        )
        .unwrap();
        assert_eq!(xdg_only, xdg);
    }

    #[test]
    fn relative_paths_are_rejected() {
        assert!(install_paths_from(Some(Path::new("relative")), None, None).is_err());
        assert!(
            install_paths_from(
                Some(Path::new("/home/tester")),
                Some(Path::new("relative")),
                None
            )
            .is_err()
        );
        assert!(
            install_paths_from(
                Some(Path::new("/home/tester")),
                None,
                Some(Path::new("relative"))
            )
            .is_err()
        );
        assert!(install_paths_from(None, None, None).is_err());
        assert!(
            install_paths_from(None, Some(Path::new("/data")), None).is_err(),
            "bin base cannot be derived without HOME or XDG_BIN_HOME"
        );
    }

    #[test]
    fn directory_scan_is_tolerant_of_case_and_extra_files() {
        let root = TestDir::new("directory");
        let source = root.path().join("source");
        write(&source.join("TH09.DAT"), b"main-dat");
        write(&source.join("thbgm.dat"), b"bgm-dat");
        write(&source.join("custom.exe"), b"ignored extra");
        write(&source.join("readme.txt"), b"ignored extra");

        let report = verify_source(&source).unwrap();
        assert!(!report.from_zip);
        let names: Vec<&str> = report.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["th09.dat", "thbgm.dat"]);
        assert_eq!(report.files[0].size, 8);
        assert_eq!(report.files[0].sha256, sha256(b"main-dat"));
        assert_eq!(report.files[1].sha256, sha256(b"bgm-dat"));
        assert!(report.warnings.is_empty());
    }

    #[test]
    fn missing_bgm_is_rejected() {
        let root = TestDir::new("missing-bgm");
        let source = make_source(root.path(), &[("th09.dat", b"main")]);
        let err = verify_source(&source).unwrap_err();
        assert!(err.contains("th09.dat and thbgm.dat"), "{err}");
    }

    #[test]
    fn directory_install_writes_assets_binary_icon_and_desktop() {
        let root = TestDir::new("install-dir");
        let source = make_source(
            root.path(),
            &[("th09.dat", b"main-dat"), ("thbgm.dat", b"bgm-dat")],
        );
        let binary = root.path().join("running-th09");
        write(&binary, b"binary-bytes");
        let paths = install_paths(&root.path().join("home"));
        let report = install_from_source_at(&source, &paths, &binary).unwrap();

        assert_eq!(report.binary.name, "th09");
        assert_eq!(report.binary.size, 12);
        assert_eq!(report.binary.sha256, sha256(b"binary-bytes"));
        assert_eq!(report.files.len(), 2);
        assert!(!report.warnings.iter().any(|w| w.contains("without BGM")));

        assert_eq!(fs::read(&paths.bin_path).unwrap(), b"binary-bytes");
        assert_eq!(
            fs::read(paths.data_dir.join("th09.dat")).unwrap(),
            b"main-dat"
        );
        assert_eq!(
            fs::read(paths.data_dir.join("thbgm.dat")).unwrap(),
            b"bgm-dat"
        );
        assert_eq!(fs::read_to_string(&paths.icon_path).unwrap(), ICON_SVG);
        assert_eq!(
            fs::read_to_string(&paths.desktop_path).unwrap(),
            desktop_entry(&paths)
        );
        let desktop = desktop_entry(&paths);
        assert!(desktop.contains("Type=Application\n"));
        assert!(desktop.contains(&format!(
            "Exec={}\n",
            exec_quote(paths.bin_path.to_str().unwrap())
        )));
        assert!(desktop.contains(&format!(
            "Path={}\n",
            desktop_escape(paths.data_dir.to_str().unwrap())
        )));
        assert!(desktop.contains("Icon=th09-rs\n"));
        assert!(desktop.contains(&format!(
            "Name={}\n",
            crate::app::WINDOW_TITLE
        )));
        assert!(desktop.contains(&format!(
            "Comment=Pure-Rust Wayland/Vulkan port of {}\n",
            crate::app::WINDOW_TITLE
        )));
        assert!(desktop.contains("StartupWMClass=th09\n"));
        assert!(desktop.contains("Terminal=false\n"));
        assert!(desktop.contains("Categories=Game;ArcadeGame;\n"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(&paths.bin_path), 0o755);
            assert_eq!(mode(&paths.data_dir.join("th09.dat")), 0o644);
            assert_eq!(mode(&paths.icon_path), 0o644);
            assert_eq!(mode(&paths.desktop_path), 0o644);
        }
    }

    #[test]
    fn reinstall_overwrites_existing_installed_binary() {
        let root = TestDir::new("replace-binary");
        let source = make_source(
            root.path(),
            &[("th09.dat", b"main"), ("thbgm.dat", b"bgm")],
        );
        let paths = install_paths(&root.path().join("home"));
        let first_binary = root.path().join("first-th09");
        write(&first_binary, b"older-installed-binary");
        install_from_source_at(&source, &paths, &first_binary).unwrap();
        assert_eq!(
            fs::read(&paths.bin_path).unwrap(),
            b"older-installed-binary"
        );

        let second_binary = root.path().join("second-th09");
        write(&second_binary, b"freshly-built-binary-v2");
        let report = install_from_source_at(&source, &paths, &second_binary).unwrap();
        assert_eq!(
            fs::read(&paths.bin_path).unwrap(),
            b"freshly-built-binary-v2"
        );
        assert_eq!(report.binary.sha256, sha256(b"freshly-built-binary-v2"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&paths.bin_path).unwrap().permissions().mode() & 0o777,
                0o755
            );
        }
    }

    #[test]
    fn installing_the_running_binary_does_not_overwrite_it() {
        let root = TestDir::new("same-binary");
        let source = make_source(
            root.path(),
            &[("th09.dat", b"main"), ("thbgm.dat", b"bgm")],
        );
        let binary = root.path().join("th09");
        write(&binary, b"running-binary");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let paths = InstallPaths {
            bin_path: binary.clone(),
            ..install_paths(&root.path().join("home"))
        };
        let report = install_from_source_at(&source, &paths, &binary).unwrap();
        assert_eq!(report.binary.sha256, sha256(b"running-binary"));
        assert_eq!(fs::read(&binary).unwrap(), b"running-binary");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&binary).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
        assert!(paths.desktop_path.is_file());
    }

    #[test]
    fn version_line_reports_package_and_commit() {
        let line = version_line();
        assert!(line.starts_with("th09 v"));
        assert!(line.contains(" (commit "));
        assert_eq!(line, crate::version::label());
    }

    #[test]
    fn valid_zip_is_staged_installed_and_checksummed() {
        let root = TestDir::new("zip-install");
        let archive = root.path().join("th09.zip");
        make_zip(&archive, |writer| {
            write_entry(writer, "th09.dat", b"zip-main");
            write_entry(writer, "thbgm.dat", b"zip-bgm");
        });

        let verified = verify_source(&archive).unwrap();
        assert!(verified.from_zip);
        let names: Vec<&str> = verified.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["th09.dat", "thbgm.dat"]);
        assert_eq!(verified.files[0].sha256, sha256(b"zip-main"));
        assert_eq!(verified.files[0].size, 8);
        assert!(verified.warnings.is_empty());

        let binary = root.path().join("th09-bin");
        write(&binary, b"the-binary");
        let paths = install_paths(&root.path().join("home"));
        let report = install_from_source_at(&archive, &paths, &binary).unwrap();
        assert!(report.from_zip);
        assert_eq!(report.files, verified.files);
        for (name, expected) in [
            ("th09.dat", &b"zip-main"[..]),
            ("thbgm.dat", &b"zip-bgm"[..]),
        ] {
            assert_eq!(fs::read(paths.data_dir.join(name)).unwrap(), expected);
        }
    }

    #[test]
    fn nested_directory_and_zip_install_ignores_extra_files() {
        let root = TestDir::new("nested");
        let nested_dir = root.path().join("dir");
        write(&nested_dir.join("TH09_archive/bbs1/TH09.DAT"), b"dir-main");
        write(&nested_dir.join("TH09_archive/bbs1/thbgm.dat"), b"dir-bgm");
        write(&nested_dir.join("TH09_archive/bbs1/th09.exe"), b"ignored-exe");

        let dir_report = verify_source(&nested_dir).unwrap();
        let dir_names: Vec<&str> = dir_report.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(dir_names, ["th09.dat", "thbgm.dat"]);

        let archive = root.path().join("nested.zip");
        make_zip(&archive, |writer| {
            writer.add_directory("TH09_archive/", options()).unwrap();
            writer.add_directory("TH09_archive/bbs1/", options()).unwrap();
            write_entry(writer, "TH09_archive/bbs1/TH09.DAT", b"zip-main");
            write_entry(writer, "TH09_archive/bbs1/thbgm.dat", b"zip-bgm");
            write_entry(writer, "TH09_archive/bbs1/th09.exe", b"ignored-exe");
            write_entry(writer, "TH09_archive/bbs1/custom.exe", b"ignored-custom");
        });
        let paths = install_paths(&root.path().join("home"));
        let binary = root.path().join("th09-bin");
        write(&binary, b"the-binary");
        let report = install_from_source_at(&archive, &paths, &binary).unwrap();
        let zip_names: Vec<&str> = report.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(zip_names, ["th09.dat", "thbgm.dat"]);
        assert_eq!(fs::read(paths.data_dir.join("th09.dat")).unwrap(), b"zip-main");
        assert_eq!(fs::read(paths.data_dir.join("thbgm.dat")).unwrap(), b"zip-bgm");
        assert!(!paths.data_dir.join("th09.exe").exists());
        assert!(!paths.data_dir.join("custom.exe").exists());
    }

    #[test]
    fn invalid_zip_sources_write_nothing() {
        struct Case {
            label: &'static str,
            add: fn(&mut ZipWriter<File>),
        }

        let cases = [
            Case {
                label: "only-extra-files",
                add: |w| {
                    write_entry(w, "custom.exe", b"unexpected");
                },
            },
            Case {
                label: "duplicate-candidate",
                add: |w| {
                    write_entry(w, "a/th09.dat", b"main-1");
                    write_entry(w, "b/TH09.DAT", b"main-2");
                },
            },
            Case {
                label: "absolute",
                add: |w| write_entry(w, "/th09.dat", b"main"),
            },
            Case {
                label: "parent",
                add: |w| write_entry(w, "../th09.dat", b"main"),
            },
            Case {
                label: "drive",
                add: |w| write_entry(w, "C:th09.dat", b"main"),
            },
            Case {
                label: "symlink",
                add: |w| {
                    w.add_symlink("th09.dat", "target.dat", options()).unwrap();
                },
            },
            Case {
                label: "missing-main",
                add: |w| write_entry(w, "thbgm.dat", b"bgm"),
            },
            Case {
                label: "empty",
                add: |_w| {},
            },
            Case {
                label: "non-regular-mode",
                add: |w| {
                    w.start_file(
                        "th09.dat",
                        options().external_attributes(0o010_644 << 16),
                    )
                    .unwrap();
                    w.write_all(b"main").unwrap();
                },
            },
        ];

        for case in cases {
            let root = TestDir::new(case.label);
            let archive = root.path().join("source.zip");
            make_zip(&archive, case.add);
            assert!(
                verify_source(&archive).is_err(),
                "{} should be rejected by verify",
                case.label
            );

            let paths = install_paths(&root.path().join("home"));
            fs::create_dir_all(&paths.data_dir).unwrap();
            let sentinel = paths.data_dir.join("sentinel");
            write(&sentinel, b"keep");
            let binary = root.path().join("binary");
            write(&binary, b"bin");
            assert!(
                install_from_source_at(&archive, &paths, &binary).is_err(),
                "{} should be rejected by install",
                case.label
            );
            assert_eq!(fs::read(&sentinel).unwrap(), b"keep");
            assert!(!paths.bin_path.exists(), "{} wrote bin", case.label);
            assert!(!paths.icon_path.exists(), "{} wrote icon", case.label);
            assert!(
                !paths.desktop_path.exists(),
                "{} wrote desktop",
                case.label
            );
            assert!(
                !paths.data_dir.join("th09.dat").exists(),
                "{} wrote asset",
                case.label
            );
        }
    }

    #[test]
    fn duplicate_zip_entry_names_are_rejected() {
        let root = TestDir::new("duplicate");
        let archive = root.path().join("source.zip");
        make_zip(&archive, |w| {
            write_entry(w, "th09.dat", b"first");
            // The writer refuses duplicate names, so create a second unique entry with the same
            // name length and rewrite its name bytes to produce a real duplicate archive.
            write_entry(w, "th09.daX", b"second");
        });
        let mut bytes = fs::read(&archive).unwrap();
        let needle = b"th09.daX";
        let replacement = b"th09.dat";
        for offset in 0..=bytes.len() - needle.len() {
            if &bytes[offset..offset + needle.len()] == needle {
                bytes[offset..offset + replacement.len()].copy_from_slice(replacement);
            }
        }
        fs::write(&archive, bytes).unwrap();

        let error = verify_source(&archive).unwrap_err();
        assert!(error.contains("duplicate"), "unexpected error: {error}");

        let paths = install_paths(&root.path().join("home"));
        let binary = root.path().join("binary");
        write(&binary, b"bin");
        assert!(install_from_source_at(&archive, &paths, &binary).is_err());
        assert!(!paths.data_dir.exists());
        assert!(!paths.bin_path.exists());
        assert!(!paths.icon_path.exists());
        assert!(!paths.desktop_path.exists());
    }

    #[test]
    fn unsupported_source_kind_is_rejected() {
        let root = TestDir::new("unsupported");
        let file = root.path().join("th09.tar");
        write(&file, b"not a zip");
        assert!(verify_source(&file).is_err());
        assert!(verify_source(&root.path().join("missing")).is_err());
    }

    #[test]
    fn desktop_quoting_escapes_special_characters() {
        let paths = InstallPaths {
            data_dir: PathBuf::from("/data/th09 $dir \"quoted\""),
            bin_path: PathBuf::from("/bin/th09 $quoted `tick` \"x\" \\"),
            desktop_path: PathBuf::from("/data/applications/th09-rs.desktop"),
            icon_path: PathBuf::from("/data/icons/th09-rs.svg"),
        };
        let desktop = desktop_entry(&paths);
        assert!(desktop.contains("Exec=\"/bin/th09 \\$quoted \\`tick\\` \\\"x\\\" \\\\\"\n"));
        assert!(desktop.contains("Path=/data/th09 $dir \"quoted\"\n"));
    }

    #[test]
    fn exec_quote_keeps_safe_arguments_bare() {
        assert_eq!(exec_quote("/usr/bin/th09"), "/usr/bin/th09");
        assert_eq!(
            exec_quote("/opt/My Game/th09"),
            "\"/opt/My Game/th09\""
        );
        assert_eq!(exec_quote("/opt/100%/th09"), "\"/opt/100%%/th09\"");
    }

    #[test]
    fn verify_never_touches_the_install_destination() {
        let root = TestDir::new("verify-readonly");
        let source = make_source(
            root.path(),
            &[("th09.dat", b"main"), ("thbgm.dat", b"bgm")],
        );
        let paths = install_paths(&root.path().join("home"));
        let report = verify_source(&source).unwrap();
        assert_eq!(report.files[0].name, "th09.dat");
        assert!(!paths.data_dir.exists());
        assert!(!paths.bin_path.exists());
        assert!(!paths.icon_path.exists());
        assert!(!paths.desktop_path.exists());
    }

}
