# TH09 v1.50a on-disk formats

All constants below were checked against N0zoM1z0/th09's exact reconstruction
and cross-checked with Cirno-Labs/th09 where possible. Every parser/writer is
pure Rust in `src/formats` with no filesystem/unsafe.

## Archive `th09.dat` — PBGZ

- Magic `PBGZ` at +0, followed by a 12-byte header encrypted with the block
  cipher `(xor=0x1B, step=0x37, chunk=12, limit=0x400)`.
- Decrypted dwords: `entryCount = d0 - 123456`,
  `tableOffset = d1 - 345678`, `tableSize = d2 - 567891` (mod 2^32, signed
  validation `count > 0`, `tableOffset < fileSize`).
- From `tableOffset` to EOF: block cipher `(0x3E, 0x9B, chunk=0x80,
  limit=0x400)`, then LZSS decode with hint `tableSize`.
- File table: `count` records of NUL-terminated filename + u32 dataOffset +
  u32 decompressedSize (including the 4-byte cipher wrapper) + u32 fieldC.
  The next entry's offset (or `tableOffset` for the last) ends the compressed
  range. Lookup is case-insensitive, first table entry wins.
- Each member is LZSS-decompressed, then passed through `TryDecryptFromTable`:
  if bytes `[0..3] == [0x65, 0x64, 0x7A]` (signature `[0x85,0xA4,0xDA]`
  minus `[0x20,0x40,0x60]`), `key = byte[3]` selects one of 8 rows where
  `key == row.key - 0x10*(row_index+1)`; the remaining bytes are decrypted
  with that row's `(xor, step, chunk, limit)` and the 4-byte wrapper stripped.
- Cipher algorithm: `numUnencrypted = (size % chunk < chunk/4 ? size % chunk
  : 0) + (size & 1)`; each block decrypts first half from output odd/even
  reversed positions, then second half; key advances by `step` per byte;
  bytes past `limit` and the tail copy verbatim.

## `thbgm.fmt` / `thbgm.dat`

- `bgm/thbgm.fmt` inside `th09.dat`: 0x34-byte records until an empty name:
  `name[16]`, `startOffset` (u32, bytes), `preloadAllocSize` (u32),
  `introLength` (u32, bytes), `totalLength` (u32, bytes), `WAVEFORMATEX` (18
  bytes at +0x20). Loop start frame = `introLength / 4`; stored frames =
  `totalLength / 4` (16-bit stereo PCM, 44.1 kHz).
- `thbgm.dat` header probe (0x0C bytes): magic `ZWAV` (`0x5641575A`), version
  `1`, game format `0x900`. Missing file -> config defaults to MIDI mode;
  present -> WAV mode 1.

## `th09.cfg` — `GameConfiguration` (0xCC bytes, packed)

| Offset | Field |
| ---: | :--- |
| 0x00 | 6 × `ControllerBinding` (0x12 bytes each = 9 u16 words: 3 primary then 3 secondary) |
| 0x6C | `unknown_006C[0x38]` preserved verbatim |
| 0xA4 | `version` u32 = `0x90003` |
| 0xA8/0xAA | `padXAxis` / `padYAxis` u16 (default 600) |
| 0xAC/0xAD | `valueAC` (<3) / `valueAD` (<2) |
| 0xAE | `musicMode` (0 off, 1 WAV, 2 MIDI) |
| 0xAF | `playSounds`/`valueAF` (<2) |
| 0xB0 | `difficulty` (<6) |
| 0xB1 | `windowed` (<2) |
| 0xB2/0xB3 | `valueB2` (<3) / `valueB3` (<3) |
| 0xB4 | `sideFocusMode[2]` (0 normal, 1 shot-to-focus charge) |
| 0xB6..0xB9 | `valueB6`, `valueB7`, `valueB8`, `valueB9` (B7/B8 input devices: 0 pad1, 1 pad2, 2 kb full, 3 kb left, 4 kb right) |
| 0xBA/0xBB | `musicVolume` (100) / `sfxVolume` (80) |
| 0xBC | `unknown_00BC[0x0C]` preserved |
| 0xC8 | `options` u32 |

