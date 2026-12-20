//! Enemy spawn pool and lifecycle foundation (`EnemyManager::Initialize`,
//! `ResetForGameplayCleanup`, `SpawnEnemy`, `SpawnEnemyRecord`).

use crate::core::ecl_runtime::{EclContext, EclRuntime};
use crate::core::ecl_vm::EclTiming;
use crate::core::enemy_timeline::{EnemyTimelineHost, EnemyTimelineSpawn};
use crate::core::game_manager::GameManagerState;
use crate::core::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::types::Float3;
use crate::formats::ecl::EclFile;

pub const ENEMY_PHYSICAL_SLOTS: usize = 129;
pub const ENEMY_ACTIVE_SLOTS: usize = ENEMY_PHYSICAL_SLOTS - 1;
pub const ENEMY_FAILURE_SENTINEL_INDEX: usize = ENEMY_ACTIVE_SLOTS;

/// One enemy pool record. Runtime ECL/operand state lives in `runtime`; the
/// spawn/reward fields that are not ECL operands yet live alongside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Enemy {
    pub runtime: EclRuntime,
    pub sequence_index: i32,
    pub defeat_token_type: i8,
    pub max_life: i32,
    pub phase_starting_life: i32,
    pub item_drop_count: i32,
    pub item_drop_extra_count: i32,
    pub death_effect_variant0: i8,
    pub death_effect_variant1: u8,
    pub death_effect_variant2: u8,
    pub death_callback_sub_id: i16,
    pub shoot_interval_frames: i32,
    pub shoot_interval_timer: ZunTimer,
    pub shoot_offset: Float3,
    pub selected_laser_slot: i32,
    pub damage_flash_timer: u8,
    pub bullet_rank_speed_low: f32,
    pub bullet_rank_speed_high: f32,
    pub bullet_spawn_sound: i32,
    pub bullet_transform_sound: i32,
    pub timer_callback_threshold: i32,
    pub display_color: u32,
    pub damage_reduction_timer: i32,
}

impl Default for Enemy {
    fn default() -> Self {
        Self {
            runtime: EclRuntime::default(),
            sequence_index: 0,
            defeat_token_type: 0,
            max_life: 0,
            phase_starting_life: 0,
            item_drop_count: 0,
            item_drop_extra_count: 0,
            death_effect_variant0: 0,
            death_effect_variant1: 0,
            death_effect_variant2: 0,
            death_callback_sub_id: 0,
            shoot_interval_frames: 0,
            shoot_interval_timer: ZunTimer::default(),
            shoot_offset: Float3::default(),
            selected_laser_slot: 0,
            damage_flash_timer: 0,
            bullet_rank_speed_low: 0.0,
            bullet_rank_speed_high: 0.0,
            bullet_spawn_sound: 0,
            bullet_transform_sound: 0,
            timer_callback_threshold: 0,
            display_color: 0,
            damage_reduction_timer: 0,
        }
    }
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

        self.sequence_index = 0;
        self.defeat_token_type = 0;
        self.max_life = 0;
        self.phase_starting_life = 0;
        self.item_drop_count = 0;
        self.item_drop_extra_count = 0;
        self.death_effect_variant0 = 0;
        self.death_effect_variant1 = 0;
        self.death_effect_variant2 = 0;
        self.death_callback_sub_id = -1;
        self.shoot_interval_frames = 0;
        self.shoot_interval_timer = ZunTimer::default();
        self.shoot_offset = Float3::default();
        self.selected_laser_slot = 0;
        self.damage_flash_timer = 0;
        self.bullet_rank_speed_low = -0.15;
        self.bullet_rank_speed_high = 0.15;
        self.bullet_spawn_sound = 7;
        self.bullet_transform_sound = 25;
        self.timer_callback_threshold = -1;
        self.display_color = 0;
        self.damage_reduction_timer = 0;
    }

    pub fn is_active(&self) -> bool {
        self.runtime.primary_flags & 1 != 0
    }
}

#[derive(Clone, Debug)]
pub struct EnemyManager {
    pub side_index: i32,
    pub spawn_template: Enemy,
    pub enemies: Vec<Enemy>,
    pub spawn_failure: bool,
}

impl EnemyManager {
    pub fn new(side_index: i32) -> Self {
        Self {
            side_index,
            spawn_template: Enemy::spawn_template(),
            enemies: (0..ENEMY_ACTIVE_SLOTS).map(|_| Enemy::default()).collect(),
            spawn_failure: false,
        }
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
        game_manager: &mut GameManagerState,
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
        enemy.defeat_token_type = spawn.defeat_token_type as i8;
        if reapply_life && spawn.life >= 0 {
            enemy.runtime.life = spawn.life;
        }
        if spawn.score >= 0 {
            enemy.runtime.score = spawn.score;
        }
        enemy.max_life = enemy.runtime.life;
        enemy.phase_starting_life = enemy.runtime.life;
        if let Some(count) = spawn.item_drop_count {
            enemy.item_drop_count = count;
        }
        if let Some(count) = spawn.item_drop_extra_count {
            enemy.item_drop_extra_count = count;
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
        game_manager: &mut GameManagerState,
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
        game_manager: &mut GameManagerState,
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
        game_manager: &mut GameManagerState,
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

    fn defaults() -> (GameManagerState, Rng, EclTiming) {
        let mut gm = GameManagerState::default();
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
        assert_eq!(t.death_callback_sub_id, -1);
        assert_eq!(t.timer_callback_threshold, -1);
        assert_eq!(t.bullet_rank_speed_low, -0.15);
        assert_eq!(t.bullet_rank_speed_high, 0.15);
        assert_eq!(t.bullet_spawn_sound, 7);
        assert_eq!(t.bullet_transform_sound, 25);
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
        assert_eq!(enemy.max_life, 30);
        assert_eq!(enemy.phase_starting_life, 30);
        assert_eq!(enemy.defeat_token_type, 2);
        assert_eq!(enemy.runtime.score, 500);
        assert_eq!(enemy.item_drop_count, 4);
        assert_eq!(enemy.item_drop_extra_count, 5);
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
}
