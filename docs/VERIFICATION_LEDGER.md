# Verification ledger

This ledger complements the C++ -> Rust translation ledger in
[TRANSLATION_LEDGER.md](TRANSLATION_LEDGER.md). The translation ledger measures
how much authored C++ source is covered by tested Rust modules; this ledger
measures how much format/pipeline and runtime verification evidence exists and
which required scenarios are still uncovered.

All numbers are computed by the Rust binary `tools/bin/verify-ledger.rs`. It
reads only repository files and never runs Python, shell scripts, or manual
counts.

## Metrics and denominators

### Golden format / pipeline checks

Rows in `tools/verify-ledger/formats.tsv` list the byte-exact formats and data
pipelines required by the TH09 port. Each row points to a real Rust test
(`test:<path>::<test-name>`). A row is `covered` only when the referenced file
contains that `#[test]` function; `-` marks an uncovered requirement. The
metric is `covered rows / total rows`.

### Required scenarios

Rows in `tools/verify-ledger/scenarios.tsv` list game and subsystem flows that
must be verified:

- `headless` rows point to Rust tests (`test:<path>::<test-name>`) that run
  under `cargo test` without game assets.
- `live-assets` rows point to named cases in `tools/verify_gameplay.rs`
  (`example:tools/verify_gameplay.rs::<case-name>`). `-` would mark an uncovered
  scenario and document the gap; all current live-asset rows have covered
  cases.

The summary reports headless coverage, live-asset coverage, and combined
scenario coverage separately so missing automated real-asset coverage cannot
hide behind unit tests. `tools/verify_gameplay.rs` runs both visual cases
through the real Wayland/Vulkan binary in hidden-window headless fast-forward
mode (`TH09_HEADLESS=1`, `TH09_FAST_FRAMES=1`, `TH09_FAST_BOOT=1`) with
`TH09_SHOT` offscreen captures checked for non-blank/color/delta assertions,
and core cases against the real archive (dialogue, HUD/result transition,
replay playback, all 14 ending scripts and live PulseAudio/BGM/SFX checks).
The headless/fast environment switches are verification-only; the normal game
launch remains visible fullscreen Wayland.

### Engineering guardrails

The tool checks repository-level constraints directly from the checkout:

- `unsafe_code = "forbid"` is present in `Cargo.toml`.
- `unwrap_used = "deny"` and `panic = "deny"` clippy lints are present.
- No Python, shell, JavaScript, Perl, Ruby, Lua, PHP or TypeScript script files
  exist outside `.git/` and `target/`.

The tool also reports the number of Rust `#[test]` functions found in the
repository as an informational count; test count itself is not treated as a
coverage percentage.

## How to use it

Run from the repository root:

```bash
# Print the verification summary
cargo run --release --bin verify-ledger

# Regenerate README.md and this document
cargo run --release --bin verify-ledger -- --write

# CI-style check that generated sections are current
cargo run --release --bin verify-ledger -- --check

# Run against a specific repository root
cargo run --release --bin verify-ledger -- --root /path/to/repo

# Run the live-asset cases against a real TH09 asset directory
cargo build --release --bin th09
cargo run --release --example verify_gameplay -- /path/to/th09_assets
cargo run --release --example verify_gameplay -- /path/to/th09_assets live_replay_playback
```

Passing `--check` validates that the registries are well-formed and the
generated tables are current. Actual test execution is still required:

```bash
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
cargo run --release --bin port-ledger -- --check
cargo run --release --bin verify-ledger -- --check
cargo run --release --example verify_gameplay -- /path/to/th09_assets
```

`--check` validates evidence references (files and test/case names), not that
tests currently pass or that live-asset captures match a visual target. When a
test is added, renamed or removed, update the corresponding TSV row and run
`--write` then `--check`. Use `-` for requirements without real automated
evidence; do not inflate a row from a test that does not exist.

Line/branch coverage via `cargo llvm-cov` is intentionally not computed by this
tool because it requires external LLVM profiling tools (`llvm-profdata` and
`llvm-cov`) that are not part of the repository. When those tools are
available, run `cargo llvm-cov --all-targets --summary-only` as a separate
diagnostic; do not copy its output by hand into these tables.

