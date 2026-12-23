# Status

> Historical milestone notes from the translation slices. Current module names
> follow the Cirno-aligned `core` layout (`spriteengine`/`sprite`,
> `mainmenu`, `gamemanager`, `ecl`, `enemy`, `bullet`, `spellcard`, `effect`,
> `exattack`, `gui`, `ascii`, `stage`, `replay`, etc.); the generated
> Translation and Verification ledgers are the authoritative coverage/status
> summary. The app routes Story/Extra next stages, the ending scene and the
> pause/retry fresh-stage scene commands from the supervisor state machine.

Milestone M0/M1/M2/M3 foundation — title menus/selection and a playable first-stage gameplay vertical slice (current tree).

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
      54 voices, pan/volume dB rules, 16-chunk BGM streaming ring) with the
      game title as PulseAudio/PipeWire client name, WAV parser.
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
- [x] ECL container parser (`enemy.ecl`/`plXX.ecl`) with corrected on-disk
      layout (subroutine count then timeline count; timeline data offsets
      precede code subroutine offsets), instruction prefix, opcode-name table
      1–187 and operand IDs.
- [x] `core::ecl_vm`: `EclManager::RunEcl` timing loop, instruction time/
      difficulty-mask gating, EclManager::InitializeSubroutine calls, control/
      arithmetic opcodes 1–53 (SET/JUMP/JUMP_DEC, int/float assignment and
      arithmetic with wrapping/signed division, random sign, sin/cos/angle/
      polar/distance/normalize, interpolation apply/install, 12 comparisons,
      CALL/RETURN call-stack contexts and pending subroutine entry), operand
      read/write helpers with script-image literal writeback, EclFile
      set_arg_u32, and post-dispatch interpolation slot ticking/easing/
      position-velocity extraction.
- [x] `core::ecl_vm` movement/ANM family opcodes 54–82: main/alternate
      ANM script events, primary script sequence/assignment fields, extra ANM
      script/clear events, special ANM, SET_POSITION + movement-bound clamp,
      MOVE_TO relative motion, direction/speed, polar/aimed/random-bound
      movement, orbit setup, movement bounds, hitboxes, interaction flag
      set/disable/enable masks and minimum player distance; EclRuntime movement
      fields/radius/timer/bounds/hitboxes/ANM fields and queued EclAnmEvent.
- [x] `core::enemy_timeline`: `EnemyScheduleRuntime::Run` timeline runtime with
      file-backed 8-byte instruction headers, time/instruction-mask gating,
      200-frame/arbitrary delay timer, timeline advance by live size byte,
      completion sentinel reset, spawn opcodes 0/1/2/3/4/5/11/12/15/17
      (fixed/random-range/playfield positions, mirrored flag, drop counts,
      movement flag), remote pending-subroutine/active-wait opcodes 8/10,
      event wait/signal opcodes 13/14 and mode0-done flag 16; spawn requests
      emitted through `EnemyTimelineHost` with remote/event slots.
- [x] `core::enemy_manager`: 128-slot enemy pool + spawn template defaults,
      `SpawnEnemyRecord` (timeline path: mirror bit/X negation, no variable
      copy, life pre-run), `SpawnEnemy` (optional 0x78-byte initial-context
      bank copy, life reapply, score/maxLife/phaseStartingLife), drop counts,
      movement flag, ECL initial-frame execution/failure handling,
      `ResetForGameplayCleanup`, timeline-host spawn consumption and typed
      spawn failure reporting.
- [x] Enemy motion/facing update slice: `previousPosition`/`alternateVelocity`
      runtime fields; `Enemy::clamp_position_to_movement_bounds`,
      `integrate_motion` (displacement, mirror X, interaction-triggered
      alternate velocity), world-position refresh, post-ECL movement modes
      3/1/2 (orbit, polar velocity, interpolated easing 1–6 with mirror,
      timer decrement and snap/clear), and facing ANM selection
      (idle/move left/move right with initial/from-left/from-right idle and
      alternate-bank script event).
