//! Enemy spawn pool and lifecycle foundation (`EnemyManager::Initialize`,
//! `ResetForGameplayCleanup`, `SpawnEnemy`, `SpawnEnemyRecord`).

use crate::core::sprite::Sprite;
use crate::core::bullet::EclBulletEvent;
use crate::core::ecl::{EclContext, EclRuntime, EclHostEvent};
use crate::core::ecl::vm::EclTiming;
use crate::core::enemyscript::{
    EnemyScheduleRuntime, EnemyTimelineHost, EnemyTimelineSpawn,
    ENEMY_TIMELINE_INITIAL_DELAY,
};
use crate::core::gamemanager::GameManager;
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float3, PI};
use crate::formats::ecl::EclFile;

pub const ENEMY_PHYSICAL_SLOTS: usize = 129;
pub const ENEMY_ACTIVE_SLOTS: usize = ENEMY_PHYSICAL_SLOTS - 1;
pub const ENEMY_FAILURE_SENTINEL_INDEX: usize = ENEMY_ACTIVE_SLOTS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EnemyUpdateInputs {
    pub player_focus_active: bool,
    pub player_update_state: i32,
    pub front_transition_active: bool,
    pub front_blocked: bool,
}

fn cleanup_after_deactivation(
    enemy: &mut Enemy,
    remote_slots: &mut [Option<usize>; 9],
) {
    let runtime = &mut enemy.runtime;
    let death_mode = (runtime.primary_flags >> 17) & 7;
    if death_mode == 0 {
        runtime.primary_flags &= !1;
    }
    if runtime.primary_flags & (1 << 1) != 0 {
        let slot = usize::from(runtime.boss_slot);
        if slot < 4 {
            if let Some(remote) = remote_slots.get_mut(slot) {
                *remote = None;
            }
            runtime.primary_flags &= !(1 << 1);
        }
    }
    runtime.attached_effect_count = 0;
    runtime.life_callback_thresholds = [-1; 4];
    runtime.timer_callback_threshold = -1;
    runtime.child_ecl_blocks = std::array::from_fn(|_| None);
    if runtime.primary_flags & (1 << 1) != 0
        && let Some(remote) = remote_slots.get_mut(usize::from(runtime.boss_slot))
    {
        *remote = None;
    }
}

/// One enemy pool record. Runtime ECL/operand state lives in `runtime`; the
/// spawn/reward fields that are not ECL operands yet live alongside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Enemy {
    pub runtime: EclRuntime,
    pub primary_vm: Sprite,
    pub secondary_vms: [Sprite; 2],
    pub sequence_index: i32,
    pub damage_flash_timer: u8,
    pub display_color: u32,
}

impl Enemy {
    /// `EnemyManager::Initialize` spawn-template defaults.
    pub fn spawn_template() -> Self {
        let mut enemy = Self::default();
        enemy.initialize_spawn_template();
        enemy
    }

    pub fn initialize_spawn_template(&mut self) {
        let runtime = &mut self.runtime;
        *runtime = EclRuntime::default();
        runtime.primary_flags = 0x4D;
        runtime.life = 1;
        runtime.score = 100;
        runtime.boss_timer.set_current(0);
        runtime.hitbox_dimensions = Float3::new(24.0, 24.0, 24.0);
        runtime.velocity = Float3::default();
        runtime.angular_velocity = 0.0;
        runtime.movement_angle = 0.0;
        runtime.acceleration = 0.0;
        runtime.speed = 0.0;
        runtime.active_call_depth = 0;
        runtime.main_call_depth = 0;
        runtime.pending_subroutine_id = -1;
        runtime.idle_initial_anm = -1;
        runtime.move_left_anm = -1;
        runtime.move_right_anm = -1;
        runtime.life_callback_thresholds = [-1; 4];
        runtime.minimum_player_distance_squared = 1024.0;
        runtime.anm_events.clear();
        runtime.bullet_descriptor = crate::core::bullet::BulletSpawnDescriptor::default();
        runtime.bullet_descriptor.spawn_sound = 7;
        runtime.bullet_descriptor.transform_sound = 25;
        runtime.laser_descriptor = crate::core::bullet::BulletSpawnDescriptor::default();
        runtime.laser_slots = std::array::from_fn(|_| None);
        runtime.bullet_events.clear();
        runtime.pending_shot_instruction = [0; 0x2C];
        runtime.shoot_interval_frames = 0;
        runtime.shoot_interval_timer = ZunTimer::default();
        runtime.shoot_offset = Float3::default();
        runtime.selected_laser_slot = 0;
        runtime.death_effect_variant0 = 0;
        runtime.death_effect_variant1 = 0;
        runtime.death_effect_variant2 = 0;
        runtime.max_life = 0;
        runtime.phase_starting_life = 0;
        runtime.item_drop_count = 0;
        runtime.item_drop_extra_count = 0;
        runtime.death_callback_sub_id = -1;
        runtime.life_callback_sub_ids = [0; 4];
        runtime.timer_callback_threshold = -1;
        runtime.timer_callback_sub_id = 0;
        runtime.bullet_rank_speed_low = -0.15;
        runtime.bullet_rank_speed_high = 0.15;
        runtime.bullet_rank_count1_low = 0;
        runtime.bullet_rank_count1_high = 0;
        runtime.bullet_rank_count2_low = 0;
        runtime.bullet_rank_count2_high = 0;
        runtime.damage_reduction_timer = ZunTimer::default();
        runtime.draw_group = 0;
        runtime.phase_end_seconds = 0;
        runtime.special_attack_timer = ZunTimer::default();
        runtime.trail_flags = 0;
        runtime.trail_history_length = 0;
        runtime.trail_collision_length = 0;
        runtime.trail_sample_stride = 0;
        for sample in &mut runtime.trail_samples {
            sample.position = Float3::new(-999.0, 0.0, 0.0);
        }
        runtime.attached_effect_distance = 0.0;
        runtime.attached_effect_count = 0;
        runtime.primary_anm_rotation_z = 0.0;
        runtime.child_ecl_blocks = std::array::from_fn(|_| None);
        runtime.host_events.clear();

        self.primary_vm = Sprite::default();
        self.secondary_vms = [Sprite::default(), Sprite::default()];
        self.sequence_index = 0;
        self.damage_flash_timer = 0;
        self.display_color = 0;
    }

    pub fn is_active(&self) -> bool {
        self.runtime.primary_flags & 1 != 0
    }

    /// `Enemy::ClampPositionToMovementBounds`.
    pub fn clamp_pos(&mut self) {
        self.runtime.clamp_pos();
    }

    /// `Enemy::IntegrateMotion`.
    pub fn integrate_motion(&mut self, framerate_multiplier: f32) {
        self.runtime.integrate_motion(framerate_multiplier);
    }

    /// World-position refresh used before/after the ECL and motion steps.
    pub fn update_world_position(&mut self) {
        self.runtime.update_world_position();
    }

    /// `EnemyPostEclUpdateMovement` movement-mode integration (mode 0..3).
    pub fn update_movement_post_ecl(
        &mut self,
        game_manager: &GameManager,
        timing: EclTiming,
    ) {
        self.runtime.update_movement_post_ecl(game_manager, timing);
    }

    /// `EnemyPostEclUpdateShotAndAnm` facing-script selection portion.
    pub fn update_facing_anm(&mut self) {
        self.runtime.update_facing_anm();
    }
}

#[derive(Clone, Debug)]
pub struct EnemyManager {
    pub side_index: i32,
    pub spawn_template: Enemy,
    pub enemies: Vec<Enemy>,
    pub spawn_failure: bool,
    pub remote_slots: [Option<usize>; 9],
    pub active_enemy_count: i32,
    pub normal_enemy_count: i32,
    pub special_enemy_count: i32,
    pub reward_enemy_count: i32,
    pub side_timer: i32,
    pub enemy_subroutine_schedule: [u8; 256],
    pub schedule_index: u8,
    pub schedule_runtime: EnemyScheduleRuntime,
    pub timeline_host: EnemyTimelineHost,
    pub special_attack_threshold: i32,
    pub priority_enemy: Option<usize>,
    pub first_active_enemy: Option<usize>,
    pub draw_group_heads: [Vec<usize>; 4],
    pub timeline_spawns_suppressed: i32,
    pub frame_timer: ZunTimer,
}

