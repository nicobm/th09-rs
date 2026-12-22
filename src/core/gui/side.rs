//! Per-side gameplay HUD (`GuiSide::AddedCallback`, script/state methods,
//! `OnUpdate` and `OnDraw`). All sprite scripts and layout come from
//! `front.anm` slot 10; the two auxiliary overlay VMs use the side's player
//! ANM slot (side + 5), matching the native `aux.sideAnm` handoff.

use crate::core::spriteengine::SpriteEngine;
use crate::core::sprite::{Sprite, F_DRAW_ENABLED, B, G, R};
use crate::core::gamemanager::GameManager;
use crate::core::gamemanager::gameplay::{PLAYFIELD_H, PLAYFIELD_W};
use crate::core::player::{PlayerRenderOrigin, PlayerState};
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::{D3dColor, Float3};
use crate::out::drawlist::{Blend, Recorder, Vertex};

pub const FRONT_ANM_SLOT: usize = 10;
pub const FRONT_SIDE_ANM_OFFSET: usize = 5;
pub const FRONT_STATUS_COUNT: usize = 11;
pub const FRONT_STOCK_COUNT: usize = 5;
pub const FRONT_GAUGE_COUNT: usize = 7;
pub const FRONT_SCORE_COUNT: usize = 10;
pub const FRONT_METER_COUNT: usize = 4;
pub const FRONT_MARKER_COUNT: usize = 3;
pub const FRONT_STATE_COUNT: usize = 2;
pub const FRONT_TIMING_COUNT: usize = 6;
pub const FRONT_RANK_COUNT: usize = 7;
pub const FRONT_COUNTER_COUNT: usize = 5;

#[derive(Clone, Debug)]
pub struct GuiSide {
    pub side_index: usize,
    pub status_vms: [Sprite; FRONT_STATUS_COUNT],
    pub stock_vms: [Sprite; FRONT_STOCK_COUNT],
    pub gauge_vms: [Sprite; FRONT_GAUGE_COUNT],
    pub vm3cbc: Sprite,
    pub score_vms: [Sprite; FRONT_SCORE_COUNT],
    pub vm59c8: Sprite,
    pub meter_vms: [Sprite; FRONT_METER_COUNT],
    pub marker_vms: [Sprite; FRONT_MARKER_COUNT],
    pub state_vms: [Sprite; FRONT_STATE_COUNT],
    pub vm7430: Sprite,
    pub timing_vms: [Sprite; FRONT_TIMING_COUNT],
    pub rank_vms: [Sprite; FRONT_RANK_COUNT],
    pub counter_vms: [Sprite; FRONT_COUNTER_COUNT],
    pub aux_vms: [Sprite; 2],
    pub transition_state: i32,
    pub aux_transition: i32,
    pub transition_timer: i32,
    pub update_timer: i32,
}

impl GuiSide {
    pub fn new(side_index: usize) -> Self {
        Self {
            side_index,
            status_vms: std::array::from_fn(|_| Sprite::default()),
            stock_vms: std::array::from_fn(|_| Sprite::default()),
            gauge_vms: std::array::from_fn(|_| Sprite::default()),
            vm3cbc: Sprite::default(),
            score_vms: std::array::from_fn(|_| Sprite::default()),
            vm59c8: Sprite::default(),
            meter_vms: std::array::from_fn(|_| Sprite::default()),
            marker_vms: std::array::from_fn(|_| Sprite::default()),
            state_vms: std::array::from_fn(|_| Sprite::default()),
            vm7430: Sprite::default(),
            timing_vms: std::array::from_fn(|_| Sprite::default()),
            rank_vms: std::array::from_fn(|_| Sprite::default()),
            counter_vms: std::array::from_fn(|_| Sprite::default()),
            aux_vms: std::array::from_fn(|_| Sprite::default()),
            transition_state: 0,
            aux_transition: 0,
            transition_timer: 0,
            update_timer: 0,
        }
    }

