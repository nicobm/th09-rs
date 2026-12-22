//! EffectManager runtime: dynamic primary/secondary effect pools, the 38
//! effect templates with all initialize/update/draw callbacks, draw-group
//! linking and vertex-buffer state.
//!
//! Platform-free: ANM scripts execute through `AnmManager`, player/etama
//! interactions update the shared state directly, enemy-spawn and low-level
//! draw bridge requests are emitted as typed [`EffectEvent`] values.

#![allow(clippy::field_reassign_with_default)]

use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, FRAC_PI_6, FRAC_PI_8, PI};

use crate::core::spriteengine::AnmManager;
use crate::core::sprite::{AnmVm, F_DISABLE_ZWRITE};
use crate::core::bullet::BulletSpawnDescriptor;
use crate::core::ecl::angle_to_player;
use crate::core::bullet::manager::{ETAMA_ANM_SLOT, EtamaController};
use crate::core::unsorted::fmath::polar;
use crate::core::gamemanager::GameManagerState;
use crate::core::player::{
    PlayerFrameInputs, PlayerRenderOrigin, PlayerState, SOUND_BULLET_ERASE,
    rotate_player_collision_vector,
};
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float3, TWO_PI, wrap_add};
use crate::out::drawlist::Recorder;

pub const EFFECT_TEMPLATE_COUNT: usize = 38;
pub const EFFECT_DRAW_GROUP_COUNT: usize = 3;
pub const EFFECT_GROUP_DEFAULT: usize = 0;
pub const EFFECT_GROUP_ALTERNATE: usize = 1;
pub const EFFECT_GROUP_BACKGROUND: usize = 2;
pub const SOUND_BULLET_ERASE_EFFECT: i32 = SOUND_BULLET_ERASE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectInitializeCallback {
    Type1Type2,
    Type3Type4,
    Ring,
    RadialFan,
    OrientedOffset,
    Type16,
    Type17,
    StripType27Type36,
    Type29,
    Type30,
    Type31,
    Type32,
    Type34,
    Type35,
    Type37,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectUpdateCallback {
    Type1Type2,
    Type3Type4,
    FromVm,
    FollowPlayer,
    Type10,
    Type16,
    Type17,
    Type18,
    Type24,
    PlayerOffsetFan,
    Type26,
    Type27,
    Type28,
    Type29,
    Type30,
    Type31,
    Type32,
    Type33,
    Type34,
    Type35,
    Type36,
    Type37,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectDrawCallback {
    Ring,
    Type10,
    Type16,
    Type17,
    Type18,
    Type24,
    PlayerOffsetFan,
    Type26,
    Type27,
    Type28,
    Type29,
    Type30,
    Type31,
    Type32,
    Type33,
    Type34,
    Type36,
    Type37,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EffectTemplate {
    pub script_index: i32,
    pub script_step: i32,
    pub vm_count: i32,
    pub initialize: Option<EffectInitializeCallback>,
    pub update: Option<EffectUpdateCallback>,
    pub draw: Option<EffectDrawCallback>,
}

const fn template(
    script_index: i32,
    vm_count: i32,
    initialize: Option<EffectInitializeCallback>,
    update: Option<EffectUpdateCallback>,
    draw: Option<EffectDrawCallback>,
) -> EffectTemplate {
    EffectTemplate {
        script_index,
        script_step: 0,
        vm_count,
        initialize,
        update,
        draw,
    }
}

/// `g_EffectTemplates[38]` in native template-id order.
pub const EFFECT_TEMPLATES: [EffectTemplate; EFFECT_TEMPLATE_COUNT] = [
    template(28, 1, None, None, None),
    template(33, 1, Some(EffectInitializeCallback::Type1Type2), Some(EffectUpdateCallback::Type1Type2), None),
    template(34, 1, Some(EffectInitializeCallback::Type1Type2), Some(EffectUpdateCallback::Type1Type2), None),
    template(35, 1, Some(EffectInitializeCallback::Type3Type4), Some(EffectUpdateCallback::Type3Type4), None),
    template(36, 1, Some(EffectInitializeCallback::Type3Type4), Some(EffectUpdateCallback::Type3Type4), None),
    template(32, 1, None, None, None),
    template(86, 1, Some(EffectInitializeCallback::Ring), Some(EffectUpdateCallback::FromVm), Some(EffectDrawCallback::Ring)),
    template(63, 1, None, Some(EffectUpdateCallback::FollowPlayer), None),
    template(87, 1, Some(EffectInitializeCallback::Ring), Some(EffectUpdateCallback::FromVm), Some(EffectDrawCallback::Ring)),
    template(85, 1, None, None, None),
    template(88, 1, Some(EffectInitializeCallback::RadialFan), Some(EffectUpdateCallback::Type10), Some(EffectDrawCallback::Type10)),
    template(89, 1, Some(EffectInitializeCallback::OrientedOffset), None, None),
    template(90, 1, Some(EffectInitializeCallback::OrientedOffset), None, None),
    template(91, 1, Some(EffectInitializeCallback::Ring), Some(EffectUpdateCallback::FromVm), Some(EffectDrawCallback::Ring)),
    template(92, 1, Some(EffectInitializeCallback::Ring), Some(EffectUpdateCallback::FromVm), Some(EffectDrawCallback::Ring)),
    template(93, 1, Some(EffectInitializeCallback::Ring), Some(EffectUpdateCallback::FromVm), Some(EffectDrawCallback::Ring)),
    template(88, 1, Some(EffectInitializeCallback::Type16), Some(EffectUpdateCallback::Type16), Some(EffectDrawCallback::Type16)),
    template(88, 1, Some(EffectInitializeCallback::Type17), Some(EffectUpdateCallback::Type17), Some(EffectDrawCallback::Type17)),
    template(88, 1, Some(EffectInitializeCallback::RadialFan), Some(EffectUpdateCallback::Type18), Some(EffectDrawCallback::Type18)),
    template(53, 1, None, None, None),
    template(28, 1, None, None, None),
    template(29, 1, None, None, None),
    template(30, 1, None, None, None),
    template(31, 1, None, None, None),
    template(88, 1, Some(EffectInitializeCallback::RadialFan), Some(EffectUpdateCallback::Type24), Some(EffectDrawCallback::Type24)),
    template(88, 1, Some(EffectInitializeCallback::RadialFan), Some(EffectUpdateCallback::PlayerOffsetFan), Some(EffectDrawCallback::PlayerOffsetFan)),
    template(88, 1, Some(EffectInitializeCallback::RadialFan), Some(EffectUpdateCallback::Type26), Some(EffectDrawCallback::Type26)),
    template(88, 1, Some(EffectInitializeCallback::StripType27Type36), Some(EffectUpdateCallback::Type27), Some(EffectDrawCallback::Type27)),
    template(88, 1, Some(EffectInitializeCallback::RadialFan), Some(EffectUpdateCallback::Type28), Some(EffectDrawCallback::Type28)),
    template(88, 1, Some(EffectInitializeCallback::Type29), Some(EffectUpdateCallback::Type29), Some(EffectDrawCallback::Type29)),
    template(88, 1, Some(EffectInitializeCallback::Type30), Some(EffectUpdateCallback::Type30), Some(EffectDrawCallback::Type30)),
    template(88, 1, Some(EffectInitializeCallback::Type31), Some(EffectUpdateCallback::Type31), Some(EffectDrawCallback::Type31)),
    template(88, 1, Some(EffectInitializeCallback::Type32), Some(EffectUpdateCallback::Type32), Some(EffectDrawCallback::Type32)),
    template(88, 1, Some(EffectInitializeCallback::RadialFan), Some(EffectUpdateCallback::Type33), Some(EffectDrawCallback::Type33)),
    template(88, 1, Some(EffectInitializeCallback::Type34), Some(EffectUpdateCallback::Type34), Some(EffectDrawCallback::Type34)),
    template(88, 1, Some(EffectInitializeCallback::Type35), Some(EffectUpdateCallback::Type35), None),
    template(88, 1, Some(EffectInitializeCallback::StripType27Type36), Some(EffectUpdateCallback::Type36), Some(EffectDrawCallback::Type36)),
    template(88, 1, Some(EffectInitializeCallback::Type37), Some(EffectUpdateCallback::Type37), Some(EffectDrawCallback::Type37)),
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EffectVertex {
    pub pos: Float3,
    pub rhw: f32,
    pub diffuse: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EffectRingVertex {
    pub pos: Float3,
    pub rhw: f32,
    pub diffuse: u32,
    pub u: f32,
    pub v: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EffectType34Vertices {
    pub state00: i32,
    pub unknown4c: u32,
    pub width50: f32,
    pub fan54: [EffectVertex; 33],
    pub lines2e8: [[EffectVertex; 32]; 4],
    pub jitter_ce8: [[f32; 33]; 4],
}

impl Default for EffectType34Vertices {
    fn default() -> Self {
        Self {
            state00: 0,
            unknown4c: 0,
            width50: 0.0,
            fan54: [EffectVertex::default(); 33],
            lines2e8: [[EffectVertex::default(); 32]; 4],
            jitter_ce8: [[0.0; 33]; 4],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum EffectVertices {
    #[default]
    None,
    Ring(Vec<EffectRingVertex>),
    Flat(Vec<EffectVertex>),
    Type34(Box<EffectType34Vertices>),
}

impl EffectVertices {
    fn flat_mut(&mut self) -> Option<&mut Vec<EffectVertex>> {
        match self {
            Self::Flat(vertices) => Some(vertices),
            _ => None,
        }
    }

    fn ring_mut(&mut self) -> Option<&mut Vec<EffectRingVertex>> {
        match self {
            Self::Ring(vertices) => Some(vertices),
            _ => None,
        }
    }

    fn type34_mut(&mut self) -> Option<&mut EffectType34Vertices> {
        match self {
            Self::Type34(vertices) => Some(vertices),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub vms: Vec<AnmVm>,
    pub vm_count: i32,
    pub position: Float3,
    pub velocity: Float3,
    pub axis3c: Float3,
    pub origin: Float3,
    pub axis0: Float3,
    pub axis1: Float3,
    pub radius: f32,
    pub angle: f32,
    pub aperture_or_scale: f32,
    pub thickness: f32,
    pub segments: i32,
    pub fixed_slot_index: i32,
    pub ellipse_y: f32,
    pub rotation_or_delay: f32,
    pub frequency_or_duration: f32,
    pub payload_a0: f32,
    pub payload_a4: i16,
    pub payload_a6: i16,
    pub payload_a8: i16,
    pub payload_aa: i16,
    pub timer: ZunTimer,
    pub update_callback: Option<EffectUpdateCallback>,
    pub draw_callback: Option<EffectDrawCallback>,
    pub active: u8,
    pub effect_id: u8,
    pub alternate_draw_group: u8,
    pub draw_flag: u8,
    pub background_draw_group: u8,
    pub suppress_draw: u8,
    pub vertices: EffectVertices,
    pub next_in_draw_group: Option<usize>,
}

impl Default for Effect {
    fn default() -> Self {
        Self {
            vms: Vec::new(),
            vm_count: 0,
            position: Float3::default(),
            velocity: Float3::default(),
            axis3c: Float3::default(),
            origin: Float3::default(),
            axis0: Float3::default(),
            axis1: Float3::default(),
            radius: 0.0,
            angle: 0.0,
            aperture_or_scale: 0.0,
            thickness: 0.0,
            segments: 0,
            fixed_slot_index: 0,
            ellipse_y: 0.0,
            rotation_or_delay: 0.0,
            frequency_or_duration: 0.0,
            payload_a0: 0.0,
            payload_a4: 0,
            payload_a6: 0,
            payload_a8: 0,
            payload_aa: 0,
            timer: ZunTimer::default(),
            update_callback: None,
            draw_callback: None,
            active: 0,
            effect_id: 0,
            alternate_draw_group: 0,
            draw_flag: 0,
            background_draw_group: 0,
            suppress_draw: 0,
            vertices: EffectVertices::None,
            next_in_draw_group: None,
        }
    }
}

impl Effect {
    pub fn set_reward_payload(
        &mut self,
        angular_step: f32,
        tier: u16,
        tier_limit: u16,
        side: u16,
    ) {
        self.payload_a0 = angular_step;
        self.payload_a4 = tier as i16;
        self.payload_a6 = tier_limit as i16;
        self.payload_a8 = side as i16;
    }

    pub fn set_cancel_payload(
        &mut self,
        bullet_speed: f32,
        bullet_type: i16,
        color: i16,
        side: i16,
        extra_attribute: i16,
    ) {
        self.payload_a0 = bullet_speed;
        self.payload_a4 = bullet_type;
        self.payload_a6 = color;
        self.payload_a8 = side;
        self.payload_aa = extra_attribute;
    }

    pub fn set_player_reward_payload(
        &mut self,
        scale: f32,
        value_a4: i16,
        value_a6: i16,
        side: i16,
    ) {
        self.payload_a0 = scale;
        self.payload_a4 = value_a4;
        self.payload_a6 = value_a6;
        self.payload_a8 = side;
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum EffectEvent {
    PlaySound { id: i32, pan: i32 },
    ExecutePlayerAnmScriptOnEffectVm { effect_index: usize, side: usize, script: i32 },
    SpawnEnemyFromEffect {
        side: usize,
        subroutine: i32,
        position: Float3,
        life: i32,
        defeat_token_type: i8,
        score: i32,
        mirror_movement_x: i32,
        use_opposing_ecl_manager: i32,
        effect_category_06_08: i16,
        acceleration_delta: f32,
        movement_angle: f32,
    },
    DrawTriangleFan { effect_index: usize, vertex_offset: usize, vertex_count: u32 },
    DrawTriangleStrip { effect_index: usize, vertex_offset: usize, vertex_count: u32 },
    DrawTexturedStrip { effect_index: usize, vertex_count: u32 },
    DrawLineStrip { effect_index: usize, layer: usize, vertex_count: u32 },
    FlushVertexBuffer { effect_index: usize },
}

pub struct EffectSpawnContext<'a> {
    pub game_manager: &'a GameManagerState,
    pub players: &'a [PlayerState; 2],
    pub rng: &'a mut Rng,
    pub render_origin: PlayerRenderOrigin,
    pub anm: &'a mut AnmManager,
}

pub struct EffectUpdateContext<'a> {
    pub game_manager: &'a GameManagerState,
    pub players: &'a mut [PlayerState; 2],
    pub etamas: &'a mut [EtamaController; 2],
    pub rng: &'a mut Rng,
    pub frame_inputs: &'a PlayerFrameInputs,
    pub render_origins: [PlayerRenderOrigin; 2],
    pub anm: &'a mut AnmManager,
    pub enemy_reward_counts: [i32; 2],
}

pub struct EffectManager {
    pub next_effect_index: i32,
    pub unknown004: i32,
    pub active_count: i32,
    pub side_index: usize,
    pub scale_x: f32,
    pub scale_y: f32,
    pub scale_z: f32,
    pub scale_w: f32,
    pub effects: Vec<Effect>,
    pub primary_count: i32,
    pub secondary_count: i32,
    pub draw_heads: [Option<usize>; EFFECT_DRAW_GROUP_COUNT],
    pub draw_tails: [Option<usize>; EFFECT_DRAW_GROUP_COUNT],
    pub update_counter: i32,
    pub events: Vec<EffectEvent>,
}

impl EffectManager {
    pub fn new(side_index: usize, primary_count: i32, secondary_count: i32) -> Self {
        let allocated = primary_count
            .wrapping_add(secondary_count)
            .wrapping_add(1);
        let len = usize::try_from(allocated).unwrap_or(0);
        Self {
            next_effect_index: 0,
            unknown004: 0,
            active_count: 0,
            side_index,
            scale_x: 0.0,
            scale_y: 0.0,
            scale_z: 0.0,
            scale_w: 0.0,
            effects: (0..len).map(|_| Effect::default()).collect(),
            primary_count,
            secondary_count,
            draw_heads: [None; EFFECT_DRAW_GROUP_COUNT],
            draw_tails: [None; EFFECT_DRAW_GROUP_COUNT],
            update_counter: 0,
            events: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.next_effect_index = 0;
        self.unknown004 = 0;
        self.active_count = 0;
        self.effects.clear();
        self.primary_count = 0;
        self.secondary_count = 0;
        self.draw_heads = [None; EFFECT_DRAW_GROUP_COUNT];
        self.draw_tails = [None; EFFECT_DRAW_GROUP_COUNT];
        self.update_counter = 0;
        self.scale_x = 0.0;
        self.scale_y = 0.0;
        self.scale_z = 0.0;
        self.scale_w = 0.0;
        self.events.clear();
    }

    pub fn clear_events(&mut self) {
        self.events.clear();
    }

    pub fn added_callback(&mut self, _anm: &AnmManager) -> i32 {
        0
    }

    pub fn allocated_count(&self) -> usize {
        self.effects.len()
    }

    pub fn sentinel_index(&self) -> usize {
        self.effects.len().saturating_sub(1)
    }

    pub fn active_count_native(&self) -> i32 {
        self.primary_count.wrapping_add(self.secondary_count)
    }

    /// `EffectManager::ResetPool`.
    pub fn reset_pool(&mut self) {
        let len = self.effects.len();
        self.effects = (0..len).map(|_| Effect::default()).collect();
        self.draw_heads = [None; EFFECT_DRAW_GROUP_COUNT];
        self.draw_tails = [None; EFFECT_DRAW_GROUP_COUNT];
    }

    /// `EffectManager::ReleasePool`.
    pub fn release_pool(&mut self) -> i32 {
        self.effects.clear();
        0
    }

    pub fn release(&mut self) {
        let _ = self.release_pool();
    }

    pub fn fixed_slot_index(&self, slot: i32) -> Option<usize> {
        let index = self
            .primary_count
            .wrapping_add(slot) as u32 as usize;
        if index < self.effects.len() {
            Some(index)
        } else {
            None
        }
    }

    pub fn fixed_slot_effect(&self, slot: i32) -> Option<&Effect> {
        self.fixed_slot_index(slot)
            .and_then(|index| self.effects.get(index))
    }

    pub fn fixed_slot_effect_mut(&mut self, slot: i32) -> Option<&mut Effect> {
        self.fixed_slot_index(slot)
            .and_then(|index| self.effects.get_mut(index))
    }

    /// `EffectManager::InitializeEffect`.
    pub fn initialize_effect_at(
        &mut self,
        index: usize,
        effect_id: i32,
        position: Float3,
        color: u32,
        velocity: Float3,
        context: &mut EffectSpawnContext<'_>,
    ) {
        if index >= self.effects.len() {
            return;
        }
        let template = EFFECT_TEMPLATES
            .get(effect_id as u32 as usize)
            .copied()
            .unwrap_or_default();
        let mut effect = Effect::default();
        effect.effect_id = effect_id as u8;
        effect.active = 1;
        effect.position = position;
        effect.velocity = velocity;
        effect.vm_count = template.vm_count;
        if template.vm_count > 0 {
            let count = template.vm_count as u32 as usize;
            effect.vms = (0..count).map(|_| AnmVm::default()).collect();
            let mut script_index = template.script_index;
            for vm in &mut effect.vms {
                let script = usize::try_from(script_index).unwrap_or(0);
                let _ = context.anm.set_and_execute_script_idx(
                    ETAMA_ANM_SLOT,
                    vm,
                    script,
                    context.rng,
                );
                script_index = script_index
                    .wrapping_add(template.script_step);
                vm.flags |= F_DISABLE_ZWRITE;
                vm.color1 = color.to_le_bytes();
                vm.pos2 = Float3::default();
            }
        }
        effect.update_callback = template.update;
        effect.draw_callback = template.draw;
        if let Some(callback) = template.initialize {
            let side_index = self.side_index;
            if run_initialize_callback(
                callback,
                &mut effect,
                index,
                side_index,
                context,
                &mut self.events,
            ) != 0
            {
                effect.active = 0;
            }
        }
        if let Some(slot) = self.effects.get_mut(index) {
            *slot = effect;
        }
    }

    /// `EffectManager::SpawnEffect`.
    pub fn spawn_effect(
        &mut self,
        effect_id: i32,
        position: Float3,
        mut count: i32,
        color: u32,
        context: &mut EffectSpawnContext<'_>,
    ) -> usize {
        self.spawn_effect_internal(effect_id, position, Float3::default(), &mut count, color, context)
    }

    /// `EffectManager::SpawnEffectWithVelocity`.
    pub fn spawn_effect_with_velocity(
        &mut self,
        effect_id: i32,
        position: Float3,
        velocity: Float3,
        mut count: i32,
        color: u32,
        context: &mut EffectSpawnContext<'_>,
    ) -> usize {
        self.spawn_effect_internal(effect_id, position, velocity, &mut count, color, context)
    }

    fn spawn_effect_internal(
        &mut self,
        effect_id: i32,
        position: Float3,
        velocity: Float3,
        count: &mut i32,
        color: u32,
        context: &mut EffectSpawnContext<'_>,
    ) -> usize {
        let primary_count = self.primary_count;
        let mut effect_index = self.next_effect_index;
        let mut effect_slot = usize::try_from(effect_index).unwrap_or(0);
        if effect_slot >= self.effects.len() {
            effect_slot = 0;
        }
        let mut result = self.sentinel_index();
        let mut found = false;
        let mut i = 0i32;
        while i < primary_count {
            effect_index = (effect_index as u32).wrapping_add(1) as i32;
            self.next_effect_index = effect_index;
            if effect_index >= primary_count {
                self.next_effect_index = 0;
            }
            let active = self
                .effects
                .get(effect_slot)
                .map_or(0, |effect| effect.active);
            if active == 0 {
                self.initialize_effect_at(
                    effect_slot,
                    effect_id,
                    position,
                    color,
                    velocity,
                    context,
                );
                *count = (*count as u32).wrapping_sub(1) as i32;
                if *count == 0 {
                    result = effect_slot;
                    found = true;
                    break;
                }
            }
            let next = self.next_effect_index;
            effect_slot = if next == 0 {
                0
            } else {
                effect_slot.wrapping_add(1)
            };
            i += 1;
        }
        if found {
            result
        } else {
            self.sentinel_index()
        }
    }

    /// `EffectManager::SpawnEffectInFixedSlot`.
    pub fn spawn_effect_in_fixed_slot(
        &mut self,
        effect_id: i32,
        position: Float3,
        slot_index: i32,
        color: u32,
        context: &mut EffectSpawnContext<'_>,
    ) -> usize {
        let index = self.primary_count.wrapping_add(slot_index) as u32 as usize;
        if index >= self.effects.len() {
            return self.sentinel_index();
        }
        self.initialize_effect_at(
            index,
            effect_id,
            position,
            color,
            Float3::default(),
            context,
        );
        if let Some(effect) = self.effects.get_mut(index) {
            effect.fixed_slot_index = slot_index;
        }
        index
    }

    fn reset_draw_groups(&mut self) {
        self.draw_heads = [None; EFFECT_DRAW_GROUP_COUNT];
        self.draw_tails = [None; EFFECT_DRAW_GROUP_COUNT];
    }

    fn append_draw_group(&mut self, index: usize, group: usize) {
        if group >= EFFECT_DRAW_GROUP_COUNT {
            return;
        }
        if let Some(tail) = self.draw_tails.get(group).copied().flatten()
            && let Some(tail_effect) = self.effects.get_mut(tail)
        {
            tail_effect.next_in_draw_group = Some(index);
        } else if let Some(head) = self.draw_heads.get_mut(group) {
            *head = Some(index);
        }
        if let Some(tail) = self.draw_tails.get_mut(group) {
            *tail = Some(index);
        }
    }

    /// `EffectManager::OnUpdate`.
    pub fn update(&mut self, context: &mut EffectUpdateContext<'_>) -> i32 {
        if context.game_manager.flags & 0x1800 != 0
            || context.game_manager.sides[0].flags & 1 != 0
        {
            return 1;
        }
        self.active_count = 0;
        self.reset_draw_groups();
        let active_total = self.active_count_native();
        let limit = if active_total > 0 {
            usize::try_from(active_total)
                .unwrap_or(0)
                .min(self.effects.len())
        } else {
            0
        };
        let frame_multiplier = context.frame_inputs.framerate_multiplier;
        let volatile_flags = context.frame_inputs.volatile_flags;
        let side_index = self.side_index;
        for index in 0..limit {
            if self
                .effects
                .get(index)
                .is_some_and(|effect| effect.active == 0)
            {
                if let Some(effect) = self.effects.get_mut(index) {
                    effect.vertices = EffectVertices::None;
                    effect.vms.clear();
                }
                continue;
            }
            self.active_count = self.active_count.wrapping_add(1);
            let Some(mut effect) = self.effects.get_mut(index).map(std::mem::take) else {
                continue;
            };
            if let Some(callback) = effect.update_callback {
                let result = run_update_callback(
                    callback,
                    &mut effect,
                    index,
                    side_index,
                    context,
                    &mut self.events,
                );
                if result != 1 {
                    effect.active = 0;
                    if let Some(slot) = self.effects.get_mut(index) {
                        *slot = effect;
                    }
                    continue;
                }
            }
            let mut live_vm_count = effect.vm_count;
            let vm_loop_count = usize::try_from(effect.vm_count).unwrap_or(0);
            for vm_index in 0..vm_loop_count {
                let Some(vm) = effect.vms.get_mut(vm_index) else {
                    break;
                };
                if context.anm.execute_script_with_timing(
                    vm,
                    context.rng,
                    frame_multiplier,
                    volatile_flags,
                ) {
                    live_vm_count = live_vm_count.wrapping_sub(1);
                }
            }
            if live_vm_count == 0 {
                effect.active = 0;
                if let Some(slot) = self.effects.get_mut(index) {
                    *slot = effect;
                }
                continue;
            }
            effect.timer.tick(frame_multiplier);
            effect.next_in_draw_group = None;
            if effect.suppress_draw != 0 {
                if let Some(slot) = self.effects.get_mut(index) {
                    *slot = effect;
                }
                continue;
            }
            let group = if effect.background_draw_group != 0 {
                EFFECT_GROUP_BACKGROUND
            } else if effect.alternate_draw_group != 0 {
                EFFECT_GROUP_ALTERNATE
            } else {
                EFFECT_GROUP_DEFAULT
            };
            if let Some(slot) = self.effects.get_mut(index) {
                *slot = effect;
            }
            self.append_draw_group(index, group);
        }
        self.update_counter = self.update_counter.wrapping_add(1);
        1
    }

    fn draw_group(
        &mut self,
        group: usize,
        game_manager: &GameManagerState,
        render_origin: PlayerRenderOrigin,
        anm: &AnmManager,
        rec: &mut Recorder,
        transform: bool,
    ) -> i32 {
        let mut current = self
            .draw_heads
            .get(group)
            .copied()
            .flatten();
        while let Some(index) = current {
            let Some(mut effect) = self.effects.get_mut(index).map(std::mem::take) else {
                break;
            };
            let next = effect.next_in_draw_group;
            if let Some(callback) = effect.draw_callback {
                run_draw_callback(
                    callback,
                    &mut effect,
                    index,
                    game_manager,
                    render_origin,
                    &mut self.events,
                );
            } else {
                let vm_count = effect.vm_count;
                let mut vms = std::mem::take(&mut effect.vms);
                for vm in &mut vms {
                    if transform {
                        vm.pos.x = game_manager
                            .transform_popup_x(render_origin.x, effect.position.x);
                        vm.pos.y = game_manager
                            .transform_popup_y(render_origin.y, effect.position.y);
                        vm.pos.z = 0.08;
                    } else {
                        vm.pos.x = effect.position.x;
                        vm.pos.y = effect.position.y;
                        vm.pos.z = 0.0;
                    }
                    vm.pos += vm.pos2;
                    anm.draw_2d(vm, rec);
                }
                let _ = vm_count;
                effect.vms = vms;
            }
            if let Some(slot) = self.effects.get_mut(index) {
                *slot = effect;
            }
            current = next;
        }
        anm.flush_vertex_buffer(rec);
        1
    }

    /// `EffectManager::OnDraw`.
    pub fn draw(
        &mut self,
        game_manager: &GameManagerState,
        render_origin: PlayerRenderOrigin,
        anm: &AnmManager,
        rec: &mut Recorder,
    ) -> i32 {
        self.draw_group(
            EFFECT_GROUP_DEFAULT,
            game_manager,
            render_origin,
            anm,
            rec,
            true,
        )
    }

    /// `EffectManager::OnDrawShared`.
    pub fn draw_shared(
        &mut self,
        game_manager: &GameManagerState,
        render_origin: PlayerRenderOrigin,
        anm: &AnmManager,
        rec: &mut Recorder,
    ) -> i32 {
        self.draw_group(
            EFFECT_GROUP_DEFAULT,
            game_manager,
            render_origin,
            anm,
            rec,
            false,
        )
    }

    /// `EffectManager::DrawBulletLayerEffects`.
    pub fn draw_bullet_layer_effects(
        &mut self,
        game_manager: &GameManagerState,
        render_origin: PlayerRenderOrigin,
        anm: &AnmManager,
        rec: &mut Recorder,
    ) -> i32 {
        self.draw_group(
            EFFECT_GROUP_ALTERNATE,
            game_manager,
            render_origin,
            anm,
            rec,
            true,
        )
    }
}

fn player_position(players: &[PlayerState; 2], side: usize) -> Float3 {
    players
        .get(side)
        .map_or(Float3::default(), |player| player.position)
}

fn player_movement_angle(players: &[PlayerState; 2], side: usize) -> f32 {
    players
        .get(side)
        .map_or(0.0, |player| player.movement.movement_angle)
}

fn player_velocity_x(players: &[PlayerState; 2], side: usize) -> f32 {
    players
        .get(side)
        .map_or(0.0, |player| player.movement.velocity.x)
}

fn set_polar2d(target: &mut Float3, angle: f32, magnitude: f32) {
    let p = polar(angle, magnitude);
    target.x = p[0];
    target.y = p[1];
}

fn polar_scaled(angle: f32, x_scale: f32, y_scale: f32) -> Float3 {
    let angle = f64::from(angle);
    Float3::new(
        (libm::cos(angle) * f64::from(x_scale)) as f32,
        (libm::sin(angle) * f64::from(y_scale)) as f32,
        0.0,
    )
}

fn hermite_position(effect: &mut Effect) {
    let duration = effect.frequency_or_duration;
    let t = effect.timer.sub_frame / duration;
    let twice_t = t + t;
    let minus_one = t - 1.0;
    let a = (twice_t + 1.0) * minus_one * minus_one;
    let b = (3.0 - twice_t) * t * t;
    let c = (1.0 - t) * (1.0 - t) * t;
    let d = minus_one * t * t;
    effect.position.x = d * effect.origin.x
        + b * effect.axis1.x
        + c * effect.axis3c.x
        + a * effect.axis0.x;
    effect.position.y = d * effect.origin.y
        + b * effect.axis1.y
        + c * effect.axis3c.y
        + a * effect.axis0.y;
}

fn random_axes_initialize(
    effect: &mut Effect,
    context: &mut EffectSpawnContext<'_>,
    clear_delay: bool,
) -> i32 {
    effect.axis0 = effect.position;
    effect.axis1.x = context
        .game_manager
        .transform_popup_x(context.render_origin.x, effect.velocity.x);
    effect.axis1.y = context
        .game_manager
        .transform_popup_y(context.render_origin.y, effect.velocity.y);
    effect.axis1.z = effect.velocity.z;
    let mag0 = context.rng.f32_in_range(256.0) + 64.0;
    let angle0 = context.rng.f32_signed_in_range(PI);
    set_polar2d(&mut effect.axis3c, angle0, mag0);
    let mag1 = context.rng.f32_in_range(256.0) + 64.0;
    let angle1 = context.rng.f32_signed_in_range(PI);
    set_polar2d(&mut effect.origin, angle1, mag1);
    effect.frequency_or_duration = context.rng.f32_in_range(100.0) + 60.0;
    if clear_delay {
        effect.rotation_or_delay = 0.0;
    }
    0
}

fn run_initialize_callback(
    callback: EffectInitializeCallback,
    effect: &mut Effect,
    effect_index: usize,
    side_index: usize,
    context: &mut EffectSpawnContext<'_>,
    events: &mut Vec<EffectEvent>,
) -> i32 {
    match callback {
        EffectInitializeCallback::Type1Type2 => random_axes_initialize(effect, context, true),
        EffectInitializeCallback::Type3Type4 => random_axes_initialize(effect, context, false),
        EffectInitializeCallback::OrientedOffset => {
            let offset = polar(effect.velocity.x, 256.0);
            effect.position.x += offset[0];
            effect.position.y += offset[1];
            if let Some(vm) = effect.vms.first_mut() {
                vm.rotation.z = wrap_add(effect.velocity.x, FRAC_PI_2);
            }
            0
        }
        EffectInitializeCallback::Ring => {
            let mut vertices = vec![EffectRingVertex::default(); 258];
            effect.vertices = EffectVertices::Ring(vertices.clone());
            effect.origin = effect.position;
            effect.angle = effect.velocity.x;
            effect.segments = 3;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.radius = effect.velocity.y;
            effect.thickness = effect.velocity.z;
            if let Some(vm) = effect.vms.first() {
                initialize_horizontal_texture_strip(vm, &mut vertices, 6);
            }
            if let EffectVertices::Ring(slot) = &mut effect.vertices {
                *slot = vertices;
            }
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.frequency_or_duration = 0.0;
            effect.draw_flag = 1;
            effect.segments = 24;
            0
        }
        EffectInitializeCallback::RadialFan => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.angle = effect.velocity.x;
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.segments = 32;
            effect.radius = 16.0;
            effect.frequency_or_duration = 1.0;
            effect.draw_flag = 1;
            0
        }
        EffectInitializeCallback::Type16 => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.angle = effect.velocity.x;
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.segments = 32;
            effect.radius = 16.0;
            effect.frequency_or_duration = 1.0;
            effect.draw_flag = 1;
            effect.aperture_or_scale = 0.01;
            0
        }
        EffectInitializeCallback::Type17 => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.angle = wrap_add(
                player_movement_angle(context.players, side_index),
                PI,
            );
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.aperture_or_scale = 0.0;
            effect.segments = 16;
            effect.frequency_or_duration = 1.0;
            effect.radius = 160.0;
            effect.draw_flag = 1;
            0
        }
        EffectInitializeCallback::StripType27Type36 => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 6]);
            effect.origin = effect.position;
            effect.axis0.z = 1.0;
            effect.axis0.x = 0.0;
            effect.axis0.y = 0.0;
            effect.angle = effect.velocity.x;
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.segments = 32;
            effect.radius = 0.0;
            effect.frequency_or_duration = 1.0;
            effect.draw_flag = 1;
            0
        }
        EffectInitializeCallback::Type29 => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 198]);
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.angle = 0.0;
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.segments = 32;
            effect.radius = 32.0;
            effect.frequency_or_duration = 1.0;
            effect.draw_flag = 1;
            0
        }
        EffectInitializeCallback::Type30 => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            let _ = wrap_add(
                player_movement_angle(context.players, side_index),
                PI,
            );
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.aperture_or_scale = 0.0;
            effect.segments = 16;
            effect.frequency_or_duration = 1.0;
            effect.radius = 128.0;
            effect.draw_flag = 1;
            effect.angle = -FRAC_PI_2;
            0
        }
        EffectInitializeCallback::Type31 => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.segments = 32;
            effect.radius = 16.0;
            effect.frequency_or_duration = 1.0;
            effect.draw_flag = 1;
            effect.angle = -FRAC_PI_2;
            0
        }
        EffectInitializeCallback::Type32 => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 33]);
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.angle = effect.velocity.x;
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.segments = 32;
            effect.radius = 640.0;
            effect.frequency_or_duration = 1.0;
            effect.draw_flag = 1;
            0
        }
        EffectInitializeCallback::Type34 => {
            effect.vertices = EffectVertices::Type34(Box::default());
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.angle = effect.velocity.x;
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.frequency_or_duration = 1.0;
            effect.segments = 32;
            effect.radius = 16.0;
            effect.draw_flag = 1;
            let _ = &effect.vertices;
            if let EffectVertices::Type34(vertices) = &mut effect.vertices {
                vertices.width50 = 0.0;
                vertices.state00 = 0;
            }
            0
        }
        EffectInitializeCallback::Type35 => {
            if let Some(vm) = effect.vms.first_mut() {
                vm.flags |= F_DISABLE_ZWRITE;
                vm.pos2 = Float3::default();
            }
            events.push(EffectEvent::ExecutePlayerAnmScriptOnEffectVm {
                effect_index,
                side: side_index,
                script: 7,
            });
            0
        }
        EffectInitializeCallback::Type37 => {
            effect.vertices = EffectVertices::Flat(vec![EffectVertex::default(); 12]);
            effect.origin = effect.position;
            effect.axis0 = Float3::new(0.0, 0.0, 1.0);
            effect.angle = effect.velocity.x;
            effect.axis1 = Float3::new(0.0, -1.0, 0.0);
            effect.thickness = effect.velocity.z;
            effect.ellipse_y = 0.0;
            effect.rotation_or_delay = 0.0;
            effect.segments = 32;
            effect.radius = 0.0;
            effect.frequency_or_duration = 1.0;
            effect.draw_flag = 1;
            0
        }
    }
}

