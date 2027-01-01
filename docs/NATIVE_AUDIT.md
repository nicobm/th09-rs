# Native dependency and external-process audit

Audit date: 2027-01-01. This document distinguishes three things that are
often conflated:

1. **Repository code**: all source, tests, tools, generators and automation in
   this repository are Rust (Edition 2024, `#![forbid(unsafe_code)]`, clippy
   `unwrap_used`/`panic` denied). No C/C++, Python, JavaScript, shell or other
   language files are present.
2. **Cargo build-time code**: all crates used to build the crate are pure-Rust
   crates. No active build script compiles C/C++ or links a C library.
3. **Runtime system libraries**: the game still dynamically loads system
   graphics, Wayland and XKB libraries through Rust FFI crates. This is **not**
   a zero-C-library runtime; the high-effort plan to get there is at the end.

No vendored crates, local `[patch]` entries or copied third-party crate sources
are used.

## Before/after summary

| Component (non-repo-Rust) | Origin | Before | After | Effort |
| :--- | :--- | :--- | :--- | :--- |
| `git` subprocess (`rev-parse`, `symbolic-ref`, `status`) | `build.rs` | Executed at build time through `std::process::Command` | Replaced by pure-Rust `gix` build-dependency; no subprocess | Low |
| `ldconfig -p` subprocess | `build.rs` | Fallback Vulkan loader detection | Removed; `std::fs` probes standard/multiarch/`LD_LIBRARY_PATH` directories | Low |
| `fc-list` / `fc-match` subprocesses | `src/render/text.rs` | Enumerated Japanese and fallback fonts | Replaced by pure-Rust recursive scan of XDG/standard font directories plus `ab_glyph` glyph probing | Medium |
| `fc-list`, `fc-match`, `gsettings`, `dbus-send` subprocesses | `sctk-adwaita` crate via `winit` feature `wayland-csd-adwaita` | Executed for window decorations/title font | Removed `wayland-csd-adwaita` feature; winit uses `sctk`'s pure-Rust fallback frame | Low |
| `FONTCONFIG_FILE` self re-exec and temporary `fonts.conf` | `src/bin/th09.rs`, `src/platform/csd_font.rs` | Parent process spawned itself with a fontconfig override | Removed module and re-exec; no fontconfig lookup | Low |
| `cc` crate in build dependency graph | `wayland-backend` build-dependency | Present; build.rs only calls `cc` under inactive feature `log` | Still present in `Cargo.lock`/build graph, still not invoked (`log` feature off; no `log_shim` artifacts). Removing the crate from the graph requires replacing winit/wayland-backend | High |
| `pkg-config` crate in build dependency graph | `wayland-sys` build-dependency | Present; build.rs returns before probing when feature `dlopen` is enabled | Still present in `Cargo.lock`/build graph, not invoked (`dlopen` active; no link to `libwayland-client`). Removing requires replacing winit/wayland-stack | High |
| `libwayland-client.so.0` (runtime `dlopen`) | `wayland-sys` ← `wayland-backend` ← `winit` | Dynamically loaded by Rust `dlib` | Remains; runtime system graphics/windowing library | High |
| `libxkbcommon.so.0` (runtime `dlopen`) | `xkbcommon-dl` ← `winit` | Dynamically loaded by Rust `dlib` | Remains; keyboard layout translation library | High |
| `libvulkan.so.1` (runtime `dlopen`) | `ash`/`wgpu-hal` via `libloading` (default `vulkan` build) | Dynamically loaded at renderer init | Remains; GPU driver/loader | High |
| `libEGL.so.1` / `libGLESv2.so.2` (runtime `dlopen`) | `khronos-egl`/`wgpu-hal` via `libloading` (optional `gl` build) | Dynamically loaded at renderer init | Remains; optional GPU backend | High |
| PulseAudio/PipeWire audio | `oxisound-pulse` → pure-Rust `pulseaudio` crate | Native Unix-socket protocol, no `libpulse`/`libasound` | Unchanged; already pure Rust (no C audio library) | None |
| `libc`, `libm`, `libgcc_s`, `ld-linux` | Rust/Linux runtime | Linked by the standard Rust toolchain | Unchanged; standard runtime, not practically removable | None |

