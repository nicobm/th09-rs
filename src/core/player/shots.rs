//! Player shot pool, SHT spawn/update callbacks and shot initialization.

use super::{
    EffectPool, PlayerEvent, PlayerState, PlayerVmTarget, PLAYER_SHOT_COUNT,
    PLAYER_SHOT_SPAWN_EFFECT,
};
use crate::core::sprite::AnmVm;
use crate::core::gamemanager::GameManagerState;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float3, wrap_add};
use crate::formats::sht::ShtDescriptor;

pub const SHOT_TRAIL_COUNT: usize = 32;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerShot {
    pub vm: AnmVm,
    pub position: Float3,
    pub trail_vectors: [Float3; SHOT_TRAIL_COUNT],
    pub hitbox: Float3,
    pub velocity: Float3,
    pub auxiliary: f32,
    pub speed: f32,
    pub angle: f32,
    pub timer: ZunTimer,
    pub damage: i16,
    pub state: i16,
    pub shot_type: i16,
    pub source_option: i16,
    pub trail_segment_count: i16,
    pub animation_index: i16,
    pub tint_flag: u8,
    pub mode: i16,
    pub flag: u8,
    pub update_callback: u32,
    pub draw_callback: u32,
    pub collision_callback: u32,
    pub descriptor: Option<ShtDescriptor>,
}


impl PlayerShot {
    pub fn reset_inactive(&mut self) {
        self.state = 0;
    }
}

impl PlayerState {
    /// `Player::InitializeShot`.
    pub fn initialize_shot(&mut self, shot_index: usize, entry: &ShtDescriptor) {
        if shot_index >= PLAYER_SHOT_COUNT {
            return;
        }
        let base_position = if entry.source_option_index == 0 {
            self.position
        } else if (1..=4).contains(&entry.source_option_index) {
            self.options[(entry.source_option_index - 1) as usize].position
        } else {
            self.position
        };
        let position = Float3::new(
            base_position.x + entry.position_offset_x,
            base_position.y + entry.position_offset_y,
            0.495,
        );
        let velocity = Float3::new(
            libm::cosf(entry.angle) * entry.speed,
            libm::sinf(entry.angle) * entry.speed,
            0.0,
        );
        {
            let shot = &mut self.shots[shot_index];
            shot.position = position;
            shot.hitbox = Float3::new(entry.hitbox_x, entry.hitbox_y, 1.0);
            shot.angle = entry.angle;
            shot.speed = entry.speed;
            shot.velocity.x = velocity.x;
            shot.velocity.y = velocity.y;
            shot.timer.set_current(0);
            shot.mode = 0;
            shot.shot_type = entry.shot_type;
            shot.damage = entry.damage;
            shot.animation_index = entry.animation_index;
            shot.tint_flag = 0;
        }
        if entry.sound_index >= 0 {
            let x = self.position.x;
            self.events.push(PlayerEvent::PlayPositionedSound {
                id: i32::from(entry.sound_index),
                x,
            });
        }
        self.events.push(PlayerEvent::SetAndExecuteScript {
            target: PlayerVmTarget::Shot(shot_index),
            side: self.side_index,
            script: i32::from(entry.animation_index) + 5,
        });
    }

