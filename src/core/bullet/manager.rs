//! `EtamaController` runtime: dual-side bullet/laser pools, sprite templates,
//! spawn/aim modes, transform-program interpreter, per-frame update,
//! collision-query integration and draw preparation.
//!
//! Platform-free: ANM scripts run through [`AnmManager`], player collision
//! queries and game-manager state are updated directly, and sound requests are
//! emitted as [`EtamaEvent`] values.

use std::f32::consts::FRAC_PI_2;

use crate::core::spriteengine::AnmManager;
use crate::core::sprite::{AnmVm, F_DISABLE_ZWRITE};
use crate::core::bullet::{
    ADVANCE_TRANSFORM_ACCELERATE_POLAR, ADVANCE_TRANSFORM_ACCELERATE_VECTOR,
    ADVANCE_TRANSFORM_BOUNCE_ALL_EDGES, ADVANCE_TRANSFORM_BOUNCE_EXCEPT_BOTTOM,
    ADVANCE_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE, ADVANCE_TRANSFORM_CHANGE_DIRECTION_AIMED,
    ADVANCE_TRANSFORM_CHANGE_DIRECTION_RELATIVE, ADVANCE_TRANSFORM_DECELERATE,
    ADVANCE_TRANSFORM_DESPAWN, ADVANCE_TRANSFORM_NONE, ADVANCE_TRANSFORM_PLAY_SOUND,
    ADVANCE_TRANSFORM_SET_CULL_DELAY, ADVANCE_TRANSFORM_SET_SPRITE,
    ADVANCE_TRANSFORM_SPAWN_CHILD_PATTERN, ADVANCE_TRANSFORM_WAIT, ADVANCE_TRANSFORM_WRAP_X,
    ADVANCE_TRANSFORM_WRAP_Y, BULLET_TRANSFORM_ACCELERATE_POLAR,
    BULLET_TRANSFORM_ACCELERATE_VECTOR, BULLET_TRANSFORM_BOUNCE_ALL_EDGES,
    BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM, BULLET_TRANSFORM_CANCEL_IMMUNE,
    BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE, BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED,
    BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE, BULLET_TRANSFORM_DECELERATE,
    BULLET_TRANSFORM_PLAY_SPAWN_SOUND, BULLET_TRANSFORM_SPAWN_FAST,
    BULLET_TRANSFORM_SPAWN_NORMAL, BULLET_TRANSFORM_SPAWN_SLOW, BULLET_TRANSFORM_WAIT,
    BULLET_TRANSFORM_WRAP_X, BULLET_TRANSFORM_WRAP_Y, BULLET_TRANSFORM_CAPACITY,
    BulletSpawnDescriptor, BulletTransformRecord, Laser,
};
use crate::core::ecl::angle_to_player;
use crate::core::unsorted::fmath::{atan2_f, polar, sin_cos_f};
use crate::core::gamemanager::GameManagerState;
use crate::core::player::{
    BulletCollisionInfo, PlayerFrameInputs, PlayerRenderOrigin, PlayerState,
};
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float3, PI, TWO_PI, wrap_add};
use crate::out::drawlist::Recorder;

pub const ETAMA_ANM_SLOT: usize = 8;

pub const BULLET_TYPE_SPRITE_COUNT: usize = 32;
pub const BULLET_SPRITE_SCRIPT_ROWS: usize = 23;
pub const PRIMARY_RECORD_COUNT: usize = 176;
pub const SECONDARY_RECORD_COUNT: usize = 361;
pub const PRIMARY_USABLE_COUNT: usize = PRIMARY_RECORD_COUNT - 1;
pub const SECONDARY_USABLE_COUNT: usize = SECONDARY_RECORD_COUNT - 1;
pub const LINEAR_SCAN_COUNT: usize = PRIMARY_RECORD_COUNT + SECONDARY_USABLE_COUNT;
pub const LASER_RECORD_COUNT: usize = 48;
pub const BULLET_RECORD_COUNT: usize = PRIMARY_RECORD_COUNT + SECONDARY_RECORD_COUNT;
pub const PRIMARY_SENTINEL_INDEX: usize = PRIMARY_USABLE_COUNT;
pub const SECONDARY_START_INDEX: usize = PRIMARY_RECORD_COUNT;
pub const SECONDARY_SENTINEL_INDEX: usize = PRIMARY_RECORD_COUNT + SECONDARY_USABLE_COUNT;

pub const BULLET_STATE_UNUSED: u16 = 0;
pub const BULLET_STATE_FIRED: u16 = 1;
pub const BULLET_STATE_SPAWNING_FAST: u16 = 2;
pub const BULLET_STATE_SPAWNING_NORMAL: u16 = 3;
pub const BULLET_STATE_SPAWNING_SLOW: u16 = 4;
pub const BULLET_STATE_DESPAWNING: u16 = 5;
pub const BULLET_STATE_SENTINEL: u16 = 6;

pub const BULLET_AIM_FAN_AIMED: u16 = 0;
pub const BULLET_AIM_FAN: u16 = 1;
pub const BULLET_AIM_CIRCLE_AIMED: u16 = 2;
pub const BULLET_AIM_CIRCLE: u16 = 3;
pub const BULLET_AIM_OFFSET_CIRCLE_AIMED: u16 = 4;
pub const BULLET_AIM_OFFSET_CIRCLE: u16 = 5;
pub const BULLET_AIM_RANDOM_ANGLE: u16 = 6;
pub const BULLET_AIM_RANDOM_SPEED: u16 = 7;
pub const BULLET_AIM_RANDOM: u16 = 8;

pub const BULLET_SPRITE_OFFSET_SMALL: [i32; 16] = [
    0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 4, 4, 4, 0,
];
pub const BULLET_SPRITE_OFFSET_MEDIUM: [i32; 8] = [0, 1, 1, 2, 2, 3, 4, 0];

/// Original 23-row `kBulletSpriteScripts` table: bullet, spawn fast,
/// spawn normal, spawn slow and despawn script ids.
pub const BULLET_SPRITE_SCRIPTS: [[i32; 5]; BULLET_SPRITE_SCRIPT_ROWS] = [
    [0, 18, 19, 20, 15],
    [1, 21, 22, 23, 16],
    [2, 21, 22, 23, 16],
    [3, 21, 22, 23, 16],
    [4, 21, 22, 23, 16],
    [5, 21, 22, 23, 16],
    [6, 21, 22, 23, 16],
    [7, 24, 24, 24, 17],
    [8, 24, 24, 24, 17],
    [9, 24, 24, 24, 17],
    [25, 27, 27, 27, 26],
    [96, 21, 22, 23, 16],
    [97, 21, 22, 23, 16],
    [98, 21, 22, 23, 16],
    [99, 24, 24, 24, 17],
    [100, 24, 24, 24, 17],
    [101, 21, 22, 23, 16],
    [102, 21, 22, 23, 16],
    [103, 24, 24, 24, 17],
    [104, 24, 24, 24, 17],
    [105, 24, 24, 24, 17],
    [106, 21, 22, 23, 16],
    [107, 24, 24, 24, 17],
];

/// Exact offscreen-persist flag mask used by `OnUpdate` (0xDC0).
pub const BULLET_OFFSCREEN_PERSIST_FLAGS: u32 = 0x0DC0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BulletTypeSprites {
    pub bullet_vm: AnmVm,
    pub spawn_fast_vm: AnmVm,
    pub spawn_normal_vm: AnmVm,
    pub spawn_slow_vm: AnmVm,
    pub despawn_vm: AnmVm,
    pub collision_size: Float3,
    pub unknown_d40: u8,
    pub sprite_height_px: u8,
    pub draw_bucket_index: u8,
    pub unknown_d43: u8,
    pub unknown_d44: u32,
}

/// Native 0x2C-byte `BulletExState`; the union fields are kept in their
/// original dword positions (`float0`/`float1`, `int0`/`int1`/`int2`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BulletExState {
    pub timer: ZunTimer,
    pub float0: f32,
    pub float1: f32,
    pub vector: Float3,
    pub int0: i32,
    pub int1: i32,
    pub int2: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bullet {
    pub sprites: BulletTypeSprites,
    pub position: Float3,
    pub velocity: Float3,
    pub speed: f32,
    pub angle: f32,
    pub state_timer: ZunTimer,
    pub active_timer: ZunTimer,
    pub offscreen_cull_delay_frames: i32,
    pub active_transform_flags: u32,
    pub transform_flags: u32,
    pub unknown_dbc: u16,
    pub state: u16,
    pub offscreen_frames: u16,
    pub spawn_marker: u8,
    pub is_grazed: u8,
    pub cancelled_during_spawn: u8,
    pub next_in_draw_bucket: Option<usize>,
    pub zone_transition_cooldown_frames: i32,
    pub transform_sound: i32,
    pub transform_index: i32,
    pub transforms: [BulletTransformRecord; BULLET_TRANSFORM_CAPACITY],
    pub ex_states: [BulletExState; 7],
    pub collision_disabled: i8,
    pub extra_attribute: u8,
    pub unknown_10be: u8,
    pub bullet_type: i16,
    pub color: i16,
}

impl Default for Bullet {
    fn default() -> Self {
        Self {
            sprites: BulletTypeSprites::default(),
            position: Float3::default(),
            velocity: Float3::default(),
            speed: 0.0,
            angle: 0.0,
            state_timer: ZunTimer::default(),
            active_timer: ZunTimer::default(),
            offscreen_cull_delay_frames: 0,
            active_transform_flags: 0,
            transform_flags: 0,
            unknown_dbc: 0,
            state: BULLET_STATE_UNUSED,
            offscreen_frames: 0,
            spawn_marker: 0,
            is_grazed: 0,
            cancelled_during_spawn: 0,
            next_in_draw_bucket: None,
            zone_transition_cooldown_frames: 0,
            transform_sound: 0,
            transform_index: 0,
            transforms: [BulletTransformRecord::default(); BULLET_TRANSFORM_CAPACITY],
            ex_states: [BulletExState::default(); 7],
            collision_disabled: 0,
            extra_attribute: 0,
            unknown_10be: 0,
            bullet_type: 0,
            color: 0,
        }
    }
}

impl Bullet {
    /// `Bullet::Deactivate`.
    pub fn deactivate(&mut self) {
        self.state = BULLET_STATE_UNUSED;
        self.state_timer.set_current(0);
        self.active_timer.set_current(0);
    }

    /// `Bullet::InstallTransformRecord`.
    pub fn install_transform_record(
        &mut self,
        index: i32,
        allow_while_active: i32,
        kind: u32,
    ) -> Option<&mut BulletTransformRecord> {
        let record = usize::try_from(index)
            .ok()
            .and_then(|i| self.transforms.get_mut(i))?;
        record.kind = kind;
        record.allow_while_active = allow_while_active;
        self.transform_flags |= kind;
        self.transform_index = 0;
        Some(record)
    }

    /// `Bullet::InstallVectorAccelerationTransform`.
    pub fn install_vector_acceleration_transform(
        &mut self,
        index: i32,
        allow_while_active: i32,
        duration_frames: i32,
        magnitude: f32,
        angle: f32,
    ) {
        if let Some(record) = self.install_transform_record(
            index,
            allow_while_active,
            ADVANCE_TRANSFORM_ACCELERATE_VECTOR,
        ) {
            record.float0 = magnitude;
            record.float1 = angle;
            record.int0 = duration_frames;
        }
    }

    /// `Bullet::InstallWaitTransform`.
    pub fn install_wait_transform(
        &mut self,
        index: i32,
        allow_while_active: i32,
        duration_frames: i32,
    ) {
        if let Some(record) =
            self.install_transform_record(index, allow_while_active, ADVANCE_TRANSFORM_WAIT)
        {
            record.int0 = duration_frames;
        }
    }

    /// `Bullet::InstallSpriteTransform`.
    pub fn install_sprite_transform(
        &mut self,
        index: i32,
        allow_while_active: i32,
        sprite_index: i32,
        color: i32,
    ) {
        if let Some(record) =
            self.install_transform_record(index, allow_while_active, ADVANCE_TRANSFORM_SET_SPRITE)
        {
            record.int0 = sprite_index;
            record.int1 = color;
        }
    }