fn initialize_horizontal_texture_strip(
    vm: &AnmVm,
    vertices: &mut [EffectRingVertex],
    vertex_count: i32,
) {
    if vertex_count < 3 {
        return;
    }
    let Some(sprite) = vm.loaded_sprite else { return };
    let u_end = sprite.uv[2];
    let v_start = sprite.uv[1];
    let v_end = sprite.uv[3];
    let x = u_end + vm.uv_scroll_pos.x;
    let x_span = u_end - sprite.uv[0];
    let y = v_start + vm.uv_scroll_pos.y;
    let half_count = (vertex_count + 1) / 2;
    let step = x_span / (half_count - 1) as f32;
    let diffuse = u32::from_le_bytes(vm.color1);
    let mut current_x = x;
    let mut index = 0usize;
    let count = vertex_count as usize;
    while index < count {
        if let Some(vertex) = vertices.get_mut(index) {
            vertex.u = current_x;
            vertex.v = y;
            vertex.diffuse = diffuse;
            vertex.rhw = 1.0;
        }
        index += 2;
        current_x -= step;
    }
    let y = v_end + vm.uv_scroll_pos.y;
    current_x = x;
    index = 1;
    while index < count {
        if let Some(vertex) = vertices.get_mut(index) {
            vertex.u = current_x;
            vertex.v = y;
            vertex.diffuse = diffuse;
            vertex.rhw = 1.0;
        }
        index += 2;
        current_x -= step;
    }
}

