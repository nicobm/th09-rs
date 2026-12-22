#![allow(clippy::field_reassign_with_default)]
//! ExAttack controller and attack family callbacks (types 0..14 translated in
//! this slice). Platform-free: bullet-pattern, enemy, ANM and audio requests
//! are emitted as [`ExAttackEvent`] values while player collision queries and
//! game-manager state are updated directly.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_6, PI};

use crate::core::sprite::Sprite;
use crate::core::bullet::{BulletSpawnDescriptor, BulletTransformRecord};
use crate::core::gamemanager::GameManager;
use crate::core::player::{PlayerFrameInputs, PlayerRenderOrigin, PlayerState};
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float3, TWO_PI, wrap_add};

pub const EX_ATTACK_RECORD_CAPACITY: usize = 256;
pub const EX_ATTACK_SENTINEL_INDEX: usize = 256;
pub const SOUND_EX_ATTACK: i32 = 45;
pub const SOUND_LASER_0: i32 = 16;
pub const EFFECT_SPECIAL_ATTACK_TRAIL: i32 = 9;

pub const EX_ATTACK_BASE_LIMIT_TABLE: [i32; 21] = [
    9, 8, 11, 20, 15, 25, 9, 9, 10, 10, 20, 10, 9, 10, 10, 10, 20, 20, 20, 20, 20,
];
pub const EX_ATTACK_DIFFICULTY_SCALE_TABLE: [i32; 15] = [
    1, 1, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1,
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExAttackVertex {
    pub pos: Float3,
    pub rhw: f32,
    pub diffuse: u32,
    pub u: f32,
    pub v: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ExAttackFanVertex {
    pub pos: Float3,
    pub rhw: f32,
    pub diffuse: u32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CommonExtra {
    pub state: i32,
    pub motion04: Float3,
    pub point10: Float3,
    pub point1c: Float3,
    pub point28: Float3,
    pub point34: Float3,
    pub spawn40: Float3,
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct History32Extra {
    pub state: i32,
    pub motion04: Float3,
    pub history10: [Float3; 32],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vector5Extra {
    pub state: i32,
    pub vector04: Float3,
    pub vector10: Float3,
    pub point1c: Float3,
    pub point28: Float3,
    pub control34: Float3,
    pub control40: Float3,
    pub spawn4c: Float3,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RotatingExtra {
    pub state: i32,
    pub toggle04: i32,
    pub angle08: f32,
    pub angle0c: f32,
    pub angular_velocity10: f32,
    pub motion14: Float3,
    pub point20: Float3,
    pub point2c: Float3,
    pub control38: Float3,
    pub control44: Float3,
    pub spawn50: Float3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FanExtra {
    pub state: i32,
    pub motion04: Float3,
    pub point10: Float3,
    pub point1c: Float3,
    pub point28: Float3,
    pub point34: Float3,
    pub spawn40: Float3,
    pub draw_pending4c: i32,
    pub value50: f32,
    pub center_fan54: [ExAttackFanVertex; 33],
    pub fan_groups2e8: [[ExAttackFanVertex; 33]; 4],
    pub random_d38: [[f32; 33]; 4],
}

impl Default for FanExtra {
    fn default() -> Self {
        Self {
            state: 0,
            motion04: Float3::default(),
            point10: Float3::default(),
            point1c: Float3::default(),
            point28: Float3::default(),
            point34: Float3::default(),
            spawn40: Float3::default(),
            draw_pending4c: 0,
            value50: 0.0,
            center_fan54: [ExAttackFanVertex::default(); 33],
            fan_groups2e8: [[ExAttackFanVertex::default(); 33]; 4],
            random_d38: [[0.0; 33]; 4],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scalar16Extra {
    pub state: i32,
    pub motion04: Float3,
    pub scalar10: f32,
    pub point14: Float3,
    pub point20: Float3,
    pub control2c: Float3,
    pub control38: Float3,
    pub spawn44: Float3,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Type17Extra {
    pub state: i32,
    pub scalar04: f32,
    pub scalar08: f32,
    pub scalar0c: f32,
    pub point10: Float3,
    pub point1c: Float3,
    pub control28: Float3,
    pub control34: Float3,
    pub spawn40: Float3,
    pub variant4c: i16,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Type18Extra {
    pub state: i32,
    pub motion04: Float3,
    pub point10: Float3,
    pub point1c: Float3,
    pub control28: Float3,
    pub control34: Float3,
    pub spawn40: Float3,
    pub angle4c: f32,
    pub speed50: f32,
    pub reflected54: i32,
    pub trail_positions58: [Float3; 16],
    pub trail_angles118: [f32; 16],
}

impl Default for Type18Extra {
    fn default() -> Self {
        Self {
            state: 0,
            motion04: Float3::default(),
            point10: Float3::default(),
            point1c: Float3::default(),
            control28: Float3::default(),
            control34: Float3::default(),
            spawn40: Float3::default(),
            angle4c: 0.0,
            speed50: 0.0,
            reflected54: 0,
            trail_positions58: [Float3::default(); 16],
            trail_angles118: [0.0; 16],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RingExtra {
    pub state: i32,
    pub motion04: Float3,
    pub point10: Float3,
    pub point1c: Float3,
    pub control28: Float3,
    pub control34: Float3,
    pub spawn40: Float3,
    pub vertices4c: [ExAttackVertex; 33],
    pub history3e8: [Float3; 33],
    pub magnitudes578: [f32; 32],
    pub angular_steps5fc: [f32; 32],
    pub drift67c: f32,
    pub drift680: f32,
    pub draw_pending684: i32,
    pub angle688: f32,
}

impl Default for RingExtra {
    fn default() -> Self {
        Self {
            state: 0,
            motion04: Float3::default(),
            point10: Float3::default(),
            point1c: Float3::default(),
            control28: Float3::default(),
            control34: Float3::default(),
            spawn40: Float3::default(),
            vertices4c: [ExAttackVertex::default(); 33],
            history3e8: [Float3::default(); 33],
            magnitudes578: [0.0; 32],
            angular_steps5fc: [0.0; 32],
            drift67c: 0.0,
            drift680: 0.0,
            draw_pending684: 0,
            angle688: 0.0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Type20Extra {
    pub state: i32,
    pub motion04: Float3,
    pub point10: Float3,
    pub point1c: Float3,
    pub control28: Float3,
    pub control34: Float3,
    pub spawn40: Float3,
    pub speed4c: f32,
    pub angle50: f32,
    pub angle_step54: f32,
    pub counter58: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExAttackExtra {
    Common(CommonExtra),
    History32(Box<History32Extra>),
    Vector5(Vector5Extra),
    Rotating(RotatingExtra),
    Fan(Box<FanExtra>),
    Scalar16(Scalar16Extra),
    Type17(Type17Extra),
    Type18(Box<Type18Extra>),
    Ring(Box<RingExtra>),
    Type20(Type20Extra),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExAttack {
    pub draw_list_index: i32,
    pub opponent_side: i32,
    pub side: i32,
    pub active: bool,
    pub header_state: i32,
    pub timer: ZunTimer,
    pub vms: Vec<Sprite>,
    pub position: Float3,
    pub parameter: i32,
    pub rotation: f32,
    pub parameter_record: Option<usize>,
    pub parameter_vector: Option<Float3>,
    pub type_id: i32,
    pub extra: Option<ExAttackExtra>,
}

impl Default for ExAttack {
    fn default() -> Self {
        Self {
            draw_list_index: 0,
            opponent_side: 0,
            side: 0,
            active: false,
            header_state: 0,
            timer: ZunTimer::new(),
            vms: Vec::new(),
            position: Float3::default(),
            parameter: 0,
            rotation: 0.0,
            parameter_record: None,
            parameter_vector: None,
            type_id: 0,
            extra: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExAttackEvent {
    PlaySound { id: i32, pan: i32 },
    ExecuteEffectAnmScript { side: usize, vm_count: usize, script: i32 },
    ExecutePlayerAnmScript { side: usize, vm_index: usize, script: i32 },
    SpawnEnemyUsingOpposingEcl {
        side: usize,
        subroutine: i32,
        position: Float3,
        life: i32,
        defeat_token_type: i8,
        score: i32,
        initial_variables: [i32; 30],
    },
    SpawnBulletPatternPrimary {
        side: usize,
        descriptor: BulletSpawnDescriptor,
    },
    SpawnBulletPatternSecondary {
        side: usize,
        descriptor: BulletSpawnDescriptor,
    },
    SpawnEffect {
        side: usize,
        id: i32,
        position: Float3,
        count: i32,
        color: u32,
    },
    ExecuteMainVm { record_index: usize, vm_index: usize },
    ReleaseRecord { record_index: usize, type_id: i32 },
    DrawTriangleFan { record_index: usize, vertex_count: u32 },
    DrawLineStrip { record_index: usize, group: usize },
    DrawTexturedTriangleFan { record_index: usize, vertex_count: u32 },
    ConvertNearbyBullets {
        record_index: usize,
        side: usize,
        position: Float3,
        radius_squared: f32,
        primary: bool,
    },
}

pub struct ExAttackManagerContext<'a> {
    pub game_manager: &'a mut GameManager,
    pub players: &'a mut [PlayerState; 2],
    pub rng: &'a mut Rng,
    pub frame_inputs: &'a PlayerFrameInputs,
    pub render_origins: [PlayerRenderOrigin; 2],
}

impl ExAttackManagerContext<'_> {
    fn transform_x(&self, side: i32, value: f32) -> f32 {
        let origin = self
            .render_origins
            .get(side as usize)
            .copied()
            .unwrap_or_default();
        self.game_manager.transform_popup_x(origin.x, value)
    }

    fn transform_y(&self, side: i32, value: f32) -> f32 {
        let origin = self
            .render_origins
            .get(side as usize)
            .copied()
            .unwrap_or_default();
        self.game_manager.transform_popup_y(origin.y, value)
    }

    fn inverse_x(&self, side: i32, value: f32) -> f32 {
        let origin = self
            .render_origins
            .get(side as usize)
            .copied()
            .unwrap_or_default();
        self.game_manager.inverse_transform_popup_x(origin.x, value)
    }

    fn inverse_y(&self, side: i32, value: f32) -> f32 {
        let origin = self
            .render_origins
            .get(side as usize)
            .copied()
            .unwrap_or_default();
        self.game_manager.inverse_transform_popup_y(origin.y, value)
    }

    fn player_position(&self, side: i32) -> Float3 {
        self.players
            .get(side as usize)
            .map_or(Float3::default(), |player| player.position)
    }

    fn player(&mut self, side: i32) -> &mut PlayerState {
        let index = usize::try_from(side).unwrap_or(0) & 1;
        &mut self.players[index]
    }

    fn check_bullet_collision(&mut self, side: i32, position: Float3, size: Float3) -> i32 {
        let index = usize::try_from(side).unwrap_or(0) & 1;
        let mut inputs = self.frame_inputs.clone();
        inputs.render_origin = self.render_origins.get(index).copied().unwrap_or_default();
        self.players[index].check_bullet_collision(
            position,
            size,
            None,
            self.game_manager,
            self.rng,
            &inputs,
        )
    }

    fn polar_with_origin(&self, side: i32, angle: f32, magnitude: f32) -> Float3 {
        let p = crate::core::unsorted::fmath::polar(angle, magnitude);
        Float3::new(self.transform_x(side, p[0]), self.transform_y(side, p[1]), 0.0)
    }
}

pub struct ExAttackManager {
    pub side_limits: [i32; 2],
    pub active_counts: [i32; 2],
    pub records: Vec<ExAttack>,
    pub draw_lists: [Vec<usize>; 3],
    pub events: Vec<ExAttackEvent>,
}

impl Default for ExAttackManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ExAttackManager {
    pub fn new() -> Self {
        Self {
            side_limits: [0, 0],
            active_counts: [0, 0],
            records: (0..=EX_ATTACK_RECORD_CAPACITY)
                .map(|_| ExAttack::default())
                .collect(),
            draw_lists: [Vec::new(), Vec::new(), Vec::new()],
            events: Vec::new(),
        }
    }

    /// `ExAttackManager::AddedCallback`.
    pub fn added_callback(&mut self, game_manager: &GameManager) {
        for (side, limit) in self.side_limits.iter_mut().enumerate() {
            let selector = usize::try_from(
                game_manager
                    .sides
                    .get(side)
                    .map_or(0, |s| s.character_id),
            )
            .unwrap_or(0);
            let base = EX_ATTACK_BASE_LIMIT_TABLE
                .get(selector)
                .copied()
                .unwrap_or(9);
            let scale = EX_ATTACK_DIFFICULTY_SCALE_TABLE
                .get(selector)
                .copied()
                .unwrap_or(1);
            *limit = scale
                .wrapping_mul(game_manager.difficulty)
                .wrapping_add(base);
        }
        self.reset();
    }

    /// `ExAttackManager::Release`/`ResetExAttackRecords`.
    pub fn reset(&mut self) {
        let mut index = 0usize;
        while index < EX_ATTACK_RECORD_CAPACITY {
            if self.records[index].active {
                let type_id = self.records[index].type_id;
                if type_id % 27 == 4 {
                    self.events.push(ExAttackEvent::ReleaseRecord {
                        record_index: index,
                        type_id,
                    });
                }
                self.records[index] = ExAttack::default();
            }
            index += 1;
        }
        self.active_counts = [0, 0];
        for list in &mut self.draw_lists {
            list.clear();
        }
    }

    fn emit_sound(&mut self, id: i32, pan: i32) {
        self.events.push(ExAttackEvent::PlaySound { id, pan });
    }

    fn find_record(&mut self, type_id: i32, side: i32) -> usize {
        let mut active_for_side = 0;
        for record in self.records.iter().take(EX_ATTACK_RECORD_CAPACITY) {
            if record.active && record.side == side {
                active_for_side += 1;
            }
        }
        let limit = self.side_limits.get(side as usize).copied().unwrap_or(0);
        if active_for_side >= limit {
            return EX_ATTACK_SENTINEL_INDEX;
        }
        self.emit_sound(SOUND_EX_ATTACK, if side != 0 { 500 } else { -500 });
        let _ = type_id;
        let mut index = 0usize;
        while index < EX_ATTACK_RECORD_CAPACITY {
            if !self.records[index].active {
                return index;
            }
            index += 1;
        }
        EX_ATTACK_SENTINEL_INDEX
    }

    /// `ExAttackManager::Spawn` for all 27 templates.
    pub fn spawn(
        &mut self,
        type_id: i32,
        position: Float3,
        side: i32,
        parameter: i32,
        parameter_record: Option<usize>,
        context: &mut ExAttackManagerContext<'_>,
    ) -> usize {
        self.spawn_parameterized(type_id, position, side, parameter, parameter_record, None, context)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn spawn_parameterized(
        &mut self,
        type_id: i32,
        position: Float3,
        side: i32,
        parameter: i32,
        parameter_record: Option<usize>,
        parameter_vector: Option<Float3>,
        context: &mut ExAttackManagerContext<'_>,
    ) -> usize {
        if !(0..=26).contains(&type_id) {
            return EX_ATTACK_SENTINEL_INDEX;
        }
        let index = self.find_record(type_id, side);
        if index >= EX_ATTACK_RECORD_CAPACITY {
            return index;
        }
        self.records[index] = ExAttack {
            active: true,
            position,
            side,
            opponent_side: (1u32.wrapping_sub(side as u32)) as i32,
            parameter,
            parameter_record,
            parameter_vector,
            type_id,
            ..ExAttack::default()
        };
        let failed = match type_id {
            0 => self.init_type0(index, context),
            1 => self.init_type1(index, context),
            2 => self.init_type2(index, context),
            3 => self.init_type3(index, context),
            4 => self.init_type4(index, context),
            5 => self.init_type5(index, context),
            6 => self.init_type6(index, context),
            7 => self.init_type7(index, context),
            8 => self.init_type8(index, context),
            9 => self.init_type9(index, context),
            10 => self.init_type10(index, context),
            11 | 12 => self.init_type11_12(index, context),
            13 => self.init_type13(index, context),
            14 => self.init_type14(index, context),
            15 => self.init_type15(index, context),
            16 => self.init_type16_23(index, context, false),
            17 => self.init_type17(index, context),
            18 => self.init_type18_24(index, context, false),
            19 => self.init_type19(index, context),
            20 => self.init_type20(index, context),
            21 => self.init_type21(index, context),
            22 => self.init_type22(index, context),
            23 => self.init_type16_23(index, context, true),
            24 => self.init_type18_24(index, context, true),
            25 => self.init_type25_26(index, context, false),
            26 => self.init_type25_26(index, context, true),
            _ => true,
        };
        if failed {
            self.records[index].active = false;
        }
        index
    }

    fn spawn_common_effect_vm(&mut self, record_index: usize, context: &mut ExAttackManagerContext<'_>) {
        let side = self.records[record_index].side;
        self.records[record_index].vms = vec![Sprite::default()];
        self.events.push(ExAttackEvent::ExecuteEffectAnmScript {
            side: side as usize,
            vm_count: 1,
            script: 37,
        });
        let _ = context;
    }

    fn init_type_a(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        timer: i32,
        mode: u8,
    ) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = CommonExtra::default();
        extra.state = 0;
        self.records[index].header_state = 2;
        if timer != 0 {
            self.records[index].timer.set_current(timer);
        }
        match mode {
            0 | 2 => {
                let angle = context.rng.f32_in_range(-PI);
                let p = crate::core::unsorted::fmath::polar(angle, 2.0);
                extra.motion04 = Float3::new(p[0], p[1], 0.0);
                let angle28 = context.rng.f32_signed_in_range(PI);
                let mag28 = context.rng.f32_in_range(192.0);
                let p = crate::core::unsorted::fmath::polar(angle28, mag28);
                extra.point28 = Float3::new(p[0], p[1], 0.0);
                let angle34 = context.rng.f32_signed_in_range(PI);
                let mag34 = context.rng.f32_in_range(192.0);
                let p = crate::core::unsorted::fmath::polar(angle34, mag34);
                extra.point34 = Float3::new(p[0], p[1], 0.0);
                extra.point10 = Float3::new(
                    context.transform_x(side, record_pos.x),
                    context.transform_y(side, record_pos.y),
                    0.0,
                );
                if mode == 0 {
                    extra.spawn40.x = context
                        .rng
                        .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
                    extra.spawn40.y = context.rng.f32_in_range(128.0);
                } else {
                    extra.spawn40.x = context
                        .rng
                        .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
                    extra.spawn40.y = 448.0;
                }
                extra.spawn40.z = 0.0;
                extra.point1c = Float3::new(
                    context.transform_x(opponent, extra.spawn40.x),
                    context.transform_y(opponent, extra.spawn40.y),
                    0.0,
                );
            }
            1 => {
                let angle = context.rng.f32_in_range(-PI);
                let p = crate::core::unsorted::fmath::polar(angle, 2.0);
                extra.motion04 = Float3::new(p[0], p[1], 0.0);
                let angle28 = context.rng.f32_signed_in_range(PI);
                let mag28 = context.rng.f32_in_range(192.0);
                let p = crate::core::unsorted::fmath::polar(angle28, mag28);
                extra.point28 = Float3::new(p[0], p[1], 0.0);
                let angle34 = context.rng.f32_signed_in_range(PI);
                let mag34 = context.rng.f32_in_range(192.0);
                let p = crate::core::unsorted::fmath::polar(angle34, mag34);
                extra.point34 = Float3::new(p[0], p[1], 0.0);
                extra.point10 = Float3::new(
                    context.transform_x(side, record_pos.x),
                    context.transform_y(side, record_pos.y),
                    0.0,
                );
                extra.spawn40.x = context.rng.f32_signed_in_range(64.0) + record_pos.x;
                extra.spawn40.y = context.rng.f32_signed_in_range(64.0) + record_pos.x;
                extra.spawn40.z = 0.0;
                extra.point1c = Float3::new(
                    context.transform_x(side, extra.spawn40.x),
                    context.transform_y(side, extra.spawn40.y),
                    0.0,
                );
            }
            3 => {
                self.records[index].header_state = 2;
                extra.point28 = context.polar_with_origin(side, 0.0, 0.0);
                let angle28 = context.rng.f32_signed_in_range(PI);
                let mag28 = context.rng.f32_in_range(192.0);
                let p = crate::core::unsorted::fmath::polar(angle28, mag28);
                extra.point28 = Float3::new(p[0], p[1], 0.0);
                let angle34 = context.rng.f32_signed_in_range(PI);
                let mag34 = context.rng.f32_in_range(192.0);
                let p = crate::core::unsorted::fmath::polar(angle34, mag34);
                extra.point34 = Float3::new(p[0], p[1], 0.0);
                extra.point10 = Float3::new(
                    context.transform_x(side, record_pos.x),
                    context.transform_y(side, record_pos.y),
                    0.0,
                );
                let opponent_pos = context.player_position(opponent);
                extra.spawn40.x = context.rng.f32_signed_in_range(128.0) + opponent_pos.x;
                extra.spawn40.y = context.rng.f32_signed_in_range(128.0) + opponent_pos.y;
                if extra.spawn40.y > 432.0 {
                    extra.spawn40.y = 432.0;
                }
                extra.spawn40.x = extra.spawn40.x.clamp(-128.0, 128.0);
                extra.spawn40.z = 0.0;
                extra.point1c = Float3::new(
                    context.transform_x(opponent, extra.spawn40.x),
                    context.transform_y(opponent, extra.spawn40.y),
                    0.0,
                );
            }
            _ => {}
        }
        self.records[index].extra = Some(ExAttackExtra::Common(extra));
        false
    }

    fn init_type0(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_type_a(index, context, 0, 0)
    }
    fn init_type1(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        // Preserve the source's type-local point1C transform receiver.
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = CommonExtra::default();
        let angle = context.rng.f32_in_range(-PI);
        let p = crate::core::unsorted::fmath::polar(angle, 2.0);
        extra.motion04 = Float3::new(p[0], p[1], 0.0);
        extra.state = 0;
        self.records[index].header_state = 2;
        self.records[index].timer.set_current(90);
        let angle28 = context.rng.f32_signed_in_range(PI);
        let mag28 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle28, mag28);
        extra.point28 = Float3::new(p[0], p[1], 0.0);
        let angle34 = context.rng.f32_signed_in_range(PI);
        let mag34 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle34, mag34);
        extra.point34 = Float3::new(p[0], p[1], 0.0);
        extra.point10 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        extra.spawn40.x = context.rng.f32_signed_in_range(64.0) + record_pos.x;
        extra.spawn40.y = context.rng.f32_signed_in_range(64.0) + record_pos.x;
        extra.point1c = Float3::new(
            context.transform_x(opponent, extra.spawn40.x),
            context.transform_y(opponent, extra.spawn40.y),
            0.0,
        );
        self.records[index].extra = Some(ExAttackExtra::Common(extra));
        false
    }
    fn init_type2(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_type_a(index, context, 0, 2)
    }
    fn init_type13(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_type_a(index, context, 0, 3)
    }

    fn init_type3(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        self.records[index].vms = (0..5).map(|_| Sprite::default()).collect();
        for vm_index in 0..5 {
            self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                side: side as usize,
                vm_index,
                script: 9 + vm_index as i32,
            });
        }
        let opponent_raw = context.player_position(opponent);
        let opponent_pos = Float3::new(
            context.transform_x(opponent, opponent_raw.x),
            context.transform_y(opponent, opponent_raw.y),
            0.0,
        );
        let spawn = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        self.records[index].position = spawn;
        self.records[index].header_state = 2;
        let angle = crate::core::unsorted::fmath::atan2_f(
            opponent_pos.y - spawn.y,
            opponent_pos.x - spawn.x,
        );
        self.records[index].rotation = angle;
        let p = crate::core::unsorted::fmath::polar(angle, 3.5);
        let extra = History32Extra {
            state: 0,
            motion04: Float3::new(p[0], p[1], 0.0),
            history10: [spawn; 32],
        };
        self.records[index].extra = Some(ExAttackExtra::History32(Box::new(extra)));
        let _ = self.spawn(4, spawn, side, index as i32, Some(index), context);
        false
    }

    fn init_type4(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let parameter_record = self.records[index].parameter_record;
        let mut pos = self.records[index].position;
        pos.x = context.inverse_x(opponent, pos.x);
        pos.y = context.inverse_y(opponent, pos.y);
        self.records[index].position = pos;
        self.records[index].header_state = opponent;
        let (rotation, motion, source_state) = match parameter_record
            .and_then(|source| self.records.get(source))
        {
            Some(source) => {
                let (motion, state) = match source.extra.as_ref() {
                    Some(ExAttackExtra::History32(extra)) => (extra.motion04, Some(extra.state)),
                    Some(ExAttackExtra::Common(extra)) => (extra.motion04, Some(extra.state)),
                    _ => (Float3::default(), None),
                };
                (source.rotation, motion, state)
            }
            None => (0.0, Float3::default(), None),
        };
        self.records[index].rotation = rotation;
        let _ = source_state;
        self.records[index].vms = (0..5).map(|_| Sprite::default()).collect();
        for vm_index in 0..5 {
            self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                side: side as usize,
                vm_index,
                script: 14 + vm_index as i32,
            });
        }
        let extra = History32Extra {
            state: 0,
            motion04: motion,
            history10: [pos; 32],
        };
        self.records[index].extra = Some(ExAttackExtra::History32(Box::new(extra)));
        false
    }

    fn init_type5(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = Vector5Extra::default();
        extra.vector10 = Float3::new(0.0, 0.028, 0.0);
        self.records[index].header_state = 2;
        let angle34 = context.rng.f32_signed_in_range(PI);
        let mag34 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle34, mag34);
        extra.control34 = Float3::new(p[0], p[1], 0.0);
        let angle40 = context.rng.f32_signed_in_range(PI);
        let mag40 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle40, mag40);
        extra.control40 = Float3::new(p[0], p[1], 0.0);
        extra.point1c = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        let opponent_pos = context.player_position(opponent);
        extra.spawn4c = Float3::new(
            context.rng.f32_signed_in_range(32.0) + opponent_pos.x,
            16.0,
            0.0,
        );
        extra.point28 = Float3::new(
            context.transform_x(opponent, extra.spawn4c.x),
            context.transform_y(opponent, extra.spawn4c.y),
            0.0,
        );
        self.records[index].extra = Some(ExAttackExtra::Vector5(extra));
        false
    }

    fn init_type10(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = Vector5Extra::default();
        extra.vector10 = Float3::new(
            context.rng.f32_signed_in_range(0.001),
            0.025,
            0.0,
        );
        self.records[index].timer.set_current(40);
        self.records[index].header_state = 2;
        extra.point1c = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        let angle34 = context.rng.f32_signed_in_range(PI);
        let mag34 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle34, mag34);
        extra.control34 = Float3::new(p[0], p[1], 0.0);
        let angle40 = context.rng.f32_signed_in_range(PI);
        let mag40 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle40, mag40);
        extra.control40 = Float3::new(p[0], p[1], 0.0);
        extra.spawn4c = record_pos;
        extra.point28 = Float3::new(
            context.transform_x(opponent, record_pos.x),
            context.transform_y(opponent, record_pos.y),
            0.0,
        );
        self.records[index].extra = Some(ExAttackExtra::Vector5(extra));
        false
    }

    fn init_rotating(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        variant: i32,
    ) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = RotatingExtra::default();
        let angle = context.rng.f32_in_range(-PI);
        let p = crate::core::unsorted::fmath::polar(angle, 2.0);
        extra.motion14 = Float3::new(p[0], p[1], 0.0);
        self.records[index].header_state = 2;
        match variant {
            6 => {
                let choice = context.rng.u32_mod(2) != 0;
                if choice {
                    extra.spawn50.x = -144.0;
                    extra.angle08 = context.rng.f32_signed_in_range(FRAC_PI_6);
                    extra.angular_velocity10 = context.rng.f32_signed_in_range(0.013_089_97);
                } else {
                    extra.spawn50.x = 144.0;
                    extra.angle08 = wrap_add(
                        PI,
                        context.rng.f32_signed_in_range(FRAC_PI_6),
                    );
                    extra.angular_velocity10 = context.rng.f32_signed_in_range(0.013_089_97);
                }
                extra.spawn50.y = context.rng.f32_in_range(320.0);
            }
            7 => {
                let choice = context.rng.u32_mod(2) != 0;
                if choice {
                    extra.spawn50.x = -144.0;
                    extra.angle08 = 0.0;
                } else {
                    extra.spawn50.x = 144.0;
                    extra.angle08 = PI;
                }
                extra.spawn50.y = 224.0;
                self.records[index].timer.set_current(90);
            }
            8 => {
                extra.spawn50 = Float3::new(144.0, 192.0, 0.0);
                extra.angle08 = PI;
                self.records[index].timer.set_current(90);
            }
            9 => {
                extra.spawn50 = Float3::new(-144.0, 192.0, 0.0);
                extra.angle08 = 0.0;
                self.records[index].timer.set_current(90);
            }
            _ => {
                extra.angle08 = record_pos.z;
                extra.spawn50 = record_pos;
                self.records[index].timer.set_current(90);
                self.records[index].position.z = 0.0;
            }
        }
        let angle38 = context.rng.f32_signed_in_range(PI);
        let mag38 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle38, mag38);
        extra.control38 = Float3::new(p[0], p[1], 0.0);
        let angle44 = context.rng.f32_signed_in_range(PI);
        let mag44 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle44, mag44);
        extra.control44 = Float3::new(p[0], p[1], 0.0);
        extra.point20 = Float3::new(
            context.transform_x(opponent, record_pos.x),
            context.transform_y(opponent, record_pos.y),
            0.0,
        );
        extra.point2c = Float3::new(
            context.transform_x(opponent, extra.spawn50.x),
            context.transform_y(opponent, extra.spawn50.y),
            0.0,
        );
        if variant != 11 && variant != 12 {
            self.records[index].position = Float3::new(
                context.transform_x(side, record_pos.x),
                context.transform_y(side, record_pos.y),
                0.0,
            );
        }
        extra.angle0c = context.rng.f32_signed_in_range(PI);
        let _ = side;
        self.records[index].extra = Some(ExAttackExtra::Rotating(extra));
        false
    }

    fn init_type6(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_rotating(index, context, 6)
    }
    fn init_type7(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_rotating(index, context, 7)
    }
    fn init_type8(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_rotating(index, context, 8)
    }
    fn init_type9(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_rotating(index, context, 9)
    }
    fn init_type11_12(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_rotating(index, context, 11)
    }

    fn init_type14(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = FanExtra::default();
        let angle = context.rng.f32_in_range(0.196_349_55) + FRAC_PI_2;
        let p = crate::core::unsorted::fmath::polar(angle, 2.0);
        extra.motion04 = Float3::new(p[0], p[1], 0.0);
        extra.state = 0;
        self.records[index].header_state = 2;
        let angle28 = context.rng.f32_signed_in_range(PI);
        let mag28 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle28, mag28);
        extra.point28 = Float3::new(p[0], p[1], 0.0);
        let angle34 = context.rng.f32_signed_in_range(PI);
        let mag34 = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(angle34, mag34);
        extra.point34 = Float3::new(p[0], p[1], 0.0);
        extra.point10 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        extra.spawn40.x = context
            .rng
            .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
        extra.spawn40.y = context.rng.f32_in_range(128.0);
        extra.point1c = Float3::new(
            context.transform_x(opponent, extra.spawn40.x),
            context.transform_y(opponent, extra.spawn40.y),
            0.0,
        );
        extra.value50 = 4.0;
        self.records[index].extra = Some(ExAttackExtra::Fan(Box::new(extra)));
        false
    }

    fn init_common_spawn(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        spawn_y_mode: u8,
    ) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = CommonExtra::default();
        let angle = context.rng.f32_in_range(-PI);
        let p = crate::core::unsorted::fmath::polar(angle, 2.0);
        extra.motion04 = Float3::new(p[0], p[1], 0.0);
        extra.state = 0;
        self.records[index].header_state = 2;
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.point28 = Float3::new(p[0], p[1], 0.0);
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.point34 = Float3::new(p[0], p[1], 0.0);
        extra.point10 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        extra.spawn40.x = context
            .rng
            .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
        extra.spawn40.y = match spawn_y_mode {
            1 => context.rng.f32_in_range(200.0) + 128.0,
            2 => context.rng.f32_in_range(128.0) + 32.0,
            3 => context.rng.f32_in_range(128.0) + 200.0,
            _ => context.rng.f32_in_range(128.0),
        };
        extra.point1c = Float3::new(
            context.transform_x(opponent, extra.spawn40.x),
            context.transform_y(opponent, extra.spawn40.y),
            0.0,
        );
        self.records[index].extra = Some(ExAttackExtra::Common(extra));
        false
    }

    fn init_type15(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_common_spawn(index, context, 1)
    }

    fn init_type16_23(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        variant23: bool,
    ) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = Scalar16Extra::default();
        if variant23 {
            self.records[index].timer.set_current(90);
        }
        let angle = context.rng.f32_in_range(-PI);
        let p = crate::core::unsorted::fmath::polar(angle, 2.0);
        extra.motion04 = Float3::new(p[0], p[1], 0.0);
        self.records[index].header_state = 2;
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control2c = Float3::new(p[0], p[1], 0.0);
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control38 = Float3::new(p[0], p[1], 0.0);
        extra.point14 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        if variant23 {
            extra.spawn44 = record_pos;
        } else {
            extra.spawn44.x = context
                .rng
                .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 64.0);
            extra.spawn44.y = context.rng.f32_in_range(128.0);
        }
        extra.point20 = Float3::new(
            context.transform_x(opponent, extra.spawn44.x),
            context.transform_y(opponent, extra.spawn44.y),
            0.0,
        );
        self.records[index].extra = Some(ExAttackExtra::Scalar16(extra));
        false
    }

    fn init_type17(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let _ = context.rng.f32_in_range(-PI);
        let mut extra = Type17Extra::default();
        self.records[index].header_state = 2;
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control28 = Float3::new(p[0], p[1], 0.0);
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control34 = Float3::new(p[0], p[1], 0.0);
        extra.point10 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        extra.spawn40.x = context
            .rng
            .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
        extra.spawn40.y = context.rng.f32_in_range(128.0);
        extra.point1c = Float3::new(
            context.transform_x(opponent, extra.spawn40.x),
            context.transform_y(opponent, extra.spawn40.y),
            0.0,
        );
        extra.scalar04 = 0.0;
        extra.scalar0c = 0.0;
        extra.scalar08 = context.rng.f32_in_range(2.0) + 0.5;
        self.records[index].extra = Some(ExAttackExtra::Type17(extra));
        false
    }

    fn init_type18_24(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        variant24: bool,
    ) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = Type18Extra::default();
        if variant24 {
            self.records[index].timer.set_current(90);
        }
        let angle = context.rng.f32_in_range(-PI);
        let p = crate::core::unsorted::fmath::polar(angle, 2.0);
        extra.motion04 = Float3::new(p[0], p[1], 0.0);
        self.records[index].header_state = 2;
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control28 = Float3::new(p[0], p[1], 0.0);
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control34 = Float3::new(p[0], p[1], 0.0);
        extra.point10 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        if variant24 {
            extra.spawn40 = record_pos;
        } else {
            extra.spawn40.x = context
                .rng
                .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
            extra.spawn40.y = context.rng.f32_in_range(128.0);
        }
        extra.point1c = Float3::new(
            context.transform_x(opponent, extra.spawn40.x),
            context.transform_y(opponent, extra.spawn40.y),
            0.0,
        );
        self.records[index].extra = Some(ExAttackExtra::Type18(Box::new(extra)));
        false
    }

    fn init_ring(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        type21: bool,
    ) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = RingExtra::default();
        let angle = context.rng.f32_in_range(-PI);
        let p = crate::core::unsorted::fmath::polar(angle, 2.0);
        extra.motion04 = Float3::new(p[0], p[1], 0.0);
        self.records[index].header_state = 2;
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control28 = Float3::new(p[0], p[1], 0.0);
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control34 = Float3::new(p[0], p[1], 0.0);
        extra.point10 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        extra.spawn40.x = context
            .rng
            .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 24.0);
        if type21 {
            extra.spawn40.y = context.rng.f32_in_range(128.0) + 128.0;
        } else {
            extra.spawn40.y = 448.0 - context.rng.f32_in_range(256.0);
        }
        extra.point1c = Float3::new(
            context.transform_x(opponent, extra.spawn40.x),
            context.transform_y(opponent, extra.spawn40.y),
            0.0,
        );
        extra.history3e8[0] = extra.spawn40;
        extra.vertices4c[0].rhw = 1.0;
        extra.vertices4c[0].u = 0.5;
        extra.vertices4c[0].v = 0.5;
        let mut angle = -PI;
        let mut angular_step = context.rng.f32_signed_in_range(0.066_666_67);
        for sample in 0..32usize {
            if angle >= PI {
                angle -= TWO_PI;
            }
            extra.vertices4c[sample + 1].rhw = 1.0;
            let p = crate::core::unsorted::fmath::polar(angle, 0.5);
            extra.vertices4c[sample + 1].u = p[0] + 0.5;
            extra.vertices4c[sample + 1].v = p[1] + 0.5;
            let radius = context.rng.f32_signed_in_range(8.0) + 80.0;
            extra.magnitudes578[sample] = radius;
            extra.angular_steps5fc[sample] = angular_step;
            angular_step += context.rng.f32_signed_in_range(0.033_333_335);
            angular_step = angular_step.clamp(-0.066_666_67, 0.066_666_67);
            let p = crate::core::unsorted::fmath::polar(angle, radius);
            extra.history3e8[sample + 1] = Float3::new(
                p[0] + extra.spawn40.x,
                p[1] + extra.spawn40.y,
                extra.spawn40.z,
            );
            angle += 0.202_683_4;
        }
        if type21 {
            extra.angle688 = -PI;
        } else {
            extra.drift67c = context.rng.f32_signed_in_range(0.008_333_334);
            extra.drift680 = context.rng.f32_signed_in_range(0.008_333_334);
        }
        self.records[index].extra = Some(ExAttackExtra::Ring(Box::new(extra)));
        false
    }

    fn init_type19(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_ring(index, context, false)
    }
    fn init_type21(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.init_ring(index, context, true)
    }

    fn init_type20(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let mut extra = Type20Extra::default();
        let angle = context.rng.f32_in_range(-PI);
        let p = crate::core::unsorted::fmath::polar(angle, 2.0);
        extra.motion04 = Float3::new(p[0], p[1], 0.0);
        self.records[index].header_state = 2;
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control28 = Float3::new(p[0], p[1], 0.0);
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.control34 = Float3::new(p[0], p[1], 0.0);
        extra.point10 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        extra.spawn40.x = context
            .rng
            .f32_signed_in_range(context.game_manager.playfield_width * 0.5 - 8.0);
        extra.spawn40.y = context.rng.f32_in_range(144.0) + 32.0;
        extra.point1c = Float3::new(
            context.transform_x(opponent, extra.spawn40.x),
            context.transform_y(opponent, extra.spawn40.y),
            0.0,
        );
        extra.speed4c = 1.0;
        extra.angle50 = context.rng.f32_signed_in_range(PI);
        extra.angle_step54 = if context.rng.u16_mod(2) != 0 {
            0.104_719_76
        } else {
            -0.104_719_76
        };
        extra.counter58 = 0;
        self.records[index].extra = Some(ExAttackExtra::Type20(extra));
        false
    }

    fn init_type22(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.spawn_common_effect_vm(index, context);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let record_pos = self.records[index].position;
        let parameter = self.records[index].parameter_vector.unwrap_or_default();
        let mut extra = FanExtra::default();
        let p = crate::core::unsorted::fmath::polar(parameter.z, 2.0);
        extra.motion04 = Float3::new(p[0], p[1], 0.0);
        extra.state = 0;
        self.records[index].header_state = 2;
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.point28 = Float3::new(p[0], p[1], 0.0);
        let a = context.rng.f32_signed_in_range(PI);
        let m = context.rng.f32_in_range(192.0);
        let p = crate::core::unsorted::fmath::polar(a, m);
        extra.point34 = Float3::new(p[0], p[1], 0.0);
        extra.point10 = Float3::new(
            context.transform_x(side, record_pos.x),
            context.transform_y(side, record_pos.y),
            0.0,
        );
        extra.spawn40 = Float3::new(parameter.x, parameter.y, 0.0);
        extra.point1c = Float3::new(
            context.transform_x(opponent, extra.spawn40.x),
            context.transform_y(opponent, extra.spawn40.y),
            0.0,
        );
        extra.value50 = 4.0;
        self.records[index].extra = Some(ExAttackExtra::Fan(Box::new(extra)));
        false
    }

    fn init_type25_26(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        variant26: bool,
    ) -> bool {
        self.init_common_spawn(index, context, if variant26 { 3 } else { 2 })
    }

    fn record_timer(&self, index: usize) -> i32 {
        self.records[index].timer.current
    }

    fn interrupt_record_vms(&mut self, index: usize) {
        if let Some(record) = self.records.get_mut(index) {
            for vm in &mut record.vms {
                vm.set_interrupt(1);
            }
        }
    }

    fn spawn_bullet_event(
        &mut self,
        side: i32,
        descriptor: BulletSpawnDescriptor,
        primary: bool,
    ) {
        if primary {
            self.events.push(ExAttackEvent::SpawnBulletPatternPrimary {
                side: side as usize,
                descriptor,
            });
        } else {
            self.events.push(ExAttackEvent::SpawnBulletPatternSecondary {
                side: side as usize,
                descriptor,
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make_wait_accel_descriptor(
        position: Float3,
        bullet_type: i16,
        aim_mode: u16,
        count1: i16,
        color: i16,
        angle: f32,
        speed1: f32,
        wait: (i32, i32, i32),
        vector_accel: (i32, i32, i32, f32, f32),
        transform_flags: u32,
    ) -> BulletSpawnDescriptor {
        let mut descriptor = BulletSpawnDescriptor {
            bullet_type,
            color,
            position,
            angle,
            angle_step: 0.0,
            speed1,
            speed2: 0.0,
            count1,
            count2: 1,
            aim_mode,
            transform_flags,
            spawn_sound: 0,
            transform_sound: -1,
            ..BulletSpawnDescriptor::default()
        };
        descriptor.transforms[0] = BulletTransformRecord {
            int0: wait.0,
            int1: wait.1,
            kind: 0,
            float0: wait.2 as f32,
            ..BulletTransformRecord::default()
        };
        descriptor.transforms[1] = BulletTransformRecord {
            kind: 1,
            int0: vector_accel.0,
            int1: vector_accel.1,
            float0: vector_accel.2 as f32,
            float1: vector_accel.3,
            allow_while_active: vector_accel.4 as i32,
        };
        descriptor
    }

    /// `ExAttackManager::OnUpdate`: update every active slot, release
    /// finished records and rebuild draw lists/counters.
    pub fn on_update(&mut self, context: &mut ExAttackManagerContext<'_>) -> i32 {
        if context.game_manager.flags & 0x1800 != 0
            || context.game_manager.sides[0].flags & 1 != 0
        {
            return 1;
        }
        self.active_counts = [0, 0];
        for list in &mut self.draw_lists {
            list.clear();
        }
        let mut index = 0usize;
        while index < EX_ATTACK_RECORD_CAPACITY {
            if !self.records[index].active {
                index += 1;
                continue;
            }
            let finished = self.update_record(index, context);
            if finished {
                let type_id = self.records[index].type_id;
                if type_id == 4 {
                    self.events.push(ExAttackEvent::ReleaseRecord {
                        record_index: index,
                        type_id,
                    });
                }
                self.records[index] = ExAttack::default();
            } else {
                let vms = self.records[index].vms.len();
                for vm_index in 0..vms {
                    self.events.push(ExAttackEvent::ExecuteMainVm {
                        record_index: index,
                        vm_index,
                    });
                }
                let list = usize::try_from(self.records[index].draw_list_index)
                    .unwrap_or(0)
                    .min(2);
                self.draw_lists[list].push(index);
                let side = usize::try_from(self.records[index].side).unwrap_or(0) & 1;
                self.active_counts[side] = self.active_counts[side].wrapping_add(1);
                let speed = context.frame_inputs.framerate_multiplier;
                self.records[index].timer.tick(speed);
            }
            index += 1;
        }
        1
    }

    fn update_record(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let type_id = self.records[index].type_id;
        match type_id {
            0 | 1 => self.update_type01(index, context),
            2 => self.update_type2(index, context),
            3 => self.update_type3(index, context),
            4 => self.update_type4(index, context),
            5 | 10 => self.update_type5(index, context),
            6 => self.update_type6(index, context),
            7 => self.update_type7(index, context),
            8 | 9 => self.update_type8_9(index, context),
            11 => self.update_type11(index, context),
            12 => self.update_type12(index, context),
            13 => self.update_type13(index, context),
            14 | 22 => self.update_type14(index, context),
            15 => self.update_type15(index, context),
            16 | 23 => self.update_type16_23(index, context),
            17 => self.update_type17(index, context),
            18 | 24 => self.update_type18_24(index, context),
            19 => self.update_type19(index, context),
            20 => self.update_type20(index, context),
            21 => self.update_type21(index, context),
            25 => self.update_type25_26(index, context, false),
            26 => self.update_type25_26(index, context, true),
            _ => false,
        }
    }

    fn update_type01(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let collision_size = Float3::new(24.0, 24.0, 0.0);
        let timer = self.record_timer(index);
        let opponent = self.records[index].opponent_side;
        let side = self.records[index].side;
        let Some(ExAttackExtra::Common(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                if timer > 20 {
                    let position = self.records[index].position;
                    if context.check_bullet_collision(opponent, position, collision_size) == 2 {
                        extra.state = 2;
                        self.records[index].timer.set_current(0);
                        self.interrupt_record_vms(index);
                    } else {
                        self.records[index].position += extra.motion04;
                        if (extra.motion04.x < 0.0 && self.records[index].position.x < -144.0)
                            || (extra.motion04.x > 0.0 && self.records[index].position.x > 144.0)
                        {
                            extra.motion04.x = -extra.motion04.x;
                        }
                        extra.motion04.y += 0.04;
                        if extra.motion04.y > 3.0 {
                            extra.motion04.y = 3.0;
                        }
                        let p = self.records[index].position;
                        context.player(opponent).append_circle_record(p, 18.0, 0);
                        if p.y >= 480.0 {
                            finish = true;
                        }
                    }
                }
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.point34.x,
                    extra.point34.y,
                    extra.point28.x,
                    extra.point28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 9,
                    });
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Common(extra));
        finish
    }

    fn update_type2(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let opponent = self.records[index].opponent_side;
        let Some(ExAttackExtra::Common(extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        if extra.state == 0 {
            let mut pos = self.records[index].position;
            interpolate_2d(
                &mut pos.x,
                &mut pos.y,
                extra.point1c.x,
                extra.point1c.y,
                extra.point10.x,
                extra.point10.y,
                extra.point34.x,
                extra.point34.y,
                extra.point28.x,
                extra.point28.y,
                timer as f32,
                90.0,
            );
            self.records[index].position = pos;
            if timer > 90 {
                let spawn = extra.spawn40;
                let mut variables = [0i32; 30];
                variables[8] = 0xBFC9_0FDBu32 as i32;
                self.events.push(ExAttackEvent::SpawnEnemyUsingOpposingEcl {
                    side: opponent as usize,
                    subroutine: 8,
                    position: spawn,
                    life: 20,
                    defeat_token_type: -2,
                    score: 1000,
                    initial_variables: variables,
                });
                finish = true;
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Common(extra));
        let _ = context;
        finish
    }

    fn update_type3(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let opponent = self.records[index].opponent_side;
        let pos = self.records[index].position;
        let Some(ExAttackExtra::History32(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            0 => {
                for i in (1..32).rev() {
                    extra.history10[i] = extra.history10[i - 1];
                }
                extra.history10[0] = pos;
                if let Some(record) = self.records.get_mut(index) {
                    for vm_index in 1..5 {
                        if let Some(vm) = record.vms.get_mut(vm_index) {
                            vm.pos2 = extra.history10[vm_index * 6] - pos;
                        }
                    }
                }
                let history12 = extra.history10[12];
                let history24 = extra.history10[24];
                let history31 = extra.history10[31];
                let origin = context
                    .render_origins
                    .get(opponent as usize)
                    .copied()
                    .unwrap_or_default();
                let size = Float3::new(12.0, 12.0, 0.0);
                let pos0 = Float3::new(
                    context.game_manager.inverse_transform_popup_x(origin.x, pos.x),
                    context.game_manager.inverse_transform_popup_y(origin.y, pos.y),
                    0.0,
                );
                let pos1 = Float3::new(
                    context.game_manager.inverse_transform_popup_x(origin.x, history12.x),
                    context.game_manager.inverse_transform_popup_y(origin.y, history12.y),
                    0.0,
                );
                let pos2 = Float3::new(
                    context.game_manager.inverse_transform_popup_x(origin.x, history24.x),
                    context.game_manager.inverse_transform_popup_y(origin.y, history24.y),
                    0.0,
                );
                let hit = context.check_bullet_collision(opponent, pos0, size) == 2
                    || context.check_bullet_collision(opponent, pos1, size) == 2
                    || context.check_bullet_collision(opponent, pos2, size) == 2;
                if hit {
                    self.records[index].timer.set_current(0);
                    extra.state = 1;
                    self.interrupt_record_vms(index);
                } else if timer >= 30 {
                    self.records[index].position += extra.motion04;
                    if history31.x < -32.0
                        || history31.x > 672.0
                        || history31.y < -32.0
                        || history31.y > 512.0
                    {
                        finish = true;
                    }
                }
            }
            1 if timer >= 15 => finish = true,
            1 => {}
            _ => {}
        }
        self.records[index].extra = Some(ExAttackExtra::History32(extra));
        finish
    }

    fn update_type4(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let opponent = self.records[index].opponent_side;
        let position = self.records[index].position;
        let parameter_record = self.records[index].parameter_record;
        let (source_state, source_tail) = match parameter_record
            .and_then(|source| self.records.get(source))
        {
            Some(source) => match source.extra.as_ref() {
                Some(ExAttackExtra::History32(source_extra)) => {
                    (Some(source_extra.state), Some(source_extra.history10[24]))
                }
                _ => (None, None),
            },
            None => (None, None),
        };
        let Some(ExAttackExtra::History32(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            1 if timer >= 15 => finish = true,
            1 => {}
            0 => {
                for i in (1..32).rev() {
                    extra.history10[i] = extra.history10[i - 1];
                }
                extra.history10[0] = position;
                if let Some(record) = self.records.get_mut(index) {
                    for vm_index in 1..5 {
                        if let Some(vm) = record.vms.get_mut(vm_index) {
                            vm.pos2 = extra.history10[vm_index * 6] - position;
                        }
                    }
                }
                let source_invalid = source_state.is_none() || source_state != Some(0);
                if source_invalid {
                    self.records[index].timer.set_current(0);
                    extra.state = 1;
                    self.interrupt_record_vms(index);
                } else if timer >= 30 {
                    let history6 = extra.history10[6];
                    let history12 = extra.history10[12];
                    let history18 = extra.history10[18];
                    let history24 = extra.history10[24];
                    self.records[index].position += extra.motion04;
                    let player = context.player(opponent);
                    player.append_circle_record(position, 12.0, 0);
                    player.append_circle_record(history6, 12.0, 0);
                    player.append_circle_record(history12, 12.0, 0);
                    player.append_circle_record(history18, 12.0, 0);
                    player.append_circle_record(history24, 12.0, 0);
                    if let Some(tail) = source_tail
                        && (tail.x < -32.0
                            || tail.x > 672.0
                            || tail.y < -32.0
                            || tail.y > 512.0)
                    {
                        finish = true;
                    }
                }
            }
            _ => {}
        }
        self.records[index].extra = Some(ExAttackExtra::History32(extra));
        finish
    }

    fn update_type5(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let collision_size = Float3::new(6.0, 32.0, 0.0);
        let Some(ExAttackExtra::Vector5(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 12 {
                    finish = true;
                }
            }
            1 => {
                if timer > 12 {
                    let position = self.records[index].position;
                    if context.check_bullet_collision(opponent, position, collision_size) == 2 {
                        extra.state = 2;
                        self.records[index].timer.set_current(0);
                        self.interrupt_record_vms(index);
                    } else {
                        let new_pos = self.records[index].position + extra.vector04;
                        self.records[index].position = new_pos;
                        extra.vector04 += extra.vector10;
                        if extra.vector04.y > 4.5 {
                            extra.vector04.y = 4.5;
                        }
                        context
                            .player(opponent)
                            .append_box_record(new_pos, collision_size, 0);
                        if new_pos.y >= 480.0 {
                            finish = true;
                        }
                    }
                }
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point28.x,
                    extra.point28.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.control40.x,
                    extra.control40.y,
                    extra.control34.x,
                    extra.control34.y,
                    timer as f32,
                    40.0,
                );
                self.records[index].position = pos;
                if timer > 40 {
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 9,
                    });
                    extra.state += 1;
                    self.records[index].position = extra.spawn4c;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Vector5(extra));
        finish
    }

    fn update_rotating_common(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        kind: i32,
    ) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let collision_size = Float3::new(24.0, 24.0, 0.0);
        let tick_interval = match kind {
            0 => 20 - context.game_manager.rank_level / 8,
            1 | 4 => 10 - context.game_manager.difficulty,
            2 | 3 => 10,
            _ => 10,
        };
        let ticked = tick_interval > 0 && self.records[index].timer.has_ticked_every(tick_interval);
        let Some(ExAttackExtra::Rotating(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                if timer > 20 {
                    let position = self.records[index].position;
                    if context.check_bullet_collision(opponent, position, collision_size) == 2 {
                        extra.state = 2;
                        self.records[index].timer.set_current(0);
                        self.interrupt_record_vms(index);
                    } else {
                        if ticked {
                            match kind {
                                0 => {
                                    let accel = context.game_manager.rank_level as f32
                                        * 0.000_378_787_87
                                        + 0.015_833_333;
                                    let descriptor = Self::make_wait_accel_descriptor(
                                        position,
                                        6,
                                        5,
                                        2,
                                        6,
                                        extra.angle08,
                                        0.0,
                                        (0, 0, 80),
                                        (1, 0, 120, accel, -999.0),
                                        0x0002_0014,
                                    );
                                    self.spawn_bullet_event(opponent, descriptor, true);
                                }
                                1 | 4 => {
                                    let bullet_angle = wrap_add(extra.angle0c, 0.104_719_76);
                                    extra.angle0c = bullet_angle;
                                    let state7c =
                                        context.players[(1 - opponent) as usize].header.state7c;
                                    let count1 = (state7c / 5 + 2) as i16;
                                    let accel = (state7c as f32 * 0.1 + 2.0)
                                        * 0.008_333_334;
                                    let descriptor = Self::make_wait_accel_descriptor(
                                        position,
                                        6,
                                        5,
                                        count1,
                                        2,
                                        bullet_angle,
                                        0.0,
                                        (0, 0, 80),
                                        (1, 0, 120, accel, -999.0),
                                        0x0002_0014,
                                    );
                                    if kind == 1 {
                                        let mut descriptor2 = descriptor.clone();
                                        descriptor2.bullet_type = 0;
                                        descriptor2.aim_mode = 3;
                                        descriptor2.angle = wrap_add(PI, -extra.angle0c);
                                        self.spawn_bullet_event(opponent, descriptor2, true);
                                    }
                                    self.spawn_bullet_event(opponent, descriptor, true);
                                }
                                2 | 3 => {
                                    let bullet_angle = if kind == 2 {
                                        let angle = wrap_add(extra.angle0c, 0.104_719_76);
                                        extra.angle0c = angle;
                                        angle
                                    } else {
                                        extra.angle0c = wrap_add(extra.angle0c, 0.104_719_76);
                                        extra.angle08
                                    };
                                    let state80 =
                                        context.players[(1 - opponent) as usize].header.state80;
                                    let accel = (state80 as f32 * 0.05 + 2.0)
                                        * 0.008_333_334;
                                    let descriptor = Self::make_wait_accel_descriptor(
                                        position,
                                        if extra.toggle04 != 0 { 6 } else { 0 },
                                        5,
                                        1,
                                        2,
                                        bullet_angle,
                                        0.0,
                                        (0, 0, 80),
                                        (1, 0, 120, accel, -999.0),
                                        0x0002_0014,
                                    );
                                    self.spawn_bullet_event(opponent, descriptor, true);
                                    extra.toggle04 = 1 - extra.toggle04;
                                }
                                _ => {}
                            }
                        }
                        let angle = extra.angle08;
                        let p = crate::core::unsorted::fmath::polar(angle, 1.5);
                        self.records[index].position += Float3::new(p[0], p[1], 0.0);
                        if kind == 0 {
                            extra.angle08 = wrap_add(extra.angle08, extra.angular_velocity10);
                        }
                        let new_pos = self.records[index].position;
                        if new_pos.y >= 480.0
                            || new_pos.y <= -32.0
                            || new_pos.x >= 176.0
                            || new_pos.x <= -176.0
                        {
                            finish = true;
                        }
                    }
                }
                self.records[index].rotation = extra.angle08;
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point2c.x,
                    extra.point2c.y,
                    extra.point20.x,
                    extra.point20.y,
                    extra.control44.x,
                    extra.control44.y,
                    extra.control38.x,
                    extra.control38.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 9,
                    });
                    extra.state += 1;
                    self.records[index].position = extra.spawn50;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Rotating(extra));
        finish
    }

    fn update_type6(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.update_rotating_common(index, context, 0)
    }
    fn update_type7(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.update_rotating_common(index, context, 1)
    }
    fn update_type8_9(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.update_rotating_common(index, context, 4)
    }
    fn update_type11(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.update_rotating_common(index, context, 2)
    }
    fn update_type12(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        self.update_rotating_common(index, context, 3)
    }

    fn update_type13(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let collision_size = Float3::new(24.0, 24.0, 0.0);
        let ticked2 = self.records[index].timer.has_ticked_every(2);
        let Some(ExAttackExtra::Common(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                if ticked2 {
                    let position = self.records[index].position;
                    self.events.push(ExAttackEvent::SpawnEffect {
                        side: opponent as usize,
                        id: EFFECT_SPECIAL_ATTACK_TRAIL,
                        position,
                        count: 1,
                        color: u32::MAX,
                    });
                }
                if timer > 20 {
                    let position = self.records[index].position;
                    if context.check_bullet_collision(opponent, position, collision_size) == 2 {
                        extra.state = 2;
                        self.records[index].timer.set_current(0);
                        self.interrupt_record_vms(index);
                    } else {
                        context.player(opponent).append_circle_record(position, 14.0, 0);
                    }
                    if timer > 300 {
                        extra.state = 2;
                        self.records[index].timer.set_current(0);
                        self.interrupt_record_vms(index);
                    }
                }
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.point34.x,
                    extra.point34.y,
                    extra.point28.x,
                    extra.point28.y,
                    timer as f32,
                    180.0,
                );
                self.records[index].position = pos;
                if timer > 180 {
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 9,
                    });
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Common(extra));
        finish
    }

    fn update_type14(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let collision_size = Float3::new(24.0, 24.0, 0.0);
        let Some(ExAttackExtra::Fan(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            0 => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.point34.x,
                    extra.point34.y,
                    extra.point28.x,
                    extra.point28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 9,
                    });
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                }
            }
            1 => {
                let position = self.records[index].position;
                let opponent_pos = context.players[opponent as usize].position;
                let delta = opponent_pos - position;
                self.records[index].position += extra.motion04;
                let new_pos = self.records[index].position;
                if context.check_bullet_collision(opponent, new_pos, collision_size) == 2
                    || new_pos.y > 480.0
                {
                    finish = true;
                } else if delta.x * delta.x + delta.y * delta.y < 9216.0 {
                    self.events.push(ExAttackEvent::PlaySound {
                        id: SOUND_LASER_0,
                        pan: if opponent != 0 { 500 } else { -500 },
                    });
                    if let Some(vm) = self.records[index].vms.first_mut() {
                        vm.flags &= !1;
                        vm.ip = None;
                        vm.color1 = [255; 4];
                    }
                    extra.state += 1;
                    self.records[index].timer.set_current(0);
                }
            }
            2 => {
                let t = timer as f32;
                let remaining = 1.0 - t * 0.020_833_334;
                extra.value50 = (1.0 - remaining * remaining) * 64.0;
                let value50 = extra.value50;
                let position = self.records[index].position;
                if timer > 1 {
                    if context.check_bullet_collision(opponent, position, collision_size) == 2 {
                        extra.state += 1;
                        self.records[index].timer.set_current(0);
                    } else {
                        context
                            .player(opponent)
                            .append_circle_record(position, value50 * 0.8, 0);
                    }
                    if timer >= 30 {
                        extra.state += 1;
                        self.records[index].timer.set_current(0);
                    }
                }
            }
            3 => {
                let timer_f = timer as f32;
                let mut angle = -PI;
                for group in 0..4usize {
                    for sample in 0..32usize {
                        if angle >= PI {
                            angle -= TWO_PI;
                        }
                        extra.fan_groups2e8[group][0].pos.z = 0.0;
                        extra.random_d38[group][sample] =
                            context.rng.f32_signed_in_range(timer_f);
                        angle += 0.202_683_4;
                    }
                    angle += 0.050_670_85;
                }
                if timer >= 30 {
                    finish = true;
                }
            }
            _ => {}
        }
        self.records[index].extra = Some(ExAttackExtra::Fan(extra));
        finish
    }

    fn update_type15(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let Some(ExAttackExtra::Common(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                if timer > 20 {
                    let mut descriptor = BulletSpawnDescriptor {
                        position: self.records[index].position,
                        bullet_type: 19,
                        aim_mode: 5,
                        count1: 8,
                        count2: 1,
                        color: 0,
                        angle: context.rng.f32_signed_in_range(PI),
                        speed1: 0.2,
                        transform_flags: 0x10,
                        ..BulletSpawnDescriptor::default()
                    };
                    descriptor.transforms[0] = BulletTransformRecord {
                        kind: 1,
                        int0: 0,
                        int1: 0,
                        float0: 120.0,
                        float1: 0.016_666_668,
                        allow_while_active: -999,
                    };
                    self.spawn_bullet_event(opponent, descriptor.clone(), true);
                    descriptor.aim_mode = 3;
                    descriptor.color = 4;
                    descriptor.transforms[0] = BulletTransformRecord {
                        kind: 1,
                        int0: 0,
                        int1: 0,
                        float0: 100.0,
                        float1: 0.016,
                        allow_while_active: -999,
                    };
                    self.spawn_bullet_event(opponent, descriptor, true);
                    finish = true;
                }
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.point34.x,
                    extra.point34.y,
                    extra.point28.x,
                    extra.point28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 8,
                    });
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Common(extra));
        finish
    }

    fn update_type16_23(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
    ) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let collision_size = Float3::new(24.0, 24.0, 0.0);
        let Some(ExAttackExtra::Scalar16(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                if timer > 20 {
                    let pos = self.records[index].position;
                    if context.check_bullet_collision(opponent, pos, collision_size) == 2 {
                        extra.state = 2;
                        self.records[index].timer.set_current(0);
                        self.interrupt_record_vms(index);
                    } else {
                        self.records[index].position += extra.motion04;
                        extra.motion04.x += extra.scalar10;
                        if self.records[index].position.x < -144.0
                            || self.records[index].position.x > 144.0
                        {
                            extra.motion04.x *= -1.0;
                        }
                        if self.records[index].position.y >= 464.0 {
                            finish = true;
                        } else {
                            let pos = self.records[index].position;
                            context.player(opponent).append_circle_record(pos, 13.0, 0);
                        }
                    }
                }
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point20.x,
                    extra.point20.y,
                    extra.point14.x,
                    extra.point14.y,
                    extra.control38.x,
                    extra.control38.y,
                    extra.control2c.x,
                    extra.control2c.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    extra.state += 1;
                    self.records[index].position = extra.spawn44;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                    if self.records[index].position.x < 0.0 {
                        self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                            side: side as usize,
                            vm_index: 0,
                            script: 11,
                        });
                        extra.scalar10 = -0.03;
                    } else {
                        self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                            side: side as usize,
                            vm_index: 0,
                            script: 12,
                        });
                        extra.scalar10 = 0.03;
                    }
                    extra.motion04.y = 2.0;
                    extra.motion04.x = 0.0;
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Scalar16(extra));
        finish
    }

    fn update_type17(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let collision_size = Float3::new(24.0, 24.0, 0.0);
        let Some(ExAttackExtra::Type17(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                if timer > 20 {
                    let pos = self.records[index].position;
                    if context.check_bullet_collision(opponent, pos, collision_size) == 2 {
                        extra.state = 2;
                        self.records[index].timer.set_current(0);
                        self.interrupt_record_vms(index);
                    } else {
                        let motion = Float3::new(extra.scalar04, extra.scalar08, extra.scalar0c);
                        self.records[index].position += motion;
                        let pos = self.records[index].position;
                        let radius = if extra.variant4c < 2 { 28.0 } else { 18.0 };
                        context.player(opponent).append_circle_record(pos, radius, 0);
                        if pos.y >= 512.0 {
                            finish = true;
                        }
                    }
                }
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.control34.x,
                    extra.control34.y,
                    extra.control28.x,
                    extra.control28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    extra.variant4c = context.rng.u16_mod(4) as i16;
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: i32::from(extra.variant4c) + 9,
                    });
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Type17(extra));
        finish
    }

    fn update_type18_24(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let collision_size = Float3::new(24.0, 24.0, 0.0);
        let Some(ExAttackExtra::Type18(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            0 => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.control34.x,
                    extra.control34.y,
                    extra.control28.x,
                    extra.control28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    for (vm_index, script) in [9, 10, 10, 10].into_iter().enumerate() {
                        self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                            side: side as usize,
                            vm_index,
                            script,
                        });
                    }
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                    let pos = self.records[index].position;
                    extra.angle4c = context.players[opponent as usize].angle_to_point(pos);
                    extra.speed50 = 0.2;
                    extra.reflected54 = 0;
                    extra.trail_positions58 = [pos; 16];
                    let rotation = self.records[index].rotation;
                    extra.trail_angles118 = [rotation; 16];
                }
            }
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                for i in (1..16).rev() {
                    extra.trail_positions58[i] = extra.trail_positions58[i - 1];
                    extra.trail_angles118[i] = extra.trail_angles118[i - 1];
                }
                let pos = self.records[index].position;
                extra.trail_positions58[0] = pos;
                extra.trail_angles118[0] = extra.angle4c;
                {
                    let record = &mut self.records[index];
                    if let Some(vm) = record.vms.get_mut(0) {
                        vm.rotation.z = extra.angle4c;
                        vm.flags |= 4;
                    }
                    let offsets = [
                        extra.trail_positions58[1] - pos,
                        extra.trail_positions58[3] - pos,
                        extra.trail_positions58[5] - pos,
                    ];
                    let angles = [
                        extra.trail_angles118[1],
                        extra.trail_angles118[3],
                        extra.trail_angles118[5],
                    ];
                    for vm_index in 1..4 {
                        if let Some(vm) = record.vms.get_mut(vm_index) {
                            vm.pos2 = offsets[vm_index - 1];
                            vm.rotation.z = angles[vm_index - 1];
                            vm.flags |= 4;
                        }
                    }
                }
                if timer > 20 {
                    let p = crate::core::unsorted::fmath::polar(extra.angle4c, extra.speed50);
                    extra.motion04 = Float3::new(p[0], p[1], 0.0);
                    extra.speed50 += 0.1;
                    if context.check_bullet_collision(opponent, pos, collision_size) == 2 {
                        extra.state = 2;
                        self.records[index].timer.set_current(0);
                        self.interrupt_record_vms(index);
                        self.records[index].extra = Some(ExAttackExtra::Type18(extra));
                        return false;
                    }
                    self.records[index].position += extra.motion04;
                    let new_pos = self.records[index].position;
                    if extra.reflected54 == 0
                        && (new_pos.x < -144.0 || new_pos.x > 144.0)
                    {
                        extra.motion04.x = -extra.motion04.x;
                        extra.angle4c = wrap_add(PI - extra.angle4c, 0.0);
                        extra.reflected54 = 1;
                    }
                    let p = crate::core::unsorted::fmath::polar(extra.angle4c, extra.speed50);
                    let collision_point = Float3::new(p[0], p[1], 0.0) + new_pos;
                    context
                        .player(opponent)
                        .append_circle_record(collision_point, 12.0, 0);
                    if new_pos.y >= 480.0 {
                        finish = true;
                    }
                }
            }
            _ => {}
        }
        self.records[index].extra = Some(ExAttackExtra::Type18(extra));
        finish
    }

    fn update_type19(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let Some(ExAttackExtra::Ring(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            0 => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.control34.x,
                    extra.control34.y,
                    extra.control28.x,
                    extra.control28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 9,
                    });
                    if let Some(vm) = self.records[index].vms.first_mut() {
                        vm.flags &= !2;
                    }
                }
            }
            1 => {
                extra.vertices4c[0].u += extra.drift67c;
                if extra.vertices4c[0].u < 0.0 {
                    for vertex in &mut extra.vertices4c {
                        vertex.u += 1.0;
                    }
                }
                extra.vertices4c[0].v += extra.drift67c;
                if extra.vertices4c[0].v < 0.0 {
                    for vertex in &mut extra.vertices4c {
                        vertex.v += 1.0;
                    }
                }
                let mut angle = -PI;
                for sample in 0..32usize {
                    extra.vertices4c[sample + 1].u += extra.drift67c;
                    if extra.vertices4c[sample + 1].u < 0.0 {
                        for vertex in &mut extra.vertices4c {
                            vertex.u += 1.0;
                        }
                    }
                    extra.vertices4c[sample + 1].v += extra.drift67c;
                    if extra.vertices4c[sample + 1].v < 0.0 {
                        for vertex in &mut extra.vertices4c {
                            vertex.v += 1.0;
                        }
                    }
                    extra.magnitudes578[sample] += extra.angular_steps5fc[sample];
                    let p = crate::core::unsorted::fmath::polar(angle, extra.magnitudes578[sample]);
                    extra.history3e8[sample + 1] = Float3::new(
                        p[0] + extra.spawn40.x,
                        p[1] + extra.spawn40.y,
                        extra.spawn40.z,
                    );
                    angle += 0.202_683_4;
                }
                if timer < 300 && timer > 20 {
                    let opponent_pos = context.players[opponent as usize].position;
                    let delta = opponent_pos - self.records[index].position;
                    if delta.x * delta.x + delta.y * delta.y <= 4096.0 {
                        let player = context.player(opponent);
                        player.movement.speed_multiplier2 *= 0.4;
                        player.movement.speed_multiplier3 *= 0.4;
                    }
                }
                let flags = self.records[index]
                    .vms
                    .first()
                    .map_or(0u32, |vm| vm.flags & 0xFF);
                if flags & 1 == 0 {
                    finish = true;
                }
            }
            2 if timer > 20 => finish = true,
            2 => {}
            _ => {}
        }
        self.records[index].extra = Some(ExAttackExtra::Ring(extra));
        finish
    }

    fn update_type20(&mut self, index: usize, _context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let opponent = self.records[index].opponent_side;
        let Some(ExAttackExtra::Type20(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                if timer >= 30 {
                    finish = true;
                } else if self.records[index].timer.has_ticked_every(2) {
                    let descriptor = BulletSpawnDescriptor {
                        position: self.records[index].position,
                        color: (extra.counter58 % 3) as i16,
                        angle: extra.angle50,
                        speed1: extra.speed4c,
                        bullet_type: 21,
                        aim_mode: 5,
                        count1: 8,
                        count2: 1,
                        transform_flags: 0,
                        ..BulletSpawnDescriptor::default()
                    };
                    self.spawn_bullet_event(opponent, descriptor, false);
                    extra.angle50 += extra.angle_step54;
                    extra.counter58 = extra.counter58.wrapping_add(1);
                    extra.speed4c += 0.2;
                }
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.control34.x,
                    extra.control34.y,
                    extra.control28.x,
                    extra.control28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                    if let Some(vm) = self.records[index].vms.first_mut() {
                        vm.flags &= !2;
                    }
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Type20(extra));
        finish
    }

    fn update_type21(&mut self, index: usize, _context: &mut ExAttackManagerContext<'_>) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let Some(ExAttackExtra::Ring(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            0 => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.control34.x,
                    extra.control34.y,
                    extra.control28.x,
                    extra.control28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 11,
                    });
                    if let Some(vm) = self.records[index].vms.first_mut() {
                        vm.flags &= !2;
                    }
                }
            }
            1 => {
                let mut uv_angle = extra.angle688;
                let mut history_angle = -PI;
                for sample in 0..32usize {
                    let uv = crate::core::unsorted::fmath::polar(uv_angle, 0.5);
                    extra.vertices4c[sample + 1].u = uv[0] + 0.5;
                    extra.vertices4c[sample + 1].v = uv[1] + 0.5;
                    uv_angle = wrap_add(uv_angle, 0.202_683_4);
                    extra.magnitudes578[sample] += extra.angular_steps5fc[sample];
                    let p = crate::core::unsorted::fmath::polar(
                        history_angle,
                        extra.magnitudes578[sample],
                    );
                    extra.history3e8[sample + 1] = Float3::new(
                        p[0] + extra.spawn40.x,
                        p[1] + extra.spawn40.y,
                        extra.spawn40.z,
                    );
                    history_angle += 0.202_683_4;
                }
                extra.angle688 = wrap_add(extra.angle688, 0.052_359_88);
                let position = self.records[index].position;
                self.events.push(ExAttackEvent::ConvertNearbyBullets {
                    record_index: index,
                    side: opponent as usize,
                    position,
                    radius_squared: 1024.0,
                    primary: true,
                });
                self.events.push(ExAttackEvent::ConvertNearbyBullets {
                    record_index: index,
                    side: opponent as usize,
                    position,
                    radius_squared: 1024.0,
                    primary: false,
                });
                let flags = self.records[index]
                    .vms
                    .first()
                    .map_or(0u32, |vm| vm.flags & 0xFF);
                if flags & 1 == 0 {
                    finish = true;
                }
            }
            2 if timer > 20 => finish = true,
            2 => {}
            _ => {}
        }
        self.records[index].extra = Some(ExAttackExtra::Ring(extra));
        finish
    }

    fn update_type25_26(
        &mut self,
        index: usize,
        context: &mut ExAttackManagerContext<'_>,
        variant26: bool,
    ) -> bool {
        let timer = self.record_timer(index);
        let side = self.records[index].side;
        let opponent = self.records[index].opponent_side;
        let ticked3 = self.records[index].timer.has_ticked_every(3);
        let Some(ExAttackExtra::Common(mut extra)) = self.records[index].extra.take() else {
            return false;
        };
        let mut finish = false;
        match extra.state {
            2 => {
                if timer > 20 {
                    finish = true;
                }
            }
            1 => {
                if timer > 20 {
                    if ticked3 {
                        let position = self.records[index].position;
                        if variant26 {
                            let descriptor = BulletSpawnDescriptor {
                                position,
                                bullet_type: 19,
                                aim_mode: 2,
                                count1: 1,
                                count2: 1,
                                color: 2,
                                angle: 0.0,
                                speed1: 0.2,
                                transform_flags: 0x10,
                                ..BulletSpawnDescriptor::default()
                            };
                            self.spawn_bullet_event(opponent, descriptor, true);
                        } else {
                            let mut position = position;
                            position.y += 24.0;
                            let mut descriptor = BulletSpawnDescriptor {
                                position,
                                bullet_type: 19,
                                aim_mode: 3,
                                count1: 1,
                                count2: 1,
                                color: 1,
                                angle: FRAC_PI_2,
                                speed1: 1.2,
                                transform_flags: 0x20,
                                ..BulletSpawnDescriptor::default()
                            };
                            descriptor.transforms[0] = BulletTransformRecord {
                                kind: 2,
                                int0: 0,
                                int1: 0,
                                float0: 120.0,
                                float1: context.rng.f32_signed_in_range(0.015_707_964),
                                allow_while_active: 10,
                            };
                            self.spawn_bullet_event(opponent, descriptor, true);
                        }
                    }
                    if timer > if variant26 { 50 } else { 60 } {
                        finish = true;
                    }
                }
            }
            _ => {
                let mut pos = self.records[index].position;
                interpolate_2d(
                    &mut pos.x,
                    &mut pos.y,
                    extra.point1c.x,
                    extra.point1c.y,
                    extra.point10.x,
                    extra.point10.y,
                    extra.point34.x,
                    extra.point34.y,
                    extra.point28.x,
                    extra.point28.y,
                    timer as f32,
                    90.0,
                );
                self.records[index].position = pos;
                if timer > 90 {
                    self.events.push(ExAttackEvent::ExecutePlayerAnmScript {
                        side: side as usize,
                        vm_index: 0,
                        script: 8,
                    });
                    extra.state += 1;
                    self.records[index].position = extra.spawn40;
                    self.records[index].header_state = opponent;
                    self.records[index].timer.set_current(0);
                }
            }
        }
        self.records[index].extra = Some(ExAttackExtra::Common(extra));
        finish
    }

    /// `ExAttackManager::OnDraw0`/`OnDraw1` draw-callback preparation.
    pub fn on_draw(&mut self, context: &mut ExAttackManagerContext<'_>) {
        for list_index in 0..3 {
            let indices = self.draw_lists[list_index].clone();
            for index in indices {
                if !self.records[index].active {
                    continue;
                }
                match self.records[index].type_id {
                    14 | 22 => self.draw_type14(index, context),
                    19 | 21 => self.draw_type19_21(index, context),
                    _ => {}
                }
            }
        }
    }

    fn draw_type14(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) {
        let side = self.records[index].side;
        let position = self.records[index].position;
        let timer = self.records[index].timer.current;
        let Some(ExAttackExtra::Fan(mut extra)) = self.records[index].extra.take() else {
            return;
        };
        if extra.state >= 2 {
            let mut angle = -PI;
            let alpha: i32 = if extra.state == 2 {
                0xFF
            } else {
                0xFF - timer * 0xFF / 30
            };
            extra.center_fan54[0].pos = Float3::new(
                context.transform_x(side, position.x),
                context.transform_y(side, position.y),
                0.0,
            );
            extra.center_fan54[0].rhw = 1.0;
            extra.center_fan54[0].diffuse = (((alpha / 2) as u32) << 24) | 0x00FF_FFFF;
            for i in 1..33usize {
                if angle >= PI {
                    angle -= TWO_PI;
                }
                let p = crate::core::unsorted::fmath::polar(angle, extra.value50);
                extra.center_fan54[i] = ExAttackFanVertex {
                    pos: Float3::new(
                        context.transform_x(side, p[0] + position.x),
                        context.transform_y(side, p[1] + position.y),
                        0.0,
                    ),
                    rhw: 1.0,
                    diffuse: ((alpha as u32) << 24) | 0x00FF_4040,
                };
                angle += 0.202_683_4;
            }
            if let Some(vm) = self.records[index].vms.first_mut() {
                vm.color1 = [255; 4];
            }
            self.events.push(ExAttackEvent::DrawTriangleFan {
                record_index: index,
                vertex_count: 33,
            });
            let group_count = if extra.state == 1 { 1 } else { 4 };
            for group in 0..group_count {
                for sample in 0..32usize {
                    if angle >= PI {
                        angle -= TWO_PI;
                    }
                    let radius = extra.random_d38[group][sample] + extra.value50;
                    let p = crate::core::unsorted::fmath::polar(angle, radius);
                    extra.fan_groups2e8[group][sample] = ExAttackFanVertex {
                        pos: Float3::new(
                            context.transform_x(side, p[0] + position.x),
                            context.transform_y(side, p[1] + position.y),
                            0.0,
                        ),
                        rhw: 1.0,
                        diffuse: ((alpha as u32) << 24) | 0x00FF_FFFF,
                    };
                    angle += 0.202_683_4;
                }
                self.events.push(ExAttackEvent::DrawLineStrip {
                    record_index: index,
                    group,
                });
                if extra.state != 1 {
                    angle += 0.050_670_85;
                }
            }
            extra.draw_pending4c = 0;
        }
        self.records[index].extra = Some(ExAttackExtra::Fan(extra));
    }


    fn draw_type19_21(&mut self, index: usize, context: &mut ExAttackManagerContext<'_>) {
        let side = self.records[index].side;
        let alpha = self
            .records[index]
            .vms
            .first()
            .map_or(255u8, |vm| vm.color1[3]);
        let Some(ExAttackExtra::Ring(mut extra)) = self.records[index].extra.take() else {
            return;
        };
        if extra.state >= 1 {
            let mut angle = -PI;
            let first = extra.history3e8[0];
            extra.vertices4c[0].pos = Float3::new(
                context.transform_x(side, first.x),
                context.transform_y(side, first.y),
                0.0,
            );
            extra.vertices4c[0].diffuse = ((alpha as u32) << 24) | 0x00FF_FFFF;
            for step in 0..31usize {
                if angle >= PI {
                    angle -= TWO_PI;
                }
                let hist = extra.history3e8[step + 1];
                extra.vertices4c[step + 1].pos = Float3::new(
                    context.transform_x(side, hist.x),
                    context.transform_y(side, hist.y),
                    0.0,
                );
                extra.vertices4c[step + 1].diffuse = 0x0080_80FF;
                angle += 0.202_683_4;
            }
            extra.vertices4c[32] = extra.vertices4c[1];
            self.events.push(ExAttackEvent::DrawTexturedTriangleFan {
                record_index: index,
                vertex_count: 33,
            });
        }
        extra.draw_pending684 = 0;
        self.records[index].extra = Some(ExAttackExtra::Ring(extra));
    }
}

