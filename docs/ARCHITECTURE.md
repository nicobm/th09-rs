# Architecture

`th09-rs` follows the Linux-native architecture of `th06-rs`, `th07-rs` and
`th08-rs`, with a smaller clean core for the in-progress translation. It is one
Cargo package (`th09`): library crate in `src/lib.rs`, game/CLI binary in
`src/bin/th09.rs`, integration tests in `tools/cli.rs`.

```
formats ──► core ──► app (winit Wayland + wgpu + oxisound-pulse)
   ▲          │
   └──────────┴──► out::drawlist ──► render::gfx
```

| Module | Owns | Does not touch |
| :--- | :--- | :--- |
| `src/datetime.rs`, `src/xdg.rs`, `src/logging.rs` | Pure-Rust civil/TZif local time, environment-only XDG base-directory helpers and `RUST_LOG` stderr logger (no chrono/directories/env_logger/libc user lookup) | filesystem writes, C time APIs |
| `src/formats` | Pure parsers/writers: PBGZ archive, cipher table, LZSS, `th09.cfg`, replay `T9RP`, `score.dat`, `thbgm.fmt`, ANM, ECL (corrected timeline/subroutine table order), STD, FrontMessage, SHT player shot descriptors, Shift-JIS, PNG/JPEG header dims | filesystem, GPU, audio, `unsafe` |
| `src/core` | Platform-free logic: input/replay state, RNG, ZunTimer, priority chain, vectors/colors/angles, pinned math, `.std` background script/camera/fog, ANM VM, `SpriteEngine` draw/text runtime, `AsciiText` screen text, `MainMenu` state machine, `GameManager` (runtime fields, coordinate bounds, opponent-selection tables/logic), `core::player` (movement/options, SHT shot spawn/update callbacks, charge attack, collision regions/queries and damage helpers), session state | window, GPU, audio device, filesystem |
| `src/out` | `Recorder`, `DrawCmd`, `ResCmd` command lists and texture handles | game state |
| `src/render` | `Gfx` (wgpu pure-Vulkan default or pure OpenGL/EGL feature build, 640×480 frame, scaled blit, device-loss reupload) and CPU text rasterizer | game state |
| `src/audio` | `Audio` on `oxisound-core`/`oxisound-pulse`, WAV parsing, streaming BGM ring, 54 SFX slots | game state |
| app modules | winit Wayland event loop, direct startup, rootless installer, XDG storage, settings, input mux, Linux gamepad, boot status screen | game rules |
| `src/bin/th09.rs` | `--assets`, `verify`, `install`, `--help` | — |

## Direct startup and install

`th09 --help`, `verify` and `install` are completely headless. A normal launch
resolves the game folder (`--assets` → `TH09_ASSETS_DIR` → installed XDG data
dir → cwd), installs `th09.log`/panic hooks, then starts `app::run`. There is
no `FONTCONFIG_FILE` re-exec or fontconfig lookup: Wayland window decorations
use `sctk`'s pure-Rust fallback frame, and the CPU text rasterizer discovers
system fonts by scanning XDG/system font directories in Rust.

The loader opens `th09.dat` into a PBGZ `Archive`, reads/validates `th09.cfg`
(or initializes defaults and probes `thbgm.dat` for WAV/MIDI mode), parses
`score.dat` (or builds canonical defaults), initializes `oxisound-pulse` audio,
loads SE WAVs and `bgm/thbgm.fmt`, and creates the wgpu surface with the single compiled backend (Vulkan by default, or OpenGL/EGL when built with `--no-default-features --features gl`).

## Input and replay state

The original has three contiguous `0x8E`-byte `ReplayInputState` records:
P1, P2 and the shared UI/dialogue/input state. Each record contains two word
sets that must not be conflated:

- **Live set** (`+0x00..+0x2A`): `currentInput`, previous word, repeat pulses,
  pressed/released words (`word06`/`word08`), `heldFrames[16]` at `+0x0A`.
  Menus/title read this set (`AsciiInputView` / `TitleInputView`).
  Updated by `ReadButtons(0..3)` with keyboard layout per
  `GameConfig::valueB7`/`valueB8` (pad1/pad2/full/left/right) plus assigned
  pads. Shot-to-focus accumulation for `sideFocusMode == 1` uses `auxiliary2A`.