fn initialize_vertical_texture_strip(
    vm: &AnmVm,
    vertices: &mut [EffectRingVertex],
    vertex_count: i32,
) {
    if vertex_count < 3 {
        return;
    }
    let Some(sprite) = vm.loaded_sprite else { return };
    let u_start = sprite.uv[0];
    let u_end = sprite.uv[2];
    let v_end = sprite.uv[3];
    let y = v_end + vm.uv_scroll_pos.y;
    let y_span = v_end - sprite.uv[1];
    let x = u_start + vm.uv_scroll_pos.x;
    let half_count = (vertex_count + 1) / 2;
    let step = y_span / (half_count - 1) as f32;
    let diffuse = u32::from_le_bytes(vm.color1);
    let mut current_y = y;
    let mut index = 0usize;
    let count = vertex_count as usize;
    while index < count {
        if let Some(vertex) = vertices.get_mut(index) {
            vertex.v = current_y;
            vertex.u = x;
            vertex.diffuse = diffuse;
            vertex.rhw = 1.0;
        }
        index += 2;
        current_y -= step;
    }
    let x = u_end + vm.uv_scroll_pos.x;
    current_y = y;
    index = 1;
    while index < count {
        if let Some(vertex) = vertices.get_mut(index) {
            vertex.v = current_y;
            vertex.u = x;
            vertex.diffuse = diffuse;
            vertex.rhw = 1.0;
        }
        index += 2;
        current_y -= step;
    }
}