## Build-time findings

- `Cargo.toml` has no `cc`, `cmake`, `bindgen` or `pkg-config` dependency of
  its own. The only build-dependency is pure-Rust `gix 0.90.0` with
  `default-features = false, features = ["status", "sha1"]` for `build.rs`.
- `cc` and `pkg-config` still appear through `cargo tree -e features -i cc` /
  `-i pkg-config` because they are unconditional manifest build-dependencies of
  `wayland-backend 0.3.17` and `wayland-sys 0.31.11`. They are **not executed**
  in this build:
  - `wayland-backend/build.rs` only runs `cc::Build` when feature `log` is
    enabled; the active features are `client_system`, `default`, `dlopen`, and
    `log` is absent. No `log_shim` source was compiled.
  - `wayland-sys/build.rs` returns immediately when feature `dlopen` is enabled
    (before `pkg_config::Config::probe`); `dlopen` is active via winit's
    `wayland-dlopen`, so no `pkg-config` process runs and no Wayland library is
    linked.
- No `bindgen` or `cmake` crate is in `Cargo.lock`.
- `build.rs` uses only `std::fs`, `std::env`, `std::path`, and `gix`; it no
  longer imports `std::process::Command`.

## Runtime findings

`ldd target/release/th09` and `readelf -d` show only the standard Rust/Linux
runtime:

```text
libgcc_s.so.1
libm.so.6
libc.so.6
ld-linux-x86-64.so.2
```

All other system libraries are loaded at runtime with `dlopen` by Rust crates:

| Runtime library | Loader path | Why it remains / replaceability |
| :--- | :--- | :--- |
| `libwayland-client.so.0` | `winit` → `wayland-client` → `wayland-backend/client_system` + `dlopen` → `wayland-sys` → `dlib` | Wayland windowing/display transport. Replaceable only by moving off winit to a Wayland client using the pure-Rust `rs` backend (or custom protocol code). High effort. |
| `libxkbcommon.so.0` | `winit` → `xkbcommon-dl` → `dlib` | Maps scancodes to keysyms/keycodes. Replaceable with direct evdev keycode handling; high effort (input/keymap rewrite). |
| `libvulkan.so.1` (or unversioned `libvulkan.so`) | `wgpu-hal` → `ash` (`Entry::load_from`) → `libloading` | GPU rendering/presentation for the default `vulkan` build. Replaceable only by removing wgpu/Vulkan (e.g. CPU renderer + `wl_shm`). High effort. |
| `libEGL.so.1` / `libGLESv2.so.2` | `wgpu-hal` → `khronos-egl`/GL loader → `libloading` (when built with `--features gl`) | Optional OpenGL/EGL GPU backend. High effort, same plan as Vulkan removal. |
| `librenderdoc` (optional debug hook) | `wgpu-hal` RenderDoc auxiliary via `libloading` | Only used for optional RenderDoc capture integration; not part of normal game rendering. |

Rust crates that are pure Rust but wrap native FFI/`dlopen`: `wayland-sys`,
`wayland-backend` (system backend path), `dlib`, `xkbcommon-dl`, `ash`,
`wgpu-hal`, `khronos-egl` (gl build only), `glow` (gl build only),
`libloading`, `gpu-allocator`. They are not vendored and contain no C/C++ build
step in this configuration.

`oxisound-core` + `oxisound-pulse` + `pulseaudio` are pure-Rust native PulseAudio
socket-protocol clients; they do not load `libpulse` or `libasound`.

## External commands remaining

After the changes, the only `Command::new` calls in the repository are test
harnesses that launch the Rust-built `th09` binary:

