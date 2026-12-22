//! TH09 ECL runtime context, operand resolvers and interpolation callbacks
//! (`EclContext`, `ResolveInt`, `ResolveFloat`, lvalue resolvers,
//! `InterpolateLinear`, `InterpolateHermite`, `EclManager::InitializeSubroutine`).

use crate::core::unsorted::fmath::atan2_f;
use crate::core::bullet::{BulletSpawnDescriptor, EclBulletEvent, Laser, LASER_SLOT_CAPACITY};
use crate::core::gamemanager::GameManagerState;
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float2, Float3, PI, TWO_PI};
use crate::formats::ecl::operand::*;
use crate::formats::ecl::EclFile;

pub const ECL_MAIN_CALL_STACK_CAPACITY: usize = 16;
pub const ECL_INTERPOLATION_SLOT_COUNT: usize = 8;
pub const ECL_CHILD_CONTEXT_COUNT: usize = 4;

pub const OPERAND_OPPOSING_PLAYER_INITIAL_STATE: i32 = 0x2775;

/// `EclInterpolationSlot`: one 0x30-byte interpolation record inside an
/// `EclContext`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EclInterpolationSlot {
    pub callback: Option<u8>,
    pub timer: ZunTimer,
    pub duration: i32,
    pub callback_index: i32,
    pub easing: i32,
    pub parameters: [f32; 4],
    pub affected_variable: f32,
}

impl Default for EclInterpolationSlot {
    fn default() -> Self {
        Self {
            callback: None,
            timer: ZunTimer::default(),
            duration: 0,
            callback_index: 0,
            easing: 0,
            parameters: [0.0; 4],
            affected_variable: 0.0,
        }
    }
}

/// ANM actions queued by ECL movement opcodes for the owning Enemy/ANM runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EclAnmEvent {
    SetMainScript { alternate: bool, script: i32 },
    SetExtraScript { alternate: bool, vm_index: i32, script: i32 },
    ClearExtraScript { vm_index: i32 },
    PlaySpecial { alternate: bool, script: i16 },
    InterruptMain { interrupt: i16 },
    InterruptSecondary { vm_index: i32, interrupt: i16 },
    InitializeHorizontalTextureStrip { vertex_count: i32 },
}

/// Side-effect requests emitted by ECL state/late opcodes for the manager,
/// effect, sound and background runtimes.
#[derive(Clone, Debug, PartialEq)]
pub enum EclHostEvent {
    PlayPositionedSound { sound_id: i32, x: f32 },
    SetBossSlot { slot: i32, active: bool },
    BossMarkerInterrupt { slot: i32, state: i32 },
    BossMarkerPosition { slot: i32, position: Float3 },
    SpawnEffect {
        id: i32,
        position: Float3,
        argument1: i32,
        argument2: u32,
        velocity: Option<Float3>,
    },
    SetBackgroundScriptLabel { label: i32 },
    SetTimelineSpawnsSuppressed { value: i32 },
    RemoveBulletsInRadius { position: Float3, radius: f32 },
    RemoveAllBullets { mode: i32 },
    SpawnExAttack {
        kind: i32,
        position: Float3,
        side: i32,
        parameter_point: Option<Float3>,
    },
    SetBothSideFlagBit0 { value: i32 },
    ResetBulletsForTimeStop {
        source_side: i32,
        acceleration_magnitude: f32,
    },
    PlaySound { id: i32 },
    SpawnEnemyRequest {
        subroutine: i32,
        position: Float3,
        life: i32,
        defeat_token_type: i32,
        score: i32,
        use_opposing_ecl_manager: i32,
        relative: bool,
        initial_variables: EclVariableBanks,
    },
    KillAllNonBossEnemies {
        transition_value: i32,
        starting_value: i32,
    },
    TriggerSideOwnerState { side_category: u32 },
}

/// Compact copy of the six contiguous ECL variable banks (0x78 bytes).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EclVariableBanks {
    pub int_variables_1c: [i32; 8],
    pub float_variables_3c: [f32; 8],
    pub int_variables_5c: [i32; 4],
    pub float_variables_6c: [f32; 2],
    pub int_variables_74: [i32; 4],
    pub float_variables_84: [f32; 4],
}

impl EclVariableBanks {
    pub fn from_context(context: &EclContext) -> Self {
        Self {
            int_variables_1c: context.int_variables_1c,
            float_variables_3c: context.float_variables_3c,
            int_variables_5c: context.int_variables_5c,
            float_variables_6c: context.float_variables_6c,
            int_variables_74: context.int_variables_74,
            float_variables_84: context.float_variables_84,
        }
    }

    pub fn copy_to_context(&self, context: &mut EclContext) {
        context.int_variables_1c = self.int_variables_1c;
        context.float_variables_3c = self.float_variables_3c;
        context.int_variables_5c = self.int_variables_5c;
        context.float_variables_6c = self.float_variables_6c;
        context.int_variables_74 = self.int_variables_74;
        context.float_variables_84 = self.float_variables_84;
    }
}

/// `EclContext`: 0x22C-byte ECL execution context.
#[derive(Clone, Debug, PartialEq)]
pub struct EclContext {
    pub current_instruction: Option<usize>,
    pub time: ZunTimer,
    pub per_frame_callback: Option<usize>,
    pub per_frame_instruction: Option<usize>,
    pub int_variables_1c: [i32; 8],
    pub float_variables_3c: [f32; 8],
    pub int_variables_5c: [i32; 4],
    pub float_variables_6c: [f32; 2],
    pub int_variables_74: [i32; 4],
    pub float_variables_84: [f32; 4],
    pub secondary_time: ZunTimer,
    pub interpolation_slots: [EclInterpolationSlot; ECL_INTERPOLATION_SLOT_COUNT],
    pub context_ordinal: i32,
    pub subroutine_id: i16,
}

impl Default for EclContext {
    fn default() -> Self {
        Self {
            current_instruction: None,
            time: ZunTimer::default(),
            per_frame_callback: None,
            per_frame_instruction: None,
            int_variables_1c: [0; 8],
            float_variables_3c: [0.0; 8],
            int_variables_5c: [0; 4],
            float_variables_6c: [0.0; 2],
            int_variables_74: [0; 4],
            float_variables_84: [0.0; 4],
            secondary_time: ZunTimer::default(),
            interpolation_slots: [EclInterpolationSlot::default(); ECL_INTERPOLATION_SLOT_COUNT],
            context_ordinal: 0,
            subroutine_id: 0,
        }
    }
}

impl EclContext {
    /// Copy the six contiguous context variable banks (0x78 bytes) exactly as
    /// `EnemyManager::SpawnEnemy` copies `initialVariables` into a new
    /// enemy's main context.
    pub fn copy_variable_banks_from(&mut self, source: &EclContext) {
        self.int_variables_1c = source.int_variables_1c;
        self.float_variables_3c = source.float_variables_3c;
        self.int_variables_5c = source.int_variables_5c;
        self.float_variables_6c = source.float_variables_6c;
        self.int_variables_74 = source.int_variables_74;
        self.float_variables_84 = source.float_variables_84;
    }
}

/// One allocated child ECL context block (`ChildEclBlock`).
#[derive(Clone, Debug, PartialEq)]
pub struct EclChildBlock {
    pub subroutine_id: i32,
    pub context: EclContext,
    pub call_stack: [EclContext; ECL_MAIN_CALL_STACK_CAPACITY],
    pub call_stack_depth: i16,
}