fn run_update_callback(
    callback: EffectUpdateCallback,
    effect: &mut Effect,
    _index: usize,
    side_index: usize,
    context: &mut EffectUpdateContext<'_>,
    events: &mut Vec<EffectEvent>,
) -> i32 {
    match callback {
        EffectUpdateCallback::Type1Type2 => update_type1_type2(effect, side_index, context, events),
        EffectUpdateCallback::Type3Type4 => update_type3_type4(effect, context, events),
        EffectUpdateCallback::FromVm => {
            let Some(vm) = effect.vms.first() else {
                return 1;
            };
            effect.segments = vm.int_vars[0];
            effect.frequency_or_duration = vm.int_vars[1] as f32;
            effect.thickness = vm.scale.x;
            effect.radius = vm.pos2.x;
            effect.ellipse_y = vm.pos2.y;
            effect.angle = vm.rotation.z;
            effect.rotation_or_delay = vm.rotation.y;
            effect.draw_flag = 1;
            1
        }
        EffectUpdateCallback::FollowPlayer => {
            effect.position = player_position(context.players, side_index);
            1
        }
        EffectUpdateCallback::Type10 => {
            update_radial_fan_radius(effect, 96.0, 4.0, context, side_index, false);
            1
        }
        EffectUpdateCallback::Type16 => {
            effect.draw_flag = 1;
            if effect.timer.current >= 30 && effect.aperture_or_scale < 0.08 {
                effect.aperture_or_scale += 0.001;
            }
            effect.position = player_position(context.players, side_index);
            1
        }
        EffectUpdateCallback::Type17 => {
            if effect.aperture_or_scale < FRAC_PI_2 {
                effect.aperture_or_scale += 0.052_359_88;
            }
            effect.position = player_position(context.players, side_index);
            let target = wrap_add(
                player_movement_angle(context.players, side_index),
                PI,
            );
            let mut difference = target - effect.angle;
            if target > effect.angle {
                if difference > PI {
                    difference -= TWO_PI;
                }
            } else if difference < -PI {
                difference += TWO_PI;
            }
            effect.angle = wrap_add(effect.angle, difference * 0.25);
            1
        }
        EffectUpdateCallback::Type18 => {
            update_radial_fan_radius(effect, 144.0, 0.7, context, side_index, false);
            1
        }
        EffectUpdateCallback::Type24 => {
            update_radial_fan_radius(effect, 48.0, 8.0, context, side_index, false);
            1
        }
        EffectUpdateCallback::PlayerOffsetFan => {
            effect.draw_flag = 1;
            if effect.radius < 56.0 {
                effect.radius += 4.0;
            }
            let y_offset = effect.radius * 1.5;
            effect.position = player_position(context.players, side_index);
            effect.position.y -= y_offset;
            1
        }
        EffectUpdateCallback::Type26 => {
            effect.draw_flag = 1;
            if effect.radius < 112.0 {
                effect.radius += 8.0;
            }
            effect.position = player_position(context.players, side_index);
            let target = wrap_add(
                player_movement_angle(context.players, side_index),
                PI,
            );
            let mut difference = target - effect.angle;
            if target > effect.angle {
                if difference > PI {
                    difference -= TWO_PI;
                }
            } else if difference < -PI {
                difference += TWO_PI;
            }
            effect.angle = wrap_add(effect.angle, difference * 0.125);
            1
        }
        EffectUpdateCallback::Type27 => {
            effect.draw_flag = 1;
            if effect.radius < 16.0 {
                effect.radius += 0.5;
            }
            effect.position = player_position(context.players, side_index);
            1
        }
        EffectUpdateCallback::Type28 => {
            effect.draw_flag = 1;
            if effect.radius < 320.0 {
                effect.radius += 8.0;
            }
            effect.position = player_position(context.players, side_index);
            effect.angle = 0.0;
            1
        }
        EffectUpdateCallback::Type29 => {
            effect.draw_flag = 1;
            if effect.radius < 48.0 {
                effect.radius += 4.0;
            }
            effect.angle = wrap_add(effect.angle, 0.052_359_88);
            effect.position = player_position(context.players, side_index);
            1
        }
        EffectUpdateCallback::Type30 => {
            effect.draw_flag = 1;
            if effect.aperture_or_scale < FRAC_PI_2 {
                effect.aperture_or_scale += 0.031_415_93;
            }
            effect.position = player_position(context.players, side_index);
            effect.angle = -FRAC_PI_2;
            1
        }
        EffectUpdateCallback::Type31 => {
            effect.draw_flag = 1;
            if effect.radius < 128.0 {
                effect.radius += 6.0;
            }
            let velocity_x = player_velocity_x(context.players, side_index);
            if velocity_x < 0.0 {
                effect.angle += (-2.0 * FRAC_PI_3 - effect.angle) * 0.02;
            } else if velocity_x > 0.0 {
                effect.angle += (-FRAC_PI_3 - effect.angle) * 0.02;
            } else {
                effect.angle += (-FRAC_PI_2 - effect.angle) * 0.05;
            }
            effect.position = player_position(context.players, side_index);
            1
        }
        EffectUpdateCallback::Type32 => {
            if effect.radius > 0.0 {
                effect.draw_flag = 1;
                effect.radius -= 32.0;
            } else {
                effect.draw_flag = 0;
            }
            effect.position = player_position(context.players, side_index);
            1
        }
        EffectUpdateCallback::Type33 => {
            effect.draw_flag = 1;
            if effect.radius < 96.0 {
                effect.radius += 16.0;
            }
            effect.position = player_position(context.players, side_index);
            1
        }
        EffectUpdateCallback::Type34 => update_type34(effect, context),
        EffectUpdateCallback::Type35 => {
            if let Some(player) = context.players.get_mut(side_index) {
                player.spawn_shots(effect.timer.current, 2);
            }
            1
        }
        EffectUpdateCallback::Type36 => {
            effect.draw_flag = 1;
            if effect.radius < 24.0 {
                effect.radius += 0.5;
            }
            effect.position = player_position(context.players, side_index);
            1
        }
        EffectUpdateCallback::Type37 => {
            effect.draw_flag = 1;
            if effect.radius < 8.0 {
                effect.radius += 0.5;
            }
            effect.position = player_position(context.players, side_index);
            1
        }
    }
}

fn update_radial_fan_radius(
    effect: &mut Effect,
    limit: f32,
    step: f32,
    context: &EffectUpdateContext<'_>,
    side_index: usize,
    _marker: bool,
) {
    effect.draw_flag = 1;
    if effect.radius < limit {
        effect.radius += step;
    }
    effect.position = player_position(context.players, side_index);
}

fn update_type1_type2(
    effect: &mut Effect,
    side_index: usize,
    context: &mut EffectUpdateContext<'_>,
    events: &mut Vec<EffectEvent>,
) -> i32 {
    let delay = effect.rotation_or_delay;
    if delay != 0.0 {
        effect.suppress_draw = 1;
        if effect.timer.sub_frame >= delay {
            events.push(EffectEvent::PlaySound {
                id: SOUND_BULLET_ERASE_EFFECT,
                pan: if side_index != 0 { 500 } else { -500 },
            });
            effect.rotation_or_delay = 0.0;
            effect.timer.set_current(0);
            effect.suppress_draw = 0;
        }
        return 1;
    }
    if effect.timer.sub_frame < effect.frequency_or_duration {
        hermite_position(effect);
        return 1;
    }
    if !context.frame_inputs.transition_block_flag {
        let opponent = 1i16.wrapping_sub(effect.payload_a8);
        let opponent_side = usize::try_from(opponent).unwrap_or(0) & 1;
        let mut descriptor = BulletSpawnDescriptor::default();
        descriptor.position = effect.velocity;
        if effect.payload_aa >= 2 && context.rng.u32_mod(5) == 0 {
            descriptor.bullet_type = 3;
        } else {
            descriptor.bullet_type = effect.payload_a4;
        }
        descriptor.color = effect.payload_a6;
        descriptor.aim_mode = 1;
        descriptor.count1 = 1;
        descriptor.count2 = 1;
        if descriptor.bullet_type == 3 {
            descriptor.angle =
                context.rng.f32_signed_in_range(0.130_899_7) + FRAC_PI_2;
        } else if context.rng.u32_mod(3) != 0 {
            descriptor.color = 5;
            descriptor.aim_mode = 0;
            descriptor.angle = context.rng.f32_signed_in_range(0.224_399_48);
        } else {
            descriptor.color = 3;
            descriptor.angle =
                context.rng.f32_signed_in_range(0.261_799_4) + FRAC_PI_2;
        }
        descriptor.speed1 =
            context.rng.f32_signed_in_range(0.4) + effect.payload_a0;
        if context
            .game_manager
            .sides
            .get(opponent_side)
            .is_some_and(|side| side.character_id == 10)
        {
            descriptor.speed1 *= 0.93;
        }
        if descriptor.bullet_type == 3 {
            descriptor.speed1 += 0.3;
        }
        let max_speed = context.game_manager.rank_level as f32 * 0.1 + 3.0;
        if descriptor.speed1 >= max_speed {
            descriptor.speed1 = max_speed;
        } else if descriptor.speed1 < 0.8 {
            descriptor.speed1 = 0.8;
        }
        descriptor.extra_attribute = effect.payload_aa.wrapping_add(1) as u8;
        descriptor.angle_step = 0.0;
        descriptor.speed2 = 0.0;
        descriptor.unknown_1fa = 0;
        descriptor.transform_flags = 4;
        let player_pos = player_position(context.players, opponent_side);
        let frame_multiplier = context.frame_inputs.framerate_multiplier;
        if let Some(etama) = context.etamas.get_mut(opponent_side) {
            etama.spawn_bullet_pattern_primary(
                &descriptor,
                player_pos,
                frame_multiplier,
                context.anm,
                context.rng,
            );
        }
    }
    0
}

fn update_type3_type4(
    effect: &mut Effect,
    context: &mut EffectUpdateContext<'_>,
    events: &mut Vec<EffectEvent>,
) -> i32 {
    if effect.timer.sub_frame < effect.frequency_or_duration {
        hermite_position(effect);
        return 1;
    }
    let opponent = 1i16.wrapping_sub(effect.payload_a8);
    let opponent_side = usize::try_from(opponent).unwrap_or(0) & 1;
    let reward_enemies = context
        .enemy_reward_counts
        .get(opponent_side)
        .copied()
        .unwrap_or(0);
    if !context.frame_inputs.transition_block_flag && reward_enemies < 10 {
        let spawn_position = effect.velocity;
        let subroutine = i32::from(effect.payload_a4);
        let effect_category = effect.payload_a6;
        let range = if context
            .game_manager
            .sides
            .get(opponent_side)
            .is_some_and(|side| side.character_id != 7)
        {
            5u32
        } else {
            4u32
        };
        let movement_angle = if context.rng.u32_mod(range) != 0 {
            context.rng.f32_signed_in_range(0.015_707_964) + FRAC_PI_2
        } else {
            let player_pos = player_position(context.players, opponent_side);
            angle_to_player(player_pos, spawn_position)
                + context.rng.f32_signed_in_range(FRAC_PI_8)
        };
        events.push(EffectEvent::SpawnEnemyFromEffect {
            side: opponent_side,
            subroutine,
            position: spawn_position,
            life: 20,
            defeat_token_type: -2,
            score: 1000,
            mirror_movement_x: 0,
            use_opposing_ecl_manager: 0,
            effect_category_06_08: effect_category & 7,
            acceleration_delta: effect.payload_a0,
            movement_angle,
        });
    }
    0
}

fn update_type34(effect: &mut Effect, context: &mut EffectUpdateContext<'_>) -> i32 {
    let Some(vertices) = effect.vertices.type34_mut() else {
        return 1;
    };
    if vertices.state00 == 0 {
        let remaining = 1.0 - effect.timer.sub_frame * 0.02;
        vertices.width50 = (1.0 - remaining * remaining) * 64.0;
        if effect.timer.current >= 50 {
            vertices.state00 = 1;
            effect.timer.set_current(0);
        }
    } else {
        for layer in 0..4usize {
            for index in 0..32usize {
                let value = context
                    .rng
                    .f32_signed_in_range(effect.timer.sub_frame);
                if let Some(row) = vertices.jitter_ce8.get_mut(layer)
                    && let Some(slot) = row.get_mut(index)
                {
                    *slot = value;
                }
            }
        }
        if effect.timer.current >= 30 {
            return 0;
        }
    }
    1
}

fn run_draw_callback(
    callback: EffectDrawCallback,
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    match callback {
        EffectDrawCallback::Ring => draw_ring(effect, effect_index, game_manager, render_origin, events),
        EffectDrawCallback::Type10
        | EffectDrawCallback::Type18
        | EffectDrawCallback::Type24
        | EffectDrawCallback::PlayerOffsetFan
        | EffectDrawCallback::Type33 => {
            draw_radial_full_fan(effect, effect_index, game_manager, render_origin, events);
        }
        EffectDrawCallback::Type16 => draw_type16(effect, effect_index, game_manager, render_origin, events),
        EffectDrawCallback::Type17 | EffectDrawCallback::Type30 => {
            draw_fan_aperture(effect, effect_index, game_manager, render_origin, events);
        }
        EffectDrawCallback::Type26 => draw_double_fan(effect, effect_index, game_manager, render_origin, events, false),
        EffectDrawCallback::Type28 => draw_double_fan(effect, effect_index, game_manager, render_origin, events, true),
        EffectDrawCallback::Type27 => draw_strip27(effect, effect_index, game_manager, render_origin, events),
        EffectDrawCallback::Type36 => draw_strip36(effect, effect_index, game_manager, render_origin, events),
        EffectDrawCallback::Type29 => draw_type29(effect, effect_index, game_manager, render_origin, events),
        EffectDrawCallback::Type31 => draw_type31(effect, effect_index, game_manager, render_origin, events),
        EffectDrawCallback::Type32 => draw_type32(effect, effect_index, game_manager, render_origin, events),
        EffectDrawCallback::Type34 => draw_type34(effect, effect_index, game_manager, render_origin, events),
        EffectDrawCallback::Type37 => draw_type37(effect, effect_index, game_manager, render_origin, events),
    }
}

fn transform_vertex(
    pos: Float3,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
) -> Float3 {
    Float3::new(
        game_manager.transform_popup_x(render_origin.x, pos.x),
        game_manager.transform_popup_y(render_origin.y, pos.y),
        pos.z,
    )
}

fn draw_radial_full_fan(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let segments = effect.segments;
        if segments <= 0 {
            return;
        }
        let angle_step = TWO_PI / (segments - 1) as f32;
        let mut angle = -PI;
        let origin = effect.position;
        if let Some(center) = vertices.get_mut(0) {
            let transformed = transform_vertex(origin, game_manager, render_origin);
            center.pos = transformed;
            center.rhw = 1.0;
            center.diffuse = 0x4060_0040;
        }
        for vertex_index in 1..=segments as usize {
            if angle >= PI {
                angle -= TWO_PI;
            }
            if let Some(vertex) = vertices.get_mut(vertex_index) {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, angle, effect.radius);
                pos += origin;
                vertex.pos = transform_vertex(pos, game_manager, render_origin);
                vertex.rhw = 1.0;
                vertex.diffuse = 0x7060_0040;
            }
            angle += angle_step;
        }
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (effect.segments + 1) as u32,
    });
}

fn draw_fan_aperture(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let segments = effect.segments;
        if segments <= 1 {
            return;
        }
        let aperture = effect.aperture_or_scale;
        let angle_step = aperture / (segments - 1) as f32;
        let mut angle = effect.angle - aperture * 0.5;
        let origin = effect.position;
        if let Some(center) = vertices.get_mut(0) {
            center.pos = transform_vertex(origin, game_manager, render_origin);
            center.rhw = 1.0;
            center.diffuse = 0x3060_0040;
        }
        for vertex_index in 1..=segments as usize {
            if let Some(vertex) = vertices.get_mut(vertex_index) {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                angle = wrap_add(angle, 0.0);
                set_polar2d(&mut pos, angle, effect.radius);
                pos += origin;
                vertex.pos = transform_vertex(pos, game_manager, render_origin);
                vertex.rhw = 1.0;
                vertex.diffuse = 0x5060_0040;
            }
            angle += angle_step;
        }
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (effect.segments + 1) as u32,
    });
}