## Current scope and limitations

- Coverage percentages measure **backing evidence**, not semantic equivalence:
  a covered format test proves the checked bytes/fields, not every possible
  input, and a covered scenario proves its scripted assertions, not full game
  parity on every hardware/driver combination.
- Live-asset scenarios require the copyrighted TH09 assets and are therefore
  not run by `--check` in a plain source checkout; run `verify_gameplay`
  explicitly with `/path/to/th09_assets` (and a live Wayland/Vulkan/PulseAudio
  session for the audio case).
- Guardrails check the declared lint configuration and script inventory; they
  do not replace running clippy, cargo test and the release build.

## Generated verification ledger

<!-- VERIFICATION-LEDGER:START -->
> Generated by `cargo run --release --bin verify-ledger -- --write`. Do not edit the tables manually.

### Summary

| Metric | Covered | Required | Coverage |
| :--- | ---: | ---: | ---: |
| Golden format / pipeline checks | 77 | 77 | 100.00% |
| Headless scenarios | 44 | 44 | 100.00% |
| Live-asset scenarios | 8 | 8 | 100.00% |
| All required scenarios | 52 | 52 | 100.00% |
| Engineering guardrails | 3 | 3 | 100.00% |

Detected Rust `#[test]` functions: 351.

### Engineering guardrails

| Check | Status | Detail |
| :--- | :--- | :--- |
| unsafe code forbidden | pass | Cargo.toml [lints.rust] unsafe_code = forbid |
| unwrap/panic clippy denies | pass | Cargo.toml [lints.clippy] unwrap_used/panic = deny |
| Rust-only tooling/scripts | pass | 0 non-Rust scripts found |

Guardrails passing: 3 / 3 (100.00%).

### Golden format / pipeline coverage