    /// `GuiSide::AddedCallback`: bind `front.anm` slot 10 and initialize
    /// every HUD VM group from its native script range.
    pub fn added_callback(
        side_index: usize,
        game_mode2: bool,
        anm: &mut SpriteEngine,
        rng: &mut Rng,
    ) -> Self {
        let mut front = Self::new(side_index);
        if !anm.has_anm(FRONT_ANM_SLOT) {
            return front;
        }
        anm.execute_anm_idx_array(FRONT_ANM_SLOT, &mut front.status_vms, 7, rng);
        for vm in &mut front.status_vms {
            vm.pos2 = vm.pos;
        }
        anm.execute_anm_idx_array(FRONT_ANM_SLOT, &mut front.stock_vms, 35, rng);
        anm.execute_anm_idx_array(FRONT_ANM_SLOT, &mut front.gauge_vms, 52, rng);
        anm.execute_anm_idx_array(FRONT_ANM_SLOT, &mut front.score_vms, 20, rng);
        anm.execute_anm_idx_array(
            FRONT_ANM_SLOT,
            std::slice::from_mut(&mut front.vm3cbc),
            59,
            rng,
        );
        if !game_mode2 {
            anm.execute_anm_idx_array(FRONT_ANM_SLOT, &mut front.rank_vms, 40, rng);
        }
        anm.execute_anm_idx_array(FRONT_ANM_SLOT, &mut front.counter_vms, 47, rng);
        front.update_timer = 0;
        front
    }

    fn run_single(anm: &mut SpriteEngine, vm: &mut Sprite, script: i32, rng: &mut Rng) {
        if script >= 0 {
            anm.execute_anm_idx_array(
                FRONT_ANM_SLOT,
                std::slice::from_mut(vm),
                script as usize,
                rng,
            );
        }
    }

    fn run_array(
        anm: &mut SpriteEngine,
        vms: &mut [Sprite],
        rng: &mut Rng,
        speed: f32,
    ) {
        for vm in vms {
            if vm.script_index >= 0 {
                anm.execute_script_with_timing(vm, rng, speed, 0);
            }
        }
    }

    pub fn load_script67(&mut self, anm: &mut SpriteEngine, rng: &mut Rng) {
        Self::run_single(anm, &mut self.vm59c8, 67, rng);
    }

    pub fn reset_transition_state(&mut self) {
        self.update_timer = 0;
        if self.aux_transition != 0 {
            self.aux_transition = 2;
            self.transition_timer = 30;
        }
    }

    pub fn begin_aux_transition(&mut self) {
        self.aux_transition = 1;
    }

    pub fn activate_meter_vms(&mut self, anm: &mut SpriteEngine, rng: &mut Rng) {
        Self::run_single(anm, &mut self.meter_vms[0], 68, rng);
        Self::run_single(anm, &mut self.meter_vms[1], 69, rng);
        Self::run_single(anm, &mut self.meter_vms[2], 70, rng);
        Self::run_single(anm, &mut self.meter_vms[3], 71, rng);
        self.transition_state = 1;
    }

    pub fn deactivate_meter_vms(&mut self) {
        for vm in &mut self.meter_vms {
            vm.set_interrupt(1);
        }
        self.transition_state = 0;
    }