fn draw_type32(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag == 0 {
        return;
    }
    let Some(vertices) = effect.vertices.flat_mut() else {
        return;
    };
    let segments = effect.segments;
    if segments <= 1 {
        return;
    }
    let angle_step = TWO_PI / (segments - 1) as f32;
    let mut angle = -PI;
    let origin = effect.position;
    if let Some(center) = vertices.get_mut(0) {
        center.pos = transform_vertex(origin, game_manager, render_origin);
        center.rhw = 1.0;
        center.diffuse = 0x4060_0040;
    }
    for vertex_index in 1..=segments as usize {
        if angle >= PI {
            angle -= TWO_PI;
        }
        if let Some(vertex) = vertices.get_mut(vertex_index) {
            let mut pos = Float3::new(0.0, 0.0, 0.0);
            set_polar2d(&mut pos, angle, effect.radius);
            pos += origin;
            vertex.pos = transform_vertex(pos, game_manager, render_origin);
            vertex.rhw = 1.0;
            vertex.diffuse = 0x7060_0040;
        }
        angle += angle_step;
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (segments + 1) as u32,
    });
}

fn draw_type16(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let segments = effect.segments;
        if segments <= 1 {
            return;
        }
        let angle_step = PI / (segments - 1) as f32;
        let mut angle = 0.0;
        let origin = effect.position;
        if let Some(center) = vertices.get_mut(0) {
            let center_y = origin.y - 432.0;
            center.pos = Float3::new(
                game_manager.transform_popup_x(render_origin.x, origin.x),
                game_manager.transform_popup_y(render_origin.y, center_y),
                origin.z,
            );
            center.rhw = 1.0;
            center.diffuse = 0x3060_0040;
        }
        for vertex_index in 1..=segments as usize {
            if let Some(vertex) = vertices.get_mut(vertex_index) {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, angle, 448.0);
                pos.x *= effect.aperture_or_scale;
                pos += origin;
                let vertex_y = pos.y - 432.0;
                vertex.pos = Float3::new(
                    game_manager.transform_popup_x(render_origin.x, pos.x),
                    game_manager.transform_popup_y(render_origin.y, vertex_y),
                    pos.z,
                );
                vertex.rhw = 1.0;
                vertex.diffuse = 0x5060_0040;
            }
            angle += angle_step;
        }
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (effect.segments + 1) as u32,
    });
}

fn draw_double_fan(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
    type28: bool,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let segments = effect.segments;
        if segments <= 2 {
            return;
        }
        let base_step = if type28 { FRAC_PI_3 } else { 2.0 * FRAC_PI_3 };
        let angle_step = base_step / (segments / 2 - 1) as f32;
        let (mut angle, offset_mag, second_offset) = if type28 {
            (
                wrap_add(effect.angle, FRAC_PI_3),
                effect.radius * 0.866_025_4,
                2.0 * FRAC_PI_3 - angle_step,
            )
        } else {
            (
                wrap_add(effect.angle, FRAC_PI_6),
                effect.radius * 0.5,
                FRAC_PI_3 - angle_step,
            )
        };
        let offset_angle = wrap_add(effect.angle, -FRAC_PI_2);
        let offset = polar(offset_angle, offset_mag);
        let origin = effect.position;
        if let Some(center) = vertices.get_mut(0) {
            center.pos = transform_vertex(origin, game_manager, render_origin);
            center.rhw = 1.0;
            center.diffuse = 0x4060_0040;
        }
        let offset = Float3::new(offset[0], offset[1], 0.0);
        let mut vertex_index = 1usize;
        let mut i = segments;
        while i > 0 {
            if angle >= PI {
                angle -= TWO_PI;
            }
            if let Some(vertex) = vertices.get_mut(vertex_index) {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, angle, effect.radius);
                pos += origin + offset;
                vertex.pos = transform_vertex(pos, game_manager, render_origin);
                vertex.pos.z = 0.0;
                vertex.rhw = 1.0;
                vertex.diffuse = 0x7060_0040;
            }
            angle += angle_step;
            vertex_index += 1;
            i -= 2;
        }
        angle = wrap_add(angle, second_offset);
        i = segments;
        while i > 0 {
            if angle >= PI {
                angle -= TWO_PI;
            }
            if let Some(vertex) = vertices.get_mut(vertex_index) {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, angle, effect.radius);
                pos += origin - offset;
                vertex.pos = transform_vertex(pos, game_manager, render_origin);
                vertex.pos.z = 0.0;
                vertex.rhw = 1.0;
                vertex.diffuse = 0x7060_0040;
            }
            angle += angle_step;
            vertex_index += 1;
            i -= 2;
        }
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (effect.segments + 1) as u32,
    });
}

fn draw_type31(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let mut points = [Float3::default(); 10];
        let mut angle = effect.angle;
        set_polar2d(&mut points[0], angle, effect.radius);
        for point_index in [2usize, 4, 6, 8] {
            angle = wrap_add(angle, 1.256_637_1);
            set_polar2d(&mut points[point_index], angle, effect.radius);
        }
        points[1] = (points[0] - points[4]) / 1.618 + points[4];
        points[3] = (points[2] - points[6]) / 1.618 + points[6];
        points[5] = (points[4] - points[8]) / 1.618 + points[8];
        points[7] = (points[6] - points[0]) / 1.618 + points[0];
        points[9] = (points[8] - points[2]) / 1.618 + points[2];
        for point in &mut points {
            point.z = 0.0;
        }
        let origin = effect.position;
        if let Some(center) = vertices.get_mut(0) {
            center.pos = transform_vertex(origin, game_manager, render_origin);
            center.rhw = 1.0;
            center.diffuse = 0x2060_0040;
        }
        for (point_index, point) in points.iter().enumerate() {
            if let Some(vertex) = vertices.get_mut(point_index + 1) {
                vertex.pos = transform_vertex(*point + origin, game_manager, render_origin);
                vertex.rhw = 1.0;
                vertex.diffuse = 0x7060_0040;
            }
        }
        if let Some(vertex) = vertices.get_mut(11) {
            vertex.pos = transform_vertex(points[0] + origin, game_manager, render_origin);
            vertex.rhw = 1.0;
            vertex.diffuse = 0x7060_0040;
        }
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: 12,
    });
}

fn draw_type29(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag == 0 {
        return;
    }
    let segments = effect.segments;
    if segments <= 1 {
        return;
    }
    let radius = effect.radius;
    let origin = effect.position;
    let center_angle = effect.angle;
    let Some(vertices) = effect.vertices.flat_mut() else {
        return;
    };
    let step = TWO_PI / (segments - 1) as f32;
    let mut angle = -PI;
    if let Some(center) = vertices.get_mut(0) {
        center.pos = transform_vertex(origin, game_manager, render_origin);
        center.rhw = 1.0;
        center.diffuse = 0x4060_0040;
    }
    for vertex_index in 1..=segments as usize {
        if angle >= PI {
            angle -= TWO_PI;
        }
        if let Some(vertex) = vertices.get_mut(vertex_index) {
            let mut pos = Float3::new(0.0, 0.0, 0.0);
            set_polar2d(&mut pos, angle, radius);
            pos += origin;
            vertex.pos = transform_vertex(pos, game_manager, render_origin);
            vertex.rhw = 1.0;
            vertex.diffuse = 0x7060_0040;
        }
        angle += step;
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: (segments + 1) as u32,
    });
    let small_segments = segments / 2;
    if small_segments <= 1 {
        return;
    }
    let small_step = TWO_PI / (small_segments - 1) as f32;
    let offsets = [0.0, FRAC_PI_3, 2.0 * FRAC_PI_3, PI, 4.0 * FRAC_PI_3, 5.0 * FRAC_PI_3];
    let mut fan_offset = (segments + 1) as usize;
    for add_angle in offsets {
        let angle_base = wrap_add(center_angle, add_angle);
        let mut fan_angle = angle_base;
        let mut centre = Float3::new(0.0, 0.0, 0.0);
        set_polar2d(&mut centre, fan_angle, radius + 24.0);
        centre += origin;
        if let Some(vertex) = vertices.get_mut(fan_offset) {
            vertex.pos = transform_vertex(centre, game_manager, render_origin);
            vertex.rhw = 1.0;
            vertex.diffuse = 0x4060_0040;
        }
        fan_offset += 1;
        for _ in 0..small_segments {
            if fan_angle >= PI {
                fan_angle -= TWO_PI;
            }
            if let Some(vertex) = vertices.get_mut(fan_offset) {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, fan_angle, 24.0);
                pos += centre;
                vertex.pos = transform_vertex(pos, game_manager, render_origin);
                vertex.rhw = 1.0;
                vertex.diffuse = 0x7060_0040;
            }
            fan_angle += small_step;
            fan_offset += 1;
        }
        events.push(EffectEvent::DrawTriangleFan {
            effect_index,
            vertex_offset: fan_offset - (small_segments as usize + 1),
            vertex_count: (small_segments + 1) as u32,
        });
    }
}

fn draw_ring(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let segments = effect.segments;
        if segments <= 0 {
            return;
        }
        let angle_step = TWO_PI / segments as f32;
        let half_width = effect.thickness / libm::sinf((PI - angle_step) * 0.5);
        let count = 2 * (segments + 1);
        if let Some(vm) = effect.vms.first()
            && let Some(vertices) = effect.vertices.ring_mut()
        {
            initialize_vertical_texture_strip(vm, vertices, count);
        }
        let origin = effect.position;
        let radius = effect.radius;
        let ellipse_y = effect.ellipse_y;
        let frequency = effect.frequency_or_duration;
        let rotation = effect.rotation_or_delay;
        let start_angle = effect.angle;
        let Some(vertices) = effect.vertices.ring_mut() else {
            return;
        };
        let mut vertex_index = 0usize;
        if ellipse_y == 0.0 {
            let inner_radius = radius - half_width;
            let mut angle = start_angle;
            let outer_radius = half_width + radius;
            for _ in 0..=segments {
                if angle >= PI {
                    angle -= TWO_PI;
                }
                if let Some(vertex) = vertices.get_mut(vertex_index) {
                    let mut pos = Float3::new(0.0, 0.0, 0.0);
                    set_polar2d(&mut pos, angle, outer_radius);
                    pos += origin;
                    vertex.pos = transform_vertex(pos, game_manager, render_origin);
                }
                vertex_index += 1;
                if let Some(vertex) = vertices.get_mut(vertex_index) {
                    let mut pos = Float3::new(0.0, 0.0, 0.0);
                    set_polar2d(&mut pos, angle, inner_radius);
                    pos += origin;
                    vertex.pos = transform_vertex(pos, game_manager, render_origin);
                }
                vertex_index += 1;
                angle += angle_step;
            }
        } else if frequency == 0.0 {
            let outer_y = half_width + ellipse_y;
            let inner_y = ellipse_y - half_width;
            let inner_radius = radius - half_width;
            let outer_radius = half_width + radius;
            let mut angle = 0.0f32;
            for _ in 0..=segments {
                let polar_outer = polar_scaled(angle, outer_radius, outer_y);
                let rotated = rotate_player_collision_vector(polar_outer, rotation);
                if let Some(vertex) = vertices.get_mut(vertex_index) {
                    let mut pos = rotated + origin;
                    pos = transform_vertex(pos, game_manager, render_origin);
                    pos.z = 0.0;
                    vertex.pos = pos;
                }
                vertex_index += 1;
                let polar_inner = polar_scaled(angle, inner_radius, inner_y);
                let rotated = rotate_player_collision_vector(polar_inner, rotation);
                if let Some(vertex) = vertices.get_mut(vertex_index) {
                    let mut pos = rotated + origin;
                    pos = transform_vertex(pos, game_manager, render_origin);
                    pos.z = 0.0;
                    vertex.pos = pos;
                }
                vertex_index += 1;
                angle += angle_step;
            }
        } else {
            let wave_step = TWO_PI * frequency / segments as f32;
            let inner_radius = radius - half_width;
            let outer_radius = half_width + radius;
            let mut wave_angle = rotation;
            let mut angle = start_angle;
            for _ in 0..=segments {
                if angle >= PI {
                    angle -= TWO_PI;
                }
                if wave_angle >= PI {
                    wave_angle -= TWO_PI;
                }
                let ripple = libm::cosf(wave_angle) * ellipse_y;
                if let Some(vertex) = vertices.get_mut(vertex_index) {
                    let mut pos = Float3::new(0.0, 0.0, 0.0);
                    set_polar2d(&mut pos, angle, ripple + outer_radius);
                    pos += origin;
                    vertex.pos = transform_vertex(pos, game_manager, render_origin);
                    vertex.pos.z = 0.0;
                }
                vertex_index += 1;
                if let Some(vertex) = vertices.get_mut(vertex_index) {
                    let mut pos = Float3::new(0.0, 0.0, 0.0);
                    set_polar2d(&mut pos, angle, ripple + inner_radius);
                    pos += origin;
                    vertex.pos = transform_vertex(pos, game_manager, render_origin);
                    vertex.pos.z = 0.0;
                }
                vertex_index += 1;
                angle += angle_step;
                wave_angle += wave_step;
            }
        }
        effect.draw_flag = 0;
    }
    events.push(EffectEvent::DrawTexturedStrip {
        effect_index,
        vertex_count: (2 * (effect.segments + 1)) as u32,
    });
}

fn draw_strip27(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let origin = effect.position;
        let radius = effect.radius;
        let write = |slot: Option<&mut EffectVertex>, x: f32, y: f32, diffuse: u32| {
            if let Some(vertex) = slot {
                vertex.pos = Float3::new(
                    game_manager.transform_popup_x(render_origin.x, x),
                    game_manager.transform_popup_y(render_origin.y, y),
                    origin.z,
                );
                vertex.rhw = 1.0;
                vertex.diffuse = diffuse;
            }
        };
        write(vertices.get_mut(0), origin.x - radius, 0.0, 0x7060_0040);
        write(vertices.get_mut(1), origin.x - radius, 448.0, 0x7060_0040);
        write(vertices.get_mut(2), origin.x, 0.0, 0x3060_0040);
        write(vertices.get_mut(3), origin.x, 448.0, 0x3060_0040);
        write(vertices.get_mut(4), origin.x + radius, 0.0, 0x7060_0040);
        write(vertices.get_mut(5), origin.x + radius, 448.0, 0x7060_0040);
    }
    events.push(EffectEvent::DrawTriangleStrip {
        effect_index,
        vertex_offset: 0,
        vertex_count: 6,
    });
}

