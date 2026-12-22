//! Playable stage runtime: loads the real stage/player/enemy resources,
//! drives the translated gameplay subsystems and emits draw/host events.
//!
//! The module is platform-free: the application supplies the asset archive,
//! recorder, input states and RNG, then routes the emitted sound requests to
//! the audio backend.

use anyhow::{Context, Result, bail};

use crate::core::spriteengine::AnmManager;
use crate::core::sprite::F_DRAW_ENABLED;
use crate::core::ascii::{ASCII_ANM_SLOT, AsciiEvent, AsciiManager, SOUND_PAUSE};
use crate::core::stage::{CameraState, StageScriptState};
use crate::core::bullet::EclBulletEvent;
use crate::core::spellcard::{CardAttack, CardAttackEvent};
use crate::core::ecl::{EclAnmEvent, EclContext, EclHostEvent};
use crate::core::ecl::vm::EclTiming;
use crate::core::effect::{
    EffectEvent, EffectManager, EffectRingVertex, EffectSpawnContext, EffectUpdateContext,
    EffectVertex, EffectVertices,
};
use crate::core::enemy::{
    ENEMY_ACTIVE_SLOTS, Enemy, EnemyManager, EnemyUpdateInputs,
};
use crate::core::enemyscript::EnemyTimelineSpawn;
use crate::core::bullet::manager::{
    ETAMA_ANM_SLOT, EtamaContext, EtamaController, EtamaEvent,
};
use crate::core::exattack::{ExAttackContext, ExAttackController, ExAttackEvent};
use crate::core::gui::{FrontManager, FrontManagerEvent, FRONT_TEXT_ANM_SLOT};
use crate::core::gui::side::FrontSide;
use crate::core::gamemanager::GameManagerState;
use crate::core::unsorted::input::InputStates;
use crate::core::player::{
    BulletCancelPayload, EffectPool, PlayerEvent, PlayerFrameInputs, PlayerRenderOrigin,
    PlayerState, PlayerVmTarget, PLAYER_SHOT_COUNT,
};
use crate::core::replay::ReplayManager;
use crate::core::unsorted::rng::Rng;
use crate::core::screeneffect::{ScreenEffectKind, ScreenEffectManager};
use crate::core::stage::render::StageBackground;
use crate::core::unsorted::types::Float3;
use crate::formats::archive::Archive;
use crate::formats::cfg::GameConfig;
use crate::formats::ecl::EclFile;
use crate::formats::frontmsg::MessageFile;
use crate::formats::score::{ScoreData, ScoreRecord};
use crate::formats::sht::ShtFile;
use crate::formats::std::Std;
use crate::out::drawlist::{Blend, Recorder, SCREEN_H, SCREEN_W, Vertex};

pub const SOUND_EXTEND: i32 = 28;
pub const SOUND_WARNING: i32 = 51;

pub const PLAYER_ANM_SLOTS: [usize; 2] = [5, 6];
pub const WORLD_ANM_SLOT: usize = 4;
pub const ENEMY_ANM_SLOT: usize = 9;
pub const PLAYER_SIDE_COUNT: usize = 2;
pub const PLAYFIELD_W: f32 = 288.0;
pub const PLAYFIELD_H: f32 = 448.0;
pub const HUD_PANEL_Y: f32 = 16.0;
pub const SIDE_ORIGINS: [PlayerRenderOrigin; 2] = [
    PlayerRenderOrigin { x: 16, y: 16 },
    PlayerRenderOrigin { x: 336, y: 16 },
];

/// `Background::g_BackgroundStageFiles`: world ANM and STD pairs.
pub const STAGE_FILES: [(&str, &str); 16] = [
    ("world01.anm", "world01.std"),
    ("world00.anm", "world00.std"),
    ("world03.anm", "world03.std"),
    ("world04.anm", "world04.std"),
    ("world05.anm", "world05.std"),
    ("world06.anm", "world06.std"),
    ("world07.anm", "world07.std"),
    ("world01.anm", "world01.std"),
    ("world09.anm", "world09.std"),
    ("world10.anm", "world10.std"),
    ("world11.anm", "world11.std"),
    ("world12.anm", "world12.std"),
    ("world13.anm", "world13.std"),
    ("world09.anm", "world09m.std"),
    ("world11.anm", "world11m.std"),
    ("world13.anm", "world13m.std"),
];

const STAGE_PALETTES: [[[u8; 4]; 4]; 16] = [
    [[18, 14, 34, 255], [40, 32, 68, 255], [92, 54, 120, 255], [238, 178, 220, 255]],
    [[22, 16, 26, 255], [58, 38, 44, 255], [126, 72, 60, 255], [255, 206, 150, 255]],
    [[14, 26, 34, 255], [28, 66, 78, 255], [68, 128, 126, 255], [182, 242, 220, 255]],
    [[18, 20, 42, 255], [38, 52, 92, 255], [88, 112, 178, 255], [200, 226, 255, 255]],
    [[24, 16, 20, 255], [72, 36, 36, 255], [148, 72, 72, 255], [255, 190, 170, 255]],
    [[16, 22, 20, 255], [38, 64, 42, 255], [86, 124, 74, 255], [218, 246, 180, 255]],
    [[26, 24, 14, 255], [72, 64, 28, 255], [142, 120, 50, 255], [255, 238, 160, 255]],
    [[16, 20, 36, 255], [30, 50, 78, 255], [60, 96, 144, 255], [190, 224, 255, 255]],
    [[20, 14, 30, 255], [52, 28, 66, 255], [112, 56, 118, 255], [238, 190, 255, 255]],
    [[10, 24, 32, 255], [22, 58, 76, 255], [48, 112, 138, 255], [170, 238, 255, 255]],
    [[24, 12, 20, 255], [68, 28, 50, 255], [132, 54, 92, 255], [255, 186, 220, 255]],
    [[16, 22, 30, 255], [32, 52, 72, 255], [58, 92, 126, 255], [184, 226, 255, 255]],
    [[22, 16, 28, 255], [52, 34, 64, 255], [100, 66, 118, 255], [230, 196, 255, 255]],
    [[16, 26, 22, 255], [34, 64, 48, 255], [64, 112, 86, 255], [190, 250, 210, 255]],
    [[28, 20, 18, 255], [76, 46, 34, 255], [148, 84, 58, 255], [255, 208, 164, 255]],
    [[18, 18, 30, 255], [44, 42, 72, 255], [84, 78, 128, 255], [216, 208, 255, 255]],
];

type EffectDrawEvents = Vec<(usize, EffectEvent)>;

/// One playable stage session: all translated gameplay owners plus their
/// private ANM resource table and HUD ASCII queue.
pub struct Gameplay {
    pub gm: GameManagerState,
    pub anm: AnmManager,
    pub ascii: AsciiManager,
    pub players: [PlayerState; 2],
    pub etamas: [EtamaController; 2],
    pub effects: [EffectManager; 2],
    pub shared_effects: EffectManager,
    pub screen_effects: ScreenEffectManager,
    pub replay: ReplayManager,
    pub enemies: [EnemyManager; 2],
    pub enemy_ecl: [EclFile; 2],
    pub player_ecl: [EclFile; 2],
    pub card_attacks: [CardAttack; 2],
    pub front_sides: [FrontSide; 2],
    pub front_manager: FrontManager,
    pub ex_attack: ExAttackController,
    pub stage: Std,
    pub stage_script: StageScriptState,
    pub camera: CameraState,
    pub background: StageBackground,
    pub origins: [PlayerRenderOrigin; 2],
    pub frame: u64,
    pub paused: bool,
    pub defeated: bool,
    pub stage_index: i32,
    pub music_id: i32,
    pub focus_modes: [u8; 2],
    pub recorded_fps: i32,
    pub score: ScoreData,
    pub background_transition_modes: [i32; 2],
    pub background_transition_frames: [i32; 2],
    pub background_tints: [u32; 2],
    pub result_date: [u8; 10],
    pending_sounds: Vec<(i32, i32)>,
    ascii_events: Vec<AsciiEvent>,
    fade_out_music_pending: bool,
}

impl Gameplay {
    /// Load the real stage assets selected by the title handoff and start a
    /// playable first frame.
    pub fn load(
        mut selection: GameManagerState,
        archive: &Archive,
        rec: &mut Recorder,
        rng: &mut Rng,
        score: &mut ScoreData,
        config: &GameConfig,
        replay_file: Option<Vec<u8>>,
    ) -> Result<Self> {
        let mut gameplay_config = config.clone();
        let is_replay =
            selection.flags & 8 != 0 && !selection.selected_replay_path.is_empty();
        let replay = if is_replay {
            reset_game_manager_setup(&mut selection, &gameplay_config, rng);
            let path = selection.selected_replay_path.clone();
            let mut manager = ReplayManager::create(1, Some(path.clone()));
            if let Some(bytes) = replay_file.as_ref() {
                manager.replay_data = ReplayManager::load_replay_data(bytes);
            }
            let fallback_bytes = replay_file.clone();
            if manager.begin_playback_stage(
                &mut selection,
                &mut gameplay_config,
                rng,
                |requested| {
                    if requested == path {
                        fallback_bytes.clone()
                    } else {
                        None
                    }
                },
            ) != 0
            {
                bail!("cannot load replay {path}");
            }
            selection.select_opponent_configuration(rng, score, false);
            apply_rank_setup(&mut selection);
            manager
        } else {
            reset_game_manager_setup(&mut selection, &gameplay_config, rng);
            selection.select_opponent_configuration(rng, score, false);
            let mut manager = ReplayManager::create(0, None);
            manager.begin_recording_stage(&selection, &gameplay_config);
            apply_rank_setup(&mut selection);
            manager
        };
        let stage_index = selection.value_f4;
        let (world_anm, world_std) = stage_paths(stage_index);
        let mut anm = AnmManager::new();
        anm.setup_vertex_buffer();
        load_anm(&mut anm, ASCII_ANM_SLOT, "ascii.anm", archive, rec)?;
        if archive.contains("capture.anm") {
            load_anm(
                &mut anm,
                crate::core::ascii::CAPTURE_ANM_SLOT,
                "capture.anm",
                archive,
                rec,
            )?;
        }
        load_anm(&mut anm, WORLD_ANM_SLOT, world_anm, archive, rec)?;
        load_anm(&mut anm, ETAMA_ANM_SLOT, "etama.anm", archive, rec)?;
        load_anm(&mut anm, FRONT_TEXT_ANM_SLOT, "text.anm", archive, rec)?;
        load_anm(&mut anm, crate::core::gui::side::FRONT_ANM_SLOT, "front.anm", archive, rec)?;
        let enemy_anm = enemy_anm_path(stage_index);
        load_anm(&mut anm, ENEMY_ANM_SLOT, enemy_anm, archive, rec)?;

        let mut sht_files = Vec::with_capacity(2);
        let mut player_ecls = Vec::with_capacity(2);
        for (side, &player_slot) in PLAYER_ANM_SLOTS.iter().enumerate() {
            let character = selection
                .sides
                .get(side)
                .map_or(0, |s| s.character_id)
                .clamp(0, 15);
            let aux = selection
                .sides
                .get(side)
                .is_some_and(|s| s.aux_path_index != 0);
            let base_anm = format!("pl{character:02}.anm");
            let aux_anm = format!("pl{character:02}b.anm");
            let player_anm = if aux && archive.contains(&aux_anm) {
                aux_anm
            } else {
                base_anm
            };
            load_anm(
                &mut anm,
                player_slot,
                &player_anm,
                archive,
                rec,
            )?;
            let sht_name = format!("pl{character:02}.sht");
            let sht_bytes = archive
                .read(&sht_name)
                .map_err(anyhow::Error::msg)
                .with_context(|| format!("read {sht_name}"))?;
            sht_files.push(
                ShtFile::parse(&sht_bytes).with_context(|| format!("parse {sht_name}"))?,
            );
            let ecl_name = format!("pl{character:02}.ecl");
            let ecl_bytes = archive
                .read(&ecl_name)
                .map_err(anyhow::Error::msg)
                .with_context(|| format!("read {ecl_name}"))?;
            player_ecls.push(
                EclFile::parse(ecl_bytes).with_context(|| format!("parse {ecl_name}"))?,
            );
        }
        let player_ecl: [EclFile; 2] = player_ecls
            .try_into()
            .map_err(|_| anyhow::anyhow!("player ECL setup failed"))?;
        let sht_files: [ShtFile; 2] = sht_files
            .try_into()
            .map_err(|_| anyhow::anyhow!("player SHT setup failed"))?;

        let std_bytes = archive
            .read(world_std)
            .map_err(anyhow::Error::msg)
            .with_context(|| format!("read {world_std}"))?;
        let stage = crate::formats::std::parse(&std_bytes)
            .with_context(|| format!("parse {world_std}"))?;
        let enemy_bytes = archive
            .read("enemy.ecl")
            .map_err(anyhow::Error::msg)
            .context("read enemy.ecl")?;
        let enemy_program =
            EclFile::parse(enemy_bytes).context("parse enemy.ecl")?;
        let enemy_ecl = [enemy_program.clone(), enemy_program];
        let side0_character = selection
            .sides
            .first()
            .map_or(0, |s| s.character_id);
        let side1_character = selection
            .sides
            .get(1)
            .map_or(0, |s| s.character_id);
        let (primary_message, secondary_message) = load_front_messages(
            archive,
            selection.is_game_mode2(),
            side0_character,
            side1_character,
        );
        let intro_index = if selection.rank_min == 0 {
            i32::from(selection.selected_entry.field06)
        } else {
            201
        };
        let intro_active = primary_message.as_ref().is_some_and(|message| {
            usize::try_from(intro_index)
                .ok()
                .and_then(|index| message.entries.get(index))
                .is_some_and(|entry| entry.offset != 0)
        });

        let mut players = Vec::with_capacity(2);
        for (side, sht) in sht_files.into_iter().enumerate() {
            let selector = selection
                .sides
                .get(side)
                .map_or(0, |s| s.selector);
            let character = selection
                .sides
                .get(side)
                .map_or(0, |s| s.character_id)
                .clamp(0, 15);
            let mut player = PlayerState::new(side, 0, selector);
            player.owner_state.reward_callback = character as u32;
            player.initialize_added(sht, &mut selection, rng);
            let slot = PLAYER_ANM_SLOTS[side];
            if anm.has_anm(slot) {
                let _ = anm.set_and_execute_script_idx(
                    slot,
                    &mut player.main_vm,
                    0,
                    rng,
                );
            }
            // With a real intro message the native state-5 hold and the
            // script's UpdateState(1) event drive the spawn-in transition.
            // Without message data (synthetic tests) start directly in play.
            if !intro_active {
                player.position = Float3::new(0.0, 384.0, 0.49);
                player.previous_position = player.position;
                player.set_update_state(3);
                player.timer303c8.set_current(1);
            }
            player.header.state84 = if side == 0 {
                selection.side0_life_setting.max(1)
            } else {
                selection.side1_life_setting.max(1)
            };
            let rank_stat = match selection.difficulty {
                0 | 1 => 1,
                2 => 4,
                3 => 8,
                4 => 10,
                _ => 0,
            };
            player.header.state7c = rank_stat;
            player.header.state80 = rank_stat;
            players.push(player);
        }
        let players: [PlayerState; 2] = players
            .try_into()
            .map_err(|_| anyhow::anyhow!("player setup failed"))?;

        let mut etamas = [
            EtamaController::new(0),
            EtamaController::new(1),
        ];
        for etama in &mut etamas {
            if etama.added_callback(&mut anm, rng) != 0 {
                bail!("etama.anm could not be bound");
            }
        }

        let mut effects = [
            EffectManager::new(0, 0x100, 7),
            EffectManager::new(1, 0x100, 7),
        ];
        let mut shared_effects = EffectManager::new(2, 0x320, 1);
        for manager in &mut effects {
            manager.added_callback(&anm);
        }
        shared_effects.added_callback(&anm);

        let mut enemies = [
            EnemyManager::new(0),
            EnemyManager::new(1),
        ];
        enemies[0].setup_schedule(&enemy_ecl[0], rng, side0_character);
        enemies[1].enemy_subroutine_schedule = enemies[0].enemy_subroutine_schedule;
        enemies[1].setup_schedule(&enemy_ecl[1], rng, side1_character);

        let mut card_attacks = [CardAttack::new(0), CardAttack::new(1)];
        for attack in &mut card_attacks {
            attack.refresh_resource();
        }
        let front_sides = [
            FrontSide::added_callback(0, selection.is_game_mode2(), &mut anm, rng),
            FrontSide::added_callback(1, selection.is_game_mode2(), &mut anm, rng),
        ];
        let front_manager = FrontManager::added_callback(
            &selection,
            primary_message,
            secondary_message,
            &mut anm,
            rng,
        );
        let mut ex_attack = ExAttackController::new();
        ex_attack.added_callback(&selection);
        let mut screen_effects = ScreenEffectManager::new();
        // GameplaySetupThread ends with g_ScreenEffectCounter = 2.
        screen_effects.counter = 2;
        let background = StageBackground::new(&stage, &mut anm, rng);
        let mut ascii = AsciiManager::new();
        let _ = ascii.added_callback(&mut anm);

        Ok(Self {
            gm: selection,
            anm,
            ascii,
            players,
            etamas,
            effects,
            shared_effects,
            screen_effects,
            replay,
            enemies,
            enemy_ecl,
            player_ecl,
            card_attacks,
            front_sides,
            front_manager,
            ex_attack,
            stage,
            stage_script: StageScriptState::default(),
            camera: CameraState::default(),
            background,
            origins: SIDE_ORIGINS,
            frame: 0,
            paused: false,
            defeated: false,
            stage_index,
            music_id: 2 + stage_index.clamp(0, 8),
            focus_modes: gameplay_config.side_focus_mode,
            recorded_fps: 60,
            score: score.clone(),
            background_transition_modes: [0; 2],
            background_transition_frames: [0; 2],
            background_tints: [0; 2],
            result_date: crate::datetime::format_current_date_bytes(),
            pending_sounds: Vec::new(),
            ascii_events: Vec::new(),
            fade_out_music_pending: false,
        })
    }