- [x] ECL bullet/laser opcode family 96–123 (+ death ANM, clear laser
      slots, manager protocol): `core::bullet::BulletSpawnDescriptor`,
      `BulletTransformRecord[18]`, `Laser` runtime state, `EclBulletEvent`
      spawn/clear/protocol queue; packed shot instruction dispatch with
      operand-mask resolution/aimMode; deferred 0x2C raw instruction copy;
      shoot interval/delayed RNG, shoot offset, bullet transforms, bullet
      sounds, SHOOT_NOW; laser create/aim/rotate/angle/position/cap/start
      length/offsets/active test/cancel/clear controls and descriptor fields.
- [x] ECL state/late opcode families: boss selection/remote-slot events and
      marker interrupts/positions, attached spell effect distance/count,
      draw group, positioned sound, death mode/callback, life/boss timer/life
      and timer callbacks, subroutine slots and immediate slot call, child ECL
      blocks with context bank copy, effect spawn/velocity events, item drop
      type/counts, ANM rotation enable, add time via ZunTimer, background
      script label, GameManager value380 wrapping add, ANM interrupt events,
      call stack disable, bullet rank influence, timeout/special interaction,
      trail packet/angle strip event, damage reduction timer, bullet cleanup
      events, main ANM rotation, polar-to-cartesian alt, random horizontal
      angle, timer pause/no-damage-during-stop, timeline spawn suppression,
      phase starting life, extra ANM fixed offset, side category and owner
      trigger event, secondary flag 4000, and move-random-biased (178);
      EclHostEvent/EclAnmEvent requests and runtime fields for all of these.
- [x] `EnemyManager` schedule integration: 256-entry subroutine/timeline
      schedule table generation from ECL timeline count (side 0), initial
      timeline selection with 200-frame delay and special-attack threshold,
      active-timeline execution with spawn consumption into the real 128-slot
      pool, and next-schedule fetch with high-bit mirror flag/timer reset.
- [x] RunEcl post-ECL callbacks wired into `EclRuntime`: movement-bound clamp,
      IntegrateMotion, world-position refresh, orbit/polar/interpolated
      movement modes, facing ANM selection, and shoot-interval timer tick with
      pending 0x2C shot instruction decoding/dispatch into bullet events;
      `Enemy` movement/facing methods now delegate to the shared runtime.
- [x] ECL ExInstruction table dispatch (opcodes 136/137): all 12 callback
      slots translated into typed host events (ex-attack spawn types 1/7/8/9/
      10/11/12/22/0x17/0x18 with side/position/parameter point, both-side
      flag bit0 + time-stop sound, bullet reset-for-time-stop + sound),
      side-index runtime field populated by EnemyManager spawns and repeating
      per-frame callback invocation after dispatch when enemy life > 0.
- [x] ECL remote/spawn opcode family 86–95: `EclVariableBanks` compact
      0x78-byte context-bank snapshot, `EclRemoteHost` bridge and
      `run_ecl_with_remote`, remote int/float resolution with existence and
      operand re-read semantics, remote CALL and pending-subroutine
      scheduling, spawn-enemy-at-position/relative packets (position mask
      resolution, reversed score/drop/life read order, local-position
      relative add, opposing-ECL flag and initial-variable banks) as
      `SpawnEnemyRequest` events, and KillAllNonBossEnemies(8000,0) event.
- [x] `EnemyManager::update` core simulation slice: schedule update gate,
      side-flag draw-only gating by side category, active/normal/special/
      reward counters, special-attack timer branch (effect event + primary
      bullet descriptor event + deactivation), pause/boss-timer handling,
      per-enemy ECL/frame, motion clamp/integrate/world position, trail sample
      history shift, force/life death state machine with modes 0/1/2/3,
      AddScore, death effect events, bullet-rank reset/death callback
      subroutine/bullet descriptor restore, damage flash/boss/damage timers,
      priority/first-active/draw-group heads and frame timer tick; player
      damage/collision/ANM script execution/reward callbacks remain host-layer.