    fn dispatch_spawn_callback(
        &mut self,
        shot_index: usize,
        value: i32,
        entry: &ShtDescriptor,
    ) -> bool {
        match entry.callbacks.spawn {
            1 => {
                if value != i32::from(entry.fire_interval) {
                    return false;
                }
                self.transition_state.timer00.set_current(30);
                self.transition_state.shot = Some(shot_index);
                if let Some(shot) = self.shots.get_mut(shot_index) {
                    shot.source_option = entry.source_option_index;
                    shot.velocity.z = entry.position_offset_x;
                    shot.auxiliary = entry.position_offset_y;
                    shot.trail_segment_count = 15;
                }
                self.initialize_shot(shot_index, entry);
                if let Some(shot) = self.shots.get_mut(shot_index) {
                    shot.shot_type = 2;
                    for trail in &mut shot.trail_vectors {
                        trail.x = -999.0;
                    }
                    shot.position.x = -999.0;
                }
                true
            }
            2 => {
                if value != i32::from(entry.fire_interval) {
                    return false;
                }
                self.initialize_shot(shot_index, entry);
                if let Some(shot) = self.shots.get_mut(shot_index) {
                    shot.velocity.x = 0.0;
                    shot.velocity.y = 0.0;
                    shot.angle = entry.angle;
                }
                true
            }
            3 => {
                if value != i32::from(entry.fire_interval) {
                    return false;
                }
                self.initialize_shot(shot_index, entry);
                if let Some(shot) = self.shots.get_mut(shot_index) {
                    shot.velocity.x = 0.0;
                    shot.velocity.y = -24.0;
                }
                self.movement.speed_multiplier1 = 0.5;
                self.movement.speed_multiplier0 = 0.5;
                true
            }
            4 => {
                if value == i32::from(entry.fire_interval) {
                    self.events.push(PlayerEvent::SpawnFixedEffect {
                        pool: EffectPool::Side(self.side_index),
                        id: PLAYER_SHOT_SPAWN_EFFECT,
                        position: self.position,
                        slot_index: 5,
                        color: u32::MAX,
                    });
                }
                false
            }
            5 => {
                let inactive = !self.fixed_slot_active.get(5).copied().unwrap_or(false);
                if inactive && value == i32::from(entry.fire_interval) {
                    self.initialize_shot(shot_index, entry);
                    true
                } else {
                    false
                }
            }
            6 => {
                if value != i32::from(entry.fire_interval) {
                    return false;
                }
                self.initialize_shot(shot_index, entry);
                let slot_position = self
                    .fixed_slot_positions
                    .get(5)
                    .copied()
                    .unwrap_or_default();
                if let Some(shot) = self.shots.get_mut(shot_index) {
                    shot.position = slot_position;
                    shot.angle = -std::f32::consts::FRAC_PI_2;
                    shot.velocity.x = 0.0;
                    shot.velocity.y = -entry.speed;
                }
                true
            }
            7 => {
                if value != i32::from(entry.fire_interval) {
                    return false;
                }
                let mut angle = self.angle_from_player_to_point(Float3::new(
                    self.tracking.tracked_x,
                    self.tracking.tracked_y,
                    0.0,
                )) + entry.angle;
                if self.tracking.tracked_x < -144.0 {
                    angle = -std::f32::consts::FRAC_PI_2;
                }
                self.initialize_shot(shot_index, entry);
                if let Some(shot) = self.shots.get_mut(shot_index) {
                    shot.velocity.x = libm::cosf(angle) * entry.speed;
                    shot.velocity.y = libm::sinf(angle) * entry.speed;
                    shot.angle = angle;
                }
                true
            }
            _ => {
                if value != i32::from(entry.fire_interval) {
                    return false;
                }
                self.initialize_shot(shot_index, entry);
                true
            }
        }
    }

    /// `Player::SpawnShots`.
    pub fn spawn_shots(&mut self, value: i32, power_level: i32) {
        let level = usize::try_from(power_level).ok();
        let entries = self
            .primary_sht
            .as_ref()
            .and_then(|sht| level.and_then(|level| sht.level_descriptors(level)))
            .map(|slice| slice.to_vec());
        let Some(entries) = entries else {
            return;
        };
        let mut descriptor_index = 0usize;
        for shot_index in 0..PLAYER_SHOT_COUNT {
            if self.shots[shot_index].state != 0 {
                continue;
            }
            loop {
                let Some(entry) = entries.get(descriptor_index) else {
                    return;
                };
                if entry.is_terminator() {
                    return;
                }
                let result = self.dispatch_spawn_callback(shot_index, value, entry);
                if result {
                    let shot = &mut self.shots[shot_index];
                    shot.vm.flags |= 0x2000;
                    shot.state = 1;
                    shot.descriptor = Some(*entry);
                    shot.update_callback = entry.callbacks.update;
                    shot.draw_callback = entry.callbacks.draw;
                    shot.collision_callback = entry.callbacks.collision;
                }
                descriptor_index += 1;
                let Some(next) = entries.get(descriptor_index) else {
                    return;
                };
                if next.is_terminator() {
                    return;
                }
                if !result {
                    continue;
                }
                break;
            }
        }
    }

