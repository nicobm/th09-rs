//! th09-rs: pure-Rust Wayland/Vulkan translation of 東方花映塚　～ Phantasmagoria of Flower View.
//!
//! Targets the original Japanese v1.50a release. All modules forbid `unsafe`.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::panic))]

#[cfg(all(
    feature = "platform",
    not(any(feature = "vulkan", feature = "gl"))
))]
compile_error!("the `platform` feature requires either `vulkan` or `gl`");

#[cfg(all(feature = "vulkan", feature = "gl"))]
compile_error!(
    "the `vulkan` and `gl` features are mutually exclusive; use \
     `--no-default-features --features gl` for the pure OpenGL/EGL build"
);

pub mod app;
pub mod audio;
pub mod core;
pub mod crashlog;
pub mod datetime;
pub mod formats;
pub mod icon;
pub mod installer;
pub mod joystick;
pub mod logging;
pub mod out;
pub mod pacer;
pub mod platform;
pub mod render;
pub mod settings;
pub mod sources;
pub mod startup;
pub mod version;
pub mod xdg;
pub mod zun_memory;