- [x] `formats::sht`: `plXX.sht` parser: 0x42C header (hurtbox/graze/item
      sizes, normal/focused axis speeds and sin(pi/4)-derived diagonals,
      charge rate/shot duration, three Shift-JIS mode paths), per-power-level
      descriptor offsets and 0x38-byte descriptors including the real 4-byte
      `fireInterval = -1` terminator, callback indices and bounds checks.
      Real v1.50a archive verifies 16 files / 35 power levels / 501 descriptors.
- [x] Player callback tables: `PlayerPositionCallback*` (within-range, types
      1/2/10 cone, 4/8 side-circle capsule, 6/7/14/15 predicates, 9 ring lobes
      and 11 pentagon orientation) with explicit `PlayerRangeSource`; enemy
      special-attack callbacks 30408 (default/2/4 random + timer ramp, 120
      cutoff and timer tick).
- [x] `core::ex_attack`: ExAttackController pool of 256+1 records,
      per-character base-limit/difficulty scale tables, Spawn/parameterized
      spawn slot/limit checks + sound, update slot scan/draw lists/active
      counters, release/reset callbacks, typed events for bullet patterns,
      opposing-ECL enemy/effect/ANM/sound/draw/conversion requests;
      ExAttackInterpolate2D; init/update/draw callbacks for all 27 templates:
      common/Bezier/explosion types 0/1/2/13/15/25/26, trail types 3/4 with
      nested type-4 spawn, vector trails 5/10, rotating bullet emitters
      6/7/8/9/11/12, fan type 14/22 with vertex/diffuse draw, scalar16/23,
      type17 variants, type18/24 reflected trails, ring types 19/21 with UV/
      history updates + textured-fan draw and bullet-conversion request
      boundaries, and type20 spawner.
- [x] `core::effect`: EffectManager runtime — dynamic primary/secondary
      pools with native scan rotation and fixed slots, all 38 template rows
      with VM script allocation, 15 initialize callbacks (random-axes Hermite
      paths, ring/fan/type16/17/29/30/31/32/34/35/37 resources, oriented
      offset, type27/36 strips), 22 update callbacks (random-axes delay/Hermite
      and bullet spawning, enemy-trail spawn requests, FromVm/follow-player,
      radial/double-fan growth, Type34 width/jitter, Type35 player shots),
      17 draw callbacks (ring/radial/aperture/double/type16/type27/29/31/32/
      34/36/37 vertex generation and typed draw events), draw-group linked
      lists, suppression/VM-liveness termination, reset/release and effect
      spawn/sound/enemy/draw bridge events.
- [x] `core::etama`: EtamaController dual-side bullet/laser runtime —
      initialized slide/primary/secondary/laser pools (175+1, 360+1, 536
      linear scan, 48 lasers), `AddedCallback` 23-row sprite-template builder
      and collision-size/draw-bucket metadata, all 9 aim modes with RNG
      angle/speed selection and count2 speed interpolation, spawn sounds and
      suppression (immunity/SPAWN_NORMAL bypass), 18-record transform program
      interpreter (decelerate/vector+polar acceleration/relative+absolute+
      aimed direction changes/bounce/wrap/wait/cull-delay/sprite/sound/
      despawn/child pattern), full `OnUpdate` state machine with spawn
      animations, offscreen culling, graze/cancel/collision query integration,
      laser lifecycle/alpha fade/collision records, and `OnDraw`
      laser/bullet VM preparation.
- [x] `core::card_attack`: per-side CardAttack state with 9-row callback
      table, primary/secondary StartAttack dispatch (500 ex-gauge drain,
      category-3 gates/force kill, header counters 7C/80/8C/90/94, store'
      0x2B8 spawn packets, presentation scripts/sprites/digits, transition
      bits/background transitions and front aux script events), OnUpdate
      presentation text/cadence, 192-frame/category-3 expiry, end callbacks,
      destroy cleanup and draw VM transforms.