    /// `GameManagerSetupLayout::CleanupGameplayState` applied to the flat
    /// playable-session owners.
    pub fn cleanup_gameplay_state(&mut self, rng: &mut Rng) {
        for side in &mut self.gm.sides {
            side.flags &= !1;
        }
        self.gm.rank_elapsed_frames = 0;
        self.gm.rank_tier = 2;
        self.gm.rank_tier_frames = 0;
        self.gm.active_frames = 0;
        self.gm.value_bc = 0;
        self.gm.gameplay_setup_wait_frames = 0;
        self.gm.playtime_frames = 0;
        self.gm.replay_pause_recorded = 0;
        self.gm.in_game_menu = 0;
        self.gm.menu_state_97c8_active = 0;
        self.gm.menu_state_a7a8_active = 0;
        self.gm.value_380 = 0;
        self.ascii.reset_with_anm(&mut self.anm);
        self.front_manager
            .initialize_message_runtime(&self.gm, &mut self.anm, rng);
        self.ex_attack.release_all();
        for side in 0..2 {
            self.gm.sides[side].flags &= !1;
            if let Some(player) = self.players.get_mut(side) {
                player.initialize_added_state(&mut self.gm, rng);
            }
            if let Some(etama) = self.etamas.get_mut(side) {
                etama.reset_projectiles();
            }
            if let Some(effects) = self.effects.get_mut(side) {
                effects.reset_pool();
            }
            if let Some(enemies) = self.enemies.get_mut(side) {
                enemies.reset_for_gameplay_cleanup();
            }
            if let Some(card_attack) = self.card_attacks.get_mut(side) {
                card_attack.refresh_resource();
            }
            if let Some(front) = self.front_sides.get_mut(side) {
                front.reset_transition_state();
            }
        }
        self.shared_effects.reset_pool();
        self.gm.cleanup_rank_state();
    }

    pub fn take_sounds(&mut self) -> Vec<(i32, i32)> {
        std::mem::take(&mut self.pending_sounds)
    }

    pub fn take_ascii_events(&mut self) -> Vec<AsciiEvent> {
        std::mem::take(&mut self.ascii_events)
    }

    pub fn take_fade_out_music(&mut self) -> bool {
        std::mem::take(&mut self.fade_out_music_pending)
    }

    /// `GameManagerSetupLayout::DeletedCallback` score-record publication:
    /// copy the first side's final score/digit/category and the setup date
    /// into a fresh `TitleScoreRecord` for the result/name-entry flow.
    pub fn finalize_result_record(&self) -> ScoreRecord {
        let mut record = ScoreRecord::default_for(
            self.gm.sides[0].character_id.clamp(0, 15) as u8,
            self.gm.difficulty.clamp(0, 4) as u8,
            0,
        );
        record.score = self.gm.sides[0].runtime.score as u32;
        record.score_digit = self.gm.sides[0].runtime.value14 as i8;
        record.value_10 = 0.0;
        record.unknown_17 = 0;
        record.date.copy_from_slice(&self.result_date[..6]);
        record.unknown_27.copy_from_slice(&self.result_date[6..10]);
        record
    }

    pub fn push_sound(&mut self, id: i32, pan: i32) {
        if id >= 0 {
            self.pending_sounds.push((id, pan));
        }
    }

    pub fn stage_name(&self) -> &str {
        &self.stage.stage_name
    }

    pub fn selected_stage(&self) -> i32 {
        self.stage_index
    }

    pub fn player_score(&self, side: usize) -> i32 {
        self.gm
            .sides
            .get(side)
            .map_or(0, |s| s.runtime.score)
    }

    pub fn player_life(&self, side: usize) -> i32 {
        self.players
            .get(side)
            .map_or(0, |p| p.header.state84)
    }

    /// One fixed 60 Hz gameplay tick.
    pub fn update(
        &mut self,
        inputs: &mut InputStates,
        rng: &mut Rng,
        config: &GameConfig,
    ) {
        if self.paused {
            return;
        }
        let shared_input = inputs.shared().clone();
        let speed = self.gm.speed;
        let mut ascii_events = Vec::new();
        let ascii_break = self.ascii.on_update(
            &shared_input,
            &mut self.gm,
            &mut self.anm,
            rng,
            speed,
            0,
            0,
            config,
            &mut ascii_events,
        );
        let cleanup_requested = ascii_events
            .iter()
            .any(|event| matches!(event, AsciiEvent::CleanupGameplayState));
        self.ascii_events.extend(ascii_events);
        if cleanup_requested {
            self.cleanup_gameplay_state(rng);
        }
        if ascii_break {
            return;
        }
        if self.gm.menu_state_97c8_active == 0
            && self.gm.menu_state_a7a8_active == 0
            && self.gm.in_game_menu == 0
            && self.gm.flags & 2 == 0
            && shared_input.live_pressed(crate::core::unsorted::input::PAUSE) != 0
        {
            self.gm.in_game_menu = 1;
            self.gm.replay_pause_recorded = 1;
            self.ascii_events.push(AsciiEvent::PauseBgm(true));
            self.ascii_events.push(AsciiEvent::PlaySound {
                id: SOUND_PAUSE,
                pan: 0,
            });
        }
        self.gm.playtime_frames = self.gm.playtime_frames.wrapping_add(1);
        if self.gm.flags & 2 != 0 {
            if shared_input.word_06 != 0 {
                self.ascii_events
                    .push(AsciiEvent::SetSupervisorState(1));
            }
            self.gm.demo_frame_count = self.gm.demo_frame_count.wrapping_add(1);
            if self.gm.demo_frame_count == 6000 {
                let _ = self.screen_effects.register(
                    ScreenEffectKind::FullFadeOut,
                    120,
                    0,
                    0,
                    0,
                    0x23,
                    2,
                );
                self.fade_out_music_pending = true;
            }
            if self.gm.demo_frame_count == 6120 {
                self.ascii_events
                    .push(AsciiEvent::SetSupervisorState(1));
                return;
            }
        }
        if self.gm.in_game_menu != 0
            || self.gm.menu_state_97c8_active != 0
            || self.gm.menu_state_a7a8_active != 0
        {
            return;
        }
        if self.gm.flags & 8 != 0 {
            self.replay.playback_input_and_fps(inputs, &self.gm, config);
        }
        self.frame = self.frame.wrapping_add(1);
        self.update_counters(rng);
        if self.gm.flags & 0x1800 == 0 {
            for side in 0..2 {
                if self.background_transition_modes[side] != 0 {
                    let frames = self.background_transition_frames[side].wrapping_sub(1);
                    self.background_transition_frames[side] = frames;
                    if frames <= 0 {
                        self.background_transition_modes[side] = 0;
                        self.background_transition_frames[side] = 0;
                    } else {
                        self.background_tints[side] = match self.background_transition_modes[side] {
                            1 => 0x80F0_0000,
                            _ => 0x8030_3040,
                        };
                    }
                }
            }
        }
        self.screen_effects.update(&self.gm, rng);

        let mut stage_events = Vec::new();
        self.stage_script.update(
            &mut self.camera,
            &self.stage.script,
            self.gm.speed,
            &mut stage_events,
        );
        self.anm.set_all_camera_sources(&self.camera);
        self.background
            .update(&mut self.anm, rng, self.gm.speed);
        let frame_inputs = [self.build_player_inputs(0), self.build_player_inputs(1)];

        // 1. Players: selector AI (CPU sides) then Player::OnUpdate, followed
        //    by routing their typed events into effects/card/ex attacks.
        for (side, frame_input) in frame_inputs.iter().enumerate() {
            if let Some(player) = self.players.get_mut(side)
                && let Some(input) = inputs.states.get_mut(side)
            {
                if player.selector > 0 {
                    player.update_selector_state(input, &mut self.gm, rng, frame_input);
                }
                player.on_update(
                    input,
                    config,
                    &mut self.gm,
                    rng,
                    frame_input,
                );
            }
            let events = self
                .players
                .get_mut(side)
                .map(|p| std::mem::take(&mut p.events))
                .unwrap_or_default();
            if !events.is_empty() {
                self.route_player_events(side, events, rng, frame_input);
            }
        }

        // 2. Enemy managers run ECL/schedule/update and expose their events.
        let timing = EclTiming {
            framerate_multiplier: self.gm.speed,
            volatile_flags: 0,
        };
        for side in 0..2 {
            let focus = self.players.get(side).is_some_and(|p| p.focus_state() != 0);
            let update_state = self.players.get(side).map_or(0, |p| p.update_state);
            let enemy_inputs = EnemyUpdateInputs {
                player_focus_active: focus,
                player_update_state: update_state,
                front_transition_active: self.front_manager.transition_vm_count != 0,
                front_blocked: self.front_manager.is_blocked(),
            };
            let manager = &mut self.enemies[side];
            let program = &mut self.enemy_ecl[side];
            let _ = manager.update(
                program,
                &mut self.gm,
                rng,
                timing,
                enemy_inputs,
            );
            self.route_enemy_events(side, rng, timing, &frame_inputs[side]);
        }
        for side in 0..2 {
            let enemy_position = self.enemies[side]
                .enemies
                .iter()
                .take(ENEMY_ACTIVE_SLOTS)
                .rfind(|enemy| {
                    enemy.is_active()
                        && ((enemy.runtime.secondary_flags >> 10) & 3) == 3
                })
                .map(|enemy| enemy.runtime.world_position);
            let player_x = self.players[side].position.x;
            let origin_x = self.origins[side].x;
            self.front_manager.set_side_enemy_indicator_position(
                side,
                enemy_position,
                player_x,
                &self.gm,
                origin_x,
            );
        }

        // 3. Bullets and lasers move, collide and emit graze/cancel events.
        for side in 0..2 {
            let inputs_side = frame_inputs[side].clone();
            let etama = &mut self.etamas[side];
            let mut ctx = EtamaContext {
                game_manager: &mut self.gm,
                players: &mut self.players,
                rng,
                frame_inputs: &inputs_side,
                render_origins: self.origins,
                anm: &mut self.anm,
            };
            let _ = etama.update(&mut ctx);
            let events = std::mem::take(&mut etama.events);
            for event in events {
                match event {
                    EtamaEvent::PlaySound { id, pan } => self.push_sound(id, pan),
                    EtamaEvent::PlayPositionedSound { id, x } => {
                        self.push_sound(id, x_to_pan(x));
                    }
                }
            }
        }

        // 4. Per-side and shared effect managers.
        self.update_effect_managers(rng, &frame_inputs);

        // 5. Card attacks, the shared ExAttack controller and the global
        //    FrontFactory/message pass (native calc priority 22).
        self.update_card_attacks(rng, &frame_inputs);
        self.update_ex_attack(rng, &frame_inputs);
        let speed = self.gm.speed;
        let music_id = self.music_id;
        let front_events = self.front_manager.update(
            &shared_input,
            &mut self.gm,
            &mut self.players,
            &mut self.anm,
            rng,
            speed,
            music_id,
            &mut self.score,
            config,
        );
        for event in front_events {
            match event {
                FrontManagerEvent::LoadFrontSideScript67 => {
                    for front in &mut self.front_sides {
                        front.load_script67(&mut self.anm, rng);
                    }
                }
                FrontManagerEvent::StartScreenFade {
                    duration,
                    color,
                    countdown: _,
                } => {
                    let _ = self.screen_effects.register(
                        ScreenEffectKind::FullFadeHold,
                        duration,
                        color as i32,
                        0,
                        0,
                        35,
                        2,
                    );
                }
                FrontManagerEvent::PlaySound { id, pan } => self.push_sound(id, pan),
                FrontManagerEvent::ClearCardAttackTimer { side } => {
                    if let Some(attack) = self.card_attacks.get_mut(side) {
                        attack.timer98.set_current(0);
                    }
                }
                FrontManagerEvent::SetBackgroundTransition { side, mode, frames } => {
                    if side < 2 {
                        self.background_transition_modes[side] = mode;
                        self.background_transition_frames[side] = frames;
                    }
                }
                FrontManagerEvent::StartShake {
                    duration,
                    primary,
                    context,
                } => {
                    let _ = self.screen_effects.register(
                        ScreenEffectKind::Shake,
                        duration,
                        primary,
                        0,
                        0,
                        35,
                        context,
                    );
                }
                FrontManagerEvent::BeginAuxTransition => {
                    for front in &mut self.front_sides {
                        front.begin_aux_transition();
                    }
                }
                FrontManagerEvent::CleanupGameplayState => {
                    self.cleanup_gameplay_state(rng);
                }
                FrontManagerEvent::PlayMusic { .. }
                | FrontManagerEvent::StopMusic
                | FrontManagerEvent::FadeOutMusic { .. }
                | FrontManagerEvent::InitializeResultBonus
                | FrontManagerEvent::SetSupervisorState { .. }
                | FrontManagerEvent::SetPendingStageLabel { .. } => {}
            }
        }
        for side in 0..2 {
            let front = &mut self.front_sides[side];
            front.update(
                &self.gm,
                &self.players[side],
                &mut self.anm,
                rng,
                speed,
            );
        }

        // 6. Enemy damage, collision records and same-frame player hits.
        self.resolve_enemy_collisions(rng, &frame_inputs);
        let mut more_player_events = Vec::new();
        for side in 0..2 {
            let events = self
                .players
                .get_mut(side)
                .map(|p| std::mem::take(&mut p.events))
                .unwrap_or_default();
            for event in events {
                more_player_events.push((side, event));
            }
        }
        for (side, event) in more_player_events {
            self.route_player_events(side, vec![event], rng, &frame_inputs[side]);
        }

        // Clear any events emitted by the final player-event routing pass.
        self.flush_deferred_sounds(rng, &frame_inputs);
        if self.players[0].header.state84 <= 0
            && matches!(self.players[0].get_update_state(), 0 | 3)
        {
            self.defeated = true;
        }
        if self.replay.replay_mode == 0 {
            self.replay
                .record_input_and_fps(inputs, &self.gm, self.recorded_fps);
        }
    }