impl Default for EclChildBlock {
    fn default() -> Self {
        Self {
            subroutine_id: 0,
            context: EclContext::default(),
            call_stack: std::array::from_fn(|_| EclContext::default()),
            call_stack_depth: 0,
        }
    }
}

/// One native `EnemyTrailSample` history record (0x1C bytes).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnemyTrailSample {
    pub position: Float3,
    pub velocity: Float3,
    pub angle: f32,
}

/// Runtime fields of one ECL `Enemy` used by operand resolution and
/// interpolation callbacks. Other subsystems will attach to this state as the
/// full `EnemyManager`/`Enemy` runtime is translated.
#[derive(Clone, Debug, PartialEq)]
pub struct EclRuntime {
    pub context: EclContext,
    pub side_index: i32,
    pub call_stack: [EclContext; ECL_MAIN_CALL_STACK_CAPACITY],
    pub active_call_depth: i16,
    pub main_call_depth: i16,
    pub pending_subroutine_id: i16,
    pub difficulty_override: u8,
    pub primary_flags: u32,
    pub subroutine_slots: [i16; 32],
    pub int_variables: [i32; 8],
    pub float_variables: [f32; 8],
    pub position: Float3,
    pub previous_position: Float3,
    pub world_position: Float3,
    pub position_offset: Float3,
    pub velocity: Float3,
    pub alternate_velocity: Float3,
    pub movement_origin: Float3,
    pub movement_delta_floats: [f32; 3],
    pub displacement_floats: [f32; 3],
    pub side_player_position: Float3,
    pub opposing_player_initial_state: [i32; 2],
    pub side_character_id: i32,
    pub shared_ints: [i32; 4],
    pub shared_floats: [f32; 4],
    pub boss_timer: ZunTimer,
    pub life: i32,
    pub item_drop_type: i32,
    pub score: i32,
    pub boss_slot: u8,
    pub last_damage: i32,
    pub life_callback_thresholds: [i32; 4],
    pub secondary_flags: u32,
    pub movement_angle: f32,
    pub angular_velocity: f32,
    pub speed: f32,
    pub acceleration: f32,
    pub orbit_radius: f32,
    pub orbit_angle: f32,
    pub orbit_angular_velocity: f32,
    pub radial_velocity: f32,
    pub movement_timer: ZunTimer,
    pub movement_duration: i32,
    pub movement_lower_bounds: Float2,
    pub movement_upper_bounds: Float2,
    pub hitbox_dimensions: Float3,
    pub secondary_hitbox_dimensions: Float2,
    pub minimum_player_distance_squared: f32,
    pub idle_initial_anm: i16,
    pub move_left_anm: i16,
    pub move_right_anm: i16,
    pub idle_from_left_anm: i16,
    pub idle_from_right_anm: i16,
    pub special_anm_script: i16,
    pub anm_direction: i8,
    pub anm_events: Vec<EclAnmEvent>,
    pub bullet_descriptor: BulletSpawnDescriptor,
    pub laser_descriptor: BulletSpawnDescriptor,
    pub laser_slots: [Option<Laser>; LASER_SLOT_CAPACITY],
    pub bullet_events: Vec<EclBulletEvent>,
    pub pending_shot_instruction: [u8; 0x2C],
    pub shoot_interval_frames: i32,
    pub shoot_interval_timer: ZunTimer,
    pub shoot_offset: Float3,
    pub selected_laser_slot: i32,
    pub death_effect_variant0: i8,
    pub death_effect_variant1: u8,
    pub death_effect_variant2: u8,
    pub max_life: i32,
    pub phase_starting_life: i32,
    pub item_drop_count: i32,
    pub item_drop_extra_count: i32,
    pub death_callback_sub_id: i16,
    pub life_callback_sub_ids: [i32; 4],
    pub timer_callback_threshold: i32,
    pub timer_callback_sub_id: i32,
    pub bullet_rank_speed_low: f32,
    pub bullet_rank_speed_high: f32,
    pub bullet_rank_count1_low: i16,
    pub bullet_rank_count1_high: i16,
    pub bullet_rank_count2_low: i16,
    pub bullet_rank_count2_high: i16,
    pub damage_reduction_timer: ZunTimer,
    pub draw_group: u8,
    pub phase_end_seconds: i32,
    pub special_attack_timer: ZunTimer,
    pub trail_flags: u8,
    pub trail_history_length: i16,
    pub trail_collision_length: i16,
    pub trail_sample_stride: i16,
    pub trail_samples: [EnemyTrailSample; 96],
    pub attached_effect_distance: f32,
    pub attached_effect_count: i32,
    pub primary_anm_rotation_z: f32,
    pub child_ecl_blocks: [Option<Box<EclChildBlock>>; 4],
    pub host_events: Vec<EclHostEvent>,
}

impl Default for EclRuntime {
    fn default() -> Self {
        Self {
            context: EclContext::default(),
            side_index: 0,
            call_stack: std::array::from_fn(|_| EclContext::default()),
            active_call_depth: 0,
            main_call_depth: 0,
            pending_subroutine_id: -1,
            difficulty_override: 0,
            primary_flags: 0,
            subroutine_slots: [0; 32],
            int_variables: [0; 8],
            float_variables: [0.0; 8],
            position: Float3::default(),
            previous_position: Float3::default(),
            world_position: Float3::default(),
            position_offset: Float3::default(),
            velocity: Float3::default(),
            alternate_velocity: Float3::default(),
            movement_origin: Float3::default(),
            movement_delta_floats: [0.0; 3],
            displacement_floats: [0.0; 3],
            side_player_position: Float3::default(),
            opposing_player_initial_state: [0; 2],
            side_character_id: 0,
            shared_ints: [0; 4],
            shared_floats: [0.0; 4],
            boss_timer: ZunTimer::default(),
            life: 0,
            item_drop_type: 0,
            score: 0,
            boss_slot: 0,
            last_damage: 0,
            life_callback_thresholds: [0; 4],
            secondary_flags: 0,
            movement_angle: 0.0,
            angular_velocity: 0.0,
            speed: 0.0,
            acceleration: 0.0,
            orbit_radius: 0.0,
            orbit_angle: 0.0,
            orbit_angular_velocity: 0.0,
            radial_velocity: 0.0,
            movement_timer: ZunTimer::default(),
            movement_duration: 0,
            movement_lower_bounds: Float2::default(),
            movement_upper_bounds: Float2::default(),
            hitbox_dimensions: Float3::new(24.0, 24.0, 24.0),
            secondary_hitbox_dimensions: Float2::default(),
            minimum_player_distance_squared: 1024.0,
            idle_initial_anm: 0,
            move_left_anm: 0,
            move_right_anm: 0,
            idle_from_left_anm: 0,
            idle_from_right_anm: 0,
            special_anm_script: 0,
            anm_direction: 0,
            anm_events: Vec::new(),
            bullet_descriptor: BulletSpawnDescriptor::default(),
            laser_descriptor: BulletSpawnDescriptor::default(),
            laser_slots: std::array::from_fn(|_| None),
            bullet_events: Vec::new(),
            pending_shot_instruction: [0; 0x2C],
            shoot_interval_frames: 0,
            shoot_interval_timer: ZunTimer::default(),
            shoot_offset: Float3::default(),
            selected_laser_slot: 0,
            death_effect_variant0: 0,
            death_effect_variant1: 0,
            death_effect_variant2: 0,
            max_life: 0,
            phase_starting_life: 0,
            item_drop_count: 0,
            item_drop_extra_count: 0,
            death_callback_sub_id: 0,
            life_callback_sub_ids: [0; 4],
            timer_callback_threshold: 0,
            timer_callback_sub_id: 0,
            bullet_rank_speed_low: 0.0,
            bullet_rank_speed_high: 0.0,
            bullet_rank_count1_low: 0,
            bullet_rank_count1_high: 0,
            bullet_rank_count2_low: 0,
            bullet_rank_count2_high: 0,
            damage_reduction_timer: ZunTimer::default(),
            draw_group: 0,
            phase_end_seconds: 0,
            special_attack_timer: ZunTimer::default(),
            trail_flags: 0,
            trail_history_length: 0,
            trail_collision_length: 0,
            trail_sample_stride: 0,
            trail_samples: std::array::from_fn(|_| EnemyTrailSample::default()),
            attached_effect_distance: 0.0,
            attached_effect_count: 0,
            primary_anm_rotation_z: 0.0,
            child_ecl_blocks: std::array::from_fn(|_| None),
            host_events: Vec::new(),
        }
    }
}

