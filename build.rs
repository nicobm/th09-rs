//! Embeds the git build identity used by `th09 --version` and warns when the
//! Vulkan-only default build is missing the Vulkan loader or an ICD.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let output = std::process::Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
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
    if dirs.iter().any(|dir| loader_in_dir(dir)) {
        return true;
    }
    Command::new("ldconfig")
        .arg("-p")
        .output()
        .is_ok_and(|output| {
            output.status.success()
                && String::from_utf8_lossy(&output.stdout).lines().any(|line| {
                    line.split_whitespace().next().is_some_and(|name| {
                        name == "libvulkan.so.1" || name == "libvulkan.so"
                    })
                })
        })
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
    if let Some(git_dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        println!("cargo:rerun-if-changed={git_dir}/HEAD");
        println!("cargo:rerun-if-changed={git_dir}/index");
        println!("cargo:rerun-if-changed={git_dir}/packed-refs");
        if let Some(head) = git(&["symbolic-ref", "-q", "HEAD"]) {
            println!("cargo:rerun-if-changed={git_dir}/{head}");
        }
    }
    let mut commit =
        git(&["rev-parse", "--short=7", "HEAD"]).unwrap_or_else(|| "unknown".to_owned());
    if commit != "unknown"
        && git(&["status", "--porcelain", "--untracked-files=no"])
            .is_some_and(|status| !status.is_empty())
    {
        commit.push_str("-dirty");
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