- `tools/cli.rs` (CLI integration tests)
- `tools/verify_gameplay.rs` (live-asset verification harness)

There are no `Command::new`, `#[link]` or `extern "C"` occurrences in `src/` or
`build.rs`. There is no `vendor/` directory.

## High-effort plan: zero runtime C libraries outside standard Rust/Linux

**Not executed in this change.** The current binary still uses winit, wgpu,
libwayland-client, libxkbcommon and Vulkan/EGL. Reaching zero non-standard
runtime libraries requires the following separate effort:

1. **Pure-Rust CPU renderer.** Replace `render::gfx::Gfx` (wgpu 30) with a
   Rust-only software framebuffer renderer writing RGBA8 at 640×480 (or the
   logical render target size). Implement the drawlist commands currently
   executed by GPU pipelines: textured/tinted quads, triangle strips/fans,
   `Draw2D`/rotated quads, UV wrapping/clamping, scissor/viewport, alpha and
   additive blending, depth/order state, render-target capture/copy and text
   upload. Reuse the existing `out::drawlist` command stream and the pure-Rust
   `ab_glyph`/`image` stack; add pixel-exact synthetic golden-frame tests and a
   CPU path for the existing `TH09_SHOT` capture. This is the largest piece.
2. **Wayland presentation without C bindings.** Remove `winit` and `wgpu` from
   the active tree. Use `wayland-client`/`wayland-backend` with its pure-Rust
   `rs` backend (`wayland-backend` without `client_system`/`dlopen`), plus
   `smithay-client-toolkit`/`calloop` for xdg-shell and `wl_shm` buffer
   presentation, or implement the minimal xdg-shell/`wl_shm` protocol path in
   Rust. No `wayland-sys` system backend, no `libwayland-client`, no
   `libxkbcommon`. Note: current `wayland-backend`/`wayland-sys` manifests still
   carry `cc`/`pkg-config` as unused build-dependencies; if zero *crate*
   presence is also required, the Wayland protocol transport must be replaced
   with an in-repo pure-Rust implementation instead of those crates.
3. **Input via evdev.** Replace winit keyboard events and `xkbcommon-dl` with
   direct read-only `/dev/input/event*` (evdev) or equivalent Rust input
   handling, plus synthetic-event unit tests. Keep `src/platform/keymap.rs`
   mapping table but feed it Linux evdev keycodes; retain existing gamepad
   `/dev/input/js*` support.
4. **Feature/dependency removal.** Delete the `vulkan` and `gl` Cargo features
   and the `wgpu`, `winit`, `pollster`, `ash`, `khronos-egl`, `glow`,
   `libloading`/`dlib`-based backend crates once the CPU renderer and Wayland
   `wl_shm` presenter reach parity. Keep `oxisound-pulse` (pure socket
   protocol), `ab_glyph`, `image`, `encoding_rs`, `zip`, `sha2`, format codecs
   and pure-Rust build-time `gix`.
5. **Visual/headless validation strategy.** Build synthetic drawlist scenes
   (quads, rotation, blending, clipping, text masks, 640×480 composition) and
   assert checksums/regions against recorded RGBA golden frames; run the
   existing 324 unit tests, 14 CLI tests and `verify_gameplay` captures through
   the CPU framebuffer with `TH09_HEADLESS=1` / `TH09_SHOT`; add a nested or
   headless Wayland smoke test that creates an xdg-toplevel with `wl_shm` and
   presents at least one frame; keep normal visible fullscreen Wayland launch
   as the manual end-to-end check. Acceptance: `ldd` still shows only the
   standard Rust/Linux runtime, `cargo tree -e features -i cc`/`-i pkg-config`
   no longer lists them, and no source path names a runtime Wayland/XKB/Vulkan/
   EGL loader dependency.

Until that plan is implemented, this repository must **not** claim a fully
Rust-only runtime: it is pure-Rust repository code and build-time code with
Rust-crate-loaded Wayland/XKB/Vulkan-or-EGL system libraries at runtime.