impl EnemyManager {
    pub fn new(side_index: i32) -> Self {
        Self {
            side_index,
            spawn_template: Enemy::spawn_template(),
            enemies: (0..ENEMY_ACTIVE_SLOTS).map(|_| Enemy::default()).collect(),
            spawn_failure: false,
            remote_slots: [None; 9],
            active_enemy_count: 0,
            normal_enemy_count: 0,
            special_enemy_count: 0,
            reward_enemy_count: 0,
            side_timer: 0,
            enemy_subroutine_schedule: [0; 256],
            schedule_index: 0,
            schedule_runtime: EnemyScheduleRuntime::default(),
            timeline_host: EnemyTimelineHost::default(),
            special_attack_threshold: 0,
            priority_enemy: None,
            first_active_enemy: None,
            draw_group_heads: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            timeline_spawns_suppressed: 0,
            frame_timer: ZunTimer::default(),
        }
    }

    /// `EnemyManager::AddedCallback` schedule-table generation and initial
    /// timeline selection from the loaded ECL file's timeline table.
    pub fn added_callback(
        &mut self,
        program: &EclFile,
        rng: &mut Rng,
        side_character_id: i32,
    ) {
        if self.side_index == 0 {
            let timeline_count = program.timelines.len();
            for entry in &mut self.enemy_subroutine_schedule {
                let base = if timeline_count > 0 {
                    rng.u32_mod(timeline_count as u32) as u8
                } else {
                    0
                };
                let high = (rng.u32_mod(2) as u8) << 7;
                *entry = base | high;
            }
        }
        self.schedule_index = 0;
        let entry = self.enemy_subroutine_schedule[0];
        self.schedule_index = self.schedule_index.wrapping_add(1);
        let timeline_index = usize::from(entry & 0x7f);
        let offset = program.timelines.get(timeline_index).copied();
        self.schedule_runtime = EnemyScheduleRuntime::default();
        self.schedule_runtime
            .timer00
            .set_current(0);
        self.schedule_runtime
            .delay_timer0c
            .set_current(ENEMY_TIMELINE_INITIAL_DELAY);
        self.schedule_runtime.instruction_offset = offset;
        self.special_attack_threshold = crate::core::player::character_profile(side_character_id).special_attack_threshold;
    }

    /// Manager-side schedule update: run the active timeline and consume its
    /// spawn requests, then fetch the next schedule entry once the timeline
    /// completes and no normal enemy is active (or the side timer is running).
    pub fn update_schedule(
        &mut self,
        program: &mut EclFile,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        timing: EclTiming,
    ) {
        if self.schedule_runtime.instruction_offset.is_some() {
            let _ = self.schedule_runtime.run(
                program,
                game_manager,
                rng,
                timing,
                &mut self.timeline_host,
            );
            let spawns = std::mem::take(&mut self.timeline_host.spawns);
            for spawn in &spawns {
                let _ = self.spawn_enemy_record(program, game_manager, rng, timing, spawn);
            }
        } else if self.normal_enemy_count == 0 || self.side_timer > 0 {
            let entry = self.enemy_subroutine_schedule[usize::from(self.schedule_index)];
            self.schedule_index = self.schedule_index.wrapping_add(1);
            self.schedule_runtime.mirror_movement_x18 = i32::from(entry >> 7);
            let timeline_index = usize::from(entry & 0x7f);
            self.schedule_runtime.instruction_offset =
                program.timelines.get(timeline_index).copied();
            self.schedule_runtime.timer00.set_current(0);
        }
    }