    fn update_counters(&mut self, rng: &mut Rng) {
        if !self.front_manager.is_blocked() {
            self.gm.active_frames = self.gm.active_frames.wrapping_add(1);
            let interval = self.gm.rank_step_interval.max(1);
            self.gm.rank_elapsed_frames = self.gm.rank_elapsed_frames.wrapping_add(1);
            if self.gm.rank_elapsed_frames % interval == interval - 1 {
                self.gm.rank_level = self.gm.rank_level.wrapping_add(1);
                if self.gm.rank_level > self.gm.rank_max {
                    self.gm.rank_level = self.gm.rank_max;
                }
            }
            self.gm.rank_tier_frames = self.gm.rank_tier_frames.wrapping_add(1);
            if self.gm.rank_elapsed_frames % 3600 == 3599 {
                for player in &mut self.players {
                    if player.header.state7c < 16 {
                        player.header.state7c = player.header.state7c.wrapping_add(1);
                    }
                    if player.header.state80 < 16 {
                        player.header.state80 = player.header.state80.wrapping_add(1);
                    }
                }
            }
            if self.gm.rank_tier < 6 && self.gm.rank_tier_frames % 720 == 719 {
                self.gm.rank_tier = self.gm.rank_tier.wrapping_add(1);
            }
            if self.gm.flags & 0x1800 == 0 && self.gm.sides[0].flags & 1 == 0 {
                let elapsed = self.gm.rank_elapsed_frames;
                let increase = if elapsed < 1800 {
                    3
                } else if elapsed < 3600 {
                    4
                } else if elapsed < 5400 {
                    6
                } else {
                    7
                };
                self.gm.ex_gauge_bonus = (self.gm.ex_gauge_bonus as u32)
                    .wrapping_add(increase) as i32;
            }
            if self.gm.ex_gauge_bonus > 10000 {
                self.spawn_ex_gauge_reward(rng);
            }
        }
        for side in &mut self.gm.sides {
            let mut target = side.runtime.score as u32;
            if target >= 1_000_000_000 {
                target = 999_999_999;
                side.runtime.score = 999_999_999;
            }
            if side.runtime.value04 != target {
                if target < side.runtime.value04 {
                    side.runtime.value04 = target;
                }
                let step = (side.runtime.value04.abs_diff(target) / 15).clamp(1, 578_910);
                if side.runtime.value0c < step {
                    side.runtime.value0c = step;
                }
                if side.runtime.value04.wrapping_add(side.runtime.value0c) > target {
                    side.runtime.value0c = target - side.runtime.value04;
                }
                side.runtime.value04 = side.runtime.value04.wrapping_add(side.runtime.value0c);
                if side.runtime.value04 >= target {
                    side.runtime.value0c = 0;
                    side.runtime.value04 = target;
                }
            }
        }
        if self.gm.game_mode == 0 {
            let phase = self.gm.sides[0].runtime.phase as u32;
            let threshold = 2_000_000u32
                .wrapping_mul(phase)
                .wrapping_add(1_000_000);
            if self.gm.sides[0].runtime.value04 >= threshold
                && self.gm.advance_timed_state()
            {
                self.push_sound(SOUND_EXTEND, 0);
            }
        }
        if self.gm.game_mode == 1 {
            let phase = self.gm.sides[0].runtime.phase as u32;
            let threshold = 500_000u32.wrapping_mul(phase.wrapping_add(1));
            if self.gm.sides[0].runtime.value04 >= threshold
                && self.gm.advance_timed_state()
            {
                self.push_sound(SOUND_EXTEND, 0);
            }
        }
        self.gm.stage_frame_count = self.gm.stage_frame_count.wrapping_add(1);
    }

    fn spawn_ex_gauge_reward(&mut self, rng: &mut Rng) {
        let lane_sample = rng.next_u16() % 4;
        let mut lane = i32::from(lane_sample);
        if lane == self.gm.last_spawn_lane {
            lane += 1;
            if lane >= 4 {
                lane = 0;
            }
        }
        self.gm.ex_gauge_bonus = self.gm.ex_gauge_bonus.wrapping_sub(10000);
        let position = Float3::new(0.0, -32.0, 0.0);
        self.gm.last_spawn_lane = lane;
        let timing = EclTiming {
            framerate_multiplier: self.gm.speed,
            volatile_flags: 0,
        };
        let spawn = EnemyTimelineSpawn {
            opcode: 0,
            subroutine: 19,
            position,
            life: 830,
            defeat_token_type: -2,
            score: 10000,
            mirror_movement_x: 0,
            use_opposing_ecl_manager: 0,
            item_drop_count: None,
            item_drop_extra_count: None,
            set_movement_flag: false,
        };
        for side in 0..2 {
            let index = self.enemies[side].spawn_enemy_record(
                &mut self.enemy_ecl[side],
                &mut self.gm,
                rng,
                timing,
                &spawn,
            );
            if let Some(index) = index
                && let Some(enemy) = self.enemies[side].enemies.get_mut(index)
            {
                enemy.runtime.item_drop_type = lane;
                enemy.runtime.secondary_flags |= 0x2000;
            }
        }
        self.push_sound(SOUND_WARNING, 0);
        for side in 0..2 {
            self.front_sides[side].clear_state(1, &mut self.anm, rng);
        }
    }

    fn side_has_category3(&self, side: usize) -> bool {
        self.enemies.get(side).is_some_and(|manager| {
            manager
                .enemies
                .iter()
                .take(ENEMY_ACTIVE_SLOTS)
                .any(|enemy| {
                    enemy.is_active()
                        && ((enemy.runtime.secondary_flags >> 10) & 3) == 3
                })
        })
    }

    fn build_player_inputs(&self, side: usize) -> PlayerFrameInputs {
        let opponent = 1usize.saturating_sub(side);
        let side_manager = &self.enemies[side];
        let opponent_manager = &self.enemies[opponent];
        let opponent_player = &self.players[opponent];
        let priority_position = side_manager
            .priority_enemy
            .and_then(|index| side_manager.enemies.get(index))
            .filter(|enemy| enemy.is_active())
            .map(|enemy| enemy.runtime.world_position);
        let priority_flags = side_manager
            .priority_enemy
            .and_then(|index| side_manager.enemies.get(index))
            .filter(|enemy| enemy.is_active())
            .map_or(0, |enemy| enemy.runtime.secondary_flags);
        let first_position = side_manager
            .first_active_enemy
            .and_then(|index| side_manager.enemies.get(index))
            .filter(|enemy| enemy.is_active())
            .map(|enemy| enemy.runtime.world_position);
        let priority_category3 = ((priority_flags >> 10) & 3) == 3
            || priority_flags & (1 << 13) != 0;
        PlayerFrameInputs {
            opponent_has_side_category3: self.side_has_category3(opponent),
            opponent_reward_enemy_count: opponent_manager.reward_enemy_count,
            transition_block_flag: self.front_manager.transition_block_flag(),
            front_blocked: self.front_manager.is_blocked(),
            front_transition_vm_count: self.front_manager.transition_vm_count,
            opponent_header_timer5c: opponent_player.header.timer5c.current,
            opponent_active_frame_counter: opponent_player.owner_state.active_frame_counter,
            opponent_selected_parameter: self.gm.sides[opponent].selected_parameter,
            side_active_enemy_count: side_manager.active_enemy_count,
            side_reward_enemy_count: side_manager.reward_enemy_count,
            priority_enemy_position: priority_position,
            priority_enemy_secondary_flags: priority_flags,
            side_priority_enemy_is_category3_or_indicator: priority_category3,
            first_active_enemy_position: first_position,
            framerate_multiplier: self.gm.speed,
            volatile_flags: 0,
            render_origin: self.origins[side],
        }
    }

    fn route_player_events(
        &mut self,
        side: usize,
        events: Vec<PlayerEvent>,
        rng: &mut Rng,
        frame_inputs: &PlayerFrameInputs,
    ) {
        let Self {
            gm,
            anm,
            ascii,
            players,
            effects,
            shared_effects,
            enemies,
            player_ecl,
            card_attacks,
            front_sides,
            front_manager,
            ex_attack,
            origins,
            pending_sounds,
            ..
        } = self;
        let mut ex_spawns: Vec<(i32, Float3, usize, i32)> = Vec::new();
        for event in events {
            match event {
                PlayerEvent::SpawnFixedEffect {
                    pool,
                    id,
                    position,
                    slot_index,
                    color,
                } => {
                    let origin = match pool {
                        EffectPool::Side(s) => origins.get(s).copied().unwrap_or_default(),
                        EffectPool::Shared => origins[0],
                    };
                    let mut ctx = EffectSpawnContext {
                        game_manager: gm,
                        players,
                        rng,
                        render_origin: origin,
                        anm,
                    };
                    match pool {
                        EffectPool::Side(s) => {
                            if let Some(manager) = effects.get_mut(s) {
                                manager.spawn_effect_in_fixed_slot(
                                    id, position, slot_index, color, &mut ctx,
                                );
                            }
                        }
                        EffectPool::Shared => {
                            shared_effects.spawn_effect_in_fixed_slot(
                                id, position, slot_index, color, &mut ctx,
                            );
                        }
                    }
                }
                PlayerEvent::InterruptFixedEffect { pool, slot_index } => {
                    let manager = match pool {
                        EffectPool::Side(s) => effects.get_mut(s),
                        EffectPool::Shared => Some(&mut *shared_effects),
                    };
                    if let Some(effect) = manager.and_then(|m| m.fixed_slot_effect_mut(slot_index))
                        && let Some(vm) = effect.vms.first_mut()
                    {
                        vm.pending_interrupt = 1;
                    }
                }
                PlayerEvent::DeactivateFixedEffect { pool, slot_index } => {
                    let manager = match pool {
                        EffectPool::Side(s) => effects.get_mut(s),
                        EffectPool::Shared => Some(&mut *shared_effects),
                    };
                    if let Some(effect) = manager.and_then(|m| m.fixed_slot_effect_mut(slot_index)) {
                        effect.active = 0;
                    }
                }
                PlayerEvent::SetAndExecuteScript { target, side: s, script } => {
                    if let Some(player) = players.get_mut(s) {
                        let slot = PLAYER_ANM_SLOTS[s.min(1)];
                        let script_index = usize::try_from(script.max(0)).unwrap_or(0);
                        match target {
                            PlayerVmTarget::Main => {
                                let _ = anm.set_and_execute_script_idx(
                                    slot,
                                    &mut player.main_vm,
                                    script_index,
                                    rng,
                                );
                            }
                            PlayerVmTarget::Option(index) => {
                                if let Some(option) = player.options.get_mut(index) {
                                    let _ = anm.set_and_execute_script_idx(
                                        slot,
                                        &mut option.vm,
                                        script_index,
                                        rng,
                                    );
                                }
                            }
                            PlayerVmTarget::Shot(index) => {
                                if let Some(shot) = player.shots.get_mut(index) {
                                    let _ = anm.set_and_execute_script_idx(
                                        slot,
                                        &mut shot.vm,
                                        script_index,
                                        rng,
                                    );
                                }
                            }
                            PlayerVmTarget::Tail(index) => {
                                if let Some(tail) = player.tail_states.get_mut(index) {
                                    let _ = anm.set_and_execute_script_idx(
                                        slot,
                                        &mut tail.vm,
                                        script_index,
                                        rng,
                                    );
                                }
                            }
                        }
                    }
                }
                PlayerEvent::ExecuteScript { target, side: s } => {
                    if let Some(player) = players.get_mut(s) {
                        let speed = gm.speed;
                        match target {
                            PlayerVmTarget::Main => {
                                anm.execute_script_with_timing(&mut player.main_vm, rng, speed, 0);
                            }
                            PlayerVmTarget::Option(index) => {
                                if let Some(option) = player.options.get_mut(index) {
                                    anm.execute_script_with_timing(&mut option.vm, rng, speed, 0);
                                }
                            }
                            PlayerVmTarget::Shot(index) => {
                                if let Some(shot) = player.shots.get_mut(index) {
                                    anm.execute_script_with_timing(&mut shot.vm, rng, speed, 0);
                                }
                            }
                            PlayerVmTarget::Tail(index) => {
                                if let Some(tail) = player.tail_states.get_mut(index) {
                                    anm.execute_script_with_timing(&mut tail.vm, rng, speed, 0);
                                }
                            }
                        }
                    }
                }
                PlayerEvent::PlaySound { id, pan } => {
                    if id >= 0 {
                        pending_sounds.push((id, pan));
                    }
                }
                PlayerEvent::PlayPositionedSound { id, x } => {
                    if id >= 0 {
                        pending_sounds.push((id, x_to_pan(x)));
                    }
                }
                PlayerEvent::StartCardAttack {
                    target_side,
                    callback_row,
                    attack_class,
                    value,
                    mode_path,
                } => {
                    let target = target_side.min(1);
                    let attacker = 1usize.saturating_sub(target);
                    let side_has_category3 = enemy_has_category3(&enemies[target]);
                    let other_has_category3 = enemy_has_category3(&enemies[attacker]);
                    let (side_player, other_player) = if target == 0 {
                        let (left, right) = players.split_at_mut(1);
                        (&mut left[0], &mut right[0])
                    } else {
                        let (left, right) = players.split_at_mut(1);
                        (&mut right[0], &mut left[0])
                    };
                    card_attacks[target].start_attack(
                        usize::try_from(callback_row.max(0)).unwrap_or(0),
                        attack_class,
                        value,
                        mode_path,
                        side_player,
                        other_player,
                        gm,
                        side_has_category3,
                        other_has_category3,
                    );
                }
                PlayerEvent::SpawnEffect {
                    pool,
                    id,
                    position,
                    count,
                    color,
                } => {
                    let origin = match pool {
                        EffectPool::Side(s) => origins.get(s).copied().unwrap_or_default(),
                        EffectPool::Shared => origins[0],
                    };
                    let mut ctx = EffectSpawnContext {
                        game_manager: gm,
                        players,
                        rng,
                        render_origin: origin,
                        anm,
                    };
                    match pool {
                        EffectPool::Side(s) => {
                            if let Some(manager) = effects.get_mut(s) {
                                manager.spawn_effect(id, position, count, color, &mut ctx);
                            }
                        }
                        EffectPool::Shared => {
                            shared_effects.spawn_effect(id, position, count, color, &mut ctx);
                        }
                    }
                }
                PlayerEvent::SpawnEffectWithVelocity {
                    pool,
                    id,
                    position,
                    velocity,
                    count,
                    color,
                    cancel,
                } => {
                    let origin = match pool {
                        EffectPool::Side(s) => origins.get(s).copied().unwrap_or_default(),
                        EffectPool::Shared => origins[0],
                    };
                    let mut ctx = EffectSpawnContext {
                        game_manager: gm,
                        players,
                        rng,
                        render_origin: origin,
                        anm,
                    };
                    let index = match pool {
                        EffectPool::Side(s) => effects.get_mut(s).map(|manager| {
                            manager.spawn_effect_with_velocity(
                                id, position, velocity, count, color, &mut ctx,
                            )
                        }),
                        EffectPool::Shared => Some(shared_effects.spawn_effect_with_velocity(
                            id, position, velocity, count, color, &mut ctx,
                        )),
                    };
                    if let Some(index) = index
                        && let Some(cancel) = cancel
                    {
                        let manager = match pool {
                            EffectPool::Side(s) => effects.get_mut(s),
                            EffectPool::Shared => Some(&mut *shared_effects),
                        };
                        if let Some(effect) =
                            manager.and_then(|m| m.effects.get_mut(index))
                        {
                            apply_cancel_payload(effect, cancel);
                        }
                    }
                }
                PlayerEvent::SpawnRewardEffect {
                    pool,
                    id,
                    position,
                    velocity,
                    count,
                    color,
                    value_a4,
                    value_a6,
                    scale,
                    side: reward_side,
                    delay,
                } => {
                    let origin = match pool {
                        EffectPool::Side(s) => origins.get(s).copied().unwrap_or_default(),
                        EffectPool::Shared => origins[0],
                    };
                    let mut ctx = EffectSpawnContext {
                        game_manager: gm,
                        players,
                        rng,
                        render_origin: origin,
                        anm,
                    };
                    let manager = match pool {
                        EffectPool::Side(s) => effects.get_mut(s),
                        EffectPool::Shared => Some(&mut *shared_effects),
                    };
                    if let Some(manager) = manager {
                        let index = manager.spawn_effect_with_velocity(
                            id, position, velocity, count, color, &mut ctx,
                        );
                        if let Some(effect) = manager.effects.get_mut(index) {
                            effect.set_player_reward_payload(
                                scale,
                                value_a4 as i16,
                                value_a6 as i16,
                                reward_side as i16,
                            );
                            effect.rotation_or_delay = delay;
                        }
                    }
                }
                PlayerEvent::SpawnExAttack {
                    attack_type,
                    position,
                    side: attack_side,
                    argument,
                } => {
                    ex_spawns.push((attack_type, position, attack_side, argument));
                }
                PlayerEvent::ActivateMeterVms { side: s } => {
                    if let Some(front) = front_sides.get_mut(s.min(1)) {
                        front.activate_meter_vms(anm, rng);
                    }
                }
                PlayerEvent::DeactivateMeterVms { side: s } => {
                    if let Some(front) = front_sides.get_mut(s.min(1)) {
                        front.deactivate_meter_vms();
                    }
                }
                PlayerEvent::FrontClearState { side: s, state } => {
                    if let Some(front) = front_sides.get_mut(s.min(1)) {
                        front.clear_state(state, anm, rng);
                    }
                }
                PlayerEvent::FrontSetPatternTiming { side: s, timing } => {
                    if let Some(front) = front_sides.get_mut(s.min(1)) {
                        front.set_pattern_timing(timing, anm, rng);
                    }
                }
                PlayerEvent::FrontSetTimingDigits { side: s, value } => {
                    if let Some(front) = front_sides.get_mut(s.min(1)) {
                        front.set_timing_digits(value, anm);
                    }
                }
                PlayerEvent::FrontResetPatternTiming { side: s } => {
                    if let Some(front) = front_sides.get_mut(s.min(1)) {
                        front.reset_pattern_timing(anm, rng);
                    }
                }
                PlayerEvent::FrontUpdateMeterHundreds { side: s, level } => {
                    if let Some(front) = front_sides.get_mut(s.min(1)) {
                        front.update_meter_hundreds(level, anm, rng);
                    }
                }
                PlayerEvent::SetFrontNativeTimer { side: s, timer, color } => {
                    front_manager.set_panel_flash(s.min(1), timer, color);
                }
                PlayerEvent::SelectOpponentSide { side } => {
                    let side_index = i32::try_from(side).unwrap_or(0);
                    front_manager.select_opponent_side(
                        side_index,
                        gm,
                        anm,
                        rng,
                    );
                }
                PlayerEvent::CreateScorePopup {
                    side: popup_side,
                    position,
                    value,
                    color,
                } => {
                    ascii.create_score_popup(popup_side.min(1), position, value, color);
                }
                PlayerEvent::OptionUpdateCallback { .. }
                | PlayerEvent::DeactivateStateEffect { .. } => {}
            }
        }
        for (attack_type, position, attack_side, argument) in ex_spawns {
            let mut ctx = ExAttackContext {
                game_manager: gm,
                players,
                rng,
                frame_inputs,
                render_origins: *origins,
            };
            ex_attack.spawn_parameterized(
                attack_type,
                position,
                attack_side.min(1) as i32,
                argument,
                None,
                None,
                &mut ctx,
            );
        }
        let _ = player_ecl;
        let _ = side;
    }

