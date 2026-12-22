//! Player collision regions, collision query records and hitbox helpers.

use super::{
    EffectPool, PlayerEvent, PlayerState, PlayerVmTarget, PLAYER_DAMAGE_RING_EFFECT,
    SOUND_LASER_0,
};
use crate::core::unsorted::types::{Float3, PI};

pub const PLAYER_COLLISION_REGION_COUNT: usize = 512;
pub const PLAYER_COLLISION_QUERY_CAPACITY: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CollisionRegion {
    pub center_x: f32,
    pub center_y: f32,
    pub radius: f32,
    pub radius_growth: f32,
    pub half_width: f32,
    pub half_height: f32,
    pub width_growth: f32,
    pub height_growth: f32,
    pub angle: f32,
    pub lifetime: i32,
    pub value28: i32,
    pub hit_count2c: i32,
    pub hit_cap30: i32,
    pub interval34: i32,
    pub kind38: i32,
    pub active3c: u8,
    pub collision_delay40: i32,
}

impl Default for CollisionRegion {
    fn default() -> Self {
        let mut region = Self {
            center_x: 0.0,
            center_y: 0.0,
            radius: 0.0,
            radius_growth: 0.0,
            half_width: 0.0,
            half_height: 0.0,
            width_growth: 0.0,
            height_growth: 0.0,
            angle: 0.0,
            lifetime: 0,
            value28: 0,
            hit_count2c: 0,
            hit_cap30: 0,
            interval34: 1,
            kind38: 0,
            active3c: 0,
            collision_delay40: 0,
        };
        region.reset();
        region
    }
}

impl CollisionRegion {
    /// `PlayerCollisionRegionCreateRegionView::Reset`.
    pub fn reset(&mut self) {
        *self = Self {
            center_x: 0.0,
            center_y: 0.0,
            radius: 0.0,
            radius_growth: 0.0,
            half_width: 0.0,
            half_height: 0.0,
            width_growth: 0.0,
            height_growth: 0.0,
            angle: 0.0,
            lifetime: 0,
            value28: 0,
            hit_count2c: 0,
            hit_cap30: 0,
            interval34: 1,
            kind38: 0,
            active3c: 0,
            collision_delay40: 0,
        };
    }

    pub fn deactivate(&mut self) {
        self.active3c = 0;
    }