    /// `BulletTransformResetView::ResetTransformRuntime`.
    pub fn reset_transform_runtime(&mut self) {
        self.transform_index = 0;
        self.transform_flags = 0;
        self.active_transform_flags = 0;
        for record in &mut self.transforms {
            record.kind = ADVANCE_TRANSFORM_NONE;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum EtamaEvent {
    PlaySound { id: i32, pan: i32 },
    PlayPositionedSound { id: i32, x: f32 },
}

/// External per-frame dependencies for one controller update.
pub struct EtamaContext<'a> {
    pub game_manager: &'a mut GameManagerState,
    pub players: &'a mut [PlayerState; 2],
    pub rng: &'a mut Rng,
    pub frame_inputs: &'a PlayerFrameInputs,
    pub render_origins: [PlayerRenderOrigin; 2],
    pub anm: &'a mut AnmManager,
}

pub struct EtamaController {
    pub bullet_type_sprites: Vec<BulletTypeSprites>,
    pub bullets: Vec<Bullet>,
    pub lasers: Vec<Laser>,
    pub active_primary_count: i32,
    pub active_secondary_count: i32,
    pub active_total_count: i32,
    pub spawn_suppression_frames: i32,
    pub timer: ZunTimer,
    pub frame_counter: i32,
    pub side_index: usize,
    pub opponent_side_index: usize,
    pub draw_buckets: [Option<usize>; 6],
    pub cancel_item_type: i32,
    pub events: Vec<EtamaEvent>,
}

impl EtamaController {
    pub fn new(side_index: usize) -> Self {
        let mut controller = Self {
            bullet_type_sprites: (0..BULLET_TYPE_SPRITE_COUNT)
                .map(|_| BulletTypeSprites::default())
                .collect(),
            bullets: (0..BULLET_RECORD_COUNT).map(|_| Bullet::default()).collect(),
            lasers: (0..LASER_RECORD_COUNT).map(|_| Laser::default()).collect(),
            active_primary_count: 0,
            active_secondary_count: 0,
            active_total_count: 0,
            spawn_suppression_frames: 0,
            timer: ZunTimer {
                previous: 0,
                sub_frame: 0.0,
                current: 0,
            },
            frame_counter: 0,
            side_index: 0,
            opponent_side_index: 0,
            draw_buckets: [None; 6],
            cancel_item_type: 5,
            events: Vec::new(),
        };
        controller.initialize();
        controller.side_index = side_index;
        controller.opponent_side_index = 1usize.wrapping_sub(side_index);
        controller
    }

    pub fn clear_events(&mut self) {
        self.events.clear();
    }

    /// `EtamaController::Initialize`.
    pub fn initialize(&mut self) {
        for sprites in &mut self.bullet_type_sprites {
            *sprites = BulletTypeSprites::default();
        }
        for bullet in &mut self.bullets {
            *bullet = Bullet::default();
        }
        for laser in &mut self.lasers {
            *laser = Laser::default();
        }
        self.bullets[PRIMARY_SENTINEL_INDEX].state = BULLET_STATE_SENTINEL;
        self.bullets[SECONDARY_SENTINEL_INDEX].state = BULLET_STATE_SENTINEL;
        for bullet in self.bullets.iter_mut().take(PRIMARY_USABLE_COUNT) {
            set_bullet_script_indices_minus_one(bullet);
        }
        for bullet in self
            .bullets
            .iter_mut()
            .skip(SECONDARY_START_INDEX)
            .take(SECONDARY_USABLE_COUNT)
        {
            set_bullet_script_indices_minus_one(bullet);
        }
        self.active_primary_count = 0;
        self.active_secondary_count = 0;
        self.active_total_count = 0;
        self.spawn_suppression_frames = 0;
        self.timer = ZunTimer {
            previous: 0,
            sub_frame: 0.0,
            current: 0,
        };
        self.frame_counter = 0;
        self.side_index = 0;
        self.opponent_side_index = 0;
        self.draw_buckets = [None; 6];
        self.cancel_item_type = 5;
        self.events.clear();
    }

    /// `EtamaController::ResetProjectiles`.
    pub fn reset_projectiles(&mut self) {
        for bullet in &mut self.bullets {
            *bullet = Bullet::default();
        }
        for laser in &mut self.lasers {
            *laser = Laser::default();
        }
        self.bullets[PRIMARY_SENTINEL_INDEX].state = BULLET_STATE_SENTINEL;
        self.bullets[SECONDARY_SENTINEL_INDEX].state = BULLET_STATE_SENTINEL;
        self.cancel_item_type = 5;
    }

    /// `EtamaController::ClearDrawBuckets`.
    pub fn clear_draw_buckets(&mut self) -> i32 {
        self.draw_buckets = [None; 6];
        0
    }

    /// `EtamaController::RemoveAllBullets` (native no-op, three-byte `ret 4`).
    pub fn remove_all_bullets(&mut self, _mode: i32) {}

    /// `EtamaController::RemoveBulletsInRadius` (native no-op).
    pub fn remove_bullets_in_radius(&mut self, _position: Float3, _radius: f32) {}

    /// `EtamaController::ClearBulletsForTransition`.
    pub fn clear_bullets_for_transition(&mut self) {
        self.remove_all_bullets(1);
    }

    pub fn bullet(&self, index: usize) -> Option<&Bullet> {
        self.bullets.get(index)
    }

    pub fn bullet_mut(&mut self, index: usize) -> Option<&mut Bullet> {
        self.bullets.get_mut(index)
    }

    /// `EtamaController::AddedCallback`: bind `etama.anm` slot 8 and build the
    /// 23 bullet sprite templates from `kBulletSpriteScripts`.
    pub fn added_callback(&mut self, anm: &mut AnmManager, rng: &mut Rng) -> i32 {
        if !anm.has_anm(ETAMA_ANM_SLOT) {
            return -1;
        }
        for (row_index, row) in BULLET_SPRITE_SCRIPTS.iter().enumerate() {
            let row = *row;
            let Some(sprites) = self.bullet_type_sprites.get_mut(row_index) else {
                continue;
            };
            let bullet_script = usize::try_from(row[0]).unwrap_or(0);
            let spawn_fast_script = usize::try_from(row[1]).unwrap_or(0);
            let spawn_normal_script = usize::try_from(row[2]).unwrap_or(0);
            let spawn_slow_script = usize::try_from(row[3]).unwrap_or(0);
            let despawn_script = usize::try_from(row[4]).unwrap_or(0);
            let _ = anm.set_and_execute_script_idx(
                ETAMA_ANM_SLOT,
                &mut sprites.bullet_vm,
                bullet_script,
                rng,
            );
            let _ = anm.set_and_execute_script_idx(
                ETAMA_ANM_SLOT,
                &mut sprites.spawn_fast_vm,
                spawn_fast_script,
                rng,
            );
            let _ = anm.set_and_execute_script_idx(
                ETAMA_ANM_SLOT,
                &mut sprites.spawn_normal_vm,
                spawn_normal_script,
                rng,
            );
            let _ = anm.set_and_execute_script_idx(
                ETAMA_ANM_SLOT,
                &mut sprites.spawn_slow_vm,
                spawn_slow_script,
                rng,
            );
            let _ = anm.set_and_execute_script_idx(
                ETAMA_ANM_SLOT,
                &mut sprites.despawn_vm,
                despawn_script,
                rng,
            );

            sprites.bullet_vm.flags |= F_DISABLE_ZWRITE;
            sprites.spawn_fast_vm.flags |= F_DISABLE_ZWRITE;
            sprites.spawn_normal_vm.flags |= F_DISABLE_ZWRITE;
            sprites.spawn_slow_vm.flags |= F_DISABLE_ZWRITE;
            sprites.despawn_vm.flags |= F_DISABLE_ZWRITE;

            let active_sprite = sprites.bullet_vm.active_sprite_index;
            sprites.unknown_d44 = i32::from(active_sprite) as u32;
            sprites.bullet_vm.base_sprite_index = active_sprite;
            let height_px = sprites
                .bullet_vm
                .loaded_sprite
                .map_or(0.0, |sprite| sprite.height_px);
            sprites.sprite_height_px = height_px as u8;
            let (collision_x, collision_y, bucket) = bullet_sprite_metadata(row[0], height_px);
            sprites.collision_size.x = collision_x;
            sprites.collision_size.y = collision_y;
            sprites.draw_bucket_index = bucket;
        }
        0
    }

    fn emit_sound(&mut self, id: i32, pan: i32) {
        self.events.push(EtamaEvent::PlaySound { id, pan });
    }

    fn emit_positioned_sound(&mut self, id: i32, x: f32) {
        self.events.push(EtamaEvent::PlayPositionedSound { id, x });
    }

    /// `EtamaController::SelectBulletSprite`.
    fn select_bullet_sprite(
        dst: &mut AnmVm,
        base: &AnmVm,
        size_source: &AnmVm,
        offset: i32,
        anm: &mut AnmManager,
    ) {
        let base_sprite = i32::from(base.active_sprite_index);
        if i32::from(dst.active_sprite_index) != native_sprite_id(base_sprite, offset) {
            let height_px = size_source
                .loaded_sprite
                .map_or(0.0, |sprite| sprite.height_px);
            let sprite_index = if height_px <= 16.0 {
                let delta = table_offset(&BULLET_SPRITE_OFFSET_SMALL, offset);
                native_sprite_id(base_sprite, delta)
            } else if height_px <= 32.0 {
                let delta = table_offset(&BULLET_SPRITE_OFFSET_MEDIUM, offset);
                native_sprite_id(base_sprite, delta)
            } else {
                native_sprite_id(base_sprite, offset)
            };
            let _ = anm.set_sprite(ETAMA_ANM_SLOT, dst, sprite_index);
        }
    }

    /// `EtamaController::SpawnSingleBullet`; returns the global bullet index
    /// (or the wrapped slot index on a full-pool scan, matching the native
    /// pointer return).
    #[allow(clippy::too_many_arguments)]
    fn spawn_single_bullet(
        &mut self,
        descriptor: &BulletSpawnDescriptor,
        index1: i32,
        index2: i32,
        angle_to_player: f32,
        pool_index: i32,
        player_position: Float3,
        framerate_multiplier: f32,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) -> usize {
        let (pool_start, usable_count) = if pool_index == 0 {
            (0usize, PRIMARY_USABLE_COUNT)
        } else {
            (SECONDARY_START_INDEX, SECONDARY_USABLE_COUNT)
        };
        let mut bullet_index = pool_start;
        let mut scan = 0usize;
        while scan < usable_count {
            let state = self
                .bullets
                .get(bullet_index)
                .map_or(BULLET_STATE_UNUSED, |bullet| bullet.state);
            if state == BULLET_STATE_UNUSED {
                break;
            }
            bullet_index = bullet_index.saturating_add(1);
            let next_state = self
                .bullets
                .get(bullet_index)
                .map_or(BULLET_STATE_UNUSED, |bullet| bullet.state);
            if next_state == BULLET_STATE_SENTINEL {
                bullet_index = pool_start;
            }
            scan += 1;
        }
        if scan >= usable_count {
            return bullet_index;
        }

        let mut speed = if descriptor.count2 > 1 {
            descriptor.speed1
                - (descriptor.speed1 - descriptor.speed2) * index2 as f32
                    / f32::from(descriptor.count2)
        } else {
            descriptor.speed1
        };
        let mut angle = 0.0f32;
        match descriptor.aim_mode {
            BULLET_AIM_FAN_AIMED | BULLET_AIM_FAN => {
                if descriptor.count1 & 1 != 0 {
                    let step_index = ((index1 as u32).wrapping_add(1) as i32) / 2;
                    angle += step_index as f32 * descriptor.angle_step;
                } else {
                    angle += (index1 / 2) as f32 * descriptor.angle_step
                        + descriptor.angle_step * 0.5;
                }
                if index1 & 1 != 0 {
                    angle *= -1.0;
                }
                if descriptor.aim_mode == BULLET_AIM_FAN_AIMED {
                    angle += angle_to_player;
                }
                angle += descriptor.angle;
            }
            BULLET_AIM_CIRCLE_AIMED | BULLET_AIM_CIRCLE => {
                if descriptor.aim_mode == BULLET_AIM_CIRCLE_AIMED {
                    angle += angle_to_player;
                }
                angle += index1 as f32 * TWO_PI / f32::from(descriptor.count1);
                angle += index2 as f32 * descriptor.angle_step + descriptor.angle;
            }
            BULLET_AIM_OFFSET_CIRCLE_AIMED | BULLET_AIM_OFFSET_CIRCLE => {
                if descriptor.aim_mode == BULLET_AIM_OFFSET_CIRCLE_AIMED {
                    angle += angle_to_player;
                }
                angle += PI / f32::from(descriptor.count1);
                angle += index1 as f32 * TWO_PI / f32::from(descriptor.count1);
                angle += descriptor.angle;
            }
            BULLET_AIM_RANDOM_ANGLE => {
                angle = rng.f32_in_range(descriptor.angle - descriptor.angle_step)
                    + descriptor.angle_step;
            }
            BULLET_AIM_RANDOM_SPEED => {
                speed = rng.f32_in_range(descriptor.speed1 - descriptor.speed2)
                    + descriptor.speed2;
                angle += index1 as f32 * TWO_PI / f32::from(descriptor.count1);
                angle += index2 as f32 * descriptor.angle_step + descriptor.angle;
            }
            BULLET_AIM_RANDOM => {
                angle = rng.f32_in_range(descriptor.angle - descriptor.angle_step)
                    + descriptor.angle_step;
                speed = rng.f32_in_range(descriptor.speed1 - descriptor.speed2)
                    + descriptor.speed2;
            }
            _ => {}
        }

        let bullet_type_index = usize::try_from(descriptor.bullet_type).unwrap_or(0);
        let template = self
            .bullet_type_sprites
            .get(bullet_type_index)
            .cloned()
            .unwrap_or_default();

        let Some(bullet) = self.bullets.get_mut(bullet_index) else {
            return bullet_index;
        };
        bullet.state = BULLET_STATE_FIRED;
        bullet.spawn_marker = 1;
        bullet.is_grazed = 0;
        bullet.state_timer.set_current(0);
        bullet.collision_disabled = 0;
        bullet.active_timer.set_current(0);
        bullet.unknown_10be = 0;
        bullet.speed = speed;
        bullet.angle = wrap_add(angle, 0.0);
        bullet.extra_attribute = descriptor.extra_attribute;
        bullet.position = descriptor.position;
        bullet.position.z = 0.1;
        let velocity = polar(angle, speed * framerate_multiplier);
        bullet.velocity.x = velocity[0];
        bullet.velocity.y = velocity[1];
        bullet.active_transform_flags = descriptor.transform_flags;
        bullet.color = descriptor.color;
        bullet.zone_transition_cooldown_frames = 0;
        bullet.cancelled_during_spawn = 0;

        bullet.sprites = template.clone();
        bullet.bullet_type = descriptor.bullet_type;
        bullet.color = descriptor.color;
        let template_bullet_sprite = i32::from(template.bullet_vm.active_sprite_index);
        let expected_bullet_sprite = native_sprite_id(template_bullet_sprite, i32::from(descriptor.color));
        if i32::from(bullet.sprites.bullet_vm.active_sprite_index) != expected_bullet_sprite {
            let _ = anm.set_sprite(
                ETAMA_ANM_SLOT,
                &mut bullet.sprites.bullet_vm,
                expected_bullet_sprite,
            );
        }

        let despawn_base_sprite = i32::from(template.despawn_vm.active_sprite_index);
        let expected_despawn_sprite = native_sprite_id(despawn_base_sprite, i32::from(descriptor.color));
        if i32::from(bullet.sprites.despawn_vm.active_sprite_index) != expected_despawn_sprite {
            let bullet_height = bullet
                .sprites
                .bullet_vm
                .loaded_sprite
                .map_or(0.0, |sprite| sprite.height_px);
            let sprite_index = if bullet_height <= 16.0 {
                let delta = table_offset(&BULLET_SPRITE_OFFSET_SMALL, i32::from(descriptor.color));
                native_sprite_id(despawn_base_sprite, delta)
            } else if bullet_height <= 32.0 {
                let delta = table_offset(&BULLET_SPRITE_OFFSET_MEDIUM, i32::from(descriptor.color));
                native_sprite_id(despawn_base_sprite, delta)
            } else {
                expected_despawn_sprite
            };
            let _ = anm.set_sprite(ETAMA_ANM_SLOT, &mut bullet.sprites.despawn_vm, sprite_index);
        }

        if (descriptor.transform_flags as u8 & BULLET_TRANSFORM_SPAWN_FAST as u8) != 0 {
            bullet.sprites.spawn_fast_vm = template.spawn_fast_vm.clone();
            Self::select_bullet_sprite(
                &mut bullet.sprites.spawn_fast_vm,
                &template.spawn_fast_vm,
                &bullet.sprites.bullet_vm,
                i32::from(descriptor.color),
                anm,
            );
            bullet.state = BULLET_STATE_SPAWNING_FAST;
            bullet.position -= bullet.velocity * 4.0;
        } else if descriptor.transform_flags & BULLET_TRANSFORM_SPAWN_NORMAL != 0 {
            bullet.sprites.spawn_normal_vm = template.spawn_normal_vm.clone();
            Self::select_bullet_sprite(
                &mut bullet.sprites.spawn_normal_vm,
                &template.spawn_normal_vm,
                &bullet.sprites.bullet_vm,
                i32::from(descriptor.color),
                anm,
            );
            bullet.state = BULLET_STATE_SPAWNING_NORMAL;
            bullet.position -= bullet.velocity * 4.0;
        } else if descriptor.transform_flags & BULLET_TRANSFORM_SPAWN_SLOW != 0 {
            bullet.sprites.spawn_slow_vm = template.spawn_slow_vm.clone();
            Self::select_bullet_sprite(
                &mut bullet.sprites.spawn_slow_vm,
                &template.spawn_slow_vm,
                &bullet.sprites.bullet_vm,
                i32::from(descriptor.color),
                anm,
            );
            bullet.state = BULLET_STATE_SPAWNING_SLOW;
            bullet.position -= bullet.velocity * 4.0;
        }

        bullet.transforms = descriptor.transforms;
        bullet.transform_flags = descriptor.transform_flags;
        bullet.active_transform_flags = 0;
        bullet.transform_index = descriptor.transform_start_index;
        bullet.transform_sound = descriptor.transform_sound;

        self.advance_bullet_transform_program(
            bullet_index,
            player_position,
            framerate_multiplier,
            anm,
            rng,
        );
        if self.spawn_suppression_frames != 0
            && let Some(bullet) = self.bullets.get_mut(bullet_index)
            && (bullet.transform_flags & BULLET_TRANSFORM_CANCEL_IMMUNE) == 0
        {
            bullet.state = BULLET_STATE_DESPAWNING;
        }
        bullet_index
    }

    /// `EtamaController::SpawnBulletPatternPrimary`.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_bullet_pattern_primary(
        &mut self,
        descriptor: &BulletSpawnDescriptor,
        player_position: Float3,
        framerate_multiplier: f32,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) -> usize {
        let angle_to_player = angle_to_player(player_position, descriptor.position);
        let mut result = 0usize;
        'outer: for index2 in 0..i32::from(descriptor.count2) {
            for index1 in 0..i32::from(descriptor.count1) {
                result = self.spawn_single_bullet(
                    descriptor,
                    index1,
                    index2,
                    angle_to_player,
                    0,
                    player_position,
                    framerate_multiplier,
                    anm,
                    rng,
                );
                if result == PRIMARY_USABLE_COUNT {
                    break 'outer;
                }
            }
        }
        if descriptor.transform_flags & BULLET_TRANSFORM_PLAY_SPAWN_SOUND != 0 {
            self.emit_positioned_sound(descriptor.spawn_sound, descriptor.position.x);
        }
        result
    }