    fn route_enemy_events(
        &mut self,
        side: usize,
        rng: &mut Rng,
        timing: EclTiming,
        frame_inputs: &PlayerFrameInputs,
    ) {
        type AnmEvent = (usize, EclAnmEvent);
        type BulletEvent = (usize, EclBulletEvent);
        type HostEvent = (usize, EclHostEvent, Float3);
        let mut anm_events: Vec<AnmEvent> = Vec::new();
        let mut bullet_events: Vec<BulletEvent> = Vec::new();
        let mut host_events: Vec<HostEvent> = Vec::new();
        if let Some(manager) = self.enemies.get_mut(side) {
            for (index, enemy) in manager
                .enemies
                .iter_mut()
                .enumerate()
                .take(ENEMY_ACTIVE_SLOTS)
            {
                let position = enemy.runtime.position;
                for event in std::mem::take(&mut enemy.runtime.anm_events) {
                    anm_events.push((index, event));
                }
                for event in std::mem::take(&mut enemy.runtime.bullet_events) {
                    bullet_events.push((index, event));
                }
                for event in std::mem::take(&mut enemy.runtime.host_events) {
                    host_events.push((index, event, position));
                }
            }
        }
        for (index, event) in anm_events {
            self.apply_enemy_anm_event(side, index, event, rng);
        }

        let player_position = self.players.get(side).map_or(Float3::default(), |p| p.position);
        let speed = self.gm.speed;
        for (_, event) in bullet_events {
            match event {
                EclBulletEvent::SpawnBulletPattern { descriptor }
                | EclBulletEvent::SpawnBulletPatternPrimary { descriptor } => {
                    let etama = &mut self.etamas[side];
                    etama.spawn_bullet_pattern_primary(
                        &descriptor,
                        player_position,
                        speed,
                        &mut self.anm,
                        rng,
                    );
                }
                EclBulletEvent::SpawnLaserPattern { descriptor, .. } => {
                    let etama = &mut self.etamas[side];
                    etama.spawn_laser_pattern(&descriptor, player_position, &mut self.anm, rng);
                }
                EclBulletEvent::ClearBulletsForTransition => {
                    if let Some(etama) = self.etamas.get_mut(side) {
                        etama.clear_bullets_for_transition();
                    }
                }
                EclBulletEvent::SetManagerProtocolValue(value) => {
                    if let Some(etama) = self.etamas.get_mut(side) {
                        etama.cancel_item_type = value;
                    }
                }
            }
        }

        let mut spawn_requests: Vec<(usize, EclHostEvent, Float3)> = Vec::new();
        let mut ex_requests: Vec<(i32, Float3, i32, Option<Float3>, usize)> = Vec::new();
        for (index, event, origin) in host_events {
            match event {
                EclHostEvent::PlayPositionedSound { sound_id, x } => {
                    self.push_sound(sound_id, x_to_pan(x));
                }
                EclHostEvent::PlaySound { id } => self.push_sound(id, 0),
                EclHostEvent::SpawnEffect {
                    id,
                    position,
                    argument1,
                    argument2,
                    velocity,
                } => {
                    self.spawn_enemy_effect(
                        side,
                        id,
                        position,
                        argument1,
                        argument2,
                        velocity,
                        frame_inputs.render_origin,
                        rng,
                    );
                }
                EclHostEvent::SetBackgroundScriptLabel { label } => {
                    self.stage_script.pending_stage_label = label;
                }
                EclHostEvent::SetTimelineSpawnsSuppressed { value } => {
                    if let Some(manager) = self.enemies.get_mut(side) {
                        manager.timeline_spawns_suppressed = value;
                    }
                }
                EclHostEvent::RemoveBulletsInRadius { position, radius } => {
                    if let Some(etama) = self.etamas.get_mut(side) {
                        etama.remove_bullets_in_radius(position, radius);
                    }
                }
                EclHostEvent::RemoveAllBullets { mode } => {
                    if let Some(etama) = self.etamas.get_mut(side) {
                        etama.remove_all_bullets(mode);
                    }
                }
                EclHostEvent::SpawnExAttack {
                    kind,
                    position,
                    side: event_side,
                    parameter_point,
                } => {
                    ex_requests.push((kind, position, event_side, parameter_point, side));
                }
                EclHostEvent::SpawnEnemyRequest { .. } => {
                    spawn_requests.push((index, event, origin));
                }
                EclHostEvent::KillAllNonBossEnemies { .. } => {
                    if let Some(manager) = self.enemies.get_mut(side) {
                        for enemy in manager.enemies.iter_mut().take(ENEMY_ACTIVE_SLOTS) {
                            if enemy.is_active() && enemy.runtime.primary_flags & (1 << 1) == 0 {
                                enemy.runtime.primary_flags |= 1 << 8;
                            }
                        }
                    }
                }
                EclHostEvent::SetBothSideFlagBit0 { value } => {
                    for state in &mut self.gm.sides {
                        if value != 0 {
                            state.flags |= 1;
                        } else {
                            state.flags &= !1;
                        }
                    }
                }
                EclHostEvent::BossMarkerInterrupt { slot, state } => {
                    self.ascii.set_boss_marker_interrupt(slot, state as i16);
                }
                EclHostEvent::BossMarkerPosition { slot, position } => {
                    self.ascii.set_boss_marker_position(slot, position);
                }
                EclHostEvent::SetBossSlot { .. }
                | EclHostEvent::ResetBulletsForTimeStop { .. }
                | EclHostEvent::TriggerSideOwnerState { .. } => {}
            }
        }

        for (_, event, origin) in spawn_requests {
            let EclHostEvent::SpawnEnemyRequest {
                subroutine,
                position,
                life,
                defeat_token_type,
                score,
                use_opposing_ecl_manager,
                relative,
                initial_variables,
            } = event
            else {
                continue;
            };
            let mut spawn_position = position;
            if relative {
                spawn_position += origin;
            }
            let mut context = EclContext::default();
            initial_variables.copy_to_context(&mut context);
            let spawn = EnemyTimelineSpawn {
                opcode: 93,
                subroutine,
                position: spawn_position,
                life,
                defeat_token_type,
                score,
                mirror_movement_x: 0,
                use_opposing_ecl_manager: 0,
                item_drop_count: None,
                item_drop_extra_count: None,
                set_movement_flag: false,
            };
            let program = if use_opposing_ecl_manager != 0 {
                &mut self.player_ecl[1usize.saturating_sub(side)]
            } else {
                &mut self.enemy_ecl[side]
            };
            let _ = self.enemies[side].spawn_enemy(
                program,
                &mut self.gm,
                rng,
                timing,
                &spawn,
                Some(&context),
            );
        }
        for (kind, position, event_side, parameter_point, owner_side) in ex_requests {
            let side = usize::try_from(event_side).unwrap_or(owner_side).min(1);
            let mut ctx = ExAttackContext {
                game_manager: &mut self.gm,
                players: &mut self.players,
                rng,
                frame_inputs,
                render_origins: self.origins,
            };
            self.ex_attack.spawn_parameterized(
                kind,
                position,
                side as i32,
                0,
                None,
                parameter_point,
                &mut ctx,
            );
        }
    }