    pub const fn bottom_y(&self) -> f32 {
        self.center_y + self.half_height
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollisionRegionId {
    Pool(usize),
    Sentinel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionQueryRecord {
    pub position: Float3,
    pub origin: Float3,
    pub half_size: Float3,
    pub radius: f32,
    pub angle: f32,
    pub unknown2c: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BulletCancelPayload {
    pub bullet_speed: f32,
    pub bullet_type: i16,
    pub color: i16,
    pub side: i32,
    pub extra_attribute: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BulletCollisionInfo {
    pub bullet_type: i16,
    pub color: i16,
    pub speed: f32,
    pub controller_side_index: usize,
    pub extra_attribute: u8,
}

pub fn rotate_player_collision_vector(point: Float3, angle: f32) -> Float3 {
    let sin_out = libm::sinf(angle);
    let cos_out = libm::cosf(angle);
    let x = cos_out * point.x - sin_out * point.y;
    let rotated_y = cos_out * point.y;
    let y = rotated_y + sin_out * point.x;
    Float3::new(x, y, 0.0)
}

impl PlayerState {
    pub(super) fn region_snapshot(&self, id: CollisionRegionId) -> &CollisionRegion {
        match id {
            CollisionRegionId::Pool(index) => &self.collision_regions[index],
            CollisionRegionId::Sentinel => &self.collision_region_sentinel,
        }
    }

    pub(super) fn region_snapshot_mut(&mut self, id: CollisionRegionId) -> &mut CollisionRegion {
        match id {
            CollisionRegionId::Pool(index) => &mut self.collision_regions[index],
            CollisionRegionId::Sentinel => &mut self.collision_region_sentinel,
        }
    }

    /// `Player::AllocateCollisionRegion`.
    pub fn allocate_collision_region(
        &mut self,
        center: Float3,
        lifetime: i32,
        delay: i32,
    ) -> CollisionRegionId {
        if self.released_regions.len() <= 1 {
            self.collision_region_sentinel.reset();
            self.collision_region_sentinel.active3c = 1;
            self.collision_region_sentinel.center_x = center.x;
            self.collision_region_sentinel.center_y = center.y;
            self.collision_region_sentinel.lifetime = lifetime;
            self.collision_region_sentinel.collision_delay40 = delay;
            CollisionRegionId::Sentinel
        } else if let Some(index) = self.released_regions.pop() {
            if let Some(region) = self.collision_regions.get_mut(index) {
                region.reset();
                region.active3c = 1;
                region.center_x = center.x;
                region.center_y = center.y;
                region.lifetime = lifetime;
                region.collision_delay40 = delay;
            }
            let id = CollisionRegionId::Pool(index);
            if self.active_regions.len() < PLAYER_COLLISION_REGION_COUNT + 2 {
                self.active_regions.push(id);
            }
            id
        } else {
            CollisionRegionId::Sentinel
        }
    }

    /// `Player::CreateRectType1`.
    pub fn create_rect_type1(
        &mut self,
        center: Float3,
        width: f32,
        height: f32,
        lifetime: i32,
        delay: i32,
    ) -> CollisionRegionId {
        let id = self.allocate_collision_region(center, lifetime, delay);
        {
            let region = self.region_snapshot_mut(id);
            region.half_width = width * 0.5;
            region.half_height = height * 0.5;
            region.kind38 = 1;
        }
        id
    }

    /// `Player::CreateCircleType1`.
    pub fn create_circle_type1(
        &mut self,
        center: Float3,
        radius: f32,
        radius_growth: f32,
        lifetime: i32,
        delay: i32,
    ) -> CollisionRegionId {
        let id = self.allocate_collision_region(center, lifetime, delay);
        {
            let region = self.region_snapshot_mut(id);
            region.radius = radius;
            region.radius_growth = radius_growth;
            region.kind38 = 1;
        }
        id
    }

    /// `Player::CreateRectType0`.
    pub fn create_rect_type0(
        &mut self,
        center: Float3,
        width: f32,
        height: f32,
        value: i32,
        lifetime: i32,
        delay: i32,
    ) -> CollisionRegionId {
        let id = self.allocate_collision_region(center, lifetime, delay);
        {
            let region = self.region_snapshot_mut(id);
            region.value28 = value;
            region.kind38 = 0;
            region.half_width = width * 0.5;
            region.half_height = height * 0.5;
        }
        id
    }

    /// `Player::CreateCircleType0`.
    pub fn create_circle_type0(
        &mut self,
        center: Float3,
        radius: f32,
        radius_growth: f32,
        value: i32,
        lifetime: i32,
        delay: i32,
    ) -> CollisionRegionId {
        let id = self.allocate_collision_region(center, lifetime, delay);
        {
            let region = self.region_snapshot_mut(id);
            region.radius = radius;
            region.radius_growth = radius_growth;
            region.value28 = value;
            region.kind38 = 0;
        }
        id
    }

    /// `Player::CreateRectType4`.
    pub fn create_rect_type4(
        &mut self,
        center: Float3,
        width: f32,
        height: f32,
        value: i32,
        lifetime: i32,
        delay: i32,
    ) -> CollisionRegionId {
        let id = self.allocate_collision_region(center, lifetime, delay);
        {
            let region = self.region_snapshot_mut(id);
            region.value28 = value;
            region.kind38 = 4;
            region.half_width = width * 0.5;
            region.half_height = height * 0.5;
        }
        id
    }

    /// `Player::CreateCircleType4`.
    pub fn create_circle_type4(
        &mut self,
        center: Float3,
        radius: f32,
        radius_growth: f32,
        value: i32,
        lifetime: i32,
        delay: i32,
    ) -> CollisionRegionId {
        let id = self.allocate_collision_region(center, lifetime, delay);
        {
            let region = self.region_snapshot_mut(id);
            region.radius = radius;
            region.radius_growth = radius_growth;
            region.value28 = value;
            region.kind38 = 4;
        }
        id
    }

    /// `Player::CreateCircleType2`.
    pub fn create_circle_type2(
        &mut self,
        center: Float3,
        radius: f32,
        radius_growth: f32,
        value: i32,
        lifetime: i32,
        delay: i32,
    ) -> CollisionRegionId {
        let id = self.allocate_collision_region(center, lifetime, delay);
        {
            let region = self.region_snapshot_mut(id);
            region.radius = radius;
            region.radius_growth = radius_growth;
            region.value28 = value;
            region.kind38 = 2;
        }
        id
    }

    /// `UpdatePlayerCollisionRegions`.
    pub fn update_collision_regions(&mut self) {
        let mut index = 0usize;
        while index < self.active_regions.len() {
            let id = self.active_regions[index];
            let expired = {
                let region = self.region_snapshot_mut(id);
                if region.collision_delay40 > 0 {
                    region.collision_delay40 -= 1;
                    false
                } else {
                    region.lifetime = region.lifetime.wrapping_sub(1);
                    region.radius += region.radius_growth;
                    region.half_width += region.width_growth;
                    region.half_height += region.height_growth;
                    if region.lifetime <= 0 {
                        region.deactivate();
                        true
                    } else {
                        false
                    }
                }
            };
            if expired {
                self.active_regions.remove(index);
                if let CollisionRegionId::Pool(pool_index) = id
                    && self.released_regions.len() < PLAYER_COLLISION_REGION_COUNT
                {
                    self.released_regions.push(pool_index);
                }
                continue;
            }
            index += 1;
        }

        let sentinel = &mut self.collision_region_sentinel;
        if sentinel.active3c != 0 {
            if sentinel.collision_delay40 > 0 {
                sentinel.collision_delay40 -= 1;
                return;
            }
            sentinel.lifetime = sentinel.lifetime.wrapping_sub(1);
            sentinel.radius += sentinel.radius_growth;
            sentinel.half_width += sentinel.width_growth;
            sentinel.half_height += sentinel.height_growth;
            if sentinel.lifetime <= 0 {
                sentinel.deactivate();
                self.sentinel_linked = false;
                return;
            }
            self.sentinel_linked = true;
        } else {
            self.sentinel_linked = false;
        }
    }

    pub(super) fn active_scan_ids(&self) -> Vec<CollisionRegionId> {
        let mut ids = self.active_regions.clone();
        if self.sentinel_linked {
            ids.push(CollisionRegionId::Sentinel);
        }
        ids
    }

    /// `PlayerCollisionQueryState::AppendLaserRecord`.
    pub fn append_laser_record(
        &mut self,
        position: Float3,
        size: Float3,
        origin: Float3,
        angle: f32,
        unknown: i32,
    ) {
        if self.collision_query.len() >= PLAYER_COLLISION_QUERY_CAPACITY {
            return;
        }
        self.collision_query.push(CollisionQueryRecord {
            position,
            origin,
            half_size: Float3::new(size.x * 0.5, size.y * 0.5, size.z * 0.5),
            radius: 0.0,
            angle,
            unknown2c: unknown,
        });
    }

    /// `PlayerCollisionQueryState::AppendBoxRecord`.
    pub fn append_box_record(&mut self, position: Float3, size: Float3, unknown: i32) {
        if self.collision_query.len() >= PLAYER_COLLISION_QUERY_CAPACITY {
            return;
        }
        self.collision_query.push(CollisionQueryRecord {
            position,
            half_size: Float3::new(size.x * 0.5, size.y * 0.5, size.z * 0.5),
            radius: 0.0,
            angle: 0.0,
            unknown2c: unknown,
            ..CollisionQueryRecord::default()
        });
    }

    /// `PlayerCollisionQueryState::AppendCircleRecord`.
    pub fn append_circle_record(&mut self, position: Float3, radius: f32, unknown: i32) {
        if self.collision_query.len() >= PLAYER_COLLISION_QUERY_CAPACITY {
            return;
        }
        self.collision_query.push(CollisionQueryRecord {
            position,
            radius,
            unknown2c: unknown,
            ..CollisionQueryRecord::default()
        });
    }

    /// `Player::CalcItemBoxCollision`.
    pub fn calc_item_box_collision(&self, position: Float3, half_size: Float3) -> bool {
        let incoming_min_x = position.x - half_size.x;
        let incoming_min_y = position.y - half_size.y;
        let incoming_max_x = position.x + half_size.x;
        let incoming_max_y = position.y + half_size.y;
        !(self.collision_bounds_min.x > incoming_max_x
            || self.collision_bounds_min.y > incoming_max_y
            || self.collision_bounds_max.x < incoming_min_x
            || self.collision_bounds_max.y < incoming_min_y)
    }

    /// `Player::CalcCircleCollision`.
    pub fn calc_circle_collision(&self, position: Float3, radius: f32) -> bool {
        let delta = self.position - position;
        let collision_radius =
            radius + self.primary_sht.as_ref().map_or(0.0, |sht| sht.hurtbox_size);
        delta.x * delta.x + delta.y * delta.y < collision_radius * collision_radius
    }

    /// `Player::CalcLaserHitbox`.
    pub fn calc_laser_hitbox(
        &self,
        position: Float3,
        half_size: Float3,
        origin: Float3,
        angle: f32,
        expand_for_graze: bool,
    ) -> i32 {
        let incoming_min = self.position - origin;
        let incoming_max = rotate_player_collision_vector(incoming_min, -angle);
        let center = Float3::new(incoming_max.x + origin.x, incoming_max.y + origin.y, 0.0);
        let player_min = center - self.hurtbox_half_size;
        let player_max = center + self.hurtbox_half_size;
        let mut incoming_min = position - half_size;
        let mut incoming_max = position + half_size;
        if !(player_min.x > incoming_max.x
            || player_max.x < incoming_min.x
            || player_min.y > incoming_max.y
            || player_max.y < incoming_min.y)
        {
            return 1;
        }
        if !expand_for_graze {
            return 0;
        }
        incoming_min.x -= 48.0;
        incoming_min.y -= 48.0;
        incoming_max.x += 48.0;
        incoming_max.y += 48.0;
        if player_min.x > incoming_max.x
            || player_max.x < incoming_min.x
            || player_min.y > incoming_max.y
            || player_max.y < incoming_min.y
        {
            0
        } else {
            2
        }
    }

    /// `Player::CalcItemCollectionCollision`.
    pub fn calc_item_collection_collision(&self, position: Float3, size: Float3) -> bool {
        if self.update_state != 0 && self.update_state != 3 {
            return false;
        }
        let item_min = position - size / 2.0;
        let item_max = position + size / 2.0;
        !(self.item_bounds_min.x > item_max.x
            || self.item_bounds_max.x < item_min.x
            || self.item_bounds_min.y > item_max.y
            || self.item_bounds_max.y < item_min.y)
    }

    /// `PlayerCollisionQueryState::FindCollisionAtPlayer`.
    pub fn find_collision_at_player(&mut self) -> Option<usize> {
        if self.update_state != 0 || self.state_timer.current > 0 {
            return None;
        }
        self.collision_bounds_min = self.position - self.hurtbox_half_size;
        self.collision_bounds_max = self.position + self.hurtbox_half_size;
        for (index, record) in self.collision_query.iter().copied().enumerate() {
            let hit = if record.radius == 0.0 {
                if record.angle == 0.0 {
                    self.calc_item_box_collision(record.position, record.half_size)
                } else {
                    self.calc_laser_hitbox(
                        record.position,
                        record.half_size,
                        record.origin,
                        record.angle,
                        false,
                    ) != 0
                }
            } else {
                self.calc_circle_collision(record.position, record.radius)
            };
            if hit {
                return Some(index);
            }
        }
        None
    }

    /// `PlayerCollisionQueryState::FindCollision`.
    pub fn find_collision(
        &mut self,
        center: Float3,
        half_size: Float3,
        extra_radius: f32,
    ) -> Option<usize> {
        if self.update_state != 0 || self.state_timer.current > 0 {
            return None;
        }
        let previous_position = self.position;
        let previous_half_size = self.hurtbox_half_size;
        self.position = center;
        self.collision_bounds_min = center - half_size;
        self.collision_bounds_max = center + half_size;
        self.hurtbox_half_size = half_size;
        let mut found = None;
        for (index, record) in self.collision_query.iter().copied().enumerate() {
            let hit = if record.radius == 0.0 {
                if record.angle == 0.0 {
                    self.calc_item_box_collision(record.position, record.half_size)
                } else {
                    self.calc_laser_hitbox(
                        record.position,
                        record.half_size,
                        record.origin,
                        record.angle,
                        false,
                    ) != 0
                }
            } else {
                self.calc_circle_collision(
                    record.position,
                    extra_radius + record.radius,
                )
            };
            if hit {
                found = Some(index);
                break;
            }
        }
        self.position = previous_position;
        self.hurtbox_half_size = previous_half_size;
        found
    }

    /// `Player::CalcDamageToEnemy` (shot and timed collision-region damage).
    pub fn calc_damage_to_enemy(
        &mut self,
        position: Float3,
        hitbox: Float3,
        secondary_accumulator: &mut i32,
    ) -> i32 {
        if !self.timer303c8.has_ticked() {
            return 0;
        }
        let enemy_top_left = Float3::new(
            position.x - hitbox.x * 0.5,
            position.y - hitbox.y * 0.5,
            0.0,
        );
        let enemy_bottom_right = Float3::new(
            position.x + hitbox.x * 0.5,
            position.y + hitbox.y * 0.5,
            0.0,
        );
        let mut damage = 0i32;
        for shot_index in 0..self.shots.len() {
            if self.shots[shot_index].state != 1 {
                continue;
            }
            let shot_position = self.shots[shot_index].position;
            let shot_half = self.shots[shot_index].hitbox;
            let shot_top_left = Float3::new(
                shot_position.x - shot_half.x * 0.5,
                shot_position.y - shot_half.y * 0.5,
                0.0,
            );
            let shot_bottom_right = Float3::new(
                shot_position.x + shot_half.x * 0.5,
                shot_position.y + shot_half.y * 0.5,
                0.0,
            );
            if shot_top_left.y > enemy_bottom_right.y
                || shot_top_left.x > enemy_bottom_right.x
                || shot_bottom_right.y < enemy_top_left.y
                || shot_bottom_right.x < enemy_top_left.x
            {
                continue;
            }
            if self.shots[shot_index].shot_type == 2
                && self.shots[shot_index].timer.current % 2 != 0
            {
                continue;
            }
            let callback = self.shots[shot_index].collision_callback;
            if callback == 1 {
                self.shot_collision_count = self.shot_collision_count.wrapping_add(1);
                continue;
            }
            if callback == 2 {
                continue;
            }
            damage = damage.wrapping_add(i32::from(self.shots[shot_index].damage));
            if self.shots[shot_index].shot_type != 2 && self.shots[shot_index].shot_type != 3 {
                if self.shots[shot_index].state == 1 {
                    let saved_rotation = self.shots[shot_index].vm.rotation.z;
                    let script = i32::from(self.shots[shot_index].animation_index) + 6;
                    self.events.push(PlayerEvent::SetAndExecuteScript {
                        target: PlayerVmTarget::Shot(shot_index),
                        side: self.side_index,
                        script,
                    });
                    self.shots[shot_index].vm.rotation.z = saved_rotation;
                    self.shots[shot_index].position.z = 0.1;
                }
                self.shots[shot_index].state = 2;
                self.shots[shot_index].velocity.x *= 0.125;
                self.shots[shot_index].velocity.y *= 0.125;
                if self.shots[shot_index].shot_type == 4 {
                    let effect_position = self.shots[0].position;
                    self.events.push(PlayerEvent::SpawnFixedEffect {
                        pool: EffectPool::Side(self.side_index),
                        id: PLAYER_DAMAGE_RING_EFFECT,
                        position: effect_position,
                        slot_index: 6,
                        color: u32::MAX,
                    });
                    self.create_circle_type0(effect_position, 0.0, 1.6, 6, 70, 0);
                    self.events.push(PlayerEvent::PlaySound {
                        id: SOUND_LASER_0,
                        pan: self.side_pan(),
                    });
                }
            }
        }

        for id in self.active_scan_ids() {
            let region = *self.region_snapshot(id);
            if region.kind38 != 0 && region.kind38 != 2 && region.kind38 != 4 {
                continue;
            }
            if region.collision_delay40 > 0 {
                continue;
            }
            if region.interval34 == 0 || region.lifetime % region.interval34 != 0 {
                continue;
            }
            let hit = if region.radius == 0.0 {
                if region.angle == 0.0 {
                    !(region.center_x - region.half_width > enemy_bottom_right.x
                        || region.center_x + region.half_width < enemy_top_left.x
                        || region.center_y - region.half_height > enemy_bottom_right.y
                        || region.bottom_y() < enemy_top_left.y)
                } else {
                    let delta = Float3::new(
                        position.x - region.center_x,
                        position.y - region.center_y,
                        0.0,
                    );
                    let rotated = rotate_player_collision_vector(delta, -region.angle);
                    let half_width = hitbox.x * 0.5;
                    let half_height = hitbox.y * 0.5;
                    !(-region.half_width > half_width + rotated.x
                        || region.half_width < rotated.x - half_width
                        || -region.half_height > half_height + rotated.y
                        || region.half_height < rotated.y - half_height)
                }
            } else {
                let radius = region.radius;
                let y_delta = region.center_y - position.y;
                let x_delta = region.center_x - position.x;
                radius * radius >= x_delta * x_delta + y_delta * y_delta
            };
            if !hit {
                continue;
            }
            damage = damage.wrapping_add(region.value28);
            let hit_count = region.hit_count2c.wrapping_add(region.value28);
            let mut new_value = region.value28;
            if region.hit_cap30 > 0 && region.hit_cap30 <= hit_count {
                new_value = 0;
                damage = damage.wrapping_add(region.hit_cap30.wrapping_sub(hit_count));
            }
            if let Some(target) = match id {
                CollisionRegionId::Pool(index) => self.collision_regions.get_mut(index),
                CollisionRegionId::Sentinel => Some(&mut self.collision_region_sentinel),
            } {
                target.hit_count2c = hit_count;
                target.value28 = new_value;
            }
            if region.kind38 == 4 {
                *secondary_accumulator = secondary_accumulator.wrapping_add(new_value);
            }
        }
        damage
    }

    /// `PlayerForwardAngleView::AngleFromPlayerToPoint`.
    pub fn angle_from_player_to_point(&self, point: Float3) -> f32 {
        let y_delta = point.y - self.position.y;
        let x_delta = point.x - self.position.x;
        if y_delta == 0.0 && x_delta == 0.0 {
            return PI / 2.0;
        }
        crate::core::unsorted::fmath::atan2_f(y_delta, x_delta)
    }

    pub fn angle_to_point(&self, point: Float3) -> f32 {
        let x_delta = self.position.x - point.x;
        let y_delta = self.position.y - point.y;
        if y_delta == 0.0 && x_delta == 0.0 {
            return PI / 2.0;
        }
        crate::core::unsorted::fmath::atan2_f(y_delta, x_delta)
    }
}