    /// `EtamaController::SpawnBulletPatternSecondary`.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_bullet_pattern_secondary(
        &mut self,
        descriptor: &BulletSpawnDescriptor,
        player_position: Float3,
        framerate_multiplier: f32,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) -> usize {
        let angle_to_player = angle_to_player(player_position, descriptor.position);
        let mut result = 0usize;
        'outer: for index2 in 0..i32::from(descriptor.count2) {
            for index1 in 0..i32::from(descriptor.count1) {
                result = self.spawn_single_bullet(
                    descriptor,
                    index1,
                    index2,
                    angle_to_player,
                    1,
                    player_position,
                    framerate_multiplier,
                    anm,
                    rng,
                );
                if result == SECONDARY_USABLE_COUNT {
                    break 'outer;
                }
            }
        }
        if descriptor.transform_flags & BULLET_TRANSFORM_PLAY_SPAWN_SOUND != 0 {
            self.emit_positioned_sound(descriptor.spawn_sound, descriptor.position.x);
        }
        result
    }

    /// `EtamaController::SpawnLaserPattern`; returns a slot index in
    /// `0..48`, `48` on the native one-past-end full-pool return, or `0` when
    /// suppressed before the search.
    #[allow(clippy::too_many_arguments)]
    pub fn spawn_laser_pattern(
        &mut self,
        descriptor: &BulletSpawnDescriptor,
        player_position: Float3,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) -> usize {
        let mut slot = 0usize;
        if self.spawn_suppression_frames != 0
            && (descriptor.transform_flags & BULLET_TRANSFORM_SPAWN_NORMAL) == 0
        {
            return slot;
        }
        let mut found = false;
        let mut index = 0usize;
        loop {
            if self.lasers.get(slot).is_some_and(|laser| laser.in_use == 0) {
                found = true;
                break;
            }
            index += 1;
            slot += 1;
            if index >= LASER_RECORD_COUNT {
                break;
            }
        }
        if !found {
            return slot;
        }
        let body_script = descriptor.bullet_type as u32;
        let body_script = body_script.wrapping_add(10) as i32;
        let small_offset = table_offset(&BULLET_SPRITE_OFFSET_SMALL, i32::from(descriptor.color));
        let Some(laser) = self.lasers.get_mut(slot) else {
            return slot;
        };
        let body_script = usize::try_from(body_script).unwrap_or(0);
        let _ = anm.set_and_execute_script_idx(
            ETAMA_ANM_SLOT,
            &mut laser.body_vm,
            body_script,
            rng,
        );
        let body_sprite = native_sprite_id(
            i32::from(laser.body_vm.active_sprite_index),
            i32::from(descriptor.color),
        );
        let _ = anm.set_sprite(ETAMA_ANM_SLOT, &mut laser.body_vm, body_sprite);
        let cap_sprite = native_sprite_id(small_offset, 146);
        let _ = anm.initialize_and_set_sprite(
            ETAMA_ANM_SLOT,
            &mut laser.start_cap_vm,
            cap_sprite,
        );
        laser.start_cap_vm.flags = (laser.start_cap_vm.flags & !0x20) | 0x10;

        laser.position = descriptor.position;
        laser.color = descriptor.color;
        laser.in_use = 1;
        laser.angle = descriptor.angle;
        if descriptor.aim_mode == 0 {
            laser.angle += angle_to_player(player_position, descriptor.position);
        }
        laser.flags = descriptor.transform_flags as u16;
        laser.timer.set_current(0);
        laser.start_offset = descriptor.laser_start_offset;
        laser.end_offset = descriptor.laser_end_offset;
        laser.start_length = descriptor.laser_start_length;
        laser.width = descriptor.laser_width;
        laser.speed = descriptor.speed1;
        laser.start_time = descriptor.laser_start_time;
        laser.duration = descriptor.laser_duration;
        laser.despawn_duration = descriptor.laser_despawn_duration;
        laser.hitbox_start_time = descriptor.laser_hitbox_start_time;
        laser.hitbox_end_delay = descriptor.laser_hitbox_end_delay;
        laser.hide_cap_during_startup = 0;
        laser.state = u8::from(laser.start_time == 0);
        slot
    }

    /// `Bullet::AdvanceTransformProgram`: execute the next enabled transform
    /// record at `global_index`.
    pub fn advance_bullet_transform_program(
        &mut self,
        global_index: usize,
        player_position: Float3,
        framerate_multiplier: f32,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) {
        loop {
            let Some(bullet) = self.bullets.get(global_index) else {
                return;
            };
            let transform_index = bullet.transform_index;
            if transform_index >= BULLET_TRANSFORM_CAPACITY as i32 {
                return;
            }
            let Ok(index) = usize::try_from(transform_index) else {
                return;
            };
            let Some(record) = bullet.transforms.get(index).copied() else {
                return;
            };
            if record.kind == ADVANCE_TRANSFORM_NONE {
                return;
            }
            if record.allow_while_active == 0 && bullet.active_transform_flags != 0 {
                return;
            }
            if bullet.transform_flags & record.kind == 0 {
                if let Some(bullet) = self.bullets.get_mut(global_index) {
                    bullet.transform_index = transform_index.wrapping_add(1);
                }
                continue;
            }

            match record.kind {
                ADVANCE_TRANSFORM_DECELERATE => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.active_transform_flags |= ADVANCE_TRANSFORM_DECELERATE;
                        bullet.ex_states[0].timer.set_current(0);
                        bullet.ex_states[0].vector.z = 0.0;
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_ACCELERATE_VECTOR => {
                    let sound = if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.active_transform_flags |= ADVANCE_TRANSFORM_ACCELERATE_VECTOR;
                        bullet.ex_states[1].float0 = record.float0;
                        bullet.ex_states[1].float1 = if record.float1 > -990.0 {
                            record.float1
                        } else {
                            bullet.angle
                        };
                        bullet.ex_states[1].timer.set_current(0);
                        bullet.ex_states[1].int0 = record.int0;
                        let vector = polar(
                            bullet.ex_states[1].float1,
                            framerate_multiplier * bullet.ex_states[1].float0,
                        );
                        bullet.ex_states[1].vector.x = vector[0];
                        bullet.ex_states[1].vector.y = vector[1];
                        bullet.transform_index = transform_index.wrapping_add(1);
                        if transform_index != 0 && bullet.transform_sound >= 0 {
                            Some(bullet.transform_sound)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(id) = sound {
                        self.emit_sound(id, 0);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_ACCELERATE_POLAR => {
                    let sound = if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.active_transform_flags |= ADVANCE_TRANSFORM_ACCELERATE_POLAR;
                        bullet.ex_states[2].float0 = record.float0;
                        bullet.ex_states[2].float1 = record.float1;
                        bullet.ex_states[2].timer.set_current(0);
                        bullet.ex_states[2].int0 = record.int0;
                        bullet.transform_index = transform_index.wrapping_add(1);
                        if transform_index != 0 && bullet.transform_sound >= 0 {
                            Some(bullet.transform_sound)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(id) = sound {
                        self.emit_sound(id, 0);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_CHANGE_DIRECTION_RELATIVE
                | ADVANCE_TRANSFORM_CHANGE_DIRECTION_AIMED
                | ADVANCE_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.active_transform_flags |= record.kind;
                        bullet.ex_states[3].float1 = record.float0;
                        bullet.ex_states[3].float0 = if record.float1 > -999.0 {
                            record.float1
                        } else {
                            bullet.speed
                        };
                        bullet.ex_states[3].timer.set_current(0);
                        bullet.ex_states[3].int0 = record.int0;
                        bullet.ex_states[3].int1 = record.int1;
                        bullet.ex_states[3].int2 = 0;
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_BOUNCE_ALL_EDGES | ADVANCE_TRANSFORM_BOUNCE_EXCEPT_BOTTOM => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.active_transform_flags |= record.kind;
                        bullet.ex_states[4].float0 = if record.float0 >= 0.0 {
                            record.float0
                        } else {
                            bullet.speed
                        };
                        bullet.ex_states[4].int0 = 0;
                        bullet.ex_states[4].int1 = record.int0;
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_SET_CULL_DELAY => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.offscreen_cull_delay_frames = record.int0;
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    continue;
                }
                ADVANCE_TRANSFORM_SET_SPRITE => {
                    let template_index = record.int0 as u32 as usize;
                    let template = self.bullet_type_sprites.get(template_index).cloned();
                    if let Some(template) = template
                        && let Some(bullet) = self.bullets.get_mut(global_index)
                    {
                        bullet.sprites = template.clone();
                        let sprite = native_sprite_id(
                            i32::from(template.bullet_vm.active_sprite_index),
                            record.int1,
                        );
                        let _ = anm.set_sprite(ETAMA_ANM_SLOT, &mut bullet.sprites.bullet_vm, sprite);
                        bullet.transform_index = transform_index.wrapping_add(1);
                    } else if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    continue;
                }
                ADVANCE_TRANSFORM_WAIT => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.active_transform_flags |= ADVANCE_TRANSFORM_WAIT;
                        bullet.ex_states[5].timer.set_current(record.int0);
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_DESPAWN => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.state = BULLET_STATE_DESPAWNING;
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_PLAY_SOUND => {
                    let (id, x) = self
                        .bullets
                        .get(global_index)
                        .map(|bullet| (record.int0, bullet.position.x))
                        .unwrap_or((record.int0, 0.0));
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    self.emit_positioned_sound(id, x);
                    continue;
                }
                ADVANCE_TRANSFORM_WRAP_X => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.active_transform_flags |= ADVANCE_TRANSFORM_WRAP_X;
                        bullet.ex_states[6].timer.set_current(record.int0);
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_WRAP_Y => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.active_transform_flags |= ADVANCE_TRANSFORM_WRAP_Y;
                        bullet.ex_states[6].timer.set_current(record.int0);
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    return;
                }
                ADVANCE_TRANSFORM_SPAWN_CHILD_PATTERN => {
                    if index + 1 >= BULLET_TRANSFORM_CAPACITY {
                        return;
                    }
                    let Some(next_record) = self
                        .bullets
                        .get(global_index)
                        .and_then(|bullet| bullet.transforms.get(index + 1))
                        .copied()
                    else {
                        return;
                    };
                    let Some(parent) = self.bullets.get(global_index) else {
                        return;
                    };
                    let raw0 = record.int0 as u32;
                    let fade_parent = raw0 & 0x8000_0000;
                    let mut pattern = BulletSpawnDescriptor {
                        transform_sound: -1,
                        ..BulletSpawnDescriptor::default()
                    };
                    pattern.position = parent.position;
                    pattern.aim_mode = ((raw0 & 0x7F00_0000) >> 24) as u16;
                    pattern.bullet_type = ((raw0 >> 16) & 0xFF) as i16;
                    pattern.color = ((raw0 >> 8) & 0xFF) as i16;
                    pattern.transform_start_index = (raw0 & 0xFF) as i32;
                    pattern.count1 = record.int1 as i16;
                    pattern.speed1 = record.float0;
                    pattern.speed2 = record.float1;
                    pattern.count2 = next_record.int0 as i16;
                    pattern.transform_flags = next_record.int1 as u32;
                    pattern.angle = next_record.float0;
                    pattern.angle_step = next_record.float1;
                    pattern.transforms = parent.transforms;
                    if let Some(parent) = self.bullets.get_mut(global_index) {
                        parent.transform_index = (index as i32).wrapping_add(1);
                    }
                    let _ = self.spawn_bullet_pattern_primary(
                        &pattern,
                        player_position,
                        framerate_multiplier,
                        anm,
                        rng,
                    );
                    if let Some(parent) = self.bullets.get_mut(global_index) {
                        parent.transform_index = parent.transform_index.wrapping_add(1);
                    }
                    if fade_parent != 0 {
                        if let Some(parent) = self.bullets.get_mut(global_index) {
                            parent.state = BULLET_STATE_DESPAWNING;
                            parent.transform_index = parent.transform_index.wrapping_add(1);
                        }
                        return;
                    }
                    continue;
                }
                _ => {
                    if let Some(bullet) = self.bullets.get_mut(global_index) {
                        bullet.transform_index = transform_index.wrapping_add(1);
                    }
                    return;
                }
            }
        }
    }

    /// `EtamaController::OnUpdate`.
    pub fn update(&mut self, context: &mut EtamaContext<'_>) -> i32 {
        if context.game_manager.flags & 0x1800 != 0 {
            return 1;
        }
        let side_index = self.side_index;
        let side_flags = context
            .game_manager
            .sides
            .get(side_index)
            .map_or(0, |side| side.flags);
        self.active_total_count = 0;
        self.active_primary_count = 0;
        self.active_secondary_count = 0;
        self.clear_draw_buckets();

        for index in 0..LINEAR_SCAN_COUNT {
            let Some(state) = self.bullets.get(index).map(|bullet| bullet.state) else {
                continue;
            };
            if state == BULLET_STATE_UNUSED || state == BULLET_STATE_SENTINEL {
                continue;
            }
            if side_flags & 1 != 0 {
                let bucket = self
                    .bullets
                    .get(index)
                    .map_or(0, |bullet| usize::from(bullet.sprites.draw_bucket_index));
                let old_head = self.draw_buckets.get(bucket).copied().flatten();
                if let Some(bullet) = self.bullets.get_mut(index) {
                    bullet.next_in_draw_bucket = old_head;
                }
                if let Some(head) = self.draw_buckets.get_mut(bucket) {
                    *head = Some(index);
                }
                continue;
            }
            self.active_total_count = self.active_total_count.wrapping_add(1);
            if index < PRIMARY_USABLE_COUNT {
                self.active_primary_count = self.active_primary_count.wrapping_add(1);
            } else {
                self.active_secondary_count = self.active_secondary_count.wrapping_add(1);
            }
            let EtamaContext {
                game_manager,
                players,
                rng,
                frame_inputs,
                render_origins,
                anm,
            } = context;
            self.update_active_bullet(
                index,
                side_index,
                game_manager,
                players,
                rng,
                frame_inputs,
                *render_origins,
                anm,
            );
        }

        if side_flags & 1 != 0 {
            return 1;
        }

        let EtamaContext {
            players,
            rng,
            frame_inputs,
            anm,
            ..
        } = context;
        self.update_lasers(side_index, players, rng, frame_inputs, anm);

        if self.spawn_suppression_frames != 0 {
            self.spawn_suppression_frames =
                self.spawn_suppression_frames.wrapping_sub(1);
        }
        let speed = frame_inputs.framerate_multiplier;
        self.timer.tick(speed);
        self.frame_counter = self.frame_counter.wrapping_add(1);
        1
    }

    #[allow(clippy::too_many_arguments)]
    fn update_active_bullet(
        &mut self,
        index: usize,
        side_index: usize,
        game_manager: &mut GameManagerState,
        players: &mut [PlayerState; 2],
        rng: &mut Rng,
        frame_inputs: &PlayerFrameInputs,
        render_origins: [PlayerRenderOrigin; 2],
        anm: &mut AnmManager,
    ) {
        let speed = frame_inputs.framerate_multiplier;
        let volatile_flags = frame_inputs.volatile_flags;
        let player_position = players
            .get(side_index)
            .map_or(Float3::default(), |player| player.position);

        enum Flow {
            Core,
            TimersOnly,
            Deactivated,
        }
        let state = self.bullets.get(index).map_or(BULLET_STATE_UNUSED, |b| b.state);
        let mut flow = match state {
            BULLET_STATE_SPAWNING_FAST => {
                let ended = if let Some(bullet) = self.bullets.get_mut(index) {
                    bullet.active_timer.decrement_i(1, speed, volatile_flags);
                    bullet.position += bullet.velocity / 2.0;
                    anm.execute_script_with_timing(
                        &mut bullet.sprites.spawn_fast_vm,
                        rng,
                        speed,
                        volatile_flags,
                    )
                } else {
                    true
                };
                if ended {
                    if let Some(bullet) = self.bullets.get_mut(index) {
                        if bullet.cancelled_during_spawn != 0 {
                            bullet.state = BULLET_STATE_DESPAWNING;
                        }
                        bullet.state = BULLET_STATE_FIRED;
                        bullet.state_timer.set_current(0);
                    }
                    Flow::Core
                } else {
                    Flow::TimersOnly
                }
            }
            BULLET_STATE_SPAWNING_NORMAL => {
                let ended = if let Some(bullet) = self.bullets.get_mut(index) {
                    bullet.active_timer.decrement_i(1, speed, volatile_flags);
                    bullet.position += bullet.velocity / 2.5;
                    anm.execute_script_with_timing(
                        &mut bullet.sprites.spawn_normal_vm,
                        rng,
                        speed,
                        volatile_flags,
                    )
                } else {
                    true
                };
                if ended {
                    if let Some(bullet) = self.bullets.get_mut(index) {
                        if bullet.cancelled_during_spawn != 0 {
                            bullet.state = BULLET_STATE_DESPAWNING;
                        }
                        bullet.state = BULLET_STATE_FIRED;
                        bullet.state_timer.set_current(0);
                    }
                    Flow::Core
                } else {
                    Flow::TimersOnly
                }
            }
            BULLET_STATE_SPAWNING_SLOW => {
                let ended = if let Some(bullet) = self.bullets.get_mut(index) {
                    bullet.active_timer.decrement_i(1, speed, volatile_flags);
                    bullet.position += bullet.velocity / 3.0;
                    anm.execute_script_with_timing(
                        &mut bullet.sprites.spawn_slow_vm,
                        rng,
                        speed,
                        volatile_flags,
                    )
                } else {
                    true
                };
                if ended {
                    if let Some(bullet) = self.bullets.get_mut(index) {
                        if bullet.cancelled_during_spawn != 0 {
                            bullet.state = BULLET_STATE_DESPAWNING;
                        }
                        bullet.state = BULLET_STATE_FIRED;
                        bullet.state_timer.set_current(0);
                    }
                    Flow::Core
                } else {
                    Flow::TimersOnly
                }
            }
            BULLET_STATE_FIRED => Flow::Core,
            BULLET_STATE_DESPAWNING => {
                let ended = if let Some(bullet) = self.bullets.get_mut(index) {
                    bullet.position += bullet.velocity / 2.0;
                    anm.execute_script_with_timing(
                        &mut bullet.sprites.despawn_vm,
                        rng,
                        speed,
                        volatile_flags,
                    )
                } else {
                    true
                };
                if ended {
                    if let Some(bullet) = self.bullets.get_mut(index) {
                        bullet.deactivate();
                    }
                    Flow::Deactivated
                } else {
                    Flow::TimersOnly
                }
            }
            _ => Flow::TimersOnly,
        };

        if matches!(flow, Flow::Core) {
            self.advance_bullet_transform_program(
                index,
                player_position,
                speed,
                anm,
                rng,
            );
            let initial_flags = self
                .bullets
                .get(index)
                .map_or(0, |bullet| bullet.active_transform_flags);
            if initial_flags != 0 {
                if self.active_flags_at(index) & BULLET_TRANSFORM_DECELERATE != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_deceleration(bullet, speed);
                }
                if self.active_flags_at(index) & BULLET_TRANSFORM_ACCELERATE_VECTOR != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_vector_acceleration(bullet, speed);
                }
                if self.active_flags_at(index) & BULLET_TRANSFORM_ACCELERATE_POLAR != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_polar_acceleration(bullet, speed);
                }
                if self.active_flags_at(index) & BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_relative_direction_change(
                        bullet,
                        speed,
                        &mut self.events,
                    );
                }
                if self.active_flags_at(index) & BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_absolute_direction_change(
                        bullet,
                        speed,
                        &mut self.events,
                    );
                }
                if self.active_flags_at(index) & BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_aimed_direction_change(
                        bullet,
                        player_position,
                        speed,
                        &mut self.events,
                    );
                }
                if self.active_flags_at(index)
                    & (BULLET_TRANSFORM_BOUNCE_ALL_EDGES | BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM)
                    != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_boundary_bounce(
                        bullet,
                        game_manager,
                        speed,
                        &mut self.events,
                    );
                }
                if self.active_flags_at(index) & BULLET_TRANSFORM_WRAP_X != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_horizontal_wrap(bullet, speed, volatile_flags);
                }
                if self.active_flags_at(index) & BULLET_TRANSFORM_WRAP_Y != 0
                    && let Some(bullet) = self.bullets.get_mut(index)
                {
                    update_bullet_vertical_wrap(bullet, speed, volatile_flags);
                }
                if let Some(bullet) = self.bullets.get_mut(index) {
                    let active_flags = bullet.active_transform_flags;
                    if active_flags & BULLET_TRANSFORM_WAIT != 0 {
                        if bullet.ex_states[5].timer.current <= 0 {
                            bullet.active_transform_flags = active_flags ^ BULLET_TRANSFORM_WAIT;
                        } else {
                            bullet.ex_states[5]
                                .timer
                                .decrement_i(1, speed, volatile_flags);
                        }
                    }
                }
            }

            if let Some(bullet) = self.bullets.get_mut(index) {
                if bullet.offscreen_cull_delay_frames != 0 {
                    bullet.offscreen_cull_delay_frames =
                        bullet.offscreen_cull_delay_frames.wrapping_sub(1);
                }
                bullet.position += bullet.velocity;
            }
            if self
                .bullets
                .get(index)
                .is_some_and(|bullet| bullet.offscreen_cull_delay_frames == 0)
            {
                let Some(bullet) = self.bullets.get(index) else {
                    return;
                };
                let position = bullet.position;
                let active_flags = bullet.active_transform_flags;
                let (width, height) = sprite_dimensions(&bullet.sprites.bullet_vm);
                if !game_manager.is_within_playfield(position.x, position.y, width, height) {
                    if let Some(bullet) = self.bullets.get_mut(index) {
                        if active_flags & BULLET_OFFSCREEN_PERSIST_FLAGS != 0 {
                            bullet.offscreen_frames = bullet.offscreen_frames.wrapping_add(1);
                            if bullet.offscreen_frames >= 0x80 {
                                bullet.deactivate();
                                flow = Flow::Deactivated;
                            }
                        } else if bullet.offscreen_frames == 0 {
                            bullet.deactivate();
                            flow = Flow::Deactivated;
                        } else {
                            bullet.offscreen_frames = bullet.offscreen_frames.wrapping_sub(1);
                        }
                    }
                } else if let Some(bullet) = self.bullets.get_mut(index) {
                    bullet.offscreen_frames = 0;
                }
            }
            if matches!(flow, Flow::Deactivated) {
                return;
            }

            let Some(bullet) = self.bullets.get(index) else {
                return;
            };
            if bullet.collision_disabled == 0 {
                let info = BulletCollisionInfo {
                    bullet_type: bullet.bullet_type,
                    color: bullet.color,
                    speed: bullet.speed,
                    controller_side_index: side_index,
                    extra_attribute: bullet.extra_attribute,
                };
                let position = bullet.position;
                let size = bullet.sprites.collision_size;
                let cancel_immune = bullet.transform_flags & BULLET_TRANSFORM_CANCEL_IMMUNE != 0;
                let mut run_bullet_collision = true;
                if bullet.is_grazed == 0 {
                    let result = check_graze_collision(
                        side_index,
                        position,
                        size,
                        info,
                        players,
                        game_manager,
                        rng,
                        frame_inputs,
                        render_origins,
                    );
                    if result == 1 {
                        if let Some(bullet) = self.bullets.get_mut(index) {
                            bullet.is_grazed = 1;
                        }
                    } else {
                        if result == 2
                            && !cancel_immune
                            && let Some(bullet) = self.bullets.get_mut(index)
                        {
                            bullet.state = BULLET_STATE_DESPAWNING;
                        }
                        run_bullet_collision = false;
                    }
                }
                if run_bullet_collision {
                    let result = check_bullet_collision(
                        side_index,
                        position,
                        size,
                        info,
                        players,
                        game_manager,
                        rng,
                        frame_inputs,
                        render_origins,
                    );
                    if result != 0 && (result != 2 || !cancel_immune) {
                        if let Some(bullet) = self.bullets.get_mut(index) {
                            bullet.state = BULLET_STATE_DESPAWNING;
                        }
                    } else if let Some(player) = players.get_mut(side_index) {
                        player.append_box_record(position, size, index as i32);
                    }
                }
            }

            if let Some(bullet) = self.bullets.get_mut(index)
                && bullet.sprites.bullet_vm.ip.is_some()
            {
                anm.execute_script_with_timing(
                    &mut bullet.sprites.bullet_vm,
                    rng,
                    speed,
                    volatile_flags,
                );
            }
        }

        if matches!(flow, Flow::Deactivated) {
            return;
        }
        let bucket = self
            .bullets
            .get(index)
            .map_or(0, |bullet| usize::from(bullet.sprites.draw_bucket_index));
        let old_head = self.draw_buckets.get(bucket).copied().flatten();
        if let Some(bullet) = self.bullets.get_mut(index) {
            bullet.state_timer.tick(speed);
            bullet.active_timer.tick(speed);
            bullet.next_in_draw_bucket = old_head;
        }
        if let Some(head) = self.draw_buckets.get_mut(bucket) {
            *head = Some(index);
        }
    }

    fn active_flags_at(&self, index: usize) -> u32 {
        self.bullets
            .get(index)
            .map_or(0, |bullet| bullet.active_transform_flags)
    }

    fn update_lasers(
        &mut self,
        side_index: usize,
        players: &mut [PlayerState; 2],
        rng: &mut Rng,
        frame_inputs: &PlayerFrameInputs,
        anm: &mut AnmManager,
    ) {
        let speed_multiplier = frame_inputs.framerate_multiplier;
        let volatile_flags = frame_inputs.volatile_flags;
        for index in 0..LASER_RECORD_COUNT {
            let in_use = self
                .lasers
                .get(index)
                .is_some_and(|laser| laser.in_use != 0);
            if !in_use {
                continue;
            }
            let Some(laser) = self.lasers.get_mut(index) else {
                continue;
            };
            laser.end_offset += speed_multiplier * laser.speed;
            if laser.end_offset - laser.start_offset > laser.start_length {
                laser.start_offset = laser.end_offset - laser.start_length;
            }
            if laser.start_offset < 0.0 {
                laser.start_offset = 0.0;
            }
            let mut laser_size = Float3::new(
                laser.end_offset - laser.start_offset,
                laser.width / 2.0,
                0.0,
            );
            let laser_center = Float3::new(
                ((laser.end_offset - laser.start_offset) / 2.0 + laser.start_offset)
                    + laser.position.x,
                laser.position.y,
                0.0,
            );
            let (sprite_width, sprite_height) = sprite_dimensions(&laser.body_vm);
            let sprite_width = if sprite_width == 0.0 { 1.0 } else { sprite_width };
            let sprite_height = if sprite_height == 0.0 { 1.0 } else { sprite_height };
            laser.body_vm.scale.x = laser.width / sprite_width;
            let current_length = laser.end_offset - laser.start_offset;
            laser.body_vm.scale.y = current_length / sprite_height;
            laser.body_vm
                .set_z_rotation(wrap_add(FRAC_PI_2 + laser.angle, 0.0));

            let mut skip_post_script = false;
            loop {
                match laser.state {
                    0 => {
                        if laser.flags & 1 != 0 {
                            let alpha = (laser.timer.sub_frame * 255.0
                                / laser.start_time as f32) as i32;
                            let alpha = alpha.min(255);
                            laser.body_vm.color1 = [0, 0, 0, alpha as u8];
                        } else {
                            let start_time = laser.start_time;
                            let ramp_window = if start_time > 30 { 30 } else { start_time };
                            let current_width = if start_time - ramp_window < laser.timer.current {
                                laser.timer.sub_frame * laser.width / start_time as f32
                            } else {
                                1.2
                            };
                            laser.current_width = current_width;
                            laser.body_vm.scale.x = current_width / 16.0;
                            laser_size.x = current_width / 2.0;
                        }
                        if laser.timer.current >= laser.hitbox_start_time
                            && let Some(player) = players.get_mut(side_index)
                        {
                            player.append_laser_record(
                                laser_center,
                                laser_size,
                                laser.position,
                                laser.angle,
                                0,
                            );
                        }
                        if laser.timer.current < laser.start_time {
                            break;
                        }
                        laser.timer.set_current(0);
                        laser.state = laser.state.wrapping_add(1);
                        laser.current_width = laser.width;
                    }
                    1 => {
                        if let Some(player) = players.get_mut(side_index) {
                            player.append_laser_record(
                                laser_center,
                                laser_size,
                                laser.position,
                                laser.angle,
                                0,
                            );
                        }
                        if laser.timer.current < laser.duration {
                            break;
                        }
                        laser.timer.set_current(0);
                        laser.state = laser.state.wrapping_add(1);
                        if laser.despawn_duration == 0 {
                            laser.in_use = 0;
                            skip_post_script = true;
                            break;
                        }
                    }
                    2 => {
                        if laser.flags & 1 != 0 {
                            let alpha = (laser.timer.sub_frame * 255.0
                                / laser.start_time as f32) as i32;
                            let alpha = alpha.min(255);
                            laser.body_vm.color1 = [0, 0, 0, alpha as u8];
                        } else {
                            let despawn_duration = laser.despawn_duration;
                            if despawn_duration > 0 {
                                let current_width = laser.width
                                    - laser.timer.sub_frame * laser.width
                                        / despawn_duration as f32;
                                laser.body_vm.scale.x = current_width / 16.0;
                                laser_size.x = current_width / 2.0;
                            }
                        }
                        if laser.timer.current < laser.hitbox_end_delay
                            && let Some(player) = players.get_mut(side_index)
                        {
                            player.append_laser_record(
                                laser_center,
                                laser_size,
                                laser.position,
                                laser.angle,
                                0,
                            );
                        }
                        if laser.timer.current < laser.despawn_duration {
                            break;
                        }
                        laser.in_use = 0;
                        skip_post_script = true;
                        break;
                    }
                    _ => break,
                }
            }
            if skip_post_script {
                continue;
            }
            if laser.start_offset >= 640.0 {
                laser.in_use = 0;
            }
            laser.timer.tick(speed_multiplier);
            anm.execute_script_with_timing(
                &mut laser.body_vm,
                rng,
                speed_multiplier,
                volatile_flags,
            );
        }
    }

    /// `EtamaController::OnDraw`: update laser/bullet VM presentation state
    /// and emit their ANM quad draws through `anm`/`rec`.
    pub fn draw(
        &mut self,
        game_manager: &GameManagerState,
        render_origin: PlayerRenderOrigin,
        anm: &AnmManager,
        rec: &mut Recorder,
    ) {
        for laser in &mut self.lasers {
            if laser.in_use == 0 {
                continue;
            }
            let (sin_a, cos_a) = sin_cos_f(laser.angle);
            let len = (laser.end_offset - laser.start_offset) / 2.0 + laser.start_offset;
            laser.body_vm.pos.x = game_manager.transform_popup_x(
                render_origin.x,
                len * cos_a + laser.position.x,
            );
            laser.body_vm.pos.y = game_manager.transform_popup_y(
                render_origin.y,
                len * sin_a + laser.position.y,
            );
            laser.body_vm.pos.z = 0.07;
            // Native `color & 0xff000000 | 0xffffff` truncates into the
            // signed short `Laser::color`, yielding -1.
            laser.color = -1;
            anm.draw_2d(&laser.body_vm, rec);
            if (laser.start_offset < 16.0 || laser.speed == 0.0)
                && (laser.hide_cap_during_startup == 0 || laser.state != 0)
            {
                laser.start_cap_vm.pos.x = game_manager.transform_popup_x(
                    render_origin.x,
                    cos_a * laser.start_offset + laser.position.x,
                );
                laser.start_cap_vm.pos.y = game_manager.transform_popup_y(
                    render_origin.y,
                    sin_a * laser.start_offset + laser.position.y,
                );
                laser.start_cap_vm.pos.z = 0.05;
                laser.start_cap_vm.color1 = laser.body_vm.color1;
                laser.start_cap_vm.flags |= 1 << 6;
                laser.start_cap_vm.color1[3] = 255;
                let scale = laser.width / 10.0;
                let cap_scale = scale * ((16.0 - laser.start_offset) / 16.0);
                laser.start_cap_vm.scale.x = cap_scale;
                laser.start_cap_vm.scale.y = cap_scale;
                if laser.start_cap_vm.scale.x <= 0.0 {
                    laser.start_cap_vm.scale.x = scale;
                    laser.start_cap_vm.scale.y = scale;
                }
                anm.draw_2d(&laser.start_cap_vm, rec);
            }
        }
        for bucket in 0..6usize {
            let mut current = self.draw_buckets.get(bucket).copied().flatten();
            while let Some(index) = current {
                let Some(bullet) = self.bullets.get_mut(index) else {
                    break;
                };
                let next = bullet.next_in_draw_bucket;
                draw_single_bullet(bullet, game_manager, render_origin, anm, rec);
                current = next;
            }
        }
    }
}

