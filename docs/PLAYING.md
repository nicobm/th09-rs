# Playing th09-rs (initial milestone)

This repository contains **no game data**. You need your own legal Japanese
copy of the original Japanese v1.50a edition of **東方花映塚　～ Phantasmagoria of Flower View.**
with both required archives: `th09.dat` and `thbgm.dat`. The original `th09.exe` is never
required.

> **Status:** the binary loads your assets/config/score/BGM/SFX and runs the
> real-asset title screen: start menu, Options, Key Config, difficulty/mode
> select, Story/Extra character select, Match character/stage select, with
> BGM/SFX and menu VM animations. Confirming a game now enters the selected
> stage as a playable split-screen field with real projected `.std`/world-ANM
> backgrounds: both players move and shoot, enemy schedules/ECL/ANM scripts
> run, bullets/lasers/effects/card attacks and enemy death rewards are wired,
> the real `FrontSide` HUD (`front.anm` spell points/hearts/gauges/digits) is
> displayed, Esc pauses and Q while paused returns to the title. Stage intros
> play the real `FrontMessage` portraits/text (Z/Enter advances, Shift skips),
> the `FrontFactory` top panel/borders, enemy markers and BGM/stage labels are
> drawn, and CardAttack spell cut-ins use real `front.anm`/`text.anm` VMs. The
> Music Room, Replay browser and Player Data Result rankings are also playable,
> and finished games can save T9RP replays from the post-game result flow.
> Story/Extra multi-stage progression and the ending handoff now run from the
> main scene flow; the remaining scene commands 10/11/13 (pause/retry menu
> handoffs) are logged warnings.

## Install

```bash
cargo build --release --bin th09
./target/release/th09 verify "/path/to/TH09_folder_or_archive.zip"
./target/release/th09 install "/path/to/TH09_folder_or_archive.zip"
```

Check the installed build with `th09 --version`; it prints the SemVer package
version from `Cargo.toml` with a `v` prefix plus the embedded short git commit
(with `-dirty` for locally modified sources).

`install` validates and stages everything before touching the destination,
then writes:

- `~/.local/bin/th09` (or `$XDG_BIN_HOME/th09`)
- `~/.local/share/th09-rs/` (or `$XDG_DATA_HOME/th09-rs/`) with required
  `th09.dat` and `thbgm.dat`, optional `th09.cfg` / `score.dat` (existing
  saves are never overwritten), and `replay/`
- `~/.local/share/icons/hicolor/scalable/apps/th09-rs.svg`
- `~/.local/share/applications/th09-rs.desktop`

No `sudo` is required. File names match in any letter case. `.zip` archives are
scanned securely; path traversal, symlinks, duplicate entries, encrypted
entries and oversized files are rejected.

## Game files

| File | Required | Description |
| :--- | :--- | :--- |
| `th09.dat` | yes | PBGZ archive with ANM/ECL/STD/MSG/SHT, sprites, SE WAVs, MIDI, `bgm/thbgm.fmt` and version data |
| `thbgm.dat` | yes | ZWAV PCM BGM archive (19 tracks) |
| `th09.cfg` | no | 0xCC-byte original configuration; created/updated on exit |
| `score.dat` | no | Original score data; parsed but not yet rewritten by gameplay |

## Asset resolution (no launcher or chooser)

`th09` launches directly and resolves the game folder in this order:

1. `--assets <DIR>` (or `--assets=<DIR>`)
2. `TH09_ASSETS_DIR`
3. installed `$XDG_DATA_HOME/th09-rs` (default `~/.local/share/th09-rs`)
4. current working directory

Saves, logs and `replay/` live in the resolved game data directory. There is no
`port.cfg`, no custom key-remap settings menu and no update/network code.

## Controls (title screen and wired input pipeline)

| Action | Primary (WASD + JKLI) | Classic alternatives |
| :--- | :--- | :--- |
| Move | `W` / `A` / `S` / `D` | Arrow keys, Numpad `8`/`2`/`4`/`6` |
| Shoot / Confirm | `J` | `Z`, `Enter` |
| Bomb / Cancel | `K` | `X`, `Esc` |
| Focus | `L` | Left/Right Shift |
| Skip | `I` | Left/Right Ctrl |
| Pause / Menu | `Esc` | — |
| Enter | `Enter` | — |
| Reset | `R` | — |
| TH09 extra keys | `Q`, `S`, `P`/`Home`, `D` | same |
| Fullscreen | `F11` or `Alt+Enter` | — |