#[allow(clippy::too_many_arguments)]
fn interpolate_2d(
    out_x: &mut f32,
    out_y: &mut f32,
    end_x: f32,
    end_y: f32,
    start_x: f32,
    start_y: f32,
    end_tangent_x: f32,
    end_tangent_y: f32,
    start_tangent_x: f32,
    start_tangent_y: f32,
    time: f32,
    duration: f32,
) {
    let t = time / duration;
    let start_weight = (t - 1.0) * (t - 1.0) * (2.0 * t + 1.0);
    let end_weight = t * t * (3.0 - 2.0 * t);
    let start_tangent_weight = (1.0 - t) * (1.0 - t) * t;
    let end_tangent_weight = (t - 1.0) * t * t;
    *out_x = end_weight * end_x
        + start_weight * start_x
        + end_tangent_weight * end_tangent_x
        + start_tangent_weight * start_tangent_x;
    *out_y = end_weight * end_y
        + start_weight * start_y
        + end_tangent_weight * end_tangent_y
        + start_tangent_weight * start_tangent_y;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context_parts() -> (GameManager, [PlayerState; 2], Rng, PlayerFrameInputs) {
        let mut gm = GameManager::default();
        gm.initialize_coordinate_bounds();
        gm.sides[0].character_id = 0;
        gm.sides[1].character_id = 0;
        let players = [PlayerState::new(0, 0, 0), PlayerState::new(1, 0, 0)];
        let rng = Rng::new(42);
        let inputs = PlayerFrameInputs::default();
        (gm, players, rng, inputs)
    }

    fn with_context<R>(
        context_fn: impl FnOnce(&mut ExAttackManagerContext<'_>) -> R,
    ) -> R {
        let (mut gm, mut players, mut rng, inputs) = context_parts();
        let mut context = ExAttackManagerContext {
            game_manager: &mut gm,
            players: &mut players,
            rng: &mut rng,
            frame_inputs: &inputs,
            render_origins: [PlayerRenderOrigin::default(); 2],
        };
        context_fn(&mut context)
    }

    #[test]
    fn controller_limits_reset_and_spawn_events() {
        let mut controller = ExAttackManager::new();
        let (mut gm, mut players, mut rng, inputs) = context_parts();
        gm.sides[0].character_id = 0;
        gm.sides[1].character_id = 2;
        gm.difficulty = 3;
        controller.added_callback(&gm);
        assert_eq!(
            controller.side_limits,
            [EX_ATTACK_BASE_LIMIT_TABLE[0] + 3, EX_ATTACK_BASE_LIMIT_TABLE[2] + 3]
        );
        let mut context = ExAttackManagerContext {
            game_manager: &mut gm,
            players: &mut players,
            rng: &mut rng,
            frame_inputs: &inputs,
            render_origins: [PlayerRenderOrigin::default(); 2],
        };
        controller.events.clear();
        let index = controller.spawn(0, Float3::new(10.0, 20.0, 0.0), 0, 0, None, &mut context);
        assert_eq!(index, 0);
        assert!(controller.records[0].active);
        assert_eq!(controller.records[0].type_id, 0);
        assert_eq!(controller.records[0].opponent_side, 1);
        assert_eq!(controller.records[0].header_state, 2);
        assert_eq!(controller.records[0].vms.len(), 1);
        assert!(controller.events.contains(&ExAttackEvent::PlaySound {
            id: SOUND_EX_ATTACK,
            pan: -500
        }));
        assert!(controller.events.contains(&ExAttackEvent::ExecuteEffectAnmScript {
            side: 0,
            vm_count: 1,
            script: 37
        }));
        let Some(ExAttackExtra::Common(extra)) = controller.records[0].extra.as_ref() else {
            panic!("missing common extra");
        };
        assert_eq!(extra.state, 0);
        assert!(extra.spawn40.x >= -152.0 && extra.spawn40.x <= 152.0);
        assert!(extra.spawn40.y >= 0.0 && extra.spawn40.y <= 128.0);
        assert_eq!(extra.spawn40.z, 0.0);
        assert_eq!(extra.point10, Float3::new(10.0 - (-144.0), 20.0, 0.0));

        // Type 15 is translated; out-of-table type 27 returns the sentinel.
        let index15 = controller.spawn(15, Float3::new(1.0, 2.0, 0.0), 0, 0, None, &mut context);
        assert_eq!(index15, 1);
        assert!(controller.records[index15].active);
        assert_eq!(
            controller.spawn(27, Float3::default(), 0, 0, None, &mut context),
            EX_ATTACK_SENTINEL_INDEX
        );
    }

    #[test]
    fn type0_lifecycle_interpolates_then_bounces_and_appends_query() {
        with_context(|context| {
            let mut controller = ExAttackManager::new();
            controller.added_callback(context.game_manager);
            let index = controller.spawn(0, Float3::new(10.0, 20.0, 0.0), 0, 0, None, context);
            assert_eq!(index, 0);
            // At timer 0 the Bezier evaluates to the start point (point10).
            controller.on_update(context);
            let p0 = controller.records[0].position;
            assert_eq!(controller.records[0].timer.current, 1);
            assert_eq!(controller.active_counts[0], 1);
            assert_eq!(controller.draw_lists[0], vec![0]);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::ExecuteMainVm { record_index: 0, vm_index: 0 }
            )));
            let _ = p0;

            controller.events.clear();
            controller.records[0].timer.set_current(91);
            controller.on_update(context);
            assert_eq!(controller.records[0].header_state, 1);
            assert_eq!(controller.records[0].timer.current, 1);
            assert!(controller.events.contains(&ExAttackEvent::ExecutePlayerAnmScript {
                side: 0,
                vm_index: 0,
                script: 9,
            }));
            let spawn40 = controller.records[0].position;

            // State 1: advance, bounce at x>144 and append circle query.
            controller.events.clear();
            controller.records[0].position = Float3::new(150.0, 100.0, 0.0);
            if let Some(ExAttackExtra::Common(extra)) = controller.records[0].extra.as_mut() {
                extra.motion04 = Float3::new(2.0, 0.0, 0.0);
            }
            controller.records[0].timer.set_current(25);
            context.players[1].collision_query.clear();
            controller.on_update(context);
            let pos = controller.records[0].position;
            assert!(pos.x > 144.0);
            if let Some(ExAttackExtra::Common(extra)) = controller.records[0].extra.as_ref() {
                assert!(extra.motion04.x < 0.0);
                assert!((extra.motion04.y - 0.04).abs() < 1e-6);
            }
            assert_eq!(context.players[1].collision_query.len(), 1);
            assert_eq!(context.players[1].collision_query[0].radius, 18.0);
            assert_ne!(spawn40, Float3::default());

            // State 2 expires after timer > 20.
            if let Some(ExAttackExtra::Common(extra)) = controller.records[0].extra.as_mut() {
                extra.state = 2;
            }
            controller.records[0].timer.set_current(21);
            controller.on_update(context);
            assert!(!controller.records[0].active);
        });
    }

    #[test]
    fn type1_type2_type5_type13_init_and_update_events() {
        with_context(|context| {
            let mut controller = ExAttackManager::new();
            controller.added_callback(context.game_manager);
            let t1 = controller.spawn(1, Float3::new(5.0, 6.0, 0.0), 0, 0, None, context);
            assert_eq!(controller.records[t1].timer.current, 90);
            let t2 = controller.spawn(2, Float3::new(5.0, 6.0, 0.0), 0, 0, None, context);
            controller.events.clear();
            controller.records[t2].timer.set_current(91);
            controller.on_update(context);
            assert!(!controller.records[t2].active);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::SpawnEnemyUsingOpposingEcl {
                    side: 1,
                    subroutine: 8,
                    life: 20,
                    defeat_token_type: -2,
                    score: 1000,
                    initial_variables,
                    ..
                } if initial_variables[8] == 0xBFC9_0FDBu32 as i32
            )));

            let t5 = controller.spawn(5, Float3::new(0.0, 0.0, 0.0), 0, 0, None, context);
            controller.events.clear();
            controller.records[t5].timer.set_current(41);
            controller.on_update(context);
            assert!(controller.events.contains(&ExAttackEvent::ExecutePlayerAnmScript {
                side: 0,
                vm_index: 0,
                script: 9,
            }));
            if let Some(ExAttackExtra::Vector5(extra)) = controller.records[t5].extra.as_ref() {
                assert_eq!(extra.state, 1);
                assert_eq!(extra.spawn4c.y, 16.0);
            }
            controller.records[t5].timer.set_current(13);
            context.players[1].collision_query.clear();
            controller.on_update(context);
            assert_eq!(context.players[1].collision_query.len(), 1);
            assert_eq!(context.players[1].collision_query[0].half_size.x, 3.0);

            let t13 = controller.spawn(13, Float3::new(2.0, 3.0, 0.0), 0, 0, None, context);
            if let Some(ExAttackExtra::Common(extra)) = controller.records[t13].extra.as_mut() {
                extra.state = 1;
            }
            controller.events.clear();
            controller.records[t13].timer.set_current(22);
            controller.records[t13].timer.previous = 20;
            context.players[1].collision_query.clear();
            controller.on_update(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::SpawnEffect {
                    side: 1,
                    id: EFFECT_SPECIAL_ATTACK_TRAIL,
                    ..
                }
            )));
            assert!(context.players[1]
                .collision_query
                .iter()
                .any(|record| record.radius == 14.0));
        });
    }

    #[test]
    fn type3_spawns_type4_and_trails_move_and_query_player() {
        with_context(|context| {
            context.players[1].position = Float3::new(0.0, 0.0, 0.0);
            let mut controller = ExAttackManager::new();
            controller.added_callback(context.game_manager);
            controller.events.clear();
            let base = controller.spawn(3, Float3::new(100.0, 100.0, 0.0), 0, 0, None, context);
            assert_eq!(base, 0);
            assert_eq!(controller.records[0].vms.len(), 5);
            assert_eq!(controller.records[1].type_id, 4);
            assert_eq!(controller.records[1].parameter_record, Some(0));
            assert_eq!(controller.records[1].vms.len(), 5);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::ExecutePlayerAnmScript { side: 0, vm_index: 4, script: 13 }
            )));
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::ExecutePlayerAnmScript { side: 0, vm_index: 0, script: 14 }
            )));
            let angle = controller.records[0].rotation;
            let Some(ExAttackExtra::History32(base_extra)) = controller.records[0].extra.as_ref() else {
                panic!("base history");
            };
            let Some(ExAttackExtra::History32(sub_extra)) = controller.records[1].extra.as_ref() else {
                panic!("sub history");
            };
            assert_eq!(sub_extra.motion04, base_extra.motion04);
            assert!((angle.abs() - 3.0 * PI / 4.0).abs() < 0.2);

            // Advance the nested type-4 trail past timer 30: five circles are
            // appended to the opponent query.
            context.players[1].collision_query.clear();
            controller.records[1].timer.set_current(30);
            controller.on_update(context);
            assert_eq!(context.players[1].collision_query.len(), 5);
            assert!(context.players[1]
                .collision_query
                .iter()
                .all(|record| record.radius == 12.0));

            // When the source trail leaves state 0, type 4 interrupts all VMs
            // and starts its 15-frame fade state.
            if let Some(ExAttackExtra::History32(base_extra)) = controller.records[0].extra.as_mut() {
                base_extra.state = 1;
            }
            controller.records[1].timer.set_current(1);
            controller.on_update(context);
            if let Some(ExAttackExtra::History32(sub_extra)) = controller.records[1].extra.as_ref() {
                assert_eq!(sub_extra.state, 1);
            }
            assert!(controller.records[1]
                .vms
                .iter()
                .all(|vm| vm.pending_interrupt == 1));
        });
    }

    #[test]
    fn rotating_type6_and_type7_emit_bullet_patterns_and_finish_offscreen() {
        with_context(|context| {
            context.players[0].header.state7c = 15;
            let mut controller = ExAttackManager::new();
            controller.added_callback(context.game_manager);
            controller.events.clear();
            let t6 = controller.spawn(6, Float3::new(0.0, 100.0, 0.0), 0, 0, None, context);
            if let Some(ExAttackExtra::Rotating(extra)) = controller.records[t6].extra.as_mut() {
                extra.state = 1;
            }
            controller.records[t6].timer.previous = 1;
            controller.records[t6].timer.current = 40;
            controller.on_update(context);
            let descriptor = controller
                .events
                .iter()
                .find_map(|e| match e {
                    ExAttackEvent::SpawnBulletPatternPrimary { side: 1, descriptor } => {
                        Some(descriptor.clone())
                    }
                    _ => None,
                })
                .expect("type6 bullet pattern");
            assert_eq!(descriptor.bullet_type, 6);
            assert_eq!(descriptor.color, 6);
            assert_eq!(descriptor.count1, 2);
            assert_eq!(descriptor.aim_mode, 5);
            assert_eq!(descriptor.transform_flags, 0x0002_0014);

            controller.events.clear();
            let t7 = controller.spawn(7, Float3::new(0.0, 100.0, 0.0), 0, 0, None, context);
            if let Some(ExAttackExtra::Rotating(extra)) = controller.records[t7].extra.as_mut() {
                extra.state = 1;
            }
            controller.records[t7].timer.previous = 1;
            controller.records[t7].timer.current = 30;
            controller.records[t7].position = Float3::new(180.0, 100.0, 0.0);
            controller.on_update(context);
            let patterns: Vec<_> = controller
                .events
                .iter()
                .filter_map(|e| match e {
                    ExAttackEvent::SpawnBulletPatternPrimary { descriptor, .. } => {
                        Some(descriptor.clone())
                    }
                    _ => None,
                })
                .collect();
            assert!(patterns.len() >= 2);
            assert!(patterns.iter().any(|d| d.bullet_type == 6 && d.count1 == 5));
            assert!(patterns.iter().any(|d| d.bullet_type == 0 && d.aim_mode == 3));
            // The out-of-bounds position was checked on the frame, but the
            // record must expire once the position moves past 176.
            controller.records[t7].position = Float3::new(179.0, 100.0, 0.0);
            controller.records[t7].timer.current = 30;
            controller.on_update(context);
            assert!(!controller.records[t7].active);
        });
    }

    #[test]
    fn type14_fan_attack_progresses_clamps_and_draws_vertices() {
        with_context(|context| {
            context.players[1].position = Float3::new(100.0, 100.0, 0.0);
            let mut controller = ExAttackManager::new();
            controller.added_callback(context.game_manager);
            let index = controller.spawn(14, Float3::new(0.0, 0.0, 0.0), 0, 0, None, context);
            assert_eq!(controller.records[index].vms.len(), 1);
            controller.events.clear();
            controller.records[index].timer.set_current(91);
            controller.on_update(context);
            assert!(controller.events.contains(&ExAttackEvent::ExecutePlayerAnmScript {
                side: 0,
                vm_index: 0,
                script: 9,
            }));
            if let Some(ExAttackExtra::Fan(extra)) = controller.records[index].extra.as_ref() {
                assert_eq!(extra.state, 1);
            }
            // Force state 2 and verify expanding radius query.
            if let Some(ExAttackExtra::Fan(extra)) = controller.records[index].extra.as_mut() {
                extra.state = 2;
            }
            controller.records[index].timer.set_current(10);
            context.players[1].collision_query.clear();
            controller.on_update(context);
            assert_eq!(context.players[1].collision_query.len(), 1);
            assert!(context.players[1].collision_query[0].radius > 0.0);

            controller.events.clear();
            controller.draw_lists[0] = vec![index];
            controller.on_draw(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::DrawTriangleFan {
                    record_index: 0,
                    vertex_count: 33
                }
            )));
            assert_eq!(
                controller
                    .events
                    .iter()
                    .filter(|e| matches!(e, ExAttackEvent::DrawLineStrip { .. }))
                    .count(),
                4
            );
            if let Some(ExAttackExtra::Fan(extra)) = controller.records[index].extra.as_ref() {
                assert_eq!(extra.center_fan54[0].rhw, 1.0);
                assert_eq!(extra.center_fan54[1].diffuse & 0x00FF_FFFF, 0x00FF_4040);
                assert_eq!(extra.fan_groups2e8[0][0].diffuse & 0x00FF_FFFF, 0x00FF_FFFF);
                assert_eq!(extra.draw_pending4c, 0);
            }

            if let Some(ExAttackExtra::Fan(extra)) = controller.records[index].extra.as_mut() {
                extra.state = 3;
            }
            controller.records[index].timer.set_current(30);
            controller.on_update(context);
            assert!(!controller.records[index].active);
        });
    }
    #[test]
    fn types15_16_17_emit_bullet_events_and_move_circles() {
        with_context(|context| {
            let mut controller = ExAttackManager::new();
            controller.added_callback(context.game_manager);
            let t15 = controller.spawn(15, Float3::new(0.0, 100.0, 0.0), 0, 0, None, context);
            controller.events.clear();
            controller.records[t15].timer.set_current(91);
            controller.on_update(context);
            assert!(controller.events.contains(&ExAttackEvent::ExecutePlayerAnmScript {
                side: 0,
                vm_index: 0,
                script: 8,
            }));
            controller.events.clear();
            controller.records[t15].timer.set_current(21);
            controller.on_update(context);
            let patterns: Vec<_> = controller
                .events
                .iter()
                .filter_map(|e| match e {
                    ExAttackEvent::SpawnBulletPatternPrimary { descriptor, .. } => {
                        Some(descriptor.clone())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(patterns.len(), 2);
            assert!(patterns.iter().all(|d| d.bullet_type == 19 && d.count1 == 8));
            assert!(patterns.iter().any(|d| d.color == 0 && d.aim_mode == 5));
            assert!(patterns.iter().any(|d| d.color == 4 && d.aim_mode == 3));
            assert!(!controller.records[t15].active);

            let t16 = controller.spawn(16, Float3::new(20.0, 200.0, 0.0), 0, 0, None, context);
            controller.events.clear();
            controller.records[t16].timer.set_current(91);
            controller.on_update(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::ExecutePlayerAnmScript { script: 11 | 12, .. }
            )));
            if let Some(ExAttackExtra::Scalar16(extra)) = controller.records[t16].extra.as_ref() {
                assert_eq!(extra.state, 1);
                assert_eq!(extra.motion04.y, 2.0);
                assert!(extra.scalar10.abs() == 0.03);
            }
            context.players[1].collision_query.clear();
            controller.records[t16].timer.set_current(21);
            controller.on_update(context);
            assert!(context.players[1]
                .collision_query
                .iter()
                .any(|record| record.radius == 13.0));
            assert_eq!(
                controller
                    .events
                    .iter()
                    .filter(|e| matches!(
                        e,
                        ExAttackEvent::ExecutePlayerAnmScript { script: 11 | 12, .. }
                    ))
                    .count(),
                1
            );

            let t23 = controller.spawn(23, Float3::new(1.0, 2.0, 0.0), 0, 0, None, context);
            assert_eq!(controller.records[t23].timer.current, 90);

            let t17 = controller.spawn(17, Float3::new(0.0, 0.0, 0.0), 0, 0, None, context);
            if let Some(ExAttackExtra::Type17(extra)) = controller.records[t17].extra.as_mut() {
                extra.scalar08 = 2.5;
            }
            controller.events.clear();
            controller.records[t17].timer.set_current(91);
            controller.on_update(context);
            if let Some(ExAttackExtra::Type17(extra)) = controller.records[t17].extra.as_ref() {
                assert_eq!(extra.state, 1);
                assert!(extra.variant4c >= 0 && extra.variant4c < 4);
                assert!(controller.events.iter().any(|e| matches!(
                    e,
                    ExAttackEvent::ExecutePlayerAnmScript { side: 0, vm_index: 0, script }
                        if *script == i32::from(extra.variant4c) + 9
                )));
            }
            context.players[1].collision_query.clear();
            controller.records[t17].position = Float3::new(0.0, 0.0, 0.0);
            controller.records[t17].timer.set_current(21);
            controller.on_update(context);
            assert!(context.players[1]
                .collision_query
                .iter()
                .any(|record| record.radius == 28.0 || record.radius == 18.0));
        });
    }

    #[test]
    fn types18_19_20_21_22_25_26_update_and_draw() {
        with_context(|context| {
            let mut controller = ExAttackManager::new();
            controller.added_callback(context.game_manager);
            let t18 = controller.spawn(18, Float3::new(30.0, 80.0, 0.0), 0, 0, None, context);
            controller.events.clear();
            controller.records[t18].timer.set_current(91);
            controller.on_update(context);
            assert_eq!(
                controller
                    .events
                    .iter()
                    .filter(|e| matches!(
                        e,
                        ExAttackEvent::ExecutePlayerAnmScript { side: 0, script: 9 | 10, .. }
                    ))
                    .count(),
                4
            );
            if let Some(ExAttackExtra::Type18(extra)) = controller.records[t18].extra.as_ref() {
                assert_eq!(extra.state, 1);
                assert_eq!(extra.speed50, 0.2);
            }
            context.players[1].collision_query.clear();
            controller.records[t18].position = Float3::new(10.0, 100.0, 0.0);
            controller.records[t18].timer.set_current(21);
            controller.on_update(context);
            assert_eq!(context.players[1].collision_query.len(), 1);
            assert_eq!(context.players[1].collision_query[0].radius, 12.0);

            let t19 = controller.spawn(19, Float3::new(0.0, 0.0, 0.0), 0, 0, None, context);
            assert_eq!(controller.records[t19].vms.len(), 1);
            controller.events.clear();
            controller.records[t19].timer.set_current(91);
            controller.on_update(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::ExecutePlayerAnmScript { side: 0, script: 9, .. }
            )));
            if let Some(vm) = controller.records[t19].vms.first_mut() {
                vm.flags |= 1;
            }
            if let Some(ExAttackExtra::Ring(extra)) = controller.records[t19].extra.as_ref() {
                context.players[1].position = extra.spawn40;
            }
            context.players[1].movement.speed_multiplier2 = 1.0;
            context.players[1].movement.speed_multiplier3 = 1.0;
            controller.records[t19].timer.set_current(25);
            controller.on_update(context);
            assert!((context.players[1].movement.speed_multiplier2 - 0.4).abs() < 1e-5);
            assert!((context.players[1].movement.speed_multiplier3 - 0.4).abs() < 1e-5);
            controller.events.clear();
            controller.draw_lists[0] = vec![t19];
            controller.on_draw(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::DrawTexturedTriangleFan {
                    record_index,
                    vertex_count: 33
                } if *record_index == t19
            )));
            if let Some(vm) = controller.records[t19].vms.first_mut() {
                vm.flags &= !1;
            }
            controller.records[t19].timer.set_current(26);
            controller.on_update(context);
            assert!(!controller.records[t19].active);

            let t20 = controller.spawn(20, Float3::new(0.0, 0.0, 0.0), 0, 0, None, context);
            controller.records[t20].timer.set_current(91);
            controller.on_update(context);
            if let Some(vm) = controller.records[t20].vms.first_mut() {
                assert_eq!(vm.flags & 2, 0);
            }
            controller.events.clear();
            controller.records[t20].timer.previous = 1;
            controller.records[t20].timer.current = 2;
            controller.on_update(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::SpawnBulletPatternSecondary { descriptor, .. }
                    if descriptor.bullet_type == 21 && descriptor.count1 == 8
            )));
            if let Some(ExAttackExtra::Type20(extra)) = controller.records[t20].extra.as_ref() {
                assert_eq!(extra.counter58, 1);
                assert!((extra.speed4c - 1.2).abs() < 1e-5);
            }
            controller.records[t20].timer.set_current(30);
            controller.on_update(context);
            assert!(!controller.records[t20].active);

            let t21 = controller.spawn(21, Float3::new(0.0, 0.0, 0.0), 0, 0, None, context);
            controller.events.clear();
            controller.records[t21].timer.set_current(91);
            controller.on_update(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::ExecutePlayerAnmScript { script: 11, .. }
            )));
            if let Some(vm) = controller.records[t21].vms.first_mut() {
                vm.flags |= 1;
            }
            controller.events.clear();
            controller.records[t21].timer.set_current(5);
            controller.on_update(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::ConvertNearbyBullets {
                    primary: true,
                    radius_squared: 1024.0,
                    ..
                }
            )));
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::ConvertNearbyBullets {
                    primary: false,
                    ..
                }
            )));

            let parameter = Float3::new(10.0, 20.0, 0.5);
            let t22 = controller.spawn_parameterized(
                22,
                Float3::new(0.0, 0.0, 0.0),
                0,
                0,
                None,
                Some(parameter),
                context,
            );
            assert_eq!(controller.records[t22].parameter_vector, Some(parameter));
            if let Some(ExAttackExtra::Fan(extra)) = controller.records[t22].extra.as_ref() {
                let expected = crate::core::unsorted::fmath::polar(0.5, 2.0);
                assert!((extra.motion04.x - expected[0]).abs() < 1e-5);
                assert!((extra.motion04.y - expected[1]).abs() < 1e-5);
                assert_eq!(extra.spawn40, Float3::new(10.0, 20.0, 0.0));
                assert_eq!(extra.value50, 4.0);
            }

            let t25 = controller.spawn(25, Float3::new(0.0, 0.0, 0.0), 0, 0, None, context);
            controller.records[t25].timer.set_current(91);
            controller.on_update(context);
            controller.events.clear();
            controller.records[t25].timer.previous = 1;
            controller.records[t25].timer.current = 21;
            controller.on_update(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::SpawnBulletPatternPrimary { descriptor, .. }
                    if descriptor.bullet_type == 19
                        && descriptor.aim_mode == 3
                        && descriptor.color == 1
                        && descriptor.transform_flags == 0x20
            )));
            if let Some(ExAttackExtra::Common(extra)) = controller.records[t25].extra.as_ref() {
                assert_eq!(extra.state, 1);
            }
            controller.records[t25].timer.set_current(61);
            controller.on_update(context);
            assert!(!controller.records[t25].active);

            let t26 = controller.spawn(26, Float3::new(0.0, 0.0, 0.0), 0, 0, None, context);
            controller.records[t26].timer.set_current(91);
            controller.on_update(context);
            controller.events.clear();
            controller.records[t26].timer.previous = 1;
            controller.records[t26].timer.current = 24;
            controller.on_update(context);
            assert!(controller.events.iter().any(|e| matches!(
                e,
                ExAttackEvent::SpawnBulletPatternPrimary { descriptor, .. }
                    if descriptor.bullet_type == 19
                        && descriptor.aim_mode == 2
                        && descriptor.color == 2
                        && descriptor.transform_flags == 0x10
            )));
        });
    }

}