fn set_bullet_script_indices_minus_one(bullet: &mut Bullet) {
    bullet.sprites.bullet_vm.script_index = -1;
    bullet.sprites.despawn_vm.script_index = -1;
    bullet.sprites.spawn_fast_vm.script_index = -1;
    bullet.sprites.spawn_normal_vm.script_index = -1;
    bullet.sprites.spawn_slow_vm.script_index = -1;
}

fn native_sprite_id(base_id: i32, delta: i32) -> i32 {
    (base_id as u32).wrapping_add(delta as u32) as i32
}

fn table_offset(table: &[i32], index: i32) -> i32 {
    usize::try_from(index)
        .ok()
        .and_then(|i| table.get(i).copied())
        .unwrap_or(index)
}

/// `EtamaController::AddedCallback` collision-size/draw-bucket selection.
fn bullet_sprite_metadata(script_id: i32, height_px: f32) -> (f32, f32, u8) {
    if height_px <= 8.0 {
        (4.0, 4.0, 5)
    } else if height_px <= 16.0 {
        match script_id {
            2 | 4 | 6 | 96 | 97 | 98 | 101 | 102 => (4.0, 4.0, 4),
            5 => {
                // Native case 5 falls through into case 106.
                let _ = (4.0f32, 4.0f32, 3u8);
                (4.0, 4.0, 4)
            }
            106 => (4.0, 4.0, 4),
            _ => (6.0, 6.0, 3),
        }
    } else if height_px <= 32.0 {
        match script_id {
            8 | 103 | 104 | 105 | 107 => (5.0, 5.0, 2),
            9 | 99 | 100 => (8.0, 8.0, 1),
            _ => (10.0, 10.0, 1),
        }
    } else {
        (24.0, 24.0, 0)
    }
}

