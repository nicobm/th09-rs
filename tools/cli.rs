//! End-to-end checks for the headless CLI and the direct-start contract.
#![allow(clippy::unwrap_used, clippy::panic)]
//!
//! The child process chooses its environment with `Command::env` and
//! `Command::current_dir`, so these tests never mutate this process's
//! environment or working directory and never touch the real home directory.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct Sandbox {
    root: PathBuf,
    home: PathBuf,
    config: PathBuf,
    data: PathBuf,
    bin: PathBuf,
    runtime: PathBuf,
    cwd: PathBuf,
    fontconfig: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock before epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "th09-cli-test-{}-{id}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create test root");
        let sandbox = Self {
            home: root.join("home"),
            config: root.join("config"),
            data: root.join("data"),
            bin: root.join("bin"),
            runtime: root.join("runtime"),
            cwd: root.join("cwd"),
            fontconfig: root.join("fontconfig-off.conf"),
            root,
        };
        for dir in [&sandbox.home, &sandbox.cwd] {
            fs::create_dir_all(dir).expect("create sandbox directory");
        }
        sandbox
    }

    /// The process environment used for every game/install launch. In particular it has no
    /// `WAYLAND_DISPLAY`, no `DISPLAY`, no `TH09_ASSETS_DIR`, and no real home directory.
    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_th09"));
        command
            .env_clear()
            .env("HOME", &self.home)
            .env("XDG_CONFIG_HOME", &self.config)
            .env("XDG_DATA_HOME", &self.data)
            .env("XDG_BIN_HOME", &self.bin)
            .env("XDG_RUNTIME_DIR", &self.runtime)
            .env("FONTCONFIG_FILE", &self.fontconfig)
            .env("PATH", "/usr/bin:/bin")
            .current_dir(&self.cwd);
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command()
            .args(args)
            .output()
            .expect("run th09 test binary")
    }

    fn installed_data(&self) -> PathBuf {
        self.data.join("th09-rs")
    }

    fn installed_binary(&self) -> PathBuf {
        self.bin.join("th09")
    }

    fn installed_icon(&self) -> PathBuf {
        self.data
            .join("icons/hicolor/scalable/apps/th09-rs.svg")
    }

    fn installed_desktop(&self) -> PathBuf {
        self.data.join("applications/th09-rs.desktop")
    }

    fn assert_no_install_writes(&self) {
        for path in [
            self.installed_data(),
            self.installed_binary(),
            self.installed_icon(),
            self.installed_desktop(),
            self.home.join(".local"),
        ] {
            assert!(
                !path.exists(),
                "headless command unexpectedly wrote {}",
                path.display()
            );
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn write_fake_assets(dir: &Path) {
    fs::create_dir_all(dir).expect("create fake asset directory");
    fs::write(dir.join("th09.dat"), b"fake main content").expect("write fake th09.dat");
    fs::write(dir.join("thbgm.dat"), b"fake bgm").expect("write fake thbgm.dat");
}

fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let file = fs::File::create(path).expect("create test zip");
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, data) in entries {
        zip.start_file(*name, options).expect("start zip entry");
        zip.write_all(data).expect("write zip entry");
    }
    zip.finish().expect("finish test zip");
}