- **History set** (`+0x2C..+0x58`): `historyCurrent/Previous/Pressed/Released`,
  `historyRepeat`, `heldFrames[16]` at `+0x38`. Gameplay calls `IsHeld` /
  `WasPressed` on this set; `CaptureFrameSyncState` copies live words in and
  calls `Update()`.

Faithfully preserved quirks: `history_repeat` only receives bit 0 via
`|= 1`, `Update()` clears the live `repeatOutput`, and `heldFrames` repeat
triggers at 26 held frames, subtracting 8. In Story/Extra modes
`GameManagerSetup` copies the shared live words into the two side states; in
Match mode each side keeps its own device poll.

`platform::Keyboard` maps Wayland physical keys over a fixed TH09 table:
WASD+JKLI plus classic arrows, numpad directions/diagonals, Z/X/Shift/Ctrl,
Esc/Enter/Home/P/Q/R/S/D. `joystick::Joystick` drains up to two
`/dev/input/js*` devices in non-blocking mode; `padmap` translates Xbox
semantic buttons into the virtual DirectInput indexes in `th09.cfg`.

## ANM VM

`formats::anm` parses version-3 ANM files (chained entries, cumulative sprites
and scripts, all five THTX pixel formats). `core::sprite` implements the 90-opcode
interpreter:

- ZunTimer clocks (`currentTimeInScript`, `waitTimer`, 7 interpolation
  slots) ticked with the game-speed rules;
- all opcodes −1..89 including uint/int and f32 variables, arithmetic,
  RNG/math ops, flow control, interrupt labels/default labels and returns;
- TH09 variable IDs: `10000..10003` I0–I3, `10004..10007` F0–F3,
  `10008/10009` IC0/IC1, `10010` signed π RNG, `10011` [0,1) RNG,
  `10012` [−1,1) RNG;
- literal destinations write back into the shared script bytes (persistent
  across frames/users);
- POST order: angular velocity, interpolation slots (pos/RGB1/alpha1/rotate/
  scale/RGB2/alpha2), scale growth (y then x; x also marks rotation dirty),
  UV scroll wrap, clock tick.

## Background `.std` script

