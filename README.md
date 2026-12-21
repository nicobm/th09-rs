# th09-rs _(th09)_

Pure-Rust Wayland/Vulkan translation of 東方花映塚　～ Phantasmagoria of Flower View.

**Translation in progress — engine, formats, input, ANM VM, real-asset title menus/select flow (Story, Extra, Match stage select), key config, Music Room, Replay browser, Result rankings, post-game name-entry/replay-save screens and a playable first-stage gameplay vertical slice working; full stage progression/endings, replay recording/playback and netplay pending.**

A **100% pure safe-Rust 2024** translation of the original Japanese v1.50a release of **東方花映塚　～ Phantasmagoria of Flower View.** for **64-bit Linux**, built on the same architecture as [th06-rs](https://github.com/nicobm/th06-rs), [th07-rs](https://github.com/nicobm/th07-rs) and [th08-rs](https://github.com/nicobm/th08-rs).

- **Source of truth:** [N0zoM1z0/th09](https://github.com/N0zoM1z0/th09) — a function-by-function C++ reconstruction of the original Japanese v1.50a executable (1,084 / 1,084 canonical exact units; 1,036 / 1,037 authored functions exact; runtime replay parity).

- **Secondary cross-check:** [Cirno-Labs/th09](https://github.com/Cirno-Labs/th09) — an independent clean-room matching decompilation (1,105 / 1,119 identified functions match, 98.7%).

- See [docs/SOURCE_CHOICE.md](docs/SOURCE_CHOICE.md) for why both were cloned and why N0zoM1z0/th09 is the primary reference while Cirno-Labs/th09 is used for cross-checking.

The port is **100% safe Rust** (`#![forbid(unsafe_code)]`, `#![deny(clippy::unwrap_used, clippy::panic)]`), verified clean under `cargo clippy --all-targets -- -D warnings`, and links **no C/C++ libraries**: Wayland-only windowing via `winit`, Vulkan rendering via `wgpu`, audio through pure-Rust `oxisound-core` + `oxisound-pulse` speaking PulseAudio/PipeWire over Unix sockets, pure-Rust image/text/archive codecs and no SDL/X11/native toolchain.

> **Important:** This repository contains **no game data or copyrighted assets**. You must legally own the original Japanese v1.50a edition of *東方花映塚　～ Phantasmagoria of Flower View.* and supply both required archives: `th09.dat` and `thbgm.dat`. The original `th09.exe` is never required, checked, or executed.

The repository is named `th09-rs` while the Cargo package and binary are named `th09`.

## Table of Contents

- [Background](#background)
- [Install](#install)
- [Usage](#usage)
- [Game Assets (Japanese v1.50a)](#game-assets-japanese-v150a)
- [Project Layout](#project-layout)
- [Maintainers](#maintainers)
- [Thanks](#thanks)
- [Contributing](#contributing)
- [License](#license)

## Background

### Implementation Status

| Area | State | Details |
| :--- | :--- | :--- |
| Pure-Rust platform | Complete | Edition 2024, `unsafe_code = "forbid"`, minimal pure-Rust dependencies; no C/C++ linked |
| Wayland window + Vulkan renderer | Working | `winit` 0.30 Wayland-only (`wayland-dlopen`, Adwaita CSD with CJK title font selection), `wgpu` 30 Vulkan-only, 640×480 logical frame, scaled letterboxed blit, wgpu texture/copy/device-loss rebuild, text rasterizer |
| Rootless installer + CLI | Complete, tested | `verify` / `install` / `--assets` / `--help`, directory + ZIP scanning, atomic installs, desktop entry + SVG icon, 12 end-to-end CLI tests |
| Audio (`oxisound-pulse`) | Working | Pure-Rust PulseAudio/PipeWire producer thread, 54 SFX slots mapped onto 39 WAV buffers, streaming 16-chunk BGM ring from `thbgm.dat`, volume/pan/fade semantics |
| Input + replay state | Complete, tested | Exact 0x8E-byte `ReplayInputState` live + history sets, repeat/pressed/released quirks, 3 states (P1/P2/shared), per-side keyboard/pad assignment, two Linux `/dev/input/js*` gamepads, WASD+JKLI and classic bindings |
| `th09.cfg` | Complete, tested | Exact 0xCC `GameConfiguration`, 6 controller bindings, validation, defaults, BGM probe, atomic write |
| `th09.dat` PBGZ archive / LZSS / cipher | Complete, tested | Encrypted header + file table, 4-byte payload signature + 8-row cipher table, LZSS codec, case-insensitive lookup, archive extraction |
| Replay `T9RP` | Complete parser/writer, tested | 0xC0 header + 0x12C payload, rolling add-key obfuscation, checksum, LZSS, 3×10 frame streams + 10 FPS streams, USER trailing section |
| `score.dat` | Complete parser/writer, tested | TH9K, 400 HSCR records, LSNM, PLST, VRSM, LZSS payload, checksum, rolling XOR, outer block cipher, exact RNG-ordered chapters |
| `thbgm.fmt` | Complete, tested | 0x34-byte records, ZWAV header (version 1, format 0x900), loop/total lengths |
| ANM container + script VM | Working, tested | Version-3 entries, sprites, scripts, all 5 THTX formats, 90-opcode interpreter with ZunTimer clocks, interpolation slots, interrupts, TH09 RNG variable IDs 10010–10012 |
| ECL container | Parser complete, tested | 0x900 header, primary/secondary offset tables, 0x0C-byte instruction prefix, opcode names 1–187, operand IDs 0x2710–0x2775 |
| Player `.sht` | Complete parser, tested | 0x42C header (speeds, diagonals, charge rate/duration, mode paths), power-level descriptor tables, 4-byte `-1` level terminators, callback table indices; real archive: 16 files / 35 levels / 501 descriptors |
| STD background script | Parser + camera/fog/sway interpreter, tested | 0x490 header, object/quad/instance/0x14 script records, all 35 opcodes, cubic Hermite + easing, fog interpolation, 5 camera motion modes, stage label jumps |
| FrontMessage `.msg` | Format parser + runtime interpreter complete, tested | Table entries, instruction chain, XOR strings, weighted random setup, 24-opcode dialogue update, `FrontFactory` intro blocking, portrait/text VM events, input skip/confirm, 512×256 `text.anm` line strips and translucent dialogue box |
| Game core | Base implemented | RNG, ZunTimer, priority calc/draw chain, dual live/history input pipeline, vectors/angles/D3DCOLOR, pinned `libm` math, camera/stage script state, session skeleton |
| Title screen (start/options/select/key config/music room/replay/result/post-game) | Working with real assets | `AnmManager` ANM slots + textures, `DrawNoRotation`/`Draw2D` quads, `DrawTextCentered`/`DrawTextLeft` text strips, `title01.anm`/`text.anm`/`resulttext.anm`, surfaces `title00`/`select00`/`music00`, start menu, Options (lives/color depth/BGM mode/volumes/window/reset), Key Config (P1/P2 device/focus/button remapping/reset), difficulty + match-mode select, Story/Extra/Match character select, stage select, Music Room (musiccmt descriptors, unlock-aware list/titles/comments, track playback/pause/fade), Replay browser (`ascii.anm` glyph queue, `replay00.png`, 50 fixed/user slots, stage selection, replay start handoff), Result rankings (5 difficulty tables, 14-character result order, inactive cursor helpers, 10-step unlock input sequence), post-game Result name entry (6×16 alphabet keyboard, score-table insertion, `score.dat` save event) and Replay save (fixed-replay slot browser, overwrite prompt, name keyboard, save request), lock-aware character lists, live BGM/SE events and `th09.cfg` persistence |
| Stage gameplay (first-stage vertical slice) | **Playable with real assets** | `core::gameplay` loads the selected `worldNN.anm/.std`, `plXX.sht/.anm/.ecl`, `enemy.ecl`, `enemy*.anm`, `etama.anm`, `text.anm`, `front.anm` and `ascii.anm`, runs `GameplaySetupThread` selection/rank setup and spins both split-screen sides (16,16 and 336,16, 288×448 each): translated player movement/shots/charge/collision/owner rewards/tails/death respawn, EnemyManager schedules/ECL/VM scripts, Etama bullets/lasers with graze/hit handling, EffectManager templates, CardAttack/ExAttack event bridges, enemy damage/death rewards, CPU pattern selector, stage camera/script clock, split-screen rendering, real intro `FrontMessage` blocking dialogue with `plXX.anm` portraits and `text.anm` lines, real `FrontFactory` top border/panel strips, `front.anm` border VMs, ASCII enemy direction markers, BGM/stage labels, panel death flash, CardAttack spell cut-in VMs/centered text, real `FrontSide` HUD from `front.anm` (spell points, stock hearts, charge gauges, digit scores, mark counters, auxiliary overlays, meter/marker/timing VMs and transition triangles) plus `GameSideRuntime.value04`/`value0c` score animation, pause and return-to-title. Still pending: FrontFactory round/result transition flow and stage progression/ending handoff, replay recording/playback manager and netplay. |

**Verification:** `cargo test` passes **217 unit tests + 12 CLI integration tests = 229 tests**; `cargo clippy --all-targets -- -D warnings` is warning-free. No game data is needed for any test (synthetic fixtures are built in-memory). Also smoke-tested against a real Japanese v1.50a ZIP: `tools/inspect_assets` parses all 256 archive members cleanly (59 ANM, 17 ECL, 15 STD, 30 MSG, 16 SHT / 35 levels / 501 descriptors, 19 thbgm tracks, 3 demo replays); `TH09_SHOT` captures the app's own 640×480 RGBA frames for the title menu, Options, Key Config, difficulty/mode select, Story/Match character select, stage select, Music Room, Replay browser, Result rankings and live first-stage gameplay with real projected `.std` backgrounds, real intro portrait dialogue (with confirm/skip), `FrontFactory` top panel/labels and real `FrontSide` HUD (movement, shooting/tap-charge vs Charge-mode autofire, enemies, card attacks/bullets, score/lives, pause overlay and pause-Q return to title), driven by scripted `TH09_INPUT`; post-game Result name entry and Replay save remain covered by unit tests until stage progression/result handoff and the replay recorder are wired.

### Technologies Used

- **Rust 2024**, `#![forbid(unsafe_code)]`, `clippy::unwrap_used`/`clippy::panic` denied.
- `winit` 0.30 (Wayland only, `wayland-dlopen`, `wayland-csd-adwaita`) + `wgpu` 30 (Vulkan only) + `pollster`.
- `oxisound-core` + `oxisound-pulse` 0.2.1 (native PulseAudio/PipeWire socket protocol).
- Pure-Rust formats/graphics/audio support: `image` (PNG/JPEG), `ab_glyph`, `encoding_rs` (Shift-JIS/CP932), `zip`, `sha2`, `libm` (pinned), `bytemuck`, `thiserror`, `anyhow`, `log`; local `datetime`, `xdg`, `logging` and WAV modules replace `chrono`, `directories`, `env_logger` and `hound`.
- No SDL, no X11, no `alsa-lib`, no `libpulse`, no `cpal`, no `libudev`, no C/C++ build step.

### Pure-Rust Dependency Audit

The Linux build resolves **161 crates** (down from 178 after removing `chrono`,
`directories`, `env_logger` and `hound` plus their transitive crates). No native
library is linked and no C/C++/asm source is compiled by the build:

- **Self-written pure-Rust replacements:** `src/datetime.rs` (civil-time
  conversion + TZif local-offset parser) replaces `chrono` and
  `iana-time-zone`; `src/xdg.rs` (environment-only XDG base paths) replaces
  `directories`/`dirs-sys` and its `libc` `getpwuid_r` fallback;
  `src/logging.rs` (`RUST_LOG` directive parser/stderr logger) replaces
  `env_logger`/`env_filter`/`jiff`/ANSI-terminal crates; and the RIFF/WAVE PCM
  reader in `src/audio/audio.rs` replaces `hound`.
- **Audio:** `oxisound-pulse` talks the PulseAudio native IPC protocol over a
  Unix socket using the pure-Rust `pulseaudio` protocol crate. There is no
  `libpulse`/`alsa-lib` dependency.
- **Wayland/Vulkan:** `winit` + `wgpu` are pure Rust with dynamic loading of the
  system Wayland/Vulkan libraries at runtime (`wayland-dlopen`, `ash`/`libloading`).
  `wayland-sys` returns before `pkg-config` probing when `dlopen` is active, and
  `wayland-backend`'s optional C `log_shim` is disabled; its `cc`/`pkg-config`
  build-dependencies are pure-Rust Cargo helper crates and no C compiler is
  invoked. `libc`/`dlib`/`libloading` are Rust FFI/dynamic-loader crates for OS
  syscalls and drivers, not compiled C code.
- **Data stack:** ANM/ECL/STD/MSG/SHT/archive, image (`png`/`zune-jpeg`),
  font/text (`ab_glyph`/`ttf-parser`), WAV (local parser), decompression
  (`miniz_oxide`/`zlib-rs`) and hashing (`sha2`) are all pure Rust.

## Install

### Dependencies

- **OS:** 64-bit Linux (`x86_64`) with a Wayland compositor (X11 is not supported).
- **Graphics:** Vulkan-capable GPU driver (Mesa RADV/ANV or a vendor driver).
- **Audio:** PipeWire or PulseAudio.
- **Build:** Rust 1.98+ and a standard C linker (`cc`) for the final binary. No C/C++ development libraries are required.

### Build and Install

```bash
cargo build --release --bin th09

# Check your own game files (folder or .zip; writes nothing):
cargo run --release -- verify "/path/to/TH09_folder_or_archive.zip"

# Install binary, assets, icon and desktop entry under ~/.local (no sudo):
cargo run --release -- install "/path/to/TH09_folder_or_archive.zip"

th09
```

The CLI is headless for `verify` / `install` / `--help`: it never opens a window, never needs a display, and never writes outside the chosen XDG destination. Running `th09` launches directly and resolves assets in this order: `--assets <DIR>`, `TH09_ASSETS_DIR`, installed `$XDG_DATA_HOME/th09-rs` (default `~/.local/share/th09-rs`), then the current directory.

See [docs/PLAYING.md](docs/PLAYING.md) for installation layout, saves, controls and developer switches.

## Usage

On the translated title screen and Options subscreen:

- **Up / Down** (`W`/`S`, arrows, numpad) — move the menu cursor
- **Z / J / Enter** — confirm (selects Options or Quit on the main menu)
- **X / K / Esc** — cancel; in Options, cancel jumps to Quit (press again to return)
- **Left / Right** — change option values (starting lives, color depth, BGM mode, BGM/SFX volume, window mode)
- **F11 / Alt+Enter** — toggle borderless fullscreen (every launch starts fullscreen; windowed mode defaults to 1024×768)
- **Options → Quit** — returns to the main menu; main menu **Quit** exits and writes `th09.cfg`
- **Story / Extra** — choose difficulty, then a character and life setting; confirming enters the selected stage immediately (playable split-screen versus field; Z/J taps fire in the default Slow charge type, holding Z/J charges — switch Options → Key Config → Charge to `Charge` for hold-Z/J autofire with Shift as charge; Esc pauses, Q while paused returns to title)
- **Match** — choose a match submode, difficulty, both characters and a stage; confirming enters that stage
- **Options → Key Config** — switch side, device assignment, charge-button mode, capture pad button bindings, reset defaults or quit back to Options
- **Music Room** — browse tracks, hear selected song, pause/resume, fade, and view unlocked titles/comments
- **Replay** — browse the 25 fixed + 25 user replay slots, pick a recorded stage, and start replay handoff
- **Player Data (Result view)** — browse per-character Easy/Normal/Hard/Lunatic/Extra score tables; Left/Right cycles unlocked characters
- Extra is locked on a fresh `score.dat`; post-game name-entry and replay-save screens are translated and remain waiting on the stage-progression result handoff and replay recorder

Bindings wired for the gameplay translation (`InputStates` live/history pipeline):

| Action | Primary (WASD + JKLI) | Classic alternatives |
| :--- | :--- | :--- |
| Move | `W`/`A`/`S`/`D` | Arrows, Numpad `8`/`4`/`2`/`6` |
| Shoot / Confirm | `J` | `Z` |
| Bomb / Cancel | `K` | `X` |
| Focus | `L` | Left/Right Shift |
| Skip | `I` | Left/Right Ctrl |
| Pause / Menu | `Esc` | — |
| Enter | `Enter` | — |
| Reset | `R` | — |
| TH09 menu keys | `Q`, `S`, `P`/`Home`, `D` | same |

Two Linux gamepads are read directly from `/dev/input/js*` (Xbox layout: A shot, B bomb, RB focus, Start pause, X skip; sticks + D-pad steer), zero `libudev`/C.

## Game Assets (Japanese v1.50a)

| File | Role | Notes |
| :--- | :--- | :--- |
| `th09.dat` | Main PBGZ archive (**required**): ANM, ECL, STD, MSG, SHT, sprites, scripts, SE WAVs, MIDI tracks, `bgm/thbgm.fmt`, `th09_0150a.ver` | Official SHA-256 `73a344a2cb7b1113831058010758f03d6d20e7710d889a95f249046fb8fa5ea0` |
| `thbgm.dat` | Stereo PCM soundtrack (**required**): 19 BGM tracks streamed with `thbgm.fmt` loop points | Official SHA-256 `78fb7021e6128a81d908af3a850a45c0cfd23fcfca305fd7e94f16aafc5fca0e` |
| `th09.cfg` | Original settings (optional; created in-game) | 0xCC-byte `GameConfiguration` |
| `score.dat` | High scores, last name, play stats (optional; created in-game) | Pure-Rust codec implemented |

Both `th09.dat` and `thbgm.dat` are required; `verify`/`install` reject a source missing either one. `verify` prints SHA-256 values informationally (no hash baseline is enforced, matching the sibling ports). File names are matched case-insensitively; `.zip` archives are scanned safely (no path traversal, symlinks, duplicates, encrypted or oversized entries).

## Project Layout

```text
th09-rs/
├── Cargo.toml / Cargo.lock
├── assets/th09-rs.svg
├── docs/
│   ├── ARCHITECTURE.md       # module graph, frame pipeline, input/audio/ANM design
│   ├── DECISIONS.md          # technical choices
│   ├── FORMATS.md            # exact on-disk format notes
│   ├── PARITY_POLICY.md      # fidelity rules
│   ├── PLAYING.md            # install, assets, controls, env switches
│   ├── SOURCE_CHOICE.md      # N0zoM1z0/th09 vs Cirno-Labs/th09 comparison
│   └── STATUS.md             # milestone checklist and next steps
├── src/
│   ├── bin/th09.rs           # CLI entrypoint (play / verify / install)
│   ├── app.rs                # winit Wayland loop + boot diagnostic screen
│   ├── installer.rs          # headless verify + rootless XDG install
│   ├── startup.rs / sources.rs / settings.rs / crashlog.rs / pacer.rs / icon.rs
│   ├── platform.rs           # keyboard, input mux, storage, clock, atomic write
│   ├── platform/{keymap,padmap,csd_font}.rs
│   ├── joystick.rs           # pure-Rust /dev/input/js* (2 slots)
│   ├── audio/{audio,bgm}.rs  # oxisound-pulse mixer + thbgm streaming
│   ├── render/{gfx,text}.rs  # wgpu renderer + text rasterizer
│   ├── out/drawlist.rs       # draw/resource command recorder
│   ├── formats/              # archive, crypt, lzss, cfg, replay, score, thbgm, anm, ecl, std, frontmsg, sjis, img
│   └── core/                 # input, rng, timer, chain, types, fmath, background, anmvm, anm_manager, ascii, game_manager, title, game
├── tools/cli.rs              # end-to-end CLI/installer tests
└── tools/inspect_assets.rs   # parses all ANM/ECL/STD/MSG/fmt/replay members of a real th09.dat
```

## Maintainers

- [nicobm](https://github.com/nicobm)

## Thanks

- **[N0zoM1z0/th09](https://github.com/N0zoM1z0/th09)** for the function-by-function C++ reconstruction of the original Japanese v1.50a release.
- **[Cirno-Labs/th09](https://github.com/Cirno-Labs/th09)** for the independent clean-room matching decompilation used as a cross-check.
- **[nicobm/th06-rs](https://github.com/nicobm/th06-rs)**, **[nicobm/th07-rs](https://github.com/nicobm/th07-rs)**, and **[nicobm/th08-rs](https://github.com/nicobm/th08-rs)** for the shared Linux-only, Wayland-only, pure safe Rust architecture.
- **Team Shanghai Alice (ZUN)** for *東方花映塚　～ Phantasmagoria of Flower View.*

## Contributing

Questions and bug reports are welcome in [GitHub Issues](https://github.com/nicobm/th09-rs/issues). Pull requests are accepted; avoid adding copyrighted game data, keep the crate pure safe Rust, and make sure `cargo test` and `cargo clippy --all-targets -- -D warnings` pass before opening one.

## License

**GPL-3.0-only**. See [`LICENSE`](LICENSE) and [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md). Copyright © 2026 nicobm and contributors. This is an unofficial fan project, not affiliated with Team Shanghai Alice.
