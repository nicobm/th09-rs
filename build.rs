//! Embeds the git build identity used by `th09 --version` (read with the
//! pure-Rust `gix` crate, no `git` subprocess) and warns when the
//! Vulkan-only default build is missing the Vulkan loader or an ICD.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn git_identity() -> Option<(String, bool, PathBuf)> {
    let root = env::var_os("CARGO_MANIFEST_DIR")?;
    let repo = gix::open(root).ok()?;
    let head = repo.head_id().ok()?;
    let full = head.detach().to_string();
    let short: String = full.chars().take(7).collect();
    if short.is_empty() {
        return None;
    }
    let dirty = repo.is_dirty().unwrap_or(false);
    Some((short, dirty, repo.git_dir().to_path_buf()))
}

fn emit_git_rerun_paths(git_dir: &Path) {
    println!(
        "cargo:rerun-if-changed={}",
        git_dir.join("HEAD").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        git_dir.join("index").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        git_dir.join("packed-refs").display()
    );
    if let Ok(head) = fs::read_to_string(git_dir.join("HEAD"))
        && let Some(reference) = head.trim().strip_prefix("ref:")
    {
        println!(
            "cargo:rerun-if-changed={}",
            git_dir.join(reference.trim()).display()
        );
    }
}

fn loader_in_dir(dir: &Path) -> bool {
    ["libvulkan.so.1", "libvulkan.so"]
        .iter()
        .any(|name| dir.join(name).exists())
}

fn has_vulkan_loader() -> bool {
    let mut dirs = vec![
        PathBuf::from("/usr/lib"),
        PathBuf::from("/usr/lib64"),
        PathBuf::from("/lib"),
        PathBuf::from("/lib64"),
        PathBuf::from("/usr/local/lib"),
        PathBuf::from("/usr/local/lib64"),
    ];
    if let Ok(arch) = env::var("CARGO_CFG_TARGET_ARCH")
        && !arch.is_empty()
    {
        dirs.push(PathBuf::from(format!("/usr/lib/{arch}-linux-gnu")));
        dirs.push(PathBuf::from(format!("/usr/lib64/{arch}-linux-gnu")));
    }
    if let Some(path) = env::var_os("LD_LIBRARY_PATH") {
        dirs.extend(env::split_paths(&path));
    }
    dirs.iter().any(|dir| loader_in_dir(dir))
}

fn icd_value_has_json(value: Option<std::ffi::OsString>) -> bool {
    value.is_some_and(|value| env::split_paths(&value).any(|path| path.is_file()))
}

fn dir_has_icd(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
            && path.is_file()
    })
}

fn has_vulkan_icd() -> bool {
    if icd_value_has_json(env::var_os("VK_ICD_FILENAMES"))
        || icd_value_has_json(env::var_os("VK_DRIVER_FILES"))
    {
        return true;
    }
    let mut dirs = vec![
        PathBuf::from("/usr/share/vulkan/icd.d"),
        PathBuf::from("/usr/local/share/vulkan/icd.d"),
        PathBuf::from("/etc/vulkan/icd.d"),
    ];
    if let Some(path) = env::var_os("XDG_DATA_DIRS") {
        dirs.extend(env::split_paths(&path).map(|dir| dir.join("vulkan/icd.d")));
    }
    dirs.iter().any(|dir| dir_has_icd(dir))
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=src");
    for var in [
        "LD_LIBRARY_PATH",
        "VK_ICD_FILENAMES",
        "VK_DRIVER_FILES",
        "XDG_DATA_DIRS",
    ] {
        println!("cargo:rerun-if-env-changed={var}");
    }

    let mut commit = "unknown".to_owned();
    if let Some((short, dirty, git_dir)) = git_identity() {
        emit_git_rerun_paths(&git_dir);
        commit = short;
        if dirty {
            commit.push_str("-dirty");
        }
    }
    println!("cargo:rustc-env=TH09_GIT_COMMIT={commit}");

    let vulkan_only =
        env::var_os("CARGO_FEATURE_VULKAN").is_some() && env::var_os("CARGO_FEATURE_GL").is_none();
    if vulkan_only {
        let loader = has_vulkan_loader();
        let icd = has_vulkan_icd();
        if !loader || !icd {
            let mut missing = Vec::new();
            if !loader {
                missing.push("Vulkan loader (libvulkan.so.1)");
            }
            if !icd {
                missing.push("Vulkan ICD JSON (e.g. /usr/share/vulkan/icd.d/*.json)");
            }
            println!(
                "cargo:warning=the default build is Vulkan-only, but this host is missing: {}",
                missing.join(" and ")
            );
            println!(
                "cargo:warning=Cargo resolves features before build.rs runs, so this cannot switch backends automatically"
            );
            println!(
                "cargo:warning=for the pure OpenGL/EGL build run: cargo build --release --no-default-features --features gl"
            );
        }
    }
}
