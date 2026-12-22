# Agent instructions

## Language rule

- The only programming language allowed in this repository is **Rust**. Do not
  add Python, shell, JavaScript/TypeScript, Perl, Ruby or any other scripting or
  programming language—not even small helper, generator or CI scripts.
- All tools, tests, generators and automation (including `tools/bin/port-ledger.rs`)
  must be Rust binaries or Cargo targets. Markdown, TOML, CSV, TSV, JSON and SVG
  files are documentation/config/data, not additional source languages.
- Shell snippets in documentation are limited to `cargo` invocations; never
  check in `.py`, `.sh`, `.js`, `.ts`, etc. files.

## Source of truth

- C++ reference: [`N0zoM1z0/th09`](https://github.com/N0zoM1z0/th09) (primary,
  v1.50a semantic reconstruction); [`Cirno-Labs/th09`](https://github.com/Cirno-Labs/th09)
  is an independent cross-check oracle.
- This repository is a pure-Rust Wayland/Vulkan port of 東方花映塚　～ Phantasmagoria of Flower View. (TH09 v1.50a).
  Preserve its rules: Rust 2024, `#![forbid(unsafe_code)]`, `clippy::unwrap_used`
  and `clippy::panic` denied, no SDL/X11, no C/C++ game libraries.
- Compare behavior directly against the C++ reference. Do not invent or
  "improve" game behavior. Preserve byte-exact formats and documented quirks.
- Keep the existing architecture, naming and style (`formats -> core -> app`).
  Keep `core` platform-free and put host/GPU/audio effects behind typed events.
- Add or update tests for translated logic, formats, replay, ECL, RNG,
  collisions and edge cases. Tests must use synthetic/data-independent fixtures
  unless the user supplied real assets.

## Verification-only headless / fast-forward policy

- Normal development, live testing and interactive debugging must use the
  visible Wayland window exactly as a player does. Never set
  `TH09_HEADLESS` or `TH09_FAST_FRAMES` when a human is playing, watching the
  screen, inspecting a bug or debugging interactively; the user must be able to
  see and control the game window.
- `TH09_HEADLESS=1` and `TH09_FAST_FRAMES=1` exist **only** for automated
  Verification Ledger cases in `tools/verify_gameplay.rs` (scripted input,
  real-asset PNG captures and assertions). They create a hidden non-fullscreen
  window (`.with_visible(false)`, never `set_minimized(true)` as the primary
  mechanism) and advance logic without real-time 60 Hz waits while rendering
  only the capture frame offscreen.
- The normal launch without those variables must remain unchanged: visible
  fullscreen Wayland window and normal input. Do not use headless hooks for
  gameplay behavior or manual playtests.
- `verify_gameplay` writes `th09.cfg`, `score.dat`, logs or `replay/` only in a
  temporary sandbox linked/copied from the real assets; never mutate the
  user's asset folder during verification.

## Workflow

- Read this file and inspect neighboring code and docs before editing.
- Compare the relevant C++ file/function with its Rust equivalent first.
- Make focused changes consistent with local style and naming.
- Avoid long visual-debug loops: use the C++ reference, logs and tests to
  locate concrete differences; inspect captures only when verifying rendering/UI.
- Run before committing:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
cargo run --release --bin port-ledger -- --check
cargo run --release --bin verify-ledger -- --check
cargo run --release --example verify_gameplay -- /path/to/th09_assets
```

- If a local C++ reference checkout is available, also run:

```bash
cargo run --release --bin port-ledger -- --reference /path/to/N0zoM1z0/th09 --check
```

- Commit in English with a concise summary and technical description. Do not
  push.

## Translation ledger

Ledger files:

- `tools/port-ledger/ledger.tsv`: C++ module -> Rust target(s), status, notes.
- `tools/port-ledger/cxx-authored.csv`: authored byte-exact C++ functions/bytes.
- `tools/bin/port-ledger.rs`: Rust generator/validator.
- `docs/TRANSLATION_LEDGER.md`: methodology + generated module table.
- `README.md`: generated Translation Ledger summary section.

Status values:

- `verified`: implementation exists and at least one mapped Rust target has
  tests (`#[test]` or `#[cfg(test)]`).
- `ported`: implementation exists and is wired, without meeting `verified`.
- `partial`: implementation exists with a known approximation, replacement or
  incomplete fidelity detail; explain it in `notes`.
- `excluded`: debug/test/non-runtime C++ code intentionally omitted; target is
  `-`; explain it in `notes`.

Whenever a translation, refactor, test or parity change happens:

1. Update the matching row(s) in `tools/port-ledger/ledger.tsv`.
2. If C++ coverage changed, refresh `tools/port-ledger/cxx-authored.csv` from
   the reference ledgers (`config/matches.csv` joined with
   `config/function-origins.csv` and `config/functions.csv`; authored exact
   matches only).
3. Regenerate docs with `cargo run --release --bin port-ledger -- --write`.
4. Verify with `cargo run --release --bin port-ledger -- --check` (and
   `--reference <cxx-dir>` when available).
5. Never hand-edit generated blocks between `<!-- PORT-LEDGER:START/END -->` or
   `<!-- TRANSLATION-LEDGER:START/END -->`.
6. Do not inflate statuses. Coverage percentages measure translated C++ source
   coverage, not proof of full behavioral correctness.

A change is not finished until it compiles, `cargo test` and clippy pass,
`port-ledger --check` and `verify-ledger --check` pass, and the ledgers reflect
the real status of every module and scenario touched.

## Verification ledger

The complementary verification ledger tracks golden format/pipeline coverage,
required headless/live-asset scenarios and engineering guardrails:

- `tools/verify-ledger/formats.tsv`: required format/pipeline checks mapped to
  real Rust test functions.
- `tools/verify-ledger/scenarios.tsv`: required headless and live-asset
  scenarios mapped to tests or named example harness cases (`-` marks
  uncovered gaps).
- `tools/bin/verify-ledger.rs`: Rust generator/validator.
- `docs/VERIFICATION_LEDGER.md`: methodology and generated verification tables.
- `README.md`: generated **Verification Ledger** summary section.

All tooling must remain Rust-only (no Python, shell or other-language scripts).
When adding, renaming or removing tests, formats, harness cases or scenarios,
update the matching TSV row with the real evidence and run:

```bash
cargo run --release --bin verify-ledger -- --write
cargo run --release --bin verify-ledger -- --check
```

Do not mark a row covered from a test or case that does not exist and do not
invent coverage numbers; use `-` for honest documented gaps. Run `cargo test`,
clippy, release build and any available live-asset harness to prove the listed
evidence passes.