Defaults: `version=0x90003`, axes 600, music 1, sounds 1, difficulty 1,
`valueB3=2`, `valueB8=1`, `valueB9=2`, volumes 100/80; bindings copy default
ReplayInputState keyCodes `[0,1,2,4,-1,-1,-1,-1,3; 0x5A,0x58,0x10,0x1B,0x26,
0x28,0x25,0x27,0x11; 0x2C,0x2D,0x2A,1,0xC8,0xD0,0xCB,0xCD,0x1D]` for both
primary and secondary groups. Validation matches `LoadConfig`; invalid file
falls back to defaults + BGM probe.

## Replay — T9RP (v1.50a, format version 2)

- Header 0xC0 bytes: `magic=0x50523954 ("T9RP")`, `version=2`, `value06=0`,
  `value07` (1 on save), `unknown008[4]`, `fileSize` at 0x0C, `checksum` at
  0x10, `unknown14` at 0x14, `obfuscationKey` at 0x15, `unknown16[2]`,
  `compressedSize` at 0x18, `decompressedSize` at 0x1C,
  `frameOffset[3][10]` at 0x20, `fpsOffset[10]` at 0x98.
- On disk, bytes from 0x18 through `fileSize` are obfuscated by adding a key
  starting at `obfuscationKey` and advancing +7; `fileSize = 0xC0 +
  compressedSize`. Checksum base `0x3F000318` sums bytes `[0x15..fileSize]`.
- From 0xC0: LZSS stream decompressing to a 0x12C-byte `ReplayPayload` plus
  frame/FPS data. Payload fields: `randomPayloadByte`, `value0C1=0x61`,
  `value0C2=0x150`, `playTime[10]`, `playerName[9]`, `difficulty` at 0x17,
  `unknown0D8[4]`, embedded 0xCC `GameConfiguration` at payload+0x1C,
  `unknown1A8[0x28]`, `value1D0` (=30), `value1D4` (exe size), `value1D8`
  (exe checksum), `exeVersion[6]` at payload+0x11C ("0150a"), unknowns and
  mode/life/aux bytes through payload+0x12C.
- `frameStart[stream][stage]` sections each begin with a 0x20-byte
  `ReplayFrameDataStartView` (`value00`, `stageSeed`, character/selector/
  runtime/stage bytes, `selectedParameter`, `value0C`, unknowns, `value10`,
  unknown tail) followed by u16 input words; fps streams are raw bytes (one per
  30 frames). Trailing `USER` section after `fileSize` is preserved.
- Save RNG draws in order: obfuscation key `u16_mod(0x80)+0x40`, payload
  random byte `u16_mod(0x100)`, `unknown14 = u16_mod(0x100)`.

## `score.dat`

- Outer block cipher `(0x3A, 0xCD, chunk=0x100, limit=0xC00)`.
- Header 0x18: byte0 unknown, byte1 `rngValue1`, u16 checksum at 2, u16
  version=4 at 4, byte6 `rngValue2`, byte7 unknown, u32 `headerSize=0x18`,
  u32 `totalSize` (uncompressed), u32 `decompressedPayloadSize`, u32
  `compressedSize`.
- Rolling XOR over bytes 2..end: key = rotl3(key) then `byte ^= key`,
  `key += previous encrypted byte` (seeded from byte1); checksum sums
  decrypted bytes 4..end.
- Payload from 0x18 is LZSS. Chapters are scanned by 12-byte headers
  (`magic`, u16 `chapterSize`, u16 copy, u8 version, marker, 2 unknown):
  - `TH9K` (0x0C bytes, version 1, mandatory marker);
  - 400 × `HSCR` 0x2C-byte title records (`version=2`): score u32 at +0x0C,
    float at +0x10, category0/category1/rank at 0x14/15/16, name[9] at 0x18,
    date[5] at 0x21, `scoreDigit` i8 at 0x2B; table `[16][5][5]`;
  - `LSNM` 0x18 bytes (version 1, name[9] at 0x0C);
  - `PLST` 0x1FC bytes (version 3): total/game time u32[4] each, BGM unlock
    [32], character unlock [3][16], stats [16][6] i32;
  - `VRSM` 0x1C bytes (version 1, `"0150a"`, exe size/checksum).