- [x] `core::player` foundation:
      - `PlayerState` initialization (AddedCallback tables/life settings/
        difficulty phase, AddedState position/collision pool/shots/movement
        multipliers/history/owner reset).
      - `UpdateMovementAndOptions`: diagonal input precedence, focus mode
        (config bit vs auxiliary2A), focus fixed-slot effect events,
        focused/normal axis+diagonal speeds, directional animation script
        transitions, framerate-scaled velocity, playfield clamp, collision/
        graze/item bounds, option callback events/timers and position history.
      - `UpdateShots` / `SpawnShots` / `InitializeShot`: 128-shot pool, SHT
        power-level descriptor traversal, spawn callbacks 1–7 (transition shot,
        angle-only, half-speed, fixed-slot effect, inactive-slot gate, fixed
        position, tracking aim), update callbacks 1–7 (homing/accelerating,
        transition trail/region spawn, angle retarget, bounce/region spawn,
        stop, rotate pairs), draw-state preparation callbacks 1/2, shot hit
        state/collision callbacks, shot script/sound events.
      - `UpdateChargeAttack`: press/hold/release modes 0/1, retry/cooldown
        timers, charge meter/shot duration/auto-release, min-hold sound/meter
        events, tiered CardAttack requests (100/200/300 cost) and
        ConfigureState3Effect13/14/15 regions/effects.
      - Collision pool (512 + sentinel): create rect/circle types 0/1/2/4,
        delay/lifetime/growth/expiry/recycling/compaction, sentinel linking;
        query records (box/laser/circle) and FindCollision/FindCollisionAtPlayer;
        item-box/circle/laser/item-collection tests; `CalcDamageToEnemy` shot
        and timed-region damage with hit caps/secondary accumulation and shot-4
        ring explosion.
      - Owner reward ledger (`ApplyReward`): score rounding/cap/card-attack
        thresholds at 100k/300k/500k, score popup cadence/colors, difficulty
        value scaling, spawn/meter loops with shared reward-effect packets,
        timer20/timer14/maxValue tracking and all 16 reward-callback attack
        tables emitted as `SpawnExAttack` events.
      - Reward tail states: SpawnRewardTailState, UpdateBeforeState collection
        for respawn/opponent-burst/combo-400/bonus-70000, rank/difficulty burst
        effects, targetOverride tracking and tail draw VM preparation.
      - Bullet/graze collision: region kind/geometry filtering, type 2/3 bullet
        cancellation reward packet/AddRespawnResource/sound/score/ApplyReward,
        graze 60px expansion and hit-counter increments.
      - Lifecycle: TransitionSpecial, UpdateCommon state-3/timer blink/color,
        CheckState4 respawn motion/clamp/regions, EnterDeathState (regular and
        character-8 tiered rescue, low-life warning, owner/header/rank reset),
        UpdatePlayerBombState, UpdateStageC query death and StageD tracking
        reset; player pattern config table + ResolvePatternOffset and OnUpdate
        orchestration (schedule gate, bomb, movement, main script event, shots,
        owner frame counter, front-clear timing, charge, stage C/D, owner timer
        update, query clear).
      - Pattern selector AI (`PlayerUpdateSelectorState`): gameplay input
        clearing (keeping key map), opening/secondary timer thresholds and
        Extra-mode timing digits events, protocol value, distance threshold
        crossing/release, cell grid (12 rows) with per-player mutable grid,
        retry cooldown/3 collision probes, full-row search, alternate bit
        retry, pressure press/release synthesis, 71-pattern flags/alternates
        table, recent pattern flag/pattern histories, target selection from
        targetOverride/priority enemy/first active enemy with mirrored flip and
        right/left/vertical direction synthesis (including the original
        selected-pattern probe asymmetry), category-3/active-region attack
        pulses and timer00 tick. OnUpdate now invokes it for selector > 0.
- [x] `core::ecl_runtime`: EclContext/EclInterpolationSlot/EclRuntime state,
      EclManager::InitializeSubroutine, ResolveInt/ResolveFloat over all
      operand IDs (local/enemy/call/extra/shared banks, positions, movement,
      callbacks, random operands, angle/distance to player, opposing player
      state, difficulty/rank), int/float lvalue resolvers with mask gate,
      Linear/Hermite interpolation callbacks and the 8-entry callback table.
- [x] STD parser + `core::background` 35-opcode script interpreter: camera
      vectors/FOV interpolation (linear, 6 easings, cubic Hermite), fog
      interpolation, clear color, labels/jumps, 5 camera motion modes, VM
      script events.