fn operand_mask_active(parameter_mask: u16, operand_index: i32) -> bool {
    operand_index < 0
        || (operand_index < 16 && (parameter_mask & (1u16 << operand_index)) != 0)
}

/// `PlayerAngleView::AngleToPoint` for the enemy world position.
pub(crate) fn angle_to_player(player_position: Float3, target: Float3) -> f32 {
    let x_delta = player_position.x - target.x;
    let y_delta = player_position.y - target.y;
    if y_delta == 0.0 && x_delta == 0.0 {
        return PI / 2.0;
    }
    atan2_f(y_delta, x_delta)
}

fn distance_to_player(player_position: Float3, target: Float3) -> f32 {
    let delta = player_position - target;
    delta.length()
}

fn side_category(secondary_flags: u32) -> u32 {
    (secondary_flags >> 10) & 3
}

/// Destination of `ResolveIntLValue`; `Literal` writes back into the script
/// operand word itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EclIntLvalue {
    LocalInt(usize),
    EnemyInt(usize),
    CallInt(usize),
    ExtraInt(usize),
    Difficulty,
    RankLevel,
    BossTimer,
    Life,
    ItemDropType,
    Score,
    SharedInt(usize),
    Literal,
}

/// Destination of `ResolveFloatLValue`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EclFloatLvalue {
    LocalFloat(usize),
    EnemyFloat(usize),
    CallFloat(usize),
    EnemyPositionX,
    EnemyPositionY,
    EnemyPositionZ,
    PlayerPositionX,
    PlayerPositionY,
    PlayerPositionZ,
    ExtraFloat(usize),
    SharedFloat(usize),
    MovementOriginX,
    MovementOriginY,
    MovementOriginZ,
    MovementDelta(usize),
    MovementAngle,
    AngularVelocity,
    Speed,
    Acceleration,
    OrbitRadius,
    OrbitAngle,
    OrbitAngularVelocity,
    Literal,
}

/// Initialize a context to a code subroutine (`InitializeSubroutine`).
pub fn initialize_context_subroutine(
    context: &mut EclContext,
    ecl: &EclFile,
    subroutine_id: i16,
) -> bool {
    if subroutine_id < 0 {
        return false;
    }
    let Ok(index) = usize::try_from(subroutine_id) else {
        return false;
    };
    let Some(offset) = ecl.subroutine_offset(index) else {
        return false;
    };
    context.current_instruction = Some(offset);
    context.time.initialize();
    context.secondary_time.initialize();
    context.subroutine_id = subroutine_id;
    true
}

impl EclRuntime {
    /// `EclManager::InitializeSubroutine`: install a code subroutine into the
    /// active context. Negative ids leave the context untouched.
    pub fn initialize_subroutine(&mut self, ecl: &EclFile, subroutine_id: i16) -> bool {
        initialize_context_subroutine(&mut self.context, ecl, subroutine_id)
    }

    /// `Th09EclRunControl::ResolveInt`.
    pub fn resolve_int(
        &self,
        raw_value: i32,
        rng: &mut Rng,
        game_manager: &GameManagerState,
    ) -> i32 {
        match raw_value {
            LOCAL_INT_0..=LOCAL_INT_7 => {
                self.context.int_variables_1c[(raw_value - LOCAL_INT_0) as usize]
            }
            ENEMY_INT_0..=ENEMY_INT_7 => {
                self.int_variables[(raw_value - ENEMY_INT_0) as usize]
            }
            CALL_INT_0..=CALL_INT_3 => {
                self.context.int_variables_74[(raw_value - CALL_INT_0) as usize]
            }
            EXTRA_INT_0..=EXTRA_INT_3 => {
                self.context.int_variables_5c[(raw_value - EXTRA_INT_0) as usize]
            }
            RANDOM_NONNEGATIVE_INT => (rng.next_u32() & 0x7FFF_FFFF).cast_signed(),
            RANDOM_UNIT_FLOAT => rng.next_f32() as i32,
            RANDOM_RAW_INT => rng.next_u32().cast_signed(),
            RANDOM_SIGNED_UNIT_FLOAT => rng.next_f32_signed() as i32,
            DIFFICULTY => game_manager.difficulty,
            GAME_MANAGER_VALUE_B4 => game_manager.rank_level,
            BOSS_TIMER => self.boss_timer.current,
            LIFE => self.life,
            CHARACTER_INDEX => self.side_character_id,
            EXTRA_FLOAT_0..=EXTRA_FLOAT_1 => {
                self.context.float_variables_6c[(raw_value - EXTRA_FLOAT_0) as usize] as i32
            }
            LOCAL_FLOAT_0..=LOCAL_FLOAT_7 => {
                self.context.float_variables_3c[(raw_value - LOCAL_FLOAT_0) as usize] as i32
            }
            ENEMY_FLOAT_0..=ENEMY_FLOAT_7 => {
                self.float_variables[(raw_value - ENEMY_FLOAT_0) as usize] as i32
            }
            CALL_FLOAT_0..=CALL_FLOAT_3 => {
                self.context.float_variables_84[(raw_value - CALL_FLOAT_0) as usize] as i32
            }
            SHARED_INT_0..=SHARED_INT_3 => {
                self.shared_ints[(raw_value - SHARED_INT_0) as usize]
            }
            SHARED_FLOAT_0..=SHARED_FLOAT_3 => {
                self.shared_floats[(raw_value - SHARED_FLOAT_0) as usize] as i32
            }
            ENEMY_POSITION_X => self.world_position.x as i32,
            ENEMY_POSITION_Y => self.world_position.y as i32,
            ENEMY_POSITION_Z => self.world_position.z as i32,
            PLAYER_POSITION_X => self.side_player_position.x as i32,
            PLAYER_POSITION_Y => self.side_player_position.y as i32,
            PLAYER_POSITION_Z => self.side_player_position.z as i32,
            MOVEMENT_ORIGIN_X => self.movement_origin.x as i32,
            MOVEMENT_ORIGIN_Y => self.movement_origin.y as i32,
            MOVEMENT_ORIGIN_Z => self.movement_origin.z as i32,
            ENEMY_FLOAT_2DB0_0..=ENEMY_FLOAT_2DB0_2 => {
                self.displacement_floats[(raw_value - ENEMY_FLOAT_2DB0_0) as usize] as i32
            }
            LIFE_CALLBACK_THRESHOLD_0..=LIFE_CALLBACK_THRESHOLD_3 => {
                self.life_callback_thresholds[(raw_value - LIFE_CALLBACK_THRESHOLD_0) as usize]
            }
            MOVEMENT_ANGLE => self.movement_angle as i32,
            ANGULAR_VELOCITY => self.angular_velocity as i32,
            SPEED => self.speed as i32,
            ACCELERATION => self.acceleration as i32,
            ORBIT_RADIUS => self.orbit_radius as i32,
            ORBIT_ANGLE => self.orbit_angle as i32,
            ORBIT_ANGULAR_VELOCITY => self.orbit_angular_velocity as i32,
            LAST_DAMAGE => self.last_damage,
            BOSS_SLOT => i32::from(self.boss_slot),
            ITEM_DROP_TYPE => self.item_drop_type,
            ENEMY_VALUE_2E54 => self.score,
            OPERAND_OPPOSING_PLAYER_INITIAL_STATE => {
                let index = if side_category(self.secondary_flags) < 3 {
                    0
                } else {
                    1
                };
                self.opposing_player_initial_state[index]
            }
            ANGLE_TO_PLAYER => {
                angle_to_player(self.side_player_position, self.world_position) as i32
            }
            DISTANCE_TO_PLAYER => {
                distance_to_player(self.side_player_position, self.world_position) as i32
            }
            _ => raw_value,
        }
    }