    fn apply_enemy_anm_event(
        &mut self,
        side: usize,
        enemy_index: usize,
        event: EclAnmEvent,
        rng: &mut Rng,
    ) {
        let alt_slot = 6usize.saturating_sub(side.min(1));
        let primary_slot = ENEMY_ANM_SLOT;
        let Some(enemy) = self
            .enemies
            .get_mut(side)
            .and_then(|m| m.enemies.get_mut(enemy_index))
        else {
            return;
        };
        match event {
            EclAnmEvent::SetMainScript { alternate, script } => {
                let slot = if alternate { alt_slot } else { primary_slot };
                if script >= 0 && self.anm.has_anm(slot) {
                    let _ = self.anm.set_and_execute_script_idx(
                        slot,
                        &mut enemy.primary_vm,
                        script as usize,
                        rng,
                    );
                }
            }
            EclAnmEvent::SetExtraScript {
                alternate,
                vm_index,
                script,
            } => {
                let slot = if alternate { alt_slot } else { primary_slot };
                if script >= 0
                    && self.anm.has_anm(slot)
                    && let Ok(index) = usize::try_from(vm_index)
                    && let Some(vm) = enemy.secondary_vms.get_mut(index)
                {
                    let _ = self.anm.set_and_execute_script_idx(
                        slot,
                        vm,
                        script as usize,
                        rng,
                    );
                }
            }
            EclAnmEvent::ClearExtraScript { vm_index } => {
                if let Ok(index) = usize::try_from(vm_index)
                    && let Some(vm) = enemy.secondary_vms.get_mut(index)
                {
                    vm.script_index = -1;
                    vm.ip = None;
                }
            }
            EclAnmEvent::PlaySpecial { alternate, script } => {
                let slot = if alternate { alt_slot } else { primary_slot };
                if script >= 0 && self.anm.has_anm(slot) {
                    let _ = self.anm.set_and_execute_script_idx(
                        slot,
                        &mut enemy.primary_vm,
                        script as usize,
                        rng,
                    );
                }
            }
            EclAnmEvent::InterruptMain { interrupt } => {
                enemy.primary_vm.pending_interrupt = interrupt;
            }
            EclAnmEvent::InterruptSecondary {
                vm_index,
                interrupt,
            } => {
                if let Ok(index) = usize::try_from(vm_index)
                    && let Some(vm) = enemy.secondary_vms.get_mut(index)
                {
                    vm.pending_interrupt = interrupt;
                }
            }
            EclAnmEvent::InitializeHorizontalTextureStrip { .. } => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_enemy_effect(
        &mut self,
        side: usize,
        id: i32,
        position: Float3,
        count: i32,
        color: u32,
        velocity: Option<Float3>,
        origin: PlayerRenderOrigin,
        rng: &mut Rng,
    ) {
        let manager = &mut self.effects[side];
        let mut ctx = EffectSpawnContext {
            game_manager: &self.gm,
            players: &self.players,
            rng,
            render_origin: origin,
            anm: &mut self.anm,
        };
        if let Some(velocity) = velocity {
            let index = manager.spawn_effect_with_velocity(
                id,
                position,
                velocity,
                count,
                color,
                &mut ctx,
            );
            if let Some(effect) = manager.effects.get_mut(index) {
                effect.position = position;
            }
        } else {
            manager.spawn_effect(id, position, count, color, &mut ctx);
        }
    }

    fn update_effect_managers(
        &mut self,
        rng: &mut Rng,
        frame_inputs: &[PlayerFrameInputs; 2],
    ) {
        for side in 0..2 {
            let inputs_side = frame_inputs[side].clone();
            let reward_counts = [
                self.enemies[0].reward_enemy_count,
                self.enemies[1].reward_enemy_count,
            ];
            let manager = &mut self.effects[side];
            let Self {
                gm,
                players,
                etamas,
                anm,
                origins,
                ..
            } = self;
            let mut ctx = EffectUpdateContext {
                game_manager: gm,
                players,
                etamas,
                rng,
                frame_inputs: &inputs_side,
                render_origins: *origins,
                anm,
                enemy_reward_counts: reward_counts,
            };
            let _ = manager.update(&mut ctx);
            let events = std::mem::take(&mut manager.events);
            let _ = manager;
            if !events.is_empty() {
                self.route_effect_events(side, events, rng, &frame_inputs[side]);
            }
        }

        let inputs_side = frame_inputs[0].clone();
        let reward_counts = [
            self.enemies[0].reward_enemy_count,
            self.enemies[1].reward_enemy_count,
        ];
        let Self {
            gm,
            players,
            etamas,
            anm,
            origins,
            shared_effects,
            ..
        } = self;
        let mut ctx = EffectUpdateContext {
            game_manager: gm,
            players,
            etamas,
            rng,
            frame_inputs: &inputs_side,
            render_origins: *origins,
            anm,
            enemy_reward_counts: reward_counts,
        };
        let _ = shared_effects.update(&mut ctx);
        let events = std::mem::take(&mut shared_effects.events);
        if !events.is_empty() {
            self.route_effect_events(2, events, rng, &frame_inputs[0]);
        }
    }

    fn route_effect_events(
        &mut self,
        pool_index: usize,
        events: Vec<EffectEvent>,
        rng: &mut Rng,
        frame_inputs: &PlayerFrameInputs,
    ) {
        let mut spawn_requests = Vec::new();
        let mut sounds = Vec::new();
        let mut player_scripts = Vec::new();
        for event in events {
            match event {
                EffectEvent::PlaySound { id, pan } => sounds.push((id, pan)),
                EffectEvent::ExecutePlayerAnmScriptOnEffectVm { side, script, .. } => {
                    player_scripts.push((side, script));
                }
                EffectEvent::SpawnEnemyFromEffect { .. } => {
                    spawn_requests.push(event);
                }
                EffectEvent::DrawTriangleFan { .. }
                | EffectEvent::DrawTriangleStrip { .. }
                | EffectEvent::DrawTexturedStrip { .. }
                | EffectEvent::DrawLineStrip { .. }
                | EffectEvent::FlushVertexBuffer { .. } => {}
            }
        }
        for (id, pan) in sounds {
            self.push_sound(id, pan);
        }
        for (side, script) in player_scripts {
            let side = side.min(1);
            if script >= 0
                && let Some(player) = self.players.get_mut(side)
            {
                let slot = PLAYER_ANM_SLOTS[side];
                let _ = self.anm.set_and_execute_script_idx(
                    slot,
                    &mut player.main_vm,
                    script as usize,
                    rng,
                );
            }
        }
        let timing = EclTiming {
            framerate_multiplier: self.gm.speed,
            volatile_flags: 0,
        };
        for event in spawn_requests {
            let EffectEvent::SpawnEnemyFromEffect {
                side,
                subroutine,
                position,
                life,
                defeat_token_type,
                score,
                mirror_movement_x,
                use_opposing_ecl_manager,
                effect_category_06_08,
                acceleration_delta,
                movement_angle,
            } = event
            else {
                continue;
            };
            let side = side.min(1);
            let spawn = EnemyTimelineSpawn {
                opcode: 0,
                subroutine,
                position,
                life,
                defeat_token_type: i32::from(defeat_token_type),
                score,
                mirror_movement_x,
                use_opposing_ecl_manager: 0,
                item_drop_count: None,
                item_drop_extra_count: None,
                set_movement_flag: false,
            };
            let program = if use_opposing_ecl_manager != 0 {
                &mut self.player_ecl[1usize.saturating_sub(side)]
            } else {
                &mut self.enemy_ecl[side]
            };
            if let Some(index) = self.enemies[side].spawn_enemy_record(
                program,
                &mut self.gm,
                rng,
                timing,
                &spawn,
            ) && let Some(enemy) = self.enemies[side].enemies.get_mut(index)
            {
                enemy.runtime.secondary_flags = (enemy.runtime.secondary_flags
                    & !(0x1C0 | 0x0C00))
                    | ((i32::from(effect_category_06_08) as u32 & 7) << 6)
                    | ((i32::from(effect_category_06_08) as u32 & 3) << 10);
                if acceleration_delta != 0.0 || movement_angle != 0.0 {
                    enemy.runtime.acceleration = acceleration_delta;
                    enemy.runtime.movement_angle = movement_angle;
                }
            }
        }
        let _ = (frame_inputs, pool_index);
    }

    fn update_card_attacks(
        &mut self,
        rng: &mut Rng,
        frame_inputs: &[PlayerFrameInputs; 2],
    ) {
        for side in 0..2 {
            let side_has_category3 = enemy_has_category3(&self.enemies[side]);
            let speed = self.gm.speed;
            let events = {
                let attack = &mut self.card_attacks[side];
                let _ = attack.update(&mut self.gm, side_has_category3, speed);
                std::mem::take(&mut attack.events)
            };
            if events.is_empty() {
                continue;
            }
            let mut spawns = Vec::new();
            for event in events {
                match event {
                    CardAttackEvent::SpawnFromCardAttack {
                        side: event_side,
                        subroutine,
                        position,
                        life,
                        defeat_token_type,
                        score,
                        mirror_movement_x,
                    } => {
                        spawns.push((
                            event_side.min(1),
                            subroutine,
                            position,
                            life,
                            defeat_token_type,
                            score,
                            mirror_movement_x,
                        ));
                    }
                    CardAttackEvent::PlaySound { id, pan } => self.push_sound(id, pan),
                    CardAttackEvent::ForceKillOpponentCategory3 { side: target } => {
                        if let Some(manager) = self.enemies.get_mut(target.min(1)) {
                            for enemy in manager.enemies.iter_mut().take(ENEMY_ACTIVE_SLOTS) {
                                if enemy.is_active()
                                    && ((enemy.runtime.secondary_flags >> 10) & 3) == 3
                                {
                                    enemy.runtime.primary_flags |= 1 << 8;
                                }
                            }
                        }
                    }
                    CardAttackEvent::SetAndExecutePresentationScript { target, script } => {
                        if script >= 0
                            && let Some(vm) = self.card_attacks[side].vm_mut(target)
                        {
                            let _ = self.anm.set_and_execute_script_idx(
                                crate::core::gui::side::FRONT_ANM_SLOT,
                                vm,
                                script as usize,
                                rng,
                            );
                        }
                    }
                    CardAttackEvent::SetMainScript {
                        side: event_side,
                        target,
                        script,
                    } => {
                        let target_side = event_side.min(1);
                        if script >= 0
                            && let Some(vm) = self.card_attacks[target_side].vm_mut(target)
                        {
                            let _ = self.anm.set_and_execute_script_idx(
                                crate::core::gui::side::FRONT_ANM_SLOT,
                                vm,
                                script as usize,
                                rng,
                            );
                        }
                    }
                    CardAttackEvent::SetPresentationSprite { target, sprite } => {
                        if let Some(vm) = self.card_attacks[side].vm_mut(target) {
                            self.anm.set_sprite(
                                crate::core::gui::side::FRONT_ANM_SLOT,
                                vm,
                                sprite,
                            );
                        }
                    }
                    CardAttackEvent::SetTextSprite { target, sprite } => {
                        if let Some(vm) = self.card_attacks[side].vm_mut(target) {
                            self.anm.set_sprite(FRONT_TEXT_ANM_SLOT, vm, sprite);
                        }
                    }
                    CardAttackEvent::DrawCenteredText { color, text, .. } => {
                        self.card_attacks[side].pending_centered_text = Some((color, text));
                    }
                    CardAttackEvent::ExecuteMainVmScript { target } => {
                        let speed = self.gm.speed;
                        if let Some(vm) = self.card_attacks[side].vm_mut(target)
                            && self
                                .anm
                                .execute_script_with_timing(vm, rng, speed, 0)
                        {
                            vm.flags &= !F_DRAW_ENABLED;
                        }
                    }
                    CardAttackEvent::ExecuteFrontAuxScript {
                        side: s,
                        vm_index,
                        script,
                    } => {
                        if let Some(front) = self.front_sides.get_mut(s.min(1)) {
                            front.execute_aux_script(vm_index, script, &mut self.anm, rng);
                        }
                    }
                    CardAttackEvent::SetBackgroundTransition { .. }
                    | CardAttackEvent::ClearSpellBackgroundState { .. }
                    | CardAttackEvent::EndCallback { .. } => {}
                }
            }
            let timing = EclTiming {
                framerate_multiplier: self.gm.speed,
                volatile_flags: 0,
            };
            for (
                target_side,
                subroutine,
                position,
                life,
                defeat_token_type,
                score,
                mirror_movement_x,
            ) in spawns
            {
                let spawn = EnemyTimelineSpawn {
                    opcode: 0,
                    subroutine,
                    position,
                    life,
                    defeat_token_type: i32::from(defeat_token_type),
                    score,
                    mirror_movement_x,
                    use_opposing_ecl_manager: 0,
                    item_drop_count: None,
                    item_drop_extra_count: None,
                    set_movement_flag: false,
                };
                let attacker_side = 1usize.saturating_sub(target_side);
                let _ = self.enemies[target_side].spawn_enemy_record(
                    &mut self.player_ecl[attacker_side],
                    &mut self.gm,
                    rng,
                    timing,
                    &spawn,
                );
            }
            let _ = frame_inputs;
        }
    }

    fn update_ex_attack(
        &mut self,
        rng: &mut Rng,
        frame_inputs: &[PlayerFrameInputs; 2],
    ) {
        let inputs_side = frame_inputs[0].clone();
        let Self {
            gm,
            players,
            ex_attack,
            origins,
            ..
        } = self;
        let mut ctx = ExAttackContext {
            game_manager: gm,
            players,
            rng,
            frame_inputs: &inputs_side,
            render_origins: *origins,
        };
        let _ = ex_attack.update(&mut ctx);
        let events = std::mem::take(&mut ex_attack.events);
        let mut sounds = Vec::new();
        let mut bullets = Vec::new();
        let mut effects = Vec::new();
        let mut enemy_spawns = Vec::new();
        let mut player_scripts = Vec::new();
        for event in events {
            match event {
                ExAttackEvent::PlaySound { id, pan } => sounds.push((id, pan)),
                ExAttackEvent::SpawnBulletPatternPrimary { side, descriptor } => {
                    bullets.push((side.min(1), true, descriptor));
                }
                ExAttackEvent::SpawnBulletPatternSecondary { side, descriptor } => {
                    bullets.push((side.min(1), false, descriptor));
                }
                ExAttackEvent::SpawnEffect {
                    side,
                    id,
                    position,
                    count,
                    color,
                } => effects.push((side.min(1), id, position, count, color)),
                ExAttackEvent::SpawnEnemyUsingOpposingEcl {
                    side,
                    subroutine,
                    position,
                    life,
                    defeat_token_type,
                    score,
                    initial_variables,
                } => enemy_spawns.push((
                    side.min(1),
                    subroutine,
                    position,
                    life,
                    defeat_token_type,
                    score,
                    initial_variables,
                )),
                ExAttackEvent::ExecutePlayerAnmScript {
                    side,
                    vm_index,
                    script,
                } => player_scripts.push((side.min(1), vm_index, script)),
                ExAttackEvent::ExecuteEffectAnmScript { .. }
                | ExAttackEvent::ExecuteMainVm { .. }
                | ExAttackEvent::ReleaseRecord { .. }
                | ExAttackEvent::DrawTriangleFan { .. }
                | ExAttackEvent::DrawLineStrip { .. }
                | ExAttackEvent::DrawTexturedTriangleFan { .. }
                | ExAttackEvent::ConvertNearbyBullets { .. } => {}
            }
        }
        for (id, pan) in sounds {
            self.push_sound(id, pan);
        }
        let speed = self.gm.speed;
        for (side, primary, descriptor) in bullets {
            let player_position = self.players[side].position;
            let etama = &mut self.etamas[side];
            if primary {
                etama.spawn_bullet_pattern_primary(
                    &descriptor,
                    player_position,
                    speed,
                    &mut self.anm,
                    rng,
                );
            } else {
                etama.spawn_bullet_pattern_secondary(
                    &descriptor,
                    player_position,
                    speed,
                    &mut self.anm,
                    rng,
                );
            }
        }
        for (side, id, position, count, color) in effects {
            self.spawn_enemy_effect(
                side,
                id,
                position,
                count,
                color,
                None,
                self.origins[side],
                rng,
            );
        }
        let timing = EclTiming {
            framerate_multiplier: speed,
            volatile_flags: 0,
        };
        for (side, subroutine, position, life, defeat_token_type, score, initial_variables) in
            enemy_spawns
        {
            let mut context = EclContext::default();
            for (slot, value) in context
                .int_variables_1c
                .iter_mut()
                .zip(initial_variables.iter().copied())
            {
                *slot = value;
            }
            let spawn = EnemyTimelineSpawn {
                opcode: 0,
                subroutine,
                position,
                life,
                defeat_token_type: i32::from(defeat_token_type),
                score,
                mirror_movement_x: 0,
                use_opposing_ecl_manager: 0,
                item_drop_count: None,
                item_drop_extra_count: None,
                set_movement_flag: false,
            };
            let program = &mut self.player_ecl[1usize.saturating_sub(side)];
            let _ = self.enemies[side].spawn_enemy(
                program,
                &mut self.gm,
                rng,
                timing,
                &spawn,
                Some(&context),
            );
        }
        for (side, vm_index, script) in player_scripts {
            if script < 0 {
                continue;
            }
            if let Some(player) = self.players.get_mut(side) {
                let slot = PLAYER_ANM_SLOTS[side];
                let vm = if vm_index == 0 {
                    &mut player.main_vm
                } else {
                    let option_index = vm_index.saturating_sub(1);
                    match player.options.get_mut(option_index) {
                        Some(option) => &mut option.vm,
                        None => continue,
                    }
                };
                let _ = self.anm.set_and_execute_script_idx(
                    slot,
                    vm,
                    script as usize,
                    rng,
                );
            }
        }
    }

    fn resolve_enemy_collisions(
        &mut self,
        rng: &mut Rng,
        frame_inputs: &[PlayerFrameInputs; 2],
    ) {
        let mut deaths: Vec<(usize, usize, i32)> = Vec::new();
        for side in 0..2 {
            {
                let player = &mut self.players[side];
                let manager = &mut self.enemies[side];
                for (index, enemy) in manager
                    .enemies
                    .iter_mut()
                    .enumerate()
                    .take(ENEMY_ACTIVE_SLOTS)
                {
                    if !enemy.is_active() {
                        continue;
                    }
                    let flags = enemy.runtime.primary_flags;
                    if flags & (1 << 2) != 0 && flags & (1 << 5) == 0 {
                        let position = enemy.runtime.world_position;
                        let hitbox = enemy.runtime.hitbox_dimensions;
                        player.append_box_record(position, hitbox, index as i32);
                    }
                    if flags & (1 << 6) == 0 {
                        continue;
                    }
                    let position = enemy.runtime.world_position;
                    let hitbox = enemy.runtime.hitbox_dimensions;
                    let mut secondary_accumulator = 0i32;
                    let damage = player.calc_damage_to_enemy(
                        position,
                        hitbox,
                        &mut secondary_accumulator,
                    );
                    let was_alive = enemy.runtime.life > 0;
                    if damage > 0 {
                        let mut final_damage = damage;
                        if enemy.runtime.damage_reduction_timer.current > 0 {
                            if flags & (1 << 1) != 0 {
                                final_damage /= 9;
                            } else {
                                final_damage = 0;
                            }
                        }
                        if final_damage > 0 && flags & (1 << 3) != 0 {
                            enemy.runtime.life =
                                enemy.runtime.life.wrapping_sub(final_damage);
                            enemy.runtime.last_damage = final_damage;
                            enemy.damage_flash_timer = 1;
                            if was_alive && enemy.runtime.life <= 0 {
                                let hit_kind = if secondary_accumulator != 0 { 2 } else { 1 };
                                deaths.push((side, index, hit_kind));
                            }
                        }
                    }
                    let old_dx = player.tracking.tracked_x - player.position.x;
                    let old_dy = player.tracking.tracked_y - player.position.y;
                    let new_dx = position.x - player.position.x;
                    let new_dy = position.y - player.position.y;
                    if old_dx * old_dx + old_dy * old_dy
                        > new_dx * new_dx + new_dy * new_dy
                    {
                        player.tracking.tracked_x = position.x;
                        player.tracking.tracked_y = position.y;
                        player.tracking.tracked_z = position.z;
                    }
                    if (position.x - player.position.x).abs() < 64.0 {
                        player.tracking.homing_target = Some(index);
                    }
                }
                let _ = player.update_stage_c(&mut self.gm, rng, &frame_inputs[side]);
            }
        }
        for (side, index, hit_kind) in deaths {
            self.handle_enemy_death_reward(side, index, hit_kind, rng, &frame_inputs[side]);
        }
    }

    fn handle_enemy_death_reward(
        &mut self,
        side: usize,
        index: usize,
        hit_kind: i32,
        rng: &mut Rng,
        frame_inputs: &PlayerFrameInputs,
    ) {
        let Some((
            world_position,
            position,
            secondary,
            effect_variant,
            sequence_index,
            defeat_token_type,
        )) = self
            .enemies
            .get(side)
            .and_then(|manager| manager.enemies.get(index))
            .filter(|enemy| enemy.is_active())
            .map(|enemy| {
                let variant = if enemy.runtime.death_effect_variant2 != 0 {
                    i32::from(enemy.runtime.death_effect_variant2)
                } else if enemy.runtime.death_effect_variant1 != 0 {
                    i32::from(enemy.runtime.death_effect_variant1)
                } else {
                    i32::from(enemy.runtime.death_effect_variant0)
                };
                (
                    enemy.runtime.world_position,
                    enemy.runtime.position,
                    enemy.runtime.secondary_flags,
                    variant,
                    enemy.sequence_index,
                    enemy.runtime.item_drop_type,
                )
            })
        else {
            return;
        };
        let pan = x_to_pan(world_position.x);
        let tier = (secondary >> 6) & 7;
        let reward_level = self
            .players
            .get(side)
            .map_or(0, |p| p.owner_state.state38.max(0));
        let add_resource = if (secondary & 0x2000) != 0 {
            self.push_sound(18, pan);
            let inputs_side = frame_inputs.clone();
            let Self { gm, players, .. } = self;
            let player = &mut players[side];
            player.apply_owner_reward(
                world_position,
                400,
                0,
                300,
                1000,
                gm,
                rng,
                &inputs_side,
            );
            player.spawn_reward_tail_state(defeat_token_type, position, &inputs_side);
            (reward_level as f32 * 0.007_812_5 + 1.0).min(2.0)
        } else {
            if (secondary & 0x0C00) != 0 {
                self.push_sound(18, pan);
                let tail_kind = rng.u32_mod(4) as i32;
                if let Some(player) = self.players.get_mut(side) {
                    player.spawn_reward_tail_state(tail_kind, position, frame_inputs);
                }
            }
            let interval = if reward_level > 10 {
                60
            } else {
                reward_level.wrapping_mul(3).wrapping_add(30)
            };
            let spread = if tier != 0 {
                0
            } else if reward_level > 24 {
                28
            } else {
                reward_level.wrapping_add(4)
            };
            let count = match tier {
                0 => 4,
                1 => 10,
                2 => 20,
                3 => 30,
                _ => 50,
            };
            let mut value = if tier == 0 {
                if reward_level > 100 {
                    3000
                } else {
                    reward_level.wrapping_mul(30).wrapping_add(10)
                }
            } else if reward_level > 50 {
                11000
            } else {
                reward_level.wrapping_add(5).wrapping_mul(200)
            };
            if hit_kind != 0 {
                value = value.wrapping_mul(2);
            }
            let inputs_side = frame_inputs.clone();
            let Self { gm, players, .. } = self;
            let player = &mut players[side];
            player.apply_owner_reward(
                world_position,
                interval,
                spread,
                count,
                value,
                gm,
                rng,
                &inputs_side,
            );
            (reward_level as f32 * 0.007_812_5 + 1.0).min(2.0)
        };
        self.push_sound(sequence_index % 2 + 2, pan);
        if let Some(player) = self.players.get_mut(side) {
            player.add_respawn_resource(add_resource);
        }
        if effect_variant >= 0 {
            self.spawn_enemy_effect(
                side,
                effect_variant + 20,
                world_position,
                1,
                u32::MAX,
                None,
                self.origins[side],
                rng,
            );
        }
    }

    fn flush_deferred_sounds(&mut self, rng: &mut Rng, frame_inputs: &[PlayerFrameInputs; 2]) {
        for (side, frame_input) in frame_inputs.iter().enumerate() {
            let events = self
                .players
                .get_mut(side)
                .map(|p| std::mem::take(&mut p.events))
                .unwrap_or_default();
            if !events.is_empty() {
                self.route_player_events(side, events, rng, frame_input);
            }
            let effect_events = std::mem::take(&mut self.effects[side].events);
            if !effect_events.is_empty() {
                self.route_effect_events(side, effect_events, rng, frame_input);
            }
        }
        let events = std::mem::take(&mut self.shared_effects.events);
        if !events.is_empty() {
            self.route_effect_events(2, events, rng, &frame_inputs[0]);
        }
    }

    /// Draw the split-screen playfield, stages, entities, bullets, effects,
    /// HUD and pause/defeat overlays into the shared recorder.
    pub fn draw(&mut self, rec: &mut Recorder) {
        let _ = self.gm.setup_on_draw(2);
        rec.set_viewport(crate::out::drawlist::FULLSCREEN);
        rec.rect(0.0, 0.0, SCREEN_W, SCREEN_H, [5, 7, 13, 255]);
        let palette = STAGE_PALETTES
            .get(self.stage_index.clamp(0, 15) as usize)
            .copied()
            .unwrap_or(STAGE_PALETTES[0]);
        for side in 0..2 {
            self.anm.configure_gameplay_viewport(side);
            self.draw_stage_panel(side, palette, rec);
        }
        for side in 0..2 {
            self.anm.configure_gameplay_viewport(side);
            self.draw_side(side, rec);
        }
        self.anm.configure_screen_viewport(2);
        self.draw_hud(rec);
        let player_positions = [self.players[0].position, self.players[1].position];
        self.ascii
            .draw_low_prio(&self.gm, &self.anm, 0, rec);
        self.ascii.draw_high_prio(
            &mut self.anm,
            &self.gm,
            &player_positions,
            self.origins,
            rec,
        );
        self.anm.flush_vertex_buffer(rec);
        self.screen_effects.draw(rec);
    }

    fn draw_stage_panel(
        &self,
        side: usize,
        _palette: [[u8; 4]; 4],
        rec: &mut Recorder,
    ) {
        let origin = self.origins[side];
        let x = origin.x as f32;
        let y = origin.y as f32;
        rec.set_viewport(crate::out::drawlist::Rect::new(
            x, y, PLAYFIELD_W, PLAYFIELD_H,
        ));
        self.background.draw(
            &self.stage,
            &self.anm,
            &self.camera,
            &self.stage_script,
            origin,
            rec,
        );
        if self.background_tints[side] >> 24 != 0 {
            rec.rect(
                x,
                y,
                PLAYFIELD_W,
                PLAYFIELD_H,
                d3d_to_rgba(self.background_tints[side]),
            );
        }
        rec.set_viewport(crate::out::drawlist::FULLSCREEN);
        let outer = [112, 134, 156, 255];
        rec.rect(x - 2.0, y - 2.0, PLAYFIELD_W + 4.0, 2.0, outer);
        rec.rect(x - 2.0, y + PLAYFIELD_H, PLAYFIELD_W + 4.0, 2.0, outer);
        rec.rect(x - 2.0, y - 2.0, 2.0, PLAYFIELD_H + 4.0, outer);
        rec.rect(x + PLAYFIELD_W, y - 2.0, 2.0, PLAYFIELD_H + 4.0, outer);
        if side == 0 {
            rec.rect(x + PLAYFIELD_W + 8.0, 12.0, 2.0, 456.0, [72, 98, 120, 255]);
        }
        let focus_color = if side == 0 {
            [140, 230, 255, 255]
        } else {
            [255, 170, 190, 255]
        };
        rec.rect(x, y, PLAYFIELD_W, 2.0, focus_color);
        rec.rect(x, y + PLAYFIELD_H - 2.0, PLAYFIELD_W, 2.0, focus_color);
        rec.rect(x, y, 2.0, PLAYFIELD_H, focus_color);
        rec.rect(x + PLAYFIELD_W - 2.0, y, 2.0, PLAYFIELD_H, focus_color);
    }

    fn draw_side(&mut self, side: usize, rec: &mut Recorder) {
        let origin = self.origins[side];
        rec.set_viewport(crate::out::drawlist::Rect::new(
            origin.x as f32,
            origin.y as f32,
            PLAYFIELD_W,
            PLAYFIELD_H,
        ));

        // Player shots.
        if let Some(player) = self.players.get_mut(side) {
            player.prepare_active_shot_draw(&self.gm, origin, false);
            for shot in player.shots.iter().take(PLAYER_SHOT_COUNT) {
                if shot.state == 1 {
                    self.anm.draw_2d(&shot.vm, rec);
                }
            }
            player.prepare_active_shot_draw(&self.gm, origin, true);
            for shot in player.shots.iter().take(PLAYER_SHOT_COUNT) {
                if shot.state == 2 {
                    self.anm.draw_2d(&shot.vm, rec);
                }
            }
        }

        // Enemies in native draw-group order.
        for group in 0..4usize {
            let indices = self.enemies[side].draw_group_heads[group].clone();
            for index in indices {
                let Some(enemy) = self.enemies[side].enemies.get_mut(index) else {
                    continue;
                };
                if !enemy.is_active() {
                    continue;
                }
                draw_enemy(enemy, &self.gm, origin, &self.anm, rec);
            }
        }

        // Bullets and lasers.
        let etama = &mut self.etamas[side];
        etama.draw(&self.gm, origin, &self.anm, rec);

        // Effects (default layer, then bullet-layer effects).
        let events = {
            let manager = &mut self.effects[side];
            let _ = manager.draw(&self.gm, origin, &self.anm, rec);
            std::mem::take(&mut manager.events)
        };
        self.anm.flush_vertex_buffer(rec);
        draw_effect_events(&self.effects[side], &events, rec);

        // Player sprite and tails.
        if let Some(player) = self.players.get_mut(side) {
            let screen_x = self.gm.transform_popup_x(origin.x, player.position.x);
            let screen_y = self.gm.transform_popup_y(origin.y, player.position.y);
            player.main_vm.pos = Float3::new(screen_x, screen_y, 0.1);
            if self.anm.sprite_has_texture(&player.main_vm) {
                self.anm.draw_2d(&player.main_vm, rec);
            } else {
                self.anm.flush_vertex_buffer(rec);
                draw_player_fallback(player, screen_x, screen_y, rec);
            }
            for tail in &mut player.tail_states {
                if tail.active == 0 {
                    continue;
                }
                tail.vm.pos = Float3::new(
                    self.gm.transform_popup_x(origin.x, tail.position.x),
                    self.gm.transform_popup_y(origin.y, tail.position.y),
                    0.15,
                );
                self.anm.draw_2d(&tail.vm, rec);
            }
        }

        let events = {
            let manager = &mut self.effects[side];
            let _ = manager.draw_bullet_layer_effects(&self.gm, origin, &self.anm, rec);
            std::mem::take(&mut manager.events)
        };
        self.anm.flush_vertex_buffer(rec);
        draw_effect_events(&self.effects[side], &events, rec);

        // CardAttack presentation VMs and centered spell-cut-in text.
        let pending_text = self
            .card_attacks
            .get_mut(side)
            .and_then(|attack| attack.pending_centered_text.clone());
        if let Some((color, text)) = pending_text
            && let Some(attack) = self.card_attacks.get_mut(side)
        {
            self.anm.draw_text_centered(
                &mut attack.main_vms[1],
                color,
                0,
                text.as_bytes(),
                rec,
            );
        }
        if let Some(attack) = self.card_attacks.get_mut(side) {
            attack.prepare_draw(&self.gm, origin);
            if attack.main_vms[0].flags & F_DRAW_ENABLED != 0 {
                self.anm.draw_no_rotation(&attack.main_vms[0], rec);
                self.anm.draw_no_rotation(&attack.main_vms[1], rec);
            }
            for vm in &attack.secondary_vms {
                if vm.flags & F_DRAW_ENABLED != 0 {
                    self.anm.draw_no_rotation(vm, rec);
                }
            }
        }
        self.anm.flush_vertex_buffer(rec);
    }

    fn draw_hud(&mut self, rec: &mut Recorder) {
        for side in 0..2 {
            let origin = self.origins[side];
            rec.set_viewport(crate::out::drawlist::Rect::new(
                origin.x as f32,
                origin.y as f32,
                PLAYFIELD_W,
                PLAYFIELD_H,
            ));
            self.front_sides[side].draw(
                &self.gm,
                &self.players[side],
                &self.anm,
                origin,
                rec,
            );
        }
        rec.set_viewport(crate::out::drawlist::FULLSCREEN);
        self.ascii.reset_strings();
        self.ascii.space_width = 9.0;
        self.front_manager.draw(
            &self.gm,
            &self.players,
            &self.anm,
            &mut self.ascii,
            rec,
        );
        let events = {
            let _ = self
                .shared_effects
                .draw_shared(&self.gm, self.origins[0], &self.anm, rec);
            std::mem::take(&mut self.shared_effects.events)
        };
        self.anm.flush_vertex_buffer(rec);
        draw_effect_events(&self.shared_effects, &events, rec);
        self.anm.flush_vertex_buffer(rec);
    }
}

fn x_to_pan(x: f32) -> i32 {
    let value = (x / 144.0 * 1000.0) as i32;
    value.clamp(-1000, 1000)
}

fn apply_cancel_payload(
    effect: &mut crate::core::effect::Effect,
    cancel: BulletCancelPayload,
) {
    effect.set_cancel_payload(
        cancel.bullet_speed,
        cancel.bullet_type,
        cancel.color,
        cancel.side as i16,
        i16::from(cancel.extra_attribute),
    );
}

fn enemy_has_category3(manager: &EnemyManager) -> bool {
    manager
        .enemies
        .iter()
        .take(ENEMY_ACTIVE_SLOTS)
        .any(|enemy| {
            enemy.is_active() && ((enemy.runtime.secondary_flags >> 10) & 3) == 3
        })
}

fn load_front_messages(
    archive: &Archive,
    game_mode2: bool,
    side0_character: i32,
    side1_character: i32,
) -> (Option<MessageFile>, Option<MessageFile>) {
    let side0 = side0_character.clamp(0, 15);
    let side1 = side1_character.clamp(0, 15);
    let load = |name: String| {
        archive
            .read(&name)
            .ok()
            .and_then(|bytes| MessageFile::parse(bytes).ok())
    };
    if game_mode2 {
        (
            load(format!("pl{side0:02}_match.msg")),
            load(format!("pl{side1:02}_match.msg")),
        )
    } else {
        (load(format!("pl{side0:02}.msg")), None)
    }
}

fn load_anm(
    manager: &mut AnmManager,
    slot: usize,
    path: &str,
    archive: &Archive,
    rec: &mut Recorder,
) -> Result<()> {
    let bytes = archive
        .read(path)
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("read {path}"))?;
    manager
        .load_anm(slot, path, &bytes, archive, rec)
        .with_context(|| format!("load {path}"))
}

pub fn stage_paths(value_f4: i32) -> (&'static str, &'static str) {
    STAGE_FILES
        .get(value_f4.clamp(0, 15) as usize)
        .copied()
        .unwrap_or(STAGE_FILES[0])
}

pub fn enemy_anm_path(value_f4: i32) -> &'static str {
    match value_f4 {
        0 | 3 | 7 => "enemy1.anm",
        12 | 15 => "enemy13.anm",
        _ => "enemy.anm",
    }
}

