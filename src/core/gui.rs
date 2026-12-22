//! Global gameplay front end (`FrontFactoryConstructView`): `front.anm`
//! border VMs, per-side panel line strips, enemy direction markers, BGM/stage
//! labels, result VMs and the `FrontMessage` dialogue presentation/input
//! runtime. Layout and script indices follow `FrontManager.cpp` and
//! `FrontSide.cpp` (`FrontMessageRuntimeView::Draw`).

use crate::core::spriteengine::AnmManager;
use crate::core::sprite::{AnmVm, A};
use crate::core::ascii::{ASCII_ANM_SLOT, AsciiManager};
use crate::core::gui::message::{
    FrontMessageEvent, FrontMessageHost, FrontMessageRuntime,
};
use crate::core::gui::side::FRONT_ANM_SLOT;
use crate::core::gamemanager::{opponent_parameter_at, GameManagerState};
use crate::core::unsorted::input::ReplayInputState;
use crate::core::player::PlayerState;
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::Float3;
use crate::formats::cfg::GameConfig;
use crate::formats::frontmsg::MessageFile;
use crate::formats::score::ScoreData;
use crate::out::drawlist::{Blend, Rect, Recorder, FULLSCREEN, Vertex};

pub const FRONT_TEXT_ANM_SLOT: usize = 0;
pub const FRONT_OPTIONAL_ANM_SLOT: usize = 7;
pub const FRONT_PLAYER_ANM_SLOTS: [usize; 2] = [5, 6];
pub const FRONT_RESULT_SCRIPT_0: usize = 0x55;
pub const FRONT_RESULT_SCRIPT_1: usize = 0x56;
pub const FRONT_BGM_SCRIPT: usize = 87;
pub const FRONT_BGM_SPRITE_BASE: usize = 82;
pub const FRONT_STAGE_SPRITE_BASE: usize = 0x49;
pub const FRONT_TRANSITION_SCRIPT_0: usize = 60;
pub const FRONT_TRANSITION_SCRIPT_2: usize = 62;
pub const FRONT_RESULT_BONUS_SCRIPT_A: usize = 63;
pub const FRONT_RESULT_BONUS_SCRIPT_B: usize = 66;
pub const FRONT_PANEL_NORMAL_COLOR: u32 = 0x80FF_FFFF;
pub const FRONT_PANEL_FLASH_COLOR_MASK: u32 = 0x00FF_FFFF;
pub const FRONT_MESSAGE_BOX_TOP: f32 = 364.0;
pub const FRONT_MESSAGE_BOX_HALF_WIDTH: f32 = 256.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrontPanelVertex {
    pub pos: Float3,
    pub rhw: f32,
    pub diffuse: u32,
}