    /// `Enemy::ResolveFloat`.
    pub fn resolve_float(
        &self,
        raw_value: f32,
        rng: &mut Rng,
        game_manager: &GameManagerState,
    ) -> f32 {
        let id = raw_value as i32;
        match id {
            LOCAL_INT_0..=LOCAL_INT_7 => {
                self.context.int_variables_1c[(id - LOCAL_INT_0) as usize] as f32
            }
            ENEMY_INT_0..=ENEMY_INT_7 => self.int_variables[(id - ENEMY_INT_0) as usize] as f32,
            CALL_INT_0..=CALL_INT_3 => {
                self.context.int_variables_74[(id - CALL_INT_0) as usize] as f32
            }
            EXTRA_INT_0..=EXTRA_INT_3 => {
                self.context.int_variables_5c[(id - EXTRA_INT_0) as usize] as f32
            }
            RANDOM_NONNEGATIVE_INT => ((rng.next_u32() & 0x7FFF_FFFF).cast_signed()) as f32,
            RANDOM_UNIT_FLOAT => rng.next_f32(),
            RANDOM_RAW_INT => rng.next_u32().cast_signed() as f32,
            RANDOM_SIGNED_UNIT_FLOAT => rng.next_f32_signed(),
            RANDOM_ANGLE => rng.f32_in_range(TWO_PI) - PI,
            DIFFICULTY => game_manager.difficulty as f32,
            GAME_MANAGER_VALUE_B4 => game_manager.rank_level as f32,
            BOSS_TIMER => self.boss_timer.current as f32,
            LIFE => self.life as f32,
            CHARACTER_INDEX => self.side_character_id as f32,
            ITEM_DROP_TYPE => self.item_drop_type as f32,
            ENEMY_VALUE_2E54 => self.score as f32,
            SHARED_INT_0..=SHARED_INT_3 => {
                self.shared_ints[(id - SHARED_INT_0) as usize] as f32
            }
            SHARED_FLOAT_0..=SHARED_FLOAT_3 => {
                self.shared_floats[(id - SHARED_FLOAT_0) as usize]
            }
            LOCAL_FLOAT_0..=LOCAL_FLOAT_7 => {
                self.context.float_variables_3c[(id - LOCAL_FLOAT_0) as usize]
            }
            ENEMY_FLOAT_0..=ENEMY_FLOAT_7 => self.float_variables[(id - ENEMY_FLOAT_0) as usize],
            CALL_FLOAT_0..=CALL_FLOAT_3 => {
                self.context.float_variables_84[(id - CALL_FLOAT_0) as usize]
            }
            ENEMY_POSITION_X => self.world_position.x,
            ENEMY_POSITION_Y => self.world_position.y,
            ENEMY_POSITION_Z => self.world_position.z,
            PLAYER_POSITION_X => self.side_player_position.x,
            PLAYER_POSITION_Y => self.side_player_position.y,
            PLAYER_POSITION_Z => self.side_player_position.z,
            EXTRA_FLOAT_0..=EXTRA_FLOAT_1 => {
                self.context.float_variables_6c[(id - EXTRA_FLOAT_0) as usize]
            }
            MOVEMENT_ORIGIN_X => self.movement_origin.x,
            MOVEMENT_ORIGIN_Y => self.movement_origin.y,
            MOVEMENT_ORIGIN_Z => self.movement_origin.z,
            ENEMY_FLOAT_2E10_0..=ENEMY_FLOAT_2E10_2 => {
                self.movement_delta_floats[(id - ENEMY_FLOAT_2E10_0) as usize]
            }
            ENEMY_FLOAT_2DB0_0..=ENEMY_FLOAT_2DB0_2 => {
                self.displacement_floats[(id - ENEMY_FLOAT_2DB0_0) as usize]
            }
            LIFE_CALLBACK_THRESHOLD_0..=LIFE_CALLBACK_THRESHOLD_3 => {
                self.life_callback_thresholds[(id - LIFE_CALLBACK_THRESHOLD_0) as usize] as f32
            }
            ANGLE_TO_PLAYER => angle_to_player(self.side_player_position, self.world_position),
            MOVEMENT_ANGLE => self.movement_angle,
            ANGULAR_VELOCITY => self.angular_velocity,
            SPEED => self.speed,
            ACCELERATION => self.acceleration,
            ORBIT_RADIUS => self.orbit_radius,
            ORBIT_ANGLE => self.orbit_angle,
            ORBIT_ANGULAR_VELOCITY => self.orbit_angular_velocity,
            OPERAND_OPPOSING_PLAYER_INITIAL_STATE => {
                let index = if side_category(self.secondary_flags) < 3 {
                    0
                } else {
                    1
                };
                self.opposing_player_initial_state[index] as f32
            }
            BOSS_SLOT => f32::from(self.boss_slot),
            LAST_DAMAGE => self.last_damage as f32,
            DISTANCE_TO_PLAYER => distance_to_player(
                self.side_player_position,
                self.world_position,
            ),
            _ => raw_value,
        }
    }