`core::ecl` translates the ECL execution state: `EclContext` banks,
interpolation slots, `InitializeSubroutine`, the complete `ResolveInt` /
`ResolveFloat` / int and float lvalue resolver families, and the Linear/Hermite
interpolation callbacks. `core::ecl::vm` adds the `RunEcl` timing loop and
control/arithmetic opcode family 1–53 with call-stack contexts, script-image
literal writeback, comparisons/jumps, interpolation installation/application
and post-dispatch slot ticking/position-velocity extraction. Movement opcodes
54–82 mutate the shared `EclRuntime` movement/bounds/hitbox/primary and
secondary flag fields and queue `EclAnmEvent`s for the ANM runtime.
`core::enemy` walks the ECL timeline-data stream (`EnemyScheduleRuntime::Run`),
handles delay/timer/mask gating, remote-slot waits, event slots and emits typed
spawn requests for the EnemyManager pool. `core::enemy` owns the
128-slot enemy pool, spawn-template defaults, timeline/ECL spawn allocation,
initial-context bank copy, initial ECL frame execution/failure, reward fields
and gameplay-cleanup reset. It also owns the 256-entry schedule table,
schedule runtime/timeline host, manager-side schedule fetch/spawn drain and
the core `EnemyManager::update` active-pool simulation loop (draw gating,
counts, special/pause branches, ECL+motion+trail, death modes/callbacks,
timers, priority/draw heads); player damage/collision, ANM script execution
and reward callbacks are emitted/host-layer pending. Enemy motion helpers live on `EclRuntime` and are invoked at the end of every
`RunEcl` frame: movement-bound clamp, IntegrateMotion, world-position refresh,
orbit/polar/interpolated movement modes, facing-script selection as
`EclAnmEvent`s, and shoot-interval ticking with pending-shot instruction
dispatch into `EclBulletEvent`s. ECL ExInstruction callbacks (opcodes 136/137)
are dispatched into `EclHostEvent` ex-attack/time-stop requests, including the
repeating per-frame callback path. Remote/spawn opcodes 86–95 use an
`EclRemoteHost` bridge (`run_ecl_with_remote`) for cross-enemy operands/calls
and emit typed `SpawnEnemyRequest`/`KillAllNonBossEnemies` host events with
compact `EclVariableBanks` snapshots.
`core::player` owns the translated Player foundation: SHT-backed movement
(focus effect fixed slots, input direction precedence, speed multipliers,
animation script transitions, playfield clamp, hurtbox/graze/item bounds and
position history), four option records with callback/script events and timers,
charge input/hold/auto-release meter with tiered CardAttack requests and
state-3 effect regions, the 128-shot pool with all SHT spawn callbacks (1–7),
update callbacks (1–7), draw-state preparation and collision callbacks,
shot/region damage aggregation, collision region pool recycling (512 + sentinel)
and collision query records. The owner reward ledger drives score popups,
card-attack thresholds, reward-effect loops and all 16 ex-attack callback
tables; reward tail states collect/emit burst effects; death/bomb/state 3/4
transitions, bullet-cancel/graze rewards and the `OnUpdate` orchestration are
translated; `PlayerPatternConfig`/`ResolvePatternOffset` carry the 71-row
pattern table and `update_selector_state` translates the CPU/auto-play input
synthesizer (opening/secondary timers, 12×10 pattern grid search with
collision probes, alternates/cooldowns, target/direction flag synthesis and
Extra timing HUD events). Position predicate callbacks and enemy special-attack
callbacks are exposed with explicit range-source/enemy-state structures. All
host effects are typed `PlayerEvent`s. `core::spellcard` translates the
per-side CardAttack callback rows, spawn/presentation requests, header
counters, duration/category-3 completion and text/VM draw preparation.
`core::exattack` owns the 256+1 ExAttack record pool, per-character side
limits, spawn/update/draw-list scheduling, interpolation and all 27 type
init/update/draw callbacks (bullet-pattern, enemy, ANM, effect and type-21
bullet-conversion boundaries are typed events; player collision queries/cancel
rewards are applied directly).
`core::gui::message` owns the dialogue interpreter: weighted message
selection, text-line/portrait state, wait/skip input handling and the
24-opcode message script interpreter emitting `FrontMessageEvent`s for ANM
text/portrait, music, screen-fade and stage-transition requests.
`core::gui` translates `FrontFactoryConstructView` and message
presentation: it binds `front.anm` border VMs (0..6), `ascii.anm` enemy
indicators, result label VMs 85/86, the dynamic BGM label VM (script 87,
sprites 82+id), per-side panel line strips with death-flash timers, the
`FrontMessage` VM/text rendering (eight player-ANM portrait VMs with flipped
side-1 copies, two `text.anm` line VMs, intro VM, translucent expanding box and
stage timers), intro setup/blocking and `FrontMessageEvent` application;
CardAttack spell cut-ins execute presentation scripts 18/19 and 30..34 on
`front.anm` and render the centered `text.anm` spell text. `core::bullet` owns bullet/laser
descriptors, 18-slot transform records and installers, laser runtime state
(with body/start-cap VMs) and `EclBulletEvent` requests; ECL opcodes 96–123
populate descriptors and emit spawn/clear events. `core::bullet::manager` owns the
EtamaController runtime: 175+1 primary and 360+1 secondary bullet pools (536
linear scan) plus 48 lasers, `AddedCallback` 23-row sprite templates and
collision-size/draw-bucket metadata, all 9 aim modes with RNG selection,
spawn suppression/immunity, the full 18-record transform-program interpreter
(accelerations, direction changes, bounce, wrap, wait, cull delay, sprite
swap, sound, despawn and child-pattern spawning), bullet/laser `OnUpdate`
with ANM script execution, graze/cancel/collision query records and offscreen
culling, and `OnDraw` presentation of laser caps and draw-bucket bullet VMs.
`core::effect` owns the EffectManager runtime: primary/secondary effect pools
with scan rotation, fixed slots and one failure sentinel; all 38
`g_EffectTemplates` rows with VM script allocation and initialize/update/draw
callback coverage (random-axes Hermite motion with delayed bullet spawning,
enemy-trail spawn requests, ring/fan/aperture/double-fan/strip/type16/29/31/
32/34/35/37 vertex buffers and draw callbacks), linked draw groups,
suppression and VM-liveness termination, reset/release, and typed events for
sounds, player-ANM script handoff, enemy spawns, triangle/line/textured-strip
draws and vertex-buffer flushes. ECL state/late opcodes update boss/life/callback/child-context/trail/
flag/timer fields and queue `EclHostEvent` requests (boss markers, effects,
bullet cleanup, background labels, ex-instruction callbacks, side-owner
triggers) alongside `EclAnmEvent` interrupt/strip requests. `formats::std` parses the 0x490-byte header, object pointer table, variable
quad chains (type 0/1), instances and 0x14-byte script records.
`core::background` runs the 35-opcode stage script: camera position/look-at/up/
FOV interpolations (easing modes 0–6 + cubic Hermite mode 7), fog color/planes
interpolation, clear color, stage-label waiting/jumps, VM script events
(including the original opcode-30 quirk that clears VM 0), and the five camera
motion modes with their exact constants and wrap periods (480/4800/2048).