- [x] FrontMessage `.msg` table/instruction/string-XOR parser.
- [x] `core::front_message::FrontMessageRuntime`: Setup/Reset/
      SetupRandomForSide weighted message selection, two line buffers and
      text/portrait VM state, 24-opcode Update interpreter (END, text lines,
      wait/skip/confirm input, portrait focus/scripts/sprites/interrupts,
      text color/reset, music/stop/fade, intro graphic, result bonus, screen
      fade, skippable/visible flags, secondary timer, front-side script 67,
      pending stage label, stage transition), typed FrontMessageEvent queue.
- [x] Input core: 3 `ReplayInputState` records with exact live/history sets,
      repeat/pressed/released quirks, TH09 input bits, joystick mapping, two
      Linux gamepads, WASD+JKLI + classic keyboard map.
- [x] RNG, ZunTimer (speed slow-mode + volatile 0x20 restore), priority chain,
      Float2/Float3/Angle/D3dColor, pinned `libm` fmath (incl. AMD rsqrt table).
- [x] `AnmManager` runtime: slot loading (`text.anm`, `title01.anm`,
      `resulttext.anm`), THTX/empty-`@`/external-image textures, loaded sprite
      scaling, script-array execution/interrupt dispatch, `DrawNoRotation` and
      `Draw2D` quads with frndint half-pixel rounding, and `DrawTextLeft` /
      `DrawTextCentered` strip rendering through `Raster`.
- [x] `GameManagerState` runtime core: reset/coordinate bounds, popup
      coordinate transforms, playfield bounds test, mode/flag helpers,
      side `AddScore`, saturating EX gauge subtract, full 14 opponent lists +
      17-entry match table + 225-entry parameter table + 80-entry mode/color
      table, Story/Extra weighted opponent selection with used-character
      skipping/stat increments/variant parameters and Match selector
      -1/-2/direct paths; PlayStats unlock/stat helpers.
- [x] `TitleScreen` start menu (all 223 title VMs, help text, selected/locked
      animations, BGM/SE events, quit flow) and Options subscreen (starting
      lives, color depth, BGM mode, BGM/SFX volume with live mixer gain,
      fullscreen/windowed, reset defaults, key-config navigation stub, back/quit,
      `configSnapshot` change detection).
- [x] `TitleScreen` selection flow: difficulty select (Story/Extra/Match),
      match-mode select, Story/Extra character select, Match mode-0 and
      mode-1/2/3 dual character select, and stage select (screen 16), with
      unlock-row gating, action/position/color interpolation, life-setting
      selectors and `GameManagerState` handoff on start.
- [x] Key Config subscreen: P1/P2 side toggle, device assignment with conflict
      rules, Slow/Charge focus mode, pad-button capture with duplicate swap,
      reset defaults, `th09.cfg` commit and return to Options.
- [x] `core::ascii::AsciiManager`: screen-space byte text queue with glyph
      sprites from `ascii.anm`, per-string color/scale, newline/space advance,
      top-left DrawNoRotation rounding, format-text helper, scale/space/alpha
      setters, boss-marker VMs/states, two-bank rolling score popups with
      movement/timer/expiry and distance-alpha glyph draws, PauseMenu and
      AsciiMenuState4/5 state machines with sprite script updates, sound /
      resume / supervisor-state / cleanup events, and native low/high-priority
      draw pass wired into gameplay pause, quit, game-over continue/retry and
      title/result ASCII screens.
- [x] Replay browser subscreen: app scans fixed `replay/th9_NN.rpy` and user
      `replay/th9_ud????.rpy` files through `formats::replay::Replay`, fills 50
      slots, and translates init/list/stage-select states, 2×25 layout, 13px
      row stepping, selected replay info/stage list, pause/cancel/confirm and
      `replay00.png` surface. Replay start sets `GameManagerState` flags/mode/
      selectors/stage/path/replay difficulty override and emits StartGame.