fn sprite_dimensions(vm: &AnmVm) -> (f32, f32) {
    vm.loaded_sprite
        .map_or((0.0, 0.0), |sprite| (sprite.width_px, sprite.height_px))
}

fn set_polar2d(vector: &mut Float3, angle: f32, magnitude: f32) {
    let p = polar(angle, magnitude);
    vector.x = p[0];
    vector.y = p[1];
}

fn update_bullet_deceleration(bullet: &mut Bullet, framerate_multiplier: f32) {
    let state = &mut bullet.ex_states[0];
    if state.timer.current <= 16 {
        let magnitude = 5.0 - state.timer.sub_frame * (5.0 / 16.0);
        set_polar2d(
            &mut bullet.velocity,
            bullet.angle,
            (magnitude + bullet.speed) * framerate_multiplier,
        );
    } else {
        bullet.active_transform_flags ^= BULLET_TRANSFORM_DECELERATE;
    }
    state.timer.tick(framerate_multiplier);
}

fn update_bullet_vector_acceleration(bullet: &mut Bullet, framerate_multiplier: f32) {
    let state = &mut bullet.ex_states[1];
    if state.timer.current >= state.int0 {
        bullet.active_transform_flags &= !BULLET_TRANSFORM_ACCELERATE_VECTOR;
    } else {
        bullet.velocity += state.vector * framerate_multiplier;
        if bullet.velocity.x.abs() > 0.0001 || bullet.velocity.y.abs() > 0.0001 {
            bullet.angle = atan2_f(bullet.velocity.y, bullet.velocity.x);
        }
    }
    state.timer.tick(framerate_multiplier);
}

fn update_bullet_polar_acceleration(bullet: &mut Bullet, framerate_multiplier: f32) {
    let state = &mut bullet.ex_states[2];
    if state.timer.current >= state.int0 {
        bullet.active_transform_flags &= !BULLET_TRANSFORM_ACCELERATE_POLAR;
    } else {
        bullet.angle = wrap_add(bullet.angle, framerate_multiplier * state.float1);
        bullet.speed += framerate_multiplier * state.float0;
        set_polar2d(
            &mut bullet.velocity,
            bullet.angle,
            framerate_multiplier * bullet.speed,
        );
    }
    state.timer.tick(framerate_multiplier);
}

fn update_bullet_relative_direction_change(
    bullet: &mut Bullet,
    framerate_multiplier: f32,
    events: &mut Vec<EtamaEvent>,
) {
    let state = &mut bullet.ex_states[3];
    let interval = state.int0;
    let magnitude = if state.timer.current >= interval {
        if bullet.transform_sound >= 0 {
            events.push(EtamaEvent::PlaySound {
                id: bullet.transform_sound,
                pan: 0,
            });
        }
        state.int2 = state.int2.wrapping_add(1);
        if state.int2 >= state.int1 {
            bullet.active_transform_flags &= !BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE;
        }
        bullet.angle += state.float1;
        bullet.speed = state.float0;
        state.timer.set_current(0);
        bullet.speed
    } else {
        bullet.speed
            - (state.timer.sub_frame * bullet.speed) / interval as f32
    };
    set_polar2d(
        &mut bullet.velocity,
        bullet.angle,
        magnitude * framerate_multiplier,
    );
    state.timer.tick(framerate_multiplier);
}

fn update_bullet_absolute_direction_change(
    bullet: &mut Bullet,
    framerate_multiplier: f32,
    events: &mut Vec<EtamaEvent>,
) {
    let state = &mut bullet.ex_states[3];
    let interval = state.int0;
    let magnitude = if state.timer.current >= interval {
        if bullet.transform_sound >= 0 {
            events.push(EtamaEvent::PlaySound {
                id: bullet.transform_sound,
                pan: 0,
            });
        }
        state.int2 = state.int2.wrapping_add(1);
        if state.int2 >= state.int1 {
            bullet.active_transform_flags &= !BULLET_TRANSFORM_CHANGE_DIRECTION_ABSOLUTE;
        }
        bullet.angle = state.float1;
        bullet.speed = state.float0;
        state.timer.set_current(0);
        bullet.speed
    } else {
        bullet.speed
            - (state.timer.sub_frame * bullet.speed) / interval as f32
    };
    set_polar2d(
        &mut bullet.velocity,
        bullet.angle,
        magnitude * framerate_multiplier,
    );
    state.timer.tick(framerate_multiplier);
}

fn update_bullet_aimed_direction_change(
    bullet: &mut Bullet,
    player_position: Float3,
    framerate_multiplier: f32,
    events: &mut Vec<EtamaEvent>,
) {
    let state = &mut bullet.ex_states[3];
    let interval = state.int0;
    let magnitude = if state.timer.current >= interval {
        if bullet.transform_sound >= 0 {
            events.push(EtamaEvent::PlaySound {
                id: bullet.transform_sound,
                pan: 0,
            });
        }
        state.int2 = state.int2.wrapping_add(1);
        if state.int2 >= state.int1 {
            bullet.active_transform_flags &= !BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED;
        }
        let aimed = angle_to_player(player_position, bullet.position);
        bullet.angle = wrap_add(aimed, state.float1);
        bullet.speed = state.float0;
        state.timer.set_current(0);
        bullet.speed
    } else {
        bullet.speed
            - (state.timer.sub_frame * bullet.speed) / interval as f32
    };
    set_polar2d(
        &mut bullet.velocity,
        bullet.angle,
        magnitude * framerate_multiplier,
    );
    state.timer.tick(framerate_multiplier);
}

fn update_bullet_boundary_bounce(
    bullet: &mut Bullet,
    game_manager: &GameManagerState,
    framerate_multiplier: f32,
    events: &mut Vec<EtamaEvent>,
) {
    let (width, height) = sprite_dimensions(&bullet.sprites.bullet_vm);
    if !game_manager.is_within_playfield(bullet.position.x, bullet.position.y, width, height) {
        if bullet.transform_sound >= 0 {
            events.push(EtamaEvent::PlaySound {
                id: bullet.transform_sound,
                pan: 0,
            });
        }
        if bullet.position.x < -144.0 || bullet.position.x >= 144.0 {
            bullet.angle = -bullet.angle - PI;
            bullet.angle = wrap_add(bullet.angle, 0.0);
        }
        if bullet.position.y < 0.0
            || (bullet.position.y >= 448.0
                && bullet.active_transform_flags & BULLET_TRANSFORM_BOUNCE_ALL_EDGES != 0)
        {
            bullet.angle = -bullet.angle;
        }
        bullet.speed = bullet.ex_states[4].float0;
        set_polar2d(
            &mut bullet.velocity,
            bullet.angle,
            bullet.speed * framerate_multiplier,
        );
        let state = &mut bullet.ex_states[4];
        state.int0 = state.int0.wrapping_add(1);
        if state.int0 >= state.int1 {
            bullet.active_transform_flags &=
                !(BULLET_TRANSFORM_BOUNCE_ALL_EDGES | BULLET_TRANSFORM_BOUNCE_EXCEPT_BOTTOM);
        }
    }
}

fn update_bullet_horizontal_wrap(
    bullet: &mut Bullet,
    framerate_multiplier: f32,
    volatile_flags: u32,
) {
    if bullet.position.x < 0.0 {
        bullet.position.x += 384.0;
    } else if bullet.position.x > 384.0 {
        bullet.position.x -= 384.0;
    }
    if bullet.ex_states[6].timer.current <= 0 {
        bullet.active_transform_flags ^= BULLET_TRANSFORM_WRAP_X;
    } else {
        bullet.ex_states[6]
            .timer
            .decrement_i(1, framerate_multiplier, volatile_flags);
    }
}

fn update_bullet_vertical_wrap(
    bullet: &mut Bullet,
    framerate_multiplier: f32,
    volatile_flags: u32,
) {
    if bullet.position.y < 0.0 {
        bullet.position.y += 448.0;
    } else if bullet.position.y > 448.0 {
        bullet.position.y -= 448.0;
    }
    if bullet.ex_states[6].timer.current <= 0 {
        bullet.active_transform_flags ^= BULLET_TRANSFORM_WRAP_Y;
    } else {
        bullet.ex_states[6]
            .timer
            .decrement_i(1, framerate_multiplier, volatile_flags);
    }
}

#[allow(clippy::too_many_arguments)]
fn check_graze_collision(
    side_index: usize,
    position: Float3,
    size: Float3,
    info: BulletCollisionInfo,
    players: &mut [PlayerState; 2],
    game_manager: &mut GameManagerState,
    rng: &mut Rng,
    frame_inputs: &PlayerFrameInputs,
    render_origins: [PlayerRenderOrigin; 2],
) -> i32 {
    let Some(player) = players.get_mut(side_index) else {
        return 0;
    };
    let mut inputs = frame_inputs.clone();
    inputs.render_origin = render_origins
        .get(side_index)
        .copied()
        .unwrap_or_default();
    player.check_graze_collision(
        position,
        size,
        Some(info),
        game_manager,
        rng,
        &inputs,
    )
}

#[allow(clippy::too_many_arguments)]
fn check_bullet_collision(
    side_index: usize,
    position: Float3,
    size: Float3,
    info: BulletCollisionInfo,
    players: &mut [PlayerState; 2],
    game_manager: &mut GameManagerState,
    rng: &mut Rng,
    frame_inputs: &PlayerFrameInputs,
    render_origins: [PlayerRenderOrigin; 2],
) -> i32 {
    let Some(player) = players.get_mut(side_index) else {
        return 0;
    };
    let mut inputs = frame_inputs.clone();
    inputs.render_origin = render_origins
        .get(side_index)
        .copied()
        .unwrap_or_default();
    player.check_bullet_collision(position, size, Some(info), game_manager, rng, &inputs)
}