    pub fn update_meter_hundreds(
        &mut self,
        level: i32,
        anm: &mut SpriteEngine,
        rng: &mut Rng,
    ) -> bool {
        Self::run_single(anm, &mut self.marker_vms[0], 72, rng);
        Self::run_single(anm, &mut self.marker_vms[1], 73, rng);
        Self::run_single(anm, &mut self.marker_vms[2], 74, rng);
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.marker_vms[2],
            level.wrapping_add(53),
        )
    }

    pub fn clear_state(&mut self, value: i32, anm: &mut SpriteEngine, rng: &mut Rng) {
        Self::run_single(anm, &mut self.state_vms[0], 75, rng);
        Self::run_single(
            anm,
            &mut self.state_vms[1],
            value.wrapping_add(76),
            rng,
        );
    }

    pub fn reset_pattern_timing(&mut self, anm: &mut SpriteEngine, rng: &mut Rng) {
        Self::run_single(anm, &mut self.vm7430, 78, rng);
    }

    pub fn set_pattern_timing(
        &mut self,
        frames: i32,
        anm: &mut SpriteEngine,
        rng: &mut Rng,
    ) -> bool {
        for (index, vm) in self.timing_vms.iter_mut().enumerate() {
            Self::run_single(anm, vm, 79 + index as i32, rng);
        }
        self.set_timing_digits(frames, anm)
    }

    pub fn set_timing_digits(&mut self, frames: i32, anm: &mut SpriteEngine) -> bool {
        if frames < 0 {
            for vm in &mut self.timing_vms {
                *vm = Sprite::default();
            }
            return false;
        }
        let mut minutes = frames / 60;
        let seconds = frames % 60;
        let saved_minutes = minutes;
        let hundreds = minutes / 100;
        if hundreds == 0 {
            self.timing_vms[0] = Sprite::default();
            minutes = saved_minutes;
        } else {
            anm.set_sprite(FRONT_ANM_SLOT, &mut self.timing_vms[0], hundreds + 53);
        }
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.timing_vms[1],
            minutes / 10 % 10 + 53,
        );
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.timing_vms[2],
            minutes % 10 + 53,
        );
        let scaled_seconds = 100 * seconds;
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.timing_vms[4],
            scaled_seconds / 60 / 10 + 53,
        );
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.timing_vms[5],
            scaled_seconds / 60 % 10 + 53,
        )
    }

    /// `SpellCardEvent::ExecuteFrontAuxScript`: bind an auxiliary overlay VM
    /// to the side player's ANM file (slot side + 5).
    pub fn execute_aux_script(
        &mut self,
        vm_index: usize,
        script: i32,
        anm: &mut SpriteEngine,
        rng: &mut Rng,
    ) {
        if script < 0 {
            return;
        }
        let slot = FRONT_SIDE_ANM_OFFSET + self.side_index;
        if !anm.has_anm(slot) {
            return;
        }
        if let Some(vm) = self.aux_vms.get_mut(vm_index) {
            anm.execute_anm_idx_array(slot, std::slice::from_mut(vm), script as usize, rng);
        }
    }

    fn set_draw_enabled(vm: &mut Sprite, enabled: bool) {
        if enabled {
            vm.flags |= F_DRAW_ENABLED;
        } else {
            vm.flags &= !F_DRAW_ENABLED;
        }
    }

    fn set_rgb(vm: &mut Sprite, r: u8, g: u8, b: u8) {
        vm.color1[R] = r;
        vm.color1[G] = g;
        vm.color1[B] = b;
    }

    fn set_d3d_color(vm: &mut Sprite, color: u32) {
        vm.color1 = D3dColor(color).to_bgra();
    }

    /// `GuiSide::OnUpdate`.
    pub fn on_update(
        &mut self,
        gm: &GameManager,
        player: &PlayerState,
        anm: &mut SpriteEngine,
        rng: &mut Rng,
        speed: f32,
    ) {
        Self::run_array(anm, &mut self.status_vms, rng, speed);

        let value = player.owner_state.state.clamp(0, 999);
        if value >= 100 {
            anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[2], value / 100 + 8);
            Self::set_draw_enabled(&mut self.status_vms[2], true);
        } else {
            Self::set_draw_enabled(&mut self.status_vms[2], false);
        }
        if value >= 10 {
            anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[3], value / 10 % 10 + 8);
            Self::set_draw_enabled(&mut self.status_vms[3], true);
        } else {
            Self::set_draw_enabled(&mut self.status_vms[3], false);
        }
        anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[4], value % 10 + 8);

        let pulse = player.owner_state.timer20.current;
        if pulse > 0 && pulse < 20 {
            let color = if pulse & 1 != 0 {
                (0xFF, 0x00, 0x00)
            } else {
                (0xFF, 0xFF, 0xFF)
            };
            for vm in self.status_vms.iter_mut().skip(1).take(4) {
                Self::set_rgb(vm, color.0, color.1, color.2);
            }
        } else {
            for vm in self.status_vms.iter_mut().skip(1).take(4) {
                Self::set_rgb(vm, 0xD0, 0x80, 0x80);
            }
        }

        let score = player.owner_state.max_value;
        let mut remaining = score % 100_000;
        anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[5], score / 100_000 + 8);
        anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[6], remaining / 10_000 + 8);
        remaining %= 10_000;
        anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[7], remaining / 1_000 + 8);
        remaining %= 1_000;
        anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[8], remaining / 100 + 8);
        remaining %= 100;
        anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[9], remaining / 10 + 8);
        anm.set_sprite(FRONT_ANM_SLOT, &mut self.status_vms[10], remaining % 10 + 8);

        let side = &gm.sides[self.side_index];
        let mut wide_value = side.runtime.value04 as i32;
        if wide_value >= 100_000_000 {
            anm.set_sprite(
                FRONT_ANM_SLOT,
                &mut self.score_vms[0],
                wide_value / 100_000_000 + 8,
            );
            wide_value %= 100_000_000;
            Self::set_draw_enabled(&mut self.score_vms[0], true);
        } else {
            Self::set_draw_enabled(&mut self.score_vms[0], false);
        }
        for (index, divisor) in [10_000_000, 1_000_000, 100_000, 10_000, 1_000, 100, 10]
            .into_iter()
            .enumerate()
        {
            anm.set_sprite(
                FRONT_ANM_SLOT,
                &mut self.score_vms[index + 1],
                wide_value / divisor + 8,
            );
            wide_value %= divisor;
        }
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.score_vms[9],
            i32::from(side.runtime.value14).wrapping_add(8),
        );
        Self::run_array(anm, &mut self.score_vms, rng, speed);

        let mut stock = player.header.state84;
        for vm in &mut self.stock_vms {
            Self::run_array(anm, std::slice::from_mut(vm), rng, speed);
            let shown = if stock >= 2 { 2 } else { stock };
            anm.set_sprite(FRONT_ANM_SLOT, vm, shown + 35);
            stock = stock.wrapping_sub(2);
            if stock < 0 {
                stock = 0;
            }
        }

        Self::run_array(anm, &mut self.gauge_vms, rng, speed);
        self.gauge_vms[0].scale.x = player.scalar30388 * 0.0025;
        self.gauge_vms[1].scale.x = player.scalar30384 * 0.0025;
        let meter0_color = if player.scalar30384 >= 400.0 {
            if self.update_timer % 2 != 0 {
                0xFFFF_FFFF
            } else {
                0xFFFF_0000
            }
        } else if player.scalar30384 >= 300.0 {
            if self.update_timer % 2 != 0 {
                0xFFF0_F000
            } else {
                0xFFF0_F0C0
            }
        } else if player.scalar30384 >= 200.0 {
            if self.update_timer % 2 != 0 {
                0xFFF0_F000
            } else {
                0xFFC0_C0C0
            }
        } else if player.scalar30384 >= 100.0 {
            if self.update_timer % 2 != 0 {
                0xFFF0_F080
            } else {
                0xFFC0_C0C0
            }
        } else {
            0xFFC0_C0C0
        };
        Self::set_d3d_color(&mut self.gauge_vms[1], meter0_color);
        let meter1_color = if player.scalar30388 >= 400.0 {
            0xFFC0_8080
        } else if player.scalar30388 >= 300.0 {
            0xFFB0_8080
        } else if player.scalar30388 >= 200.0 {
            0xFFA0_8080
        } else {
            0xFF80_8080
        };
        Self::set_d3d_color(&mut self.gauge_vms[0], meter1_color);

        let gauge_value = player.header.state7c;
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.gauge_vms[3],
            gauge_value / 10 + 8,
        );
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.gauge_vms[4],
            gauge_value % 10 + 8,
        );
        let gauge_value = player.header.state80;
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.gauge_vms[5],
            gauge_value / 10 + 8,
        );
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.gauge_vms[6],
            gauge_value % 10 + 8,
        );

        Self::run_array(anm, &mut self.aux_vms, rng, speed);
        self.vm3cbc.scale.x = player.owner_state.timer14.current as f32 * (1.0 / 105.0);
        if self.vm3cbc.script_index >= 0 {
            anm.execute_script_with_timing(&mut self.vm3cbc, rng, speed, 0);
        }
        if self.vm59c8.script_index >= 0 {
            anm.execute_script_with_timing(&mut self.vm59c8, rng, speed, 0);
        }
        if self.meter_vms[0].script_index >= 0 {
            anm.execute_script_with_timing(&mut self.meter_vms[0], rng, speed, 0);
        }
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.meter_vms[1],
            player.scalar30384 as i32 / 100 + 53,
        );
        if self.meter_vms[1].script_index >= 0 {
            anm.execute_script_with_timing(&mut self.meter_vms[1], rng, speed, 0);
        }
        anm.set_sprite(
            FRONT_ANM_SLOT,
            &mut self.meter_vms[2],
            player.scalar30388 as i32 / 100 + 53,
        );
        if self.meter_vms[2].script_index >= 0 {
            anm.execute_script_with_timing(&mut self.meter_vms[2], rng, speed, 0);
        }
        if self.meter_vms[3].script_index >= 0 {
            anm.execute_script_with_timing(&mut self.meter_vms[3], rng, speed, 0);
        }
        Self::run_array(anm, &mut self.marker_vms, rng, speed);
        Self::run_array(anm, &mut self.state_vms, rng, speed);
        Self::run_array(anm, &mut self.timing_vms, rng, speed);
        if self.vm7430.script_index >= 0 {
            anm.execute_script_with_timing(&mut self.vm7430, rng, speed, 0);
        }

        if !gm.is_game_mode2() {
            let rank_count = side.runtime.value00 as i32;
            for (index, vm) in self.rank_vms.iter_mut().enumerate() {
                Self::set_draw_enabled(vm, index < rank_count.max(0) as usize);
            }
            Self::run_array(anm, &mut self.rank_vms, rng, speed);
        }

        let marker_count = gm
            .runtime_values
            .get(2 + self.side_index)
            .copied()
            .unwrap_or(0)
            .clamp(0, 5) as usize;
        for (index, vm) in self.counter_vms.iter_mut().enumerate() {
            Self::set_draw_enabled(vm, index < marker_count);
        }
        Self::run_array(anm, &mut self.counter_vms, rng, speed);

        if self.aux_transition == 1 {
            self.transition_timer = self.transition_timer.wrapping_add(1);
        } else if self.aux_transition == 2 {
            self.transition_timer = self.transition_timer.wrapping_sub(1);
            if self.transition_timer <= 0 {
                self.aux_transition = 0;
            }
        }
        self.update_timer = self.update_timer.wrapping_add(1);
    }

    fn place_popup(vm: &mut Sprite, gm: &GameManager, origin: PlayerRenderOrigin) {
        vm.pos.x = gm.transform_popup_x(origin.x, vm.pos2.x);
        vm.pos.y = gm.transform_popup_y(origin.y, vm.pos2.y);
        vm.pos.z = 0.0;
    }

    fn place_on_player(
        vm: &mut Sprite,
        player: &PlayerState,
        gm: &GameManager,
        origin: PlayerRenderOrigin,
    ) {
        vm.pos.x = gm.transform_popup_x(origin.x, player.position.x + vm.pos2.x);
        vm.pos.y = gm.transform_popup_y(origin.y, player.position.y + vm.pos2.y);
    }

    /// `GuiSide::OnDraw`.
    pub fn on_draw(
        &mut self,
        gm: &GameManager,
        player: &PlayerState,
        anm: &SpriteEngine,
        origin: PlayerRenderOrigin,
        rec: &mut Recorder,
    ) {
        for vm in &mut self.status_vms {
            Self::place_popup(vm, gm, origin);
            anm.draw_2d(vm, rec);
        }
        for vm in &mut self.stock_vms {
            Self::place_popup(vm, gm, origin);
            anm.draw_2d(vm, rec);
        }
        for vm in &mut self.gauge_vms {
            Self::place_popup(vm, gm, origin);
            anm.draw_2d(vm, rec);
        }
        for vm in &mut self.aux_vms {
            Self::place_popup(vm, gm, origin);
            anm.draw_no_rotation(vm, rec);
        }
        Self::place_popup(&mut self.vm3cbc, gm, origin);
        anm.draw_no_rotation(&self.vm3cbc, rec);
        for vm in &mut self.score_vms {
            Self::place_popup(vm, gm, origin);
            anm.draw_no_rotation(vm, rec);
        }
        Self::place_popup(&mut self.vm59c8, gm, origin);
        anm.draw_no_rotation(&self.vm59c8, rec);
        for vm in &mut self.meter_vms {
            Self::place_on_player(vm, player, gm, origin);
            anm.draw_no_rotation(vm, rec);
        }
        for vm in &mut self.marker_vms {
            Self::place_on_player(vm, player, gm, origin);
            if self.transition_state != 0 {
                vm.pos.y -= 24.0;
            }
            anm.draw_no_rotation(vm, rec);
        }
        for vm in &mut self.timing_vms {
            Self::place_on_player(vm, player, gm, origin);
            anm.draw_no_rotation(vm, rec);
        }
        for vm in &mut self.state_vms {
            Self::place_on_player(vm, player, gm, origin);
            anm.draw_no_rotation(vm, rec);
        }
        Self::place_on_player(&mut self.vm7430, player, gm, origin);
        anm.draw_no_rotation(&self.vm7430, rec);
        for vm in &mut self.rank_vms {
            Self::place_popup(vm, gm, origin);
            anm.draw_no_rotation(vm, rec);
        }
        for vm in &mut self.counter_vms {
            Self::place_popup(vm, gm, origin);
            anm.draw_2d(vm, rec);
        }

        if self.aux_transition != 0 {
            anm.flush_vertex_buffer(rec);
            self.draw_aux_transition(gm, origin, rec);
        }
    }

    fn draw_aux_transition(
        &self,
        gm: &GameManager,
        origin: PlayerRenderOrigin,
        rec: &mut Recorder,
    ) {
        let transition_time = (self.transition_timer as f32).min(30.0) * 14.933_333;
        let direction = if self.aux_transition == 1 { 1.0 } else { -1.0 };
        let edge_x = direction * -144.0;
        let mut draw_triangle = |a: Float3, b: Float3, c: Float3| {
            let vertices = [a, b, c].map(|p| {
                Vertex::screen(
                    gm.transform_popup_x(origin.x, p.x),
                    gm.transform_popup_y(origin.y, p.y),
                    0.0,
                    [0.0, 0.0],
                    [0, 0, 0, 255],
                )
            });
            rec.fan(Blend::Alpha, &vertices);
        };
        let low_x = direction * 144.0;
        let edge_top = Float3::new(edge_x, 0.0, 0.0);
        let edge_low = Float3::new(edge_x, transition_time, 0.0);
        draw_triangle(edge_top, Float3::new(low_x, 0.0, 0.0), edge_low);
        let bottom_start = 448.0 - self.transition_timer as f32 * 14.933_333;
        let edge_bottom = Float3::new(edge_x, 448.0, 0.0);
        draw_triangle(
            edge_bottom,
            Float3::new(low_x, 448.0, 0.0),
            Float3::new(low_x, bottom_start, 0.0),
        );
        let tip_x = self.transition_timer as f32 * 9.6 - 144.0;
        if self.aux_transition == 1 {
            draw_triangle(
                Float3::new(-144.0, 0.0, 0.0),
                Float3::new(-144.0, 448.0, 0.0),
                Float3::new(tip_x, 448.0, 0.0),
            );
            let tip_x = 144.0 - self.transition_timer as f32 * 9.6;
            draw_triangle(
                Float3::new(144.0, 448.0, 0.0),
                Float3::new(144.0, 0.0, 0.0),
                Float3::new(tip_x, 0.0, 0.0),
            );
        } else {
            draw_triangle(
                Float3::new(-144.0, 448.0, 0.0),
                Float3::new(-144.0, 0.0, 0.0),
                Float3::new(tip_x, 0.0, 0.0),
            );
            let tip_x = 144.0 - self.transition_timer as f32 * 9.6;
            draw_triangle(
                Float3::new(144.0, 0.0, 0.0),
                Float3::new(144.0, 448.0, 0.0),
                Float3::new(tip_x, 448.0, 0.0),
            );
        }
        let _ = (PLAYFIELD_W, PLAYFIELD_H);
    }
}