- [x] Player Data / Result view subscreen: result00.png surface, interrupt 16,
      inactive cursor selection over the 14-character result order, 10-step
      unlock-code state machine (D×3, S×4, Q, Reset×2) updating `play_stats`
      unlocks, 5-difficulty score tables drawn through `AsciiManager` with
      fade alpha/colors/9-digit scores and character-bank switching.
- [x] Post-game Result name entry (screen 14): stop-audio/result00 surface,
      score-table insertion by descending score, 6×16 alphabet keyboard with
      gap/space/confirm keys and cursor wrap rules, per-character editing,
      backspace, Confirm emits encoded `score.dat` save and records last name,
      then transitions to Replay save; match mode redirects straight there.
- [x] Replay save subscreen (screen 15): replay00 surface and Yes/No prompt,
      fixed-slot reload/25-row list, vertical slot selection, overwrite
      confirmation for occupied slots, slide animation, 6×16 replay-name
      keyboard, cancel/backspace, save request event with `replay/th9_NN.rpy`
      path and last-name update; gameplay records frames through the replay
      manager and the app writes the encoded T9RP image on save.
- [x] Music Room subscreen: parses `sprt/musiccmt.txt`, builds the 159+ track
      VMs/text strips, unlock-aware list visibility with scrolling, timed song
      comments/warnings via `embeddedVms[49..56]`, track playback/pause/reset/
      20-second fade, `music00.png` surface and DrawMusicRoom selected-row draw.
- [x] Playable first-stage gameplay vertical slice (`core::gameplay` +
      app integration): `Gameplay::load` applies `GameplaySetupThread`
      selection/rank setup and loads real `worldNN.anm/.std`, `plXX.anm/.sht/
      .ecl`, `enemy*.anm`, `enemy.ecl`, `etama.anm`, `text.anm`, `front.anm`
      and `ascii.anm`; both
      split-screen sides (16,16 and 336,16, 288×448) run player movement/
      shots/charge/collision/owner rewards/tails/death respawn, CPU selector
      AI, EnemyManager schedules/ECL/VM script execution, Etama bullets/lasers
      with graze/hit handling, EffectManager templates, CardAttack/ExAttack
      event routing (card-attack bosses spawn with the attacking character's
      opposing `plXX.ecl`), enemy damage/death rewards (reward ledger,
      resource gain, tails, score/effects), stage camera/script clock, real
      projected `.std` stage object/instance backgrounds through world-ANM
      quad script VMs (`core::stage_background`: widths/heights, scale/rotation/
      anchor/UV scroll/color/blend, z-level painter sorting, fog, ribbons) and
      split-screen rendering, the real `core::front_side::FrontSide` HUD from
      `front.anm` slot 10 (status/stock/gauge/score/rank/counter/meter/marker/
      state/timing VMs, CardAttack aux VM scripts on side+5, transition
      overlay, `GameSideRuntime.value04` score animation), the real
      `core::front_manager::FrontManager` (`front.anm` border VMs 0..6,
      `ascii.anm` enemy markers, result stage labels 85/86, BGM label script
      87/82+id, panel line strips and death flash, `STAGE n mm:ss` ASCII) and
      real intro `FrontMessage` dialogue (setup message index
      `selected_entry.field06`/201, weighted random match selection,
      `plXX.anm` portrait VMs with flipped side-1 copies, `text.anm` lines,
      translucent expanding text box, confirm/skip input, blocking of player
      actions and enemy schedule). CardAttack presentation events execute
      scripts 18/19 and 30..34 on `front.anm`, set text sprites on `text.anm`
      and draw the centered spell text on the side viewport. Native pause menu
      opens from Esc with `ascii.anm` sprite scripts, resume/quit confirmation
      and BGM pause/resume events; game-over and retry menus drive cleanup,
      supervisor-state handoffs, score-popup and boss-marker routing. The
      original Slow/Charge focus-mode semantics are verified: default Slow
      taps fire/holds charge, Charge mode holds Z/J to autofire with Shift
      charging. GameManager setup counters advance timed phases with SOUND_EXTEND,
      accumulate rank/ex-gauge bonuses, spawn threshold lane-reward enemies on
      both sides with warning sound/front resets, clamp and publish result
      records on exit, and drive the game-over cleanup/pause gating.
