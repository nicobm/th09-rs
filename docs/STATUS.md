# Status

Milestone M0 — **translation foundation** (current tree).

## Complete and tested

- [x] Cargo package `th09`, Edition 2024, `unsafe_code = "forbid"`,
      `clippy::unwrap_used`/`clippy::panic` denied, clean clippy.
- [x] Pure-Rust dependency set; no C/C++ libraries linked.
- [x] Wayland-only winit 0.30 window + CJK CSD title font selection.
- [x] Vulkan-only wgpu 30 renderer (640×480 logical target, scaled blit,
      texture upload/copy/capture, self-copy scratch, device-loss reupload,
      CPU text rasterizer).
- [x] Rootless XDG installer and headless CLI (`verify`, `install`,
      `--assets`, `--help`), directory + ZIP scanning, atomic writes, desktop
      entry + embedded SVG icon, 12 CLI tests.
- [x] `oxisound-pulse` producer/mixer (SoundIdx 0..53 table, 39 WAV buffers,
      54 voices, pan/volume dB rules, 16-chunk BGM streaming ring), WAV parser.
- [x] `th09.dat` PBGZ archive reader, encrypted header/file table, payload
      cipher table, LZSS codec, case-insensitive lookup.
- [x] `th09.cfg` 0xCC codec, defaults, validation, controller bindings.
- [x] T9RP replay parser/writer (header, payload, frame/FPS streams, user
      section, obfuscation, checksum, LZSS, RNG draw order).
- [x] `score.dat` parser/writer (TH9K, 400 HSCR records, LSNM, PLST, VRSM,
      LZSS, rolling XOR, checksum, block cipher, RNG-ordered chapters,
      table insertion).
- [x] `thbgm.fmt` records and `thbgm.dat` ZWAV header probe.
- [x] ANM v3 parser (entries, sprites, scripts, THTX formats 1–5) and
      `core::anmvm` 90-opcode VM with ZunTimer clocks, interpolation slots,
      interrupts, variable/RNG IDs 10010–10012, literal destination writes.
- [x] ECL container parser (`enemy.ecl`/`plXX.ecl`), instruction prefix,
      opcode-name table 1–187 and operand IDs.
- [x] STD parser + `core::background` 35-opcode script interpreter: camera
      vectors/FOV interpolation (linear, 6 easings, cubic Hermite), fog
      interpolation, clear color, labels/jumps, 5 camera motion modes, VM
      script events.
- [x] FrontMessage `.msg` table/instruction/string-XOR parser.
- [x] Input core: 3 `ReplayInputState` records with exact live/history sets,
      repeat/pressed/released quirks, TH09 input bits, joystick mapping, two
      Linux gamepads, WASD+JKLI + classic keyboard map.
- [x] RNG, ZunTimer (speed slow-mode + volatile 0x20 restore), priority chain,
      Float2/Float3/Angle/D3dColor, pinned `libm` fmath (incl. AMD rsqrt table).
- [x] Boot diagnostic screen loading assets/config/score/BGM/SFX and showing
      live input/pipeline state.
- [x] 85 unit tests + 12 CLI integration tests = 97 passing; clippy clean.

## Next milestones

1. **M1 — Title/menu + game manager setup:** title screen state machine,
   options/key config, result/music room scaffolding, `GameManager` dual-side
   states, stage setup/threads, `Supervisor` state machine, replay manager
   (`RecordInputAndFps`, `PlaybackInputAndFps`), score.dat save flow.
2. **M2 — ECL VM + stage/enemy runtime:** full 187-opcode `EclManager::RunEcl`
   dispatch, `EnemyManager` pools (128+1 per side), timelines, spawn/schedule,
   bullets/lasers/Etama controller, collision, effects.
3. **M3 — Player + PvP:** player movement/shots/options, SHT parser, charge
   attack, 27 ExAttack families, CardAttack, items, round/HUD state, rewards,
   pause/retry menus.
4. **M4 — Front HUD, dialogue, endings:** FrontSide/FrontManager rendering,
   24-opcode FrontMessage interpreter, spell cut-ins, result screens, endings,
   staff roll.
5. **M5 — Presentation & audio parity:** ANM manager draw batching for 3D/2D,
   `.std` object rendering, BGM fade/preload commands, MIDI mode
   (`midly`/`rustysynth` + SoundFont lookup), screenshots/offline verification,
   replay/score golden vectors against real data (when provided locally).
6. **M6 — Netplay:** DirectPlay-style lockstep/rollback-equivalent local/remote
   protocol if desired; keep zero networking by default per project rules.
