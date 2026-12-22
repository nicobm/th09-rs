//! Player runtime state, movement/options, SHT shot spawning/update, charge
//! attack and collision helper translation.
//!
//! The module is platform-free: every GPU/audio/manager side effect is emitted
//! as a typed [`PlayerEvent`] while pure gameplay state is updated in place.

mod callbacks;
mod character;
mod collision;
mod lifecycle;
mod owner;
mod pattern;
mod shots;

pub use crate::core::{pl00, pl01, pl02, pl03, pl04, pl05, pl06, pl07, pl08, pl09, pl10, pl11, pl12, pl13, pl14, pl15};

pub use callbacks::{PlayerEnemyCallbackState, PlayerRangeSource};
pub use character::CharacterProfile;
pub use lifecycle::player_check_state2;
pub use collision::{
    rotate_player_collision_vector, BulletCancelPayload, BulletCollisionInfo,
    CollisionQueryRecord, CollisionRegion, CollisionRegionId,
    PLAYER_COLLISION_QUERY_CAPACITY, PLAYER_COLLISION_REGION_COUNT,
};
pub use pattern::{PlayerPatternConfig, PLAYER_PATTERN_CONFIGS, PLAYER_PATTERN_COUNT};
pub use owner::{TAIL_BONUS_70000, TAIL_COMBO_400, TAIL_OPPONENT_BURST, TAIL_RESPAWN_RESOURCE};
pub use shots::PlayerShot;

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use crate::core::sprite::AnmVm;
use crate::core::unsorted::config::GameConfig;
use crate::core::gamemanager::GameManagerState;
use crate::core::unsorted::input::{FOCUS, SHOT};
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::Float3;
use crate::formats::sht::ShtFile;
use crate::formats::sjis::SjisString;

pub const PLAYER_OPTION_COUNT: usize = 4;
pub const PLAYER_SHOT_COUNT: usize = 128;
pub const PLAYER_POSITION_HISTORY_COUNT: usize = 16;
pub const PLAYER_TAIL_COUNT: usize = 4;

/// Per-character table rows from the Cirno-Labs `pl00`..`pl15` modules.
pub const PLAYER_CHARACTER_PROFILES: [CharacterProfile; 16] = [
    pl00::PROFILE, pl01::PROFILE, pl02::PROFILE, pl03::PROFILE,
    pl04::PROFILE, pl05::PROFILE, pl06::PROFILE, pl07::PROFILE,
    pl08::PROFILE, pl09::PROFILE, pl10::PROFILE, pl11::PROFILE,
    pl12::PROFILE, pl13::PROFILE, pl14::PROFILE, pl15::PROFILE,
];

pub fn character_profile(character_id: i32) -> CharacterProfile {
    usize::try_from(character_id)
        .ok()
        .and_then(|index| PLAYER_CHARACTER_PROFILES.get(index).copied())
        .unwrap_or(PLAYER_CHARACTER_PROFILES[0])
}

/// `g_PlayerFocusEffectIds` secondary fixed-slot effect table per shot type.
pub const PLAYER_FOCUS_EFFECT_IDS: [i32; 16] = [
    pl00::PROFILE.focus_effect_id, pl01::PROFILE.focus_effect_id,
    pl02::PROFILE.focus_effect_id, pl03::PROFILE.focus_effect_id,
    pl04::PROFILE.focus_effect_id, pl05::PROFILE.focus_effect_id,
    pl06::PROFILE.focus_effect_id, pl07::PROFILE.focus_effect_id,
    pl08::PROFILE.focus_effect_id, pl09::PROFILE.focus_effect_id,
    pl10::PROFILE.focus_effect_id, pl11::PROFILE.focus_effect_id,
    pl12::PROFILE.focus_effect_id, pl13::PROFILE.focus_effect_id,
    pl14::PROFILE.focus_effect_id, pl15::PROFILE.focus_effect_id,
];

pub const PLAYER_TABLE_303F0: [i32; 16] = [
    pl00::PROFILE.table_303f0, pl01::PROFILE.table_303f0,
    pl02::PROFILE.table_303f0, pl03::PROFILE.table_303f0,
    pl04::PROFILE.table_303f0, pl05::PROFILE.table_303f0,
    pl06::PROFILE.table_303f0, pl07::PROFILE.table_303f0,
    pl08::PROFILE.table_303f0, pl09::PROFILE.table_303f0,
    pl10::PROFILE.table_303f0, pl11::PROFILE.table_303f0,
    pl12::PROFILE.table_303f0, pl13::PROFILE.table_303f0,
    pl14::PROFILE.table_303f0, pl15::PROFILE.table_303f0,
];
pub const PLAYER_TABLE_303F4: [i32; 16] = [
    pl00::PROFILE.table_303f4, pl01::PROFILE.table_303f4,
    pl02::PROFILE.table_303f4, pl03::PROFILE.table_303f4,
    pl04::PROFILE.table_303f4, pl05::PROFILE.table_303f4,
    pl06::PROFILE.table_303f4, pl07::PROFILE.table_303f4,
    pl08::PROFILE.table_303f4, pl09::PROFILE.table_303f4,
    pl10::PROFILE.table_303f4, pl11::PROFILE.table_303f4,
    pl12::PROFILE.table_303f4, pl13::PROFILE.table_303f4,
    pl14::PROFILE.table_303f4, pl15::PROFILE.table_303f4,
];
pub const PLAYER_TABLE_303F8: [i32; 16] = [
    pl00::PROFILE.table_303f8, pl01::PROFILE.table_303f8,
    pl02::PROFILE.table_303f8, pl03::PROFILE.table_303f8,
    pl04::PROFILE.table_303f8, pl05::PROFILE.table_303f8,
    pl06::PROFILE.table_303f8, pl07::PROFILE.table_303f8,
    pl08::PROFILE.table_303f8, pl09::PROFILE.table_303f8,
    pl10::PROFILE.table_303f8, pl11::PROFILE.table_303f8,
    pl12::PROFILE.table_303f8, pl13::PROFILE.table_303f8,
    pl14::PROFILE.table_303f8, pl15::PROFILE.table_303f8,
];
pub const PLAYER_TABLE_303FC: [i32; 16] = [
    pl00::PROFILE.table_303fc, pl01::PROFILE.table_303fc,
    pl02::PROFILE.table_303fc, pl03::PROFILE.table_303fc,
    pl04::PROFILE.table_303fc, pl05::PROFILE.table_303fc,
    pl06::PROFILE.table_303fc, pl07::PROFILE.table_303fc,
    pl08::PROFILE.table_303fc, pl09::PROFILE.table_303fc,
    pl10::PROFILE.table_303fc, pl11::PROFILE.table_303fc,
    pl12::PROFILE.table_303fc, pl13::PROFILE.table_303fc,
    pl14::PROFILE.table_303fc, pl15::PROFILE.table_303fc,
];
pub const PLAYER_TABLE_30400: [i32; 16] = [
    pl00::PROFILE.table_30400, pl01::PROFILE.table_30400,
    pl02::PROFILE.table_30400, pl03::PROFILE.table_30400,
    pl04::PROFILE.table_30400, pl05::PROFILE.table_30400,
    pl06::PROFILE.table_30400, pl07::PROFILE.table_30400,
    pl08::PROFILE.table_30400, pl09::PROFILE.table_30400,
    pl10::PROFILE.table_30400, pl11::PROFILE.table_30400,
    pl12::PROFILE.table_30400, pl13::PROFILE.table_30400,
    pl14::PROFILE.table_30400, pl15::PROFILE.table_30400,
];

pub const PLAYER_FOCUS_RING_EFFECT: i32 = 7;
pub const PLAYER_STATE3_EFFECT_TIER1: i32 = 13;
pub const PLAYER_STATE3_EFFECT_TIER2: i32 = 14;
pub const PLAYER_STATE3_EFFECT_TIER3: i32 = 15;
pub const PLAYER_SHOT_SPAWN_EFFECT: i32 = 35;
pub const PLAYER_DAMAGE_RING_EFFECT: i32 = 34;
pub const PLAYER_DEATH_RING_EFFECT: i32 = 19;

pub const SOUND_PICHUN: i32 = 4;
pub const SOUND_LASER_0: i32 = 16;
pub const SOUND_POWERUP: i32 = 31;
pub const SOUND_CHARGE_0: i32 = 43;
pub const SOUND_BULLET_ERASE: i32 = 46;
pub const SOUND_LOW_LIFE_WARNING: i32 = 48;
pub const SOUND_CHARGE_UP: i32 = 50;