    fn run_update_callback(
        &mut self,
        shot_index: usize,
        shot: &mut PlayerShot,
        framerate_multiplier: f32,
        volatile_flags: u32,
    ) -> bool {
        match shot.update_callback {
            1 => {
                if shot.state == 1 && shot.timer.current >= 40 && shot.timer.has_ticked() {
                    let tracking = self.tracking;
                    if tracking.tracked_x > -900.0 {
                        let mut x_delta = tracking.tracked_x - shot.position.x;
                        let mut y_delta = tracking.tracked_y - shot.position.y;
                        let mut magnitude = libm::sqrtf(x_delta * x_delta + y_delta * y_delta)
                            / (shot.speed * 0.25);
                        if magnitude < 1.0 {
                            magnitude = 1.0;
                        }
                        x_delta = x_delta / magnitude + shot.velocity.x;
                        y_delta = y_delta / magnitude + shot.velocity.y;
                        magnitude = libm::sqrtf(x_delta * x_delta + y_delta * y_delta);
                        shot.speed = if magnitude > 10.0 { 10.0 } else { magnitude };
                        if shot.speed < 1.0 {
                            shot.speed = 1.0;
                        }
                        shot.velocity.x = x_delta * shot.speed / magnitude;
                        shot.velocity.y = y_delta * shot.speed / magnitude;
                    } else if shot.speed < 10.0 {
                        shot.speed += 0.333_333_34;
                        let x_delta = shot.velocity.x;
                        let y_delta = shot.velocity.y;
                        let magnitude =
                            libm::sqrtf(x_delta * x_delta + y_delta * y_delta);
                        shot.velocity.x = x_delta * shot.speed / magnitude;
                        shot.velocity.y = y_delta * shot.speed / magnitude;
                    }
                }
                shot.angle = vector_angle(shot.velocity.y, shot.velocity.x);
                false
            }
            2 => {
                if self.transition_state.timer00.current <= 0 {
                    self.transition_state.timer00.set_current(0);
                    self.transition_state.shot = None;
                    shot.state = 0;
                    return true;
                }
                let velocity_z = shot.velocity.z;
                shot.position = self.position;
                let new_x = velocity_z + shot.position.x;
                shot.position.z = 0.44;
                shot.position.x = new_x;
                shot.hitbox.y = shot.position.y;
                shot.vm.scale.y = shot.position.y * (1.0 / 14.0);
                shot.position.y *= 0.5;
                for trail_index in (1..SHOT_TRAIL_COUNT).rev() {
                    shot.trail_vectors[trail_index] =
                        shot.trail_vectors[trail_index - 1];
                    shot.trail_vectors[trail_index].y -= 1.0;
                }
                let count = usize::try_from(shot.trail_segment_count).unwrap_or(0);
                for trail_index in 0..count {
                    let point_index = trail_index.saturating_mul(2);
                    if let Some(point) = shot.trail_vectors.get(point_index).copied()
                        && point.x >= -900.0
                    {
                        self.create_rect_type4(point, 4.0, 448.0, 1, 1, 0);
                    }
                }
                shot.trail_vectors[0] = shot.position;
                self.transition_state
                    .timer00
                    .decrement_i(1, framerate_multiplier, volatile_flags);
                let _ = shot_index;
                false
            }
            3 => {
                if shot.state == 1 && shot.timer.current == 30 {
                    let tracking = self.tracking;
                    let mut angle;
                    if tracking.tracked_x >= -144.0 {
                        let x_delta = tracking.tracked_x - shot.position.x;
                        let y_delta = tracking.tracked_y - shot.position.y;
                        if y_delta == 0.0 && x_delta == 0.0 {
                            angle = shot.angle + std::f32::consts::FRAC_PI_2;
                        } else {
                            angle = vector_angle(y_delta, x_delta) + shot.angle;
                        }
                    } else {
                        angle = -std::f32::consts::FRAC_PI_2;
                    }
                    angle = wrap_add(angle, 0.0);
                    shot.velocity.x = libm::cosf(angle) * shot.speed;
                    shot.velocity.y = libm::sinf(angle) * shot.speed;
                    shot.angle = angle;
                }
                false
            }
            4 => {
                shot.position = self.position;
                let velocity_y = shot.velocity.y;
                shot.position.y += velocity_y;
                shot.velocity.y -= 1.0;
                if shot.timer.current >= 15 {
                    self.movement.speed_multiplier1 = 1.0;
                    self.movement.speed_multiplier0 = 1.0;
                }
                if shot.state == 1 {
                    let width = shot.timer.current as f32 + 80.0;
                    let mut center = shot.position;
                    center.y -= 16.0;
                    center.x -= (width - 96.0) * 0.5;
                    self.create_rect_type0(center, width, 40.0, 15, 0, 0);
                    self.create_rect_type1(center, width, 30.0, 0, 0);
                }
                false
            }
            5 => {
                if shot.mode == 1 {
                    shot.velocity.x = 0.0;
                    shot.velocity.y = 0.0;
                    if shot.timer.current >= 90 {
                        shot.state = 0;
                    }
                }
                shot.flag = 1;
                false
            }
            6 => {
                let angle = wrap_add(shot.angle, 0.078_539_82);
                shot.angle = angle;
                let speed = shot.speed * 0.96;
                shot.speed = speed;
                shot.velocity.x = libm::cosf(angle) * speed;
                shot.velocity.y = libm::sinf(angle) * speed;
                false
            }
            7 => {
                let angle = wrap_add(shot.angle, -0.078_539_82);
                shot.angle = angle;
                let speed = shot.speed * 0.96;
                shot.speed = speed;
                shot.velocity.x = libm::cosf(angle) * speed;
                shot.velocity.y = libm::sinf(angle) * speed;
                false
            }
            _ => false,
        }
    }