    /// `Th09EclRunControl::ResolveIntLValue`.
    pub fn resolve_int_lvalue<'a>(
        &'a mut self,
        game_manager: &'a mut GameManagerState,
        raw_value: &'a mut i32,
        parameter_mask: u16,
        operand_index: i32,
    ) -> &'a mut i32 {
        match Self::int_lvalue_target(*raw_value, parameter_mask, operand_index) {
            EclIntLvalue::LocalInt(i) => &mut self.context.int_variables_1c[i],
            EclIntLvalue::EnemyInt(i) => &mut self.int_variables[i],
            EclIntLvalue::CallInt(i) => &mut self.context.int_variables_74[i],
            EclIntLvalue::ExtraInt(i) => &mut self.context.int_variables_5c[i],
            EclIntLvalue::Difficulty => &mut game_manager.difficulty,
            EclIntLvalue::RankLevel => &mut game_manager.rank_level,
            EclIntLvalue::BossTimer => &mut self.boss_timer.current,
            EclIntLvalue::Life => &mut self.life,
            EclIntLvalue::ItemDropType => &mut self.item_drop_type,
            EclIntLvalue::Score => &mut self.score,
            EclIntLvalue::SharedInt(i) => &mut self.shared_ints[i],
            EclIntLvalue::Literal => raw_value,
        }
    }

    /// `Th09EclRunControl::ResolveFloatLValue`. Float selectors travel as
    /// float values equal to the operand id (for example `10016.0f`).
    pub fn resolve_float_lvalue<'a>(
        &'a mut self,
        raw_value: &'a mut f32,
        parameter_mask: u16,
        operand_index: i32,
    ) -> &'a mut f32 {
        match Self::float_lvalue_target(*raw_value, parameter_mask, operand_index) {
            EclFloatLvalue::LocalFloat(i) => &mut self.context.float_variables_3c[i],
            EclFloatLvalue::EnemyFloat(i) => &mut self.float_variables[i],
            EclFloatLvalue::CallFloat(i) => &mut self.context.float_variables_84[i],
            EclFloatLvalue::EnemyPositionX => &mut self.position.x,
            EclFloatLvalue::EnemyPositionY => &mut self.position.y,
            EclFloatLvalue::EnemyPositionZ => &mut self.position.z,
            EclFloatLvalue::PlayerPositionX => &mut self.side_player_position.x,
            EclFloatLvalue::PlayerPositionY => &mut self.side_player_position.y,
            EclFloatLvalue::PlayerPositionZ => &mut self.side_player_position.z,
            EclFloatLvalue::ExtraFloat(i) => &mut self.context.float_variables_6c[i],
            EclFloatLvalue::SharedFloat(i) => &mut self.shared_floats[i],
            EclFloatLvalue::MovementOriginX => &mut self.movement_origin.x,
            EclFloatLvalue::MovementOriginY => &mut self.movement_origin.y,
            EclFloatLvalue::MovementOriginZ => &mut self.movement_origin.z,
            EclFloatLvalue::MovementDelta(i) => &mut self.movement_delta_floats[i],
            EclFloatLvalue::MovementAngle => &mut self.movement_angle,
            EclFloatLvalue::AngularVelocity => &mut self.angular_velocity,
            EclFloatLvalue::Speed => &mut self.speed,
            EclFloatLvalue::Acceleration => &mut self.acceleration,
            EclFloatLvalue::OrbitRadius => &mut self.orbit_radius,
            EclFloatLvalue::OrbitAngle => &mut self.orbit_angle,
            EclFloatLvalue::OrbitAngularVelocity => &mut self.orbit_angular_velocity,
            EclFloatLvalue::Literal => raw_value,
        }
    }

    /// Classify an integer destination operand.
    pub fn int_lvalue_target(
        raw_value: i32,
        parameter_mask: u16,
        operand_index: i32,
    ) -> EclIntLvalue {
        if !operand_mask_active(parameter_mask, operand_index) {
            return EclIntLvalue::Literal;
        }
        match raw_value {
            LOCAL_INT_0..=LOCAL_INT_7 => {
                EclIntLvalue::LocalInt((raw_value - LOCAL_INT_0) as usize)
            }
            ENEMY_INT_0..=ENEMY_INT_7 => {
                EclIntLvalue::EnemyInt((raw_value - ENEMY_INT_0) as usize)
            }
            CALL_INT_0..=CALL_INT_3 => {
                EclIntLvalue::CallInt((raw_value - CALL_INT_0) as usize)
            }
            EXTRA_INT_0..=EXTRA_INT_3 => {
                EclIntLvalue::ExtraInt((raw_value - EXTRA_INT_0) as usize)
            }
            DIFFICULTY => EclIntLvalue::Difficulty,
            GAME_MANAGER_VALUE_B4 => EclIntLvalue::RankLevel,
            BOSS_TIMER => EclIntLvalue::BossTimer,
            LIFE => EclIntLvalue::Life,
            ITEM_DROP_TYPE => EclIntLvalue::ItemDropType,
            ENEMY_VALUE_2E54 => EclIntLvalue::Score,
            SHARED_INT_0..=SHARED_INT_3 => {
                EclIntLvalue::SharedInt((raw_value - SHARED_INT_0) as usize)
            }
            _ => EclIntLvalue::Literal,
        }
    }

    pub fn read_int_target(&self, game_manager: &GameManagerState, target: EclIntLvalue) -> i32 {
        match target {
            EclIntLvalue::LocalInt(i) => self.context.int_variables_1c[i],
            EclIntLvalue::EnemyInt(i) => self.int_variables[i],
            EclIntLvalue::CallInt(i) => self.context.int_variables_74[i],
            EclIntLvalue::ExtraInt(i) => self.context.int_variables_5c[i],
            EclIntLvalue::Difficulty => game_manager.difficulty,
            EclIntLvalue::RankLevel => game_manager.rank_level,
            EclIntLvalue::BossTimer => self.boss_timer.current,
            EclIntLvalue::Life => self.life,
            EclIntLvalue::ItemDropType => self.item_drop_type,
            EclIntLvalue::Score => self.score,
            EclIntLvalue::SharedInt(i) => self.shared_ints[i],
            EclIntLvalue::Literal => 0,
        }
    }

    pub fn write_int_target(
        &mut self,
        game_manager: &mut GameManagerState,
        target: EclIntLvalue,
        value: i32,
    ) {
        match target {
            EclIntLvalue::LocalInt(i) => self.context.int_variables_1c[i] = value,
            EclIntLvalue::EnemyInt(i) => self.int_variables[i] = value,
            EclIntLvalue::CallInt(i) => self.context.int_variables_74[i] = value,
            EclIntLvalue::ExtraInt(i) => self.context.int_variables_5c[i] = value,
            EclIntLvalue::Difficulty => game_manager.difficulty = value,
            EclIntLvalue::RankLevel => game_manager.rank_level = value,
            EclIntLvalue::BossTimer => self.boss_timer.current = value,
            EclIntLvalue::Life => self.life = value,
            EclIntLvalue::ItemDropType => self.item_drop_type = value,
            EclIntLvalue::Score => self.score = value,
            EclIntLvalue::SharedInt(i) => self.shared_ints[i] = value,
            EclIntLvalue::Literal => {}
        }
    }

    /// Classify a float destination operand (float selectors are float values).
    pub fn float_lvalue_target(
        raw_value: f32,
        parameter_mask: u16,
        operand_index: i32,
    ) -> EclFloatLvalue {
        if !operand_mask_active(parameter_mask, operand_index) {
            return EclFloatLvalue::Literal;
        }
        let id = raw_value as i32;
        match id {
            LOCAL_FLOAT_0..=LOCAL_FLOAT_7 => {
                EclFloatLvalue::LocalFloat((id - LOCAL_FLOAT_0) as usize)
            }
            ENEMY_FLOAT_0..=ENEMY_FLOAT_7 => {
                EclFloatLvalue::EnemyFloat((id - ENEMY_FLOAT_0) as usize)
            }
            CALL_FLOAT_0..=CALL_FLOAT_3 => {
                EclFloatLvalue::CallFloat((id - CALL_FLOAT_0) as usize)
            }
            ENEMY_POSITION_X => EclFloatLvalue::EnemyPositionX,
            ENEMY_POSITION_Y => EclFloatLvalue::EnemyPositionY,
            ENEMY_POSITION_Z => EclFloatLvalue::EnemyPositionZ,
            PLAYER_POSITION_X => EclFloatLvalue::PlayerPositionX,
            PLAYER_POSITION_Y => EclFloatLvalue::PlayerPositionY,
            PLAYER_POSITION_Z => EclFloatLvalue::PlayerPositionZ,
            EXTRA_FLOAT_0..=EXTRA_FLOAT_1 => {
                EclFloatLvalue::ExtraFloat((id - EXTRA_FLOAT_0) as usize)
            }
            SHARED_FLOAT_0..=SHARED_FLOAT_3 => {
                EclFloatLvalue::SharedFloat((id - SHARED_FLOAT_0) as usize)
            }
            MOVEMENT_ORIGIN_X => EclFloatLvalue::MovementOriginX,
            MOVEMENT_ORIGIN_Y => EclFloatLvalue::MovementOriginY,
            MOVEMENT_ORIGIN_Z => EclFloatLvalue::MovementOriginZ,
            ENEMY_FLOAT_2E10_0..=ENEMY_FLOAT_2E10_2 => {
                EclFloatLvalue::MovementDelta((id - ENEMY_FLOAT_2E10_0) as usize)
            }
            MOVEMENT_ANGLE => EclFloatLvalue::MovementAngle,
            ANGULAR_VELOCITY => EclFloatLvalue::AngularVelocity,
            SPEED => EclFloatLvalue::Speed,
            ACCELERATION => EclFloatLvalue::Acceleration,
            ORBIT_RADIUS => EclFloatLvalue::OrbitRadius,
            ORBIT_ANGLE => EclFloatLvalue::OrbitAngle,
            ORBIT_ANGULAR_VELOCITY => EclFloatLvalue::OrbitAngularVelocity,
            _ => EclFloatLvalue::Literal,
        }
    }

    pub fn read_float_target(&self, target: EclFloatLvalue) -> f32 {
        match target {
            EclFloatLvalue::LocalFloat(i) => self.context.float_variables_3c[i],
            EclFloatLvalue::EnemyFloat(i) => self.float_variables[i],
            EclFloatLvalue::CallFloat(i) => self.context.float_variables_84[i],
            EclFloatLvalue::EnemyPositionX => self.position.x,
            EclFloatLvalue::EnemyPositionY => self.position.y,
            EclFloatLvalue::EnemyPositionZ => self.position.z,
            EclFloatLvalue::PlayerPositionX => self.side_player_position.x,
            EclFloatLvalue::PlayerPositionY => self.side_player_position.y,
            EclFloatLvalue::PlayerPositionZ => self.side_player_position.z,
            EclFloatLvalue::ExtraFloat(i) => self.context.float_variables_6c[i],
            EclFloatLvalue::SharedFloat(i) => self.shared_floats[i],
            EclFloatLvalue::MovementOriginX => self.movement_origin.x,
            EclFloatLvalue::MovementOriginY => self.movement_origin.y,
            EclFloatLvalue::MovementOriginZ => self.movement_origin.z,
            EclFloatLvalue::MovementDelta(i) => self.movement_delta_floats[i],
            EclFloatLvalue::MovementAngle => self.movement_angle,
            EclFloatLvalue::AngularVelocity => self.angular_velocity,
            EclFloatLvalue::Speed => self.speed,
            EclFloatLvalue::Acceleration => self.acceleration,
            EclFloatLvalue::OrbitRadius => self.orbit_radius,
            EclFloatLvalue::OrbitAngle => self.orbit_angle,
            EclFloatLvalue::OrbitAngularVelocity => self.orbit_angular_velocity,
            EclFloatLvalue::Literal => 0.0,
        }
    }

    pub fn write_float_target(&mut self, target: EclFloatLvalue, value: f32) {
        match target {
            EclFloatLvalue::LocalFloat(i) => self.context.float_variables_3c[i] = value,
            EclFloatLvalue::EnemyFloat(i) => self.float_variables[i] = value,
            EclFloatLvalue::CallFloat(i) => self.context.float_variables_84[i] = value,
            EclFloatLvalue::EnemyPositionX => self.position.x = value,
            EclFloatLvalue::EnemyPositionY => self.position.y = value,
            EclFloatLvalue::EnemyPositionZ => self.position.z = value,
            EclFloatLvalue::PlayerPositionX => self.side_player_position.x = value,
            EclFloatLvalue::PlayerPositionY => self.side_player_position.y = value,
            EclFloatLvalue::PlayerPositionZ => self.side_player_position.z = value,
            EclFloatLvalue::ExtraFloat(i) => self.context.float_variables_6c[i] = value,
            EclFloatLvalue::SharedFloat(i) => self.shared_floats[i] = value,
            EclFloatLvalue::MovementOriginX => self.movement_origin.x = value,
            EclFloatLvalue::MovementOriginY => self.movement_origin.y = value,
            EclFloatLvalue::MovementOriginZ => self.movement_origin.z = value,
            EclFloatLvalue::MovementDelta(i) => self.movement_delta_floats[i] = value,
            EclFloatLvalue::MovementAngle => self.movement_angle = value,
            EclFloatLvalue::AngularVelocity => self.angular_velocity = value,
            EclFloatLvalue::Speed => self.speed = value,
            EclFloatLvalue::Acceleration => self.acceleration = value,
            EclFloatLvalue::OrbitRadius => self.orbit_radius = value,
            EclFloatLvalue::OrbitAngle => self.orbit_angle = value,
            EclFloatLvalue::OrbitAngularVelocity => self.orbit_angular_velocity = value,
            EclFloatLvalue::Literal => {}
        }
    }

    /// `InterpolateLinear`.
    pub fn interpolate_linear(
        &mut self,
        slot_index: usize,
        progress: f32,
        rng: &mut Rng,
        game_manager: &GameManagerState,
    ) {
        let Some(slot) = self.context.interpolation_slots.get(slot_index).copied() else {
            return;
        };
        let start = self.resolve_float(slot.parameters[0], rng, game_manager);
        let end = self.resolve_float(slot.parameters[1], rng, game_manager);
        let mut affected = slot.affected_variable;
        let target = self.resolve_float_lvalue(&mut affected, 0, -1);
        *target = (end - start) * progress + start;
    }

    /// `InterpolateHermite`.
    pub fn interpolate_hermite(
        &mut self,
        slot_index: usize,
        progress: f32,
        rng: &mut Rng,
        game_manager: &GameManagerState,
    ) {
        let Some(slot) = self.context.interpolation_slots.get(slot_index).copied() else {
            return;
        };
        let parameter0 = self.resolve_float(slot.parameters[0], rng, game_manager);
        let parameter1 = self.resolve_float(slot.parameters[1], rng, game_manager);
        let parameter2 = self.resolve_float(slot.parameters[2], rng, game_manager);
        let parameter3 = self.resolve_float(slot.parameters[3], rng, game_manager);
        let twice = progress + progress;
        let minus_one = progress - 1.0;
        let inverse = 1.0 - progress;
        let value = ((((twice + 1.0) * minus_one * minus_one) * parameter0
            + ((3.0 - twice) * progress * progress) * parameter1)
            + ((inverse * inverse) * progress) * parameter2)
            + ((minus_one * progress) * progress) * parameter3;
        let mut affected = slot.affected_variable;
        let target = self.resolve_float_lvalue(&mut affected, 0, -1);
        *target = value;
    }

    /// Invoke the interpolation callback table entry: indices 0..=6 are
    /// Linear and index 7 is Hermite.
    pub fn apply_interpolation_callback(
        &mut self,
        slot_index: usize,
        progress: f32,
        rng: &mut Rng,
        game_manager: &GameManagerState,
    ) {
        let Some(callback) = self
            .context
            .interpolation_slots
            .get(slot_index)
            .and_then(|slot| slot.callback)
        else {
            return;
        };
        match callback {
            0..=6 => self.interpolate_linear(slot_index, progress, rng, game_manager),
            7 => self.interpolate_hermite(slot_index, progress, rng, game_manager),
            _ => {}
        }
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::core::gamemanager::GameManagerState;

    #[test]
    fn int_and_float_operands_read_runtime_banks() {
        let mut rt = EclRuntime::default();
        let mut gm = GameManagerState::default();
        gm.difficulty = 3;
        gm.rank_level = 7;
        rt.context.int_variables_1c[0] = 11;
        rt.context.int_variables_5c[2] = 22;
        rt.context.int_variables_74[1] = 33;
        rt.int_variables[4] = 44;
        rt.context.float_variables_3c[2] = 2.5;
        rt.context.float_variables_6c[1] = 6.25;
        rt.context.float_variables_84[3] = 8.75;
        rt.float_variables[5] = -3.5;
        rt.shared_ints[2] = 77;
        rt.shared_floats[1] = 1.5;
        rt.world_position = Float3::new(10.0, 20.0, 30.0);
        rt.position = Float3::new(1.0, 2.0, 3.0);
        rt.side_player_position = Float3::new(0.0, 20.0, 0.0);
        rt.movement_origin = Float3::new(4.0, 5.0, 6.0);
        rt.movement_delta_floats = [0.5, 1.5, 2.5];
        rt.displacement_floats = [-1.0, -2.0, -3.0];
        rt.life_callback_thresholds = [10, 20, 30, 40];
        rt.life = 123;
        rt.item_drop_type = 2;
        rt.score = 900;
        rt.boss_slot = 5;
        rt.last_damage = 42;
        rt.side_character_id = 6;
        rt.movement_angle = 0.25;
        rt.angular_velocity = 0.5;
        rt.speed = 1.5;
        rt.acceleration = 2.5;
        rt.orbit_radius = 3.5;
        rt.orbit_angle = 4.5;
        rt.orbit_angular_velocity = 5.5;
        rt.boss_timer.current = 77;
        rt.opposing_player_initial_state = [101, 202];
        rt.secondary_flags = 2 << 10;
        let mut rng = Rng::new(1);

        assert_eq!(rt.resolve_int(LOCAL_INT_0, &mut rng, &gm), 11);
        assert_eq!(rt.resolve_int(EXTRA_INT_0 + 2, &mut rng, &gm), 22);
        assert_eq!(rt.resolve_int(CALL_INT_0 + 1, &mut rng, &gm), 33);
        assert_eq!(rt.resolve_int(ENEMY_INT_0 + 4, &mut rng, &gm), 44);
        assert_eq!(rt.resolve_int(DIFFICULTY, &mut rng, &gm), 3);
        assert_eq!(rt.resolve_int(GAME_MANAGER_VALUE_B4, &mut rng, &gm), 7);
        assert_eq!(rt.resolve_int(LIFE, &mut rng, &gm), 123);
        assert_eq!(rt.resolve_int(CHARACTER_INDEX, &mut rng, &gm), 6);
        assert_eq!(rt.resolve_int(SHARED_INT_0 + 2, &mut rng, &gm), 77);
        assert_eq!(rt.resolve_int(ENEMY_POSITION_X, &mut rng, &gm), 10);
        assert_eq!(rt.resolve_int(PLAYER_POSITION_Y, &mut rng, &gm), 20);
        assert_eq!(rt.resolve_int(MOVEMENT_ORIGIN_Z, &mut rng, &gm), 6);
        assert_eq!(rt.resolve_int(LIFE_CALLBACK_THRESHOLD_0 + 3, &mut rng, &gm), 40);
        assert_eq!(rt.resolve_int(ENEMY_FLOAT_2DB0_1, &mut rng, &gm), -2);
        assert_eq!(rt.resolve_int(ENEMY_VALUE_2E54, &mut rng, &gm), 900);
        assert_eq!(rt.resolve_int(ITEM_DROP_TYPE, &mut rng, &gm), 2);
        assert_eq!(rt.resolve_int(OPERAND_OPPOSING_PLAYER_INITIAL_STATE, &mut rng, &gm), 101);
        assert_eq!(rt.resolve_int(999, &mut rng, &gm), 999);
        assert_eq!(rt.resolve_int(LOCAL_FLOAT_0 + 2, &mut rng, &gm), 2);
        assert_eq!(rt.resolve_int(ENEMY_FLOAT_0 + 5, &mut rng, &gm), -3);
        assert_eq!(rt.resolve_int(CALL_FLOAT_0 + 3, &mut rng, &gm), 8);
        assert_eq!(rt.resolve_int(EXTRA_FLOAT_0 + 1, &mut rng, &gm), 6);

        assert_eq!(rt.resolve_float(LOCAL_INT_0 as f32, &mut rng, &gm), 11.0);
        assert_eq!(rt.resolve_float(ENEMY_FLOAT_0 as f32 + 5.0, &mut rng, &gm), -3.5);
        assert_eq!(rt.resolve_float(LOCAL_FLOAT_0 as f32 + 2.0, &mut rng, &gm), 2.5);
        assert_eq!(rt.resolve_float(ENEMY_FLOAT_0 as f32, &mut rng, &gm), 0.0);
        assert_eq!(rt.resolve_float(SHARED_FLOAT_0 as f32 + 1.0, &mut rng, &gm), 1.5);
        assert_eq!(rt.resolve_float(ENEMY_POSITION_X as f32, &mut rng, &gm), 10.0);
        assert_eq!(rt.resolve_float(PLAYER_POSITION_Y as f32, &mut rng, &gm), 20.0);
        assert_eq!(rt.resolve_float(EXTRA_FLOAT_0 as f32 + 1.0, &mut rng, &gm), 6.25);
        assert_eq!(rt.resolve_float(MOVEMENT_ORIGIN_X as f32, &mut rng, &gm), 4.0);
        assert_eq!(rt.resolve_float(ENEMY_FLOAT_2E10_0 as f32 + 1.0, &mut rng, &gm), 1.5);
        assert_eq!(rt.resolve_float(ENEMY_FLOAT_2DB0_0 as f32 + 2.0, &mut rng, &gm), -3.0);
        assert_eq!(rt.resolve_float(MOVEMENT_ANGLE as f32, &mut rng, &gm), 0.25);
        assert_eq!(rt.resolve_float(SPEED as f32, &mut rng, &gm), 1.5);
        assert_eq!(rt.resolve_float(BOSS_SLOT as f32, &mut rng, &gm), 5.0);
        assert_eq!(rt.resolve_float(LAST_DAMAGE as f32, &mut rng, &gm), 42.0);
        assert_eq!(rt.resolve_float(1.25, &mut rng, &gm), 1.25);

        // Angle and distance to the side player from world position.
        assert_eq!(rt.resolve_float(ANGLE_TO_PLAYER as f32, &mut rng, &gm), atan2_f(0.0, -10.0));
        assert_eq!(
            rt.resolve_float(DISTANCE_TO_PLAYER as f32, &mut rng, &gm),
            (10.0f32 * 10.0 + 30.0 * 30.0).sqrt()
        );
        rt.world_position = rt.side_player_position;
        assert_eq!(rt.resolve_int(ANGLE_TO_PLAYER, &mut rng, &gm), 1);
        assert_eq!(rt.resolve_float(ANGLE_TO_PLAYER as f32, &mut rng, &gm), PI / 2.0);

        rt.secondary_flags = 3 << 10;
        assert_eq!(rt.resolve_int(OPERAND_OPPOSING_PLAYER_INITIAL_STATE, &mut rng, &gm), 202);
        assert_eq!(rt.resolve_float(OPERAND_OPPOSING_PLAYER_INITIAL_STATE as f32, &mut rng, &gm), 202.0);
    }

    #[test]
    fn random_operands_match_rng_calls() {
        let rt = EclRuntime::default();
        let gm = GameManagerState::default();
        let mut rng_a = Rng::new(123);
        let mut rng_b = Rng::new(123);
        let raw = rng_b.next_u32();
        assert_eq!(
            rt.resolve_int(RANDOM_NONNEGATIVE_INT, &mut rng_a, &gm),
            (raw & 0x7FFF_FFFF).cast_signed()
        );
        let mut rng_a = Rng::new(5);
        let mut rng_b = Rng::new(5);
        assert_eq!(
            rt.resolve_int(RANDOM_UNIT_FLOAT, &mut rng_a, &gm),
            rng_b.next_f32() as i32
        );
        let mut rng_a = Rng::new(7);
        let mut rng_b = Rng::new(7);
        assert_eq!(
            rt.resolve_float(RANDOM_ANGLE as f32, &mut rng_a, &gm),
            rng_b.f32_in_range(TWO_PI) - PI
        );
    }

    #[test]
    fn lvalue_resolvers_guard_masks_and_write_all_banks() {
        let mut rt = EclRuntime::default();
        let mut gm = GameManagerState::default();
        let mut raw = 123;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 0, 0) = 456;
        assert_eq!(raw, 456);
        let mut raw = LOCAL_INT_0;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 9;
        assert_eq!(rt.context.int_variables_1c[0], 9);
        let mut raw = ENEMY_INT_0 + 3;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 10;
        assert_eq!(rt.int_variables[3], 10);
        let mut raw = DIFFICULTY;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 4;
        assert_eq!(gm.difficulty, 4);
        let mut raw = GAME_MANAGER_VALUE_B4;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 12;
        assert_eq!(gm.rank_level, 12);
        let mut raw = BOSS_TIMER;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 33;
        assert_eq!(rt.boss_timer.current, 33);
        let mut raw = LIFE;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 77;
        assert_eq!(rt.life, 77);
        let mut raw = ITEM_DROP_TYPE;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 2;
        assert_eq!(rt.item_drop_type, 2);
        let mut raw = ENEMY_VALUE_2E54;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 500;
        assert_eq!(rt.score, 500);
        let mut raw = SHARED_INT_0 + 1;
        *rt.resolve_int_lvalue(&mut gm, &mut raw, 1, 0) = 88;
        assert_eq!(rt.shared_ints[1], 88);

        let mut raw_f = LOCAL_FLOAT_0 as f32 + 2.0;
        *rt.resolve_float_lvalue(&mut raw_f, 1, 0) = 1.25;
        assert_eq!(rt.context.float_variables_3c[2], 1.25);
        let mut raw_f = ENEMY_FLOAT_0 as f32 + 4.0;
        *rt.resolve_float_lvalue(&mut raw_f, 1, 0) = -2.5;
        assert_eq!(rt.float_variables[4], -2.5);
        let mut raw_f = ENEMY_POSITION_X as f32 + 1.0;
        *rt.resolve_float_lvalue(&mut raw_f, 1, 0) = 12.0;
        assert_eq!(rt.position.y, 12.0);
        assert_eq!(rt.world_position.y, 0.0);
        let mut raw_f = PLAYER_POSITION_Z as f32;
        *rt.resolve_float_lvalue(&mut raw_f, 1, 0) = 7.0;
        assert_eq!(rt.side_player_position.z, 7.0);
        let mut raw_f = SHARED_FLOAT_0 as f32 + 3.0;
        *rt.resolve_float_lvalue(&mut raw_f, 1, 0) = 3.5;
        assert_eq!(rt.shared_floats[3], 3.5);
        let mut raw_f = MOVEMENT_ORIGIN_X as f32;
        *rt.resolve_float_lvalue(&mut raw_f, 1, 0) = 4.0;
        assert_eq!(rt.movement_origin.x, 4.0);
        let mut raw_f = ENEMY_FLOAT_2E10_0 as f32 + 2.0;
        *rt.resolve_float_lvalue(&mut raw_f, 1, 0) = 5.0;
        assert_eq!(rt.movement_delta_floats[2], 5.0);
        let mut raw_f = SPEED as f32;
        *rt.resolve_float_lvalue(&mut raw_f, 1, 0) = 6.0;
        assert_eq!(rt.speed, 6.0);
        let mut raw_f = 1.5;
        *rt.resolve_float_lvalue(&mut raw_f, 0, 0) = 2.5;
        assert_eq!(raw_f, 2.5);
    }

    #[test]
    fn interpolation_callbacks_update_destination_variable() {
        let mut rt = EclRuntime::default();
        let gm = GameManagerState::default();
        let mut rng = Rng::new(1);
        rt.context.float_variables_3c[0] = 2.0;
        rt.context.float_variables_3c[1] = 10.0;
        rt.context.float_variables_3c[2] = 0.0;
        let affected = LOCAL_FLOAT_0 as f32 + 2.0;
        rt.context.interpolation_slots[0] = EclInterpolationSlot {
            callback: Some(0),
            affected_variable: affected,
            parameters: [2.0, 10.0, 0.0, 0.0],
            ..Default::default()
        };
        rt.apply_interpolation_callback(0, 0.5, &mut rng, &gm);
        assert_eq!(rt.context.float_variables_3c[2], 6.0);

        rt.context.interpolation_slots[1] = EclInterpolationSlot {
            callback: Some(7),
            affected_variable: affected,
            parameters: [1.0, 2.0, 3.0, 4.0],
            ..Default::default()
        };
        rt.apply_interpolation_callback(1, 0.5, &mut rng, &gm);
        assert_eq!(rt.context.float_variables_3c[2], 1.375);

        // Easing index 3 also maps to the Linear callback in the table.
        rt.context.interpolation_slots[2] = EclInterpolationSlot {
            callback: Some(3),
            affected_variable: affected,
            parameters: [4.0, 8.0, 0.0, 0.0],
            ..Default::default()
        };
        rt.apply_interpolation_callback(2, 0.25, &mut rng, &gm);
        assert_eq!(rt.context.float_variables_3c[2], 5.0);
    }

    #[test]
    fn initialize_subroutine_sets_context_instruction_and_clocks() {
        let mut data = Vec::new();
        data.extend_from_slice(&crate::formats::ecl::VERSION.to_le_bytes());
        data.extend_from_slice(&1i16.to_le_bytes()); // subroutine count
        data.extend_from_slice(&0i16.to_le_bytes()); // timeline count
        let sub_off = 12usize;
        data.extend_from_slice(&(sub_off as u32).to_le_bytes());
        data.extend_from_slice(&0i32.to_le_bytes());
        data.extend_from_slice(&1i16.to_le_bytes());
        data.extend_from_slice(&0x0Cu16.to_le_bytes());
        data.extend_from_slice(&[0, 0xff, 0, 0]);
        let ecl = EclFile::parse(data).expect("ecl");
        let mut rt = EclRuntime::default();
        rt.context.time.current = 99;
        assert!(rt.initialize_subroutine(&ecl, 0));
        assert_eq!(rt.context.current_instruction, Some(sub_off));
        assert_eq!(rt.context.time.current, 0);
        assert_eq!(rt.context.subroutine_id, 0);
        assert!(!rt.initialize_subroutine(&ecl, -1));
    }
}

pub mod vm;