- Save order: TH9K first; then HSCR/LSNM/PLST in order chosen by
  `GetRandomU32InRange(3)` until all pending bits clear; VRSM last. LZSS;
  draw rngValue1/rngValue2 via `u16_mod(0x100)`; checksum; rolling XOR; encrypt.

## ANM v3

- Entry header 0x40: sprite/script counts at +0/+4, width/height +0x0C/+0x10,
  name offset +0x1C, version +0x28 (=3), `hasData` byte +0x2C, texture offset
  +0x30, next entry offset +0x38 (0 ends chain). Sprite and script offset
  tables follow at 0x40; sprites are 0x14 bytes (`id`, x, y, w, h floats);
  scripts are 8-byte (`id`, byte offset), length bounded by next script,
  texture or next entry.
- THTX at texture offset: magic `THTX`, u16 0, u16 format, u16 width, u16
  height, u32 size, pixels at +0x10. Formats 1 A8R8G8B8, 2 A1R5G5B5, 3 R5G6B5,
  4 R8G8B8, 5 A4R4G4B4.
- Instructions: i16 opcode, u16 size (header+args), i16 time, u16 varMask,
  then up to 8 u32 args (int/float bits). Jump offsets are script-relative.

## ECL (`enemy.ecl`, `plXX.ecl`)

- Header: u32 `version=0x900`, i16 `secondaryTableCount`, i16
  `subroutineCount`, then that many u32 primary subroutine offsets, followed
  immediately by `secondaryTableCount` u32 secondary offsets (file-relative).
- Instruction prefix 0x0C: i32 `time`, i16 `opcode`, u16 `nextOffset`
  (signed stride to next instruction), u8 unknown, u8 `difficultyMask`,
  u16 `parameterMask`, then 32-bit wire arguments. Opcodes 1..187 (20
  unhandled default slots); variable operand selectors `0x2710..0x2775`.

## STD stage background (`worldNN.std`)

- 0x490-byte header: i16 objectCount, i16 quadCount, i32
  objectInstancesOffset, i32 scriptOffset, i32 unknown, stageName[128] at
  0x10, songNames[4][128] at 0x90, songPaths[4][128] at 0x290.
- At 0x490: objectCount u32 offsets to 0x38-byte objects (id i16, zLevel i8,
  flags u8, pos, size, first 0x1C quad), followed by variable quads until
  type < 0. Quad type 0 = 0x1C sprite quad; type 1 = 0x24 ribbon quad.
- Instances: 0x10-byte records (objectId i16, reserved u16, pos Float3) from
  `objectInstancesOffset` to `scriptOffset`.
- Script: 0x14-byte records (`frame` i32, `opcode` i16, `size` i16, args[3]),
  terminated by `frame == -1`. Opcodes 0..34 documented in
  `core::background`.

## FrontMessage (`plXX.msg`, `plXX_match.msg`)

- i32 entry count, then count × 8-byte entries (`offset` u32, `weight` i32).
- Instruction at a file offset: u16 time, u8 opcode, u8 argSize, args follow;
  next instruction at `off + 4 + argSize`. Opcodes 0x00..0x1C (0 end, 1
  portrait scripts, 2 portrait sprite, 3 draw text, 4 wait, 5 interrupt,
  7 music, 8 intro graphic, 9/12 fade, 0x0B stage transition, 0x0D
  skippable, 0x0E screen fade, 0x0F/0x11 portraits, 0x10 next text line,
  0x12 text box, 0x17 player state, 0x18 secondary timer, 0x19 front side
  scripts, 0x1A text color, 0x1C stage label).
- Strings are XOR-obfuscated Shift-JIS: key starts 0x77; step starts 7 and
  increments by 0x10 each byte; decoded NUL ends the string.