    /// `Player::UpdateShots`.
    pub fn update_shots(
        &mut self,
        game_manager: &GameManagerState,
        framerate_multiplier: f32,
        volatile_flags: u32,
    ) {
        let mut shot_index = 0usize;
        while shot_index < PLAYER_SHOT_COUNT {
            if self.shots[shot_index].state == 0 {
                shot_index += 1;
                continue;
            }
            let mut shot = std::mem::take(&mut self.shots[shot_index]);
            if shot.update_callback != 0 {
                let finished = self.run_update_callback(
                    shot_index,
                    &mut shot,
                    framerate_multiplier,
                    volatile_flags,
                );
                if finished {
                    shot.state = 0;
                    self.shots[shot_index] = shot;
                    shot_index += 1;
                    continue;
                }
            }
            shot.position.x += framerate_multiplier * shot.velocity.x;
            shot.position.y += framerate_multiplier * shot.velocity.y;
            if shot.shot_type != 2 {
                let (width, height) = shot
                    .vm
                    .loaded_sprite
                    .map(|sprite| (sprite.width_px, sprite.height_px))
                    .unwrap_or((0.0, 0.0));
                if !game_manager.is_within_playfield(
                    shot.position.x,
                    shot.position.y,
                    width,
                    height,
                ) {
                    shot.state = 0;
                }
            }
            self.events.push(PlayerEvent::ExecuteScript {
                target: PlayerVmTarget::Shot(shot_index),
                side: self.side_index,
            });
            shot.timer.tick(framerate_multiplier);
            self.shots[shot_index] = shot;
            shot_index += 1;
        }
    }