fn draw_strip36(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let origin = effect.position;
        let radius = effect.radius;
        let write = |slot: Option<&mut EffectVertex>, x: f32, y: f32, diffuse: u32| {
            if let Some(vertex) = slot {
                vertex.pos = Float3::new(
                    game_manager.transform_popup_x(render_origin.x, x),
                    game_manager.transform_popup_y(render_origin.y, y),
                    origin.z,
                );
                vertex.rhw = 1.0;
                vertex.diffuse = diffuse;
            }
        };
        write(vertices.get_mut(0), -144.0, origin.y - radius, 0x7060_0040);
        write(vertices.get_mut(1), 144.0, origin.y - radius, 0x7060_0040);
        write(vertices.get_mut(2), -144.0, origin.y, 0x3060_0040);
        write(vertices.get_mut(3), 144.0, origin.y, 0x3060_0040);
        write(vertices.get_mut(4), -144.0, origin.y + radius, 0x7060_0040);
        write(vertices.get_mut(5), 144.0, origin.y + radius, 0x7060_0040);
    }
    events.push(EffectEvent::DrawTriangleStrip {
        effect_index,
        vertex_offset: 0,
        vertex_count: 6,
    });
}

fn draw_type37(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    if effect.draw_flag != 0 {
        let Some(vertices) = effect.vertices.flat_mut() else {
            return;
        };
        let origin = effect.position;
        let radius = effect.radius;
        let write = |slot: Option<&mut EffectVertex>, x: f32, y: f32, diffuse: u32| {
            if let Some(vertex) = slot {
                vertex.pos = Float3::new(
                    game_manager.transform_popup_x(render_origin.x, x),
                    game_manager.transform_popup_y(render_origin.y, y),
                    origin.z,
                );
                vertex.rhw = 1.0;
                vertex.diffuse = diffuse;
            }
        };
        write(vertices.get_mut(0), origin.x - radius, 0.0, 0x7060_0040);
        write(vertices.get_mut(1), origin.x - radius, 448.0, 0x7060_0040);
        write(vertices.get_mut(2), origin.x, 0.0, 0x3060_0040);
        write(vertices.get_mut(3), origin.x, 448.0, 0x3060_0040);
        write(vertices.get_mut(4), origin.x + radius, 0.0, 0x7060_0040);
        write(vertices.get_mut(5), origin.x + radius, 448.0, 0x7060_0040);
        write(vertices.get_mut(6), -144.0, origin.y - radius, 0x7060_0040);
        write(vertices.get_mut(7), 144.0, origin.y - radius, 0x7060_0040);
        write(vertices.get_mut(8), -144.0, origin.y, 0x3060_0040);
        write(vertices.get_mut(9), 144.0, origin.y, 0x3060_0040);
        write(vertices.get_mut(10), -144.0, origin.y + radius, 0x7060_0040);
        write(vertices.get_mut(11), 144.0, origin.y + radius, 0x7060_0040);
        events.push(EffectEvent::DrawTriangleStrip {
            effect_index,
            vertex_offset: 0,
            vertex_count: 6,
        });
        events.push(EffectEvent::DrawTriangleStrip {
            effect_index,
            vertex_offset: 6,
            vertex_count: 6,
        });
    }
}

