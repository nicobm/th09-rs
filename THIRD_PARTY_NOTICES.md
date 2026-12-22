# Third-party notices

`th09-rs` is licensed under GPL-3.0-only (see `LICENSE`). It is a clean-room
translation of the original Japanese Touhou 9 v1.50a game logic and formats,
based on the following public reconstructions and sibling ports. No game data,
executables, or copyrighted assets are included.

## N0zoM1z0/th09 — primary translation source

- Repository: <https://github.com/N0zoM1z0/th09>
- License: MIT License, Copyright (c) 2026 N0zoM1z0
- Used for: the exact v1.50a semantic reconstruction of formats, input/replay
  state, RNG, timers, ANM VM, background `.std` script, audio tables, config,
  replay and score.dat layouts, and the C++ source of truth referenced by the
  Rust translation.

Some files in N0zoM1z0/th09 carry `SPDX-License-Identifier: GPL-3.0-only`
notices for portions adapted from Cirno-Labs/th09; those portions are used
here under GPL-3.0-only, compatible with this repository.

## Cirno-Labs/th09 — secondary cross-check

- Repository: <https://github.com/Cirno-Labs/th09>
- License: GNU General Public License v3.0 (GPL-3.0-only)
- Used for: cross-checking input polling/tables, score records, replay layout
  and format details against an independent clean-room matching decompilation.
  No Cirno-Labs source file is copied verbatim; behavioral facts and constants
  were verified against the original binary analysis shared by both projects.

## nicobm sibling ports (th06-rs, th07-rs, th08-rs)

- Repositories: <https://github.com/nicobm/th06-rs>, `th07-rs`, `th08-rs`
- th06-rs / th07-rs: MIT License; th08-rs: GPL-3.0-or-later
- Used for: the Linux-native architecture and reusable scaffolding pattern
  (rootless XDG installer, headless CLI, Wayland-only winit setup, wgpu renderer
  with device-loss reupload, text rasterizer, pure-Rust oxisound-pulse producer,
  `out::drawlist` command recorder, crash logging, pacer, keymap/padmap/joystick
  structure). Adapted files remain under compatible licenses; the combined
  work is distributed under GPL-3.0-only.

## Crates

All Rust dependencies are listed in `Cargo.toml` / `Cargo.lock` and are
distributed under their respective MIT / Apache-2.0 / BSD / Unicode / Zlib
licenses. The crate links no C/C++ libraries.

`vendor/winit` is a vendored copy of `winit` 0.30.13 (Apache-2.0, license
included) with a local Wayland patch in
`src/platform_impl/linux/wayland/window/state.rs` so `request_inner_size`
works for non-resizable floating windows that COSMIC reports with tiled states
(rust-windowing/winit#4847, pop-os/cosmic-comp#3029).