impl Default for GuiSide {
    fn default() -> Self {
        Self::new(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn added_callback_without_front_anm_leaves_reset_hud_state() {
        let mut anm = SpriteEngine::new();
        let mut rng = Rng::new(1);
        let front = GuiSide::added_callback(1, false, &mut anm, &mut rng);
        assert_eq!(front.side_index, 1);
        assert_eq!(front.update_timer, 0);
        assert_eq!(front.transition_state, 0);
        assert_eq!(front.aux_transition, 0);
        assert!(front.status_vms.iter().all(|vm| vm.script_index < 0));
        assert!(front.aux_vms.iter().all(|vm| vm.script_index < 0));
    }

    #[test]
    fn transition_helpers_and_negative_timing_digits_match_native_state() {
        let mut front = GuiSide::new(0);
        front.aux_transition = 1;
        front.transition_timer = 12;
        front.update_timer = 34;
        front.reset_transition_state();
        assert_eq!(front.update_timer, 0);
        assert_eq!(front.aux_transition, 2);
        assert_eq!(front.transition_timer, 30);

        front.aux_transition = 0;
        front.begin_aux_transition();
        assert_eq!(front.aux_transition, 1);

        front.timing_vms[0].flags = F_DRAW_ENABLED;
        front.timing_vms[3].scale.x = 2.0;
        let mut anm = SpriteEngine::new();
        assert!(!front.set_timing_digits(-1, &mut anm));
        assert!(front.timing_vms.iter().all(|vm| vm.flags == 0));
        assert_eq!(front.timing_vms[3].scale.x, 1.0);
    }

    #[test]
    fn update_applies_live_ledger_gauges_and_side_marker_counts() {
        let mut gm = GameManager::default();
        gm.initialize_coordinate_bounds();
        gm.sides[0].runtime.value00 = 3.5;
        gm.runtime_values[2] = 2;
        let mut player = PlayerState::new(0, 0, 0);
        player.owner_state.state = 123;
        player.owner_state.max_value = 654_321;
        player.header.state84 = 5;
        player.header.state7c = 42;
        player.header.state80 = 37;
        player.scalar30384 = 250.0;
        player.scalar30388 = 320.0;
        let mut front = GuiSide::new(0);
        let mut anm = SpriteEngine::new();
        let mut rng = Rng::new(3);
        front.on_update(&gm, &player, &mut anm, &mut rng, 1.0);
        assert_eq!(front.update_timer, 1);
        assert!(front.status_vms[2].flags & F_DRAW_ENABLED != 0);
        assert!(front.status_vms[3].flags & F_DRAW_ENABLED != 0);
        assert!((front.gauge_vms[0].scale.x - 0.8).abs() < 1e-6);
        assert!((front.gauge_vms[1].scale.x - 0.625).abs() < 1e-6);
        assert_eq!(front.gauge_vms[1].color1, [0xC0, 0xC0, 0xC0, 0xFF]);
        let enabled_rank = front
            .rank_vms
            .iter()
            .filter(|vm| vm.flags & F_DRAW_ENABLED != 0)
            .count();
        let enabled_counter = front
            .counter_vms
            .iter()
            .filter(|vm| vm.flags & F_DRAW_ENABLED != 0)
            .count();
        assert_eq!(enabled_rank, 3);
        assert_eq!(enabled_counter, 2);
    }
}