    /// `EnemyManager::OnUpdate` core simulation slice: schedule update, active
    /// slot scan, side-flag draw-only gating, counts, special attack branch,
    /// pause branch, ECL/motion/trail update, death state machine/tail timers
    /// and draw-group heads. Player damage/collision, ANM script execution,
    /// rewards and attached-effect objects remain in their host layers.
    pub fn on_update(
        &mut self,
        program: &mut EclFile,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        timing: EclTiming,
        inputs: EnemyUpdateInputs,
    ) -> i32 {
        if game_manager.flags & 0x1800 != 0 {
            return 1;
        }
        if !inputs.front_transition_active && !inputs.front_blocked {
            self.update_schedule(program, game_manager, rng, timing);
        }
        let side_index = self.side_index;
        let side_flags = usize::try_from(side_index)
            .ok()
            .and_then(|index| game_manager.sides.get(index))
            .map_or(0, |side| side.flags);
        let side_character_id = usize::try_from(side_index)
            .ok()
            .and_then(|index| game_manager.sides.get(index))
            .map_or(0, |side| side.character_id);
        let special_attack_threshold = self.special_attack_threshold;
        let mut active_enemy_count = 0i32;
        let mut normal_enemy_count = 0i32;
        let mut special_enemy_count = 0i32;
        let mut reward_enemy_count = 0i32;
        let mut priority_enemy: Option<usize> = None;
        let mut first_active_enemy: Option<usize> = None;
        let mut draw_group_heads: [Vec<usize>; 4] =
            [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        let mut remote_slots = self.remote_slots;
        let template_bullet_descriptor =
            self.spawn_template.runtime.bullet_descriptor.clone();
        if inputs.player_focus_active {
            self.side_timer = 0;
        } else {
            self.side_timer = self.side_timer.wrapping_add(1);
        }

        for (index, enemy) in self
            .enemies
            .iter_mut()
            .enumerate()
            .take(ENEMY_ACTIVE_SLOTS)
        {
            if !enemy.is_active() {
                continue;
            }
            {
                let primary_flags = enemy.runtime.primary_flags;
                if side_flags & 1 != 0 {
                    let category = (enemy.runtime.secondary_flags >> 10) & 3;
                    if category != 1 && category != 2 {
                        if primary_flags & (1 << 4) != 0 {
                            continue;
                        }
                        let group = usize::from(enemy.runtime.draw_group);
                        if let Some(head) = draw_group_heads.get_mut(group) {
                            head.insert(0, index);
                        }
                        continue;
                    }
                }

                let damage_occurred = false;
                let mut process_death = primary_flags & (1 << 8) != 0;
                if process_death {
                    enemy.runtime.update_world_position();
                } else {
                    active_enemy_count = active_enemy_count.wrapping_add(1);
                    let secondary = enemy.runtime.secondary_flags;
                    if (secondary & 0x1C0) == 0
                        && ((secondary >> 10) & 3) == 0
                        && (secondary & (1 << 14)) == 0
                    {
                        normal_enemy_count = normal_enemy_count.wrapping_add(1);
                    }
                    if ((secondary >> 10) & 3) != 0 {
                        special_enemy_count = special_enemy_count.wrapping_add(1);
                    }
                    if (secondary & 0x1C0) != 0 {
                        reward_enemy_count = reward_enemy_count.wrapping_add(1);
                    }
                    if secondary & (1 << 12) != 0 {
                        let timer = enemy.runtime.special_attack_timer;
                        if timer.current != timer.previous
                            && timer.current % 2 == 0
                        {
                            enemy.runtime.host_events.push(EclHostEvent::SpawnEffect {
                                id: 9,
                                position: enemy.runtime.position,
                                argument1: 1,
                                argument2: u32::MAX,
                                velocity: None,
                            });
                        }
                        if enemy.runtime.special_attack_timer.current
                            > special_attack_threshold
                        {
                            let descriptor = crate::core::bullet::BulletSpawnDescriptor {
                                transform_sound: -1,
                                position: enemy.runtime.position,
                                aim_mode: 0,
                                bullet_type: 1,
                                count1: crate::core::player::character_profile(
                                    side_character_id,
                                )
                                .enemy_special_shot_count,
                                speed1: game_manager.rank_level as f32 * 0.1 + 1.0,
                                count2: 1,
                                angle: 0.0,
                                angle_step: PI / 20.0,
                                speed2: 0.0,
                                unknown_1fa: 0,
                                transform_flags: 4,
                                color: 2,
                                ..Default::default()
                            };
                            enemy.runtime.bullet_events.push(
                                EclBulletEvent::SpawnBulletPatternPrimary { descriptor },
                            );
                            enemy.runtime.primary_flags &= !1;
                            cleanup_after_deactivation(enemy, &mut remote_slots);
                            continue;
                        }
                    }
                    if (primary_flags & (1 << 27) != 0 && inputs.player_update_state != 0)
                        || (secondary & (1 << 4)) != 0
                    {
                        enemy.runtime.boss_timer.decrement_i(
                            1,
                            timing.framerate_multiplier,
                            timing.volatile_flags,
                        );
                    } else {
                        if enemy
                            .runtime
                            .run_ecl(program, game_manager, rng, timing)
                            == -1
                        {
                            enemy.runtime.primary_flags &= !1;
                            cleanup_after_deactivation(enemy, &mut remote_slots);
                            continue;
                        }
                        if enemy.runtime.primary_flags & (1 << 26) == 0 {
                            enemy.runtime.clamp_pos();
                            enemy.runtime.integrate_motion(timing.framerate_multiplier);
                            enemy.runtime.clamp_pos();
                            enemy.runtime.update_world_position();
                        } else {
                            enemy.runtime.update_world_position();
                        }
                        if enemy.runtime.trail_flags != 0 {
                            let history = i32::from(enemy.runtime.trail_history_length);
                            for trail_index in (1..history).rev() {
                                if let (Ok(dst), Ok(src)) = (
                                    usize::try_from(trail_index),
                                    usize::try_from(trail_index - 1),
                                ) && dst < enemy.runtime.trail_samples.len()
                                    && src < enemy.runtime.trail_samples.len()
                                {
                                    enemy.runtime.trail_samples[dst] =
                                        enemy.runtime.trail_samples[src];
                                }
                            }
                            if let Some(sample) = enemy.runtime.trail_samples.first_mut() {
                                sample.position = enemy.runtime.world_position;
                                sample.velocity = enemy.runtime.velocity;
                                sample.angle = enemy.runtime.movement_angle;
                            }
                        }
                        enemy.runtime.update_shot_and_anm_post_ecl(
                            game_manager,
                            rng,
                            timing,
                        );
                    }
                }

                if !process_death {
                    let secondary = enemy.runtime.secondary_flags;
                    if secondary & 1 != 0 && enemy.runtime.life > 0 {
                        enemy.runtime.secondary_flags &= !1;
                    }
                    let secondary = enemy.runtime.secondary_flags;
                    process_death = enemy.runtime.life <= 0
                        && !(secondary & 1 != 0 || secondary & (1 << 3) != 0);
                }

                if process_death {
                    enemy.runtime.secondary_flags |= 1;
                    let timer_delta = (enemy.runtime.timer_callback_threshold as u32)
                        .wrapping_sub(enemy.runtime.boss_timer.current as u32)
                        .cast_signed();
                    enemy.runtime.phase_end_seconds = timer_delta / 60;
                    enemy.runtime.timer_callback_threshold = -1;
                    enemy.runtime.life_callback_thresholds = [-1; 4];
                    enemy.runtime.child_ecl_blocks = std::array::from_fn(|_| None);
                    let death_mode = (enemy.runtime.primary_flags >> 17) & 7;
                    match death_mode {
                        3 => {
                            enemy.runtime.primary_flags &= !(1 << 3);
                            enemy.runtime.primary_flags &= !(7 << 17);
                            enemy.runtime.life = 1;
                            if enemy.runtime.death_effect_variant0 >= 0 {
                                let id = i32::from(enemy.runtime.death_effect_variant0) + 20;
                                for _ in 0..3 {
                                    enemy.runtime.host_events.push(EclHostEvent::SpawnEffect {
                                        id,
                                        position: enemy.runtime.world_position,
                                        argument1: 1,
                                        argument2: u32::MAX,
                                        velocity: None,
                                    });
                                }
                            }
                            enemy.runtime.primary_flags &= !(1 << 27);
                            enemy.runtime.primary_flags &= !(1 << 28);
                        }
                        1 => {
                            if let Ok(side) = usize::try_from(side_index)
                                && let Some(side) = game_manager.sides.get_mut(side)
                            {
                                side.add_score(enemy.runtime.score);
                            }
                            enemy.runtime.primary_flags &= !(1 << 2);
                            enemy.runtime.primary_flags &= !(1 << 3);
                            enemy.runtime.primary_flags &= !(1 << 6);
                            enemy.runtime.primary_flags |= 1 << 20;
                            if enemy.runtime.primary_flags & (1 << 1) != 0 {
                                enemy.runtime.attached_effect_count = 0;
                            }
                            enemy.runtime.life = 0;
                        }
                        0 => {
                            if let Ok(side) = usize::try_from(side_index)
                                && let Some(side) = game_manager.sides.get_mut(side)
                            {
                                side.add_score(enemy.runtime.score);
                            }
                            enemy.runtime.primary_flags &= !1;
                            if enemy.runtime.primary_flags & (1 << 1) != 0 {
                                enemy.runtime.attached_effect_count = 0;
                            }
                            enemy.runtime.life = 0;
                        }
                        2 => enemy.runtime.life = 0,
                        _ => {}
                    }
                    if enemy.runtime.primary_flags & (1 << 8) == 0 {
                        // HandleDeathRewards(hit_kind) is emitted by the reward
                        // host layer; damageOccurred remains false until
                        // player collision is wired in.
                        let _ = damage_occurred;
                    }
                    if enemy.runtime.death_callback_sub_id >= 0 {
                        enemy.runtime.bullet_rank_speed_low = -0.5;
                        enemy.runtime.bullet_rank_speed_high = 0.5;
                        enemy.runtime.bullet_rank_count1_low = 0;
                        enemy.runtime.bullet_rank_count1_high = 0;
                        enemy.runtime.bullet_rank_count2_low = 0;
                        enemy.runtime.bullet_rank_count2_high = 0;
                        enemy.runtime.active_call_depth = 0;
                        enemy.runtime.life_callback_thresholds = [-1; 4];
                        enemy.runtime.timer_callback_threshold = -1;
                        enemy.runtime.child_ecl_blocks = std::array::from_fn(|_| None);
                        enemy.runtime.bullet_descriptor = template_bullet_descriptor.clone();
                        enemy.runtime.shoot_interval_frames = 0;
                        let subroutine = enemy.runtime.death_callback_sub_id;
                        let _ = enemy.runtime.initialize_subroutine(program, subroutine);
                        enemy.runtime.death_callback_sub_id = -1;
                    }
                }

                if enemy.damage_flash_timer != 0 {
                    enemy.damage_flash_timer -= 1;
                }
                let secondary = enemy.runtime.secondary_flags;
                if (((secondary >> 9) & 1) != 0 && priority_enemy.is_none())
                    || (secondary & (1 << 12)) != 0
                {
                    priority_enemy = Some(index);
                }
                if first_active_enemy.is_none() {
                    first_active_enemy = Some(index);
                }
                if ((secondary >> 10) & 3) == 3 || secondary & (1 << 13) != 0 {
                    priority_enemy = Some(index);
                }
                enemy.runtime.boss_timer.tick(timing.framerate_multiplier);
                if enemy.runtime.damage_reduction_timer.current > 0 {
                    enemy.runtime.damage_reduction_timer.decrement_i(
                        1,
                        timing.framerate_multiplier,
                        timing.volatile_flags,
                    );
                }
                if enemy.runtime.primary_flags & (1 << 4) == 0
                    && enemy.runtime.primary_flags & 1 != 0
                {
                    let group = usize::from(enemy.runtime.draw_group);
                    if let Some(head) = draw_group_heads.get_mut(group) {
                        head.insert(0, index);
                    }
                }
            }
        }

        self.active_enemy_count = active_enemy_count;
        self.normal_enemy_count = normal_enemy_count;
        self.special_enemy_count = special_enemy_count;
        self.reward_enemy_count = reward_enemy_count;
        self.priority_enemy = priority_enemy;
        self.first_active_enemy = first_active_enemy;
        self.draw_group_heads = draw_group_heads;
        self.remote_slots = remote_slots;
        self.frame_timer.tick(timing.framerate_multiplier);
        1
    }

    /// `EnemyManager::ResetForGameplayCleanup`: clear all active enemy slots.
    pub fn reset_for_gameplay_cleanup(&mut self) {
        for enemy in &mut self.enemies {
            enemy.runtime.primary_flags &= !1;
        }
    }

    fn find_free_slot(&self) -> Option<usize> {
        self.enemies.iter().position(|enemy| !enemy.is_active())
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_common(
        &mut self,
        program: &mut EclFile,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        timing: EclTiming,
        spawn: &EnemyTimelineSpawn,
        mirror_movement: bool,
        initial_context: Option<&EclContext>,
        reapply_life: bool,
    ) -> Option<usize> {
        let Some(index) = self.find_free_slot() else {
            self.spawn_failure = true;
            return None;
        };
        let template = self.spawn_template.clone();
        self.enemies[index] = template;
        let enemy = &mut self.enemies[index];
        enemy.sequence_index = index as i32;
        enemy.runtime.side_index = self.side_index;
        if mirror_movement && spawn.mirror_movement_x != 0 {
            enemy.runtime.primary_flags |= 1 << 15;
        }
        if spawn.life >= 0 {
            enemy.runtime.life = spawn.life;
        }
        enemy.runtime.position = spawn.position;
        if mirror_movement && spawn.mirror_movement_x != 0 {
            enemy.runtime.position.x = -enemy.runtime.position.x;
        }
        let _ = enemy
            .runtime
            .initialize_subroutine(program, spawn.subroutine as i16);
        if let Some(source) = initial_context {
            enemy.runtime.context.copy_variable_banks_from(source);
        }
        if enemy.runtime.run_ecl(program, game_manager, rng, timing) == -1 {
            enemy.runtime.primary_flags &= !1;
            self.spawn_failure = true;
            return None;
        }
        enemy.display_color = 0;
        enemy.runtime.item_drop_type = spawn.defeat_token_type as i8 as i32;
        if reapply_life && spawn.life >= 0 {
            enemy.runtime.life = spawn.life;
        }
        if spawn.score >= 0 {
            enemy.runtime.score = spawn.score;
        }
        enemy.runtime.max_life = enemy.runtime.life;
        enemy.runtime.phase_starting_life = enemy.runtime.life;
        if let Some(count) = spawn.item_drop_count {
            enemy.runtime.item_drop_count = count;
        }
        if let Some(count) = spawn.item_drop_extra_count {
            enemy.runtime.item_drop_extra_count = count;
        }
        if spawn.set_movement_flag {
            enemy.runtime.secondary_flags |= 1 << 9;
        }
        self.spawn_failure = false;
        Some(index)
    }

    /// `EnemyManagerCardAttackSpawnView::SpawnEnemyRecord` used by stage
    /// timelines: no initial-variable copy, mirror negates X and sets bit 15.
    pub fn spawn_enemy_record(
        &mut self,
        program: &mut EclFile,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        timing: EclTiming,
        spawn: &EnemyTimelineSpawn,
    ) -> Option<usize> {
        self.spawn_common(program, game_manager, rng, timing, spawn, true, None, false)
    }

    /// `EnemyManager::SpawnEnemy`: optional caller-context variable copy and
    /// life reapplication after the initial ECL frame; no mirror handling.
    pub fn spawn_enemy(
        &mut self,
        program: &mut EclFile,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        timing: EclTiming,
        spawn: &EnemyTimelineSpawn,
        initial_context: Option<&EclContext>,
    ) -> Option<usize> {
        if spawn.use_opposing_ecl_manager != 0 {
            self.spawn_failure = true;
            return None;
        }
        self.spawn_common(
            program,
            game_manager,
            rng,
            timing,
            spawn,
            false,
            initial_context,
            true,
        )
    }

    /// Consume pending timeline spawn requests into the real enemy pool.
    pub fn consume_timeline_spawns(
        &mut self,
        program: &mut EclFile,
        game_manager: &mut GameManager,
        rng: &mut Rng,
        timing: EclTiming,
        host: &mut EnemyTimelineHost,
    ) -> Vec<Option<usize>> {
        let spawns = std::mem::take(&mut host.spawns);
        spawns
            .iter()
            .map(|spawn| self.spawn_enemy_record(program, game_manager, rng, timing, spawn))
            .collect()
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::core::ecl::EclAnmEvent;
    use crate::core::ecl::vm::{
        PRIMARY_CLAMP_POSITION, PRIMARY_MIRROR_MOVEMENT_X,
        SECONDARY_INTERACTION_TRIGGERED,
    };
    use crate::core::unsorted::fmath::{atan2_f, cos_f, sin_f};
    use crate::formats::ecl::operand::LOCAL_INT_0;

    struct Ins {
        time: i32,
        opcode: i16,
        mask: u16,
        args: Vec<u32>,
    }

    fn build_program(sub: &[Ins]) -> EclFile {
        let mut data = Vec::new();
        data.extend_from_slice(&crate::formats::ecl::VERSION.to_le_bytes());
        data.extend_from_slice(&1i16.to_le_bytes());
        data.extend_from_slice(&0i16.to_le_bytes());
        let sub_off = 12u32;
        data.extend_from_slice(&sub_off.to_le_bytes());
        for ins in sub {
            let size = 12 + 4 * ins.args.len();
            data.extend_from_slice(&ins.time.to_le_bytes());
            data.extend_from_slice(&ins.opcode.to_le_bytes());
            data.extend_from_slice(&(size as u16).to_le_bytes());
            data.push(0);
            data.push(0xff);
            data.extend_from_slice(&ins.mask.to_le_bytes());
            for arg in &ins.args {
                data.extend_from_slice(&arg.to_le_bytes());
            }
        }
        EclFile::parse(data).expect("enemy test ecl")
    }

    fn working_enemy_program() -> EclFile {
        build_program(&[
            Ins {
                time: 0,
                opcode: 6,
                mask: 1,
                args: vec![LOCAL_INT_0 as u32, 77],
            },
            Ins {
                time: 1,
                opcode: 6,
                mask: 1,
                args: vec![LOCAL_INT_0 as u32, 88],
            },
            Ins {
                time: 2,
                opcode: 1,
                mask: 0,
                args: vec![],
            },
        ])
    }

    fn defaults() -> (GameManager, Rng, EclTiming) {
        let mut gm = GameManager::default();
        gm.speed = 1.0;
        gm.instruction_mask = 0xff;
        (gm, Rng::new(1), EclTiming::default())
    }

    fn request(subroutine: i32, x: f32, y: f32, life: i32) -> EnemyTimelineSpawn {
        EnemyTimelineSpawn {
            opcode: 0,
            subroutine,
            position: Float3::new(x, y, 0.0),
            life,
            defeat_token_type: 2,
            score: 500,
            mirror_movement_x: 0,
            use_opposing_ecl_manager: 0,
            item_drop_count: None,
            item_drop_extra_count: None,
            set_movement_flag: false,
        }
    }

    #[test]
    fn spawn_template_matches_initial_defaults() {
        let manager = EnemyManager::new(0);
        let t = &manager.spawn_template;
        assert_eq!(t.runtime.primary_flags, 0x4D);
        assert_eq!(t.runtime.life, 1);
        assert_eq!(t.runtime.score, 100);
        assert_eq!(t.runtime.pending_subroutine_id, -1);
        assert_eq!(t.runtime.hitbox_dimensions, Float3::new(24.0, 24.0, 24.0));
        assert_eq!(t.runtime.life_callback_thresholds, [-1; 4]);
        assert_eq!(t.runtime.move_left_anm, -1);
        assert_eq!(t.runtime.move_right_anm, -1);
        assert_eq!(t.runtime.idle_initial_anm, -1);
        assert_eq!(t.runtime.minimum_player_distance_squared, 1024.0);
        assert_eq!(t.runtime.death_callback_sub_id, -1);
        assert_eq!(t.runtime.timer_callback_threshold, -1);
        assert_eq!(t.runtime.bullet_rank_speed_low, -0.15);
        assert_eq!(t.runtime.bullet_rank_speed_high, 0.15);
        assert_eq!(t.runtime.bullet_descriptor.spawn_sound, 7);
        assert_eq!(t.runtime.bullet_descriptor.transform_sound, 25);
        assert!(!manager.enemies[0].is_active());
    }

    #[test]
    fn spawn_enemy_record_allocates_runs_ecl_and_applies_modifiers() {
        let mut program = working_enemy_program();
        let mut manager = EnemyManager::new(0);
        let (mut gm, mut rng, timing) = defaults();
        let mut spawn = request(0, 10.0, 20.0, 30);
        spawn.mirror_movement_x = 1;
        spawn.item_drop_count = Some(4);
        spawn.item_drop_extra_count = Some(5);
        spawn.set_movement_flag = true;
        let index = manager
            .spawn_enemy_record(&mut program, &mut gm, &mut rng, timing, &spawn)
            .expect("spawn");
        assert_eq!(index, 0);
        assert!(!manager.spawn_failure);
        let enemy = &manager.enemies[0];
        assert!(enemy.is_active());
        assert_eq!(enemy.sequence_index, 0);
        assert_eq!(enemy.runtime.position.x, -10.0);
        assert_eq!(enemy.runtime.position.y, 20.0);
        assert_eq!(enemy.runtime.primary_flags & (1 << 15), 1 << 15);
        assert_eq!(enemy.runtime.life, 30);
        assert_eq!(enemy.runtime.max_life, 30);
        assert_eq!(enemy.runtime.phase_starting_life, 30);
        assert_eq!(enemy.runtime.item_drop_type, 2);
        assert_eq!(enemy.runtime.score, 500);
        assert_eq!(enemy.runtime.item_drop_count, 4);
        assert_eq!(enemy.runtime.item_drop_extra_count, 5);
        assert_eq!(enemy.runtime.secondary_flags & (1 << 9), 1 << 9);
        assert_eq!(enemy.runtime.context.int_variables_1c[0], 77);
        assert_eq!(enemy.runtime.context.time.current, 1);

        let second = request(0, 1.0, 2.0, -1);
        let index2 = manager
            .spawn_enemy_record(&mut program, &mut gm, &mut rng, timing, &second)
            .expect("second spawn");
        assert_eq!(index2, 1);
        assert_eq!(manager.enemies[1].sequence_index, 1);
        assert_eq!(manager.enemies[1].runtime.life, 1);
    }

    #[test]
    fn spawn_enemy_copies_initial_context_and_reapplies_life() {
        let mut program = build_program(&[
            Ins {
                time: 0,
                opcode: 6,
                mask: 1,
                args: vec![LOCAL_INT_0 as u32, 5],
            },
            Ins {
                time: 1,
                opcode: 1,
                mask: 0,
                args: vec![],
            },
        ]);
        let mut manager = EnemyManager::new(1);
        let (mut gm, mut rng, timing) = defaults();
        let mut source = EclContext::default();
        source.int_variables_1c[0] = 99;
        source.float_variables_3c[1] = 2.5;
        let spawn = request(0, 3.0, 4.0, 20);
        let index = manager
            .spawn_enemy(&mut program, &mut gm, &mut rng, timing, &spawn, Some(&source))
            .expect("spawn");
        let enemy = &manager.enemies[index];
        assert_eq!(enemy.runtime.position.x, 3.0);
        assert_eq!(enemy.runtime.context.int_variables_1c[0], 5);
        assert_eq!(enemy.runtime.context.float_variables_3c[1], 2.5);
        assert_eq!(enemy.runtime.life, 20);
    }

    #[test]
    fn spawn_failure_on_terminate_and_pool_exhaustion() {
        let mut terminating = build_program(&[Ins {
            time: 0,
            opcode: 1,
            mask: 0,
            args: vec![],
        }]);
        let mut manager = EnemyManager::new(0);
        let (mut gm, mut rng, timing) = defaults();
        let spawn = request(0, 0.0, 0.0, 10);
        assert!(manager
            .spawn_enemy_record(&mut terminating, &mut gm, &mut rng, timing, &spawn)
            .is_none());
        assert!(manager.spawn_failure);
        assert!(!manager.enemies[0].is_active());

        let mut program = working_enemy_program();
        let mut manager = EnemyManager::new(0);
        for i in 0..ENEMY_ACTIVE_SLOTS {
            assert_eq!(
                manager
                    .spawn_enemy_record(&mut program, &mut gm, &mut rng, timing, &spawn),
                Some(i)
            );
        }
        assert!(manager
            .spawn_enemy_record(&mut program, &mut gm, &mut rng, timing, &spawn)
            .is_none());
        assert!(manager.spawn_failure);
        manager.reset_for_gameplay_cleanup();
        assert!(manager.enemies.iter().all(|enemy| !enemy.is_active()));
    }

    #[test]
    fn consume_timeline_spawns_allocates_real_enemies() {
        let mut program = working_enemy_program();
        let mut manager = EnemyManager::new(0);
        let (mut gm, mut rng, timing) = defaults();
        let mut host = EnemyTimelineHost::default();
        host.spawns.push(request(0, 5.0, 6.0, 12));
        host.spawns.push(request(0, 7.0, 8.0, 14));
        let indices = manager.consume_timeline_spawns(&mut program, &mut gm, &mut rng, timing, &mut host);
        assert_eq!(indices, vec![Some(0), Some(1)]);
        assert!(host.spawns.is_empty());
        assert_eq!(manager.enemies[1].runtime.life, 14);
    }

    #[test]
    fn opposing_ecl_spawn_is_reported_as_pending() {
        let mut program = working_enemy_program();
        let mut manager = EnemyManager::new(0);
        let (mut gm, mut rng, timing) = defaults();
        let mut spawn = request(0, 0.0, 0.0, 10);
        spawn.use_opposing_ecl_manager = 1;
        assert!(manager
            .spawn_enemy(&mut program, &mut gm, &mut rng, timing, &spawn, None)
            .is_none());
        assert!(manager.spawn_failure);
    }
    #[test]
    fn integrate_motion_handles_mirror_and_interaction_velocity() {
        let mut enemy = Enemy::default();
        enemy.runtime.position = Float3::new(1.0, 2.0, 0.0);
        enemy.runtime.previous_position = Float3::new(0.0, 0.0, 0.0);
        enemy.runtime.velocity = Float3::new(3.0, 4.0, 5.0);
        enemy.integrate_motion(0.5);
        assert_eq!(enemy.runtime.displacement_floats, [1.0, 2.0, 0.0]);
        assert_eq!(enemy.runtime.previous_position, Float3::new(1.0, 2.0, 0.0));
        assert_eq!(enemy.runtime.position.x, 2.5);
        assert_eq!(enemy.runtime.position.y, 4.0);

        enemy.runtime.primary_flags |= PRIMARY_MIRROR_MOVEMENT_X;
        enemy.integrate_motion(0.5);
        assert_eq!(enemy.runtime.position.x, 1.0);
        assert_eq!(enemy.runtime.position.y, 6.0);

        enemy.runtime.secondary_flags |= SECONDARY_INTERACTION_TRIGGERED;
        enemy.runtime.alternate_velocity = Float3::new(10.0, 20.0, 0.0);
        enemy.integrate_motion(0.5);
        assert_eq!(enemy.runtime.position.x, 6.0);
        assert_eq!(enemy.runtime.position.y, 16.0);
    }

    #[test]
    fn post_ecl_movement_updates_polar_and_orbit_modes() {
        let mut enemy = Enemy::default();
        let (mut gm, _, timing) = defaults();
        gm.speed = 1.0;
        enemy.runtime.primary_flags = 1 | (1 << 9);
        enemy.runtime.movement_angle = 0.5;
        enemy.runtime.angular_velocity = 1.0;
        enemy.runtime.acceleration = 2.0;
        enemy.runtime.speed = 1.0;
        enemy.runtime.movement_duration = 2;
        enemy.runtime.movement_timer.set_current(2);
        enemy.update_movement_post_ecl(&gm, timing);
        assert!((enemy.runtime.movement_angle - 1.5).abs() < 1e-5);
        assert!((enemy.runtime.speed - 3.0).abs() < 1e-5);
        assert!((enemy.runtime.velocity.x - cos_f(1.5) * 3.0).abs() < 1e-5);
        assert!((enemy.runtime.velocity.y - sin_f(1.5) * 3.0).abs() < 1e-5);
        assert_eq!(enemy.runtime.velocity.z, 0.0);
        assert_eq!(enemy.runtime.movement_timer.current, 1);
        assert_eq!((enemy.runtime.primary_flags >> 9) & 3, 1);
        enemy.update_movement_post_ecl(&gm, timing);
        assert_eq!(enemy.runtime.movement_timer.current, 0);
        assert_eq!((enemy.runtime.primary_flags >> 9) & 3, 0);

        let mut orbit = Enemy::default();
        orbit.runtime.primary_flags = 1 | (3 << 9);
        orbit.runtime.orbit_angle = 0.5;
        orbit.runtime.orbit_angular_velocity = 1.0;
        orbit.runtime.orbit_radius = 10.0;
        orbit.runtime.radial_velocity = 2.0;
        orbit.runtime.movement_origin = Float3::new(5.0, 6.0, 0.0);
        orbit.runtime.position = Float3::new(1.0, 2.0, 0.0);
        orbit.runtime.movement_duration = 0;
        orbit.update_movement_post_ecl(&gm, timing);
        assert!((orbit.runtime.orbit_angle - 1.5).abs() < 1e-5);
        assert!((orbit.runtime.orbit_radius - 12.0).abs() < 1e-5);
        let expected_x = cos_f(1.5) * 12.0 + 5.0 - 1.0;
        let expected_y = sin_f(1.5) * 12.0 + 6.0 - 2.0;
        assert!((orbit.runtime.velocity.x - expected_x).abs() < 1e-5);
        assert!((orbit.runtime.velocity.y - expected_y).abs() < 1e-5);
        assert!((orbit.runtime.movement_angle - atan2_f(expected_y, expected_x)).abs() < 1e-5);
    }

    #[test]
    fn post_ecl_interpolated_movement_snaps_and_clears_mode() {
        let mut enemy = Enemy::default();
        let (mut gm, _, timing) = defaults();
        gm.speed = 1.0;
        enemy.runtime.primary_flags = 1 | (2 << 9);
        enemy.runtime.movement_origin = Float3::new(10.0, 20.0, 0.0);
        enemy.runtime.movement_delta_floats = [30.0, 40.0, 0.0];
        enemy.runtime.movement_duration = 4;
        enemy.runtime.movement_timer.set_current(4);
        enemy.update_movement_post_ecl(&gm, timing);
        assert!((enemy.runtime.velocity.x - 17.5).abs() < 1e-5);
        assert!((enemy.runtime.velocity.y - 30.0).abs() < 1e-5);
        assert_eq!(enemy.runtime.movement_timer.current, 3);
        for _ in 0..3 {
            enemy.update_movement_post_ecl(&gm, timing);
        }
        assert_eq!(enemy.runtime.movement_timer.current, 0);
        assert_eq!(enemy.runtime.position, Float3::new(40.0, 60.0, 0.0));
        assert_eq!(enemy.runtime.velocity, Float3::default());
        assert_eq!((enemy.runtime.primary_flags >> 9) & 3, 0);

        // Easing IN_QUAD (mode bit field =1) squares progress; mirror flips X.
        let mut eased = Enemy::default();
        eased.runtime.primary_flags = 1 | (2 << 9) | (1 << 11);
        eased.runtime.movement_origin = Float3::new(0.0, 0.0, 0.0);
        eased.runtime.movement_delta_floats = [10.0, 0.0, 0.0];
        eased.runtime.movement_duration = 2;
        eased.runtime.movement_timer.set_current(2);
        eased.update_movement_post_ecl(&gm, timing);
        // timer 1 -> progress 0.5 -> eased 0.25 -> velocity.x 2.5
        assert!((eased.runtime.velocity.x - 2.5).abs() < 1e-5);
        eased.runtime.movement_timer.set_current(2);
        eased.runtime.primary_flags |= PRIMARY_MIRROR_MOVEMENT_X;
        eased.update_movement_post_ecl(&gm, timing);
        assert!((eased.runtime.velocity.x + 2.5).abs() < 1e-5);
    }

    #[test]
    fn world_position_clamp_and_facing_anm_events() {
        let mut enemy = Enemy::default();
        enemy.runtime.primary_flags = 1 | PRIMARY_CLAMP_POSITION;
        enemy.runtime.movement_lower_bounds.x = 0.0;
        enemy.runtime.movement_lower_bounds.y = 0.0;
        enemy.runtime.movement_upper_bounds.x = 10.0;
        enemy.runtime.movement_upper_bounds.y = 20.0;
        enemy.runtime.position = Float3::new(-5.0, 30.0, 5.0);
        enemy.clamp_pos();
        assert_eq!(enemy.runtime.position, Float3::new(0.0, 20.0, 5.0));
        enemy.runtime.position_offset = Float3::new(1.0, 2.0, 3.0);
        enemy.update_world_position();
        assert_eq!(enemy.runtime.world_position, Float3::new(1.0, 22.0, 0.0));

        let mut facing = Enemy::default();
        facing.runtime.primary_flags = 1;
        facing.runtime.life = 1;
        facing.runtime.move_left_anm = 5;
        facing.runtime.move_right_anm = 6;
        facing.runtime.idle_initial_anm = 4;
        facing.runtime.idle_from_left_anm = 7;
        facing.runtime.idle_from_right_anm = 8;
        facing.runtime.anm_direction = -1;
        facing.runtime.velocity.x = -1.0;
        facing.update_facing_anm();
        assert_eq!(facing.runtime.anm_direction, 1);
        assert_eq!(
            facing.runtime.anm_events,
            vec![EclAnmEvent::SetMainScript {
                alternate: false,
                script: 5
            }]
        );
        facing.runtime.velocity.x = 1.0;
        facing.update_facing_anm();
        assert_eq!(facing.runtime.anm_direction, 2);
        assert_eq!(
            facing.runtime.anm_events.last(),
            Some(&EclAnmEvent::SetMainScript {
                alternate: false,
                script: 6
            })
        );
        facing.runtime.velocity.x = 0.0;
        facing.update_facing_anm();
        assert_eq!(facing.runtime.anm_direction, 0);
        assert_eq!(
            facing.runtime.anm_events.last(),
            Some(&EclAnmEvent::SetMainScript {
                alternate: false,
                script: 8
            })
        );
        // Initial idle uses idleInitialAnm when anmDirection is -1.
        let mut initial = Enemy::default();
        initial.runtime.life = 1;
        initial.runtime.move_left_anm = 1;
        initial.runtime.idle_initial_anm = 4;
        initial.runtime.anm_direction = -1;
        initial.update_facing_anm();
        assert_eq!(initial.runtime.anm_direction, 0);
        assert_eq!(
            initial.runtime.anm_events.last(),
            Some(&EclAnmEvent::SetMainScript {
                alternate: false,
                script: 4
            })
        );
    }

    fn build_schedule_program(timeline_blobs: &[Vec<u8>], sub_blob: Vec<u8>) -> EclFile {
        let mut data = Vec::new();
        data.extend_from_slice(&crate::formats::ecl::VERSION.to_le_bytes());
        data.extend_from_slice(&1i16.to_le_bytes()); // subroutine count
        data.extend_from_slice(&(timeline_blobs.len() as i16).to_le_bytes());
        let table_len = 8 + 4 * (1 + timeline_blobs.len());
        let mut cursor = table_len;
        let mut timeline_offsets = Vec::new();
        for blob in timeline_blobs {
            timeline_offsets.push(cursor);
            cursor += blob.len();
        }
        let sub_offset = cursor;
        for off in timeline_offsets {
            data.extend_from_slice(&(off as u32).to_le_bytes());
        }
        data.extend_from_slice(&(sub_offset as u32).to_le_bytes());
        for blob in timeline_blobs {
            data.extend_from_slice(blob);
        }
        data.extend_from_slice(&sub_blob);
        EclFile::parse(data).expect("schedule ecl")
    }

    fn sentinel_timeline() -> Vec<u8> {
        let mut blob = Vec::new();
        blob.extend_from_slice(&(-1i32).to_le_bytes());
        blob.extend_from_slice(&(-1i16).to_le_bytes());
        blob.push(8);
        blob.push(0);
        blob
    }

    #[test]
    fn schedule_setup_generates_table_and_selects_initial_timeline() {
        let program = build_schedule_program(
            &[sentinel_timeline(), sentinel_timeline()],
            vec![
                0, 0, 0, 0, 1, 0, 12, 0, 0, 0xff, 0, 0,
            ],
        );
        let mut manager = EnemyManager::new(0);
        let mut rng = Rng::new(7);
        let mut expected_rng = Rng::new(7);
        let mut expected_entries = [0u8; 256];
        for entry in &mut expected_entries {
            let base = expected_rng.u32_mod(2) as u8;
            let high = (expected_rng.u32_mod(2) as u8) << 7;
            *entry = base | high;
        }
        manager.added_callback(&program, &mut rng, 5);
        assert_eq!(manager.enemy_subroutine_schedule, expected_entries);
        assert_eq!(manager.schedule_index, 1);
        let entry = manager.enemy_subroutine_schedule[0];
        let expected_index = usize::from(entry & 0x7f);
        assert_eq!(
            manager.schedule_runtime.instruction_offset,
            program.timelines.get(expected_index).copied()
        );
        assert_eq!(manager.schedule_runtime.timer00.current, 0);
        assert_eq!(manager.schedule_runtime.delay_timer0c.current, 200);
        assert_eq!(manager.schedule_runtime.mirror_movement_x18, 0);
        assert_eq!(manager.special_attack_threshold, 200);

        let mut manager2 = EnemyManager::new(0);
        let mut rng2 = Rng::new(9);
        manager2.added_callback(&program, &mut rng2, 0);
        assert_eq!(manager2.special_attack_threshold, 160);
    }

    #[test]
    fn schedule_update_runs_timeline_and_consumes_spawn_into_pool() {
        let mut timeline = Vec::new();
        // Spawn opcode 0: sub=0, x=-64, y=-16, life=20, defeat=1, score=500.
        timeline.extend_from_slice(&0i32.to_le_bytes());
        timeline.extend_from_slice(&0i16.to_le_bytes());
        timeline.push(0x20);
        timeline.push(0xff);
        timeline.extend_from_slice(&0u32.to_le_bytes());
        timeline.extend_from_slice(&(-64.0f32).to_bits().to_le_bytes());
        timeline.extend_from_slice(&(-16.0f32).to_bits().to_le_bytes());
        timeline.extend_from_slice(&20u32.to_le_bytes());
        timeline.extend_from_slice(&1u32.to_le_bytes());
        timeline.extend_from_slice(&500u32.to_le_bytes());
        timeline.extend_from_slice(&sentinel_timeline());
        // Code subroutine: time 0 SET_INT local0=5; time 1 TERMINATE.
        let mut sub = Vec::new();
        sub.extend_from_slice(&0i32.to_le_bytes());
        sub.extend_from_slice(&6i16.to_le_bytes());
        sub.extend_from_slice(&20u16.to_le_bytes());
        sub.push(0);
        sub.push(0xff);
        sub.extend_from_slice(&1u16.to_le_bytes());
        sub.extend_from_slice(&(crate::formats::ecl::operand::LOCAL_INT_0 as u32).to_le_bytes());
        sub.extend_from_slice(&5u32.to_le_bytes());
        sub.extend_from_slice(&1i32.to_le_bytes());
        sub.extend_from_slice(&1i16.to_le_bytes());
        sub.extend_from_slice(&12u16.to_le_bytes());
        sub.push(0);
        sub.push(0xff);
        sub.extend_from_slice(&0u16.to_le_bytes());
        let mut program = build_schedule_program(&[timeline], sub);
        let mut manager = EnemyManager::new(0);
        let (mut gm, mut rng, timing) = defaults();
        let mut setup_rng = Rng::new(3);
        manager.added_callback(&program, &mut setup_rng, 0);
        manager.schedule_runtime.delay_timer0c.set_current(0);
        manager.update_schedule(&mut program, &mut gm, &mut rng, timing);
        assert_eq!(manager.enemies[0].runtime.position, Float3::new(-64.0, -16.0, 0.0));
        assert_eq!(manager.enemies[0].runtime.life, 20);
        assert_eq!(manager.enemies[0].runtime.score, 500);
        assert_eq!(manager.enemies[0].runtime.context.int_variables_1c[0], 5);
        assert!(manager.enemies[0].is_active());
        assert!(manager.timeline_host.spawns.is_empty());
        assert_eq!(manager.schedule_runtime.instruction_offset, None);
        assert_eq!(manager.schedule_runtime.timer00.current, 0);

        // Fetching the next schedule entry sets scheduleHighBit/mirror from
        // the entry's top bit and resets timer00.
        let next_entry = manager.enemy_subroutine_schedule[1];
        let expected_offset = program
            .timelines
            .get(usize::from(next_entry & 0x7f))
            .copied();
        manager.update_schedule(&mut program, &mut gm, &mut rng, timing);
        assert_eq!(manager.schedule_index, 2);
        assert_eq!(manager.schedule_runtime.instruction_offset, expected_offset);
        assert_eq!(manager.schedule_runtime.mirror_movement_x18, i32::from(next_entry >> 7));
        assert_eq!(manager.schedule_runtime.timer00.current, 0);
    }

    #[test]
    fn manager_update_runs_ecl_motion_counts_draw_groups_and_trails() {
        let mut program = working_enemy_program();
        let mut manager = EnemyManager::new(0);
        let (mut gm, mut rng, timing) = defaults();
        let spawn = request(0, 5.0, 6.0, 10);
        let index = manager
            .spawn_enemy_record(&mut program, &mut gm, &mut rng, timing, &spawn)
            .expect("spawn");
        assert_eq!(index, 0);
        assert_eq!(manager.enemies[0].runtime.context.int_variables_1c[0], 77);
        assert_eq!(manager.enemies[0].runtime.context.time.current, 1);
        manager.enemies[0].runtime.trail_flags = 1;
        manager.enemies[0].runtime.trail_history_length = 3;
        manager.enemies[0].runtime.trail_samples[0].position = Float3::new(1.0, 1.0, 0.0);
        manager.enemies[0].runtime.trail_samples[1].position = Float3::new(2.0, 2.0, 0.0);
        manager.enemies[0].runtime.update_world_position();
        let inputs = EnemyUpdateInputs {
            player_focus_active: false,
            player_update_state: 0,
            front_transition_active: true,
            front_blocked: false,
        };
        assert_eq!(
            manager.on_update(&mut program, &mut gm, &mut rng, timing, inputs),
            1
        );
        let enemy = &manager.enemies[0];
        assert_eq!(enemy.runtime.context.int_variables_1c[0], 88);
        assert_eq!(enemy.runtime.context.time.current, 2);
        assert_eq!(manager.side_timer, 1);
        assert_eq!(manager.active_enemy_count, 1);
        assert_eq!(manager.normal_enemy_count, 1);
        assert_eq!(manager.special_enemy_count, 0);
        assert_eq!(manager.reward_enemy_count, 0);
        assert_eq!(manager.first_active_enemy, Some(0));
        assert_eq!(manager.draw_group_heads[0], vec![0]);
        assert_eq!(manager.enemies[0].runtime.trail_samples[1].position, Float3::new(1.0, 1.0, 0.0));
        assert_eq!(manager.enemies[0].runtime.trail_samples[2].position, Float3::new(2.0, 2.0, 0.0));
        assert_eq!(manager.enemies[0].runtime.trail_samples[0].position, Float3::new(5.0, 6.0, 0.0));
        assert_eq!(manager.frame_timer.current, 1);

        assert_eq!(
            manager.on_update(&mut program, &mut gm, &mut rng, timing, inputs),
            1
        );
        assert!(!manager.enemies[0].is_active());
        // Counters are incremented before RunEcl; TERMINATE's continue leaves
        // the current-frame active count at 1 while skipping draw registration.
        assert_eq!(manager.active_enemy_count, 1);
        assert!(manager.draw_group_heads[0].is_empty());
    }

    #[test]
    fn manager_update_side_flag_draw_only_gate_skips_simulation() {
        let mut program = working_enemy_program();
        let mut manager = EnemyManager::new(0);
        let (mut gm, mut rng, timing) = defaults();
        manager.enemies[0] = Enemy::spawn_template();
        manager.enemies[0].runtime.side_index = 0;
        manager.enemies[0].runtime.life = 10;
        manager.enemies[0]
            .runtime
            .initialize_subroutine(&program, 0);
        gm.sides[0].flags = 1;
        let inputs = EnemyUpdateInputs {
            front_transition_active: true,
            ..Default::default()
        };
        assert_eq!(manager.on_update(&mut program, &mut gm, &mut rng, timing, inputs), 1);
        assert_eq!(manager.enemies[0].runtime.context.int_variables_1c[0], 0);
        assert_eq!(manager.active_enemy_count, 0);
        assert_eq!(manager.draw_group_heads[0], vec![0]);
        assert!(manager.enemies[0].is_active());

        // Side categories 1/2 still simulate under the time-stop side flag.
        manager.enemies[0].runtime.secondary_flags |= 1 << 10;
        manager.enemies[0].runtime.context.time.set_current(0);
        assert_eq!(manager.on_update(&mut program, &mut gm, &mut rng, timing, inputs), 1);
        assert_eq!(manager.enemies[0].runtime.context.int_variables_1c[0], 77);
        assert_eq!(manager.active_enemy_count, 1);
        assert_eq!(manager.special_enemy_count, 1);
    }

    #[test]
    fn manager_update_death_modes_score_effects_and_death_callback() {
        let mut program = working_enemy_program();
        let (mut gm, mut rng, timing) = defaults();
        let inputs = EnemyUpdateInputs {
            front_transition_active: true,
            ..Default::default()
        };
        let mut manager = EnemyManager::new(0);
        manager.enemies[0] = Enemy::spawn_template();
        manager.enemies[0].runtime.side_index = 0;
        manager.enemies[0].runtime.life = 0;
        manager.enemies[0].runtime.score = 500;
        manager.enemies[0].runtime.primary_flags |= 1 << 17;
        manager.enemies[0].runtime.update_world_position();
        manager.enemies[0]
            .runtime
            .initialize_subroutine(&program, 0);
        assert_eq!(manager.on_update(&mut program, &mut gm, &mut rng, timing, inputs), 1);
        assert_eq!(gm.sides[0].runtime.score, 50);
        assert_eq!(manager.enemies[0].runtime.life, 0);
        assert_eq!(manager.enemies[0].runtime.primary_flags & (1 << 2), 0);
        assert_eq!(manager.enemies[0].runtime.primary_flags & (1 << 3), 0);
        assert_eq!(manager.enemies[0].runtime.primary_flags & (1 << 6), 0);
        assert_ne!(manager.enemies[0].runtime.primary_flags & (1 << 20), 0);

        let mut manager3 = EnemyManager::new(0);
        manager3.enemies[0] = Enemy::spawn_template();
        manager3.enemies[0].runtime.life = 1;
        manager3.enemies[0].runtime.death_effect_variant0 = 1;
        manager3.enemies[0].runtime.primary_flags |= (3 << 17) | (1 << 8);
        manager3.enemies[0].runtime.position = Float3::new(9.0, 8.0, 0.0);
        manager3.enemies[0]
            .runtime
            .initialize_subroutine(&program, 0);
        assert_eq!(manager3.on_update(&mut program, &mut gm, &mut rng, timing, inputs), 1);
        assert_eq!(manager3.enemies[0].runtime.life, 1);
        assert_eq!((manager3.enemies[0].runtime.primary_flags >> 17) & 7, 0);
        assert_eq!(manager3.enemies[0].runtime.primary_flags & (1 << 3), 0);
        let effect_count = manager3.enemies[0]
            .runtime
            .host_events
            .iter()
            .filter(|event| matches!(event, EclHostEvent::SpawnEffect { id: 21, .. }))
            .count();
        assert_eq!(effect_count, 3);

        let mut manager_cb = EnemyManager::new(0);
        manager_cb.enemies[0] = Enemy::spawn_template();
        manager_cb.enemies[0].runtime.life = 0;
        manager_cb.enemies[0].runtime.score = 300;
        manager_cb.enemies[0].runtime.death_callback_sub_id = 0;
        manager_cb.enemies[0].runtime.shoot_interval_frames = 5;
        manager_cb.enemies[0].runtime.bullet_descriptor.spawn_sound = 99;
        manager_cb.enemies[0]
            .runtime
            .initialize_subroutine(&program, 0);
        let expected_desc = manager_cb.spawn_template.runtime.bullet_descriptor.clone();
        assert_eq!(
            manager_cb.on_update(&mut program, &mut gm, &mut rng, timing, inputs),
            1
        );
        let cb = &manager_cb.enemies[0].runtime;
        assert_eq!(cb.bullet_rank_speed_low, -0.5);
        assert_eq!(cb.bullet_rank_speed_high, 0.5);
        assert_eq!(cb.death_callback_sub_id, -1);
        assert_eq!(cb.shoot_interval_frames, 0);
        assert_eq!(cb.bullet_descriptor, expected_desc);
        assert_eq!(cb.life_callback_thresholds, [-1; 4]);
        assert_eq!(cb.timer_callback_threshold, -1);
        assert!(cb.context.current_instruction.is_some());
    }

    #[test]
    fn manager_update_special_attack_branch_spawns_primary_pattern_and_deactivates() {
        let mut program = working_enemy_program();
        let mut manager = EnemyManager::new(0);
        let (mut gm, mut rng, timing) = defaults();
        manager.special_attack_threshold = 10;
        manager.enemies[0] = Enemy::spawn_template();
        manager.enemies[0].runtime.side_index = 0;
        manager.enemies[0].runtime.life = 10;
        manager.enemies[0].runtime.position = Float3::new(4.0, 5.0, 0.0);
        manager.enemies[0].runtime.secondary_flags |= 1 << 12;
        manager.enemies[0].runtime.special_attack_timer.set_current(11);
        gm.rank_level = 5;
        gm.sides[0].character_id = 0;
        manager.enemies[0]
            .runtime
            .initialize_subroutine(&program, 0);
        let inputs = EnemyUpdateInputs {
            front_transition_active: true,
            ..Default::default()
        };
        assert_eq!(manager.on_update(&mut program, &mut gm, &mut rng, timing, inputs), 1);
        assert!(!manager.enemies[0].is_active());
        let primary = manager.enemies[0]
            .runtime
            .bullet_events
            .iter()
            .filter_map(|event| match event {
                EclBulletEvent::SpawnBulletPatternPrimary { descriptor } => Some(descriptor),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(primary.len(), 1);
        assert_eq!(primary[0].position, Float3::new(4.0, 5.0, 0.0));
        assert_eq!(primary[0].bullet_type, 1);
        assert_eq!(primary[0].count1, 3);
        assert!((primary[0].speed1 - 1.5).abs() < 1e-6);
        assert_eq!(primary[0].transform_flags, 4);
        assert_eq!(primary[0].color, 2);
    }

}