- [x] `core::screen_effect`: screen-effect chain callbacks and draw passes for
      full fade-in/out/hold, split fade, arcade fade/pulse, shake and shake
      envelope, with camera/ANM shake outputs; title fade-in and dialogue
      `StartScreenFade` are wired into title/gameplay rendering.
- [x] `FrontFactory` round/result transition flow: `SelectOpponentSide`
      rounds/win counters and result VM scripts, 0/30/60/160/190-frame death
      phase (collision circles, owner reset, death sound/shakes/background
      tint, neutral/random message setup, aux transitions, gameplay cleanup and
      opponent parameter selection), result-bonus values/score/unlocks and
      supervisor-state handoff events.
- [x] `core::ending`: ending script interpreter (`end00..end13.end` and
      `data/endstaff.end`), NUL-terminated parameters, fades, text VMs, music
      events, play-stat unlock rules and real-asset host bridge; smoke run
      completed all 14 character ending scripts with real assets.
- [x] `core::replay_runtime`: T9RP save USER metadata, linked recording
      buffers with 30-frame FPS sampling and rollover, playback input/FPS
      streams, frame-sync capture, focus aux counter, stage header/config/RNG
      restore and `ControlPlaybackFrameAdvance`; gameplay records normal
      sessions and plays selected/demo replays through loaded files.
- [x] Renderer quad triangulation fix: `Gfx::do_quad` now uses the native D3D
      vertex-strip index order for ANM/stage/HUD quads (TL,TR,BL,BR) while
      rect/image/sprite paths emit matching anchored TL,TR,BL,BR corners,
      fixing missing sprite triangles and preserving background/rect draws.
- [x] Scripted debug input (`TH09_INPUT`) wired to the host poll.
- [x] Canonical visible title `東方花映塚　～ Phantasmagoria of Flower View.`
      defined once as `app::WINDOW_TITLE` (U+3000, U+FF5E, ASCII space,
      trailing period) and reused for the window/CSD title, audio client name,
      desktop entry, CLI help and missing-assets help.
- [x] Window mode: every launch starts in borderless fullscreen regardless of
      the saved config byte; selecting Window/Fullscreen in Options applies
      immediately, and toggling windowed (F11/Alt+Enter/Options) requests the
      1024×768 default window size while keeping App/Running fullscreen state
      synchronized.
- [x] Text rasteriser updated to TH09 `TextHelper` semantics (gentle falloff
      only for the shadowless path) and CJK font fallback order prefers static
      Regular faces (WenQuanYi / Droid) over Thin-default Noto VF.
- [x] Verification ledger: `tools/bin/verify-ledger.rs`, `formats.tsv`,
      `scenarios.tsv`, `docs/VERIFICATION_LEDGER.md` and README section track
      golden format/pipeline tests, headless scenarios, live-asset scenarios
      and Rust-only/lint guardrails from real repository evidence.
- [x] Live-asset verification harness: `tools/verify_gameplay.rs` runs 8 named
      real-asset cases — live binary title-fade/options-navigation/stage1
      captures, plus real-archive dialogue, HUD/death result transition, demo
      replay playback, all 14 ending scripts and live PulseAudio/BGM/SE
      playback — with visual and state assertions. Verification ledger now
      reports 76/76 formats, 43/43 headless, 8/8 live-asset and 51/51 all
      scenarios (100.00% each), 3/3 guardrails.
- [x] Headless/fast verification mode: `TH09_HEADLESS=1` creates the Wayland
      window hidden without fullscreen, and `TH09_FAST_FRAMES=1` advances 60 Hz
      logic without real-time waits while skipping swapchain acquire/present on
      non-capture frames; `TH09_SHOT` renders the capture frame offscreen via
      the 640×480 `COPY_SRC` frame texture. These hooks are only for automated
      `verify_gameplay` runs; normal launches keep the fullscreen visible
      Wayland path unchanged.
- [x] 322 unit tests + 5 port-ledger + 5 verify-ledger + 14 CLI integration
      tests = 346 passing; clippy clean.