#[test]
fn help_runs_without_home_or_display() {
    let sandbox = Sandbox::new();
    for args in [&["--help"][..], &["-h"][..], &["help"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_th09"))
            .env_clear()
            .current_dir(&sandbox.cwd)
            .args(args)
            .output()
            .expect("run help");
        assert!(
            output.status.success(),
            "help {args:?} failed: {}",
            stderr(&output)
        );
        let text = stdout(&output);
        assert!(text.contains("USAGE:"), "usage missing from help: {text}");
        assert!(
            text.contains("th09 install <DIR_OR_ZIP>"),
            "install usage missing from help: {text}"
        );
        assert!(
            text.contains("--version"),
            "version usage missing from help: {text}"
        );
        assert!(
            !text.contains("--stage") && !text.contains("Settings ("),
            "port-only settings leaked into help: {text}"
        );
        assert!(
            text.contains(th09::app::WINDOW_TITLE),
            "canonical title missing from help: {text}"
        );
    }
    sandbox.assert_no_install_writes();
}

#[test]
fn version_reports_package_and_commit_without_assets() {
    let sandbox = Sandbox::new();
    for args in [&["--version"][..], &["-V"][..], &["version"][..]] {
        let output = Command::new(env!("CARGO_BIN_EXE_th09"))
            .env_clear()
            .current_dir(&sandbox.cwd)
            .args(args)
            .output()
            .expect("run version");
        assert!(
            output.status.success(),
            "version {args:?} failed: {}",
            stderr(&output)
        );
        let text = stdout(&output);
        assert_eq!(text.trim_end(), th09::version::label());
        assert!(text.contains(th09::version::VERSION));
        assert!(text.contains(th09::version::GIT_COMMIT));
    }
    sandbox.assert_no_install_writes();
}

#[test]
fn missing_assets_print_help_and_exit_two() {
    let sandbox = Sandbox::new();
    let output = sandbox.run(&[]);
    assert_eq!(output.status.code(), Some(2), "stderr: {}", stderr(&output));
    let err = stderr(&output);
    assert!(
        err.contains("no game assets found"),
        "expected resolver error, got: {err}"
    );
    assert!(
        err.contains("This repository contains NO game data"),
        "missing-assets help not printed: {err}"
    );
    assert!(
        err.contains(th09::app::WINDOW_TITLE),
        "canonical title missing from missing-assets help: {err}"
    );
    assert!(
        !err.contains("chooser"),
        "no-argument startup must not offer a chooser: {err}"
    );
    sandbox.assert_no_install_writes();
}

#[test]
fn headless_subcommand_usage_errors_exit_two() {
    let sandbox = Sandbox::new();
    let verify = sandbox.run(&["verify"]);
    assert_eq!(verify.status.code(), Some(2));
    assert!(stderr(&verify).contains("Usage: th09 verify <DIR_OR_ZIP>"));

    let install = sandbox.run(&["install"]);
    assert_eq!(install.status.code(), Some(2));
    assert!(stderr(&install).contains("This repository contains NO game data"));

    let assets = sandbox.run(&["--assets"]);
    assert_eq!(assets.status.code(), Some(2));
    assert!(stderr(&assets).contains("Usage: th09 --assets <DIR>"));

    let empty_assets = sandbox.run(&["--assets="]);
    assert_eq!(empty_assets.status.code(), Some(2));
    assert!(stderr(&empty_assets).contains("Usage: th09 --assets <DIR>"));
    sandbox.assert_no_install_writes();
}

#[test]
fn unknown_arguments_print_usage_and_exit_two() {
    let sandbox = Sandbox::new();
    for args in [
        &["--bogus"][..],
        &["not-a-folder"][..],
        &["--stage=1"][..],
        &["--unlock=1"][..],
    ] {
        let output = sandbox.run(args);
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(
            stderr(&output).contains(&format!("Unknown argument: {}", args[0])),
            "unexpected error: {}",
            stderr(&output)
        );
        assert!(stdout(&output).contains("USAGE:"));
    }
    sandbox.assert_no_install_writes();
}

#[test]
fn verify_reports_checksums_and_never_writes_to_the_install_destination() {
    let sandbox = Sandbox::new();
    let source = sandbox.root.join("source");
    write_fake_assets(&source);
    let output = sandbox.run(&["verify", source.to_str().expect("UTF-8 path")]);
    assert!(
        output.status.success(),
        "verify failed: {}",
        stderr(&output)
    );
    let text = stdout(&output);
    assert!(text.contains("Source:"), "missing source line: {text}");
    assert!(text.contains("[OK] th09.dat"), "missing th09.dat line: {text}");
    assert!(text.contains("[OK] thbgm.dat"), "missing bgm line: {text}");
    assert!(
        text.contains("[INFO] No official hash baseline is enforced"),
        "missing hash disclaimer: {text}"
    );
    assert!(
        stderr(&output).is_empty(),
        "unexpected stderr: {}",
        stderr(&output)
    );
    sandbox.assert_no_install_writes();
}

#[test]
fn install_uses_xdg_overrides_and_writes_absolute_direct_launcher() {
    let sandbox = Sandbox::new();
    let source = sandbox.root.join("source");
    write_fake_assets(&source);
    let output = sandbox.run(&["install", source.to_str().expect("UTF-8 path")]);
    assert!(
        output.status.success(),
        "install failed: {}",
        stderr(&output)
    );
    let text = stdout(&output);
    assert!(text.contains("Binary: "), "missing binary path: {text}");
    assert!(text.contains("Assets: "), "missing assets path: {text}");
    assert!(text.contains("Icon: "), "missing icon path: {text}");
    assert!(text.contains("Desktop: "), "missing desktop path: {text}");
    assert!(text.contains("Checksums:"), "missing checksums: {text}");

    assert!(sandbox.installed_binary().is_file());
    assert!(sandbox.installed_data().join("th09.dat").is_file());
    assert!(sandbox.installed_data().join("thbgm.dat").is_file());
    assert!(sandbox.installed_icon().is_file());
    let desktop = fs::read_to_string(sandbox.installed_desktop()).expect("read desktop entry");
    assert!(desktop.contains(&format!(
        "Exec={}\n",
        sandbox.installed_binary().display()
    )));
    assert!(desktop.contains(&format!(
        "Path={}",
        sandbox.installed_data().display()
    )));
    assert!(desktop.contains("Icon=th09-rs"));
    assert!(desktop.contains("StartupWMClass=th09"));
    assert!(!sandbox.home.join(".local").exists());
}

#[test]
fn install_defaults_to_home_local_paths_when_xdg_is_unset() {
    let sandbox = Sandbox::new();
    let source = sandbox.root.join("source");
    write_fake_assets(&source);
    let output = sandbox
        .command()
        .env_remove("XDG_DATA_HOME")
        .env_remove("XDG_BIN_HOME")
        .args(["install", source.to_str().expect("UTF-8 path")])
        .output()
        .expect("run install");
    assert!(
        output.status.success(),
        "install failed: {}",
        stderr(&output)
    );
    assert!(sandbox.home.join(".local/bin/th09").is_file());
    assert!(
        sandbox
            .home
            .join(".local/share/th09-rs/th09.dat")
            .is_file()
    );
    assert!(
        sandbox
            .home
            .join(".local/share/icons/hicolor/scalable/apps/th09-rs.svg")
            .is_file()
    );
    assert!(
        sandbox
            .home
            .join(".local/share/applications/th09-rs.desktop")
            .is_file()
    );
    assert!(!sandbox.data.exists());
    assert!(!sandbox.bin.exists());
}

#[test]
fn reinstall_overwrites_stale_installed_binary() {
    let sandbox = Sandbox::new();
    let source = sandbox.root.join("source");
    write_fake_assets(&source);
    fs::create_dir_all(sandbox.installed_binary().parent().expect("bin parent"))
        .expect("create bin dir");
    fs::write(
        sandbox.installed_binary(),
        b"stale-binary-from-an-older-commit",
    )
    .expect("seed stale installed binary");
    let output = sandbox.run(&["install", source.to_str().expect("UTF-8 path")]);
    assert!(
        output.status.success(),
        "install failed: {}",
        stderr(&output)
    );
    let installed = fs::read(sandbox.installed_binary()).expect("read installed binary");
    let running =
        fs::read(env!("CARGO_BIN_EXE_th09")).expect("read freshly built binary");
    assert_eq!(installed, running);
    assert_ne!(installed.as_slice(), b"stale-binary-from-an-older-commit");
}

#[test]
fn invalid_zip_is_rejected_by_verify_and_install_without_writes() {
    let sandbox = Sandbox::new();
    let zip = sandbox.root.join("traversal.zip");
    write_zip(
        &zip,
        &[
            ("../th09.dat", b"escape root"),
            ("custom.exe", b"unexpected entry"),
        ],
    );
    let path = zip.to_str().expect("UTF-8 path");
    for args in [&["verify", path][..], &["install", path][..]] {
        let output = sandbox.run(args);
        assert_eq!(output.status.code(), Some(1), "args: {args:?}");
        assert!(
            stderr(&output).starts_with("Error:"),
            "unexpected error: {}",
            stderr(&output)
        );
    }
    sandbox.assert_no_install_writes();
}

#[test]
fn nested_zip_with_extra_files_installs_only_game_assets() {
    let sandbox = Sandbox::new();
    let zip = sandbox.root.join("nested.zip");
    write_zip(
        &zip,
        &[
            ("TH09_archive/bbs1/TH09.DAT", b"fake main content"),
            ("TH09_archive/bbs1/thbgm.dat", b"fake bgm"),
            ("TH09_archive/bbs1/th09.exe", b"ignored exe"),
            ("TH09_archive/bbs1/custom.exe", b"ignored custom"),
        ],
    );
    let output = sandbox.run(&["install", zip.to_str().expect("UTF-8 path")]);
    assert!(
        output.status.success(),
        "install failed: {}",
        stderr(&output)
    );
    assert!(sandbox.installed_data().join("th09.dat").is_file());
    assert!(sandbox.installed_data().join("thbgm.dat").is_file());
    assert!(!sandbox.installed_data().join("th09.exe").exists());
    assert!(!sandbox.installed_data().join("custom.exe").exists());
    assert!(sandbox.installed_binary().is_file());
    assert!(sandbox.installed_icon().is_file());
    assert!(sandbox.installed_desktop().is_file());
}

#[test]
fn install_copies_existing_saves_only_when_missing() {
    let sandbox = Sandbox::new();
    let source = sandbox.root.join("source");
    write_fake_assets(&source);
    fs::write(source.join("th09.cfg"), b"cfg-one").expect("write cfg");
    fs::write(source.join("score.dat"), b"score-one").expect("write score");
    let first = sandbox.run(&["install", source.to_str().expect("UTF-8 path")]);
    assert!(first.status.success(), "install failed: {}", stderr(&first));
    assert_eq!(
        fs::read(sandbox.installed_data().join("th09.cfg")).unwrap(),
        b"cfg-one"
    );
    assert_eq!(
        fs::read(sandbox.installed_data().join("score.dat")).unwrap(),
        b"score-one"
    );
    assert!(sandbox.installed_data().join("replay").is_dir());

    fs::write(source.join("th09.cfg"), b"cfg-two").expect("update cfg");
    fs::write(source.join("score.dat"), b"score-two").expect("update score");
    let second = sandbox.run(&["install", source.to_str().expect("UTF-8 path")]);
    assert!(second.status.success(), "reinstall failed: {}", stderr(&second));
    assert_eq!(
        fs::read(sandbox.installed_data().join("th09.cfg")).unwrap(),
        b"cfg-one"
    );
    assert_eq!(
        fs::read(sandbox.installed_data().join("score.dat")).unwrap(),
        b"score-one"
    );
}

#[test]
fn asset_zip_is_rejected_with_install_hint() {
    let sandbox = Sandbox::new();
    let zip = sandbox.root.join("th09.zip");
    write_zip(&zip, &[("th09.dat", b"fake main content")]);
    let zip_text = zip.to_str().expect("UTF-8 path");
    let output = sandbox.run(&["--assets", zip_text]);
    assert_eq!(output.status.code(), Some(2));
    let err = stderr(&output);
    assert!(err.contains("is a .zip archive"), "unexpected error: {err}");
    assert!(err.contains("th09 install"), "missing install hint: {err}");
    sandbox.assert_no_install_writes();
}

#[test]
fn no_argument_startup_uses_installed_xdg_assets_without_missing_help() {
    let sandbox = Sandbox::new();
    let source = sandbox.root.join("source");
    write_fake_assets(&source);
    let install = sandbox.run(&["install", source.to_str().expect("UTF-8 path")]);
    assert!(
        install.status.success(),
        "install failed: {}",
        stderr(&install)
    );
    let launch = sandbox.run(&[]);
    assert!(!launch.status.success());
    let err = stderr(&launch);
    assert!(
        !err.contains("no game assets found") && !err.contains("This repository contains NO game data"),
        "installed assets should resolve directly:\n{err}"
    );
}