fn reset_game_manager_setup(
    gm: &mut GameManagerState,
    config: &GameConfig,
    rng: &Rng,
) {
    gm.initialize_coordinate_bounds();
    gm.flags |= 4;
    gm.flags &= !0x1800;
    gm.last_spawn_lane = -1;
    gm.active_frames = 0;
    gm.stage_frame_count = 0;
    gm.instruction_mask = 0xff;
    gm.rank_tier = 2;
    gm.rank_tier_frames = 0;
    gm.ex_gauge_bonus = 0;
    gm.demo_frame_count = 0;
    gm.rank_min = 0;
    gm.speed = 1.0;
    gm.gameplay_setup_state = 0;
    gm.in_game_menu = 0;
    gm.menu_state_97c8_active = 0;
    gm.menu_state_a7a8_active = 0;
    gm.sides[0].runtime.value00 = if gm.game_mode == 0 {
        f32::from(config.value_ac) + 2.0
    } else {
        0.0
    };
    gm.sides[0].runtime.value14 = 0;
    gm.sides[1].runtime.value00 = 0.0;
    gm.sides[1].runtime.value14 = 0;
    gm.seed = rng.seed;
    gm.seed_copy = rng.seed;
    gm.runtime_values[0] = gm.rank_min;
    gm.runtime_values[1] = if gm.game_mode == 2 { 2 } else { 1 };
    gm.runtime_values[2] = 0;
    gm.runtime_values[3] = 0;
}