- [x] Pure-Rust dependency audit: replaced `chrono` with `src/datetime.rs`
      (Gregorian civil conversion + TZif v1/v2/v3 local-offset parser),
      `directories` with `src/xdg.rs`, `env_logger` with `src/logging.rs` and
      `hound` with an in-file RIFF/WAVE PCM parser; removed their transitive
      crates (161 crates resolved on Linux, down from 178). Verified
      `oxisound-pulse`/`pulseaudio` are pure native-protocol Rust, `ldd` links
      only libc/libm/libgcc_s, `wayland-sys`/`wayland-backend` use dynamic
      loading with no active C shim and no C compiler invocation, and
      image/text/archive/audio crates are pure Rust.
- [x] Real-asset pause-menu smoke: scripted title -> Story -> first-stage
      gameplay, then Esc at frame 120; `TH09_SHOT=190` captured the rendered
      640×480 frame with the real `ascii.anm` PauseMenu sprites visible over
      the stopped stage clock.
- [x] Smoke-tested against a user-supplied Japanese v1.50a ZIP
      (`th09.dat` SHA-256 `73a344a2...5ea0`, `thbgm.dat` present): `verify`
      accepts it; `inspect_assets` parses all 256 archive entries — 59 ANM
      (870 entries, 1818 scripts), 17 ECL, 15 STD (661 instructions), 30 MSG
      (6,222 table entries), 19 `thbgm.fmt` tracks and all 3 demo replays —
      cleanly; title and Options screens render 640×480 RGBA frames from real
      `title01.anm`/`text.anm`/`title00.png` with `TH09_SHOT` capture, and
      scripted `TH09_INPUT` navigates into Options and enters first-stage
      gameplay, where real projected stage backgrounds, movement, shooting
      (Slow tap-charge and Charge-mode held autofire), enemies, bullets/card
      attacks, score/lives, pause overlay and pause-Q return to title were
      verified by `TH09_SHOT` captures. `th09.cfg` is written on exit.

## Next milestones

1. **M1 — Title/menu + game manager setup (in progress):** title screens are
   translated; next are `GameManager` dual-side states, stage setup/threads,
   `Supervisor` state machine and replay manager (`RecordInputAndFps`,
   `PlaybackInputAndFps`, including wiring the Replay save event to it).
2. **M2 — ECL VM + stage/enemy runtime:** remaining `EclManager::RunEcl`
   families (remote/spawn 86–95, bullet/laser 96–123, state/effects 124–187)
   on top of the control/arithmetic/movement VM core; enemy spawn schedule
   timeline runtime is translated.
   Enemy pool/spawn template + timeline spawn consumer are now translated.
   Next: manager-side remote-slot binding/spawn-event consumption, player
   runtime and collision/damage integration, ANM script execution for enemies.
   `EnemyManager` pools (128+1 per side), timelines, spawn/schedule,
   bullets/lasers/Etama controller, collision, effects.
3. **M3 — Player + PvP:** SHT, movement/shots/options, charge, collision
   queries/damage, owner rewards/tails, death/bomb/state transitions, OnUpdate
   orchestration, pattern selector AI, position/enemy callbacks and CardAttack
   CardAttack, the complete ExAttack controller + 27 callback families,
   the EtamaController bullet/laser runtime and EffectManager template
   callbacks are translated. Next: EnemyManager player-damage/collision
   integration, effect/player/etama event wiring and round/HUD state.
4. **M4 — Front HUD, dialogue, endings:** FrontSide/FrontManager rendering,
   24-opcode FrontMessage interpreter and intro dialogue, spell cut-ins and
   centered text are translated; next are FrontFactory result/round
   transitions, result screens, endings and staff roll.
5. **M5 — Presentation & audio parity:** ANM manager draw batching for 3D/2D,
   `.std` object rendering, BGM fade/preload commands, MIDI mode
   (`midly`/`rustysynth` + SoundFont lookup), screenshots/offline verification,
   replay/score golden vectors against real data (when provided locally).
6. **M6 — Network (removed):** Network play is intentionally omitted; only local
   gameplay, replay and score flows are supported.
