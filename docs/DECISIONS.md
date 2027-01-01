# Decisions

Technical choices and why they were made.

- **Rust 2024, `unsafe_code = "forbid"`, `clippy::unwrap_used`/`clippy::panic`
  denied.** Same bar as the sibling Linux ports; all parsing and game logic
  uses checked indexing, `Option`/`Result` and structured errors.
- **Rust-only repository.** Every source file, test, binary, generator and
  automation script is Rust. No Python, shell, JavaScript/TypeScript, Perl,
  Ruby or other programming languages are allowed, including small helper
  scripts; Markdown/TOML/CSV/TSV/JSON/SVG are docs, config and data only.
- **Linux-only, Wayland-only.** `winit` 0.30 with only `wayland`,
  `wayland-dlopen`, `rwh_06`. No X11, no SDL. Client-side fallback decorations
  use `sctk`'s pure-Rust `fallback_frame`; `sctk-adwaita`, fontconfig /
  `FONTCONFIG_FILE`, `fc-match`/`fc-list`, `gsettings` and `dbus-send` are not
  used. Text/glyph font discovery walks XDG and standard system font
  directories in pure Rust with `ab_glyph`.
- **Pure Vulkan default with mutually exclusive pure OpenGL/EGL build (wgpu 30).**
  Matches the sibling ports; `wgpu` is built with `default-features = false`
  and only `std`, `parking_lot` and `wgsl` in the base. The default `vulkan`
  feature adds `wgpu/vulkan`; `--no-default-features --features gl` adds
  `wgpu/gles` instead. Both features trigger a `compile_error!` together, and
  there is no runtime `TH09_BACKEND` fallback. `build.rs` is pure Rust: it
  only warns when the Vulkan-only build is missing a loader or ICD, detecting
  loader/ICD paths with `std::fs` (no `ldconfig` subprocess).
  The logical frame is 640×480, rooted in a render target texture so text
  uploads and future ANM surfaces compose before the scaled present.
- **Pure-Rust `oxisound-core` + `oxisound-pulse`.** No `alsa-lib`, `libpulse`,
  `cpal`, or C audio stack. A dedicated producer thread writes mixed stereo f32
  chunks over the native PulseAudio/PipeWire Unix-socket protocol and
  retries/rebuilds if the stream is lost.
- **Minimal pure-Rust dependencies.** `image` (PNG/JPEG), `ab_glyph` (system
  CJK font), `encoding_rs` (Shift-JIS/CP932), `zip`, `sha2`, `libm` pinned
  `=0.2.16`, `bytemuck`, `thiserror`, `anyhow`, `log`. Local modules replace
  `chrono` (`datetime.rs`), `directories` (`xdg.rs`), `env_logger` (`logging.rs`)
  and `hound` (RIFF/WAVE PCM parser). Build identity uses the pure-Rust `gix`
  build-dependency (no `git` subprocess), and font discovery is a pure-Rust
  directory walk (no `fc-list`/`fc-match`). No crates are vendored. Wayland,
  XKB, Vulkan and EGL/GLES bindings are Rust crates that dynamically load
  system libraries through `dlopen`; no C compiler is invoked and no native
  library is linked by the build. `ldd` resolves only the standard Rust/Linux
  runtime (`libc`, `libm`, `libgcc_s`, `ld-linux`). See
  [NATIVE_AUDIT.md](NATIVE_AUDIT.md) for the precise runtime-library inventory
  and the high-effort zero-C-runtime plan.
- **Primary translation source: N0zoM1z0/th09.** More complete exactness and
  runtime replay parity plus semantic subsystem documentation; Cirno-Labs/th09
  is an independent cross-check oracle. See [SOURCE_CHOICE.md](SOURCE_CHOICE.md).
- **Original on-disk formats byte-exact.** PBGZ header/table encryption,
  8-row payload cipher signature, LZSS, `th09.cfg` 0xCC bytes, replay T9RP
  header/payload/obfuscation/checksum, `score.dat` container/chapter order and
  RNG draw order, `thbgm.fmt` 0x34 records. Writers are tested by round-trip
  and targeted corruption tests.
- **Original input quirks preserved.** Three `ReplayInputState` records with
  separate live and history windows, `historyRepeat |= 1` quirk, shared-state
  copy in Story/Extra, per-side device assignment, two gamepads.
- **No network, no update checker, no launcher UI.** Same contract as sibling
  ports: verify/install CLI plus direct start via `--assets`/env/XDG/cwd.
- **No game data in the repository.** Tests synthesize archives, ciphers, ANM
  scripts, `.std` files, WAVs, replays and score data in memory. Data-dependent
  checks skip cleanly unless the user supplies files.
- **First-stage vertical slice enters the real stage.** Confirming a game no
  longer stops at a summary screen: `core::gameplay` loads the selected stage
  resources and runs the translated dual-side gameplay subsystems with real
  assets. `core::stage_background` executes the world-ANM quad scripts and
  projects the `.std` objects/instances through the background camera with
  fog/UV scroll/blending, replacing the early palette placeholder; stage
  intros run the real `FrontMessage` portraits/text with the native
  skippable/confirm wait handling and block the Player/Enemy schedule through
  `FrontFactory::IsBlocked`; `core::front_manager` renders the real
  `FrontFactory` top panel, borders, enemy markers, BGM/stage labels and
  panel flash, `FrontSide` renders the per-side `front.anm` HUD, and
  CardAttack spell cut-ins execute/render their presentation scripts and
  centered spell text. The round/result transition flow, replay
  recording/save, Story/Extra multi-stage progression, ending handoff and
  pause/retry fresh-stage scene commands are wired; pausing with Esc and
  Q-to-title keep the session recoverable. The default Slow
  charge type preserves the original tap-to-shoot/hold-to-charge behavior;
  Options → Key Config → Charge selects hold-to-autofire with Shift charging.