| Check | Family | Evidence | Status | Notes |
| :--- | :--- | :--- | :--- | :--- |
| PBGZ archive + cipher table | archive | `test:src/formats/archive.rs::read_plain_and_encrypted_entries` | covered | Archive header, encrypted entry payload and lookup round-trip |
| PBGZ cipher constants | archive | `test:src/formats/archive.rs::cipher_table_constants_match_th09` | covered | TH09 cipher profile table signature constants |
| PBGZ block/table cipher | archive | `test:src/formats/crypt.rs::table_payload_round_trip` | covered | Table payload decrypt/encrypt round-trip |
| LZSS codec | archive | `test:src/formats/lzss.rs::round_trip_varied_inputs` | covered | Compression/decompression round-trip across varied buffers |
| th09.cfg configuration | config | `test:src/formats/cfg.rs::default_layout_round_trip` | covered | 0xCC-byte defaults, layout and round-trip serialization |
| score.dat container | score | `test:src/formats/score.rs::round_trip_default_and_edited` | covered | TH9K/HSCR/LSNM/PLST/VRSM parse/encode round-trip and checksum |
| T9RP replay format | replay | `test:src/formats/replay.rs::encode_parse_round_trip` | covered | Header, payload, frame streams, FPS section, obfuscation and user data |
| T9RP validation | replay | `test:src/formats/replay.rs::rejects_bad_magic_and_corruption` | covered | Bad magic, truncation and corruption rejection |
| Replay runtime streams | replay | `test:src/core/replay.rs::playback_restores_header_side_state_rng_and_input_streams` | covered | Playback input/FPS/FPS-warning, stage state, config and RNG restoration |
| thbgm.fmt / ZWAV header | audio | `test:src/formats/thbgm.rs::parses_records_and_validates_header` | covered | 0x34-byte track records and header validation |
| WAV parser + mixer | audio | `test:src/audio/audio.rs::wav_parse_and_mixer_render` | covered | RIFF/WAVE PCM parsing and SE mixer rendering |
| BGM PCM ring | audio | `test:src/audio/bgm.rs::pcm_writer_blocks_cut_and_pad` | covered | Streaming PCM block publication and padding |
| ANM entry/texture layout | anm | `test:src/formats/anm.rs::decode_covers_signature_table` | covered | THTX signature table and ANM entry layout |
| SMF header and track parsing | midi | `test:src/formats/midi.rs::parse_header_and_tracks` | covered | Standard MIDI header format/division and MTrk body extraction plus rejection cases |
| MIDI sequencer events and timing | midi | `test:src/audio/midi.rs::parse_events_tempo_running_status_channels_and_sysex` | covered | Tempo fold, channel messages, control state, SysEx pending headers and end-of-track |
| MIDI loop markers and fades | midi | `test:src/audio/midi.rs::loop_markers_restore_all_track_cursors_and_timing` | covered | CC2/CC4 loop checkpoint timing and cursor restoration |
| MIDI fade and volume controllers | midi | `test:src/audio/midi.rs::fade_out_and_channel_volume_scaling` | covered | SetFadeOut 1 ms progression and CC7 channel volume scaling |
| ANM projection absolute helper | anm | `test:src/core/unsorted/fmath.rs::anm_projection_abs_handles_signs_and_nan` | covered | AnmProjectionAbs sign/NaN behavior used by projected anchor offsets |
| ANM VM execution | anm | `test:src/core/sprite.rs::anim_format_ins_api_is_exercised` | covered | ANM opcode/interpolation execution API |
| ANM 3D projection and draws | anm | `test:src/core/spriteengine.rs::draw_3d_uses_matrix2_texture_matrix_mix_and_camera_state` | covered | D3DXVec3Project derivatives, VM matrix cache, texture transform, mix color and camera-mode projection state |
| ANM camera-facing projection | anm | `test:src/core/spriteengine.rs::camera_facing_projection_uses_camera_right_and_depth_rejection` | covered | Camera-right screen scale, rotation/anchor placement and depth-range rejection |
| ANM sprite batching and captures | anm | `test:src/core/spriteengine.rs::captures_queue_service_texture_and_surface_rectangles` | covered | Queue/surface capture requests, texture capture rectangles and pending-batch flush |
| D3D8 half-pixel screen vertices | anm | `test:src/out/drawlist.rs::screen_vertices_apply_d3d8_to_wgpu_half_pixel_shift` | covered | Screen-space vertices shift D3D8 pixel centres onto wgpu half-pixel centres |
| Windowed fill vs fullscreen letterbox | ui | `test:src/render/gfx.rs::frame_rect_fills_windowed_and_letterboxes_fullscreen` | covered | Unmaximized windowed mode fills its window; maximized windowed and fullscreen keep centred 4:3 pillarboxing |
| Final presentation linear ClampToEdge | ui | `test:src/render/gfx.rs::final_present_sampler_is_linear_clamp_to_edge` | covered | Final 640x480 frame blit uses linear filtering and ClampToEdge, no point/sharp-bilinear filters |
| ANM sub-sprite exact UV rectangle | anm | `test:src/core/sprite.rs::loaded_sprite_uvs_use_exact_source_rect_without_inset` | covered | Loaded sprite UVs use the exact normalized source rectangle with no half-texel inset |
| In-range sprite UV clamp sampler | ui | `test:src/render/gfx.rs::in_range_uvs_select_clamp_and_out_of_range_keep_repeat` | covered | Sprite batches with UVs inside [0,1] select linear ClampToEdge; out-of-range tiling keeps Repeat |
| ANM primitives and texture strips | anm | `test:src/core/spriteengine.rs::primitives_draw_vertices_sprite_quad_strip_fan_and_textured_fan` | covered | DrawVertices/QueueSpriteQuad/strip/fan primitives and horizontal/vertical texture strips |
| ECL container parser | ecl | `test:src/formats/ecl.rs::parse_header_and_instructions` | covered | ECL header, subroutine/timeline tables and instruction offsets |
| ECL VM execution | ecl | `test:src/core/ecl/vm.rs::timing_runs_matching_time_and_advances_clock` | covered | RunEcl timing gate, instruction dispatch and clock advance |
| STD stage layout | stage | `test:src/formats/std.rs::parses_minimal_stage` | covered | STD header, object/instance/quad and script parsing |
| SHT player shot format | player | `test:src/formats/sht.rs::parses_header_paths_and_power_levels` | covered | SHT header paths, power levels and shot descriptors |
| FrontMessage table/script | ui | `test:src/formats/frontmsg.rs::table_and_instruction_parse` | covered | Message table, instruction header and XOR string decode |
| Shift-JIS text codec | ui | `test:src/formats/sjis.rs::decode_round` | covered | Shift-JIS/CP932 decode round-trip |
| PNG header/image decode | image | `test:src/formats/img.rs::png_header` | covered | PNG dimensions/header handling |
| JPEG header/image decode | image | `test:src/formats/img.rs::jpeg_header` | covered | JPEG dimensions/header handling |
| Ending fade curve | ui | `test:src/core/ending.rs::fade_modes_follow_native_alpha_curves` | covered | Ending black/white fade-in/out alpha progression |
| Screen effect draw passes | ui | `test:src/core/screeneffect.rs::draw_callbacks_fill_expected_rects_and_colors` | covered | Fade/hold/split/pulse rectangle colors and priorities |
| Background camera/fog script | stage | `test:src/core/stage.rs::camera_position_interpolation_and_fov` | covered | 35-opcode stage script camera interpolation and fog state |
| Input state history quirks | input | `test:src/core/unsorted/input.rs::history_update_matches_target` | covered | ReplayInputState live/history repeat and pressed/released rules |
| TH09 RNG sequence | rng | `test:src/core/unsorted/rng.rs::sequence_matches_known_values` | covered | Deterministic RNG next/range draws |
| ZunTimer clocks | timer | `test:src/core/timer.rs::tick_and_increment` | covered | Tick/increment/decrement and frame clocks |
| GameErrorContext message buffer | ui | `test:src/logging.rs::game_error_context_log_fatal_limit_reset_and_flush` | covered | Bounded log/fatal accumulation, reset, limit and file flush |
| ZunMemory allocation handles | engine | `test:src/zun_memory.rs::alloc_free_reuses_slots_and_tracks_registry_flags` | covered | Safe allocation slots, free reuse and AddToRegistry handle behavior |
| SoundManager volume and fade state | audio | `test:src/audio/audio.rs::streaming_fade_state_machine_matches_native_steps` | covered | BGM/SFX volume curves and 60 Hz streaming fade state transitions |
| Audio output graceful shutdown | audio | `test:src/audio/audio.rs::audio_shutdown_stops_mixer_and_output_stream` | covered | Mixer/output stream shutdown stops playback and joins the producer before exit |
| Installer binary overwrite | cli | `test:tools/cli.rs::reinstall_overwrites_stale_installed_binary` | covered | Reinstall replaces a stale installed th09 binary with the freshly built executable |
| CLI version identity | cli | `test:tools/cli.rs::version_reports_package_and_commit_without_assets` | covered | --version/-V/version report SemVer + v prefix and embedded git commit without assets (build-time identity read via pure-Rust gix, no git subprocess) |
| Wave/PCM streaming ring | audio | `test:src/audio/bgm.rs::pcm_writer_stops_on_callback_and_reports_underrun` | covered | PCM block publication, callback stop and underrun reporting |
| Player input polling | input | `test:src/core/gamemanager/session.rs::sample_player_input_gates_keyboard_and_polls_controllers` | covered | Local window-active keyboard gating, per-side controller polling and live edges |
| TextHelper buffer and alpha inversion | ui | `test:src/render/text.rs::text_helper_invert_alpha_formats_and_gentle_falloff` | covered | Format masks, buffer allocation/fallback/copy and alpha inversion variants |
| TextHelper texture render and destructor | ui | `test:src/render/text.rs::text_helper_destructor_and_texture_render_paths` | covered | Destructor release, RenderTextToTexture(Bold) dest-rect copy, clipping and invalid extents |
| CJK/Latin font fallback stack | ui | `test:src/render/text.rs::system_font_stack_covers_japanese_and_latin_fallbacks` | covered | Japanese font plus Latin fallback covers ASCII and Japanese glyphs across minimal font sets; pure-Rust directory scan replaces fc-list/fc-match |
| Pure-Rust font directory scan | ui | `test:src/render/text.rs::font_candidate_scan_walks_directories_without_external_tools` | covered | Recursively collects TTF/TTC/OTF/OTC font candidates, filters by extension, sorts CJK/regular sans faces first and returns no matches for invalid font bytes |
| Live input repeat ordering | input | `test:src/core/gamemanager/session.rs::live_repeat_survives_begin_frame_and_is_cleared_by_capture_history` | covered | Live repeat bits remain visible to title/menu updates and clear at history capture |
| Music Room navigation and playback | ui | `test:src/core/mainmenu.rs::music_room_opened_from_start_menu_navigates_and_plays` | covered | Start-menu entry, Up/Down wrap and confirm PlayAudio event |
| Music Room hold repeat | ui | `test:src/core/mainmenu.rs::music_room_held_down_repeats_selection` | covered | 26-frame held-down repeat advances the track selection |
| GameWindow timing frameskip and present | engine | `test:src/platform/game_window.rs::render_timing_frameskip_present_and_calc_exit_paths` | covered | Timestamp branch, frame-time advance, calc exit codes, wrapping redraw counter and chain ordering |
| GameWindow present snapshot and countdown | engine | `test:src/platform/game_window.rs::present_snapshot_countdown_and_failed_device_reset` | covered | Failed-present reset effects, snapshot slot search, volatile gating and countdown decrement |
| GameWindow messages and state | engine | `test:src/platform/game_window.rs::window_messages_cursor_and_close_state` | covered | WM_SETCURSOR cursor state, activation flags, MIDI header done and close flag |
| GameWindow startup and shortcuts | engine | `test:src/platform/game_window.rs::instance_lock_and_startup_resolution` | covered | Abstract-socket instance lock, startup flag bit and .lnk resolution |
| GameWindow Shell Link parser | engine | `test:src/platform/game_window.rs::shell_link_parser_and_shortcut_resolution` | covered | ANSI/Unicode LinkInfo, StringData relative path and destination buffer limit |
| GameWindow render-state table | engine | `test:src/platform/game_window.rs::create_window_and_reset_render_state_tables` | covered | CreateGameWindow sizes/result and fixed TH09 D3D state-table defaults |
| Supervisor config and option queries | engine | `test:src/core/app.rs::constructor_config_queries_effects_and_critical_sections` | covered | Option-bit getters, speedhack/recording-FPS flags, critical sections and fog/render-state calls |
| Supervisor config load and BGM probe | engine | `test:src/core/app.rs::config_load_branches_bgm_probe_and_writeback` | covered | Config validation/defaults, thbgm version probe, enabled-option logs and writeback failure |
| Supervisor timers play stats and version | engine | `test:src/core/app.rs::timers_play_stats_and_version_checksum` | covered | Play/game time accumulation, TickTimer branches, .ver matching and executable checksum |
| Supervisor D3D capabilities and init | engine | `test:src/core/app.rs::d3d_capability_formatting_and_initialization` | covered | Capability line/report formatting and D3D interface failure/success |
| Supervisor audio and music routing | engine | `test:src/core/app.rs::audio_music_table_command_routing_and_unlocks` | covered | WAV/MIDI music table commands, fades, unlock flags and mode edge cases |
| Supervisor viewports and loading VMs | engine | `test:src/core/app.rs::viewports_camera_modes_and_shake_state` | covered | Camera/viewport math, side selection, loading VM setup/finish/hide, effect start and loading draw |
| Supervisor snapshot and BMP encoding | engine | `test:src/core/app.rs::snapshot_bmp_encoding_and_format_switch` | covered | X8R8G8B8 bottom-up BGR BMP encoding, pitch handling and 16-bit/unknown formats |
| Supervisor DirectInput setup | engine | `test:src/core/app.rs::dinput_setup_enumeration_and_error_paths` | covered | DirectInput keyboard/controller setup, enumeration callbacks, axis ranges and error paths |
| Supervisor startup/added callbacks | engine | `test:src/core/app.rs::startup_and_added_callbacks_loading_and_error_flows` | covered | Startup thread assets/audio/MIDI/volume/score, AddedCallback loading and error returns |
| Supervisor FPS sampling | engine | `test:src/core/app.rs::fps_calculation_and_check_fps_paths` | covered | Wall/QPC FPS averages, lag accumulation, display suppression and refresh probe thresholds |
| Supervisor OnUpdate local frame reset | engine | `test:src/core/app.rs::on_update_local_frame_reset_and_sampling` | covered | Local input sampling, frame state reset, shake clear and update cadence |
| Supervisor OnUpdate state machine | engine | `test:src/core/app.rs::on_update_state_machine_transitions_and_failures` | covered | Title/game/ending transition table, loading gates, effect counter, version cadence and failure codes |
| Supervisor lifecycle draw and deletion | engine | `test:src/core/app.rs::startup_deleted_threads_draw_main_and_loading_fps_helpers` | covered | Threads start/close, DrawMain fading, DrawFps, startup errors, deletion cleanup and chain registration |
| Supervisor controller mapping conversion | engine | `test:src/core/app.rs::controller_mapping_conversion` | covered | Config-to-replay-input binding copy |