Every launch starts in borderless fullscreen. Toggling to windowed mode (F11,
Alt+Enter, or the Options screen) opens a 1024×768 window by default.

Title menu: Up/Down moves the cursor; Z/J/Enter confirms; X/K/Esc cancels.
Options and Key Config use Left/Right to change values/selections and write
changes to `th09.cfg` on exit. In Options, cancel jumps to the Quit row; press
cancel again to return to the main menu. Character select uses Left/Right
(or Up/Down) to change characters, hold Focus (L/Shift) with Left/Right to
change life settings, confirm with Z/J/Enter, and cancel to step back.
In the Music Room, Up/Down selects a track, Z/J/Enter plays it, Q pauses,
R restarts the selected track, Focus fades the music and cancel returns to the
title. In the Replay browser, arrows/directions move among 50 slots (Left/Right
jump columns), confirm opens the stage list for that replay, confirm again
starts replay handoff, and cancel steps back. Player Data (Result view) shows
the five difficulty rankings for the selected character; Left/Right cycles
unlocked characters and cancel returns to the title.
In a stage, WASD/arrows move P1, X/K bomb, Esc pauses/resumes, and Q while
paused returns to the title. Like the original, the default `Slow` charge type
uses Z/J as **tap to fire, hold to charge**, with L/Shift as focus; if you
prefer holding Z/J for continuous autofire, open Options → Key Config and
switch that side's Charge value from `Slow` to `Charge` (then L/Shift charges).
Main-menu Quit exits the application.

Gamepads: two Linux `/dev/input/js*` controllers are supported with an Xbox
layout (left stick + D-pad move, A shoot, B bomb, RB focus, X skip, Start
menu/pause). No `libudev` or external gamepad library is used.

## Developer switches (environment only)

| Variable | Effect |
| :--- | :--- |
| `TH09_DIR` | Game folder for tools/tests |
| `TH09_ASSETS_DIR` | Alternative to `--assets` |
| `TH09_FONT` | Font file used for game/boot text before the built-in CJK search list |
| `TH09_NO_AUDIO=1` | Do not open PulseAudio/PipeWire or decode BGM |
| `TH09_NO_GAMEPAD=1` | Do not scan `/dev/input/js*` |
| `TH09_SEED=<u16>` | Fix the RNG boot seed |
| `TH09_TURBO=<n>` | Run `n` logic frames per drawn frame without pacing |
| `TH09_INPUT=<script>` | Scripted debug input: semicolon-separated `FRAME[-END]:KEYS_HEX` entries added to the host poll on those logic frames (e.g. `10:20;12:20;22:1000` for Down Down Enter); disables save-on-exit while active |
| `TH09_SHOT=<frame>` | Render the current game frame at `<frame>` to `TH09_SHOT_PATH` (default `/tmp/th09_shot.png`) and exit; captures the app's own 640×480 framebuffer, not the desktop |
| `TH09_SHOT_PATH=<file>` | PNG output path for `TH09_SHOT` |
| `TH09_HEADLESS=1` | **Verification harness only:** create the Wayland window hidden (`visible(false)`, not fullscreen) so automated captures never cover the desktop. Do not use for interactive play/debugging. |
| `TH09_FAST_FRAMES=1` | **Verification harness only:** advance 60 Hz logic frames without real-time pacing; non-capture frames skip swapchain acquire/present and `TH09_SHOT` renders/captures the 640×480 frame offscreen. Do not use for interactive play/debugging. |
| `TH09_FAST_BOOT=1` | Accepted for harness compatibility; TH09 has no boot-delay stage. |
| `RUST_LOG=debug` | Verbose log (`th09.log` records warnings and errors) |

`tools/verify_gameplay.rs` sets `TH09_HEADLESS`, `TH09_FAST_FRAMES`,
`TH09_FAST_BOOT`, `TH09_SHOT`, `TH09_SHOT_PATH` and `TH09_INPUT` for its
automated cases. Normal launches omit all of these and keep the visible
fullscreen Wayland window. For a human playtest/debug session, always run the
normal visible game without `TH09_HEADLESS` or `TH09_FAST_FRAMES`.

Diagnostics: `th09.log` and `last_error.txt` are written to the game data
directory.

## Legal

Unofficial fan project, not affiliated with Team Shanghai Alice. Play only with
game files you legally own.