    /// Prepare shot VM draw transforms/colors for active shot state 1 or 2.
    pub fn prepare_active_shot_draw(
        &mut self,
        game_manager: &GameManagerState,
        render_origin: super::PlayerRenderOrigin,
        hit_layer: bool,
    ) {
        let target_state: i16 = if hit_layer { 2 } else { 1 };
        let z = if hit_layer { 0.2 } else { 0.4 };
        let mut shot_index = 0usize;
        while shot_index < PLAYER_SHOT_COUNT {
            if self.shots[shot_index].state == target_state {
                let angle = self.shots[shot_index].angle;
            let mut shot = std::mem::take(&mut self.shots[shot_index]);
            if shot.vm.vm_type != 0 {
                shot.vm.rotation.z = angle;
                shot.vm.flags |= 4;
            }
            let popup_x = render_origin.x as f32
                + shot.position.x
                - game_manager.coordinate_offset_x;
            let popup_y = render_origin.y as f32
                + shot.position.y
                - game_manager.coordinate_offset_y;
            shot.vm.pos = Float3::new(popup_x, popup_y, z);
            if shot.tint_flag != 0 {
                shot.vm.color1[2] = 0xFF;
                shot.vm.color1[1] = 0x40;
                shot.vm.color1[0] = 0x40;
            }
            if shot.draw_callback == 1 {
                let alpha = shot.vm.color1[3];
                let count = usize::try_from(shot.trail_segment_count).unwrap_or(0);
                let total = count.saturating_mul(2);
                let mut alpha_accumulator = 0i32;
                for index in 0..total {
                    let Some(point) = shot.trail_vectors.get(index).copied() else {
                        break;
                    };
                    if point.x.to_bits() == 0xC479_C000 {
                        break;
                    }
                    let popup_x = render_origin.x as f32
                        + point.x
                        - game_manager.coordinate_offset_x;
                    let popup_y = render_origin.y as f32
                        + point.y
                        - game_manager.coordinate_offset_y;
                    shot.vm.pos = Float3::new(popup_x, popup_y, 0.0);
                    let denominator = total.max(1) as i32;
                    shot.vm.color1[3] =
                        alpha.wrapping_sub((alpha_accumulator / denominator) as u8);
                    alpha_accumulator += i32::from(alpha);
                }
                shot.vm.color1[3] = alpha;
            } else if shot.draw_callback == 2 {
                let saved_red = shot.vm.color1[2];
                let saved_green = shot.vm.color1[1];
                let saved_blue = shot.vm.color1[0];
                let saved_alpha = shot.vm.color1[3];
                let mut alpha_accumulator = 0i32;
                let mut green_accumulator = 0i32;
                let mut red_accumulator = 0i32;
                for index in 0..4usize {
                    let Some(point) = shot.trail_vectors.get(index).copied() else {
                        break;
                    };
                    if point.x.to_bits() == 0xC479_C000 {
                        break;
                    }
                    let progress = index as f32 * 0.333_333_34;
                    shot.vm.color1[2] = (red_accumulator / 4 + 63) as u8;
                    shot.vm.scale.x = 3.0 - progress;
                    shot.vm.color1[1] = (green_accumulator / 4 + 63) as u8;
                    shot.vm.scale.y = 4.0 - progress;
                    shot.vm.color1[3] = (alpha_accumulator / 4 + 63) as u8;
                    red_accumulator += i32::from(saved_red);
                    green_accumulator += i32::from(saved_green);
                    alpha_accumulator += i32::from(saved_alpha);
                }
                shot.vm.color1[2] = saved_red;
                shot.vm.color1[1] = saved_green;
                shot.vm.color1[0] = saved_blue;
                shot.vm.color1[3] = saved_alpha;
            }
                self.shots[shot_index] = shot;
            }
            shot_index += 1;
        }
    }
}

fn vector_angle(y: f32, x: f32) -> f32 {
    crate::core::unsorted::fmath::atan2_f(y, x)
}
