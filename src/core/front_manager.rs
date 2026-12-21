//! Global gameplay front end (`FrontFactoryConstructView`): `front.anm`
//! border VMs, per-side panel line strips, enemy direction markers, BGM/stage
//! labels, result VMs and the `FrontMessage` dialogue presentation/input
//! runtime. Layout and script indices follow `FrontManager.cpp` and
//! `FrontSide.cpp` (`FrontMessageRuntimeView::Draw`).

use crate::core::anm_manager::AnmManager;
use crate::core::anmvm::{AnmVm, A};
use crate::core::ascii::{ASCII_ANM_SLOT, AsciiManager};
use crate::core::front_message::{
    FrontMessageEvent, FrontMessageHost, FrontMessageRuntime,
};
use crate::core::front_side::FRONT_ANM_SLOT;
use crate::core::game_manager::GameManagerState;
use crate::core::input::ReplayInputState;
use crate::core::player::PlayerState;
use crate::core::rng::Rng;
use crate::core::types::Float3;
use crate::formats::frontmsg::MessageFile;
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
                    out.push(FrontManagerEvent::InitializeResultBonus);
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
        let out = self.apply_message_events(events, anm, rng, Some(players));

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
                        ascii.add_string(Float3::new(x, y, 0.0), &format!("{value:7}"));
                        y += 16.0;
                    }
                    x -= 9.0;
                    if gm.stage_number == 8 {
                        ascii.add_string(
                            Float3::new(x, y, 0.0),
                            &format!("{:8}", self.result_values[5]),
                        );
                    }
                    y += 32.0;
                    ascii.add_string(
                        Float3::new(x, y, 0.0),
                        &format!("{:8}", self.result_values[6]),
                    );
                }
            }
        }

        rec.set_viewport(FULLSCREEN);
        if gm.is_game_mode2() {
            let text = format!(
                "{:02}:{:02}",
                gm.active_frames / 3600,
                (gm.active_frames / 60) % 60
            );
            ascii.add_string(Float3::new(297.0, 0.0, 0.0), &text);
        } else {
            let text = format!(
                "STAGE {} {:02}:{:02}",
                gm.stage_number + 1,
                gm.active_frames / 3600,
                (gm.active_frames / 60) % 60
            );
            ascii.add_string(Float3::new(260.0, 0.0, 0.0), &text);
        }
        anm.draw_no_rotation(&self.vm106b4, rec);
        anm.draw_no_rotation(&self.result_vms_eac[0], rec);
        anm.draw_no_rotation(&self.result_vms_eac[1], rec);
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
    use crate::core::front_message::FRONT_MESSAGE_OPCODE_END;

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
        manager.update(&input, &mut gm, &mut players, &mut anm, &mut rng, 1.0, 2);
        for vertex in &manager.panel_vertices[1] {
            assert_eq!(vertex.diffuse, 0xFFFF_FFFF);
        }
        assert_eq!(manager.panel_timers[1], 1);
        manager.update(&input, &mut gm, &mut players, &mut anm, &mut rng, 1.0, 2);
        for vertex in &manager.panel_vertices[1] {
            assert_eq!(vertex.diffuse, 0x80FF_0000);
        }
        manager.update(&input, &mut gm, &mut players, &mut anm, &mut rng, 1.0, 2);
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
}