### Required scenario coverage

| Scenario | Kind | Evidence | Status | Notes |
| :--- | :--- | :--- | :--- | :--- |
| title_start_and_options | headless | `test:src/core/mainmenu.rs::start_menu_skips_locked_extra_and_opens_options` | covered | Start menu gating, cursor movement and Options screen entry |
| title_story_character_select | headless | `test:src/core/mainmenu.rs::story_flow_reaches_character_select_and_requests_start` | covered | Story difficulty/character select to StartGame handoff |
| title_match_stage_select | headless | `test:src/core/mainmenu.rs::match_flow_reaches_stage_select_and_requests_start` | covered | Match mode select and stage/character select flow |
| title_key_config | headless | `test:src/core/mainmenu.rs::key_config_changes_device_captures_pad_and_commits` | covered | Key config side/device/focus/pad capture and cfg commit |
| title_music_room | headless | `test:src/core/mainmenu.rs::music_room_parses_comments_and_plays_selected_track` | covered | Music room comment parsing and track playback events |
| title_replay_browser | headless | `test:src/core/mainmenu.rs::replay_menu_lists_file_and_starts_replay` | covered | Replay list parsing/selection and StartGame with replay path |
| title_result_view | headless | `test:src/core/mainmenu.rs::result_view_draws_scores_switches_character_bank_and_cancels` | covered | Result score table draw and unlock/cancel input |
| title_result_name_entry | headless | `test:src/core/mainmenu.rs::result_name_entry_edits_score_name_saves_and_opens_replay_save` | covered | Name entry editing, score save and replay-save transition |
| title_replay_save | headless | `test:src/core/mainmenu.rs::replay_save_selects_slots_overwrites_and_emits_save_request` | covered | Replay save slot selection, overwrite confirmation and save event |
| gameplay_stage_clock | headless | `test:src/core/gamemanager/gameplay.rs::gameplay_update_moves_player_and_advances_stage_clock` | covered | Gameplay update movement, stage clock and HUD draw |
| gameplay_charge_modes | headless | `test:src/core/gamemanager/gameplay.rs::charge_config_mode_holds_shot_for_autofire_while_slow_mode_charges` | covered | Slow tap-charge vs Charge hold-autofire configuration |
| player_movement_options | headless | `test:src/core/player.rs::movement_focus_diagonals_clamp_scripts_options_and_history` | covered | Movement, focus, diagonal clamp, option scripts and history |
| player_shot_callbacks | headless | `test:src/core/player.rs::spawn_and_update_shot_callbacks_cover_type1_transition_and_cleanup` | covered | Shot pool spawn/update callbacks and cleanup |
| player_collision_queries | headless | `test:src/core/player.rs::collision_regions_grow_expire_recycle_and_queries_find_hits` | covered | Collision region growth/expiry/recycle and hit queries |
| player_owner_rewards | headless | `test:src/core/player.rs::owner_reward_updates_ledger_emits_popup_callbacks_and_spawn_effects` | covered | Owner reward ledger, popup callbacks and effects |
| player_death_respawn | headless | `test:src/core/player.rs::death_state_regular_and_character8_bonus_paths` | covered | Regular and character-8 death/respawn state paths |
| player_bomb_stage_c | headless | `test:src/core/player.rs::bomb_state_and_stage_c_query_trigger_death` | covered | Bomb state and Stage C query/death trigger |
| player_pattern_selector | headless | `test:src/core/player.rs::selector_clears_input_updates_opening_timers_and_tracks_target_enemy` | covered | CPU selector AI input clear, timers and target tracking |
| enemy_schedule_timeline | headless | `test:src/core/enemy.rs::schedule_update_runs_timeline_and_consumes_spawn_into_pool` | covered | Schedule timeline spawn consumption into enemy pool |
| enemy_manager_update | headless | `test:src/core/enemy.rs::manager_update_runs_ecl_motion_counts_draw_groups_and_trails` | covered | Enemy ECL/motion/counts/draw groups and trails |
| etama_bullet_update | headless | `test:src/core/bullet/manager.rs::update_spawn_animation_states_move_and_activate` | covered | Etama spawn states, movement and activation |
| etama_laser_lifecycle | headless | `test:src/core/bullet/manager.rs::laser_spawn_aim_update_states_records_and_alpha_fade` | covered | Laser spawn/aim/update/collision records/alpha fade |
| ex_attack_types | headless | `test:src/core/exattack.rs::type14_fan_attack_progresses_clamps_and_draws_vertices` | covered | ExAttack template update/draw coverage |
| effect_manager_callbacks | headless | `test:src/core/effect.rs::ring_type16_26_28_31_32_34_draw_callbacks_and_rng` | covered | EffectManager template callbacks and draw variants |
| card_attack_lifecycle | headless | `test:src/core/spellcard.rs::primary_attack_starts_spawns_enemy_presentation_and_expires_after_192` | covered | CardAttack spawn/presentation/duration callbacks |
| front_side_hud | headless | `test:src/core/gui/side.rs::update_applies_live_ledger_gauges_and_side_marker_counts` | covered | FrontSide HUD gauges, markers and live ledger values |
| front_dialogue_runtime | headless | `test:src/core/gui.rs::intro_message_blocks_and_emits_text_and_player_events` | covered | Intro FrontMessage blocking, text/player events and script67 |
| front_result_transition | headless | `test:src/core/gui.rs::transition_frames_emit_shakes_aux_cleanup_and_parameter` | covered | Death transition frames, shakes, aux transition, cleanup and parameter |
| front_pause_menu | headless | `test:src/core/gamemanager/gameplay.rs::gameplay_pause_menu_opens_blocks_and_resumes` | covered | Native pause open gate, sprite script init, resume/quit and BGM events |
| gameover_retry_menus | headless | `test:src/core/ascii.rs::gameover_and_retry_menus_drive_transitions_and_cleanup_events` | covered | Game-over continue/quit and retry/title/save-replay menu transitions |
| score_popup_boss_markers | headless | `test:src/core/gamemanager/gameplay.rs::gameplay_routes_score_popups_boss_markers_and_menu_cleanup` | covered | Score popup creation, boss marker events and game-over cleanup routing |
| game_manager_timed_state | headless | `test:src/core/gamemanager/gameplay.rs::timed_state_and_result_record_handoff_work` | covered | Timed phase advance, SOUND_EXTEND and result record publication |
| game_manager_ex_gauge_reward | headless | `test:src/core/gamemanager/gameplay.rs::ex_gauge_threshold_spawns_reward_lane_and_warning` | covered | Ex-gauge threshold lane reward spawns, warning sound and score clamp |
| ending_runtime | headless | `test:src/core/ending.rs::update_handles_text_wait_skip_and_staff_switch` | covered | Ending script text wait, skip and staff ANM switch |
| replay_runtime_playback | headless | `test:src/core/replay.rs::playback_restores_header_side_state_rng_and_input_streams` | covered | Replay runtime playback input/FPS restoration |
| replay_runtime_recording | headless | `test:src/core/gamemanager/gameplay.rs::gameplay_update_records_replay_and_exposes_save_snapshot` | covered | Gameplay frame-sync recording, save snapshot and T9RP replay encoding |
| replay_input_sync_idempotent | headless | `test:src/core/replay.rs::record_on_update2_preserves_precaptured_pressed_edges` | covered | Replay frame-sync preserves caller-captured pressed edges for menu/dialogue input |
| replay_multistage_recording | headless | `test:src/core/replay.rs::recording_two_stages_keeps_independent_stage_buffers` | covered | Shared ReplayManager records distinct per-stage stream buffers and encodes both |
| stage_progression_carry | headless | `test:src/core/gamemanager/gameplay.rs::next_stage_manager_advances_stage_and_preserves_stage_state` | covered | Next-stage GameManager carry increments stage, clears round flags and preserves score/characters |
| stage_fresh_restart | headless | `test:src/core/gamemanager/gameplay.rs::fresh_stage_manager_resets_round_runtime_and_used_characters` | covered | Fresh-stage GameManager carry clears round score/phase, flags and used-character bookkeeping |
| screen_effect_chain | headless | `test:src/core/screeneffect.rs::fade_hold_release_and_arcade_pulse` | covered | Screen effect hold release and arcade pulse progression |
| audio_mixer_render | headless | `test:src/audio/audio.rs::wav_parse_and_mixer_render` | covered | WAV parse and pure-Rust mixer render |
| cli_verify_install | headless | `test:tools/cli.rs::verify_reports_checksums_and_never_writes_to_the_install_destination` | covered | Headless verify/install contract and destination safety |
| cli_reinstall_overwrite | headless | `test:tools/cli.rs::reinstall_overwrites_stale_installed_binary` | covered | Reinstall replaces an existing installed binary with the current build |
| live_title_fade | live-assets | `example:tools/verify_gameplay.rs::live_title_fade` | covered | Live binary TH09_SHOT=10/100 real title fade delta plus non-blank/color checks |
| live_menu_options_navigation | live-assets | `example:tools/verify_gameplay.rs::live_menu_options_navigation` | covered | Scripted title navigation to Options and cursor-down frame delta |
| live_stage1_gameplay | live-assets | `example:tools/verify_gameplay.rs::live_stage1_gameplay` | covered | Scripted Story start to real stage frame; non-blank and title delta |
| live_front_dialogue | live-assets | `example:tools/verify_gameplay.rs::live_front_dialogue` | covered | Real-asset intro FrontMessage line/portrait scripts and confirm-close via Gameplay |
| live_hud_and_result_transition | live-assets | `example:tools/verify_gameplay.rs::live_hud_and_result_transition` | covered | Real FrontSide HUD draw, final-life death, FrontManager transition/result bonus/menu |
| live_replay_playback | live-assets | `example:tools/verify_gameplay.rs::live_replay_playback` | covered | Real demorpy0.rpy stage header restore and 120-frame input/FPS playback |
| live_ending_playback | live-assets | `example:tools/verify_gameplay.rs::live_ending_playback` | covered | All 14 real endXX.end scripts load, draw text/staff, finish and emit music/fade events |
| live_audio_output | live-assets | `example:tools/verify_gameplay.rs::live_audio_output` | covered | Live PulseAudio stream start, real title/stage BGM prebuffer, SOUND_SELECT/PAUSE trace, clean shutdown and 19 thbgm tracks |
<!-- VERIFICATION-LEDGER:END -->