## Audio

`audio::Audio` keeps a `Mixer` behind a mutex and a producer thread writing
512-frame stereo f32 buffers to an `oxisound-pulse` stream opened with the
game window title as the client/application name. SFX: 39 WAVs loaded
from `th09.dat`; 54 SFX IDs map to (buffer index, attenuation) pairs. BGM: a
background decoder streams `thbgm.dat` into a 16-chunk ring (`Pcm`/`PcmWriter`),
modelled after the original DirectSound streaming ring with loop points from
`bgm/thbgm.fmt`.

## Rendering

`render::gfx::Gfx` is a wgpu 30 renderer (pure Vulkan default, or pure OpenGL/EGL with the optional `gl` feature) using a 640×480 logical
frame, hardware texture sampling/alpha blending/additive blending, depth state,
viewport scissor, texture copy/readback, software text rasterization uploaded
via `ResCmd::Text`, and full rebuild of pipelines/textures after device loss.
The window blits the 640×480 frame scaled and centered (4:3 letterboxed in fullscreen; windowed mode fills its 1024×768 window) with linear filtering and ClampToEdge, matching the original smooth fullscreen scaling. Sprite textures use linear Repeat for tiling; batches whose UVs all lie inside [0,1] use the linear ClampToEdge sampler instead, preventing neighbour-texel bleed without shrinking UVs. On COSMIC, where floating windows are reported with tiled states and keep their first size (`cosmic-comp#3029`), the first fullscreen→windowed switch creates a fresh non-resizable 1024×768 window and reattaches the wgpu surface, so the new window's first size is the requested 4:3 one; later toggles reuse that window so COSMIC restores its user-moved position. Maximized windowed windows keep 4:3 letterboxing, while only unmaximized windowed mode fills its exact 1024×768 surface.

## ANM manager and title runtime

`core::spriteengine::SpriteEngine` owns 256 ANM file slots and 32 image surfaces.
Loading parses chained ANM entries and uploads each THTX (or a blank `@`
render target / external image) through `Recorder::create_anm_texture` /
`load_image`; `AnmRuntimeFile` builds cumulative sprites with the real surface
scale (`AnmLoadedSprite::scaleX/Y`) and pixel start offsets used by text strips.
Execution mirrors `AnmLoaded::ExecuteAnmIdxArray`, `SetInterruptArray` (only VMs
whose loaded sprite has a texture) and `ExecuteScriptArray`. Drawing emits
`Recorder::quad` for `DrawNoRotation` (round-to-even minus half pixel) and
`Draw2D` (x87-style `sin_cos_f`); text uses `DrawTextLeft`/`DrawTextCentered`
into the 512×256 `text.anm` render-target texture via `ResCmd::Text`.

`core::gamemanager::GameManager` carries the native runtime fields now
used by setup/gameplay translation: coordinate bounds (`-144,0` offset and
288x448 playfield), popup transforms, mode/flag checks, side score/gauge
operations, and the complete Story/Extra opponent list tables, Match entries,
parameter/mode tables with weighted selection, used-character skipping and
stat decile increments. `formats::score::PlayStatsRecord` exposes the PLST
unlock/stat helpers. `core::mainmenu::MainMenu` translates the title state machine: start menu,
Options, Key Config (side/device/focus/pad-button mapping), difficulty/mode
select, Story/Extra character select, Match character select (mode 0 and
mode 1/2/3 paths), stage select screen 16, 57 embedded help/card VMs, selected
sprite/help interrupts, config snapshot change detection and the title timing
helpers. It emits platform-neutral `TitleEvent`s (SE/music/surface load/volume/
fullscreen/audio/start-game/quit) that `app::frame` forwards to `Audio`,
`SpriteEngine` and the window; `GameManager` carries the chosen mode/
characters/stage/life settings to `core::gamemanager::gameplay::Gameplay`, which loads the
stage/player/enemy resources and starts the playable split-screen stage. The Music Room parses `sprt/musiccmt.txt`, renders track
rows into title01's `@` 512×512 blank entry strips, draws timed comment lines
through `text.anm` VMs 49..56 and streams selected tracks by basename through
the BGM mixer (pause/reset/fade included). The Replay browser uses
`AsciiText` glyphs from `ascii.anm` slot 1 to draw the 2×25 replay list and
selected replay/stage details over `replay00.png`; app preloads the 25 fixed
and 25 user replay files with the pure-Rust T9RP parser and hands parsed
replays to the title selector. Player Data Result rankings reuse the same
ASCII queue with per-difficulty score tables from `ScoreData`, an inactive
cursor over result-specific character order, and the 10-step unlock sequence.
The post-game Result name-entry and Replay save screens share a 6×16 alphabet
keyboard, insert the finished game's score into the descending score table,
emit `SaveScore`/`SaveReplay` events, and draw the replay-save slot list or
selected replay name over `replay00.png`.

