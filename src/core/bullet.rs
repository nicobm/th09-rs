//! Enemy bullet/laser descriptor and runtime state shared by ECL bullet
//! opcodes, Enemy post-ECL updates and the future EtamaController.

use crate::core::ecl_runtime::angle_to_player;
use crate::core::timer::ZunTimer;
use crate::core::types::Float3;

pub const BULLET_TRANSFORM_CAPACITY: usize = 18;
pub const LASER_SLOT_CAPACITY: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BulletTransformRecord {
    pub float0: f32,
    pub float1: f32,
    pub int0: i32,
    pub int1: i32,
    pub kind: u32,
    pub allow_while_active: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BulletSpawnDescriptor {
    pub bullet_type: i16,
    pub color: i16,
    pub position: Float3,
    pub angle: f32,
    pub angle_step: f32,
    pub speed1: f32,
    pub speed2: f32,
    pub transforms: [BulletTransformRecord; BULLET_TRANSFORM_CAPACITY],
    pub laser_start_offset: f32,
    pub laser_end_offset: f32,
    pub laser_start_length: f32,
    pub laser_width: f32,
    pub laser_start_time: i32,
    pub laser_duration: i32,
    pub laser_despawn_duration: i32,
    pub laser_hitbox_start_time: i32,
    pub laser_hitbox_end_delay: i32,
    pub count1: i16,
    pub count2: i16,
    pub aim_mode: u16,
    pub unknown_1fa: u16,
    pub transform_flags: u32,
    pub spawn_sound: i32,
    pub transform_sound: i32,
    pub transform_start_index: i32,
    pub extra_attribute: u8,
}

impl Default for BulletSpawnDescriptor {
    fn default() -> Self {
        Self {
            bullet_type: 0,
            color: 0,
            position: Float3::default(),
            angle: 0.0,
            angle_step: 0.0,
            speed1: 0.0,
            speed2: 0.0,
            transforms: [BulletTransformRecord::default(); BULLET_TRANSFORM_CAPACITY],
            laser_start_offset: 0.0,
            laser_end_offset: 0.0,
            laser_start_length: 0.0,
            laser_width: 0.0,
            laser_start_time: 0,
            laser_duration: 0,
            laser_despawn_duration: 0,
            laser_hitbox_start_time: 0,
            laser_hitbox_end_delay: 0,
            count1: 0,
            count2: 0,
            aim_mode: 0,
            unknown_1fa: 0,
            transform_flags: 0,
            spawn_sound: 0,
            transform_sound: 0,
            transform_start_index: 0,
            extra_attribute: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Laser {
    pub position: Float3,
    pub angle: f32,
    pub start_offset: f32,
    pub end_offset: f32,
    pub start_length: f32,
    pub width: f32,
    pub current_width: f32,
    pub speed: f32,
    pub start_time: i32,
    pub hitbox_start_time: i32,
    pub duration: i32,
    pub despawn_duration: i32,
    pub hitbox_end_delay: i32,
    pub in_use: i32,
    pub timer: ZunTimer,
    pub flags: u16,
    pub color: i16,
    pub state: u8,
    pub hide_cap_during_startup: u8,
}

impl Default for Laser {
    fn default() -> Self {
        Self {
            position: Float3::default(),
            angle: 0.0,
            start_offset: 0.0,
            end_offset: 0.0,
            start_length: 0.0,
            width: 0.0,
            current_width: 0.0,
            speed: 0.0,
            start_time: 0,
            hitbox_start_time: 0,
            duration: 0,
            despawn_duration: 0,
            hitbox_end_delay: 0,
            in_use: 0,
            timer: ZunTimer::default(),
            flags: 0,
            color: 0,
            state: 0,
            hide_cap_during_startup: 0,
        }
    }
}

impl Laser {
    /// Initial laser state produced by `EtamaController::SpawnLaserPattern`.
    pub fn from_descriptor(descriptor: &BulletSpawnDescriptor, player_position: Float3) -> Self {
        let mut angle = descriptor.angle;
        if descriptor.aim_mode == 0 {
            angle += angle_to_player(player_position, descriptor.position);
        }
        Self {
            position: descriptor.position,
            angle,
            start_offset: descriptor.laser_start_offset,
            end_offset: descriptor.laser_end_offset,
            start_length: descriptor.laser_start_length,
            width: descriptor.laser_width,
            current_width: 0.0,
            speed: descriptor.speed1,
            start_time: descriptor.laser_start_time,
            hitbox_start_time: descriptor.laser_hitbox_start_time,
            duration: descriptor.laser_duration,
            despawn_duration: descriptor.laser_despawn_duration,
            hitbox_end_delay: descriptor.laser_hitbox_end_delay,
            in_use: 1,
            timer: ZunTimer::default(),
            flags: descriptor.transform_flags as u16,
            color: descriptor.color,
            state: u8::from(descriptor.laser_start_time == 0),
            hide_cap_during_startup: 0,
        }
    }
}

/// Side-effect requests emitted by ECL bullet/laser opcodes for the future
/// EtamaController/EnemyManager runtime.
#[derive(Clone, Debug, PartialEq)]
pub enum EclBulletEvent {
    SpawnBulletPattern {
        descriptor: BulletSpawnDescriptor,
    },
    SpawnBulletPatternPrimary {
        descriptor: BulletSpawnDescriptor,
    },
    SpawnLaserPattern {
        slot_index: i32,
        descriptor: BulletSpawnDescriptor,
    },
    ClearBulletsForTransition,
    SetManagerProtocolValue(i32),
}