fn apply_rank_setup(gm: &mut GameManagerState) {
    let game_mode2 = gm.game_mode == 2;
    let stage = gm.stage_number;
    match gm.difficulty {
        0 => {
            gm.rank_level = 1;
            gm.rank_step_interval = 1800;
            gm.rank_max = if game_mode2 { 16 } else { stage / 2 + 6 };
        }
        1 => {
            gm.rank_level = 1;
            gm.rank_step_interval = if game_mode2 { 900 } else { 1200 };
            if !game_mode2 {
                gm.rank_level = stage + 1;
                gm.rank_max = stage + 10;
            } else {
                gm.rank_max = 20;
            }
        }
        2 => {
            gm.rank_level = 6;
            gm.rank_step_interval = if game_mode2 { 720 } else { 900 };
            if game_mode2 {
                gm.rank_max = 22;
            } else {
                gm.rank_level = stage + 3;
                gm.rank_max = stage / 2 + 15;
            }
        }
        3 => {
            gm.rank_level = 8;
            gm.rank_step_interval = if game_mode2 { 900 } else { 720 };
            if game_mode2 {
                gm.rank_max = 22;
            } else {
                gm.rank_level = stage + 6;
                gm.rank_max = stage / 2 + 17;
            }
        }
        _ => {
            gm.rank_level = 18;
            gm.rank_step_interval = 600;
            gm.rank_max = 22;
        }
    }
    gm.rank_level = gm.rank_level.max(1);
    gm.rank_elapsed_frames = 0;
    gm.playtime_frames = 0;
    gm.replay_pause_recorded = 0;
}

/// Apply `GameManagerSetupLayout::OnUpdate` / `GameplaySetupThread` setup
/// semantics to the title handoff snapshot.
pub fn prepare_game_manager(
    gm: &mut GameManagerState,
    config: &GameConfig,
    rng: &mut Rng,
    score: &mut ScoreData,
) {
    reset_game_manager_setup(gm, config, rng);
    gm.select_opponent_configuration(rng, score, false);
    apply_rank_setup(gm);
}

fn draw_enemy(
    enemy: &mut Enemy,
    gm: &GameManagerState,
    origin: PlayerRenderOrigin,
    anm: &AnmManager,
    rec: &mut Recorder,
) {
    let world = enemy.runtime.world_position;
    let primary_rotation = enemy.runtime.movement_angle;
    if enemy.runtime.primary_flags & (1 << 22) != 0 {
        enemy.primary_vm.set_z_rotation(primary_rotation);
    }
    let pos = Float3::new(
        gm.transform_popup_x(origin.x, world.x + enemy.primary_vm.pos2.x),
        gm.transform_popup_y(origin.y, world.y + enemy.primary_vm.pos2.y),
        0.25,
    );
    enemy.primary_vm.pos = pos;
    if enemy.runtime.primary_flags & (1 << 4) == 0
        && enemy.runtime.primary_flags & (1 << 5) == 0
    {
        if anm.sprite_has_texture(&enemy.primary_vm) {
            anm.draw_2d(&enemy.primary_vm, rec);
        } else {
            let flash = enemy.damage_flash_timer != 0;
            let body = if flash {
                [255, 235, 220, 255]
            } else {
                [236, 88, 110, 255]
            };
            rec.rect(pos.x - 11.0, pos.y - 11.0, 22.0, 22.0, body);
            rec.rect(pos.x - 7.0, pos.y - 7.0, 14.0, 14.0, [255, 220, 150, 255]);
            rec.rect(pos.x - 3.0, pos.y - 3.0, 6.0, 6.0, [90, 20, 40, 255]);
            if enemy.runtime.max_life > 0 {
                let ratio = enemy.runtime.life.max(0) as f32
                    / enemy.runtime.max_life as f32;
                rec.rect(pos.x - 13.0, pos.y - 18.0, 26.0, 3.0, [28, 14, 18, 220]);
                rec.rect(
                    pos.x - 13.0,
                    pos.y - 18.0,
                    26.0 * ratio.clamp(0.0, 1.0),
                    3.0,
                    [110, 255, 150, 255],
                );
            }
        }
    }
    for (secondary_index, vm) in enemy.secondary_vms.iter_mut().enumerate() {
        if vm.script_index < 0 {
            continue;
        }
        if vm.vm_type != 0 {
            vm.set_z_rotation(if secondary_index == 0 {
                primary_rotation
            } else {
                -primary_rotation
            });
        }
        let offset = if enemy.runtime.secondary_flags & (1 << 5) != 0 {
            enemy.primary_vm.pos2
        } else {
            vm.pos2
        };
        vm.pos = Float3::new(
            gm.transform_popup_x(origin.x, world.x + offset.x),
            gm.transform_popup_y(origin.y, world.y + offset.y),
            0.3,
        );
        anm.draw_2d(vm, rec);
    }
}

fn draw_player_fallback(
    player: &PlayerState,
    x: f32,
    y: f32,
    rec: &mut Recorder,
) {
    let alpha = player.main_vm.color1[3];
    let body = if player.side_index == 0 {
        [80, 190, 255, alpha]
    } else {
        [255, 120, 170, alpha]
    };
    rec.rect(x - 8.0, y - 12.0, 16.0, 24.0, body);
    rec.rect(x - 4.0, y - 16.0, 8.0, 8.0, [255, 240, 220, alpha]);
    rec.rect(x - 3.0, y - 4.0, 6.0, 6.0, [255, 255, 255, alpha]);
    if player.focus_state() != 0 {
        let ring = [255, 255, 200, 160];
        rec.rect(x - 14.0, y - 14.0, 28.0, 2.0, ring);
        rec.rect(x - 14.0, y + 12.0, 28.0, 2.0, ring);
        rec.rect(x - 14.0, y - 14.0, 2.0, 28.0, ring);
        rec.rect(x + 12.0, y - 14.0, 2.0, 28.0, ring);
    }
}

fn d3d_to_rgba(color: u32) -> [u8; 4] {
    let b = color.to_le_bytes();
    [b[2], b[1], b[0], b[3]]
}

fn effect_vertex_to_screen(v: &EffectVertex) -> Vertex {
    Vertex::screen(v.pos.x, v.pos.y, v.pos.z, [0.0, 0.0], d3d_to_rgba(v.diffuse))
}

fn ring_vertex_to_screen(v: &EffectRingVertex) -> Vertex {
    Vertex::screen(v.pos.x, v.pos.y, v.pos.z, [v.u, v.v], d3d_to_rgba(v.diffuse))
}