impl Default for FrontPanelVertex {
    fn default() -> Self {
        Self {
            pos: Float3::default(),
            rhw: 1.0,
            diffuse: FRONT_PANEL_NORMAL_COLOR,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum FrontManagerEvent {
    PlayMusic { music: i32 },
    StopMusic,
    FadeOutMusic { seconds: f32 },
    InitializeResultBonus,
    StartScreenFade {
        duration: i32,
        color: u32,
        countdown: i32,
    },
    LoadFrontSideScript67,
    SetSupervisorState { state: i32 },
    SetPendingStageLabel { label: i32 },
    PlaySound { id: i32, pan: i32 },
    ClearCardAttackTimer { side: usize },
    SetBackgroundTransition { side: usize, mode: i32, frames: i32 },
    StartShake {
        duration: i32,
        primary: i32,
        context: i32,
    },
    BeginAuxTransition,
    CleanupGameplayState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingTextDraw {
    vm_index: usize,
    text: Vec<u8>,
    color: u32,
    shadow: u32,
}

#[derive(Clone, Debug)]
pub struct FrontManager {
    pub front_vms: [AnmVm; 7],
    pub marker_vms: [AnmVm; 2],
    pub panel_vertices: [[FrontPanelVertex; 5]; 2],
    pub panel_colors: [u32; 2],
    pub panel_timers: [i32; 2],
    pub message: FrontMessageRuntime,
    pub message_vms: [AnmVm; 8],
    pub text_vms: [AnmVm; 2],
    pub intro_vm: AnmVm,
    pub message_host: FrontMessageHost,
    pub vm106b4: AnmVm,
    pub dynamic_sprite: i32,
    pub transition_vm_count: i32,
    pub transition_frame: i32,
    pub transition_side: i32,
    pub result_vms: [AnmVm; 8],
    pub result_values: [i32; 7],
    pub transition_started: bool,
    pub transition_state: i32,
    pub result_vms_eac: [AnmVm; 2],
    pending_text_draws: Vec<PendingTextDraw>,
}

impl Default for FrontManager {
    fn default() -> Self {
        Self::new()
    }
}

impl FrontManager {
    pub fn new() -> Self {
        let mut panel_vertices = [[FrontPanelVertex::default(); 5]; 2];
        let geometry = [
            [(15.0, 15.0), (15.0, 464.0), (304.0, 464.0), (304.0, 15.0), (15.0, 15.0)],
            [(335.0, 15.0), (335.0, 464.0), (624.0, 464.0), (624.0, 15.0), (335.0, 15.0)],
        ];
        for (side, points) in geometry.iter().enumerate() {
            for (vertex, &(x, y)) in panel_vertices[side].iter_mut().zip(points) {
                vertex.pos = Float3::new(x, y, 0.0);
                vertex.rhw = 1.0;
                vertex.diffuse = FRONT_PANEL_NORMAL_COLOR;
            }
        }
        Self {
            front_vms: std::array::from_fn(|_| AnmVm::default()),
            marker_vms: std::array::from_fn(|_| AnmVm::default()),
            panel_vertices,
            panel_colors: [0; 2],
            panel_timers: [0; 2],
            message: FrontMessageRuntime::default(),
            message_vms: std::array::from_fn(|_| AnmVm::default()),
            text_vms: std::array::from_fn(|_| AnmVm::default()),
            intro_vm: AnmVm::default(),
            message_host: FrontMessageHost::default(),
            vm106b4: AnmVm::default(),
            dynamic_sprite: -1,
            transition_vm_count: 0,
            transition_frame: 0,
            transition_side: 0,
            result_vms: std::array::from_fn(|_| AnmVm::default()),
            result_values: [0; 7],
            transition_started: false,
            transition_state: 0,
            result_vms_eac: std::array::from_fn(|_| AnmVm::default()),
            pending_text_draws: Vec::new(),
        }
    }

    /// `FrontAddedCallback`: bind `front.anm`, initialize the seven border
    /// VMs, ASCII enemy markers, result labels and the message runtime.
    pub fn added_callback(
        gm: &GameManagerState,
        primary_message: Option<MessageFile>,
        secondary_message: Option<MessageFile>,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) -> Self {
        let mut manager = Self::new();
        if anm.has_anm(FRONT_ANM_SLOT) {
            anm.execute_anm_idx_array(FRONT_ANM_SLOT, &mut manager.front_vms, 0, rng);
            if anm.has_anm(ASCII_ANM_SLOT) {
                let _ = anm.set_and_execute_script_idx(
                    ASCII_ANM_SLOT,
                    &mut manager.marker_vms[0],
                    0,
                    rng,
                );
                let _ = anm.set_and_execute_script_idx(
                    ASCII_ANM_SLOT,
                    &mut manager.marker_vms[1],
                    0,
                    rng,
                );
            }
            if !gm.is_game_mode2() {
                anm.execute_anm_idx_array(
                    FRONT_ANM_SLOT,
                    &mut manager.result_vms_eac[0..1],
                    FRONT_RESULT_SCRIPT_0,
                    rng,
                );
                anm.execute_anm_idx_array(
                    FRONT_ANM_SLOT,
                    &mut manager.result_vms_eac[1..2],
                    FRONT_RESULT_SCRIPT_1,
                    rng,
                );
                anm.set_sprite(
                    FRONT_ANM_SLOT,
                    &mut manager.result_vms_eac[1],
                    gm.stage_number + FRONT_STAGE_SPRITE_BASE as i32,
                );
            }
        }
        for marker in &mut manager.marker_vms {
            marker.color1[A] = 0;
        }
        let has_messages = primary_message.is_some() || secondary_message.is_some();
        manager
            .message
            .set_message_files_opt(primary_message, secondary_message);
        if has_messages {
            manager.initialize_message_runtime(gm, anm, rng);
        }
        manager
    }

    pub fn is_blocked(&self) -> bool {
        self.message.current_index >= 0 || self.message.current_index == -2
    }

    pub fn transition_block_flag(&self) -> bool {
        self.transition_state != 0
    }

    fn initialize_text_vms(&mut self, anm: &mut AnmManager, rng: &mut Rng) {
        let size = self.message.glyph_size.clamp(1, 255) as u8;
        for (index, vm) in self.text_vms.iter_mut().enumerate() {
            let _ = anm.set_and_execute_script_idx(FRONT_TEXT_ANM_SLOT, vm, index, rng);
            vm.font_width = size;
            vm.font_height = size;
        }
        self.pending_text_draws.clear();
    }

    /// `FrontFactoryConstructView::InitializeMessageRuntime`.
    pub fn initialize_message_runtime(
        &mut self,
        gm: &GameManagerState,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) {
        let message_index = if gm.rank_min == 0 {
            i32::from(gm.selected_entry.field06)
        } else {
            201
        };
        self.message.setup(message_index, 0);
        self.initialize_text_vms(anm, rng);
        let events = std::mem::take(&mut self.message.events);
        let _ = self.apply_message_events(events, anm, rng, None);
        self.transition_vm_count = 0;
        self.transition_frame = 0;
        self.transition_side = 0;
        self.transition_state = 0;
        self.transition_started = false;
    }

    pub fn set_panel_flash(&mut self, side: usize, timer: i32, color: u32) {
        if let (Some(timer_slot), Some(color_slot)) = (
            self.panel_timers.get_mut(side),
            self.panel_colors.get_mut(side),
        ) {
            *timer_slot = timer;
            *color_slot = color;
        }
    }

    /// `FrontFactoryConstructView::SetSideEnemyIndicatorPosition`.
    pub fn set_side_enemy_indicator_position(
        &mut self,
        side: usize,
        enemy_position: Option<Float3>,
        player_x: f32,
        gm: &GameManagerState,
        origin_x: u32,
    ) {
        let Some(marker) = self.marker_vms.get_mut(side) else {
            return;
        };
        let Some(enemy) = enemy_position else {
            marker.color1[A] = 0;
            return;
        };
        if enemy.x < -112.0 || enemy.x > 112.0 {
            marker.color1[A] = 0;
            return;
        }
        let distance = (player_x - enemy.x).abs();
        marker.color1[A] = if distance < 64.0 {
            (distance as u8).wrapping_mul(3).wrapping_add(64)
        } else {
            255
        };
        marker.pos.x = gm.transform_popup_x(origin_x, enemy.x);
        marker.pos.y = 472.0;
        marker.pos.z = 0.0;
    }

    fn player_slot_for_message_vm(vm_index: i32) -> usize {
        match vm_index {
            0 | 1 => FRONT_PLAYER_ANM_SLOTS[0],
            2 | 3 => FRONT_PLAYER_ANM_SLOTS[1],
            _ => FRONT_OPTIONAL_ANM_SLOT,
        }
    }

    fn apply_message_events(
        &mut self,
        events: Vec<FrontMessageEvent>,
        anm: &mut AnmManager,
        rng: &mut Rng,
        players: Option<&mut [PlayerState; 2]>,
    ) -> Vec<FrontManagerEvent> {
        let mut players = players;
        let mut out = Vec::new();
        let glyph_size = self.message.glyph_size.clamp(1, 255) as u8;
        for event in events {
            match event {
                FrontMessageEvent::DrawBlankTextLine {
                    vm_index,
                    color,
                    shadow,
                } => {
                    let index = usize::try_from(vm_index).unwrap_or(0).min(1);
                    self.pending_text_draws.push(PendingTextDraw {
                        vm_index: index,
                        text: vec![b' '],
                        color,
                        shadow,
                    });
                    if let Some(vm) = self.text_vms.get_mut(index) {
                        vm.font_width = glyph_size;
                        vm.font_height = glyph_size;
                    }
                }
                FrontMessageEvent::DrawTextLine {
                    vm_index,
                    script,
                    color,
                    shadow,
                    font_size,
                    text,
                    ..
                } => {
                    let index = usize::try_from(vm_index).unwrap_or(0).min(1);
                    if let Some(vm) = self.text_vms.get_mut(index) {
                        let size = font_size.clamp(1, 255) as u8;
                        if script >= 0 {
                            let _ = anm.set_and_execute_script_idx(
                                FRONT_TEXT_ANM_SLOT,
                                vm,
                                script as usize,
                                rng,
                            );
                        } else {
                            vm.script_index = -1;
                            vm.ip = None;
                        }
                        vm.font_width = size;
                        vm.font_height = size;
                    }
                    self.pending_text_draws.push(PendingTextDraw {
                        vm_index: index,
                        text,
                        color,
                        shadow,
                    });
                }
                FrontMessageEvent::SetPortraitInterrupt { vm_index, interrupt } => {
                    if let Ok(index) = usize::try_from(vm_index)
                        && let Some(vm) = self.message_vms.get_mut(index)
                    {
                        vm.pending_interrupt = interrupt;
                    }
                }
                FrontMessageEvent::SetPortraitSprite { vm_index, sprite } => {
                    if let Ok(index) = usize::try_from(vm_index)
                        && let Some(vm) = self.message_vms.get_mut(index)
                    {
                        let slot = Self::player_slot_for_message_vm(vm_index);
                        anm.set_sprite(slot, vm, sprite);
                    }
                }
                FrontMessageEvent::SetPortraitScript { vm_index, script } => {
                    if let Ok(index) = usize::try_from(vm_index)
                        && let Some(vm) = self.message_vms.get_mut(index)
                    {
                        let slot = Self::player_slot_for_message_vm(vm_index);
                        if script >= 0 {
                            let _ = anm.set_and_execute_script_idx(
                                slot,
                                vm,
                                script as usize,
                                rng,
                            );
                        } else {
                            vm.script_index = -1;
                            vm.ip = None;
                        }
                    }
                }
                FrontMessageEvent::ShowIntroGraphic { script } => {
                    if script >= 0 {
                        let _ = anm.set_and_execute_script_idx(
                            FRONT_PLAYER_ANM_SLOTS[1],
                            &mut self.intro_vm,
                            script as usize,
                            rng,
                        );
                    }
                }
                FrontMessageEvent::SetPlayerUpdateState { side } => {
                    if let Some(players) = players.as_deref_mut()
                        && let Ok(index) = usize::try_from(side)
                        && let Some(player) = players.get_mut(index)
                    {
                        player.set_update_state(1);
                        player.timer303c8.set_current(0);
                    }
                }
                FrontMessageEvent::PlayMusic { music } => {
                    out.push(FrontManagerEvent::PlayMusic { music });
                }
                FrontMessageEvent::StopMusic => out.push(FrontManagerEvent::StopMusic),
                FrontMessageEvent::FadeOutMusic { seconds } => {
                    out.push(FrontManagerEvent::FadeOutMusic { seconds });
                }
                FrontMessageEvent::InitializeResultBonus => {
                    // Handled directly by the enclosing FrontCalcCallback
                    // so result VMs execute in the same frame.
                }
                FrontMessageEvent::StartScreenFade {
                    duration,
                    color,
                    countdown,
                } => out.push(FrontManagerEvent::StartScreenFade {
                    duration,
                    color,
                    countdown,
                }),
                FrontMessageEvent::LoadFrontSideScript67 => {
                    out.push(FrontManagerEvent::LoadFrontSideScript67);
                }
                FrontMessageEvent::SetSupervisorState { state } => {
                    out.push(FrontManagerEvent::SetSupervisorState { state });
                }
                FrontMessageEvent::SetPendingStageLabel { label } => {
                    out.push(FrontManagerEvent::SetPendingStageLabel { label });
                }
            }
        }
        out
    }

    fn execute_result_vm(
        &mut self,
        index: usize,
        script: i32,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) {
        if let Some(vm) = self.result_vms.get_mut(index)
            && anm.has_anm(FRONT_ANM_SLOT)
        {
            anm.execute_anm_idx_array(
                FRONT_ANM_SLOT,
                std::slice::from_mut(vm),
                script as usize,
                rng,
            );
        }
    }

    /// `FrontFactoryConstructView::SelectOpponentSide`.
    pub fn select_opponent_side(
        &mut self,
        side_index: i32,
        gm: &mut GameManagerState,
        anm: &mut AnmManager,
        rng: &mut Rng,
    ) {
        self.transition_state = 1;
        gm.runtime_values[0] = gm.runtime_values[0].wrapping_add(1);
        gm.rank_min = gm.runtime_values[0];
        let side = if side_index == 1 { 1usize } else { 0usize };
        let side_count = gm.runtime_values[2 + side].wrapping_add(1);
        gm.runtime_values[2 + side] = side_count;
        if side_count >= gm.runtime_values[1] {
            for (index, script) in [60, 61, 62].into_iter().enumerate() {
                self.execute_result_vm(index, script, anm, rng);
            }
            self.result_vms[1].pos2.x = -999.0;
            self.result_vms[2].pos2.x = -999.0;
            self.result_vms[1].pos.x = -999.0;
            self.result_vms[2].pos.x = -999.0;
            if let Some(vm) = self.result_vms.get_mut(1 + side) {
                anm.set_sprite(FRONT_ANM_SLOT, vm, 44);
            }
            if let Some(vm) = self.result_vms.get_mut(2 - side) {
                anm.set_sprite(FRONT_ANM_SLOT, vm, 45);
            }
        }
        self.transition_side = side_index;
        self.transition_vm_count = 1;
        self.transition_frame = 0;
        self.transition_started = false;
    }

    /// `FrontFactoryConstructView::InitializeResultBonus`.
    #[allow(clippy::too_many_arguments)]
    pub fn initialize_result_bonus(
        &mut self,
        gm: &mut GameManagerState,
        players: &mut [PlayerState; 2],
        anm: &mut AnmManager,
        rng: &mut Rng,
        score: &mut ScoreData,
        config: &GameConfig,
    ) {
        self.execute_result_vm(3, FRONT_RESULT_BONUS_SCRIPT_A as i32, anm, rng);
        self.execute_result_vm(6, FRONT_RESULT_BONUS_SCRIPT_B as i32, anm, rng);
        let side = if self.transition_side == 1 { 1usize } else { 0usize };
        self.transition_frame = 0;
        self.transition_vm_count = 2;

        let (state84, max_state, state8c, state90, state94) = {
            let player = &players[side];
            (
                player.header.state84,
                player.owner_state.max_state,
                player.header.state8c,
                player.header.state90,
                player.header.state94,
            )
        };
        self.result_values[0] = 100_000i32.wrapping_mul(state84);
        self.result_values[1] = if max_state < 1000 {
            10_000i32.wrapping_mul(max_state)
        } else {
            9_999_990
        };
        self.result_values[2] = if state8c > 66 {
            9_999_990
        } else {
            150_000i32.wrapping_mul(state8c)
        };
        self.result_values[3] = if state90 > 33 {
            9_999_990
        } else {
            300_000i32.wrapping_mul(state90)
        };
        self.result_values[4] = if state94 > 33 {
            9_999_990
        } else {
            300_000i32.wrapping_mul(state94)
        };
        if gm.stage_number == 8 {
            let value = gm.sides[side].runtime.value00;
            self.result_values[5] = if value >= 10.0 {
                99_999_990
            } else {
                (value as i32).wrapping_mul(10_000_000)
            };
        } else {
            self.result_values[5] = 0;
        }
        let mut total = self.result_values[2];
        total = total.wrapping_add(self.result_values[5]);
        total = total.wrapping_add(self.result_values[3]);
        total = total.wrapping_add(self.result_values[4]);
        total = total.wrapping_add(self.result_values[1]);
        total = total.wrapping_add(self.result_values[0]);
        self.result_values[6] = total;

        if (gm.is_game_mode0() || gm.is_game_mode1()) && side == 0 {
            score
                .play_stats
                .set_character_unlocked0(gm.sides[1].character_id);
            if gm.stage_number == 8 {
                self.execute_result_vm(4, 64, anm, rng);
                gm.sides[0].runtime.phase = 9999;
            }
            if config.value_ac > 0 && gm.is_game_mode0() {
                self.execute_result_vm(5, 65, anm, rng);
                self.result_values[6] = 0;
            }
        }
        gm.sides[side].add_score(self.result_values[6]);
    }

    /// `FrontCalcCallback`, `FrontMessageRuntimeView::Update` and the message
    /// VM script pass.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        shared_input: &ReplayInputState,
        gm: &mut GameManagerState,
        players: &mut [PlayerState; 2],
        anm: &mut AnmManager,
        rng: &mut Rng,
        speed: f32,
        bgm_id: i32,
        score: &mut ScoreData,
        config: &GameConfig,
    ) -> Vec<FrontManagerEvent> {
        for vm in &mut self.front_vms {
            if vm.script_index >= 0 {
                anm.execute_script_with_timing(vm, rng, speed, 0);
            }
        }
        for vm in &mut self.result_vms_eac {
            if vm.script_index >= 0 {
                anm.execute_script_with_timing(vm, rng, speed, 0);
            }
        }
        if self.vm106b4.script_index >= 0 {
            anm.execute_script_with_timing(&mut self.vm106b4, rng, speed, 0);
        }
        if bgm_id != self.dynamic_sprite {
            self.dynamic_sprite = bgm_id;
            if bgm_id >= 0 && anm.has_anm(FRONT_ANM_SLOT) {
                anm.execute_anm_idx_array(
                    FRONT_ANM_SLOT,
                    std::slice::from_mut(&mut self.vm106b4),
                    FRONT_BGM_SCRIPT,
                    rng,
                );
                anm.set_sprite(
                    FRONT_ANM_SLOT,
                    &mut self.vm106b4,
                    bgm_id.wrapping_add(FRONT_BGM_SPRITE_BASE as i32),
                );
            }
        }

        for side in 0..2 {
            if self.panel_timers[side] > 0 {
                let diffuse = if self.panel_timers[side] & 1 != 0 {
                    self.panel_colors[side]
                } else {
                    0xFFFF_FFFF
                };
                for vertex in &mut self.panel_vertices[side] {
                    vertex.diffuse = diffuse;
                }
                self.panel_timers[side] = self.panel_timers[side].wrapping_sub(1);
            } else {
                for vertex in &mut self.panel_vertices[side] {
                    vertex.diffuse = FRONT_PANEL_NORMAL_COLOR;
                }
            }
        }

        self.message_host.side_table_303f0 = [
            players[0].table_values[0],
            players[1].table_values[0],
        ];
        self.message_host.side_table_303f8 = [
            players[0].table_values[2],
            players[1].table_values[2],
        ];
        self.message_host.side_table_303fc = [
            players[0].table_values[3],
            players[1].table_values[3],
        ];
        self.message.events.clear();
        let result = self
            .message
            .update(shared_input, gm, &self.message_host, speed);
        let events = std::mem::take(&mut self.message.events);
        let initialize_bonus = events
            .iter()
            .any(|event| matches!(event, FrontMessageEvent::InitializeResultBonus));
        let mut out = self.apply_message_events(events, anm, rng, Some(players));
        if initialize_bonus {
            self.initialize_result_bonus(gm, players, anm, rng, score, config);
        }

        if result != -1 {
            for index in [0usize, 2, 1, 3, 4, 6, 5, 7] {
                if let Some(vm) = self.message_vms.get_mut(index)
                    && vm.script_index >= 0
                {
                    anm.execute_script_with_timing(vm, rng, speed, 0);
                }
            }
            for vm in &mut self.text_vms {
                if vm.script_index >= 0 {
                    anm.execute_script_with_timing(vm, rng, speed, 0);
                }
            }
            if self.intro_vm.script_index >= 0 {
                anm.execute_script_with_timing(&mut self.intro_vm, rng, speed, 0);
            }
        } else {
            self.pending_text_draws.clear();
        }

        if self.transition_vm_count != 0 {
            for index in 0..3 {
                if let Some(vm) = self.result_vms.get_mut(index)
                    && vm.script_index >= 0
                {
                    anm.execute_script_with_timing(vm, rng, speed, 0);
                }
            }
            if self.transition_vm_count >= 2 {
                for index in 3..7 {
                    if let Some(vm) = self.result_vms.get_mut(index)
                        && vm.script_index >= 0
                    {
                        anm.execute_script_with_timing(vm, rng, speed, 0);
                    }
                }
                if self.message.current_index < 0 {
                    if gm.is_game_mode0() || gm.is_game_mode1() {
                        if self.transition_side == 0 {
                            if gm.stage_number >= 8 {
                                let state = if gm.is_replay_neutral() { 1 } else { 9 };
                                out.push(FrontManagerEvent::SetSupervisorState { state });
                            } else {
                                out.push(FrontManagerEvent::SetSupervisorState { state: 3 });
                            }
                        } else {
                            gm.menu_state_97c8_active = 1;
                        }
                    } else {
                        gm.menu_state_a7a8_active = 1;
                    }
                }
            } else {
                let frame = self.transition_frame;
                if frame == 0 {
                    let side = if self.transition_side == 1 { 1u32 } else { 0 };
                    let target_bit = (1u32 << (1 - side)) << 11;
                    gm.flags ^= (gm.flags ^ target_bit) & 0x1800;
                    let opposite = if self.transition_side == 0 { 1 } else { 0 };
                    out.push(FrontManagerEvent::ClearCardAttackTimer { side: opposite });
                    let point = Float3::new(0.0, 224.0, 0.0);
                    for player in players.iter_mut() {
                        player.create_circle_type1(point, 500.0, 0.0, 30000, 0);
                        player.create_circle_type4(point, 500.0, 0.0, 200, 30000, 0);
                        player.reset_owner_state(gm);
                    }
                } else if frame == 30 {
                    out.push(FrontManagerEvent::PlaySound { id: 49, pan: 0 });
                    let side = if self.transition_side == 1 { 1usize } else { 0 };
                    out.push(FrontManagerEvent::SetBackgroundTransition {
                        side: 1 - side,
                        mode: 1,
                        frames: 30,
                    });
                    out.push(FrontManagerEvent::StartShake {
                        duration: 60,
                        primary: 16,
                        context: (1 - side) as i32,
                    });
                    out.push(FrontManagerEvent::StartShake {
                        duration: 60,
                        primary: 4,
                        context: side as i32,
                    });
                } else if frame == 60 {
                    if !gm.is_game_mode2() {
                        if self.transition_side != 0
                            && gm.sides[0].runtime.value00 > 0.0
                        {
                            gm.sides[0].runtime.value00 -= 1.0;
                            gm.sides[0].runtime.result_transition += 1.0;
                            self.transition_started = true;
                        } else if self.transition_side == 0 {
                            let index = i32::from(gm.selected_entry.field08);
                            self.message.setup(index, 0);
                        } else {
                            let index = i32::from(gm.selected_entry.field0a);
                            self.message.setup(index, 0);
                        }
                    } else if gm.runtime_values[2] >= gm.runtime_values[1]
                        || gm.runtime_values[3] >= gm.runtime_values[1]
                    {
                        let other = if self.transition_side == 0 { 1 } else { 0 };
                        let opponent_character = gm.sides[other].character_id;
                        self.message.setup_random_for_side(
                            self.transition_side,
                            opponent_character,
                            rng,
                        );
                    } else {
                        self.transition_started = true;
                    }
                } else if self.transition_started && frame == 160 {
                    out.push(FrontManagerEvent::BeginAuxTransition);
                } else if self.transition_started && frame == 190 {
                    out.push(FrontManagerEvent::CleanupGameplayState);
                    if gm.is_game_mode0() || gm.is_game_mode1() {
                        let mode_value = gm.runtime_values[0];
                        if mode_value >= 4 && gm.flags & 0x4000 != 0 {
                            let index = 45i32
                                .wrapping_mul(gm.difficulty)
                                .wrapping_add(5i32.wrapping_mul(gm.stage_number))
                                .wrapping_add(4);
                            gm.sides[1].selected_parameter =
                                opponent_parameter_at(index);
                        } else {
                            let index = 45i32
                                .wrapping_mul(gm.difficulty)
                                .wrapping_add(5i32.wrapping_mul(gm.stage_number))
                                .wrapping_add(mode_value)
                                .wrapping_add(1);
                            gm.sides[1].selected_parameter =
                                opponent_parameter_at(index);
                        }
                    }
                }
            }
            self.transition_frame = self.transition_frame.wrapping_add(1);
        }
        out
    }

    fn draw_panel_strip(vertices: &[FrontPanelVertex; 5], rec: &mut Recorder) {
        for pair in vertices.windows(2) {
            let Some(a) = pair.first() else { continue };
            let Some(b) = pair.get(1) else { continue };
            let (x, y, w, h) = if a.pos.y == b.pos.y {
                (
                    a.pos.x.min(b.pos.x),
                    a.pos.y,
                    (b.pos.x - a.pos.x).abs().max(1.0),
                    1.0,
                )
            } else {
                (
                    a.pos.x,
                    a.pos.y.min(b.pos.y),
                    1.0,
                    (b.pos.y - a.pos.y).abs().max(1.0),
                )
            };
            let color = [
                ((a.diffuse >> 16) & 0xFF) as u8,
                ((a.diffuse >> 8) & 0xFF) as u8,
                (a.diffuse & 0xFF) as u8,
                ((a.diffuse >> 24) & 0xFF) as u8,
            ];
            rec.rect(x, y, w, h, color);
        }
    }

    fn draw_message(&mut self, anm: &AnmManager, rec: &mut Recorder) {
        if self.message.current_index < 0 {
            return;
        }
        for draw in self.pending_text_draws.drain(..) {
            if let Some(vm) = self.text_vms.get_mut(draw.vm_index) {
                anm.draw_text_left(vm, draw.color, draw.shadow, &draw.text, rec);
            }
        }
        let order = match self.message.color_index {
            0 | 1 => [6usize, 7, 4, 5, 0, 1],
            2 => [6, 7, 0, 1, 4, 5],
            _ => [4, 5, 0, 1, 6, 7],
        };
        for index in order {
            if let Some(vm) = self.message_vms.get(index) {
                anm.draw_no_rotation(vm, rec);
            }
        }
        if let Some(vm) = self.message_vms.get(2) {
            anm.draw_no_rotation_flipped_x(vm, rec);
        }
        if let Some(vm) = self.message_vms.get(3) {
            anm.draw_no_rotation_flipped_x(vm, rec);
        }
        let height = if self.message.secondary_timer.current < 40 {
            self.message.secondary_timer.current as f32 * 1.5
        } else {
            60.0
        };
        if height > 0.0 && self.message.text_box_visible != 0 {
            let bottom = FRONT_MESSAGE_BOX_TOP + height;
            let left = 64.0f32;
            let right = left + FRONT_MESSAGE_BOX_HALF_WIDTH * 2.0;
            let top_color = [0, 0, 0, 0xD0];
            let bottom_color = [0, 0, 0, 0x90];
            let vertices = [
                Vertex::screen(left, FRONT_MESSAGE_BOX_TOP, 0.0, [0.0, 0.0], top_color),
                Vertex::screen(right, FRONT_MESSAGE_BOX_TOP, 0.0, [0.0, 0.0], top_color),
                Vertex::screen(right, bottom, 0.0, [0.0, 0.0], bottom_color),
                Vertex::screen(left, bottom, 0.0, [0.0, 0.0], bottom_color),
            ];
            anm.flush_vertex_buffer(rec);
            rec.fan(Blend::Alpha, &vertices);
        }
        for vm in &self.text_vms {
            anm.draw_no_rotation(vm, rec);
        }
        anm.draw_no_rotation(&self.intro_vm, rec);
    }

    /// `FrontDrawCallback`: top border VMs, enemy markers, panel strips,
    /// message runtime, transition/result VMs, timer/stage ASCII and BGM/stage
    /// labels. Expects the caller to have reset the ASCII queue for the frame.
    pub fn draw(
        &mut self,
        gm: &GameManagerState,
        _players: &[PlayerState; 2],
        anm: &AnmManager,
        ascii: &mut AsciiManager,
        rec: &mut Recorder,
    ) {
        rec.set_viewport(FULLSCREEN);
        for vm in &self.front_vms {
            anm.draw_no_rotation(vm, rec);
        }
        for vm in &self.marker_vms {
            anm.draw_no_rotation(vm, rec);
        }
        anm.flush_vertex_buffer(rec);
        for vertices in &self.panel_vertices {
            Self::draw_panel_strip(vertices, rec);
        }
        self.draw_message(anm, rec);

        if self.transition_vm_count != 0 {
            rec.set_viewport(FULLSCREEN);
            anm.draw_no_rotation(&self.result_vms[0], rec);
            rec.set_viewport(Rect::new(16.0, 16.0, 288.0, 448.0));
            self.result_vms[1].pos.x = gm.transform_popup_x(16, self.result_vms[1].pos2.x);
            self.result_vms[1].pos.y = gm.transform_popup_y(16, self.result_vms[1].pos2.y);
            anm.draw_no_rotation(&self.result_vms[1], rec);
            rec.set_viewport(Rect::new(336.0, 16.0, 288.0, 448.0));
            self.result_vms[2].pos.x = gm.transform_popup_x(336, self.result_vms[2].pos2.x);
            self.result_vms[2].pos.y = gm.transform_popup_y(16, self.result_vms[2].pos2.y);
            anm.draw_no_rotation(&self.result_vms[2], rec);
            if self.transition_vm_count >= 2 {
                let origin_x = if self.transition_side == 0 { 16 } else { 336 };
                rec.set_viewport(Rect::new(origin_x as f32, 16.0, 288.0, 448.0));
                let side_specific = if self.transition_side == 0 {
                    [3usize, 4, 5, 6]
                } else {
                    [3, 6, 0, 0]
                };
                for (count, &index) in side_specific.iter().enumerate() {
                    if self.transition_side == 1 && count >= 2 {
                        break;
                    }
                    if let Some(vm) = self.result_vms.get_mut(index) {
                        vm.pos.x = gm.transform_popup_x(origin_x, vm.pos2.x);
                        vm.pos.y = gm.transform_popup_y(16, vm.pos2.y);
                        anm.draw_no_rotation(vm, rec);
                    }
                }
                if self.transition_frame > 20 {
                    let mut x = if self.transition_side == 0 { 224.0 } else { 544.0 };
                    let mut y = 226.0;
                    for value in self.result_values.iter().take(5) {
                        ascii.add_format_text(Float3::new(x, y, 0.0), format_args!("{value:7}"));
                        y += 16.0;
                    }
                    x -= 9.0;
                    if gm.stage_number == 8 {
                        ascii.add_format_text(
                            Float3::new(x, y, 0.0),
                            format_args!("{:8}", self.result_values[5]),
                        );
                    }
                    y += 32.0;
                    ascii.add_format_text(
                        Float3::new(x, y, 0.0),
                        format_args!("{:8}", self.result_values[6]),
                    );
                }
            }
        }

        rec.set_viewport(FULLSCREEN);
        if gm.is_game_mode2() {
            ascii.add_format_text(
                Float3::new(297.0, 0.0, 0.0),
                format_args!(
                    "{:02}:{:02}",
                    gm.active_frames / 3600,
                    (gm.active_frames / 60) % 60
                ),
            );
        } else {
            ascii.add_format_text(
                Float3::new(260.0, 0.0, 0.0),
                format_args!(
                    "STAGE {} {:02}:{:02}",
                    gm.stage_number + 1,
                    gm.active_frames / 3600,
                    (gm.active_frames / 60) % 60
                ),
            );
        }
        anm.draw_no_rotation(&self.vm106b4, rec);
        anm.draw_no_rotation(&self.result_vms_eac[0], rec);
        anm.draw_no_rotation(&self.result_vms_eac[1], rec);
        anm.flush_vertex_buffer(rec);
    }
}

impl FrontMessageRuntime {
    pub fn set_message_files_opt(
        &mut self,
        primary: Option<MessageFile>,
        secondary: Option<MessageFile>,
    ) {
        self.primary = primary.map(std::sync::Arc::new);
        self.secondary = secondary.map(std::sync::Arc::new);
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::core::gui::message::FRONT_MESSAGE_OPCODE_END;

    fn minimal_message_file(index: usize) -> MessageFile {
        let mut script = Vec::new();
        script.extend_from_slice(&0u16.to_le_bytes());
        script.push(FRONT_MESSAGE_OPCODE_END);
        script.push(0);
        let count = index + 1;
        let mut data = Vec::new();
        data.extend_from_slice(&(count as i32).to_le_bytes());
        for i in 0..count {
            if i == index {
                data.extend_from_slice(&((4 + count * 8) as u32).to_le_bytes());
                data.extend_from_slice(&256i32.to_le_bytes());
            } else {
                data.extend_from_slice(&0u32.to_le_bytes());
                data.extend_from_slice(&0i32.to_le_bytes());
            }
        }
        data.extend_from_slice(&script);
        MessageFile::parse(data).expect("message")
    }

    #[test]
    fn added_callback_binds_panel_markers_and_starts_message_runtime() {
        let mut gm = GameManagerState::default();
        gm.stage_number = 2;
        gm.selected_entry.field06 = 5;
        let mut anm = AnmManager::new();
        let mut rng = Rng::new(3);
        let manager = FrontManager::added_callback(
            &gm,
            Some(minimal_message_file(5)),
            None,
            &mut anm,
            &mut rng,
        );
        assert!(manager.is_blocked());
        assert_eq!(manager.message.current_index, 5);
        assert_eq!(manager.panel_vertices[0][0].pos.x, 15.0);
        assert_eq!(manager.panel_vertices[1][2].pos.x, 624.0);
        assert_eq!(manager.panel_vertices[0][0].diffuse, FRONT_PANEL_NORMAL_COLOR);
        assert_eq!(manager.marker_vms[0].color1[A], 0);
    }

    #[test]
    fn empty_manager_adds_stage_label_and_formats_match_timer() {
        let mut gm = GameManagerState::default();
        gm.active_frames = 60;
        let players = [PlayerState::new(0, 0, 0), PlayerState::new(1, 0, 0)];
        let anm = AnmManager::new();
        let mut ascii = AsciiManager::new();
        let mut rec = Recorder::new();
        let mut manager = FrontManager::new();
        manager.draw(&gm, &players, &anm, &mut ascii, &mut rec);
        assert_eq!(ascii.strings.len(), 1);
        assert_eq!(ascii.strings[0].text, b"STAGE 1 00:01");
        ascii.reset_strings();
        gm.game_mode = 2;
        gm.active_frames = 7261;
        manager.draw(&gm, &players, &anm, &mut ascii, &mut rec);
        assert_eq!(ascii.strings.len(), 1);
        assert_eq!(ascii.strings[0].text, b"02:01");
    }

    #[test]
    fn panel_flash_and_enemy_indicator_match_native_rules() {
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut manager = FrontManager::new();
        manager.set_side_enemy_indicator_position(
            0,
            Some(Float3::new(24.0, 10.0, 0.0)),
            24.0,
            &gm,
            16,
        );
        assert_eq!(manager.marker_vms[0].pos.x, 184.0);
        assert_eq!(manager.marker_vms[0].pos.y, 472.0);
        assert_eq!(manager.marker_vms[0].color1[A], 64);
        manager.set_side_enemy_indicator_position(
            0,
            Some(Float3::new(100.0, 0.0, 0.0)),
            0.0,
            &gm,
            16,
        );
        assert_eq!(manager.marker_vms[0].color1[A], 255);
        manager.set_side_enemy_indicator_position(
            0,
            Some(Float3::new(100.0, 0.0, 0.0)),
            0.0,
            &gm,
            16,
        );
        assert_eq!(manager.marker_vms[0].color1[A], 255);
        manager.set_side_enemy_indicator_position(
            0,
            Some(Float3::new(113.0, 0.0, 0.0)),
            0.0,
            &gm,
            16,
        );
        assert_eq!(manager.marker_vms[0].color1[A], 0);

        manager.set_panel_flash(1, 2, 0x80FF_0000);
        let mut anm = AnmManager::new();
        let mut rng = Rng::new(1);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        let mut players = [PlayerState::new(0, 0, 0), PlayerState::new(1, 0, 0)];
        let input = ReplayInputState::default();
        let mut score = ScoreData::default();
        let config = GameConfig::initialize();
        manager.update(
            &input,
            &mut gm,
            &mut players,
            &mut anm,
            &mut rng,
            1.0,
            2,
            &mut score,
            &config,
        );
        for vertex in &manager.panel_vertices[1] {
            assert_eq!(vertex.diffuse, 0xFFFF_FFFF);
        }
        assert_eq!(manager.panel_timers[1], 1);
        manager.update(
            &input,
            &mut gm,
            &mut players,
            &mut anm,
            &mut rng,
            1.0,
            2,
            &mut score,
            &config,
        );
        for vertex in &manager.panel_vertices[1] {
            assert_eq!(vertex.diffuse, 0x80FF_0000);
        }
        manager.update(
            &input,
            &mut gm,
            &mut players,
            &mut anm,
            &mut rng,
            1.0,
            2,
            &mut score,
            &config,
        );
        for vertex in &manager.panel_vertices[1] {
            assert_eq!(vertex.diffuse, FRONT_PANEL_NORMAL_COLOR);
        }
        assert_eq!(manager.panel_timers[1], 0);
    }

    #[test]
    fn intro_message_blocks_and_emits_text_and_player_events() {
        let mut script = Vec::new();
        let push = |script: &mut Vec<u8>, time: u16, opcode: u8, args: &[u8]| {
            script.extend_from_slice(&time.to_le_bytes());
            script.push(opcode);
            script.push(args.len() as u8);
            script.extend_from_slice(args);
        };
        push(&mut script, 0, 0x18, &[]);
        push(&mut script, 0, 0x0F, &[0; 12]);
        push(&mut script, 0, 0x17, &[0, 0, 0, 0]);
        push(&mut script, 0, 0x10, &[0, 0, 0, 0]);
        push(&mut script, 0, 0x4, &[2, 0, 0, 0]);
        push(&mut script, 0, 0x19, &[]);
        push(&mut script, 2, 0x0, &[]);
        let mut data = Vec::new();
        data.extend_from_slice(&5i32.to_le_bytes());
        for i in 0..5 {
            if i == 0 {
                data.extend_from_slice(&((4 + 5 * 8) as u32).to_le_bytes());
                data.extend_from_slice(&256i32.to_le_bytes());
            } else {
                data.extend_from_slice(&0u32.to_le_bytes());
                data.extend_from_slice(&0i32.to_le_bytes());
            }
        }
        data.extend_from_slice(&script);
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        gm.selected_entry.field06 = 0;
        let mut anm = AnmManager::new();
        let mut rng = Rng::new(3);
        let manager_file = MessageFile::parse(data).expect("msg");
        let mut manager = FrontManager::added_callback(
            &gm,
            Some(manager_file),
            None,
            &mut anm,
            &mut rng,
        );
        let mut players = [PlayerState::new(0, 0, 0), PlayerState::new(1, 0, 0)];
        players[0].set_update_state(5);
        let input = ReplayInputState::default();
        let mut score = ScoreData::default();
        let config = GameConfig::initialize();
        let mut saw_script67 = false;
        let mut frames = 0;
        while manager.is_blocked() && frames < 10 {
            let events = manager.update(
                &input,
                &mut gm,
                &mut players,
                &mut anm,
                &mut rng,
                1.0,
                2,
                &mut score,
                &config,
            );
            if events
                .iter()
                .any(|event| matches!(event, FrontManagerEvent::LoadFrontSideScript67))
            {
                saw_script67 = true;
            }
            if frames == 0 {
                assert_eq!(players[0].get_update_state(), 1);
                assert_eq!(players[0].timer303c8.current, 0);
                assert_eq!(manager.message.glyph_size, 24);
                let mut rec = Recorder::new();
                manager.draw(&gm, &players, &anm, &mut AsciiManager::new(), &mut rec);
            }
            frames += 1;
        }
        assert!(saw_script67);
        assert!(!manager.is_blocked());
    }

    #[test]
    fn select_opponent_side_advances_match_wins_and_initializes_result_vms() {
        let mut manager = FrontManager::new();
        let mut gm = GameManagerState::default();
        gm.runtime_values = [1, 2, 0, 0];
        let mut anm = AnmManager::new();
        let mut rng = Rng::new(4);
        manager.select_opponent_side(1, &mut gm, &mut anm, &mut rng);
        assert_eq!(gm.runtime_values[0], 2);
        assert_eq!(gm.rank_min, 2);
        assert_eq!(gm.runtime_values[3], 1);
        assert_eq!(manager.transition_state, 1);
        assert_eq!(manager.transition_side, 1);
        assert_eq!(manager.transition_vm_count, 1);
        assert_eq!(manager.transition_frame, 0);
        assert!(!manager.transition_started);
        assert_eq!(manager.result_vms[1].pos2.x, 0.0);

        manager.select_opponent_side(1, &mut gm, &mut anm, &mut rng);
        assert_eq!(gm.runtime_values[3], 2);
        assert_eq!(manager.result_vms[1].pos2.x, -999.0);
        assert_eq!(manager.result_vms[2].pos2.x, -999.0);
        assert_eq!(manager.result_vms[1].pos.x, -999.0);
        assert_eq!(manager.result_vms[2].pos.x, -999.0);
    }

    #[test]
    fn initialize_result_bonus_computes_values_unlocks_and_adds_score() {
        let mut manager = FrontManager::new();
        manager.transition_side = 0;
        let mut gm = GameManagerState::default();
        gm.game_mode = 0;
        gm.difficulty = 1;
        gm.stage_number = 8;
        gm.sides[0].runtime.value00 = 3.5;
        gm.sides[1].character_id = 6;
        let mut players = [PlayerState::new(0, 0, 0), PlayerState::new(1, 0, 0)];
        players[0].header.state84 = 3;
        players[0].owner_state.max_state = 4;
        players[0].header.state8c = 2;
        players[0].header.state90 = 1;
        players[0].header.state94 = 2;
        let mut anm = AnmManager::new();
        let mut rng = Rng::new(5);
        let mut score = ScoreData::default();
        let mut config = GameConfig::initialize();
        config.value_ac = 0;
        manager.initialize_result_bonus(
            &mut gm,
            &mut players,
            &mut anm,
            &mut rng,
            &mut score,
            &config,
        );
        assert_eq!(manager.transition_vm_count, 2);
        assert_eq!(manager.transition_frame, 0);
        assert_eq!(
            manager.result_values,
            [
                300_000,
                40_000,
                300_000,
                300_000,
                600_000,
                30_000_000,
                31_540_000
            ]
        );
        assert!(score.play_stats.character_unlocked[0][6] != 0);
        assert_eq!(gm.sides[0].runtime.phase, 9999);
        assert_eq!(gm.sides[0].runtime.score, 3_154_000);

        let mut no_bonus = FrontManager::new();
        no_bonus.transition_side = 0;
        let mut gm2 = GameManagerState::default();
        gm2.game_mode = 0;
        gm2.difficulty = 1;
        gm2.stage_number = 8;
        gm2.sides[0].runtime.value00 = 3.5;
        let mut score2 = ScoreData::default();
        let mut config2 = GameConfig::initialize();
        config2.value_ac = 1;
        no_bonus.initialize_result_bonus(
            &mut gm2,
            &mut players,
            &mut anm,
            &mut rng,
            &mut score2,
            &config2,
        );
        assert_eq!(no_bonus.result_values[6], 0);
        assert_eq!(gm2.sides[0].runtime.score, 0);
    }

    #[test]
    fn transition_frames_emit_shakes_aux_cleanup_and_parameter() {
        let mut manager = FrontManager::new();
        manager.transition_vm_count = 1;
        manager.transition_side = 1;
        let mut gm = GameManagerState::default();
        gm.game_mode = 0;
        gm.difficulty = 1;
        gm.stage_number = 0;
        gm.runtime_values = [0, 1, 0, 0];
        gm.sides[0].runtime.value00 = 1.5;
        gm.sides[1].runtime.result_transition = 0.0;
        let mut players = [PlayerState::new(0, 0, 0), PlayerState::new(1, 0, 0)];
        let mut anm = AnmManager::new();
        let mut rng = Rng::new(6);
        for player in &mut players {
            player.initialize_added_state(&mut gm, &mut rng);
        }
        players[0].owner_state.max_value = 100;
        let input = ReplayInputState::default();
        let mut score = ScoreData::default();
        let config = GameConfig::initialize();
        gm.sides[0].runtime.score = 0;
        gm.sides[0].runtime.value00 = 1.5;
        gm.sides[1].runtime.result_transition = 0.0;
        let mut saw_frame0 = false;
        let mut saw_frame30 = false;
        let mut saw_frame160 = false;
        let mut saw_frame190 = false;
        for _ in 0..191 {
            let events = manager.update(
                &input,
                &mut gm,
                &mut players,
                &mut anm,
                &mut rng,
                1.0,
                2,
                &mut score,
                &config,
            );
            match manager.transition_frame.wrapping_sub(1) {
                0 => {
                    assert!(events.contains(&FrontManagerEvent::ClearCardAttackTimer {
                        side: 0
                    }));
                    assert_eq!(gm.flags & 0x1800, 0x800);
                    assert_eq!(gm.sides[0].runtime.score, 10);
                    assert!(players[0].active_regions.len() >= 2);
                    saw_frame0 = true;
                }
                30 => {
                    assert!(events.contains(&FrontManagerEvent::PlaySound {
                        id: 49,
                        pan: 0
                    }));
                    assert!(events.contains(&FrontManagerEvent::SetBackgroundTransition {
                        side: 0,
                        mode: 1,
                        frames: 30
                    }));
                    assert!(events.contains(&FrontManagerEvent::StartShake {
                        duration: 60,
                        primary: 16,
                        context: 0
                    }));
                    assert!(events.contains(&FrontManagerEvent::StartShake {
                        duration: 60,
                        primary: 4,
                        context: 1
                    }));
                    saw_frame30 = true;
                }
                60 => {
                    assert!((gm.sides[0].runtime.value00 - 0.5).abs() < f32::EPSILON);
                    assert_eq!(gm.sides[0].runtime.result_transition, 1.0);
                    assert!(manager.transition_started);
                }
                160 => {
                    assert!(events.contains(&FrontManagerEvent::BeginAuxTransition));
                    saw_frame160 = true;
                }
                190 => {
                    assert!(events.contains(&FrontManagerEvent::CleanupGameplayState));
                    assert_eq!(
                        gm.sides[1].selected_parameter,
                        opponent_parameter_at(46)
                    );
                    saw_frame190 = true;
                }
                _ => {}
            }
        }
        assert!(saw_frame0 && saw_frame30 && saw_frame160 && saw_frame190);
    }
}

pub mod message;
pub mod side;
