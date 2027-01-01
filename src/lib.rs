//! th09-rs: pure-Rust Wayland/Vulkan translation of 東方花映塚　～ Phantasmagoria of Flower View.
//!
//! Targets the original Japanese v1.50a release. All modules forbid `unsafe`.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::panic))]

#[cfg(all(feature = "platform", not(feature = "vulkan")))]
compile_error!("the `platform` feature requires the `vulkan` feature");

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