## Current milestone behaviour

`app::frame` paces logic at 60 Hz (`Pacer`), polls host input (optionally ORed
with `TH09_INPUT`), updates input live/history state, runs `TitleScreen::update`,
applies its events, then draws the active title/selection screen through
`SpriteEngine` into the 640×480 frame. A `StartGame` event calls
`Gameplay::load`: it applies the `GameplaySetupThread` selection/rank setup,
loads `ascii.anm`, `text.anm`, the selected `worldNN.anm/.std`, `etama.anm`,
`enemy*.anm`, both `plXX.anm`/`plXX.sht/.ecl` resources and the dialogue
`.msg` files into a private `SpriteEngine`, parses `enemy.ecl`, and constructs
both players, etama/effect managers, enemy managers, CardAttack/ExAttack
controllers, `FrontFactory`/message runtime and stage script/camera state.
`core::gui::side` translates `FrontSide` HUD ownership: `AddedCallback` binds `front.anm` slot 10 and initializes status 7..17, stock 35..39, gauge 52..58, score 20..29, rank 40..46 and counter 47..51 VM groups; `OnUpdate` executes every group, derives spell/score/life/charge digits and colors from the live player ledger/runtime, animates `GameSideRuntime.value04` toward the real score, drives auxiliary overlay VMs through the side player ANM slot (side+5) for CardAttack front scripts, and updates meter/marker/timing/state VMs plus aux transition timers; `OnDraw` places each group via popup/player coordinates and renders `front.anm` VMs and the transition triangles. `core::stage::render` executes the world-ANM script for each `.std` quad VM and projects the stage objects/instances with the current background camera: object positions, per-quad widths/heights, VM scale/rotation/anchor/UV-scroll/color/blend state, camera billboard/oriented corner projection, per-z-level painter sorting, depth fog and ribbon camera-facing strips are rendered as textured `Recorder::quad` calls. `Gfx::do_quad` triangulates the native D3D strip order (TL, TR, BL, BR) and rect/image paths use matching corner order so sprite/HUD quads render without missing halves.
`core::gamemanager::gameplay` then drives the two split-screen viewports from
`PlayerRenderOrigin` (16,16) and (336,16), 288×448 each: `ReplayInputState`
feeds human P1 and the CPU pattern selector, players update shots/charge/
collisions/owner rewards/tails/death respawn, enemy managers run ECL and spawn
timelines, enemy ANM/bullet/host events route to enemy VMs, the side etama,
effect managers and card/ExAttack controllers, enemy damage/death rewards feed
player reward ledgers (which trigger card attacks, ExAttacks and shared reward
effects), and collision records drive same-frame player hits. Host effects are
emitted as sound requests consumed by `Audio`. Drawing renders the projected `.std`/world-ANM
stage background, player/enemy ANM VMs (with geometric fallbacks for missing
textures), player shots, Etama bullets/lasers, effect VMs plus flat/ring vertex
buffers, CardAttack spell-cut-in VMs and centered text, the real `FrontSide`
HUD from `front.anm`, the `FrontFactory` panels/markers/message dialogue and
ASCII stage/timer labels/overlay. Esc toggles pause with BGM pause/resume; Q
while paused returns to a freshly initialized title. `TH09_SHOT` captures that
framebuffer. Round/result transition flow, replay recording/save, Story/Extra
multi-stage progression, ending handoff and the pause/retry fresh-stage
restart handoffs are wired; network play is intentionally omitted
(local-only build).
