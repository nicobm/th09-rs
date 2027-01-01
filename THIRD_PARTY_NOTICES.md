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

MIT License

Copyright (c) 2026 N0zoM1z0

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

## Cirno-Labs/th09 — independent matching decompilation

- Repository: <https://github.com/Cirno-Labs/th09>
- License: GNU General Public License v3.0 (GPL-3.0-only; see `LICENSE`)
- Used for: structural and API reference (module layout, subsystem order,
  class/function organization) plus independent cross-checking of input
  polling/tables, score records, replay layout, format details and behavior.
  Any Cirno-Labs-derived code or adapted structure remains under GPL-3.0-only.

The pragmatic reference policy for this port is to use N0zoM1z0/th09 as the
primary semantic oracle and Cirno-Labs/th09 as the structural/API and
independent behavior oracle; both references are consulted where they differ,
and the combined port is distributed under GPL-3.0-only.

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
licenses. The crate links no C/C++ libraries; runtime Wayland, XKB and
graphics system libraries are loaded dynamically by Rust binding crates (see
`docs/NATIVE_AUDIT.md`). Build-time git identity uses the pure-Rust `gix`
build-dependency; no crates are vendored.