fn draw_type34(
    effect: &mut Effect,
    effect_index: usize,
    game_manager: &GameManagerState,
    render_origin: PlayerRenderOrigin,
    events: &mut Vec<EffectEvent>,
) {
    let Some(vertices) = effect.vertices.type34_mut() else {
        return;
    };
    let alpha = if vertices.state00 == 0 {
        255u8
    } else {
        (255i32.wrapping_sub(effect.timer.current.wrapping_mul(255) / 50)) as u8
    };
    let origin = effect.position;
    let width50 = vertices.width50;
    let mut angle = -PI;
    let _ = wrap_add(angle, -FRAC_PI_2);
    if let Some(center) = vertices.fan54.get_mut(0) {
        center.pos = transform_vertex(origin, game_manager, render_origin);
        center.diffuse = ((alpha as u32) << 22) | 0x00FF_0000;
        center.rhw = 1.0;
    }
    let fan_color = ((alpha as u32) << 24) | 0x00FF_0000;
    for index in 0..32usize {
        if angle >= PI {
            angle -= TWO_PI;
        }
        if let Some(vertex) = vertices.fan54.get_mut(index + 1) {
            let mut pos = Float3::new(0.0, 0.0, 0.0);
            set_polar2d(&mut pos, angle, width50);
            pos += origin;
            vertex.pos = transform_vertex(pos, game_manager, render_origin);
            vertex.diffuse = fan_color;
            vertex.rhw = 1.0;
        }
        angle += 0.202_683_4;
    }
    events.push(EffectEvent::DrawTriangleFan {
        effect_index,
        vertex_offset: 0,
        vertex_count: 33,
    });
    events.push(EffectEvent::FlushVertexBuffer { effect_index });
    let line_color = ((alpha as u32) << 24) | 0x00FF_FFFF;
    let mut layer = 0usize;
    loop {
        for index in 0..32usize {
            if angle >= PI {
                angle -= TWO_PI;
            }
            let jitter = vertices
                .jitter_ce8
                .get(layer)
                .and_then(|row| row.get(index))
                .copied()
                .unwrap_or(0.0);
            if let Some(row) = vertices.lines2e8.get_mut(layer)
                && let Some(vertex) = row.get_mut(index)
            {
                let mut pos = Float3::new(0.0, 0.0, 0.0);
                set_polar2d(&mut pos, angle, jitter + width50);
                pos += origin;
                vertex.pos = transform_vertex(pos, game_manager, render_origin);
                vertex.diffuse = line_color;
                vertex.rhw = 1.0;
            }
            angle += 0.202_683_4;
        }
        events.push(EffectEvent::DrawLineStrip {
            effect_index,
            layer,
            vertex_count: 32,
        });
        if vertices.state00 == 0 {
            break;
        }
        angle += 0.050_670_85;
        layer += 1;
        if layer >= 4 {
            break;
        }
    }
    vertices.unknown4c = 0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::sprite::AnmRuntimeFile;
    use crate::formats::anm::{Chunk, Script, Sprite};
    use crate::out::drawlist::Recorder;

    fn live_script(sprite_index: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&3i16.to_le_bytes());
        bytes.extend_from_slice(&12u16.to_le_bytes());
        bytes.extend_from_slice(&0i16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes.extend_from_slice(&sprite_index.to_le_bytes());
        bytes.extend_from_slice(&20i16.to_le_bytes());
        bytes.extend_from_slice(&8u16.to_le_bytes());
        bytes.extend_from_slice(&0i16.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        bytes
    }

    fn effect_test_anm() -> AnmManager {
        let count = 200usize;
        let sprites: Vec<Sprite> = (0..count)
            .map(|index| Sprite {
                id: index as u32,
                x: 0.0,
                y: 0.0,
                w: 16.0,
                h: 16.0,
            })
            .collect();
        let scripts: Vec<Script> = (0..count)
            .map(|index| Script {
                id: index as i32,
                data: live_script(index as u32),
            })
            .collect();
        let chunk = Chunk {
            name: "etama.anm".into(),
            width: 256,
            height: 256,
            sprites,
            scripts,
            has_texture: false,
        };
        let file = AnmRuntimeFile::from_chunks("etama.anm", &[chunk]);
        let mut anm = AnmManager::new();
        anm.install_test_file(ETAMA_ANM_SLOT, file);
        anm
    }

    fn make_players() -> [PlayerState; 2] {
        [PlayerState::new(0, 0, 0), PlayerState::new(1, 0, 0)]
    }

    fn make_gm() -> GameManagerState {
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        gm
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_plain(
        manager: &mut EffectManager,
        id: i32,
        position: Float3,
        count: i32,
        color: u32,
        gm: &GameManagerState,
        players: &[PlayerState; 2],
        rng: &mut Rng,
        anm: &mut AnmManager,
    ) -> usize {
        let mut context = EffectSpawnContext {
            game_manager: gm,
            players,
            rng,
            render_origin: PlayerRenderOrigin::default(),
            anm,
        };
        manager.spawn_effect(id, position, count, color, &mut context)
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_velocity(
        manager: &mut EffectManager,
        id: i32,
        position: Float3,
        velocity: Float3,
        count: i32,
        color: u32,
        gm: &GameManagerState,
        players: &[PlayerState; 2],
        rng: &mut Rng,
        anm: &mut AnmManager,
    ) -> usize {
        let mut context = EffectSpawnContext {
            game_manager: gm,
            players,
            rng,
            render_origin: PlayerRenderOrigin::default(),
            anm,
        };
        manager.spawn_effect_with_velocity(id, position, velocity, count, color, &mut context)
    }

    #[allow(clippy::too_many_arguments)]
    fn update_mgr(
        manager: &mut EffectManager,
        gm: &GameManagerState,
        players: &mut [PlayerState; 2],
        etamas: &mut [EtamaController; 2],
        rng: &mut Rng,
        inputs: &PlayerFrameInputs,
        anm: &mut AnmManager,
        enemy_reward_counts: [i32; 2],
    ) -> i32 {
        let mut context = EffectUpdateContext {
            game_manager: gm,
            players,
            etamas,
            rng,
            frame_inputs: inputs,
            render_origins: [PlayerRenderOrigin::default(); 2],
            anm,
            enemy_reward_counts,
        };
        manager.update(&mut context)
    }

    fn assert_close(a: f32, b: f32) {
        assert!((a - b).abs() < 1.0e-4, "{a} != {b}");
    }

    #[test]
    fn template_table_and_pool_layout_match_native() {
        assert_eq!(EFFECT_TEMPLATES.len(), 38);
        let row0 = EFFECT_TEMPLATES[0];
        assert_eq!((row0.script_index, row0.vm_count, row0.initialize, row0.update, row0.draw), (28, 1, None, None, None));
        assert_eq!(EFFECT_TEMPLATES[1].initialize, Some(EffectInitializeCallback::Type1Type2));
        assert_eq!(EFFECT_TEMPLATES[3].initialize, Some(EffectInitializeCallback::Type3Type4));
        assert_eq!(EFFECT_TEMPLATES[6].draw, Some(EffectDrawCallback::Ring));
        assert_eq!(EFFECT_TEMPLATES[10].update, Some(EffectUpdateCallback::Type10));
        assert_eq!(EFFECT_TEMPLATES[25].update, Some(EffectUpdateCallback::PlayerOffsetFan));
        assert_eq!(EFFECT_TEMPLATES[25].draw, Some(EffectDrawCallback::PlayerOffsetFan));
        assert_eq!(EFFECT_TEMPLATES[26].draw, Some(EffectDrawCallback::Type26));
        assert_eq!(EFFECT_TEMPLATES[27].initialize, Some(EffectInitializeCallback::StripType27Type36));
        assert_eq!(EFFECT_TEMPLATES[34].draw, Some(EffectDrawCallback::Type34));
        assert_eq!(EFFECT_TEMPLATES[35].update, Some(EffectUpdateCallback::Type35));
        assert_eq!(EFFECT_TEMPLATES[35].draw, None);
        assert_eq!(EFFECT_TEMPLATES[37].draw, Some(EffectDrawCallback::Type37));

        let mut manager = EffectManager::new(0, 4, 2);
        assert_eq!(manager.effects.len(), 7);
        assert_eq!(manager.sentinel_index(), 6);
        assert_eq!(manager.primary_count, 4);
        assert_eq!(manager.secondary_count, 2);
        assert_eq!(manager.fixed_slot_index(0), Some(4));
        assert_eq!(manager.fixed_slot_index(1), Some(5));
        assert_eq!(manager.fixed_slot_index(2), Some(6));
        assert_eq!(manager.fixed_slot_index(-1), Some(3));
        assert_eq!(manager.active_count_native(), 6);
        assert_eq!(manager.added_callback(&effect_test_anm()), 0);

        manager.next_effect_index = 3;
        manager.active_count = 5;
        manager.scale_x = 2.0;
        manager.reset_pool();
        assert_eq!(manager.effects.len(), 7);
        assert!(manager.effects.iter().all(|effect| effect.active == 0));
        assert_eq!(manager.draw_heads, [None; 3]);
        assert_eq!(manager.draw_tails, [None; 3]);
        assert_eq!(manager.release_pool(), 0);
        assert!(manager.effects.is_empty());
        manager.clear();
        assert_eq!(manager.primary_count, 0);
        assert_eq!(manager.secondary_count, 0);
        assert!(manager.events.is_empty());
    }

    #[test]
    fn spawn_rotation_variants_fixed_slot_and_full_pool() {
        let gm = make_gm();
        let players = make_players();
        let mut anm = effect_test_anm();
        let mut rng = Rng::new(1);
        let mut manager = EffectManager::new(0, 4, 2);

        let first = spawn_plain(
            &mut manager,
            0,
            Float3::new(10.0, 20.0, 0.0),
            2,
            u32::MAX,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        assert_eq!(first, 1);
        assert_eq!(manager.next_effect_index, 2);
        assert_eq!(manager.effects[0].active, 1);
        assert_eq!(manager.effects[1].active, 1);
        assert_eq!(manager.effects[0].effect_id, 0);
        assert_eq!(manager.effects[0].vms.len(), 1);
        assert_eq!(manager.effects[0].vms[0].active_sprite_index, 28);
        assert_eq!(manager.effects[0].vms[0].flags & F_DISABLE_ZWRITE, F_DISABLE_ZWRITE);

        assert_eq!(
            spawn_plain(&mut manager, 0, Float3::default(), 1, 0, &gm, &players, &mut rng, &mut anm),
            2
        );
        assert_eq!(
            spawn_plain(&mut manager, 0, Float3::default(), 1, 0, &gm, &players, &mut rng, &mut anm),
            3
        );
        assert_eq!(manager.next_effect_index, 0);
        let before_full: Vec<u8> = manager.effects.iter().map(|e| e.active).collect();
        let full = spawn_plain(
            &mut manager,
            0,
            Float3::default(),
            1,
            0,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        assert_eq!(full, manager.sentinel_index());
        assert_eq!(
            manager.effects.iter().map(|e| e.active).collect::<Vec<_>>(),
            before_full
        );

        manager.effects[2].active = 0;
        let reused = spawn_plain(
            &mut manager,
            0,
            Float3::default(),
            1,
            0,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        assert_eq!(reused, 2);
        assert_eq!(manager.next_effect_index, 3);

        manager.reset_pool();
        let fixed = {
            let mut context = EffectSpawnContext {
                game_manager: &gm,
                players: &players,
                rng: &mut rng,
                render_origin: PlayerRenderOrigin::default(),
                anm: &mut anm,
            };
            manager.spawn_effect_in_fixed_slot(
                5,
                Float3::new(1.0, 2.0, 0.0),
                1,
                0xFF00_FF00,
                &mut context,
            )
        };
        assert_eq!(fixed, 5);
        assert_eq!(manager.effects[5].fixed_slot_index, 1);
        assert_eq!(manager.effects[5].active, 1);
        assert_eq!(manager.fixed_slot_effect(1).map(|e| e.position), Some(Float3::new(1.0, 2.0, 0.0)));
        assert_eq!(manager.fixed_slot_index(3), None);
        assert_eq!(manager.fixed_slot_effect(3), None);

        manager.reset_pool();
        let with_velocity = spawn_velocity(
            &mut manager,
            19,
            Float3::new(5.0, 6.0, 0.0),
            Float3::new(7.0, 8.0, 9.0),
            1,
            0,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        assert_eq!(with_velocity, 3);
        assert_eq!(manager.effects[3].velocity, Float3::new(7.0, 8.0, 9.0));
        assert_eq!(manager.effects[3].position, Float3::new(5.0, 6.0, 0.0));
    }

    #[test]
    fn initialize_callbacks_build_random_axes_oriented_offset_and_type35() {
        let gm = make_gm();
        let players = make_players();
        let mut anm = effect_test_anm();
        let mut rng = Rng::new(7);
        let mut manager = EffectManager::new(0, 8, 2);

        let mut expected_rng = rng;
        let position = Float3::new(10.0, 20.0, 0.0);
        let velocity = Float3::new(30.0, 40.0, 2.0);
        let slot = {
            let mut context = EffectSpawnContext {
                game_manager: &gm,
                players: &players,
                rng: &mut rng,
                render_origin: PlayerRenderOrigin { x: 5, y: 6 },
                anm: &mut anm,
            };
            manager.spawn_effect_with_velocity(1, position, velocity, 1, 0x1122_3344, &mut context)
        };
        let mag0 = expected_rng.f32_in_range(256.0) + 64.0;
        let angle0 = expected_rng.f32_signed_in_range(PI);
        let mag1 = expected_rng.f32_in_range(256.0) + 64.0;
        let angle1 = expected_rng.f32_signed_in_range(PI);
        let duration = expected_rng.f32_in_range(100.0) + 60.0;
        assert_eq!(rng.generation_count, expected_rng.generation_count);
        let effect = &manager.effects[slot];
        assert_eq!(effect.axis0, position);
        assert_close(effect.axis1.x, gm.transform_popup_x(5, 30.0));
        assert_close(effect.axis1.y, gm.transform_popup_y(6, 40.0));
        assert_close(effect.axis1.z, 2.0);
        let expected_axis3c = polar(angle0, mag0);
        assert_close(effect.axis3c.x, expected_axis3c[0]);
        assert_close(effect.axis3c.y, expected_axis3c[1]);
        let expected_origin = polar(angle1, mag1);
        assert_close(effect.origin.x, expected_origin[0]);
        assert_close(effect.origin.y, expected_origin[1]);
        assert_close(effect.frequency_or_duration, duration);
        assert_eq!(effect.rotation_or_delay, 0.0);
        assert_eq!(effect.vms[0].color1, [0x44, 0x33, 0x22, 0x11]);
        assert_eq!(effect.vms[0].active_sprite_index, 33);
        assert_eq!(effect.vms[0].pos2, Float3::default());

        let oriented = spawn_velocity(
            &mut manager,
            11,
            Float3::new(1.0, 2.0, 0.0),
            Float3::new(0.5, 7.0, 0.0),
            1,
            u32::MAX,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        let offset = polar(0.5, 256.0);
        let effect = &manager.effects[oriented];
        assert_close(effect.position.x, 1.0 + offset[0]);
        assert_close(effect.position.y, 2.0 + offset[1]);
        assert_close(effect.vms[0].rotation.z, wrap_add(0.5, FRAC_PI_2));

        manager.events.clear();
        let type35 = spawn_plain(
            &mut manager,
            35,
            Float3::new(3.0, 4.0, 0.0),
            1,
            0xFFFF_FFFF,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        assert_eq!(
            manager.events,
            vec![EffectEvent::ExecutePlayerAnmScriptOnEffectVm {
                effect_index: type35,
                side: 0,
                script: 7,
            }]
        );
        assert_eq!(manager.effects[type35].vms[0].flags & F_DISABLE_ZWRITE, F_DISABLE_ZWRITE);
        assert_eq!(manager.effects[type35].update_callback, Some(EffectUpdateCallback::Type35));

        let payload_slot = spawn_plain(
            &mut manager,
            19,
            Float3::default(),
            1,
            0,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        let payload = &mut manager.effects[payload_slot];
        payload.set_cancel_payload(3.5, 2, 4, 1, 7);
        assert_eq!(
            (payload.payload_a0, payload.payload_a4, payload.payload_a6, payload.payload_a8, payload.payload_aa),
            (3.5, 2, 4, 1, 7)
        );
        payload.set_player_reward_payload(1.2, 3, 4, 0);
        assert_eq!(
            (payload.payload_a0, payload.payload_a4, payload.payload_a6, payload.payload_a8),
            (1.2, 3, 4, 0)
        );
        payload.set_reward_payload(0.5, 2, 3, 1);
        assert_eq!(
            (payload.payload_a0, payload.payload_a4, payload.payload_a6, payload.payload_a8),
            (0.5, 2, 3, 1)
        );
    }

    #[test]
    fn update_reward_delay_hermite_bullets_and_enemy_trail_events() {
        let mut gm = make_gm();
        let mut players = make_players();
        let players_snapshot = make_players();
        let mut anm = effect_test_anm();
        let mut etamas = [EtamaController::new(0), EtamaController::new(1)];
        let mut rng = Rng::new(3);
        assert_eq!(etamas[1].added_callback(&mut anm, &mut rng), 0);
        let inputs = PlayerFrameInputs::default();
        let mut manager = EffectManager::new(0, 4, 2);
        let delay_slot = spawn_velocity(
            &mut manager,
            1,
            Float3::new(0.0, 0.0, 0.0),
            Float3::new(1.0, 2.0, 0.0),
            1,
            0xFFFF_FFFF,
            &gm,
            &players_snapshot,
            &mut rng,
            &mut anm,
        );
        manager.effects[delay_slot].rotation_or_delay = 3.0;
        assert_eq!(
            update_mgr(
                &mut manager,
                &gm,
                &mut players,
                &mut etamas,
                &mut rng,
                &inputs,
                &mut anm,
                [0, 0],
            ),
            1
        );
        assert_eq!(manager.active_count, 1);
        assert_eq!(manager.effects[delay_slot].suppress_draw, 1);
        assert_eq!(manager.effects[delay_slot].timer.current, 1);
        assert_eq!(manager.draw_heads, [None; 3]);

        manager.effects[delay_slot].timer.set_current(3);
        manager.events.clear();
        assert_eq!(
            update_mgr(
                &mut manager,
                &gm,
                &mut players,
                &mut etamas,
                &mut rng,
                &inputs,
                &mut anm,
                [0, 0],
            ),
            1
        );
        assert!(manager.events.contains(&EffectEvent::PlaySound {
            id: 46,
            pan: -500
        }));
        assert_eq!(manager.effects[delay_slot].rotation_or_delay, 0.0);
        assert_eq!(manager.effects[delay_slot].suppress_draw, 0);
        assert_eq!(manager.effects[delay_slot].timer.current, 1);
        assert_eq!(manager.draw_heads[0], Some(delay_slot));

        {
            let effect = &mut manager.effects[delay_slot];
            effect.frequency_or_duration = 100.0;
            effect.timer.set_current(50);
            effect.axis0 = Float3::new(0.0, 0.0, 0.0);
            effect.axis1 = Float3::new(100.0, 0.0, 0.0);
            effect.axis3c = Float3::new(0.0, 100.0, 0.0);
            effect.origin = Float3::new(100.0, 100.0, 0.0);
        }
        manager.events.clear();
        assert_eq!(
            update_mgr(
                &mut manager,
                &gm,
                &mut players,
                &mut etamas,
                &mut rng,
                &inputs,
                &mut anm,
                [0, 0],
            ),
            1
        );
        let effect = &manager.effects[delay_slot];
        assert_close(effect.position.x, 37.5);
        assert_close(effect.position.y, 0.0);
        assert_eq!(effect.update_callback, Some(EffectUpdateCallback::Type1Type2));

        gm.rank_level = 2;
        {
            let effect = &mut manager.effects[delay_slot];
            effect.payload_a0 = 1.0;
            effect.payload_a4 = 2;
            effect.payload_a6 = 4;
            effect.payload_a8 = 0;
            effect.payload_aa = 0;
            effect.velocity = Float3::new(12.0, 34.0, 0.0);
            effect.frequency_or_duration = 100.0;
            effect.timer.set_current(101);
        }
        assert_eq!(
            update_mgr(
                &mut manager,
                &gm,
                &mut players,
                &mut etamas,
                &mut rng,
                &inputs,
                &mut anm,
                [0, 0],
            ),
            1
        );
        assert_eq!(manager.effects[delay_slot].active, 0);
        let bullet = etamas[1].bullet(0).expect("spawned bullet");
        assert_eq!(bullet.bullet_type, 2);
        assert_eq!(bullet.extra_attribute, 1);
        assert_eq!(bullet.state, crate::core::bullet::manager::BULLET_STATE_SPAWNING_NORMAL);
        assert!((0.8..=3.2).contains(&bullet.speed));
        assert!(bullet.color == 5 || bullet.color == 3);

        manager.reset_pool();
        manager.clear_events();
        let trail_slot = spawn_velocity(
            &mut manager,
            3,
            Float3::new(0.0, 0.0, 0.0),
            Float3::new(55.0, 66.0, 0.0),
            1,
            0xFFFF_FFFF,
            &gm,
            &players_snapshot,
            &mut rng,
            &mut anm,
        );
        {
            let effect = &mut manager.effects[trail_slot];
            effect.payload_a0 = 0.25;
            effect.payload_a4 = 7;
            effect.payload_a6 = 2;
            effect.payload_a8 = 0;
            effect.timer.set_current((effect.frequency_or_duration as i32) + 1);
        }
        assert_eq!(
            update_mgr(
                &mut manager,
                &gm,
                &mut players,
                &mut etamas,
                &mut rng,
                &inputs,
                &mut anm,
                [0, 3],
            ),
            1
        );
        assert_eq!(manager.effects[trail_slot].active, 0);
        let Some(EffectEvent::SpawnEnemyFromEffect {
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
            ..
        }) = manager.events.iter().find(|event| matches!(event, EffectEvent::SpawnEnemyFromEffect { .. }))
        else {
            panic!("missing enemy spawn event");
        };
        assert_eq!(*side, 1);
        assert_eq!(*subroutine, 7);
        assert_eq!(*position, Float3::new(55.0, 66.0, 0.0));
        assert_eq!(*life, 20);
        assert_eq!(*defeat_token_type, -2);
        assert_eq!(*score, 1000);
        assert_eq!(*mirror_movement_x, 0);
        assert_eq!(*use_opposing_ecl_manager, 0);
        assert_eq!(*effect_category_06_08, 2);
        assert_eq!(*acceleration_delta, 0.25);

        manager.reset_pool();
        manager.clear_events();
        let trail_slot = spawn_velocity(
            &mut manager,
            3,
            Float3::default(),
            Float3::new(1.0, 2.0, 0.0),
            1,
            0xFFFF_FFFF,
            &gm,
            &players_snapshot,
            &mut rng,
            &mut anm,
        );
        manager.effects[trail_slot].payload_a8 = 0;
        manager.effects[trail_slot].timer.set_current(1000);
        assert_eq!(
            update_mgr(
                &mut manager,
                &gm,
                &mut players,
                &mut etamas,
                &mut rng,
                &inputs,
                &mut anm,
                [0, 10],
            ),
            1
        );
        assert!(!manager
            .events
            .iter()
            .any(|event| matches!(event, EffectEvent::SpawnEnemyFromEffect { .. })));
    }

    #[test]
    fn update_group_linking_suppression_and_draw_variants() {
        let gm = make_gm();
        let players = make_players();
        let mut players_mut = players.clone();
        let mut anm = effect_test_anm();
        let mut rng = Rng::new(5);
        let mut manager = EffectManager::new(0, 6, 2);
        let mut etamas = [EtamaController::new(0), EtamaController::new(1)];
        let inputs = PlayerFrameInputs::default();
        let slot0 = spawn_plain(&mut manager, 0, Float3::new(10.0, 20.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        let slot1 = spawn_plain(&mut manager, 0, Float3::new(30.0, 40.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        let slot2 = spawn_plain(&mut manager, 0, Float3::new(50.0, 60.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        manager.effects[slot0].alternate_draw_group = 1;
        manager.effects[slot1].background_draw_group = 1;
        manager.effects[slot2].suppress_draw = 1;
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players_mut, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_eq!(manager.active_count, 3);
        assert_eq!(manager.draw_heads[1], Some(slot0));
        assert_eq!(manager.draw_heads[2], Some(slot1));
        assert_eq!(manager.draw_heads[0], None);
        assert_eq!(manager.effects[slot2].next_in_draw_group, None);

        let slot3 = spawn_plain(&mut manager, 0, Float3::new(70.0, 80.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        manager.events.clear();
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players_mut, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_eq!(manager.draw_heads[0], Some(slot3));
        let mut rec = Recorder::new();
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.effects[slot3].vms[0].pos,
            Float3::new(
                gm.transform_popup_x(0, 70.0),
                gm.transform_popup_y(0, 80.0),
                0.08
            )
        );
        assert_eq!(manager.draw_bullet_layer_effects(&gm, PlayerRenderOrigin::default(), &anm, &mut rec), 1);
        assert_eq!(
            manager.effects[slot0].vms[0].pos,
            Float3::new(
                gm.transform_popup_x(0, 10.0),
                gm.transform_popup_y(0, 20.0),
                0.08
            )
        );
        manager.draw_shared(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.effects[slot3].vms[0].pos,
            Float3::new(70.0, 80.0, 0.0)
        );

        manager.reset_pool();
        manager.clear_events();
        let fan_slot = spawn_plain(&mut manager, 10, Float3::new(5.0, 6.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        manager.effects[fan_slot].draw_flag = 1;
        manager.draw_heads[0] = Some(fan_slot);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.events.last(),
            Some(&EffectEvent::DrawTriangleFan {
                effect_index: fan_slot,
                vertex_offset: 0,
                vertex_count: 33,
            })
        );
        let EffectVertices::Flat(vertices) = &manager.effects[fan_slot].vertices else {
            panic!("missing fan vertices");
        };
        assert_eq!(vertices.len(), 33);
        assert_close(vertices[0].pos.x, 5.0 - gm.coordinate_offset_x);
        assert_close(vertices[0].pos.y, 6.0);
        assert_eq!(vertices[0].diffuse, 0x4060_0040);
        assert_eq!(vertices[1].diffuse, 0x7060_0040);

        manager.reset_pool();
        manager.clear_events();
        let strip27 = spawn_plain(&mut manager, 27, Float3::new(10.0, 20.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        manager.effects[strip27].draw_flag = 1;
        manager.effects[strip27].radius = 7.0;
        manager.draw_heads[0] = Some(strip27);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.events.last(),
            Some(&EffectEvent::DrawTriangleStrip {
                effect_index: strip27,
                vertex_offset: 0,
                vertex_count: 6,
            })
        );
        let EffectVertices::Flat(vertices) = &manager.effects[strip27].vertices else {
            panic!("missing strip vertices");
        };
        assert_close(vertices[0].pos.x, 3.0 - gm.coordinate_offset_x);
        assert_eq!(vertices[0].pos.y, 0.0);
        assert_eq!(vertices[4].diffuse, 0x7060_0040);

        manager.reset_pool();
        manager.clear_events();
        let strip36 = spawn_plain(&mut manager, 36, Float3::new(10.0, 20.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        manager.effects[strip36].draw_flag = 1;
        manager.effects[strip36].radius = 9.0;
        manager.draw_heads[0] = Some(strip36);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        let EffectVertices::Flat(vertices) = &manager.effects[strip36].vertices else {
            panic!("missing strip36 vertices");
        };
        assert_eq!(vertices[0].diffuse, 0x7060_0040);
        assert_close(vertices[0].pos.y, 11.0);
        assert_close(vertices[0].pos.x, -144.0 - gm.coordinate_offset_x);

        manager.reset_pool();
        manager.clear_events();
        let type29 = spawn_plain(&mut manager, 29, Float3::new(0.0, 0.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        manager.effects[type29].draw_flag = 1;
        manager.draw_heads[0] = Some(type29);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        let fans: Vec<_> = manager
            .events
            .iter()
            .filter_map(|event| match event {
                EffectEvent::DrawTriangleFan {
                    vertex_offset,
                    vertex_count,
                    ..
                } => Some((*vertex_offset, *vertex_count)),
                _ => None,
            })
            .collect();
        assert_eq!(fans, vec![(0, 33), (33, 17), (50, 17), (67, 17), (84, 17), (101, 17), (118, 17)]);

        manager.reset_pool();
        manager.clear_events();
        let type37 = spawn_plain(&mut manager, 37, Float3::new(10.0, 20.0, 0.0), 1, 0, &gm, &players, &mut rng, &mut anm);
        manager.effects[type37].draw_flag = 1;
        manager.effects[type37].radius = 5.0;
        manager.draw_heads[0] = Some(type37);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        let strips: Vec<_> = manager
            .events
            .iter()
            .filter_map(|event| match event {
                EffectEvent::DrawTriangleStrip {
                    vertex_offset,
                    vertex_count,
                    ..
                } => Some((*vertex_offset, *vertex_count)),
                _ => None,
            })
            .collect();
        assert_eq!(strips, vec![(0, 6), (6, 6)]);
    }

    #[test]
    fn ring_type16_26_28_31_32_34_draw_callbacks_and_rng() {
        let gm = make_gm();
        let players = make_players();
        let mut players_mut = players.clone();
        let mut anm = effect_test_anm();
        let mut rng = Rng::new(9);
        let mut manager = EffectManager::new(0, 8, 2);
        let mut rec = Recorder::new();
        let mut etamas = [EtamaController::new(0), EtamaController::new(1)];
        let inputs = PlayerFrameInputs::default();

        let ring = spawn_velocity(
            &mut manager,
            6,
            Float3::new(20.0, 30.0, 0.0),
            Float3::new(0.25, 50.0, 8.0),
            1,
            0xFFFF_FFFF,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        {
            let effect = &mut manager.effects[ring];
            effect.timer.set_current(40);
            effect.rotation_or_delay = 0.3;
            effect.frequency_or_duration = 2.0;
            effect.ellipse_y = 12.0;
            effect.vms[0].int_vars[0] = 24;
            effect.vms[0].int_vars[1] = 2;
            effect.vms[0].scale.x = 8.0;
            effect.vms[0].pos2 = Float3::new(3.0, 4.0, 0.0);
            effect.vms[0].rotation.z = 0.4;
            effect.vms[0].rotation.y = 0.3;
        }
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players_mut, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        let ring_effect = &manager.effects[ring];
        assert_eq!(ring_effect.segments, 24);
        assert_close(ring_effect.frequency_or_duration, 2.0);
        assert_close(ring_effect.thickness, 8.0);
        assert_close(ring_effect.radius, 3.0);
        assert_close(ring_effect.ellipse_y, 4.0);
        assert_close(ring_effect.angle, 0.4);
        assert_close(ring_effect.rotation_or_delay, 0.3);
        assert_eq!(ring_effect.draw_flag, 1);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.events.last(),
            Some(&EffectEvent::DrawTexturedStrip {
                effect_index: ring,
                vertex_count: 50,
            })
        );
        assert_eq!(manager.effects[ring].draw_flag, 0);
        let EffectVertices::Ring(vertices) = &manager.effects[ring].vertices else {
            panic!("missing ring vertices");
        };
        assert_eq!(vertices.len(), 258);
        assert_eq!(vertices[0].u, 0.0);
        assert_eq!(vertices[0].v, 0.0625);
        assert_eq!(vertices[1].u, 0.0625);
        assert_eq!(vertices[1].v, 0.0625);
        assert_eq!(vertices[1].rhw, 1.0);
        assert_eq!(vertices[0].diffuse, u32::MAX);

        manager.reset_pool();
        manager.clear_events();
        let type16 = spawn_velocity(
            &mut manager,
            16,
            Float3::new(0.0, 0.0, 0.0),
            Float3::new(0.0, 1.0, 0.0),
            1,
            0,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        manager.effects[type16].timer.set_current(29);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players_mut, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        let aperture_before = manager.effects[type16].aperture_or_scale;
        assert_eq!(aperture_before, 0.01);
        manager.effects[type16].timer.set_current(30);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players_mut, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_close(manager.effects[type16].aperture_or_scale, 0.011);
        manager.effects[type16].aperture_or_scale = 0.02;
        manager.effects[type16].draw_flag = 1;
        manager.draw_heads[0] = Some(type16);
        manager.events.clear();
        let player0_y = players_mut[0].position.y;
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        let EffectVertices::Flat(vertices) = &manager.effects[type16].vertices else {
            panic!("missing type16 vertices");
        };
        assert_close(vertices[0].pos.y, player0_y - 432.0);

        manager.reset_pool();
        manager.clear_events();
        let type34 = spawn_velocity(
            &mut manager,
            34,
            Float3::new(0.0, 0.0, 0.0),
            Float3::new(0.0, 1.0, 3.0),
            1,
            0,
            &gm,
            &players,
            &mut rng,
            &mut anm,
        );
        manager.effects[type34].timer.set_current(50);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players_mut, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        {
            let EffectVertices::Type34(vertices) = &manager.effects[type34].vertices else {
                panic!("missing type34 vertices");
            };
            assert_eq!(vertices.state00, 1);
            assert_eq!(vertices.width50, 64.0);
            assert_eq!(manager.effects[type34].timer.current, 1);
        }
        manager.events.clear();
        let expected_rng = rng;
        manager.effects[type34].timer.set_current(10);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players_mut, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        let mut expected_values_rng = expected_rng;
        let expected_values: Vec<f32> = (0..4 * 32)
            .map(|_| expected_values_rng.f32_signed_in_range(10.0))
            .collect();
        let EffectVertices::Type34(vertices) = &manager.effects[type34].vertices else {
            panic!("missing type34 vertices");
        };
        for layer in 0..4usize {
            for index in 0..32usize {
                assert_eq!(
                    vertices.jitter_ce8[layer][index],
                    expected_values[layer * 32 + index],
                    "layer {layer} index {index}"
                );
            }
        }
        manager.effects[type34].draw_flag = 1;
        manager.draw_heads[0] = Some(type34);
        manager.events.clear();
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        let fan_count = manager
            .events
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    EffectEvent::DrawTriangleFan {
                        vertex_count: 33,
                        ..
                    }
                )
            })
            .count();
        let line_count = manager
            .events
            .iter()
            .filter(|event| matches!(event, EffectEvent::DrawLineStrip { vertex_count: 32, .. }))
            .count();
        assert_eq!(fan_count, 1);
        assert_eq!(line_count, 4);
        assert!(manager.events.contains(&EffectEvent::FlushVertexBuffer { effect_index: type34 }));
    }

    #[test]
    fn fan_family_updates_and_remaining_draw_paths() {
        let gm = make_gm();
        let players_ref = make_players();
        let mut players = make_players();
        players[0].movement.movement_angle = FRAC_PI_2;
        players[0].position = Float3::new(7.0, 9.0, 0.0);
        let mut anm = effect_test_anm();
        let mut rng = Rng::new(11);
        let mut manager = EffectManager::new(0, 8, 2);
        let mut etamas = [EtamaController::new(0), EtamaController::new(1)];
        let inputs = PlayerFrameInputs::default();
        let mut rec = Recorder::new();

        let type17 = spawn_plain(&mut manager, 17, Float3::default(), 1, 0, &gm, &players_ref, &mut rng, &mut anm);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        let effect = &manager.effects[type17];
        assert_close(effect.aperture_or_scale, 0.052_359_88);
        assert_close(effect.position.x, 7.0);
        assert_close(effect.position.y, 9.0);
        let before_angle = wrap_add(effect.angle, 0.0);
        let target = wrap_add(FRAC_PI_2, PI);
        assert!(before_angle != target);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.events.last(),
            Some(&EffectEvent::DrawTriangleFan {
                effect_index: type17,
                vertex_offset: 0,
                vertex_count: 17,
            })
        );

        manager.reset_pool();
        manager.clear_events();
        let type30 = spawn_plain(&mut manager, 30, Float3::default(), 1, 0, &gm, &players_ref, &mut rng, &mut anm);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        let effect = &manager.effects[type30];
        assert_close(effect.angle, -FRAC_PI_2);
        assert_close(effect.aperture_or_scale, 0.031_415_93);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);

        manager.reset_pool();
        manager.clear_events();
        let type25 = spawn_plain(&mut manager, 25, Float3::default(), 1, 0, &gm, &players_ref, &mut rng, &mut anm);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        let effect = &manager.effects[type25];
        assert_close(effect.radius, 20.0);
        assert_close(effect.position.y, 9.0 - 30.0);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.events.last(),
            Some(&EffectEvent::DrawTriangleFan {
                effect_index: type25,
                vertex_offset: 0,
                vertex_count: 33,
            })
        );

        manager.reset_pool();
        manager.clear_events();
        let type26 = spawn_plain(&mut manager, 26, Float3::default(), 1, 0, &gm, &players_ref, &mut rng, &mut anm);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_close(manager.effects[type26].radius, 24.0);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.events.last(),
            Some(&EffectEvent::DrawTriangleFan {
                effect_index: type26,
                vertex_offset: 0,
                vertex_count: 33,
            })
        );

        manager.reset_pool();
        manager.clear_events();
        let type28 = spawn_plain(&mut manager, 28, Float3::default(), 1, 0, &gm, &players_ref, &mut rng, &mut anm);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_close(manager.effects[type28].radius, 24.0);
        assert_eq!(manager.effects[type28].angle, 0.0);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);

        manager.reset_pool();
        manager.clear_events();
        let type31 = spawn_plain(&mut manager, 31, Float3::default(), 1, 0, &gm, &players_ref, &mut rng, &mut anm);
        players[0].movement.velocity.x = -1.0;
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_close(manager.effects[type31].radius, 22.0);
        let angle_after_negative = manager.effects[type31].angle;
        assert!(angle_after_negative < -FRAC_PI_2);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.events.last(),
            Some(&EffectEvent::DrawTriangleFan {
                effect_index: type31,
                vertex_offset: 0,
                vertex_count: 12,
            })
        );
        let EffectVertices::Flat(vertices) = &manager.effects[type31].vertices else {
            panic!("missing type31 vertices");
        };
        assert_eq!(vertices[0].diffuse, 0x2060_0040);
        assert_eq!(vertices[1].diffuse, 0x7060_0040);
        assert_eq!(vertices[11].diffuse, 0x7060_0040);
        assert_close(vertices[11].pos.x, vertices[1].pos.x);
        assert_close(vertices[11].pos.y, vertices[1].pos.y);

        manager.reset_pool();
        manager.clear_events();
        let type32 = spawn_plain(&mut manager, 32, Float3::default(), 1, 0, &gm, &players_ref, &mut rng, &mut anm);
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_eq!(manager.effects[type32].draw_flag, 1);
        assert_close(manager.effects[type32].radius, 608.0);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert_eq!(
            manager.events.last(),
            Some(&EffectEvent::DrawTriangleFan {
                effect_index: type32,
                vertex_offset: 0,
                vertex_count: 33,
            })
        );
        manager.effects[type32].radius = 0.0;
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_eq!(manager.effects[type32].draw_flag, 0);
        manager.events.clear();
        manager.draw_heads[0] = Some(type32);
        manager.draw(&gm, PlayerRenderOrigin::default(), &anm, &mut rec);
        assert!(manager.events.is_empty());

        manager.reset_pool();
        manager.clear_events();
        let type35 = spawn_plain(&mut manager, 35, Float3::default(), 1, 0, &gm, &players_ref, &mut rng, &mut anm);
        assert_eq!(manager.effects[type35].update_callback, Some(EffectUpdateCallback::Type35));
        assert_eq!(
            update_mgr(&mut manager, &gm, &mut players, &mut etamas, &mut rng, &inputs, &mut anm, [0, 0]),
            1
        );
        assert_eq!(manager.effects[type35].active, 1);
        assert_eq!(manager.effects[type35].timer.current, 1);
    }
}
