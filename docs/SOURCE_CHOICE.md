# Source choice: N0zoM1z0/th09 vs Cirno-Labs/th09

Both public Touhou 9 (v1.50a Japanese) C++ reconstructions were cloned and
reviewed before starting this port:

| Criterion | [N0zoM1z0/th09](https://github.com/N0zoM1z0/th09) | [Cirno-Labs/th09](https://github.com/Cirno-Labs/th09) |
| :--- | :--- | :--- |
| Goal | Function-by-function semantic reconstruction rebuilt with VC7.1 | Clean-room byte-matching decompilation rewritten into 2005-style C++ |
| Completeness (repo claim at review) | 1,084 / 1,084 canonical exact units; 1,036 / 1,037 authored functions exact; one 4-byte masked frontier in `Player::UpdateMovementAndOptions` | 1,105 / 1,119 identified game functions match (98.7%), 262 / 297 KB; 14 functions still differ in size/bytes |
| Runtime verification | Playable Windows link and reversed link match retail bit-for-bit on 300-frame Wine replay traces (`demorpy0.rpy` plus fixtures); native data/PI link checks | Function-level matching only; standalone EXE not byte-identical yet (97.92% whole file); parity comparison covers first archive demo for 600 frames |
| Source quality | 133 `.cpp`, 138 `.hpp`, 38 `.inl` consolidated per subsystem; semantic names, recovered protocols/contracts documented in `SEMANTIC_INDEX.md`, `ARCHITECTURE.md`, `PROJECT_GUIDE.md` | 39.5k lines in ~80 files; much code still uses placeholder names (`unk_*`, numbered funcs); architecture-oriented `src/{player,enemy,gamemanager,gui,...}.cpp` |
| Coverage of unique TH09 systems | Full semantic recovery: dual-side PvP, remote ECL contexts, ExAttack families, CardAttack, front message opcodes, netplay/DirectPlay (local-only Rust build omits network play), replay/scoredat codecs, all 35 STD ops, 187 ECL ops | Matching decomp has complete function coverage with good structure, but less semantic documentation and smaller source footprint; useful independent confirmation of formats, constants and input tables |
| Documentation | Dense but excellent: `docs/PROJECT_GUIDE.md`, `SEMANTIC_INDEX.md`, `SOURCE_MAP.md`, `KNOWLEDGE_BASE.md`, `RE_HANDOFF.md`, `ORACLES.md` | `README.md`, `docs/parity.md`, `docs/natural-link.md`, symbol CSV, tools submodule; focused on compiler matching workflow |
| License | MIT (individual adapted files carry GPL-3.0-only notices) | GPL-3.0-only |
| Local availability | Reviewed locally during kickoff (not committed) | Reviewed locally during kickoff (not committed) |

## Decision

**Use N0zoM1z0/th09 as the primary source of truth, and use Cirno-Labs/th09 as
a secondary cross-check.** Reasons:

1. **More complete and verified:** all canonical exact units pass, the lone
   frontier is 4 masked bytes, and the playable build is replay-bit-identical
   on the tested fixtures. Cirno's target EXE is still 97.92% identical overall
   and has 14 non-matching functions.
2. **Semantic source is a far better translation base:** subsystem files,
   recovered struct/protocol docs and named fields make a faithful Rust port
   much less error-prone than translating placeholder names from a matching
   decompilation. TH09-specific dual-side PvP and remote ECL semantics are
   already written down.
3. **Independent confirmation is valuable:** Cirno's clean-room implementation
   gives a second opinion on input polling (`ReadButtons`, `PlayerInput` layout,
   key repeat bit quirks), `score.dat` record layout and replay wire format.
   The N0zo tree itself references Cirno-Labs for several adapted owners, which
   validates using both.
4. **License compatibility:** N0zo is MIT (with GPL-3.0-only notices on adapted
   files); Cirno is GPL-3.0-only; this repo is GPL-3.0-only. No conflict.

We do **not** merge the two C++ trees. `th09-rs` translates directly from
N0zo's reconstruction, using Cirno as a review oracle where both agree or where
N0zo's comment flags an adaptation.