fn draw_effect_events(
    manager: &EffectManager,
    events: &[EffectEvent],
    rec: &mut Recorder,
) {
    let mut draw: EffectDrawEvents = Vec::new();
    for event in events {
        if let EffectEvent::DrawTriangleFan {
            effect_index,
            vertex_offset,
            vertex_count,
        } = event
        {
            draw.push((
                *effect_index,
                EffectEvent::DrawTriangleFan {
                    effect_index: *effect_index,
                    vertex_offset: *vertex_offset,
                    vertex_count: *vertex_count,
                },
            ));
        }
    }
    for (index, event) in draw {
        let Some(effect) = manager.effects.get(index) else {
            continue;
        };
        if let EffectEvent::DrawTriangleFan {
            vertex_offset,
            vertex_count,
            ..
        } = event
        {
            match &effect.vertices {
                EffectVertices::Flat(vertices) => {
                    let start = vertex_offset;
                    let end = start.saturating_add(vertex_count as usize);
                    let converted: Vec<Vertex> = vertices
                        .get(start..end)
                        .unwrap_or(&[])
                        .iter()
                        .map(effect_vertex_to_screen)
                        .collect();
                    if converted.len() >= 3 {
                        rec.fan(Blend::Add, &converted);
                    }
                }
                EffectVertices::Ring(vertices) => {
                    let start = vertex_offset;
                    let end = start.saturating_add(vertex_count as usize);
                    let converted: Vec<Vertex> = vertices
                        .get(start..end)
                        .unwrap_or(&[])
                        .iter()
                        .map(ring_vertex_to_screen)
                        .collect();
                    if converted.len() >= 3 {
                        rec.fan(Blend::Add, &converted);
                    }
                }
                EffectVertices::Type34(vertices) => {
                    let converted: Vec<Vertex> = vertices
                        .fan54
                        .get(vertex_offset..vertex_offset.saturating_add(vertex_count as usize))
                        .unwrap_or(&[])
                        .iter()
                        .map(effect_vertex_to_screen)
                        .collect();
                    if converted.len() >= 3 {
                        rec.fan(Blend::Add, &converted);
                    }
                }
                EffectVertices::None => {}
            }
        }
    }

    // Triangle strips and ring strips are rendered as additive quads.
    for event in events {
        match event {
            EffectEvent::DrawTriangleStrip {
                effect_index,
                vertex_offset,
                vertex_count,
            } => {
                let Some(effect) = manager.effects.get(*effect_index) else {
                    continue;
                };
                let EffectVertices::Flat(vertices) = &effect.vertices else {
                    continue;
                };
                let segments = (*vertex_count as usize) / 2;
                let base = *vertex_offset;
                for column in 0..segments.saturating_sub(1) {
                    let i0 = base + column * 2;
                    let i1 = i0 + 1;
                    let i2 = i0 + 2;
                    let i3 = i0 + 3;
                    let (Some(a), Some(b), Some(c), Some(d)) = (
                        vertices.get(i0),
                        vertices.get(i1),
                        vertices.get(i2),
                        vertices.get(i3),
                    ) else {
                        continue;
                    };
                    let corners = [
                        [a.pos.x, a.pos.y],
                        [c.pos.x, c.pos.y],
                        [b.pos.x, b.pos.y],
                        [d.pos.x, d.pos.y],
                    ];
                    let color = d3d_to_rgba(a.diffuse);
                    if color[3] == 0 {
                        continue;
                    }
                    rec.solid_quad(Blend::Add, corners, color);
                }
            }
            EffectEvent::DrawTexturedStrip {
                effect_index,
                vertex_count,
            } => {
                let Some(effect) = manager.effects.get(*effect_index) else {
                    continue;
                };
                let EffectVertices::Ring(vertices) = &effect.vertices else {
                    continue;
                };
                let segments = (*vertex_count as usize) / 2;
                for segment in 0..segments.saturating_sub(1) {
                    let o0 = &vertices[segment * 2];
                    let i0 = &vertices[segment * 2 + 1];
                    let o1 = &vertices[(segment + 1) * 2];
                    let i1 = &vertices[(segment + 1) * 2 + 1];
                    let corners = [
                        [o0.pos.x, o0.pos.y],
                        [o1.pos.x, o1.pos.y],
                        [i0.pos.x, i0.pos.y],
                        [i1.pos.x, i1.pos.y],
                    ];
                    let color = d3d_to_rgba(o0.diffuse);
                    rec.solid_quad(Blend::Add, corners, color);
                }
            }
            EffectEvent::DrawTriangleFan { .. }
            | EffectEvent::DrawLineStrip { .. }
            | EffectEvent::FlushVertexBuffer { .. }
            | EffectEvent::PlaySound { .. }
            | EffectEvent::ExecutePlayerAnmScriptOnEffectVm { .. }
            | EffectEvent::SpawnEnemyFromEffect { .. } => {}
        }
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::core::unsorted::input::{LEFT, SHOT};
    use crate::formats::sjis::SjisString;
    use crate::formats::sht::{ShtDescriptor, ShtPowerLevel};

    fn empty_sht() -> ShtFile {
        ShtFile {
            shot_power_level_count: 1,
            hurtbox_size: 2.0,
            graze_box_size: 12.0,
            item_collection_box_size: 24.0,
            normal_axis_speed: 4.0,
            focused_axis_speed: 2.0,
            normal_diagonal_speed: 4.0 * std::f32::consts::FRAC_1_SQRT_2,
            focused_diagonal_speed: 2.0 * std::f32::consts::FRAC_1_SQRT_2,
            charge_rate: 1.0,
            shot_duration: 30.0,
            mode_path0: SjisString::default(),
            mode_path1: SjisString::default(),
            mode_path2: SjisString::default(),
            levels: vec![ShtPowerLevel {
                descriptors: vec![ShtDescriptor {
                    fire_interval: -1,
                    ..Default::default()
                }],
                unknown_04: 0,
            }],
        }
    }

    fn test_gameplay() -> (Box<Gameplay>, InputStates, Rng, GameConfig) {
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        gm.game_mode = 0;
        gm.difficulty = 1;
        gm.sides[0].character_id = 0;
        gm.sides[1].character_id = 1;
        gm.side0_life_setting = 10;
        gm.side1_life_setting = 10;
        gm.instruction_mask = 0xff;
        gm.speed = 1.0;
        gm.rank_level = 1;
        gm.rank_step_interval = 1200;
        gm.rank_max = 10;
        let mut rng = Rng::new(7);
        let mut players = Vec::new();
        for side in 0..2 {
            let mut player = PlayerState::new(side, 0, 0);
            player.owner_state.reward_callback = side as u32;
            player.initialize_added(empty_sht(), &mut gm, &mut rng);
            player.position = Float3::new(0.0, 384.0, 0.49);
            player.previous_position = player.position;
            player.set_update_state(3);
            player.timer303c8.set_current(1);
            players.push(player);
        }
        let players: [PlayerState; 2] = players.try_into().expect("two players");
        let ecl = EclFile::parse(vec![0x00, 0x09, 0, 0, 0, 0, 0, 0]).expect("empty ECL");
        let mut card_attacks = [CardAttack::new(0), CardAttack::new(1)];
        for attack in &mut card_attacks {
            attack.refresh_resource();
        }
        let mut ex_attack = ExAttackController::new();
        ex_attack.added_callback(&gm);
        let stage = Std {
            quad_count: 0,
            stage_name: "test".to_owned(),
            song_names: std::array::from_fn(|_| String::new()),
            song_paths: std::array::from_fn(|_| String::new()),
            objects: Vec::new(),
            instances: Vec::new(),
            script: Vec::new(),
        };
        let mut anm = AnmManager::new();
        let background = StageBackground::new(&stage, &mut anm, &mut rng);
        let front_sides = [FrontSide::new(0), FrontSide::new(1)];
        let front_manager = FrontManager::new();
        let gameplay = Box::new(Gameplay {
            gm,
            anm,
            ascii: AsciiManager::new(),
            players,
            etamas: [EtamaController::new(0), EtamaController::new(1)],
            effects: [
                EffectManager::new(0, 4, 1),
                EffectManager::new(1, 4, 1),
            ],
            shared_effects: EffectManager::new(2, 4, 1),
            screen_effects: ScreenEffectManager::new(),
            replay: ReplayManager::new(),
            enemies: [EnemyManager::new(0), EnemyManager::new(1)],
            enemy_ecl: [ecl.clone(), ecl.clone()],
            player_ecl: [ecl.clone(), ecl],
            card_attacks,
            front_sides,
            front_manager,
            ex_attack,
            stage,
            stage_script: StageScriptState::default(),
            camera: CameraState::default(),
            background,
            origins: SIDE_ORIGINS,
            frame: 0,
            paused: false,
            defeated: false,
            stage_index: 0,
            music_id: 2,
            focus_modes: [0, 0],
            recorded_fps: 60,
            score: ScoreData::default(),
            background_transition_modes: [0; 2],
            background_transition_frames: [0; 2],
            background_tints: [0; 2],
            result_date: *b"00/00/00\0\0",
            pending_sounds: Vec::new(),
            ascii_events: Vec::new(),
            fade_out_music_pending: false,
        });
        (
            gameplay,
            InputStates::new(),
            rng,
            GameConfig::initialize(),
        )
    }

    #[test]
    fn stage_and_enemy_resource_tables_match_background_rules() {
        assert_eq!(stage_paths(0), ("world01.anm", "world01.std"));
        assert_eq!(stage_paths(1), ("world00.anm", "world00.std"));
        assert_eq!(stage_paths(15), ("world13.anm", "world13m.std"));
        assert_eq!(stage_paths(-5), ("world01.anm", "world01.std"));
        assert_eq!(stage_paths(99), ("world13.anm", "world13m.std"));
        for value in [0, 3, 7] {
            assert_eq!(enemy_anm_path(value), "enemy1.anm");
        }
        for value in [12, 15] {
            assert_eq!(enemy_anm_path(value), "enemy13.anm");
        }
        assert_eq!(enemy_anm_path(4), "enemy.anm");
    }

    #[test]
    fn card_attack_presentation_events_store_centered_spell_text() {
        let (mut gameplay, _, mut rng, _) = test_gameplay();
        gameplay.card_attacks[0]
            .events
            .push(CardAttackEvent::DrawCenteredText {
                target: crate::core::spellcard::CardAttackVmTarget::Main(1),
                color: crate::core::spellcard::CARD_ATTACK_PRESENTATION_COLOR,
                text: crate::formats::sjis::SjisString(b"Spell".to_vec()),
            });
        let frame_inputs = [PlayerFrameInputs::default(), PlayerFrameInputs::default()];
        gameplay.update_card_attacks(&mut rng, &frame_inputs);
        assert_eq!(
            gameplay.card_attacks[0].pending_centered_text,
            Some((
                crate::core::spellcard::CARD_ATTACK_PRESENTATION_COLOR,
                crate::formats::sjis::SjisString(b"Spell".to_vec())
            ))
        );
    }

    #[test]
    fn prepare_game_manager_selects_first_story_opponent_and_rank() {
        let mut gm = GameManagerState::default();
        gm.game_mode = 0;
        gm.difficulty = 1;
        gm.stage_number = 0;
        gm.sides[0].character_id = 0;
        gm.sides[0].selector = 0;
        gm.sides[1].selector = 1;
        gm.side0_life_setting = 10;
        gm.side1_life_setting = 10;
        let mut rng = Rng::new(1);
        let mut score = ScoreData::default();
        let cfg = GameConfig::initialize();
        prepare_game_manager(&mut gm, &cfg, &mut rng, &mut score);
        assert_eq!(gm.selected_entry.key00, 0);
        assert!(matches!(gm.sides[1].character_id, 5 | 7));
        assert!(matches!(gm.value_f4, 4 | 6));
        assert_eq!(gm.playfield_width, 288.0);
        assert_eq!(gm.playfield_height, 448.0);
        assert_eq!(gm.flags & 0x1800, 0);
        assert!(gm.rank_level >= 1);
        assert!(gm.rank_max >= gm.rank_level);
        assert!(gm.rank_step_interval > 0);
        let (_, std_path) = stage_paths(gm.value_f4);
        assert!(std_path.starts_with("world"));
        assert!(std_path.ends_with(".std"));
    }

    fn test_enemy_program() -> EclFile {
        let mut data = Vec::new();
        data.extend_from_slice(&crate::formats::ecl::VERSION.to_le_bytes());
        data.extend_from_slice(&20i16.to_le_bytes());
        data.extend_from_slice(&0i16.to_le_bytes());
        let code_offset = 8u32 + 20 * 4;
        for _ in 0..20 {
            data.extend_from_slice(&code_offset.to_le_bytes());
        }
        // time 0: SET_INT local0 = 1 (stride 20)
        data.extend_from_slice(&0i32.to_le_bytes());
        data.extend_from_slice(&6i16.to_le_bytes());
        data.extend_from_slice(&20u16.to_le_bytes());
        data.push(0);
        data.push(0xff);
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&10000u32.to_le_bytes());
        data.extend_from_slice(&1u32.to_le_bytes());
        // time 5: TERMINATE (stride 12)
        data.extend_from_slice(&5i32.to_le_bytes());
        data.extend_from_slice(&1i16.to_le_bytes());
        data.extend_from_slice(&12u16.to_le_bytes());
        data.push(0);
        data.push(0xff);
        data.extend_from_slice(&0u16.to_le_bytes());
        EclFile::parse(data).expect("enemy program")
    }

    #[test]
    fn timed_state_and_result_record_handoff_work() {
        let (mut gameplay, mut inputs, mut rng, cfg) = test_gameplay();
        gameplay.gm.game_mode = 0;
        gameplay.gm.sides[0].runtime.phase = 0;
        gameplay.gm.sides[0].runtime.value00 = 0.0;
        gameplay.gm.sides[0].runtime.score = 2_000_000;
        gameplay.gm.sides[0].runtime.value04 = 2_000_000;
        gameplay.update(&mut inputs, &mut rng, &cfg);
        assert_eq!(gameplay.gm.sides[0].runtime.value00, 1.0);
        assert_eq!(gameplay.gm.sides[0].runtime.phase, 1);
        assert!(gameplay.take_sounds().contains(&(SOUND_EXTEND, 0)));
        assert_eq!(gameplay.gm.stage_frame_count, 1);

        gameplay.result_date = *b"05/03/09\0\0";
        gameplay.gm.sides[0].character_id = 3;
        gameplay.gm.difficulty = 2;
        gameplay.gm.sides[0].runtime.score = 123_456;
        gameplay.gm.sides[0].runtime.value14 = 2;
        let record = gameplay.finalize_result_record();
        assert_eq!(record.category0, 3);
        assert_eq!(record.category1, 2);
        assert_eq!(record.score, 123_456);
        assert_eq!(record.score_digit, 2);
        assert_eq!(&record.date, b"05/03/");
        assert_eq!(&record.unknown_27, b"09\0\0");
    }

    #[test]
    fn ex_gauge_threshold_spawns_reward_lane_and_warning() {
        let (mut gameplay, mut inputs, mut rng, cfg) = test_gameplay();
        let program = test_enemy_program();
        gameplay.enemy_ecl = [program.clone(), program];
        gameplay.gm.last_spawn_lane = -1;
        gameplay.gm.ex_gauge_bonus = 10_000;
        gameplay.gm.sides[0].runtime.score = 0;
        gameplay.gm.sides[0].runtime.value04 = 0;
        gameplay.update(&mut inputs, &mut rng, &cfg);
        let lane = gameplay.gm.last_spawn_lane;
        assert!((0..4).contains(&lane));
        assert_eq!(gameplay.gm.ex_gauge_bonus, 3);
        assert!(gameplay.take_sounds().contains(&(SOUND_WARNING, 0)));
        for manager in &gameplay.enemies {
            let enemy = manager
                .enemies
                .iter()
                .find(|enemy| enemy.is_active())
                .expect("reward enemy spawned");
            assert_eq!(enemy.runtime.item_drop_type, lane);
            assert_eq!(enemy.runtime.secondary_flags & 0x2000, 0x2000);
            assert_eq!(enemy.runtime.life, 830);
            assert_eq!(enemy.runtime.score, 10000);
            assert_eq!(enemy.runtime.position, Float3::new(0.0, -32.0, 0.0));
        }
    }

    #[test]
    fn gameplay_pause_menu_opens_blocks_and_resumes() {
        let (mut gameplay, mut inputs, mut rng, cfg) = test_gameplay();
        inputs.shared_mut().update_live(crate::core::unsorted::input::PAUSE);
        gameplay.update(&mut inputs, &mut rng, &cfg);
        assert_eq!(gameplay.gm.in_game_menu, 1);
        assert_eq!(gameplay.gm.playtime_frames, 1);
        assert_eq!(gameplay.frame, 0);
        assert_eq!(gameplay.gm.stage_frame_count, 0);
        let events = gameplay.take_ascii_events();
        assert!(events.contains(&AsciiEvent::PauseBgm(true)));
        assert!(events.contains(&AsciiEvent::PlaySound {
            id: SOUND_PAUSE,
            pan: 0,
        }));
        assert!(gameplay.take_sounds().is_empty());

        // Next tick runs PauseMenu INIT -> PRIMARY_SELECTED and still blocks.
        inputs.shared_mut().update_live(0);
        gameplay.update(&mut inputs, &mut rng, &cfg);
        assert_eq!(gameplay.gm.in_game_menu, 1);
        assert_eq!(
            gameplay.ascii.pause_menu.state,
            crate::core::ascii::PAUSE_MENU_STATE_PRIMARY_SELECTED
        );
        assert_eq!(gameplay.gm.playtime_frames, 2);
        assert_eq!(gameplay.frame, 0);

        // Wait past the 4-frame input gate, then confirm resume with ENTER.
        for _ in 0..4 {
            gameplay.update(&mut inputs, &mut rng, &cfg);
        }
        inputs.shared_mut().update_live(crate::core::unsorted::input::ENTER);
        gameplay.update(&mut inputs, &mut rng, &cfg);
        assert_eq!(
            gameplay.ascii.pause_menu.state,
            crate::core::ascii::PAUSE_MENU_STATE_CLOSING
        );
        inputs.shared_mut().update_live(0);
        let mut resume = false;
        for _ in 0..20 {
            gameplay.update(&mut inputs, &mut rng, &cfg);
            if gameplay
                .take_ascii_events()
                .contains(&AsciiEvent::ResumeAfterPause)
            {
                resume = true;
            }
        }
        assert!(resume);
        assert_eq!(gameplay.gm.in_game_menu, 0);
        assert_eq!(gameplay.gm.stage_frame_count, 1);
        assert_eq!(gameplay.frame, 1);
    }

    #[test]
    fn gameplay_routes_score_popups_boss_markers_and_menu_cleanup() {
        let (mut gameplay, _, mut rng, _) = test_gameplay();
        let frame_inputs = PlayerFrameInputs::default();
        gameplay.route_player_events(
            0,
            vec![PlayerEvent::CreateScorePopup {
                side: 0,
                position: Float3::new(12.0, 34.0, 0.0),
                value: 987,
                color: 0xFFFF_FF00,
            }],
            &mut rng,
            &frame_inputs,
        );
        assert!(gameplay.ascii.score_popups[0][0].in_use);
        assert_eq!(gameplay.ascii.score_popups[0][0].character_count, 3);
        assert_eq!(&gameplay.ascii.score_popups[0][0].text[..3], &[7, 8, 9]);

        gameplay.enemies[0].enemies[0]
            .runtime
            .host_events
            .push(EclHostEvent::BossMarkerInterrupt { slot: 2, state: 1 });
        gameplay.enemies[0].enemies[0]
            .runtime
            .host_events
            .push(EclHostEvent::BossMarkerPosition {
                slot: 2,
                position: Float3::new(5.0, 6.0, 0.0),
            });
        gameplay.route_enemy_events(0, &mut rng, EclTiming {
            framerate_multiplier: 1.0,
            volatile_flags: 0,
        }, &frame_inputs);
        assert_eq!(gameplay.ascii.boss_marker_vms[2].pending_interrupt, 1);
        assert_eq!(gameplay.ascii.boss_marker_vms[2].pos, Float3::new(5.0, 6.0, 0.0));

        // Selecting "continue" in the game-over menu requests gameplay
        // cleanup, which Gameplay applies in the same update.
        gameplay.gm.menu_state_97c8_active = 1;
        gameplay.ascii.menu_state_97c8.state =
            crate::core::ascii::ASCII_GAMEOVER_MENU_CONFIRM_CONTINUE;
        gameplay.ascii.menu_state_97c8.frames = 20;
        gameplay.gm.flags = 0;
        let mut inputs = InputStates::new();
        let cfg = GameConfig::initialize();
        gameplay.update(&mut inputs, &mut rng, &cfg);
        let events = gameplay.take_ascii_events();
        assert!(events.contains(&AsciiEvent::CleanupGameplayState));
        assert_eq!(gameplay.gm.menu_state_97c8_active, 0);
        assert_eq!(gameplay.gm.in_game_menu, 0);
        assert!(gameplay.players.iter().all(|player| player.header.state84 > 0));
    }

    #[test]
    fn gameplay_update_moves_player_and_advances_stage_clock() {
        let (mut gameplay, mut inputs, mut rng, cfg) = test_gameplay();
        inputs.states[0].update_live(LEFT);
        inputs.states[0].capture_live_to_history();
        inputs.states[0].update_history();
        let start_x = gameplay.players[0].position.x;
        gameplay.update(&mut inputs, &mut rng, &cfg);
        assert!(gameplay.players[0].position.x < start_x);
        assert_eq!(gameplay.players[0].get_update_state(), 0);
        assert_eq!(gameplay.frame, 1);
        assert_eq!(gameplay.gm.stage_frame_count, 1);
        assert_eq!(gameplay.stage_script.script_timer.current, 1);
        assert_eq!(gameplay.ascii.strings.len(), 0);
        gameplay.draw(&mut Recorder::new());
        // OnDrawLowPrio flushes the queued HUD strings and resets the queue.
        assert!(gameplay.ascii.strings.is_empty());
    }
    fn firing_sht() -> ShtFile {
        let mut sht = empty_sht();
        sht.levels[0].descriptors = vec![
            ShtDescriptor {
                fire_interval: 0,
                hitbox_x: 8.0,
                hitbox_y: 8.0,
                angle: -std::f32::consts::FRAC_PI_2,
                speed: 12.0,
                damage: 10,
                shot_type: 0,
                animation_index: 0,
                sound_index: -1,
                ..Default::default()
            },
            ShtDescriptor {
                fire_interval: -1,
                ..Default::default()
            },
        ];
        sht
    }

    #[test]
    fn charge_config_mode_holds_shot_for_autofire_while_slow_mode_charges() {
        let run = |focus_mode: u8| {
            let mut gm = GameManagerState::default();
            gm.initialize_coordinate_bounds();
            gm.rank_level = 1;
            let mut rng = Rng::new(7);
            let sht = firing_sht();
            let mut player = PlayerState::new(0, 0, 0);
            player.initialize_added(sht, &mut gm, &mut rng);
            player.position = Float3::new(0.0, 384.0, 0.49);
            player.set_update_state(0);
            player.timer303b0.set_current(0);
            player.timer303a4.set_current(-1);
            player.timer303bc.set_current(0);
            player.scalar30384 = 0.0;
            player.scalar30388 = 100.0;
            let mut cfg = GameConfig::initialize();
            cfg.side_focus_mode[0] = focus_mode;
            let mut input = crate::core::unsorted::input::ReplayInputState::new();
            for _ in 0..60 {
                input.update_live(SHOT);
                input.capture_live_to_history();
                input.update_history();
                player.update_charge_attack(&input, &cfg, &mut gm, 1.0, false);
            }
            (
                player.timer303a4.current,
                player.scalar30384,
                player.shots.iter().any(|shot| shot.state != 0),
            )
        };

        let (shot_timer_charge, meter_charge, shots_charge) = run(1);
        assert!(
            shot_timer_charge >= 0,
            "Charge mode must keep the shot timer cycling while SHOT is held"
        );
        assert_eq!(meter_charge, 0.0);
        assert!(
            shots_charge,
            "Charge mode must spawn normal shots while SHOT is held"
        );

        let (shot_timer_slow, meter_slow, _) = run(0);
        assert_eq!(shot_timer_slow, -1);
        assert!(
            meter_slow > 0.0,
            "Slow mode must charge while SHOT is held"
        );
    }

}
