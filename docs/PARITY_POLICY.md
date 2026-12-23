# Parity policy

1. **Primary reference is N0zoM1z0/th09** (v1.50a exact reconstruction).
   Cirno-Labs/th09 is used to cross-check constants and behavior where useful.
   Any disagreement is investigated against the described target behavior; no
   heuristic "improvement" is silently applied.
2. **Formats are byte-exact.** Archive encryption/table decode, PBGZ header and
   file table, LZSS, payload cipher rows, `th09.cfg` 0xCC layout, `T9RP`
   header/payload/obfuscation/checksum, `score.dat` container/chapter order and
   roll/XOR/cipher, and `thbgm.fmt` records match the original algorithms,
   including RNG draw counts and order in savers.
3. **Quirks are preserved.** Examples already encoded:
   - `historyRepeat |= 1` and live `repeatOutput` cleared in
     `ReplayInputState::update_history`;
   - `ReadButtons` global keys outside the per-player layout;
   - Story/Extra shared live-word copy into side states;
   - ANM opcode 30 clears `stageVm0`, not `stageVm1`;
   - ANM opcode 88 reads bit 8 (`byteArgs[1]`), not bit 0;
   - ANM literal variable destinations write back into script bytes;
   - `.std` jump zeroes interpolation duration[0] and sets
     `compensateCameraJump`;
   - `.std` camera sway wrap periods 480 / 4800 / 2048.
4. **Deterministic core.** `core` has no window/GPU/audio/device dependencies;
   RNG, ZunTimer, input history, background script and ANM VM are pure state
   transitions testable headlessly. Transcendentals go through pinned `libm`
   (`core::fmath`) for cross-target reproducibility.
5. **No `unsafe`, no C/C++ libraries.** Lints deny `unsafe_code`, `unwrap` and
   `panic` in library code. Any FFI or native dependency is a regression.
6. **Truthful status.** No module is described as complete unless its
   translation and tests exist. The playable stage is documented with its
   translated flows (intro `FrontMessage` dialogue, `Gui` top panel/markers,
   CardAttack spell cut-ins, round/result transitions, replay recording/save,
   Story/Extra multi-stage progression, fresh-stage restart handoffs, ending
   handoff and per-side `GuiSide` HUD) but remains a Rust port without
   live-asset verification in every environment; `.std` backgrounds use the
   real projected world-ANM object/instance path.
7. **Tests without copyrighted data.** Unit/integration tests use synthetic
   in-memory fixtures that exercise the same byte layouts and edge cases; they
   never download or embed game assets. Pure-Rust codecs, crypto round trips,
   parser/writer round trips, VM execution, background script interpolation and
   installer security checks are covered.
8. **Clean build gates.** `cargo test`, `cargo clippy --all-targets -- -D
   warnings` and `cargo build --release --bin th09` must pass. Headless CLI
   commands must not open windows or write outside their XDG destinations.
