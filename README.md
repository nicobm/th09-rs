# th09-rs _(th09)_

Pure-Rust Wayland/Vulkan translation of 東方花映塚　～ Phantasmagoria of Flower View.

Pure safe Rust 2024 translation of **東方花映塚　～ Phantasmagoria of Flower View.** (v1.50a) for 64-bit Linux, built on the same architecture as [th06-rs](https://github.com/nicobm/th06-rs), [th07-rs](https://github.com/nicobm/th07-rs), and [th08-rs](https://github.com/nicobm/th08-rs). Primary reference: [N0zoM1z0/th09](https://github.com/N0zoM1z0/th09); cross-check: [Cirno-Labs/th09](https://github.com/Cirno-Labs/th09).

**Status:** title/menus, options, music room, replay browser, result screens, replay recording/playback, the ending runtime, multi-stage Story/Extra progression, fresh-stage retry handoffs and a playable dual-side stage work with real assets. Network play is intentionally not included (local-only build). The repository is `th09-rs`; the Cargo package and binary are `th09`.

## Install

Dependencies: Rust 1.98+ and the system linker used by `rustc`, a Wayland session, PipeWire/PulseAudio, and a graphics runtime: the default Vulkan build needs the Vulkan loader + ICD, while the optional pure OpenGL/EGL build needs EGL/GLESv2 instead. No crate build script compiles C/C++ or links a C library, and the build/startup path does not run `git`, `ldconfig`, `fc-list`/`fc-match`, `gsettings` or `dbus-send`; no vendored crates and no C/C++ development libraries are required.

```bash
# Pure Vulkan (default):
cargo build --release

# Pure OpenGL/EGL without Vulkan:
cargo build --release --no-default-features --features gl

cargo run --release -- install "/path/to/TH09_folder_or_archive.zip"
th09
```

`--release` is recommended for playable performance. The two builds are mutually exclusive: `vulkan` is enabled by default, so `cargo build --release --features gl` fails with a compile error instead of producing a dual-backend binary. Cargo resolves features before running `build.rs`, so `build.rs` cannot switch backends automatically; for a Vulkan-only default build it only detects a missing Vulkan loader/ICD and prints the exact `--no-default-features --features gl` fallback command.

```bash
th09 --version    # th09 v1.0.0 (commit <short-hash>)
```

`--version` shows the SemVer package version from `Cargo.toml` with a `v`
prefix plus the short git commit embedded at build time (`-dirty` when tracked
files are modified, `unknown` outside a git checkout).

## Usage

```bash
th09
th09 --assets "/path/to/TH09_folder"
```

Controls: `WASD` move, `J` shoot/confirm, `K` bomb/cancel, `L` focus, `I` skip, `Enter` accept, `Esc` pause/back, `F11` fullscreen; arrows/`Z`/`X`/`Shift` also work. Up to two plug-and-play Xbox-layout gamepads are read from `/dev/input/js*`.

## Required Game Files

No game data is included. Supply both archives from your Japanese v1.50a copy:

| File | Required | SHA-256 |
| :--- | :--- | :--- |
| `th09.dat` | Yes | `73a344a2cb7b1113831058010758f03d6d20e7710d889a95f249046fb8fa5ea0` |
| `thbgm.dat` | Yes | `78fb7021e6128a81d908af3a850a45c0cfd23fcfca305fd7e94f16aafc5fca0e` |

`th09.exe` is never needed; `th09.cfg` and `score.dat` are created in-game.

## Technologies

- Rust 2024, `#![forbid(unsafe_code)]`, `clippy::unwrap_used` and `clippy::panic` denied.
- `winit` (Wayland-only, no `sctk-adwaita`/fontconfig; sctk's pure-Rust fallback frame is used) and `wgpu` with a selectable compile-time backend: the default `vulkan` build is pure Vulkan (no `glow`/`khronos-egl` crates), while `--no-default-features --features gl` is pure OpenGL/EGL (no Vulkan backend crate); the two features are mutually exclusive. `oxisound-pulse` provides native audio over the PulseAudio/PipeWire socket protocol.
- Runtime system libraries dynamically loaded via Rust `dlopen` bindings: Wayland (`libwayland-client`), keyboard layout (`libxkbcommon`), and the selected graphics stack (`libvulkan` for the default build or `libEGL`/`libGLESv2` for the `gl` build). Audio has no native library dependency. `ldd` links only the standard Rust/Linux runtime (`libc`, `libm`, `libgcc_s`, `ld-linux`).
- Pure-Rust archive, image, text, audio, font-discovery and on-disk format codecs; system font discovery scans XDG/system directories in Rust instead of running `fc-list`/`fc-match`; build identity uses pure-Rust `gix` (no `git` subprocess). No SDL, X11, or C/C++ libraries.
- Rust-only repository: all code, tests, tools, generators and automation are Rust; no Python, shell scripts or other programming languages are used. No vendored crates. See [docs/NATIVE_AUDIT.md](docs/NATIVE_AUDIT.md) for the native dependency audit and the high-effort zero-C-runtime plan.

## Translation Ledger

The generated coverage and verification ledger is documented in
[docs/TRANSLATION_LEDGER.md](docs/TRANSLATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin port-ledger` from the C++ authored
function snapshot and the Rust module ledger.

<!-- PORT-LEDGER:START -->
| Measure | Functions | Authored C++ bytes |
| :--- | ---: | ---: |
| C++ reference authored functions exact | 1036 / 1036 (100.00%) | 290,096 / 290,096 (100.00%) |
| Rust implementation present (verified + ported + partial) | 1022 / 1036 (98.65%) | 286,675 / 290,096 (98.82%) |
| Rust verified by module tests | 1022 / 1036 (98.65%) | 286,675 / 290,096 (98.82%) |
| Rust ported (not unit-verified per module) | 0 / 1036 (0.00%) | 0 / 290,096 (0.00%) |
| Rust partial / approximate | 0 / 1036 (0.00%) | 0 / 290,096 (0.00%) |
| Excluded (debug-only C++ code) | 14 / 1036 (1.35%) | 3,421 / 290,096 (1.18%) |
<!-- PORT-LEDGER:END -->

## Verification Ledger

The complementary verification coverage ledger is documented in
[docs/VERIFICATION_LEDGER.md](docs/VERIFICATION_LEDGER.md). Percentages are
computed by `cargo run --release --bin verify-ledger` from Rust test evidence,
required runtime scenario rows and repository guardrails.

<!-- VERIFY-LEDGER:START -->
| Metric | Covered | Required | Coverage |
| :--- | ---: | ---: | ---: |
| Golden format / pipeline checks | 77 | 77 | 100.00% |
| Headless scenarios | 44 | 44 | 100.00% |
| Live-asset scenarios | 8 | 8 | 100.00% |
| All required scenarios | 52 | 52 | 100.00% |
| Engineering guardrails | 3 | 3 | 100.00% |
<!-- VERIFY-LEDGER:END -->

## Thanks

- [N0zoM1z0/th09](https://github.com/N0zoM1z0/th09) for the C++ reconstruction and [Cirno-Labs/th09](https://github.com/Cirno-Labs/th09) for the independent cross-check.
- Team Shanghai Alice (ZUN) for *東方花映塚　～ Phantasmagoria of Flower View.*

## Contributing

Questions and pull requests are welcome in [GitHub Issues](https://github.com/nicobm/th09-rs/issues). Do not add copyrighted game data, keep the crate pure safe Rust, and keep all repository code and tooling 100% Rust with no Python or other-language scripts.

## License

GPL-3.0-only. See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md). © 2026 nicobm and contributors. Not affiliated with Team Shanghai Alice.