/// `g_Supervisor.SelectSide` effect-manager receiver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectPool {
    Side(usize),
    Shared,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerVmTarget {
    Main,
    Option(usize),
    Shot(usize),
    Tail(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayerRenderOrigin {
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEvent {
    SpawnFixedEffect {
        pool: EffectPool,
        id: i32,
        position: Float3,
        slot_index: i32,
        color: u32,
    },
    InterruptFixedEffect {
        pool: EffectPool,
        slot_index: i32,
    },
    DeactivateFixedEffect {
        pool: EffectPool,
        slot_index: i32,
    },
    DeactivateStateEffect {
        side: usize,
    },
    SelectOpponentSide {
        side: usize,
    },
    SetFrontNativeTimer {
        side: usize,
        timer: i32,
        color: u32,
    },
    SetAndExecuteScript {
        target: PlayerVmTarget,
        side: usize,
        script: i32,
    },
    ExecuteScript {
        target: PlayerVmTarget,
        side: usize,
    },
    OptionUpdateCallback {
        side: usize,
        option_index: usize,
        callback: u32,
    },
    PlaySound {
        id: i32,
        pan: i32,
    },
    PlayPositionedSound {
        id: i32,
        x: f32,
    },
    StartCardAttack {
        target_side: usize,
        callback_row: i32,
        attack_class: i32,
        value: i32,
        mode_path: SjisString,
    },
    ActivateMeterVms {
        side: usize,
    },
    DeactivateMeterVms {
        side: usize,
    },
    FrontClearState {
        side: usize,
        state: i32,
    },
    FrontSetPatternTiming {
        side: usize,
        timing: i32,
    },
    FrontSetTimingDigits {
        side: usize,
        value: i32,
    },
    FrontResetPatternTiming {
        side: usize,
    },
    FrontUpdateMeterHundreds {
        side: usize,
        level: i32,
    },
    CreateScorePopup {
        side: usize,
        position: Float3,
        value: i32,
        color: u32,
    },
    SpawnEffect {
        pool: EffectPool,
        id: i32,
        position: Float3,
        count: i32,
        color: u32,
    },
    SpawnEffectWithVelocity {
        pool: EffectPool,
        id: i32,
        position: Float3,
        velocity: Float3,
        count: i32,
        color: u32,
        cancel: Option<BulletCancelPayload>,
    },
    SpawnRewardEffect {
        pool: EffectPool,
        id: i32,
        position: Float3,
        velocity: Float3,
        count: i32,
        color: u32,
        value_a4: i32,
        value_a6: i32,
        scale: f32,
        side: i32,
        delay: f32,
    },
    SpawnExAttack {
        attack_type: i32,
        position: Float3,
        side: usize,
        argument: i32,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerMovementFields {
    pub velocity: Float3,
    pub movement_angle: f32,
    pub speed_multiplier0: f32,
    pub speed_multiplier1: f32,
    pub speed_multiplier2: f32,
    pub speed_multiplier3: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerHeaderState {
    pub timer00: ZunTimer,
    pub timer5c: ZunTimer,
    pub timer68: ZunTimer,
    pub flags: u32,
    pub state7c: i32,
    pub state80: i32,
    pub state84: i32,
    pub state88: i32,
    pub state8c: i32,
    pub state90: i32,
    pub state94: i32,
}


impl PlayerHeaderState {
    pub fn reset(&mut self) {
        self.timer5c.set_current(0);
        self.timer68.set_current(0);
        self.flags &= !3;
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerGameplayPatternState {
    pub crossed_threshold: i32,
    pub recent_patterns: [i32; 8],
    pub recent_pattern_flags: [i32; 8],
    pub retry_cooldown: i32,
    pub current_pattern: i32,
    pub distance_threshold: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerOption {
    pub vm: AnmVm,
    pub position: Float3,
    pub timer: ZunTimer,
    pub update_callback: u32,
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerTransitionState {
    pub timer00: ZunTimer,
    pub shot: Option<usize>,
    pub state_word: i32,
    pub transition_counter: i32,
}


#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PlayerTracking {
    pub tracked_x: f32,
    pub tracked_y: f32,
    pub tracked_z: f32,
    pub unknown0c: Float3,
    pub homing_target: Option<usize>,
    pub trailing_word: u32,
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerTailState {
    pub kind: i32,
    pub position: Float3,
    pub velocity: Float3,
    pub active: i32,
    pub vm: AnmVm,
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerOwnerState {
    pub state: i32,
    pub max_state: i32,
    pub value0c: i32,
    pub max_value: i32,
    pub timer14: ZunTimer,
    pub timer20: ZunTimer,
    pub reward_meter: i32,
    pub spawn_counter: i32,
    pub value34: i32,
    pub state38: i32,
    pub active_frame_counter: i32,
    pub reward_callback: u32,
}


impl PlayerOwnerState {
    pub fn prepare_reset(&mut self) {
        self.timer20.set_current(0);
        self.state = 0;
        self.state38 = 0;
    }
}

/// External per-frame inputs needed by Player update/lifecycle/reward paths.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayerFrameInputs {
    pub opponent_has_side_category3: bool,
    pub opponent_reward_enemy_count: i32,
    pub transition_block_flag: bool,
    pub front_blocked: bool,
    pub front_transition_vm_count: i32,
    pub opponent_header_timer5c: i32,
    pub opponent_active_frame_counter: i32,
    pub opponent_selected_parameter: i32,
    pub side_active_enemy_count: i32,
    pub side_reward_enemy_count: i32,
    pub priority_enemy_position: Option<Float3>,
    pub priority_enemy_secondary_flags: u32,
    pub side_priority_enemy_is_category3_or_indicator: bool,
    pub first_active_enemy_position: Option<Float3>,
    pub framerate_multiplier: f32,
    pub volatile_flags: u32,
    pub render_origin: PlayerRenderOrigin,
}

impl Default for PlayerFrameInputs {
    fn default() -> Self {
        Self {
            opponent_has_side_category3: false,
            opponent_reward_enemy_count: 0,
            transition_block_flag: false,
            front_blocked: false,
            front_transition_vm_count: 0,
            opponent_header_timer5c: 0,
            opponent_active_frame_counter: 0,
            opponent_selected_parameter: 0,
            side_active_enemy_count: 0,
            side_reward_enemy_count: 0,
            priority_enemy_position: None,
            priority_enemy_secondary_flags: 0,
            side_priority_enemy_is_category3_or_indicator: false,
            first_active_enemy_position: None,
            framerate_multiplier: 1.0,
            volatile_flags: 0,
            render_origin: PlayerRenderOrigin::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlayerState {
    pub update_state: i32,
    pub player_type: u8,
    pub side_index: usize,
    pub character_id: i32,
    pub selector: i32,
    pub header: PlayerHeaderState,
    pub pattern: PlayerGameplayPatternState,
    pub pattern_grid: [[i32; 10]; 12],
    pub main_vm: AnmVm,
    pub focus_effect_active: bool,
    pub secondary_effect_active: bool,
    pub state_effect_active: bool,
    pub state_timer: ZunTimer,
    /// Native `PlayerFlagBits`: bits 0..1 focus, bit 2 charge active, bit 3 clear.
    pub flags: u32,
    pub added_marker_1b84: i32,
    pub position: Float3,
    pub previous_position: Float3,
    pub position_history: [Float3; PLAYER_POSITION_HISTORY_COUNT],
    pub collision_bounds_min: Float3,
    pub collision_bounds_max: Float3,
    pub graze_bounds_min: Float3,
    pub graze_bounds_max: Float3,
    pub item_bounds_min: Float3,
    pub item_bounds_max: Float3,
    pub hurtbox_half_size: Float3,
    pub graze_half_size: Float3,
    pub item_collection_half_size: Float3,
    pub movement: PlayerMovementFields,
    pub options: [PlayerOption; PLAYER_OPTION_COUNT],
    pub collision_regions: [CollisionRegion; PLAYER_COLLISION_REGION_COUNT],
    pub collision_region_sentinel: CollisionRegion,
    pub active_regions: Vec<CollisionRegionId>,
    pub released_regions: Vec<usize>,
    pub sentinel_linked: bool,
    pub collision_query: Vec<CollisionQueryRecord>,
    pub shots: [PlayerShot; PLAYER_SHOT_COUNT],
    pub transition_state: PlayerTransitionState,
    pub primary_sht: Option<ShtFile>,
    pub shot_collision_count: u8,
    pub movement_direction: i32,
    pub horizontal_speed: f32,
    pub vertical_speed: f32,
    pub tracking: PlayerTracking,
    pub scalar30384: f32,
    pub scalar30388: f32,
    pub timer3038c: ZunTimer,
    pub timer30398: ZunTimer,
    pub timer303a4: ZunTimer,
    pub timer303b0: ZunTimer,
    pub timer303bc: ZunTimer,
    pub timer303c8: ZunTimer,
    pub timer303d4: ZunTimer,
    pub random_range_7c: f32,
    pub field303e8: i32,
    pub table_values: [i32; 5],
    pub callback30404: usize,
    pub callback30408: usize,
    pub owner_state: PlayerOwnerState,
    pub tail_states: [PlayerTailState; PLAYER_TAIL_COUNT],
    pub target_override: Float3,
    pub fixed_slot_positions: [Float3; 8],
    pub fixed_slot_active: [bool; 8],
    pub events: Vec<PlayerEvent>,
}

impl PlayerState {
    pub fn new(side_index: usize, player_type: u8, selector: i32) -> Self {
        Self {
            update_state: 0,
            player_type,
            side_index,
            character_id: 0,
            selector,
            header: PlayerHeaderState::default(),
            pattern: PlayerGameplayPatternState {
                distance_threshold: 400.0,
                ..PlayerGameplayPatternState::default()
            },
            pattern_grid: pattern::PLAYER_PATTERN_GRID,
            main_vm: AnmVm::default(),
            focus_effect_active: false,
            secondary_effect_active: false,
            state_effect_active: false,
            state_timer: ZunTimer::new(),
            flags: 0,
            added_marker_1b84: 0,
            position: Float3::default(),
            previous_position: Float3::default(),
            position_history: [Float3::default(); PLAYER_POSITION_HISTORY_COUNT],
            collision_bounds_min: Float3::default(),
            collision_bounds_max: Float3::default(),
            graze_bounds_min: Float3::default(),
            graze_bounds_max: Float3::default(),
            item_bounds_min: Float3::default(),
            item_bounds_max: Float3::default(),
            hurtbox_half_size: Float3::default(),
            graze_half_size: Float3::default(),
            item_collection_half_size: Float3::default(),
            movement: PlayerMovementFields {
                speed_multiplier0: 1.0,
                speed_multiplier1: 1.0,
                speed_multiplier2: 1.0,
                speed_multiplier3: 1.0,
                ..PlayerMovementFields::default()
            },
            options: std::array::from_fn(|_| PlayerOption::default()),
            collision_regions: std::array::from_fn(|_| CollisionRegion::default()),
            collision_region_sentinel: CollisionRegion::default(),
            active_regions: Vec::with_capacity(PLAYER_COLLISION_REGION_COUNT + 1),
            released_regions: Vec::with_capacity(PLAYER_COLLISION_REGION_COUNT),
            sentinel_linked: false,
            collision_query: Vec::with_capacity(PLAYER_COLLISION_QUERY_CAPACITY),
            shots: std::array::from_fn(|_| PlayerShot::default()),
            transition_state: PlayerTransitionState::default(),
            primary_sht: None,
            shot_collision_count: 0,
            movement_direction: 0,
            horizontal_speed: 0.0,
            vertical_speed: 0.0,
            tracking: PlayerTracking::default(),
            scalar30384: 0.0,
            scalar30388: 0.0,
            timer3038c: ZunTimer::new(),
            timer30398: ZunTimer::new(),
            timer303a4: ZunTimer::new(),
            timer303b0: ZunTimer::new(),
            timer303bc: ZunTimer::new(),
            timer303c8: ZunTimer::new(),
            timer303d4: ZunTimer::new(),
            random_range_7c: 0.0,
            field303e8: 0,
            table_values: [0; 5],
            callback30404: 0,
            callback30408: 0,
            owner_state: PlayerOwnerState::default(),
            tail_states: std::array::from_fn(|_| PlayerTailState::default()),
            target_override: Float3::default(),
            fixed_slot_positions: [Float3::default(); 8],
            fixed_slot_active: [false; 8],
            events: Vec::new(),
        }
    }

    pub fn get_update_state(&self) -> i32 {
        self.update_state
    }

    pub fn set_update_state(&mut self, state: i32) {
        self.update_state = state;
    }

    pub fn focus_state(&self) -> u32 {
        self.flags & 3
    }

    pub fn set_focus_state(&mut self, state: u32) {
        self.flags = (self.flags & !3) | (state & 3);
    }

    pub fn charge_attack_active(&self) -> bool {
        self.flags & 4 != 0
    }

    pub fn set_charge_attack_active(&mut self, active: bool) {
        if active {
            self.flags |= 4;
        } else {
            self.flags &= !4;
        }
    }

    pub fn front_side_clear_pending(&self) -> bool {
        self.flags & 8 != 0
    }

    pub fn set_front_side_clear_pending(&mut self, pending: bool) {
        if pending {
            self.flags |= 8;
        } else {
            self.flags &= !8;
        }
    }

    /// `Player::AddedCallback` resource setup followed by
    /// `Player::InitializeAddedState`.
    pub fn initialize_added(
        &mut self,
        sht: ShtFile,
        game_manager: &mut GameManagerState,
        rng: &mut Rng,
    ) {
        let side_character_id = game_manager
            .sides
            .get(self.side_index)
            .map_or(0, |side| side.character_id);
        let character_id = usize::try_from(side_character_id).unwrap_or(usize::MAX);
        let profile = character_profile(side_character_id);
        self.table_values = profile.table_values();
        self.hurtbox_half_size = Float3::new(
            sht.hurtbox_size * 0.5,
            sht.hurtbox_size * 0.5,
            5.0,
        );
        self.graze_half_size = Float3::new(
            sht.graze_box_size * 0.5,
            sht.graze_box_size * 0.5,
            5.0,
        );
        self.item_collection_half_size = Float3::new(
            sht.item_collection_box_size * 0.5,
            sht.item_collection_box_size * 0.5,
            5.0,
        );
        self.character_id = game_manager
            .sides
            .get(self.side_index)
            .map_or(0, |side| side.character_id);
        self.primary_sht = Some(sht);
        self.scalar30388 = 100.0;
        self.header.state7c = 1;
        self.header.state80 = 1;
        self.header.state88 = 2;
        self.header.state8c = 0;
        self.header.state90 = 0;
        self.header.state94 = 0;
        self.callback30404 = character_id.min(15);
        self.callback30408 = character_id.min(15);
        self.initialize_added_state(game_manager, rng);
    }

    /// `PlayerOwnerState::Reset`: reset owner counters, publish pending
    /// maxValue into the side score and clear timer14/value0C.
    pub fn reset_owner_state(&mut self, game_manager: &mut GameManagerState) {
        self.owner_state.prepare_reset();
        self.owner_state.state = 0;
        self.owner_state.state38 = 0;
        if let Some(side) = game_manager.sides.get_mut(self.side_index) {
            side.add_score(self.owner_state.max_value);
        }
        self.owner_state.max_value = 0;
        self.owner_state.value0c = 0;
        self.owner_state.timer14.set_current(0);
    }

    /// `Player::InitializeAddedState`: reset position, collision pool, shots,
    /// movement multipliers, history and life/difficulty state.
    pub fn initialize_added_state(&mut self, game_manager: &mut GameManagerState, rng: &mut Rng) {
        self.position = Float3::new(-160.0, game_manager.playfield_height - 64.0, 0.49);
        self.previous_position = self.position;
        for (index, region) in self.collision_regions.iter_mut().enumerate() {
            region.reset();
            let _ = index;
        }
        self.collision_region_sentinel.reset();
        self.released_regions.clear();
        self.released_regions
            .extend(0..PLAYER_COLLISION_REGION_COUNT);
        self.active_regions.clear();
        self.sentinel_linked = false;
        self.collision_query.clear();
        self.movement_direction = 0;
        self.owner_state.active_frame_counter = 0;
        self.set_update_state(5);
        self.timer303c8.set_current(120);
        self.added_marker_1b84 = 1;
        for shot in &mut self.shots {
            shot.reset_inactive();
        }
        self.movement.speed_multiplier0 = 1.0;
        self.movement.speed_multiplier1 = 1.0;
        self.movement.speed_multiplier2 = 1.0;
        self.movement.speed_multiplier3 = 1.0;
        self.position_history = [self.position; PLAYER_POSITION_HISTORY_COUNT];
        self.set_focus_state(2);
        self.field303e8 = 0;
        self.timer303b0.set_current(6);
        let random_value = rng.f32_in_range(400.0) + 100.0;
        self.random_range_7c = if random_value >= 400.0 { 400.0 } else { random_value };
        self.reset_owner_state(game_manager);
        self.state_timer.set_current(0);
        self.scalar30384 = 0.0;
        self.scalar30388 = if self.scalar30388 == 0.0 { 100.0 } else { self.scalar30388 };
        self.header.state84 = if self.side_index == 0 {
            game_manager.side0_life_setting
        } else {
            game_manager.side1_life_setting
        };
        let mut value = game_manager.rank_min;
        if value > 2 {
            value = 2;
        }
        let initial_state = match game_manager.difficulty {
            0 | 1 => value + 1,
            2 => value + 4,
            3 => value + 8,
            4 => {
                self.header.state84 = 1;
                self.scalar30388 = 400.0;
                value + 12
            }
            _ => value + 1,
        };
        self.header.state7c = initial_state;
        self.header.state80 = initial_state;
        self.set_front_side_clear_pending(self.header.state84 == 1);
        self.timer303a4.set_current(-1);
        self.movement.movement_angle = -FRAC_PI_2;
        self.focus_effect_active = false;
        self.secondary_effect_active = false;
        self.state_effect_active = false;
        self.header.reset();
        for tail in &mut self.tail_states {
            *tail = PlayerTailState::default();
        }
        self.events.clear();
    }

    /// `Player::AddRespawnResource`.
    pub fn add_respawn_resource(&mut self, value: f32) {
        let previous_level = (self.scalar30388 as i32) / 100;
        self.scalar30388 += value;
        if self.character_id == 1 {
            self.scalar30388 += value * 0.15;
        }
        if self.scalar30388 >= 400.0 {
            self.scalar30388 = 400.0;
        }
        let current_level = (self.scalar30388 as i32) / 100;
        if previous_level != current_level {
            self.events.push(PlayerEvent::FrontUpdateMeterHundreds {
                side: self.side_index,
                level: current_level,
            });
        }
    }

    /// `Player::SubtractResourceClamped`.
    pub fn subtract_resource_clamped(&mut self, amount: f32) {
        let value = self.scalar30388 - amount;
        if value < 1.0 {
            self.scalar30388 = 1.0;
        } else {
            self.scalar30388 = value;
        }
    }

    fn side_character_id(&self, game_manager: &GameManagerState) -> i32 {
        game_manager
            .sides
            .get(self.side_index)
            .map_or(0, |side| side.character_id)
    }

    fn effect_pool(&self) -> EffectPool {
        EffectPool::Side(self.side_index)
    }

    fn emit_effect_spawn(
        &mut self,
        id: i32,
        position: Float3,
        count: i32,
        color: u32,
    ) {
        self.events.push(PlayerEvent::SpawnEffect {
            pool: self.effect_pool(),
            id,
            position,
            count,
            color,
        });
    }

    /// `Player::ConfigureState3Effect13/14/15`.
    pub fn configure_state3_effect(&mut self, tier: u8) {
        let (growth, lifetime, effect_id) = match tier {
            1 => (4.0, 0x30, PLAYER_STATE3_EFFECT_TIER1),
            2 => (4.0, 0x40, PLAYER_STATE3_EFFECT_TIER2),
            _ => (3.5, 0x80, PLAYER_STATE3_EFFECT_TIER3),
        };
        self.create_circle_type1(self.position, 0.0, growth, lifetime, 0);
        self.create_circle_type4(self.position, 0.0, growth, 2, lifetime, 0);
        self.set_update_state(3);
        self.timer303c8.set_current(lifetime);
        self.state_effect_active = true;
        self.emit_effect_spawn(effect_id, self.position, 1, u32::MAX);
    }

    /// `Player::UpdateMovementAndOptions`.
    pub fn update_movement_and_options(
        &mut self,
        input: &crate::core::unsorted::input::ReplayInputState,
        config: &GameConfig,
        game_manager: &GameManagerState,
        framerate_multiplier: f32,
    ) -> i32 {
        if self.header.state84 == 0 {
            return 0;
        }
        let up = crate::core::unsorted::input::UP;
        let down = crate::core::unsorted::input::DOWN;
        let left = crate::core::unsorted::input::LEFT;
        let right = crate::core::unsorted::input::RIGHT;
        let up_left = up | left;
        let down_left = down | left;
        let up_right = up | right;
        let down_right = down | right;
        self.movement_direction = if input.is_held(up_left) == up_left {
            5
        } else if input.is_held(down_left) == down_left {
            7
        } else if input.is_held(up_right) == up_right {
            6
        } else if input.is_held(down_right) == down_right {
            8
        } else if input.is_held(down) != 0 {
            2
        } else if input.is_held(up) != 0 {
            1
        } else if input.is_held(left) != 0 {
            3
        } else if input.is_held(right) != 0 {
            4
        } else {
            0
        };

        let focus_mode = config
            .side_focus_mode
            .get(self.side_index)
            .copied()
            .unwrap_or(0);
        let focused = if focus_mode == 1 {
            input.auxiliary_2a >= 8
        } else {
            input.is_held(FOCUS) != 0
        };
        self.set_focus_state(u32::from(focused));

        let mut horizontal_speed = 0.0f32;
        let mut vertical_speed = 0.0f32;
        let sht = self.primary_sht.clone();
        if focused {
            if !self.focus_effect_active {
                let character_id = self.side_character_id(game_manager);
                let secondary_id = character_profile(character_id).focus_effect_id;
                let fourth = u32::MAX;
                self.events.push(PlayerEvent::SpawnFixedEffect {
                    pool: self.effect_pool(),
                    id: PLAYER_FOCUS_RING_EFFECT,
                    position: self.position,
                    slot_index: self.side_index as i32,
                    color: fourth,
                });
                self.events.push(PlayerEvent::SpawnFixedEffect {
                    pool: self.effect_pool(),
                    id: secondary_id,
                    position: self.position,
                    slot_index: self.side_index as i32 + 2,
                    color: fourth,
                });
                self.focus_effect_active = true;
                self.secondary_effect_active = true;
            }
            if let Some(sht) = sht.as_ref() {
                let (angle, h, v) = focused_motion(self.movement_direction, sht);
                if let Some(angle) = angle {
                    self.movement.movement_angle = angle;
                }
                horizontal_speed = h;
                vertical_speed = v;
            }
        } else {
            if self.focus_effect_active {
                self.events.push(PlayerEvent::InterruptFixedEffect {
                    pool: self.effect_pool(),
                    slot_index: self.side_index as i32,
                });
                self.events.push(PlayerEvent::DeactivateFixedEffect {
                    pool: self.effect_pool(),
                    slot_index: self.side_index as i32 + 2,
                });
                self.focus_effect_active = false;
                self.secondary_effect_active = false;
            }
            if let Some(sht) = sht.as_ref() {
                let (angle, h, v) = normal_motion(self.movement_direction, sht);
                if let Some(angle) = angle {
                    self.movement.movement_angle = angle;
                }
                horizontal_speed = h;
                vertical_speed = v;
            }
        }
        horizontal_speed *=
            self.movement.speed_multiplier2 * self.movement.speed_multiplier0;
        vertical_speed *=
            self.movement.speed_multiplier3 * self.movement.speed_multiplier1;

        if horizontal_speed < 0.0 && self.horizontal_speed >= 0.0 {
            self.events.push(PlayerEvent::SetAndExecuteScript {
                target: PlayerVmTarget::Main,
                side: self.side_index,
                script: 1,
            });
        } else if horizontal_speed == 0.0 && self.horizontal_speed < 0.0 {
            self.events.push(PlayerEvent::SetAndExecuteScript {
                target: PlayerVmTarget::Main,
                side: self.side_index,
                script: 2,
            });
        }
        if horizontal_speed > 0.0 && self.horizontal_speed <= 0.0 {
            self.events.push(PlayerEvent::SetAndExecuteScript {
                target: PlayerVmTarget::Main,
                side: self.side_index,
                script: 3,
            });
        } else if horizontal_speed == 0.0 && self.horizontal_speed > 0.0 {
            self.events.push(PlayerEvent::SetAndExecuteScript {
                target: PlayerVmTarget::Main,
                side: self.side_index,
                script: 4,
            });
        }

        self.horizontal_speed = horizontal_speed;
        self.vertical_speed = vertical_speed;
        self.movement.velocity.x = horizontal_speed * framerate_multiplier;
        self.movement.velocity.y = vertical_speed * framerate_multiplier;
        self.position.x += self.movement.velocity.x;
        self.position.y += self.movement.velocity.y;
        let min_x = game_manager.playfield_min_x;
        let max_x = min_x + game_manager.playfield_clamp_width;
        let min_y = game_manager.playfield_min_y;
        let max_y = min_y + game_manager.playfield_clamp_height;
        if self.position.x < min_x {
            self.position.x = min_x;
        } else if self.position.x > max_x {
            self.position.x = max_x;
        }
        if self.position.y < min_y {
            self.position.y = min_y;
        } else if self.position.y > max_y {
            self.position.y = max_y;
        }

        self.collision_bounds_min = self.position - self.hurtbox_half_size;
        self.collision_bounds_max = self.position + self.hurtbox_half_size;
        self.graze_bounds_min = self.position - self.graze_half_size;
        self.graze_bounds_max = self.position + self.graze_half_size;
        self.item_bounds_min = self.position - self.item_collection_half_size;
        self.item_bounds_max = self.position + self.item_collection_half_size;

        for option_index in 0..PLAYER_OPTION_COUNT {
            let callback = self.options[option_index].update_callback;
            if callback == 0 {
                continue;
            }
            self.events.push(PlayerEvent::OptionUpdateCallback {
                side: self.side_index,
                option_index,
                callback,
            });
            self.events.push(PlayerEvent::ExecuteScript {
                target: PlayerVmTarget::Option(option_index),
                side: self.side_index,
            });
            self.options[option_index].timer.tick(framerate_multiplier);
        }

        if vertical_speed != 0.0 || horizontal_speed != 0.0 {
            for history_index in (1..PLAYER_POSITION_HISTORY_COUNT).rev() {
                self.position_history[history_index] =
                    self.position_history[history_index - 1];
            }
            self.position_history[0] = self.position;
        }
        0
    }

    /// `Player::UpdateChargeAttack`.
    pub fn update_charge_attack(
        &mut self,
        input: &crate::core::unsorted::input::ReplayInputState,
        config: &GameConfig,
        game_manager: &mut GameManagerState,
        framerate_multiplier: f32,
        opponent_has_side_category3: bool,
    ) -> i32 {
        let side = self.side_index;
        let mode = config
            .side_focus_mode
            .get(side)
            .copied()
            .unwrap_or(0);
        let focus_held = input.is_held(FOCUS) != 0;
        let shoot_held = input.is_held(SHOT) != 0;
        let shoot_pressed = input.was_pressed(SHOT) != 0;
        let press_condition =
            (shoot_pressed && !(mode == 1 && focus_held)) || (mode == 1 && shoot_held && !focus_held);

        let mut skip_release = false;
        let mut resolve = false;
        if press_condition {
            if self.timer303b0.current == 0 {
                if self.timer303a4.current < 0 {
                    self.timer303a4.set_current(0);
                } else if self.timer303a4.current >= 10 {
                    self.timer303a4.set_current(self.timer303a4.current - 10);
                } else if self.timer303a4.current >= 5 {
                    self.timer303a4.set_current(self.timer303a4.current - 5);
                }
                self.timer303b0.set_current(3);
                self.timer303bc.set_current(1);
            } else if self.timer303b0.current > 0 {
                self.timer303b0
                    .decrement_i(1, framerate_multiplier, 0);
            }
            if mode != 1 {
                skip_release = true;
            } else {
                resolve = true;
            }
        } else if (mode == 1 && focus_held) || (mode == 0 && shoot_held) {
            self.timer303bc.tick(framerate_multiplier);
            if self.timer303bc.current >= 10 && !self.charge_attack_active() {
                if self.scalar30384 == 0.0 {
                    self.events.push(PlayerEvent::PlaySound {
                        id: SOUND_CHARGE_0,
                        pan: if side != 0 { 500 } else { -500 },
                    });
                    self.events.push(PlayerEvent::ActivateMeterVms { side });
                }
                let previous_level = (self.scalar30384 as i32) / 100;
                let charge_rate = self
                    .primary_sht
                    .as_ref()
                    .map_or(0.0, |sht| sht.charge_rate);
                self.scalar30384 += framerate_multiplier * charge_rate;
                if self.scalar30384 >= self.scalar30388 {
                    self.scalar30384 = self.scalar30388;
                    self.timer3038c.tick(framerate_multiplier);
                    if self.timer3038c.current >= 300 {
                        resolve = true;
                    }
                } else {
                    self.timer3038c.set_current(0);
                }
                if previous_level < (self.scalar30384 as i32) / 100 {
                    self.events.push(PlayerEvent::PlaySound {
                        id: SOUND_CHARGE_UP,
                        pan: if side != 0 { 500 } else { -500 },
                    });
                }
            }
            skip_release = true;
        } else {
            resolve = true;
        }

        if !skip_release && (resolve || !press_condition) {
            if self.scalar30384 >= 100.0 {
                self.set_charge_attack_active(true);
                self.timer30398.set_current(0);
                self.state_timer.set_current(8);
                let opponent_side = 1usize.saturating_sub(side);
                let sht = self.primary_sht.clone();
                if self.scalar30384 >= 400.0 && !opponent_has_side_category3 {
                    if let Some(sht) = sht {
                        self.events.push(PlayerEvent::StartCardAttack {
                            target_side: opponent_side,
                            callback_row: 2,
                            attack_class: 2,
                            value: 0,
                            mode_path: sht.mode_path2.clone(),
                        });
                    }
                    self.subtract_resource_clamped(300.0);
                    self.state_timer.set_current(8);
                    self.configure_state3_effect(3);
                } else if self.scalar30384 >= 300.0 {
                    if let Some(sht) = sht {
                        self.events.push(PlayerEvent::StartCardAttack {
                            target_side: opponent_side,
                            callback_row: 1,
                            attack_class: 1,
                            value: 0,
                            mode_path: sht.mode_path1.clone(),
                        });
                    }
                    self.subtract_resource_clamped(200.0);
                    self.state_timer.set_current(8);
                    self.configure_state3_effect(2);
                } else if self.scalar30384 >= 200.0 {
                    if let Some(sht) = sht {
                        self.events.push(PlayerEvent::StartCardAttack {
                            target_side: opponent_side,
                            callback_row: 0,
                            attack_class: 0,
                            value: 0,
                            mode_path: sht.mode_path0.clone(),
                        });
                    }
                    self.state_timer.set_current(8);
                    self.subtract_resource_clamped(100.0);
                    self.configure_state3_effect(1);
                }
            }
            self.events
                .push(PlayerEvent::DeactivateMeterVms { side });
            self.timer303bc.set_current(-1);
            self.scalar30384 = 0.0;
            if self.timer303b0.current > 0 {
                self.timer303b0
                    .decrement_i(1, framerate_multiplier, 0);
            }
        }

        if self.charge_attack_active() {
            if self.timer30398.has_ticked() {
                let value = self.timer30398.current;
                self.spawn_shots(value, 1);
            }
            self.timer30398.tick(framerate_multiplier);
            let shot_time = self.timer30398.sub_frame;
            let shot_duration = self
                .primary_sht
                .as_ref()
                .map_or(0.0, |sht| sht.shot_duration);
            if shot_time >= shot_duration {
                self.timer30398.set_current(0);
                self.set_charge_attack_active(false);
            }
        }
        if self.timer303a4.current >= 0 {
            if self.timer303a4.has_ticked() {
                let value = self.timer303a4.current;
                self.spawn_shots(value, 0);
            }
            self.timer303a4.tick(framerate_multiplier);
            if self.timer303a4.current >= 15 {
                self.timer303a4.set_current(-1);
            }
        }
        let _ = game_manager;
        0
    }

    /// `PlayerUpdateOwnerState`: countdown of owner invulnerability/score
    /// timers and delayed `AddScore`.
    pub fn update_owner_state(
        &mut self,
        game_manager: &mut GameManagerState,
        framerate_multiplier: f32,
        volatile_flags: u32,
    ) {
        if self.owner_state.timer20.current > 0 {
            self.owner_state.active_frame_counter = 0;
            self.owner_state
                .timer20
                .decrement_i(1, framerate_multiplier, volatile_flags);
            if self.owner_state.timer20.current <= 0 {
                self.owner_state.timer20.set_current(0);
                self.owner_state.state = 0;
                self.owner_state.state38 = 0;
            }
        }
        if self.owner_state.timer14.current > 0 {
            self.owner_state
                .timer14
                .decrement_i(1, framerate_multiplier, volatile_flags);
            if self.owner_state.timer14.current <= 0 {
                let max_value = self.owner_state.max_value;
                if let Some(side) = game_manager.sides.get_mut(self.side_index) {
                    side.add_score(max_value);
                }
                self.owner_state.max_value = 0;
                self.owner_state.value0c = 0;
                self.owner_state.timer14.set_current(0);
            }
        }
    }

    pub fn clear_events(&mut self) {
        self.events.clear();
    }

    pub fn side_character_id_for_tests(&self, game_manager: &GameManagerState) -> i32 {
        self.side_character_id(game_manager)
    }

    pub fn side_pan(&self) -> i32 {
        if self.side_index != 0 { 500 } else { -500 }
    }
}

fn normal_motion(direction: i32, sht: &ShtFile) -> (Option<f32>, f32, f32) {
    match direction {
        4 => (Some(0.0), sht.normal_axis_speed, 0.0),
        3 => (Some(PI), -sht.normal_axis_speed, 0.0),
        1 => (Some(-1.570_796_4), 0.0, -sht.normal_axis_speed),
        2 => (Some(1.570_796_4), 0.0, sht.normal_axis_speed),
        5 => {
            let h = -sht.normal_diagonal_speed;
            (Some(-2.356_194_5), h, h)
        }
        7 => {
            let v = sht.normal_diagonal_speed;
            (Some(2.356_194_5), -v, v)
        }
        6 => {
            let h = sht.normal_diagonal_speed;
            (Some(-FRAC_PI_4), h, -h)
        }
        8 => {
            let v = sht.normal_diagonal_speed;
            (Some(FRAC_PI_4), v, v)
        }
        _ => (None, 0.0, 0.0),
    }
}

fn focused_motion(direction: i32, sht: &ShtFile) -> (Option<f32>, f32, f32) {
    match direction {
        4 => (Some(0.0), sht.focused_axis_speed, 0.0),
        3 => (Some(PI), -sht.focused_axis_speed, 0.0),
        1 => (Some(-1.570_796_4), 0.0, -sht.focused_axis_speed),
        2 => (Some(1.570_796_4), 0.0, sht.focused_axis_speed),
        5 => {
            let h = -sht.focused_diagonal_speed;
            (Some(-2.356_194_5), h, h)
        }
        7 => {
            let v = sht.focused_diagonal_speed;
            (Some(2.356_194_5), -v, v)
        }
        6 => {
            let h = sht.focused_diagonal_speed;
            (Some(-FRAC_PI_4), h, -h)
        }
        8 => {
            let v = sht.focused_diagonal_speed;
            (Some(FRAC_PI_4), v, v)
        }
        _ => (None, 0.0, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pl_modules_expose_all_sixteen_character_table_rows() {
        for (index, profile) in PLAYER_CHARACTER_PROFILES.iter().enumerate() {
            assert_eq!(profile.id as usize, index);
            assert_eq!(profile.table_values()[0], PLAYER_TABLE_303F0[index]);
            assert_eq!(profile.table_values()[1], PLAYER_TABLE_303F4[index]);
            assert_eq!(profile.table_values()[2], PLAYER_TABLE_303F8[index]);
            assert_eq!(profile.table_values()[3], PLAYER_TABLE_303FC[index]);
            assert_eq!(profile.table_values()[4], PLAYER_TABLE_30400[index]);
            assert_eq!(profile.focus_effect_id, PLAYER_FOCUS_EFFECT_IDS[index]);
        }
        assert_eq!(character_profile(-1), PLAYER_CHARACTER_PROFILES[0]);
        assert_eq!(character_profile(16), PLAYER_CHARACTER_PROFILES[0]);
        assert_eq!(character_profile(15), PLAYER_CHARACTER_PROFILES[15]);
    }
    use crate::core::unsorted::input::{LEFT, RIGHT, UP};
    use crate::core::unsorted::input::ReplayInputState;
    use std::f32::consts::SQRT_2;
    use crate::formats::sht::{ShtCallbacks, ShtDescriptor, ShtPowerLevel};

    impl PlayerState {
        fn config_state3_for_test(&mut self) {
            self.configure_state3_effect(1);
        }
    }

    fn descriptor(fire: i16, callbacks: ShtCallbacks) -> ShtDescriptor {
        ShtDescriptor {
            fire_interval: fire,
            position_offset_x: 1.0,
            position_offset_y: 2.0,
            hitbox_x: 8.0,
            hitbox_y: 10.0,
            angle: 0.5,
            speed: 4.0,
            damage: 12,
            shot_type: 0,
            animation_index: 1,
            sound_index: -1,
            callbacks,
            ..ShtDescriptor::default()
        }
    }

    fn make_sht(levels: Vec<Vec<ShtDescriptor>>) -> ShtFile {
        ShtFile {
            shot_power_level_count: levels.len() as u16,
            hurtbox_size: 8.0,
            graze_box_size: 16.0,
            item_collection_box_size: 24.0,
            normal_axis_speed: 4.0,
            focused_axis_speed: 2.0,
            normal_diagonal_speed: 2.828_427_2,
            focused_diagonal_speed: SQRT_2,
            charge_rate: 1.0,
            shot_duration: 5.0,
            mode_path0: SjisString(b"mode0".to_vec()),
            mode_path1: SjisString(b"mode1".to_vec()),
            mode_path2: SjisString(b"mode2".to_vec()),
            levels: levels
                .into_iter()
                .map(|mut descriptors| {
                    descriptors.push(ShtDescriptor {
                        fire_interval: -1,
                        ..ShtDescriptor::default()
                    });
                    ShtPowerLevel {
                        descriptors,
                        unknown_04: 0,
                    }
                })
                .collect(),
        }
    }

    fn setup_player() -> (PlayerState, ShtFile, GameManagerState, Rng, GameConfig) {
        let sht = make_sht(vec![
            vec![descriptor(
                0,
                ShtCallbacks {
                    update: 5,
                    collision: 1,
                    ..ShtCallbacks::default()
                },
            )],
            vec![descriptor(
                0,
                ShtCallbacks {
                    update: 2,
                    ..ShtCallbacks::default()
                },
            )],
        ]);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        gm.difficulty = 1;
        gm.side0_life_setting = 10;
        gm.side1_life_setting = 10;
        gm.sides[0].character_id = 2;
        let mut rng = Rng::new(123);
        let mut player = PlayerState::new(0, 0, 0);
        player.initialize_added(sht.clone(), &mut gm, &mut rng);
        (player, sht, gm, rng, GameConfig::initialize())
    }

    #[test]
    fn initialization_matches_character_tables_and_bounds_geometry() {
        let (player, _sht, gm, _rng, _cfg) = setup_player();
        assert_eq!(player.get_update_state(), 5);
        assert_eq!(player.header.state84, 10);
        assert_eq!(player.position, Float3::new(-160.0, 384.0, 0.49));
        assert_eq!(player.hurtbox_half_size, Float3::new(4.0, 4.0, 5.0));
        assert_eq!(player.graze_half_size, Float3::new(8.0, 8.0, 5.0));
        assert_eq!(player.item_collection_half_size, Float3::new(12.0, 12.0, 5.0));
        assert_eq!(player.table_values, [19, 38, 24, 45, 32]);
        assert_eq!(player.primary_sht.as_ref(), Some(&_sht));
        assert_eq!(player.focus_state(), 2);
        assert_eq!(player.timer303b0.current, 6);
        assert_eq!(player.timer303a4.current, -1);
        assert_eq!(player.scalar30388, 100.0);
        assert_eq!(gm.sides[0].character_id, 2);
    }

    #[test]
    fn movement_focus_diagonals_clamp_scripts_options_and_history() {
        let (mut player, _sht, mut gm, _rng, cfg) = setup_player();
        let mut input = ReplayInputState::new();
        input.history_current = RIGHT | FOCUS;
        player.options[0].update_callback = 7;
        player.header.state84 = 10;
        assert_eq!(
            player.update_movement_and_options(&input, &cfg, &gm, 1.0),
            0
        );
        assert_eq!(player.movement_direction, 4);
        assert_eq!(player.focus_state(), 1);
        assert_eq!(player.horizontal_speed, 2.0);
        assert_eq!(player.vertical_speed, 0.0);
        assert_eq!(player.movement.velocity, Float3::new(2.0, 0.0, 0.0));
        assert_eq!(player.movement.movement_angle, 0.0);
        assert_eq!(player.position.x, -136.0);
        assert_eq!(player.position.y, 384.0);
        assert_eq!(
            player.collision_bounds_min,
            player.position - player.hurtbox_half_size
        );
        assert_eq!(
            player.collision_bounds_max,
            player.position + player.hurtbox_half_size
        );
        assert_eq!(
            player.collision_bounds_min,
            player.position - player.hurtbox_half_size
        );
        assert_eq!(player.position_history[0], player.position);
        assert_eq!(player.options[0].timer.current, 1);
        assert!(player.events.contains(&PlayerEvent::SpawnFixedEffect {
            pool: EffectPool::Side(0),
            id: PLAYER_FOCUS_RING_EFFECT,
            position: Float3::new(-160.0, 384.0, 0.49),
            slot_index: 0,
            color: u32::MAX,
        }));
        assert!(player.events.contains(&PlayerEvent::SpawnFixedEffect {
            pool: EffectPool::Side(0),
            id: 17,
            position: Float3::new(-160.0, 384.0, 0.49),
            slot_index: 2,
            color: u32::MAX,
        }));
        assert!(player.events.contains(&PlayerEvent::SetAndExecuteScript {
            target: PlayerVmTarget::Main,
            side: 0,
            script: 3,
        }));
        assert!(player.events.contains(&PlayerEvent::OptionUpdateCallback {
            side: 0,
            option_index: 0,
            callback: 7,
        }));
        assert!(player.events.contains(&PlayerEvent::ExecuteScript {
            target: PlayerVmTarget::Option(0),
            side: 0,
        }));

        // Move up-left while focused and clamp at the left/top bounds.
        input.history_current = UP | LEFT | FOCUS;
        player.position = Float3::new(-135.0, 18.0, 0.49);
        player.events.clear();
        player.update_movement_and_options(&input, &cfg, &gm, 1.0);
        assert_eq!(player.movement_direction, 5);
        assert_eq!(player.position.x, -136.0);
        assert!((player.position.y - 16.585_787).abs() < 1e-4);
        assert!((player.movement.movement_angle + 2.356_194_5).abs() < 1e-5);

        // Releasing focus deactivates both fixed effects and switches speed.
        input.history_current = RIGHT;
        player.position = Float3::new(0.0, 100.0, 0.49);
        player.events.clear();
        player.update_movement_and_options(&input, &cfg, &gm, 1.0);
        assert_eq!(player.focus_state(), 0);
        assert_eq!(player.horizontal_speed, 4.0);
        assert!(player.events.contains(&PlayerEvent::InterruptFixedEffect {
            pool: EffectPool::Side(0),
            slot_index: 0,
        }));
        assert!(player.events.contains(&PlayerEvent::DeactivateFixedEffect {
            pool: EffectPool::Side(0),
            slot_index: 2,
        }));

        // Stopping to the right emits script 4 and does not shift history.
        input.history_current = 0;
        player.events.clear();
        let previous_position = player.position;
        player.update_movement_and_options(&input, &cfg, &gm, 1.0);
        assert_eq!(player.position, previous_position);
        assert!(player.events.contains(&PlayerEvent::SetAndExecuteScript {
            target: PlayerVmTarget::Main,
            side: 0,
            script: 4,
        }));
        assert_eq!(player.position_history[0], previous_position);

        // Mode 1 charges focus from held shoot/focus counters.
        let mut mode_cfg = cfg.clone();
        mode_cfg.side_focus_mode[0] = 1;
        input.auxiliary_2a = 8;
        input.history_current = FOCUS;
        player.position = Float3::new(0.0, 100.0, 0.49);
        player.events.clear();
        player.update_movement_and_options(&input, &mode_cfg, &gm, 1.0);
        assert_eq!(player.focus_state(), 1);
        input.auxiliary_2a = 7;
        player.update_movement_and_options(&input, &mode_cfg, &gm, 1.0);
        assert_eq!(player.focus_state(), 0);
        let _ = &mut gm;
    }

    #[test]
    fn charge_release_emits_card_attack_state3_and_spawns_power_level_shots() {
        let (mut player, _sht, mut gm, _rng, cfg) = setup_player();
        let mut input = ReplayInputState::new();
        input.history_current = SHOT;
        input.history_previous = 0;
        input.history_pressed = SHOT;
        player.header.state84 = 10;
        player.timer303b0.set_current(0);
        player.timer303bc.set_current(9);
        player.scalar30384 = 250.0;
        player.scalar30388 = 300.0;
        // First frame presses shot: starts normal firing timer303a4 = 0.
        player.update_charge_attack(&input, &cfg, &mut gm, 1.0, false);
        assert_eq!(player.timer303a4.current, 1);
        assert_eq!(player.shots[0].state, 1);
        assert_eq!(player.shots[0].descriptor.map(|d| d.fire_interval), Some(0));
        assert!(player.events.contains(&PlayerEvent::SetAndExecuteScript {
            target: PlayerVmTarget::Shot(0),
            side: 0,
            script: 6,
        }));

        // Hold for nine more frames: the charge hold counter reaches its
        // minimum at frame ten and the meter climbs past the threshold.
        input.history_pressed = 0;
        player.events.clear();
        for _ in 0..9 {
            player.update_charge_attack(&input, &cfg, &mut gm, 1.0, false);
        }
        assert!(player.scalar30384 >= 251.0);
        assert!(!player.charge_attack_active());

        // Release: tier 1 card attack starts, state 3 regions/effect are made,
        // resource pays 100 and the charge shot power level 1 spawns.
        input.history_current = 0;
        player.events.clear();
        player.update_charge_attack(&input, &cfg, &mut gm, 1.0, false);
        assert!(player.charge_attack_active());
        assert_eq!(player.get_update_state(), 3);
        assert_eq!(player.timer303c8.current, 0x30);
        assert_eq!(player.timer303bc.current, -1);
        assert_eq!(player.scalar30384, 0.0);
        assert!((player.scalar30388 - 200.0).abs() < f32::EPSILON);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::StartCardAttack {
                target_side: 1,
                callback_row: 0,
                attack_class: 0,
                value: 0,
                mode_path,
            } if mode_path.decode() == "mode0"
        )));
        assert!(player.events.contains(&PlayerEvent::SpawnEffect {
            pool: EffectPool::Side(0),
            id: PLAYER_STATE3_EFFECT_TIER1,
            position: player.position,
            count: 1,
            color: u32::MAX,
        }));
        assert!(player.events.contains(&PlayerEvent::DeactivateMeterVms { side: 0 }));
        assert_eq!(player.active_regions.len(), 2);
        let power_example = player
            .shots
            .iter()
            .find(|shot| shot.state == 1 && shot.update_callback == 2);
        assert!(power_example.is_some());
        assert_eq!(player.state_timer.current, 8);
    }

    #[test]
    fn tier3_charge_requires_no_opponent_category3_and_falls_back_to_tier2() {
        let (mut player, _sht, mut gm, _rng, cfg) = setup_player();
        let mut input = ReplayInputState::new();
        player.header.state84 = 10;
        player.scalar30384 = 400.0;
        player.update_charge_attack(&input, &cfg, &mut gm, 1.0, true);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::StartCardAttack {
                callback_row: 1,
                attack_class: 1,
                ..
            }
        )));
        assert_eq!(player.timer303c8.current, 0x40);
        assert_eq!(player.active_regions.len(), 2);
        assert_eq!(player.scalar30388, 1.0);

        let (mut player, _sht, mut gm, _rng, cfg) = setup_player();
        player.header.state84 = 10;
        player.scalar30384 = 400.0;
        player.scalar30388 = 400.0;
        input.history_current = 0;
        player.update_charge_attack(&input, &cfg, &mut gm, 1.0, false);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::StartCardAttack {
                callback_row: 2,
                attack_class: 2,
                ..
            }
        )));
        assert_eq!(player.timer303c8.current, 0x80);
        assert_eq!(player.scalar30388, 100.0);
    }

    #[test]
    fn spawn_and_update_shot_callbacks_cover_type1_transition_and_cleanup() {
        let mut sht = make_sht(vec![vec![
            descriptor(
                5,
                ShtCallbacks {
                    spawn: 1,
                    update: 2,
                    draw: 1,
                    collision: 2,
                },
            ),
            descriptor(
                7,
                ShtCallbacks {
                    spawn: 4,
                    ..ShtCallbacks::default()
                },
            ),
            descriptor(
                9,
                ShtCallbacks {
                    spawn: 7,
                    update: 1,
                    ..ShtCallbacks::default()
                },
            ),
        ]]);
        sht.levels[0].descriptors[2].angle = 0.0;
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        gm.difficulty = 1;
        gm.side0_life_setting = 10;
        gm.side1_life_setting = 10;
        let mut rng = Rng::new(7);
        let mut player = PlayerState::new(0, 0, 0);
        player.initialize_added(sht, &mut gm, &mut rng);
        player.header.state84 = 10;
        player.position = Float3::new(10.0, 20.0, 0.49);
        player.tracking.tracked_x = 100.0;
        player.tracking.tracked_y = 60.0;
        player.events.clear();

        // Value 5 matches descriptor 0 (spawn type 1).
        player.spawn_shots(5, 0);
        let shot = &player.shots[0];
        assert_eq!(shot.state, 1);
        assert_eq!(shot.shot_type, 2);
        assert_eq!(shot.trail_segment_count, 15);
        assert_eq!(shot.position.x, -999.0);
        assert_eq!(shot.velocity.z, 1.0);
        assert_eq!(shot.auxiliary, 2.0);
        assert!(shot.trail_vectors.iter().all(|p| p.x == -999.0));
        assert_eq!(player.transition_state.timer00.current, 30);
        assert_eq!(player.transition_state.shot, Some(0));

        // Type 2 update moves the shot to the player and spawns trail boxes.
        player.events.clear();
        player.update_shots(&gm, 1.0, 0);
        assert_eq!(player.transition_state.timer00.current, 29);
        assert_eq!(player.shots[0].state, 1);
        assert!((player.shots[0].position.x - (11.0 + libm::cosf(0.5) * 4.0)).abs() < 1e-5);
        assert!((player.shots[0].position.z - 0.44).abs() < 1e-6);
        assert_eq!(player.shots[0].trail_vectors[0].x, 11.0);
        assert!(player.active_regions.is_empty());
        assert!(player.events.contains(&PlayerEvent::ExecuteScript {
            target: PlayerVmTarget::Shot(0),
            side: 0,
        }));
        player.update_shots(&gm, 1.0, 0);
        assert!(!player.active_regions.is_empty());

        // Value 7 traverses spawn type 4 (returns 0, emits effect) without
        // spawning a shot; descriptor 2 then skips because 7 != 9.
        player.events.clear();
        player.spawn_shots(7, 0);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::SpawnFixedEffect {
                id: PLAYER_SHOT_SPAWN_EFFECT,
                slot_index: 5,
                ..
            }
        )));
        assert_eq!(player.shots[1].state, 0);

        // Value 9 traverses descriptors 0/1 and spawns type 7 into slot 1.
        player.tracking.tracked_x = 100.0;
        player.tracking.tracked_y = 60.0;
        player.events.clear();
        player.spawn_shots(9, 0);
        assert_eq!(player.shots[1].state, 1);
        assert_eq!(player.shots[1].update_callback, 1);
        assert_eq!(player.shots[1].collision_callback, 0);
        let aimed = player
            .shots
            .iter()
            .find(|shot| shot.state == 1 && shot.update_callback == 1)
            .expect("aimed shot");
        let expected = libm::atan2f(40.0, 90.0);
        assert!((aimed.angle - expected).abs() < 1e-5);
        assert!((aimed.velocity.x - libm::cosf(expected) * aimed.speed).abs() < 1e-5);

        // Run the transition timer down and ensure type 2 deactivates it.
        player.shots[0].timer.set_current(0);
        for _ in 0..30 {
            player.update_shots(&gm, 1.0, 0);
        }
        assert_eq!(player.shots[0].state, 0);
        assert_eq!(player.transition_state.shot, None);
        assert_eq!(player.transition_state.timer00.current, 0);

        // Type 1 homing update receives angle toward the tracking point.
        if let Some(shot) = player
            .shots
            .iter_mut()
            .find(|shot| shot.update_callback == 1 && shot.state == 1)
        {
            shot.timer.set_current(40);
            shot.timer.previous = 39;
            shot.speed = 4.0;
            shot.velocity = Float3::new(4.0, 0.0, 0.0);
            shot.position = Float3::new(10.0, 20.0, 0.5);
        } else {
            panic!("aimed shot missing");
        }
        player.update_shots(&gm, 1.0, 0);
        let aimed = player
            .shots
            .iter()
            .find(|shot| shot.update_callback == 1)
            .expect("aimed shot");
        assert!(aimed.velocity.y > 0.0);
        assert!(aimed.speed >= 1.0 && aimed.speed <= 10.0);
    }

    #[test]
    fn collision_regions_grow_expire_recycle_and_queries_find_hits() {
        let (mut player, _sht, _gm, _rng, _cfg) = setup_player();
        let center = Float3::new(5.0, 6.0, 0.0);
        let region_id = player.create_circle_type1(center, 1.0, 2.0, 2, 1);
        assert_eq!(player.active_regions, vec![region_id]);
        // Delay consumes one update, then lifetime expires and region recycles.
        player.update_collision_regions();
        assert_eq!(player.active_regions.len(), 1);
        assert_eq!(player.collision_regions[511].collision_delay40, 0);
        player.update_collision_regions();
        assert_eq!(player.active_regions.len(), 1);
        assert!((player.collision_regions[511].radius - 3.0).abs() < 1e-6);
        assert_eq!(player.collision_regions[511].lifetime, 1);
        player.update_collision_regions();
        assert!(player.active_regions.is_empty());
        assert_eq!(player.released_regions.len(), PLAYER_COLLISION_REGION_COUNT);
        assert_eq!(player.collision_regions[511].active3c, 0);

        // Sentinel is used when only one released region remains.
        player.released_regions.truncate(1);
        let sentinel_id = player.create_rect_type4(center, 10.0, 20.0, 2, 3, 0);
        assert_eq!(sentinel_id, CollisionRegionId::Sentinel);
        assert_eq!(player.collision_region_sentinel.active3c, 1);
        assert!(player.active_regions.is_empty());
        player.update_collision_regions();
        assert!(player.sentinel_linked);
        assert!(player.active_regions.is_empty());

        // Query appends box/laser/circle; find_collision and at-player detect.
        player.position = Float3::new(0.0, 0.0, 0.0);
        player.hurtbox_half_size = Float3::new(4.0, 4.0, 5.0);
        player.update_state = 0;
        player.state_timer.set_current(0);
        player.collision_bounds_min = player.position - player.hurtbox_half_size;
        player.collision_bounds_max = player.position + player.hurtbox_half_size;
        player.item_bounds_min = player.position - player.item_collection_half_size;
        player.item_bounds_max = player.position + player.item_collection_half_size;
        player.append_circle_record(Float3::new(10.0, 0.0, 0.0), 4.0, 42);
        player.append_box_record(Float3::new(8.0, 0.0, 0.0), Float3::new(4.0, 4.0, 0.0), 7);
        player.append_laser_record(
            Float3::new(20.0, 0.0, 0.0),
            Float3::new(10.0, 4.0, 0.0),
            Float3::new(0.0, 0.0, 0.0),
            0.0,
            9,
        );
        assert_eq!(player.collision_query.len(), 3);
        let record_index = player.find_collision_at_player().expect("query hit");
        assert_eq!(record_index, 0);
        assert_eq!(player.collision_query[0].unknown2c, 42);
        assert!(player.find_collision(Float3::new(10.0, 0.0, 0.0), Float3::new(4.0, 4.0, 5.0), 0.0).is_some());
        assert!(player.find_collision(Float3::new(100.0, 100.0, 0.0), Float3::new(4.0, 4.0, 5.0), 0.0).is_none());
        assert!(!player.calc_circle_collision(Float3::new(100.0, 0.0, 0.0), 2.0));
        assert!(!player.calc_item_collection_collision(Float3::new(100.0, 100.0, 0.0), Float3::new(1.0, 1.0, 0.0)));
        player.update_state = 3;
        assert!(player.calc_item_collection_collision(Float3::new(0.0, 0.0, 0.0), Float3::new(1.0, 1.0, 0.0)));
        player.update_state = 0;
        player.collision_bounds_min = player.position - player.hurtbox_half_size;
        player.collision_bounds_max = player.position + player.hurtbox_half_size;
        assert!(player.calc_item_box_collision(Float3::new(0.0, 0.0, 0.0), Float3::new(1.0, 1.0, 0.0)));
    }

    #[test]
    fn calc_damage_applies_shot_collision_callbacks_and_timed_regions() {
        let (mut player, _sht, _gm, _rng, _cfg) = setup_player();
        player.header.state84 = 10;
        player.timer303c8.tick(1.0);
        player.shots[0].state = 1;
        player.shots[0].position = Float3::new(0.0, 0.0, 0.5);
        player.shots[0].hitbox = Float3::new(10.0, 10.0, 1.0);
        player.shots[0].damage = 30;
        player.shots[0].shot_type = 0;
        player.shots[0].collision_callback = 1;
        player.shots[1].state = 1;
        player.shots[1].position = Float3::new(0.0, 0.0, 0.5);
        player.shots[1].hitbox = Float3::new(10.0, 10.0, 1.0);
        player.shots[1].damage = 25;
        player.shots[1].shot_type = 4;
        player.shots[1].collision_callback = 0;
        player.shots[1].animation_index = 2;
        player.create_circle_type4(Float3::new(0.0, 0.0, 0.0), 5.0, 0.0, 2, 0, 0);
        player.create_rect_type4(Float3::new(50.0, 50.0, 0.0), 10.0, 10.0, 5, 0, 0);
        let mut secondary = 0;
        let damage = player.calc_damage_to_enemy(
            Float3::new(0.0, 0.0, 0.0),
            Float3::new(20.0, 20.0, 0.0),
            &mut secondary,
        );
        // Shot 0 callback type1 increments count without damage; shot 1 deals
        // 25 and marks hit + laser ring; circle region type4 adds 2 damage/2 sec.
        assert_eq!(player.shot_collision_count, 1);
        assert_eq!(player.shots[1].state, 2);
        assert_eq!(secondary, 2);
        assert_eq!(damage, 33);
        assert!(player.events.contains(&PlayerEvent::PlaySound {
            id: SOUND_LASER_0,
            pan: -500,
        }));
        let mut secondary = 0;
        player.timer303c8.previous = player.timer303c8.current;
        // Timer has not ticked this frame, so damage returns zero.
        assert_eq!(
            player.calc_damage_to_enemy(
                Float3::new(0.0, 0.0, 0.0),
                Float3::new(20.0, 20.0, 0.0),
                &mut secondary,
            ),
            0
        );
    }
    #[test]
    fn owner_reward_updates_ledger_emits_popup_callbacks_and_spawn_effects() {
        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        let inputs = PlayerFrameInputs::default();
        gm.difficulty = 1;
        gm.rank_level = 0;
        player.owner_state.reward_callback = 0;
        player.position = Float3::new(0.0, 100.0, 0.49);
        let origin = Float3::new(10.0, 20.0, 0.0);
        player.apply_owner_reward(origin, 1, 10, 0, 1000, &mut gm, &mut rng, &inputs);
        assert_eq!(player.owner_state.state, 1);
        assert_eq!(player.owner_state.max_state, 1);
        assert_eq!(player.owner_state.value0c, 1000);
        assert_eq!(player.owner_state.reward_meter, 1);
        assert_eq!(player.owner_state.spawn_counter, 10);
        assert_eq!(player.owner_state.timer20.current, 30);
        assert_eq!(player.owner_state.max_value, 1000);
        assert_eq!(player.owner_state.timer14.current, 75);
        assert!(!player.events.iter().any(|e| matches!(e, PlayerEvent::CreateScorePopup { .. })));

        // State 2 triggers a white popup; value34=150 crosses callback 0's
        // 140 threshold and spawns one ex-attack, leaving 10.
        player.events.clear();
        player.apply_owner_reward(origin, 1, 0, 150, 0, &mut gm, &mut rng, &inputs);
        assert_eq!(player.owner_state.state, 2);
        assert!(player.events.contains(&PlayerEvent::CreateScorePopup {
            side: 0,
            position: origin,
            value: 1000,
            color: 0xFFFF_FFFF,
        }));
        assert!(player.events.contains(&PlayerEvent::SpawnExAttack {
            attack_type: 0,
            position: origin,
            side: 0,
            argument: 0,
        }));
        assert_eq!(player.owner_state.value34, 10);
        assert_eq!(player.owner_state.timer20.current, 35);
        assert_eq!(player.owner_state.timer14.current, 80);

        // Crossing 100000 triggers a tier-3 card attack request.
        player.events.clear();
        player.apply_owner_reward(origin, 0, 0, 0, 100_000, &mut gm, &mut rng, &inputs);
        assert_eq!(player.owner_state.value0c, 101_000);
        assert!(player.events.iter().any(|e| matches!(
            e,
            PlayerEvent::StartCardAttack {
                target_side: 1,
                callback_row: 2,
                attack_class: 2,
                ..
            }
        )));

        // Two reward-enemy spawns from 120 meter+120 spawn counter, then one
        // combo effect from crossing the 120 reward-meter threshold.
        player.events.clear();
        player.owner_state.reward_meter = 1;
        player.owner_state.spawn_counter = 10;
        player.apply_owner_reward(origin, 120, 120, 0, 0, &mut gm, &mut rng, &inputs);
        let spawn_events: Vec<_> = player
            .events
            .iter()
            .filter_map(|event| match event {
                PlayerEvent::SpawnRewardEffect {
                    pool: EffectPool::Shared,
                    id,
                    value_a4,
                    value_a6,
                    side,
                    delay,
                    ..
                } => Some((*id, *value_a4, *value_a6, *side, *delay)),
                _ => None,
            })
            .collect();
        assert_eq!(spawn_events.len(), 2);
        assert_eq!(spawn_events[0].0, 3);
        assert_eq!(spawn_events[0].2, 1);
        assert_eq!(spawn_events[0].4, 0.0);
        assert_eq!(spawn_events[1].4, 0.0);
        assert_eq!(player.owner_state.spawn_counter, 10);
        assert_eq!(player.owner_state.reward_meter, 101);
        player.events.clear();
        player.apply_owner_reward(origin, 20, 0, 0, 0, &mut gm, &mut rng, &inputs);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::SpawnRewardEffect {
                id: 1,
                value_a6: 4,
                ..
            }
        )));
        assert_eq!(player.owner_state.reward_meter, 1);
    }

    #[test]
    fn tail_states_spawn_update_collect_rewards_and_prepare_draw() {
        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        let mut inputs = PlayerFrameInputs::default();
        player.set_update_state(0);
        player.position = Float3::new(0.0, 100.0, 0.49);
        player.item_collection_half_size = Float3::new(12.0, 12.0, 5.0);
        player.item_bounds_min = player.position - player.item_collection_half_size;
        player.item_bounds_max = player.position + player.item_collection_half_size;
        gm.rank_level = 1;
        gm.difficulty = 0;
        player.events.clear();

        // Blocked transition suppresses tail spawn.
        inputs.front_transition_vm_count = 1;
        player.spawn_reward_tail_state(TAIL_RESPAWN_RESOURCE, player.position, &inputs);
        assert_eq!(player.tail_states[0].active, 0);
        inputs.front_transition_vm_count = 0;

        // Respawn tail falls, is collected and caps the resource at 400.
        player.spawn_reward_tail_state(TAIL_RESPAWN_RESOURCE, player.position, &inputs);
        assert_eq!(player.tail_states[0].active, 1);
        assert_eq!(player.tail_states[0].velocity, Float3::new(0.0, -1.5, 0.0));
        assert!(player.events.contains(&PlayerEvent::SetAndExecuteScript {
            target: PlayerVmTarget::Tail(0),
            side: 0,
            script: 70,
        }));
        player.events.clear();
        player.update_before_state(&mut gm, &mut rng, &inputs);
        assert_eq!(player.tail_states[0].active, 0);
        assert!((player.tail_states[0].velocity.y + 1.47).abs() < 1e-4);
        assert_eq!(player.scalar30388, 400.0);
        assert!(player.events.contains(&PlayerEvent::PlaySound {
            id: SOUND_POWERUP,
            pan: -500,
        }));
        assert!(player.events.contains(&PlayerEvent::FrontUpdateMeterHundreds {
            side: 0,
            level: 4,
        }));

        // Opponent-burst tail emits rank+difficulty-based reward effects.
        player.events.clear();
        player.spawn_reward_tail_state(TAIL_OPPONENT_BURST, player.position, &inputs);
        player.update_before_state(&mut gm, &mut rng, &inputs);
        assert_eq!(player.tail_states[0].active, 0);
        let burst_count = player
            .events
            .iter()
            .filter(|event| matches!(
                event,
                PlayerEvent::SpawnRewardEffect {
                    value_a4: 3,
                    value_a6: 4,
                    ..
                }
            ))
            .count();
        assert_eq!(burst_count, 11);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::SpawnRewardEffect {
                delay,
                side: 0,
                ..
            } if (*delay - 20.0).abs() < 1e-5
        )));

        // Uncollected tail updates target override for tracking.
        player.events.clear();
        player.spawn_reward_tail_state(TAIL_COMBO_400, Float3::new(80.0, 220.0, 0.0), &inputs);
        player.update_before_state(&mut gm, &mut rng, &inputs);
        assert_eq!(player.tail_states[0].active, 1);
        assert_eq!(player.target_override.x, 80.0);
        assert!((player.target_override.y - 309.25).abs() < 1e-4);
        player.prepare_tail_state_draw(&gm, PlayerRenderOrigin::default());
        assert_eq!(player.tail_states[0].vm.pos.x, 80.0 - gm.coordinate_offset_x);
        assert_eq!(player.tail_states[0].vm.pos.z, 0.15);
    }

    #[test]
    fn bullet_cancel_collision_reward_and_graze_paths() {
        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        let inputs = PlayerFrameInputs::default();
        player.set_update_state(0);
        player.state_timer.set_current(0);
        player.position = Float3::new(0.0, 0.0, 0.0);
        player.graze_bounds_min = Float3::new(-8.0, -8.0, 0.0);
        player.graze_bounds_max = Float3::new(8.0, 8.0, 0.0);
        let region_id = player.create_circle_type2(Float3::new(0.0, 0.0, 0.0), 10.0, 0.0, 0, 10, 0);
        let bullet = BulletCollisionInfo {
            bullet_type: 0,
            color: 2,
            speed: 3.0,
            controller_side_index: 1,
            extra_attribute: 5,
        };
        // A non-zero bullet type does not get cancelled by type 2/3 regions.
        let mut non_cancel = bullet;
        non_cancel.bullet_type = 1;
        assert_eq!(
            player.check_bullet_collision(
                Float3::new(0.0, 0.0, 0.0),
                Float3::new(4.0, 4.0, 0.0),
                Some(non_cancel),
                &mut gm,
                &mut rng,
                &inputs,
            ),
            0
        );
        assert_eq!(
            player.check_bullet_collision(
                Float3::new(0.0, 0.0, 0.0),
                Float3::new(4.0, 4.0, 0.0),
                Some(bullet),
                &mut gm,
                &mut rng,
                &inputs,
            ),
            2
        );
        assert_eq!(gm.sides[0].runtime.score, 5);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::SpawnEffectWithVelocity {
                pool: EffectPool::Shared,
                id: 1,
                cancel: Some(BulletCancelPayload {
                    bullet_type: 0,
                    color: 2,
                    side: 1,
                    extra_attribute: 5,
                    ..
                }),
                ..
            }
        )));
        assert!(player.events.contains(&PlayerEvent::PlaySound {
            id: SOUND_BULLET_ERASE,
            pan: -500,
        }));
        assert_eq!(player.owner_state.state, 1);
        assert_eq!(player.owner_state.reward_meter, 2);
        assert_eq!(player.owner_state.spawn_counter, 2);
        assert!((player.scalar30388 - 100.2).abs() < 1e-4);
        assert_eq!(player.collision_regions[511].hit_count2c, 1);
        assert_eq!(player.active_regions, vec![region_id]);

        // Graze uses a 60-pixel outer expansion around graze bounds.
        player.events.clear();
        assert_eq!(
            player.check_graze_collision(
                Float3::new(20.0, 0.0, 0.0),
                Float3::new(2.0, 2.0, 0.0),
                None,
                &mut gm,
                &mut rng,
                &inputs,
            ),
            1
        );
        assert_eq!(
            player.check_graze_collision(
                Float3::new(200.0, 0.0, 0.0),
                Float3::new(2.0, 2.0, 0.0),
                None,
                &mut gm,
                &mut rng,
                &inputs,
            ),
            0
        );
    }

    #[test]
    fn death_state_regular_and_character8_bonus_paths() {
        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        let inputs = PlayerFrameInputs::default();
        player.set_update_state(0);
        player.header.state84 = 1;
        player.position = Float3::new(12.0, 30.0, 0.49);
        player.owner_state.max_value = 500;
        gm.rank_tier = 1;
        gm.ex_gauge_bonus = 2000;
        player.enter_death_state(&mut gm, &mut rng, &inputs);
        assert_eq!(player.header.state84, 0);
        assert_eq!(player.get_update_state(), 4);
        assert_eq!(player.timer303c8.current, 0);
        assert_eq!(gm.sides[0].runtime.score, 50);
        assert_eq!(gm.ex_gauge_bonus, 500);
        assert_eq!(player.owner_state.max_value, 0);
        assert!((player.movement.velocity.x.powi(2) + player.movement.velocity.y.powi(2) - 1.0).abs() < 1e-5);
        assert!(player.events.contains(&PlayerEvent::PlayPositionedSound {
            id: SOUND_PICHUN,
            x: 12.0,
        }));
        assert!(player.events.contains(&PlayerEvent::SelectOpponentSide { side: 1 }));
        assert!(player.events.contains(&PlayerEvent::SpawnFixedEffect {
            pool: EffectPool::Side(0),
            id: PLAYER_DEATH_RING_EFFECT,
            position: Float3::new(12.0, 30.0, 0.49),
            slot_index: 4,
            color: 0xFF40_40FF,
        }));
        assert!(player.events.contains(&PlayerEvent::SetFrontNativeTimer {
            side: 0,
            timer: 60,
            color: 0x80FF_0000,
        }));

        // Low-life death decrements by rank step until state 1 warns.
        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        gm.rank_tier = 2;
        player.header.state84 = 3;
        player.enter_death_state(&mut gm, &mut rng, &inputs);
        assert_eq!(player.header.state84, 1);
        assert!(player.events.contains(&PlayerEvent::FrontClearState { side: 0, state: 0 }));
        assert!(player.events.contains(&PlayerEvent::PlaySound {
            id: SOUND_LOW_LIFE_WARNING,
            pan: -500,
        }));

        // Character 8 spends 400 resource into tier-3 instead of dying.
        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        player.character_id = 8;
        player.header.state84 = 1;
        player.scalar30388 = 400.0;
        player.scalar30384 = 150.0;
        player.enter_death_state(&mut gm, &mut rng, &inputs);
        assert_eq!(player.get_update_state(), 3);
        assert_eq!(player.timer303c8.current, 0x80);
        assert_eq!(player.scalar30384, 0.0);
        assert_eq!(player.scalar30388, 0.0);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::StartCardAttack {
                callback_row: 2,
                attack_class: 2,
                ..
            }
        )));
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::SpawnEffect {
                pool: EffectPool::Side(0),
                id: PLAYER_STATE3_EFFECT_TIER3,
                ..
            }
        )));
    }

    #[test]
    fn bomb_state_and_stage_c_query_trigger_death() {
        let (mut player, _sht, _gm, _rng, _cfg) = setup_player();
        let mut input = ReplayInputState::new();
        let inputs = PlayerFrameInputs::default();
        input.history_current = crate::core::unsorted::input::BOMB;
        player.set_update_state(0);
        player.scalar30388 = 200.0;
        player.update_bomb_state(&input, &inputs);
        assert_eq!(player.scalar30388, 0.0);
        assert_eq!(player.scalar30384, 0.0);
        assert_eq!(player.get_update_state(), 3);
        assert!(player.events.iter().any(|event| matches!(
            event,
            PlayerEvent::StartCardAttack {
                callback_row: 0,
                attack_class: 0,
                ..
            }
        )));

        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        player.set_update_state(0);
        player.state_timer.set_current(0);
        player.position = Float3::new(0.0, 100.0, 0.49);
        player.hurtbox_half_size = Float3::new(4.0, 4.0, 5.0);
        player.collision_bounds_min = player.position - player.hurtbox_half_size;
        player.collision_bounds_max = player.position + player.hurtbox_half_size;
        player.append_circle_record(player.position, 4.0, 0);
        player.header.state84 = 1;
        assert!(player.update_stage_c(&mut gm, &mut rng, &inputs));
        assert_eq!(player.get_update_state(), 4);
    }

    #[test]
    fn on_update_runs_common_movement_shots_owner_and_charge_and_clear_events() {
        let (mut player, _sht, mut gm, mut rng, cfg) = setup_player();
        let mut input = ReplayInputState::new();
        input.history_current = RIGHT;
        let inputs = PlayerFrameInputs::default();
        player.set_update_state(0);
        player.header.state84 = 10;
        player.position = Float3::new(0.0, 100.0, 0.49);
        player.events.clear();
        assert_eq!(player.on_update(&mut input, &cfg, &mut gm, &mut rng, &inputs), 1);
        assert_eq!(player.position.x, 4.0);
        assert_eq!(player.owner_state.active_frame_counter, 1);
        assert_eq!(player.timer303c8.current, 121);
        assert_eq!(player.timer303b0.current, 5);
        assert!(player.events.contains(&PlayerEvent::ExecuteScript {
            target: PlayerVmTarget::Main,
            side: 0,
        }));
        assert!(player.events.contains(&PlayerEvent::DeactivateMeterVms { side: 0 }));

        // Extra-mode front-clear timing request uses opponent parameter and
        // metric timer.
        let (mut player, _sht, mut gm, mut rng, cfg) = setup_player();
        gm.game_mode = 1;
        let mut input = ReplayInputState::new();
        let inputs = PlayerFrameInputs {
            opponent_selected_parameter: 30,
            opponent_header_timer5c: 100,
            ..PlayerFrameInputs::default()
        };
        player.set_update_state(0);
        player.header.state84 = 10;
        player.set_front_side_clear_pending(true);
        player.events.clear();
        player.on_update(&mut input, &cfg, &mut gm, &mut rng, &inputs);
        assert!(!player.front_side_clear_pending());
        assert!(player.events.contains(&PlayerEvent::PlaySound {
            id: SOUND_LOW_LIFE_WARNING,
            pan: -500,
        }));
        assert!(player.events.contains(&PlayerEvent::FrontClearState { side: 0, state: 0 }));
        assert!(player.events.contains(&PlayerEvent::FrontSetPatternTiming {
            side: 0,
            timing: 30 * 60 - 100,
        }));

        // State 4 respawn check clamps and respawns at 60 frames or adds
        // resource and enters state 3 below 60.
        let (mut player, _sht, gm, _rng, _cfg) = setup_player();
        player.set_update_state(4);
        player.header.state84 = 5;
        player.scalar30388 = 100.0;
        player.position = Float3::new(0.0, 100.0, 0.49);
        player.movement.velocity = Float3::new(100.0, -1000.0, 0.0);
        player.timer303c8.set_current(20);
        assert_eq!(player.check_state4(&gm), 0);
        assert_eq!(player.position.x, gm.playfield_min_x + gm.playfield_clamp_width);
        assert_eq!(player.position.y, gm.playfield_min_y);
        player.timer303c8.set_current(60);
        assert_eq!(player.check_state4(&gm), 0);
        assert_eq!(player.get_update_state(), 3);
        assert_eq!(player.timer303c8.current, 60);
        assert!((player.scalar30388 - 180.0).abs() < 1e-4);
        assert_eq!(player.active_regions.len(), 2);

        // State 3 common update expires timers and notifies state-effect
        // deactivation.
        let (mut player, _sht, _gm, _rng, _cfg) = setup_player();
        player.config_state3_for_test();
        player.events.clear();
        for _ in 0..48 {
            player.update_common(1.0, 0);
        }
        assert_eq!(player.get_update_state(), 0);
        assert_eq!(player.timer303c8.current, 0);
        assert!(player.events.contains(&PlayerEvent::DeactivateStateEffect { side: 0 }));
    }

    #[test]
    fn pattern_offsets_and_transition_special_shapes() {
        let (mut player, _sht, _gm, _rng, _cfg) = setup_player();
        player.movement.speed_multiplier0 = 0.5;
        player.movement.speed_multiplier1 = 0.5;
        let (ox, oy) = player.resolve_pattern_offset(5, false);
        assert!((ox + 2.828_427_2 * 0.5).abs() < 1e-5);
        assert!((oy - ox).abs() < 1e-5);
        let (ox, oy) = player.resolve_pattern_offset(8, true);
        assert!((ox - (SQRT_2 * 0.5)).abs() < 1e-5);
        assert!((oy - ox).abs() < 1e-5);
        assert_eq!(PLAYER_PATTERN_CONFIGS.len(), 71);
        assert_eq!(PLAYER_PATTERN_CONFIGS[0].protocol_value, 3);
        assert_eq!(PLAYER_PATTERN_CONFIGS[70].opening_short, 120);

        let (mut player, _sht, _gm, _rng, _cfg) = setup_player();
        player.timer303c8.set_current(0);
        player.transition_special(1.0, 0);
        assert_eq!(player.transition_state.transition_counter, 60);
        assert_eq!(player.position.x, -176.0);
        assert_eq!(player.position.y, 448.0);
        assert_eq!(player.main_vm.flags & 0x30, 0x10);
        assert_eq!(player.main_vm.color1[3], 0);
        player.timer303c8.set_current(30);
        player.transition_special(1.0, 0);
        assert_eq!(player.get_update_state(), 3);
        assert_eq!(player.position, Float3::new(0.0, 384.0, 0.49));
        assert_eq!(player.main_vm.scale.x, 1.0);
        assert_eq!(player.main_vm.scale.y, 1.0);
        assert_eq!(player.main_vm.color1, [0xFF, 0xFF, 0xFF, 0xFF]);
        assert_eq!(player.main_vm.flags & 0x30, 0);
    }

    #[test]
    fn selector_clears_input_updates_opening_timers_and_tracks_target_enemy() {
        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        player.selector = 1;
        player.set_update_state(0);
        player.header.state84 = 1;
        player.position = Float3::new(0.0, 200.0, 0.49);
        player.target_override.x = -1000.0;
        gm.sides[0].selected_parameter = 5;
        let mut input = ReplayInputState::new();
        input.history_current = 0xFFFF;
        input.history_pressed = 0xFFFF;
        input.history_released = 0xFFFF;
        input.current_input = 0xFFFF;
        input.auxiliary_2a = 99;
        let input_key_codes = input.key_codes58;
        let mut inputs = PlayerFrameInputs::default();
        player.header.timer5c.set_current(599);
        player.update_selector_state(&mut input, &mut gm, &mut rng, &inputs);
        assert_eq!(input.key_codes58, input_key_codes);
        assert_eq!(input.auxiliary_2a, 0);
        assert_eq!(player.header.timer5c.current, 600);
        assert_eq!(player.header.flags & 1, 1);
        assert_eq!(gm.value_bc, PLAYER_PATTERN_CONFIGS[5].protocol_value);
        // secondary timer requires another 10 seconds in phase 1
        player.header.timer68.set_current(599);
        player.update_selector_state(&mut input, &mut gm, &mut rng, &inputs);
        assert_eq!(player.header.timer68.current, 600);
        assert_eq!(player.header.flags & 2, 2);

        // With flags bit 1 set and a priority enemy, the target branch
        // requests pattern 6 (0x90) when the enemy is to the right.
        player.pattern.recent_pattern_flags = [1, 2, 3, 4, 5, 6, 7, 8];
        inputs.priority_enemy_position = Some(Float3::new(100.0, 50.0, 0.0));
        inputs.priority_enemy_secondary_flags = 0;
        inputs.side_active_enemy_count = 1;
        player.update_selector_state(&mut input, &mut gm, &mut rng, &inputs);
        assert_eq!(input.history_current & 0x90, 0x90);
        assert_eq!(player.header.timer00.current, 3);
        // Target to the left requests pattern 5 (0x50) with same height.
        player.header.timer00.set_current(10);
        inputs.priority_enemy_position = Some(Float3::new(-100.0, 50.0, 0.0));
        player.update_selector_state(&mut input, &mut gm, &mut rng, &inputs);
        assert_eq!(input.history_current & 0x50, 0x50);

        // Reward-enemy pressure sets the alternate bit and alternate speed.
        inputs.priority_enemy_position = None;
        inputs.side_reward_enemy_count = 4;
        player.header.flags = 0;
        player.header.timer5c.set_current(0);
        player.update_selector_state(&mut input, &mut gm, &mut rng, &inputs);
        assert_eq!(input.history_current & 4, 4);

        // Collision query at the current cell rejects patterns 0/0 and picks
        // grid pattern 3 (0x40) from row 6.
        let (mut player, _sht, mut gm, mut rng, _cfg) = setup_player();
        player.selector = 1;
        player.set_update_state(0);
        player.header.state84 = 1;
        player.header.flags = 1;
        player.header.timer5c.set_current(600);
        player.position = Float3::new(0.0, 200.0, 0.49);
        player.target_override.x = -1000.0;
        player.movement.speed_multiplier0 = 1.0;
        player.movement.speed_multiplier1 = 1.0;
        player.movement.speed_multiplier2 = 1.0;
        player.movement.speed_multiplier3 = 1.0;
        player.pattern.recent_pattern_flags = [1, 2, 3, 4, 5, 6, 7, 8];
        gm.sides[0].selected_parameter = 5;
        let mut input = ReplayInputState::new();
        let inputs = PlayerFrameInputs::default();
        if let Some(sht) = player.primary_sht.as_mut() {
            sht.hurtbox_size = 0.0;
        }
        player.append_circle_record(Float3::new(0.0, 200.0, 0.0), 0.5, 0);
        player.update_selector_state(&mut input, &mut gm, &mut rng, &inputs);
        assert_eq!(player.pattern.current_pattern, 3);
        assert_eq!(input.history_current & 0x40, 0x40);
        assert_eq!(player.pattern.recent_pattern_flags[0], 0x40);
    }

}