fn draw_single_bullet(
    bullet: &mut Bullet,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    anm: &AnmManager,
    rec: &mut Recorder,
) {
    let position = bullet.position;
    let angle = bullet.angle;
    let state = bullet.state;
    let vm = match state {
        BULLET_STATE_SPAWNING_FAST => &mut bullet.sprites.spawn_fast_vm,
        BULLET_STATE_SPAWNING_NORMAL => &mut bullet.sprites.spawn_normal_vm,
        BULLET_STATE_SPAWNING_SLOW => &mut bullet.sprites.spawn_slow_vm,
        BULLET_STATE_DESPAWNING => &mut bullet.sprites.despawn_vm,
        _ => &mut bullet.sprites.bullet_vm,
    };
    vm.pos.x = game_manager.transform_popup_x(render_origin.x, position.x);
    vm.pos.y = game_manager.transform_popup_y(render_origin.y, position.y);
    vm.pos.z = 0.05;
    vm.color1[0] = 255;
    vm.color1[1] = 255;
    vm.color1[2] = 255;
    if vm.vm_type != 0 {
        vm.set_z_rotation(wrap_add(1.570_796_4 + angle, 0.0));
    }
    anm.draw_2d(vm, rec);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sprite::AnmRuntimeFile;
    use crate::formats::anm::{Chunk, Script, Sprite};

    fn set_sprite_script(sprite_index: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&3i16.to_le_bytes());
        bytes.extend_from_slice(&12u16.to_le_bytes());
        bytes.extend_from_slice(&0i16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&sprite_index.to_le_bytes());
        bytes
    }

    fn synthetic_anm(height_for: impl Fn(usize) -> f32, width: f32) -> AnmRuntimeFile {
        let count = 200usize;
        let mut sprites = Vec::with_capacity(count);
        let mut scripts = Vec::with_capacity(count);
        for index in 0..count {
            sprites.push(Sprite {
                id: index as u32,
                x: 0.0,
                y: 0.0,
                w: width,
                h: height_for(index),
            });
            scripts.push(Script {
                id: index as i32,
                data: set_sprite_script(index as u32),
            });
        }
        let chunk = Chunk {
            name: "etama.anm".into(),
            width: 256,
            height: 256,
            sprites,
            scripts,
            has_texture: false,
        };
        AnmRuntimeFile::from_chunks("etama.anm", &[chunk])
    }

    fn test_anm_and_manager() -> (AnmManager, Rng) {
        let mut anm = AnmManager::new();
        anm.install_test_file(ETAMA_ANM_SLOT, synthetic_anm(|_| 16.0, 16.0));
        (anm, Rng::new(1))
    }

    fn default_descriptor() -> BulletSpawnDescriptor {
        BulletSpawnDescriptor {
            bullet_type: 0,
            color: 0,
            count1: 1,
            count2: 1,
            speed1: 0.0,
            aim_mode: BULLET_AIM_FAN,
            transform_sound: -1,
            ..BulletSpawnDescriptor::default()
        }
    }

    fn make_players() -> [PlayerState; 2] {
        let mut players = [PlayerState::new(0, 0, 0), PlayerState::new(1, 0, 0)];
        for player in &mut players {
            player
                .released_regions
                .extend(0..crate::core::player::PLAYER_COLLISION_REGION_COUNT);
        }
        players
    }

    fn update_controller(
        controller: &mut EtamaController,
        game_manager: &mut GameManagerState,
        players: &mut [PlayerState; 2],
        rng: &mut Rng,
        frame_inputs: &PlayerFrameInputs,
        anm: &mut AnmManager,
    ) -> i32 {
        let mut context = EtamaContext {
            game_manager,
            players,
            rng,
            frame_inputs,
            render_origins: [PlayerRenderOrigin::default(); 2],
            anm,
        };
        controller.update(&mut context)
    }

    #[track_caller]
    fn assert_close(a: f32, b: f32) {
        assert!((a - b).abs() < 1.0e-4, "{a} != {b}");
    }

    #[track_caller]
    fn assert_angle_close(a: f32, b: f32) {
        let delta = wrap_add(a - b, 0.0).abs();
        assert!(delta < 1.0e-4, "{a} != {b}");
    }

    #[test]
    fn initialize_reset_pool_layout_and_noops() {
        let mut controller = EtamaController::new(1);
        assert_eq!(controller.side_index, 1);
        assert_eq!(controller.opponent_side_index, 0);
        assert_eq!(controller.bullets.len(), BULLET_RECORD_COUNT);
        assert_eq!(controller.lasers.len(), LASER_RECORD_COUNT);
        assert_eq!(controller.bullet_type_sprites.len(), BULLET_TYPE_SPRITE_COUNT);
        assert_eq!(
            controller.bullets[PRIMARY_SENTINEL_INDEX].state,
            BULLET_STATE_SENTINEL
        );
        assert_eq!(
            controller.bullets[SECONDARY_SENTINEL_INDEX].state,
            BULLET_STATE_SENTINEL
        );
        assert_eq!(controller.bullets[0].state, BULLET_STATE_UNUSED);
        assert_eq!(controller.bullets[0].sprites.bullet_vm.script_index, -1);
        assert_eq!(controller.cancel_item_type, 5);
        assert_eq!(controller.timer.current, 0);
        assert_eq!(controller.timer.previous, 0);
        assert_eq!(controller.frame_counter, 0);

        controller.bullets[3].state = BULLET_STATE_FIRED;
        controller.bullets[SECONDARY_START_INDEX].state = BULLET_STATE_FIRED;
        controller.lasers[1].in_use = 1;
        controller.cancel_item_type = 9;
        controller.reset_projectiles();
        assert_eq!(controller.bullets[3].state, BULLET_STATE_UNUSED);
        assert_eq!(
            controller.bullets[SECONDARY_START_INDEX].state,
            BULLET_STATE_UNUSED
        );
        assert_eq!(
            controller.bullets[PRIMARY_SENTINEL_INDEX].state,
            BULLET_STATE_SENTINEL
        );
        assert_eq!(
            controller.bullets[SECONDARY_SENTINEL_INDEX].state,
            BULLET_STATE_SENTINEL
        );
        assert_eq!(controller.lasers[1].in_use, 0);
        assert_eq!(controller.cancel_item_type, 5);

        controller.draw_buckets = [Some(1); 6];
        assert_eq!(controller.clear_draw_buckets(), 0);
        assert_eq!(controller.draw_buckets, [None; 6]);
        controller.remove_all_bullets(1);
        controller.remove_bullets_in_radius(Float3::default(), 10.0);
        controller.clear_bullets_for_transition();
        assert_eq!(controller.bullets[3].state, BULLET_STATE_UNUSED);
    }

    #[test]
    fn added_callback_requires_anm_and_builds_sprite_templates() {
        let mut rng = Rng::new(1);
        let mut missing_anm = AnmManager::new();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut missing_anm, &mut rng), -1);

        let mut anm = AnmManager::new();
        let heights = |index: usize| match index {
            0 => 8.0,
            2 | 3 | 4 | 5 | 6 | 96 | 97 | 98 | 101 | 102 | 106 => 16.0,
            8 | 9 | 103 | 104 | 105 | 107 => 32.0,
            25 => 40.0,
            _ => 16.0,
        };
        anm.install_test_file(ETAMA_ANM_SLOT, synthetic_anm(heights, 16.0));
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);

        let row0 = &controller.bullet_type_sprites[0];
        assert_eq!(row0.bullet_vm.active_sprite_index, 0);
        assert_eq!(row0.bullet_vm.base_sprite_index, 0);
        assert_eq!(row0.spawn_fast_vm.active_sprite_index, 18);
        assert_eq!(row0.spawn_normal_vm.active_sprite_index, 19);
        assert_eq!(row0.spawn_slow_vm.active_sprite_index, 20);
        assert_eq!(row0.despawn_vm.active_sprite_index, 15);
        assert_eq!(row0.unknown_d44, 0);
        assert_eq!(row0.sprite_height_px, 8);
        assert_eq!(row0.collision_size.x, 4.0);
        assert_eq!(row0.collision_size.y, 4.0);
        assert_eq!(row0.draw_bucket_index, 5);
        assert!(row0.bullet_vm.flags & F_DISABLE_ZWRITE != 0);
        assert!(row0.spawn_fast_vm.flags & F_DISABLE_ZWRITE != 0);
        assert!(row0.despawn_vm.flags & F_DISABLE_ZWRITE != 0);

        let row2 = &controller.bullet_type_sprites[2];
        assert_eq!(row2.bullet_vm.active_sprite_index, 2);
        assert_eq!(row2.unknown_d44, 2);
        assert_eq!(row2.collision_size.x, 4.0);
        assert_eq!(row2.collision_size.y, 4.0);
        assert_eq!(row2.draw_bucket_index, 4);

        let row3 = &controller.bullet_type_sprites[3];
        assert_eq!(row3.collision_size.x, 6.0);
        assert_eq!(row3.collision_size.y, 6.0);
        assert_eq!(row3.draw_bucket_index, 3);

        let row5 = &controller.bullet_type_sprites[5];
        assert_eq!(row5.collision_size.x, 4.0);
        assert_eq!(row5.collision_size.y, 4.0);
        // Native case 5 falls through into case 106, ending at bucket 4.
        assert_eq!(row5.draw_bucket_index, 4);

        let row6 = &controller.bullet_type_sprites[6];
        assert_eq!(row6.collision_size.x, 4.0);
        assert_eq!(row6.draw_bucket_index, 4);

        let row8 = &controller.bullet_type_sprites[8];
        assert_eq!(row8.bullet_vm.active_sprite_index, 8);
        assert_eq!(row8.sprite_height_px, 32);
        assert_eq!(row8.collision_size.x, 5.0);
        assert_eq!(row8.collision_size.y, 5.0);
        assert_eq!(row8.draw_bucket_index, 2);

        let row9 = &controller.bullet_type_sprites[9];
        assert_eq!(row9.collision_size.x, 8.0);
        assert_eq!(row9.collision_size.y, 8.0);
        assert_eq!(row9.draw_bucket_index, 1);

        let row10 = &controller.bullet_type_sprites[10];
        assert_eq!(row10.bullet_vm.active_sprite_index, 25);
        assert_eq!(row10.unknown_d44, 25);
        assert_eq!(row10.sprite_height_px, 40);
        assert_eq!(row10.collision_size.x, 24.0);
        assert_eq!(row10.collision_size.y, 24.0);
        assert_eq!(row10.draw_bucket_index, 0);

        let row23 = &controller.bullet_type_sprites[23];
        assert_eq!(row23.bullet_vm.script_index, -1);
        assert_eq!(row23.draw_bucket_index, 0);
    }

    #[test]
    fn spawn_aim_modes_speed_interpolation_and_velocity_scaling() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let player_position = Float3::new(100.0, 100.0, 0.0);
        let frame_multiplier = 1.5;

        let mut fan = default_descriptor();
        fan.position = Float3::new(0.0, 0.0, 0.0);
        fan.angle = 0.2;
        fan.angle_step = 0.1;
        fan.speed1 = 2.0;
        fan.count1 = 3;
        fan.aim_mode = BULLET_AIM_FAN_AIMED;
        let mut rng_for_spawn = rng;
        let _ = controller.spawn_bullet_pattern_primary(
            &fan,
            player_position,
            frame_multiplier,
            &mut anm,
            &mut rng_for_spawn,
        );
        rng = rng_for_spawn;
        let aimed = angle_to_player(player_position, fan.position);
        let expected = [aimed + 0.2, aimed + 0.1, aimed + 0.3];
        for (slot, expected_angle) in expected.iter().enumerate() {
            let bullet = controller.bullet(slot).expect("bullet");
            assert_angle_close(bullet.angle, *expected_angle);
            let velocity = polar(*expected_angle, 2.0 * frame_multiplier);
            assert_close(bullet.velocity.x, velocity[0]);
            assert_close(bullet.velocity.y, velocity[1]);
            assert_eq!(bullet.position.z, 0.1);
            assert_eq!(bullet.spawn_marker, 1);
            assert_eq!(bullet.state, BULLET_STATE_FIRED);
        }
        // Local unnormalized angle drives velocity; adding 2*PI to the aim
        // value must be normalized in bullet.angle but not in velocity.
        controller.reset_projectiles();
        let mut wrapped = fan.clone();
        wrapped.count1 = 1;
        wrapped.aim_mode = BULLET_AIM_FAN;
        wrapped.angle = 7.0;
        wrapped.angle_step = 0.5;
        let slot = controller.spawn_bullet_pattern_primary(
            &wrapped,
            player_position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let bullet = controller.bullet(slot).expect("bullet");
        assert_angle_close(bullet.angle, wrap_add(7.0, 0.0));
        let raw_velocity = polar(7.0, 2.0);
        assert_close(bullet.velocity.x, raw_velocity[0]);
        assert_close(bullet.velocity.y, raw_velocity[1]);

        controller.reset_projectiles();
        let mut circle = default_descriptor();
        circle.count1 = 4;
        circle.count2 = 2;
        circle.speed1 = 4.0;
        circle.speed2 = 2.0;
        circle.angle = 0.1;
        circle.angle_step = 0.2;
        circle.aim_mode = BULLET_AIM_CIRCLE_AIMED;
        let _ = controller.spawn_bullet_pattern_primary(
            &circle,
            player_position,
            1.0,
            &mut anm,
            &mut rng,
        );
        for index2 in 0..2 {
            for index1 in 0..4 {
                let slot = index2 * 4 + index1;
                let bullet = controller.bullet(slot).expect("bullet");
                let expected_angle = aimed
                    + index1 as f32 * TWO_PI / 4.0
                    + index2 as f32 * 0.2
                    + 0.1;
                assert_angle_close(bullet.angle, expected_angle);
                let expected_speed = 4.0 - (4.0 - 2.0) * index2 as f32 / 2.0;
                assert_close(bullet.speed, expected_speed);
            }
        }

        controller.reset_projectiles();
        let mut offset = default_descriptor();
        offset.count1 = 2;
        offset.angle = 0.5;
        offset.aim_mode = BULLET_AIM_OFFSET_CIRCLE_AIMED;
        let _ = controller.spawn_bullet_pattern_primary(
            &offset,
            player_position,
            1.0,
            &mut anm,
            &mut rng,
        );
        for index1 in 0..2 {
            let bullet = controller.bullet(index1).expect("bullet");
            let expected_angle =
                aimed + PI / 2.0 + index1 as f32 * TWO_PI / 2.0 + 0.5;
            assert_angle_close(bullet.angle, expected_angle);
        }

        controller.reset_projectiles();
        let mut random_angle = default_descriptor();
        random_angle.angle = 1.0;
        random_angle.angle_step = 0.25;
        random_angle.speed1 = 3.0;
        random_angle.aim_mode = BULLET_AIM_RANDOM_ANGLE;
        let mut expected_rng = rng;
        let expected_raw_angle = expected_rng.f32_in_range(1.0 - 0.25) + 0.25;
        let slot = controller.spawn_bullet_pattern_primary(
            &random_angle,
            player_position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let bullet = controller.bullet(slot).expect("bullet");
        assert_angle_close(bullet.angle, wrap_add(expected_raw_angle, 0.0));
        let expected_velocity = polar(expected_raw_angle, 3.0);
        assert_close(bullet.velocity.x, expected_velocity[0]);
        assert_eq!(rng.generation_count, expected_rng.generation_count);

        controller.reset_projectiles();
        let mut random_speed = default_descriptor();
        random_speed.speed1 = 4.0;
        random_speed.speed2 = 1.0;
        random_speed.angle = 0.2;
        random_speed.angle_step = 0.1;
        random_speed.count1 = 2;
        random_speed.aim_mode = BULLET_AIM_RANDOM_SPEED;
        let mut expected_rng = rng;
        let expected_speed = expected_rng.f32_in_range(3.0) + 1.0;
        let expected_speed_2 = expected_rng.f32_in_range(3.0) + 1.0;
        let _ = controller.spawn_bullet_pattern_primary(
            &random_speed,
            player_position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_close(bullet.speed, expected_speed);
        assert_angle_close(bullet.angle, 0.2);
        let bullet = controller.bullet(1).expect("bullet");
        assert_close(bullet.speed, expected_speed_2);
        assert_angle_close(bullet.angle, wrap_add(PI + 0.2, 0.0));
        assert_eq!(rng.generation_count, expected_rng.generation_count);

        controller.reset_projectiles();
        let mut random_both = default_descriptor();
        random_both.speed1 = 4.0;
        random_both.speed2 = 1.0;
        random_both.angle = 1.0;
        random_both.angle_step = 0.25;
        random_both.aim_mode = BULLET_AIM_RANDOM;
        let mut expected_rng = rng;
        let expected_raw_angle = expected_rng.f32_in_range(1.0 - 0.25) + 0.25;
        let expected_speed = expected_rng.f32_in_range(3.0) + 1.0;
        let slot = controller.spawn_bullet_pattern_primary(
            &random_both,
            player_position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let bullet = controller.bullet(slot).expect("bullet");
        assert_angle_close(bullet.angle, wrap_add(expected_raw_angle, 0.0));
        assert_close(bullet.speed, expected_speed);
        assert_eq!(rng.generation_count, expected_rng.generation_count);
    }

    #[test]
    fn spawn_sounds_suppression_and_pool_limits() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let player = Float3::new(0.0, 100.0, 0.0);

        let mut sounding = default_descriptor();
        sounding.position = Float3::new(12.0, 0.0, 0.0);
        sounding.transform_flags = BULLET_TRANSFORM_PLAY_SPAWN_SOUND;
        sounding.spawn_sound = 7;
        let _ = controller.spawn_bullet_pattern_primary(
            &sounding,
            player,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert!(controller.events.contains(&EtamaEvent::PlayPositionedSound {
            id: 7,
            x: 12.0
        }));

        controller.events.clear();
        controller.reset_projectiles();
        controller.spawn_suppression_frames = 1;
        let suppressed_slot = controller.spawn_bullet_pattern_primary(
            &default_descriptor(),
            player,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(
            controller.bullet(suppressed_slot).expect("bullet").state,
            BULLET_STATE_DESPAWNING
        );
        let mut immune = default_descriptor();
        immune.transform_flags = BULLET_TRANSFORM_CANCEL_IMMUNE;
        let immune_slot = controller.spawn_bullet_pattern_primary(
            &immune,
            player,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(
            controller.bullet(immune_slot).expect("bullet").state,
            BULLET_STATE_FIRED
        );
        let laser_desc = default_descriptor();
        let suppressed_laser =
            controller.spawn_laser_pattern(&laser_desc, player, &mut anm, &mut rng);
        assert_eq!(suppressed_laser, 0);
        assert_eq!(controller.lasers[0].in_use, 0);
        let mut normal_laser = default_descriptor();
        normal_laser.transform_flags = BULLET_TRANSFORM_SPAWN_NORMAL;
        let allowed_laser =
            controller.spawn_laser_pattern(&normal_laser, player, &mut anm, &mut rng);
        assert_eq!(allowed_laser, 0);
        assert_eq!(controller.lasers[0].in_use, 1);

        controller.spawn_suppression_frames = 0;
        controller.reset_projectiles();
        for _ in 0..PRIMARY_USABLE_COUNT {
            let slot = controller.spawn_bullet_pattern_primary(
                &default_descriptor(),
                player,
                1.0,
                &mut anm,
                &mut rng,
            );
            assert!(slot < PRIMARY_USABLE_COUNT);
        }
        assert_eq!(
            controller.bullets[PRIMARY_SENTINEL_INDEX].state,
            BULLET_STATE_SENTINEL
        );
        let mut sentinel_before = controller.bullet(3).expect("bullet").clone();
        let overflow = controller.spawn_bullet_pattern_primary(
            &default_descriptor(),
            player,
            1.0,
            &mut anm,
            &mut rng,
        );
        // The native full-pool scan returns the wrapped pool start pointer;
        // no slot is overwritten.
        assert_eq!(overflow, 0);
        assert_eq!(controller.bullet(3).expect("bullet"), &sentinel_before);
        sentinel_before.state = BULLET_STATE_FIRED;
        assert_eq!(controller.bullet(3).expect("bullet"), &sentinel_before);

        controller.reset_projectiles();
        for _ in 0..SECONDARY_USABLE_COUNT {
            let slot = controller.spawn_bullet_pattern_secondary(
                &default_descriptor(),
                player,
                1.0,
                &mut anm,
                &mut rng,
            );
            assert!(
                (SECONDARY_START_INDEX..SECONDARY_SENTINEL_INDEX).contains(&slot),
                "slot {slot}"
            );
        }
        let overflow = controller.spawn_bullet_pattern_secondary(
            &default_descriptor(),
            player,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(overflow, SECONDARY_START_INDEX);
        assert_eq!(
            controller.bullets[SECONDARY_SENTINEL_INDEX].state,
            BULLET_STATE_SENTINEL
        );

        controller.reset_projectiles();
        for expected in 0..LASER_RECORD_COUNT {
            let slot =
                controller.spawn_laser_pattern(&laser_desc, player, &mut anm, &mut rng);
            assert_eq!(slot, expected);
            assert_eq!(controller.lasers[expected].in_use, 1);
        }
        let overflow =
            controller.spawn_laser_pattern(&laser_desc, player, &mut anm, &mut rng);
        assert_eq!(overflow, LASER_RECORD_COUNT);
        assert_eq!(controller.lasers[0].in_use, 1);
    }

    #[test]
    fn transform_wait_and_vector_acceleration_sequence() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = make_players();
        let inputs = PlayerFrameInputs::default();
        let mut descriptor = default_descriptor();
        descriptor.speed1 = 2.0;
        descriptor.transform_sound = 9;
        descriptor.install_wait_transform(0, 0, 2);
        descriptor.install_vector_acceleration_transform(1, 0, 3, 10.0, -999.0);
        let slot = controller.spawn_bullet_pattern_primary(
            &descriptor,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(slot, 0);
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(bullet.active_transform_flags, BULLET_TRANSFORM_WAIT);
        assert_eq!(bullet.transform_index, 1);
        assert_eq!(bullet.ex_states[5].timer.current, 2);
        assert_close(bullet.velocity.x, 2.0);
        assert_close(bullet.position.x, 0.0);

        for step in 0..3 {
            assert_eq!(
                update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
                1
            );
            let bullet = controller.bullet(0).expect("bullet");
            if step < 2 {
                assert_eq!(bullet.active_transform_flags, BULLET_TRANSFORM_WAIT);
            } else {
                assert_eq!(bullet.active_transform_flags, 0);
            }
            assert_eq!(bullet.transform_index, 1);
            assert_eq!(bullet.position.x, (step as f32 + 1.0) * 2.0);
        }

        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(
            bullet.active_transform_flags,
            BULLET_TRANSFORM_ACCELERATE_VECTOR
        );
        assert_eq!(bullet.transform_index, 2);
        assert_close(bullet.velocity.x, 12.0);
        assert_close(bullet.angle, 0.0);
        assert_close(bullet.ex_states[1].timer.sub_frame, 1.0);
        assert_close(bullet.position.x, 18.0);
        assert!(controller
            .events
            .contains(&EtamaEvent::PlaySound { id: 9, pan: 0 }));

        for _ in 0..2 {
            assert_eq!(
                update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
                1
            );
        }
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(
            bullet.active_transform_flags,
            BULLET_TRANSFORM_ACCELERATE_VECTOR
        );
        assert_close(bullet.velocity.x, 32.0);
        assert_close(bullet.position.x, 72.0);
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(bullet.active_transform_flags, 0);
        assert_close(bullet.velocity.x, 32.0);
        assert_close(bullet.position.x, 104.0);
    }

    #[test]
    fn transform_polar_disabled_skip_and_direction_changes() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = make_players();
        let inputs = PlayerFrameInputs::default();

        let mut polar_desc = default_descriptor();
        polar_desc.speed1 = 2.0;
        polar_desc.install_polar_acceleration_transform(0, 0, 2, 0.5, 1.0);
        let _ = controller.spawn_bullet_pattern_primary(
            &polar_desc,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(
            bullet.active_transform_flags,
            BULLET_TRANSFORM_ACCELERATE_POLAR
        );
        assert_eq!(bullet.transform_index, 1);
        assert_close(bullet.ex_states[2].float0, 1.0);
        assert_close(bullet.ex_states[2].float1, 0.5);

        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_close(bullet.angle, 0.5);
        assert_close(bullet.speed, 3.0);
        assert_close(bullet.velocity.x, polar(0.5, 3.0)[0]);
        assert_close(bullet.velocity.y, polar(0.5, 3.0)[1]);
        for _ in 0..2 {
            assert_eq!(
                update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
                1
            );
        }
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(bullet.active_transform_flags, 0);
        assert_close(bullet.speed, 4.0);
        assert_close(bullet.angle, 1.0);

        controller.reset_projectiles();
        let mut skipped = default_descriptor();
        skipped.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_DECELERATE,
            allow_while_active: 0,
            ..BulletTransformRecord::default()
        };
        skipped.transforms[1] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_WAIT,
            allow_while_active: 0,
            int0: 5,
            ..BulletTransformRecord::default()
        };
        skipped.transform_flags = BULLET_TRANSFORM_WAIT;
        let slot = controller.spawn_bullet_pattern_primary(
            &skipped,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let bullet = controller.bullet(slot).expect("bullet");
        assert_eq!(bullet.transform_index, 2);
        assert_eq!(bullet.active_transform_flags, BULLET_TRANSFORM_WAIT);
        assert_eq!(bullet.ex_states[5].timer.current, 5);

        controller.reset_projectiles();
        let mut relative = default_descriptor();
        relative.speed1 = 2.0;
        relative.transform_sound = 11;
        relative.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_CHANGE_DIRECTION_RELATIVE,
            allow_while_active: 0,
            float0: 0.25,
            float1: 3.0,
            int0: 2,
            int1: 2,
        };
        relative.transform_flags = BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE;
        controller.spawn_bullet_pattern_primary(
            &relative,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        for _ in 0..2 {
            assert_eq!(
                update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
                1
            );
        }
        let bullet = controller.bullet(0).expect("bullet");
        assert_close(bullet.velocity.x, 1.0);
        assert_close(bullet.angle, 0.0);
        assert_eq!(
            bullet.active_transform_flags,
            BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE
        );
        controller.events.clear();
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(bullet.ex_states[3].int2, 1);
        assert_close(bullet.angle, 0.25);
        assert_close(bullet.speed, 3.0);
        assert_close(bullet.velocity.x, polar(0.25, 3.0)[0]);
        assert_eq!(
            bullet.active_transform_flags,
            BULLET_TRANSFORM_CHANGE_DIRECTION_RELATIVE
        );
        assert!(controller
            .events
            .contains(&EtamaEvent::PlaySound { id: 11, pan: 0 }));
        for _ in 0..2 {
            assert_eq!(
                update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
                1
            );
        }
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(bullet.ex_states[3].int2, 2);
        assert_eq!(bullet.active_transform_flags, 0);
        assert_close(bullet.angle, 0.5);

        controller.reset_projectiles();
        controller.events.clear();
        players[0].position = Float3::new(0.0, 100.0, 0.0);
        let mut aimed = default_descriptor();
        aimed.position = Float3::new(0.0, 0.0, 0.0);
        aimed.speed1 = 2.0;
        aimed.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_CHANGE_DIRECTION_AIMED,
            allow_while_active: 0,
            float0: 0.25,
            float1: 3.0,
            int0: 1,
            int1: 1,
        };
        aimed.transform_flags = BULLET_TRANSFORM_CHANGE_DIRECTION_AIMED;
        controller.spawn_bullet_pattern_primary(
            &aimed,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_eq!(bullet.active_transform_flags, 0);
        let expected_aimed = angle_to_player(
            players[0].position,
            Float3::new(2.0, 0.0, 0.0),
        );
        assert_angle_close(bullet.angle, wrap_add(expected_aimed, 0.25));
        assert_close(bullet.speed, 3.0);
    }

    #[test]
    fn transform_bounce_wrap_cull_despawn_sprite_sound_and_child_spawn() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = make_players();
        let inputs = PlayerFrameInputs::default();

        let mut bounce = default_descriptor();
        bounce.speed1 = 2.0;
        bounce.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_BOUNCE_ALL_EDGES,
            allow_while_active: 0,
            float0: -1.0,
            int0: 1,
            ..BulletTransformRecord::default()
        };
        bounce.transform_flags = BULLET_TRANSFORM_BOUNCE_ALL_EDGES;
        controller.spawn_bullet_pattern_primary(
            &bounce,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        {
            let bullet = controller.bullet_mut(0).expect("bullet");
            bullet.position = Float3::new(-160.0, 100.0, 0.1);
            bullet.velocity = Float3::new(2.0, 0.0, 0.0);
        }
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_angle_close(bullet.angle, -PI);
        assert_close(bullet.speed, 2.0);
        assert_close(bullet.velocity.x, -2.0);
        assert_eq!(bullet.active_transform_flags, 0);

        controller.reset_projectiles();
        let mut bounce_y = default_descriptor();
        bounce_y.speed1 = 2.0;
        bounce_y.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_BOUNCE_ALL_EDGES,
            allow_while_active: 0,
            float0: 2.0,
            int0: 3,
            ..BulletTransformRecord::default()
        };
        bounce_y.transform_flags = BULLET_TRANSFORM_BOUNCE_ALL_EDGES;
        controller.spawn_bullet_pattern_primary(
            &bounce_y,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        {
            let bullet = controller.bullet_mut(0).expect("bullet");
            bullet.position = Float3::new(0.0, 460.0, 0.1);
            bullet.angle = 0.5;
        }
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_angle_close(bullet.angle, -0.5);
        assert_eq!(bullet.ex_states[4].int0, 1);

        controller.reset_projectiles();
        let mut wrap_x = default_descriptor();
        wrap_x.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_WRAP_X,
            allow_while_active: 0,
            int0: 1,
            ..BulletTransformRecord::default()
        };
        wrap_x.transform_flags = BULLET_TRANSFORM_WRAP_X;
        controller.spawn_bullet_pattern_primary(
            &wrap_x,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        controller.bullet_mut(0).expect("bullet").position.x = 390.0;
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(0).expect("bullet");
        assert_close(bullet.position.x, 6.0);
        assert_eq!(bullet.active_transform_flags, BULLET_TRANSFORM_WRAP_X);
        assert_eq!(bullet.ex_states[6].timer.current, 0);
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(
            controller.bullet(0).expect("bullet").active_transform_flags,
            0
        );

        controller.reset_projectiles();
        controller.events.clear();
        let mut play_and_delay = default_descriptor();
        play_and_delay.position = Float3::new(5.0, 20.0, 0.0);
        play_and_delay.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_PLAY_SOUND,
            allow_while_active: 0,
            int0: 12,
            ..BulletTransformRecord::default()
        };
        play_and_delay.transforms[1] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_SET_CULL_DELAY,
            allow_while_active: 0,
            int0: 2,
            ..BulletTransformRecord::default()
        };
        play_and_delay.transform_flags =
            ADVANCE_TRANSFORM_PLAY_SOUND | ADVANCE_TRANSFORM_SET_CULL_DELAY;
        let slot = controller.spawn_bullet_pattern_primary(
            &play_and_delay,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert!(controller
            .events
            .contains(&EtamaEvent::PlayPositionedSound { id: 12, x: 5.0 }));
        let bullet = controller.bullet(slot).expect("bullet");
        assert_eq!(bullet.offscreen_cull_delay_frames, 2);
        assert_eq!(bullet.transform_index, 2);
        controller.bullet_mut(slot).expect("bullet").position.x = 200.0;
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(slot).expect("bullet");
        assert_eq!(bullet.offscreen_cull_delay_frames, 1);
        assert_eq!(bullet.state, BULLET_STATE_FIRED);
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(slot).expect("bullet");
        assert_eq!(bullet.offscreen_cull_delay_frames, 0);
        assert_eq!(bullet.state, BULLET_STATE_UNUSED);

        controller.reset_projectiles();
        let mut set_sprite = default_descriptor();
        set_sprite.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_SET_SPRITE,
            allow_while_active: 0,
            int0: 2,
            int1: 2,
            ..BulletTransformRecord::default()
        };
        set_sprite.transform_flags = ADVANCE_TRANSFORM_SET_SPRITE;
        let slot = controller.spawn_bullet_pattern_primary(
            &set_sprite,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let bullet = controller.bullet(slot).expect("bullet");
        assert_eq!(bullet.bullet_type, 0);
        assert_eq!(bullet.sprites.bullet_vm.active_sprite_index, 4);
        assert_eq!(bullet.sprites.collision_size.x, 4.0);
        assert_eq!(bullet.sprites.draw_bucket_index, 4);
        assert_eq!(bullet.transform_index, 1);

        controller.reset_projectiles();
        let mut despawn = default_descriptor();
        despawn.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_DESPAWN,
            allow_while_active: 0,
            ..BulletTransformRecord::default()
        };
        despawn.transform_flags = ADVANCE_TRANSFORM_DESPAWN;
        let slot = controller.spawn_bullet_pattern_primary(
            &despawn,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(
            controller.bullet(slot).expect("bullet").state,
            BULLET_STATE_DESPAWNING
        );
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(
            controller.bullet(slot).expect("bullet").state,
            BULLET_STATE_UNUSED
        );
        assert_eq!(controller.draw_buckets, [None; 6]);

        controller.reset_projectiles();
        let mut child = default_descriptor();
        child.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_SPAWN_CHILD_PATTERN,
            allow_while_active: 0,
            int0: ((3u32 << 24) | (1u32 << 16) | (2u32 << 8) | 18) as i32,
            int1: 1,
            float0: 2.0,
            float1: 0.0,
        };
        child.transforms[1] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_NONE,
            allow_while_active: 0,
            float0: 0.5,
            float1: 0.1,
            int0: 1,
            int1: 0,
        };
        child.transform_flags = ADVANCE_TRANSFORM_SPAWN_CHILD_PATTERN;
        let parent_slot = controller.spawn_bullet_pattern_primary(
            &child,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(parent_slot, 0);
        let spawned = controller.bullet(1).expect("child bullet");
        assert_eq!(spawned.bullet_type, 1);
        assert_eq!(spawned.color, 2);
        assert_eq!(spawned.angle, 0.5);
        assert_eq!(spawned.speed, 2.0);
        assert_eq!(spawned.transform_index, 18);
        assert_eq!(spawned.state, BULLET_STATE_FIRED);
        let parent = controller.bullet(parent_slot).expect("parent");
        assert_eq!(parent.state, BULLET_STATE_FIRED);
        assert_eq!(parent.transform_index, 2);

        controller.reset_projectiles();
        let mut fading = child.clone();
        fading.transforms[0].int0 |= 0x8000_0000u32 as i32;
        let parent_slot = controller.spawn_bullet_pattern_primary(
            &fading,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let parent = controller.bullet(parent_slot).expect("fading parent");
        assert_eq!(parent.state, BULLET_STATE_DESPAWNING);
        assert_eq!(parent.transform_index, 3);
        assert_eq!(controller.bullet(1).expect("child bullet").state, BULLET_STATE_FIRED);
    }

    #[test]
    fn update_draw_only_side_flag_buckets_and_persistent_cull() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = make_players();
        let inputs = PlayerFrameInputs::default();

        let mut moving = default_descriptor();
        moving.position = Float3::new(10.0, 20.0, 0.0);
        moving.speed1 = 3.0;
        let slot0 = controller.spawn_bullet_pattern_primary(
            &moving,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        let slot1 = controller.spawn_bullet_pattern_primary(
            &moving,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!((slot0, slot1), (0, 1));

        gm.sides[0].flags = 1;
        let timer_before = controller.timer.current;
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(controller.active_total_count, 0);
        assert_eq!(controller.frame_counter, 0);
        assert_eq!(controller.timer.current, timer_before);
        let bullet0 = controller.bullet(0).expect("bullet");
        assert_eq!(bullet0.position.x, 10.0);
        assert_eq!(bullet0.next_in_draw_bucket, None);
        let bullet1 = controller.bullet(1).expect("bullet");
        assert_eq!(bullet1.next_in_draw_bucket, Some(0));
        // Both bullets map to template bucket 3 (height 16, default path).
        assert_eq!(controller.draw_buckets[3], Some(1));
        assert_eq!(controller.bullets[1].sprites.draw_bucket_index, 3);

        gm.sides[0].flags = 0;
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(controller.active_total_count, 2);
        assert_eq!(controller.active_primary_count, 2);
        assert_eq!(controller.active_secondary_count, 0);
        assert_eq!(controller.frame_counter, 1);
        assert_eq!(controller.timer.current, 1);
        assert_eq!(controller.bullet(0).expect("bullet").position.x, 13.0);
        assert_eq!(controller.bullet(1).expect("bullet").position.x, 13.0);
        assert_eq!(controller.bullet(0).expect("bullet").state_timer.current, 1);

        // Persistent offscreen flags cull after 0x80 offscreen frames.
        controller.reset_projectiles();
        controller.draw_buckets = [None; 6];
        let mut persist = default_descriptor();
        persist.position = Float3::new(200.0, 100.0, 0.0);
        persist.speed1 = 0.0;
        persist.transforms[0] = BulletTransformRecord {
            kind: ADVANCE_TRANSFORM_BOUNCE_ALL_EDGES,
            allow_while_active: 0,
            float0: 0.0,
            int0: 0x400,
            ..BulletTransformRecord::default()
        };
        persist.transform_flags = BULLET_TRANSFORM_BOUNCE_ALL_EDGES;
        let slot = controller.spawn_bullet_pattern_primary(
            &persist,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let bullet = controller.bullet(slot).expect("bullet");
        assert_eq!(bullet.offscreen_frames, 1);
        assert_eq!(bullet.state, BULLET_STATE_FIRED);
        for _ in 0..126 {
            assert_eq!(
                update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
                1
            );
        }
        assert_eq!(controller.bullet(slot).expect("bullet").state, BULLET_STATE_FIRED);
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(controller.bullet(slot).expect("bullet").state, BULLET_STATE_UNUSED);
    }

    #[test]
    fn update_spawn_animation_states_move_and_activate() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = make_players();
        let inputs = PlayerFrameInputs::default();
        for (flag, state, divisor) in [
            (BULLET_TRANSFORM_SPAWN_FAST, BULLET_STATE_SPAWNING_FAST, 2.0f32),
            (BULLET_TRANSFORM_SPAWN_NORMAL, BULLET_STATE_SPAWNING_NORMAL, 2.5),
            (BULLET_TRANSFORM_SPAWN_SLOW, BULLET_STATE_SPAWNING_SLOW, 3.0),
        ] {
            controller.reset_projectiles();
            let mut descriptor = default_descriptor();
            descriptor.position = Float3::new(10.0, 20.0, 0.0);
            descriptor.speed1 = 2.0;
            descriptor.transform_flags = flag;
            let slot = controller.spawn_bullet_pattern_primary(
                &descriptor,
                players[0].position,
                1.0,
                &mut anm,
                &mut rng,
            );
            let bullet = controller.bullet(slot).expect("bullet");
            assert_eq!(bullet.state, state);
            assert_close(bullet.position.x, 2.0);
            assert_close(bullet.position.y, 20.0);
            assert_eq!(
                update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
                1
            );
            let bullet = controller.bullet(slot).expect("bullet");
            assert_eq!(bullet.state, BULLET_STATE_FIRED);
            assert_close(bullet.position.x, 2.0 + 2.0 / divisor + 2.0);
            assert_eq!(bullet.state_timer.current, 1);
            assert_eq!(bullet.active_timer.current, 0);
        }
    }

    #[test]
    fn update_collision_graze_append_box_cancel_and_immunity() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = make_players();
        let inputs = PlayerFrameInputs::default();

        players[0].graze_bounds_min = Float3::new(-100.0, -100.0, -5.0);
        players[0].graze_bounds_max = Float3::new(100.0, 200.0, 5.0);
        let mut stationary = default_descriptor();
        stationary.position = Float3::new(0.0, 100.0, 0.0);
        let slot = controller.spawn_bullet_pattern_primary(
            &stationary,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(controller.bullet(slot).expect("bullet").is_grazed, 1);
        assert_eq!(controller.bullet(slot).expect("bullet").state, BULLET_STATE_FIRED);
        assert_eq!(players[0].collision_query.len(), 1);
        let record = players[0].collision_query[0];
        assert_eq!(record.position, Float3::new(0.0, 100.0, 0.1));
        assert_eq!(record.unknown2c, slot as i32);

        controller.reset_projectiles();
        players[0].collision_query.clear();
        let _ = players[0].create_circle_type1(Float3::new(0.0, 100.0, 0.0), 10.0, 0.0, 10, 0);
        let slot = controller.spawn_bullet_pattern_primary(
            &stationary,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(
            controller.bullet(slot).expect("bullet").state,
            BULLET_STATE_DESPAWNING
        );
        assert_eq!(players[0].collision_query.len(), 0);

        controller.reset_projectiles();
        let mut immune = stationary.clone();
        immune.transform_flags = BULLET_TRANSFORM_CANCEL_IMMUNE;
        let slot = controller.spawn_bullet_pattern_primary(
            &immune,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(controller.bullet(slot).expect("bullet").state, BULLET_STATE_FIRED);
        assert_eq!(players[0].collision_query.len(), 0);
    }

    #[test]
    fn laser_spawn_aim_update_states_records_and_alpha_fade() {
        let mut anm = AnmManager::new();
        anm.install_test_file(ETAMA_ANM_SLOT, synthetic_anm(|_| 32.0, 16.0));
        let mut rng = Rng::new(1);
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = make_players();
        let inputs = PlayerFrameInputs::default();
        let player_position = Float3::new(10.0, 120.0, 0.0);

        let mut laser_desc = default_descriptor();
        laser_desc.bullet_type = 2;
        laser_desc.color = 2;
        laser_desc.position = Float3::new(10.0, 20.0, 0.0);
        laser_desc.angle = 0.5;
        laser_desc.speed1 = 2.0;
        laser_desc.laser_start_offset = 0.0;
        laser_desc.laser_end_offset = 5.0;
        laser_desc.laser_start_length = 10.0;
        laser_desc.laser_width = 20.0;
        laser_desc.laser_start_time = 2;
        laser_desc.laser_duration = 1;
        laser_desc.laser_despawn_duration = 1;
        laser_desc.laser_hitbox_start_time = 1;
        laser_desc.laser_hitbox_end_delay = 1;
        laser_desc.aim_mode = 1;
        let slot = controller.spawn_laser_pattern(&laser_desc, player_position, &mut anm, &mut rng);
        assert_eq!(slot, 0);
        {
            let laser = &controller.lasers[0];
            assert_eq!(laser.in_use, 1);
            assert_eq!(laser.color, 2);
            assert_eq!(laser.position, laser_desc.position);
            assert_eq!(laser.angle, 0.5);
            assert_eq!(laser.flags, 0);
            assert_eq!(laser.state, 0);
            assert_eq!(laser.body_vm.active_sprite_index, 14);
            assert_eq!(laser.start_cap_vm.active_sprite_index, 147);
            assert_eq!(laser.start_cap_vm.flags & 0x30, 0x10);
            assert_eq!(laser.timer.current, 0);
            assert_eq!(laser.width, 20.0);
        }

        let mut aimed = laser_desc.clone();
        aimed.aim_mode = 0;
        let aimed_slot = controller.spawn_laser_pattern(&aimed, player_position, &mut anm, &mut rng);
        assert_eq!(aimed_slot, 1);
        assert_angle_close(controller.lasers[1].angle, 0.5 + PI / 2.0);
        controller.lasers[1].in_use = 0;

        let mut restored_desc = laser_desc.clone();
        restored_desc.laser_width = 20.0;
        controller.lasers[0] = Laser::default();
        restored_desc.position = laser_desc.position;
        restored_desc.aim_mode = 1;
        controller.lasers[0].in_use = 0;
        let _ = controller.spawn_laser_pattern(&restored_desc, player_position, &mut anm, &mut rng);
        assert_eq!(controller.lasers[0].width, 20.0);

        players[0].collision_query.clear();
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        {
            let laser = &controller.lasers[0];
            assert_eq!(laser.end_offset, 7.0);
            assert_eq!(laser.start_offset, 0.0);
            assert_close(laser.current_width, 1.2);
            assert_close(laser.body_vm.scale.x, 1.2 / 16.0);
            assert_close(laser.body_vm.scale.y, 7.0 / 32.0);
            assert_angle_close(laser.body_vm.rotation.z, FRAC_PI_2 + 0.5);
            assert_eq!(laser.timer.current, 1);
            assert_eq!(laser.state, 0);
        }
        assert_eq!(players[0].collision_query.len(), 0);

        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        {
            let laser = &controller.lasers[0];
            assert_eq!(laser.end_offset, 9.0);
            assert_close(laser.current_width, 10.0);
            assert_close(laser.body_vm.scale.x, 10.0 / 16.0);
            assert_eq!(laser.timer.current, 2);
            assert_eq!(laser.state, 0);
        }
        assert_eq!(players[0].collision_query.len(), 1);
        let record = players[0].collision_query[0];
        assert_close(record.position.x, 14.5);
        assert_close(record.half_size.x, 2.5);
        assert_close(record.half_size.y, 5.0);
        assert_eq!(record.angle, 0.5);

        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        {
            let laser = &controller.lasers[0];
            assert_eq!(laser.end_offset, 11.0);
            assert_eq!(laser.start_offset, 1.0);
            assert_close(laser.current_width, 20.0);
            assert_eq!(laser.state, 1);
            assert_eq!(laser.timer.current, 1);
        }
        // State 0 hitbox record plus the state-1 fallthrough record.
        assert_eq!(players[0].collision_query.len(), 3);

        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        {
            let laser = &controller.lasers[0];
            assert_eq!(laser.end_offset, 13.0);
            assert_eq!(laser.start_offset, 3.0);
            assert_eq!(laser.state, 2);
            assert_eq!(laser.timer.current, 1);
            assert_eq!(laser.in_use, 1);
        }
        // State-1 record plus state-2 hitboxEndDelay record.
        assert_eq!(players[0].collision_query.len(), 5);
        let record = players[0].collision_query[3];
        assert_close(record.position.x, 18.0);

        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        let laser = &controller.lasers[0];
        assert_eq!(laser.in_use, 0);
        assert_eq!(laser.state, 2);
        assert_eq!(laser.timer.current, 1);
        assert_close(laser.body_vm.scale.x, 0.0);
        assert_eq!(players[0].collision_query.len(), 5);

        // Bit-0 fade uses startTime alpha in both startup and despawn states.
        controller.reset_projectiles();
        controller.events.clear();
        let mut fade = laser_desc.clone();
        fade.transform_flags = 1;
        fade.laser_start_time = 2;
        fade.laser_duration = 1;
        fade.laser_despawn_duration = 2;
        fade.laser_hitbox_start_time = 100;
        fade.laser_hitbox_end_delay = 0;
        fade.speed1 = 0.0;
        fade.laser_end_offset = 5.0;
        fade.laser_start_length = 10.0;
        let _ = controller.spawn_laser_pattern(&fade, player_position, &mut anm, &mut rng);
        assert_eq!(controller.lasers[0].flags & 1, 1);
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(controller.lasers[0].body_vm.color1, [0, 0, 0, 0]);
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(controller.lasers[0].body_vm.color1, [0, 0, 0, 127]);
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );
        assert_eq!(controller.lasers[0].state, 1);
        assert_eq!(controller.lasers[0].body_vm.color1, [0, 0, 0, 255]);
    }

    #[test]
    fn draw_prepares_laser_caps_and_bullet_vms() {
        let (mut anm, mut rng) = test_anm_and_manager();
        let mut controller = EtamaController::new(0);
        assert_eq!(controller.added_callback(&mut anm, &mut rng), 0);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = make_players();
        let inputs = PlayerFrameInputs::default();

        let mut bullet_desc = default_descriptor();
        bullet_desc.position = Float3::new(10.0, 20.0, 0.0);
        let slot = controller.spawn_bullet_pattern_primary(
            &bullet_desc,
            players[0].position,
            1.0,
            &mut anm,
            &mut rng,
        );
        controller.bullet_mut(slot).expect("bullet").sprites.bullet_vm.color1 =
            [10, 20, 30, 100];
        assert_eq!(
            update_controller(&mut controller, &mut gm, &mut players, &mut rng, &inputs, &mut anm),
            1
        );

        let mut laser_desc = default_descriptor();
        laser_desc.bullet_type = 2;
        laser_desc.color = 0;
        laser_desc.position = Float3::new(30.0, 40.0, 0.0);
        laser_desc.angle = 0.0;
        laser_desc.speed1 = 0.0;
        laser_desc.laser_start_offset = 0.0;
        laser_desc.laser_end_offset = 8.0;
        laser_desc.laser_start_length = 8.0;
        laser_desc.laser_width = 20.0;
        laser_desc.laser_start_time = 0;
        laser_desc.laser_hitbox_start_time = 100;
        laser_desc.laser_duration = 100;
        laser_desc.laser_despawn_duration = 100;
        laser_desc.aim_mode = 1;
        let laser_slot =
            controller.spawn_laser_pattern(&laser_desc, players[0].position, &mut anm, &mut rng);
        assert_eq!(laser_slot, 0);

        let mut rec = Recorder::new();
        controller.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);

        let bullet_vm = &controller.bullet(slot).expect("bullet").sprites.bullet_vm;
        assert_close(bullet_vm.pos.x, 10.0 - gm.coordinate_offset_x);
        assert_close(bullet_vm.pos.y, 20.0 - gm.coordinate_offset_y);
        assert_close(bullet_vm.pos.z, 0.05);
        assert_eq!(bullet_vm.color1, [255, 255, 255, 100]);

        let laser = &controller.lasers[0];
        assert_eq!(laser.color, -1);
        assert_close(
            laser.body_vm.pos.x,
            (8.0 / 2.0) + 30.0 - gm.coordinate_offset_x,
        );
        assert_close(laser.body_vm.pos.y, 40.0 - gm.coordinate_offset_y);
        assert_close(laser.body_vm.pos.z, 0.07);
        assert_close(laser.start_cap_vm.pos.x, 30.0 - gm.coordinate_offset_x);
        assert_close(laser.start_cap_vm.pos.y, 40.0 - gm.coordinate_offset_y);
        assert_close(laser.start_cap_vm.pos.z, 0.05);
        assert_eq!(laser.start_cap_vm.flags & (1 << 6), 1 << 6);
        assert_eq!(laser.start_cap_vm.color1[3], 255);
        assert_close(laser.start_cap_vm.scale.x, 2.0);
        assert_close(laser.start_cap_vm.scale.y, 2.0);
    }
}
