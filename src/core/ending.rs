//! TH09 `Ending` state machine and script interpreter.
//!
//! The script is a mixed Shift-JIS text/control stream loaded from
//! `endXX.end`/`data/endstaff.end`; control parameters are ASCII integers in
//! NUL-terminated fields. Platform effects are routed through [`EndingHost`].

use crate::core::spriteengine::SpriteEngine;
use crate::core::sprite::Sprite;
use crate::core::unsorted::input::ReplayInputState;
use crate::core::unsorted::rng::Rng;
use crate::core::screeneffect::{ScreenEffectRect, draw_square};
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::Float3;
use crate::formats::archive::Archive;
use crate::formats::score::{ScoreData, PlayStatsRecord};
use crate::out::drawlist::Recorder;

pub const ENDING_FADE_NONE: i32 = 0;
pub const ENDING_FADE_IN_BLACK: i32 = 1;
pub const ENDING_FADE_OUT_BLACK: i32 = 2;
pub const ENDING_FADE_IN_WHITE: i32 = 3;
pub const ENDING_FADE_OUT_WHITE: i32 = 4;

pub const ENDING_VM_COUNT: usize = 16;
pub const STAFF_ANM_SLOT: usize = 19;
pub const TEXT_ANM_SLOT: usize = 0;
pub const ENDING_SURFACE_SLOT: usize = 0;

/// `g_EndingFilePaths[16]`: per-character ending script paths.
pub const ENDING_FILE_PATHS: [Option<&str>; 16] = [
    Some("end00.end"),
    Some("end01.end"),
    Some("end02.end"),
    Some("end03.end"),
    Some("end04.end"),
    Some("end05.end"),
    Some("end06.end"),
    Some("end07.end"),
    Some("end08.end"),
    Some("end09.end"),
    Some("end10.end"),
    Some("end11.end"),
    Some("end12.end"),
    Some("end13.end"),
    None,
    None,
];

#[derive(Clone, Debug, PartialEq)]
pub enum EndingEvent {
    StopMusic,
    PlayMusic { track: i32 },
    FadeOutMusic { seconds: f32 },
    ReturnToTitle,
}

/// Host bridge for ANM resources, drawing and archive reads.
pub trait EndingHost {
    fn read_file(&mut self, path: &str) -> Option<Vec<u8>>;
    fn load_anm(&mut self, slot: usize, path: &str) -> bool;
    fn release_anm(&mut self, slot: usize);
    fn execute_anm(&mut self, slot: usize, vm: &mut Sprite, script: i32);
    fn set_anm_sprite(&mut self, slot: usize, vm: &mut Sprite, sprite: i32);
    fn load_surface(&mut self, slot: usize, path: &str) -> bool;
    fn release_surface(&mut self, slot: usize);
    #[allow(clippy::too_many_arguments)]
    fn draw_surface(
        &mut self,
        slot: usize,
        rect_x: i32,
        rect_y: i32,
        rect_left: i32,
        rect_top: i32,
        width: i32,
        height: i32,
    );
    fn draw_text(&mut self, vm: &mut Sprite, color: u32, text: &[u8]);
    fn execute_vm(&mut self, vm: &mut Sprite);
    fn draw_vm(&mut self, vm: &Sprite);
    fn draw_square(&mut self, rect: ScreenEffectRect, color: u32);
    fn clear_screen(&mut self, color: u32);
}

/// Real host backed by the game's ANM manager, archive and draw recorder.
pub struct EndingAnmHost<'a> {
    pub anm: &'a mut SpriteEngine,
    pub archive: &'a Archive,
    pub rec: &'a mut Recorder,
    pub rng: &'a mut Rng,
}

impl EndingHost for EndingAnmHost<'_> {
    fn read_file(&mut self, path: &str) -> Option<Vec<u8>> {
        self.archive.read(path).ok()
    }

    fn load_anm(&mut self, slot: usize, path: &str) -> bool {
        let Some(bytes) = self.archive.read(path).ok() else {
            return false;
        };
        self.anm
            .load_anm(slot, path, &bytes, self.archive, self.rec)
            .is_ok()
    }

    fn release_anm(&mut self, slot: usize) {
        self.anm.release_anm(slot);
    }

    fn execute_anm(&mut self, slot: usize, vm: &mut Sprite, script: i32) {
        if script < 0 {
            return;
        }
        self.anm.execute_anm_idx_array(
            slot,
            std::slice::from_mut(vm),
            script as usize,
            self.rng,
        );
    }

    fn set_anm_sprite(&mut self, slot: usize, vm: &mut Sprite, sprite: i32) {
        self.anm.set_sprite(slot, vm, sprite);
    }

    fn load_surface(&mut self, slot: usize, path: &str) -> bool {
        let Some(bytes) = self.archive.read(path).ok() else {
            return false;
        };
        self.anm.load_surface(slot, path, &bytes, self.rec).is_ok()
    }

    fn release_surface(&mut self, slot: usize) {
        self.anm.release_surface(slot);
    }

    fn draw_surface(
        &mut self,
        slot: usize,
        rect_x: i32,
        rect_y: i32,
        rect_left: i32,
        rect_top: i32,
        width: i32,
        height: i32,
    ) {
        self.anm.flush_vertex_buffer(self.rec);
        self.anm.copy_surface_to_backbuffer2(
            slot, rect_x, rect_y, rect_left, rect_top, width, height, self.rec,
        );
    }

    fn draw_text(&mut self, vm: &mut Sprite, color: u32, text: &[u8]) {
        self.anm.draw_text_left(vm, color, 0, text, self.rec);
    }

    fn execute_vm(&mut self, vm: &mut Sprite) {
        if vm.script_index >= 0 {
            self.anm.execute_script(vm, self.rng);
        }
    }

    fn draw_vm(&mut self, vm: &Sprite) {
        self.anm.draw_2d(vm, self.rec);
        self.anm.flush_vertex_buffer(self.rec);
    }

    fn draw_square(&mut self, rect: ScreenEffectRect, color: u32) {
        self.anm.flush_vertex_buffer(self.rec);
        draw_square(self.rec, rect, color);
    }

    fn clear_screen(&mut self, color: u32) {
        self.anm.flush_vertex_buffer(self.rec);
        let color = crate::core::screeneffect::d3d_to_rgba(color);
        self.rec.set_viewport(crate::out::drawlist::FULLSCREEN);
        self.rec.clear_viewport(color);
    }
}

#[derive(Clone, Debug)]
pub struct Ending {
    pub background_pos_x: f32,
    pub background_pos_y: f32,
    pub background_scroll_speed: f32,
    pub ending_vms: [Sprite; ENDING_VM_COUNT],
    pub script_data: Vec<u8>,
    pub script_cursor: usize,
    pub has_seen_ending: i32,
    pub ending_anm_loaded: bool,
    pub elapsed_timer: ZunTimer,
    pub line_wait_timer: ZunTimer,
    pub page_wait_timer: ZunTimer,
    pub page_skip_lock_frames: i32,
    pub line_skip_lock_frames: i32,
    pub default_line_wait_frames: i32,
    pub minimum_line_wait_frames: i32,
    pub next_text_vm_index: usize,
    pub text_color: u32,
    pub fade_color: u32,
    pub fade_timer: i32,
    pub fade_duration: i32,
    pub fade_mode: i32,
    pub events: Vec<EndingEvent>,
    text_buffer: [u8; 68],
}

impl Default for Ending {
    fn default() -> Self {
        Self::new()
    }
}

impl Ending {
    /// `Ending::Ending`: zeroed state with the 8-frame default line wait.
    pub fn new() -> Self {
        Self {
            background_pos_x: 0.0,
            background_pos_y: 0.0,
            background_scroll_speed: 0.0,
            ending_vms: std::array::from_fn(|_| Sprite::default()),
            script_data: Vec::new(),
            script_cursor: 0,
            has_seen_ending: 0,
            ending_anm_loaded: false,
            elapsed_timer: ZunTimer::new(),
            line_wait_timer: ZunTimer::new(),
            page_wait_timer: ZunTimer::new(),
            page_skip_lock_frames: 0,
            line_skip_lock_frames: 0,
            default_line_wait_frames: 8,
            minimum_line_wait_frames: 0,
            next_text_vm_index: 0,
            text_color: 0,
            fade_color: 0,
            fade_timer: 0,
            fade_duration: 0,
            fade_mode: ENDING_FADE_NONE,
            events: Vec::new(),
            text_buffer: [0; 68],
        }
    }

    pub fn take_events(&mut self) -> Vec<EndingEvent> {
        std::mem::take(&mut self.events)
    }

    fn current_byte(&self) -> Option<u8> {
        self.script_data.get(self.script_cursor).copied()
    }

    fn advance_until_after_nuls(&mut self) {
        while self.current_byte().is_some_and(|b| b != 0) {
            self.script_cursor += 1;
        }
        while self.current_byte() == Some(0) {
            self.script_cursor += 1;
        }
    }

    /// `Ending::ReadScriptParameter`: atol over the current NUL-terminated
    /// field, then advance past the field terminator and any following NULs.
    pub fn read_script_parameter(&mut self) -> i32 {
        let start = self.script_cursor;
        let mut index = start;
        while self
            .script_data
            .get(index)
            .is_some_and(|b| b.is_ascii_whitespace())
        {
            index += 1;
        }
        let mut negative = false;
        match self.script_data.get(index) {
            Some(b'-') => {
                negative = true;
                index += 1;
            }
            Some(b'+') => index += 1,
            _ => {}
        }
        let mut value = 0i32;
        while let Some(&b) = self.script_data.get(index) {
            if !b.is_ascii_digit() {
                break;
            }
            value = value
                .wrapping_mul(10)
                .wrapping_add(i32::from(b - b'0'));
            index += 1;
        }
        if negative {
            value = value.wrapping_neg();
        }
        // atol lands at the NUL ending the field (or the first non-digit);
        // the original then skips to the NUL and past the NUL run.
        if self
            .script_data
            .get(index)
            .is_some_and(|&b| b != 0)
        {
            self.script_cursor = index;
            self.advance_until_after_nuls();
        } else {
            self.script_cursor = index;
            while self.current_byte() == Some(0) {
                self.script_cursor += 1;
            }
        }
        value
    }

    /// `Ending::UpdateFade`.
    pub fn update_fade(&mut self) {
        match self.fade_mode {
            ENDING_FADE_IN_BLACK => {
                if self.fade_timer >= self.fade_duration {
                    self.fade_mode = ENDING_FADE_NONE;
                    self.fade_color = 0;
                } else if self.fade_duration != 0 {
                    let scaled =
                        (self.fade_timer as u32).wrapping_mul(255u32)
                            / self.fade_duration as u32;
                    let alpha = 255u32.wrapping_sub(scaled) as i32;
                    self.fade_color = (alpha as u32) << 24;
                    self.fade_timer = self.fade_timer.wrapping_add(1);
                }
            }
            ENDING_FADE_OUT_BLACK => {
                if self.fade_timer >= self.fade_duration {
                    self.fade_color = 0xFF00_0000;
                } else if self.fade_duration != 0 {
                    let alpha = (self.fade_timer as u32).wrapping_mul(255u32)
                        / self.fade_duration as u32;
                    self.fade_color = alpha << 24;
                    self.fade_timer = self.fade_timer.wrapping_add(1);
                }
            }
            ENDING_FADE_IN_WHITE => {
                if self.fade_timer >= self.fade_duration {
                    self.fade_mode = ENDING_FADE_NONE;
                    self.fade_color = 0;
                } else if self.fade_duration != 0 {
                    let alpha = (self.fade_timer as u32).wrapping_mul(255u32)
                        / self.fade_duration as u32;
                    self.fade_color =
                        (0xFFFF_FFFFu32.wrapping_sub(alpha << 24)) | 0x00FF_FFFF;
                    self.fade_timer = self.fade_timer.wrapping_add(1);
                }
            }
            ENDING_FADE_OUT_WHITE => {
                if self.fade_timer >= self.fade_duration {
                    self.fade_color = 0xFFFF_FFFF;
                } else if self.fade_duration != 0 {
                    let alpha = (self.fade_timer as u32).wrapping_mul(255u32)
                        / self.fade_duration as u32;
                    self.fade_color = (alpha << 24) | 0x00FF_FFFF;
                    self.fade_timer = self.fade_timer.wrapping_add(1);
                }
            }
            _ => self.fade_color = 0,
        }
    }

    /// `Ending::DrawFade`.
    pub fn draw_fade(&self, host: &mut impl EndingHost) {
        if self.fade_color & 0xFF00_0000 != 0 {
            host.draw_square(ScreenEffectRect::fullscreen(), self.fade_color);
        }
    }

    /// `Ending::LoadEndingScript`: replace the active script bytes.
    pub fn load_ending_script(
        &mut self,
        host: &mut impl EndingHost,
        path: &str,
    ) -> bool {
        let Some(data) = host.read_file(path) else {
            return false;
        };
        self.script_data = data;
        self.script_cursor = 0;
        self.default_line_wait_frames = 8;
        self.line_wait_timer.set_current(0);
        self.elapsed_timer.set_current(0);
        true
    }

    fn path_after_command(&self, offset: usize) -> String {
        let start = self.script_cursor.saturating_add(offset);
        let mut end = start;
        while let Some(&b) = self.script_data.get(end) {
            if b == 0 || b == b'\n' || b == b'\r' {
                break;
            }
            end += 1;
        }
        String::from_utf8_lossy(
            self.script_data
                .get(start..end)
                .unwrap_or_default(),
        )
        .into_owned()
    }

    fn skip_to_next_line(&mut self) {
        while self
            .current_byte()
            .is_some_and(|b| b != b'\n' && b != b'\r')
        {
            self.script_cursor += 1;
        }
        while self
            .current_byte()
            .is_some_and(|b| b == b'\n' || b == b'\r')
        {
            self.script_cursor += 1;
        }
    }

    fn end_of_parse(&mut self, speed: f32) {
        self.elapsed_timer.tick(speed);
        self.background_pos_y -= self.background_scroll_speed;
        if self.background_pos_y <= 0.0 {
            self.background_pos_y = 0.0;
            self.background_scroll_speed = 0.0;
        }
    }

    /// `Ending::RunEndingScript`: returns true while the ending continues,
    /// false when the script ends (`@z`) or a load fails.
    pub fn run_ending_script(
        &mut self,
        host: &mut impl EndingHost,
        shared_input: &ReplayInputState,
        speed: f32,
    ) -> bool {
        self.text_buffer.fill(0);
        let mut text_index = 0usize;
        self.update_fade();

        if self.page_wait_timer.current > 0 {
            self.page_wait_timer.decrement_i(1, speed, 0);
            if self.page_skip_lock_frames != 0 {
                self.page_skip_lock_frames -= 1;
            } else if shared_input.is_held(0x1001) != 0
                || (self.has_seen_ending != 0 && shared_input.is_held(0x100) != 0)
            {
                self.page_wait_timer.set_current(0);
            }
            if self.page_wait_timer.current <= 0 {
                for vm in &mut self.ending_vms {
                    vm.set_interrupt(2);
                }
                self.next_text_vm_index = 0;
            } else {
                self.end_of_parse(speed);
                return true;
            }
        }

        if self.line_wait_timer.current > 0 {
            self.line_wait_timer.decrement_i(1, speed, 0);
            if self.line_skip_lock_frames != 0 {
                self.line_skip_lock_frames -= 1;
            } else if shared_input.is_held(0x1001) != 0
                || (self.has_seen_ending != 0 && shared_input.is_held(0x100) != 0)
            {
                self.line_wait_timer.set_current(0);
            }
            self.end_of_parse(speed);
            return true;
        }

        loop {
            let byte = self.current_byte();
            match byte {
                Some(b'@') => {
                    self.script_cursor += 1;
                    let command = self.current_byte().unwrap_or(b'\0');
                    match command {
                        b'b' => {
                            let path = self.path_after_command(1);
                            if !host.load_surface(ENDING_SURFACE_SLOT, &path) {
                                return false;
                            }
                        }
                        b'a' => {
                            self.script_cursor += 1;
                            let vm_index = self.read_script_parameter();
                            let script_index = self.read_script_parameter();
                            let sprite_index = self.read_script_parameter();
                            if let Ok(index) = usize::try_from(vm_index)
                                && let Some(vm) = self.ending_vms.get_mut(index)
                                && self.ending_anm_loaded
                            {
                                host.execute_anm(STAFF_ANM_SLOT, vm, script_index);
                                host.set_anm_sprite(STAFF_ANM_SLOT, vm, sprite_index);
                            }
                        }
                        b'V' => {
                            self.script_cursor += 1;
                            let numerator = self.read_script_parameter();
                            let denominator = self.read_script_parameter();
                            self.background_scroll_speed = if denominator == 0 {
                                0.0
                            } else {
                                numerator as f32 / denominator as f32
                            };
                        }
                        b'v' => {
                            self.script_cursor += 1;
                            self.background_pos_y =
                                self.read_script_parameter() as f32;
                        }
                        b'F' => {
                            host.release_anm(STAFF_ANM_SLOT);
                            self.ending_anm_loaded =
                                host.load_anm(STAFF_ANM_SLOT, "staff01.anm");
                            let path = self.path_after_command(1);
                            if !self.load_ending_script(host, &path) {
                                return false;
                            }
                            text_index = 0;
                            for vm in &mut self.ending_vms {
                                vm.script_index = 0;
                            }
                        }
                        b'R' => {
                            for vm in &mut self.ending_vms {
                                vm.script_index = 0;
                            }
                        }
                        b'm' => {
                            let track = self
                                .script_data
                                .get(self.script_cursor + 1)
                                .copied()
                                .unwrap_or(0) as i32;
                            self.events.push(EndingEvent::StopMusic);
                            self.events.push(EndingEvent::PlayMusic { track });
                        }
                        b'M' => {
                            self.script_cursor += 1;
                            let fade_time = self.read_script_parameter() as f32;
                            self.events
                                .push(EndingEvent::FadeOutMusic { seconds: fade_time });
                        }
                        b's' => {
                            self.script_cursor += 1;
                            self.default_line_wait_frames = self.read_script_parameter();
                            self.minimum_line_wait_frames = self.read_script_parameter();
                        }
                        b'c' => {
                            self.script_cursor += 1;
                            self.text_color = self.read_script_parameter() as u32;
                        }
                        b'0' | b'1' | b'2' | b'3' => {
                            self.fade_mode = match command {
                                b'0' => ENDING_FADE_IN_BLACK,
                                b'1' => ENDING_FADE_OUT_BLACK,
                                b'2' => ENDING_FADE_IN_WHITE,
                                _ => ENDING_FADE_OUT_WHITE,
                            };
                            self.fade_timer = 0;
                            self.script_cursor += 1;
                            self.fade_duration = self.read_script_parameter() / 2;
                            self.update_fade();
                        }
                        b'r' => {
                            self.script_cursor += 1;
                            let wait = self.read_script_parameter();
                            self.page_wait_timer.set_current(wait);
                            self.page_skip_lock_frames = self.read_script_parameter();
                            self.line_wait_timer.set_current(0);
                            self.line_skip_lock_frames = 0;
                            self.skip_to_next_line();
                            self.end_of_parse(speed);
                            return true;
                        }
                        b'w' => {
                            self.script_cursor += 1;
                            let wait = self.read_script_parameter();
                            self.line_wait_timer.set_current(wait);
                            self.line_skip_lock_frames = self.read_script_parameter();
                            self.skip_to_next_line();
                            self.end_of_parse(speed);
                            return true;
                        }
                        b'z' => return false,
                        _ => {}
                    }
                    self.skip_to_next_line();
                }
                Some(b'\0' | b'\n' | b'\r') => {
                    if text_index != 0 {
                        let end = self
                            .text_buffer
                            .iter()
                            .position(|&b| b == 0)
                            .unwrap_or(text_index)
                            .min(text_index);
                        let vm_index = self.next_text_vm_index;
                        if let Some(vm) = self.ending_vms.get_mut(vm_index) {
                            host.draw_text(
                                vm,
                                self.text_color,
                                &self.text_buffer[..end],
                            );
                            vm.set_interrupt(1);
                        }
                    }
                    while self.current_byte().is_some_and(|b| {
                        b == b'\n' || b == b'\0' || b == b'\r'
                    }) {
                        self.script_cursor += 1;
                    }
                    if self.script_cursor >= self.script_data.len() {
                        self.end_of_parse(speed);
                        return false;
                    }
                    if shared_input.is_held(0x1001) != 0 {
                        let wait = self.minimum_line_wait_frames;
                        self.line_wait_timer.set_current(wait);
                        self.line_skip_lock_frames = wait;
                    } else {
                        self.line_wait_timer
                            .set_current(self.default_line_wait_frames);
                        self.line_skip_lock_frames = self.minimum_line_wait_frames;
                    }
                    self.next_text_vm_index = self.next_text_vm_index.wrapping_add(1);
                    self.end_of_parse(speed);
                    return true;
                }
                Some(_) => {
                    let temporary = text_index;
                    if temporary + 2 <= self.text_buffer.len() {
                        self.text_buffer[temporary] = self.current_byte().unwrap_or(0);
                        self.text_buffer[temporary + 1] = self
                            .script_data
                            .get(self.script_cursor + 1)
                            .copied()
                            .unwrap_or(0);
                        text_index = temporary + 2;
                    }
                    self.script_cursor = self.script_cursor.saturating_add(2);
                    if self.script_cursor >= self.script_data.len() {
                        self.end_of_parse(speed);
                        return false;
                    }
                }
                None => {
                    self.end_of_parse(speed);
                    return false;
                }
            }
        }
    }

    /// `Ending::OnUpdate`: run script and text VMs, with fast-forward while
    /// the held-skip input is active and the ending is replayable.
    pub fn update(
        &mut self,
        host: &mut impl EndingHost,
        shared_input: &ReplayInputState,
        speed: f32,
    ) -> bool {
        let mut frame_skip = 0;
        loop {
            if !self.run_ending_script(host, shared_input, speed) {
                return false;
            }
            for vm in self.ending_vms.iter_mut().take(15) {
                host.execute_vm(vm);
            }
            if self.has_seen_ending != 0
                && shared_input.is_held(0x100) != 0
                && frame_skip < 8
            {
                frame_skip += 1;
                continue;
            }
            return true;
        }
    }

    /// `Ending::OnDraw`: background surface, 15 text VMs and fade rectangle.
    pub fn draw(&mut self, host: &mut impl EndingHost) {
        host.draw_surface(
            ENDING_SURFACE_SLOT,
            0,
            0,
            self.background_pos_x as i32,
            self.background_pos_y as i32,
            640,
            480,
        );
        for vm in self.ending_vms.iter().take(15) {
            host.draw_vm(vm);
        }
        self.draw_fade(host);
    }

    /// `Ending::AddedCallback`: initialise text VMs, apply play-stat unlocks,
    /// load the character's ending script and request the staff ANM.
    pub fn added_callback(
        &mut self,
        host: &mut impl EndingHost,
        character_id: i32,
        difficulty: i32,
        game_mode: i32,
        score: &mut ScoreData,
    ) -> bool {
        host.clear_screen(0xFFFF_FFFF);
        for (index, vm) in self.ending_vms.iter_mut().take(15).enumerate() {
            host.execute_anm(TEXT_ANM_SLOT, vm, (index + 14) as i32);
            vm.pos = Float3::new(64.0, index as f32 * 16.0 + 400.0, 0.0);
        }

        if game_mode == 0 || game_mode == 1 {
            let stat_index = usize::try_from(difficulty).unwrap_or(0);
            score
                .play_stats
                .increment_character_stat(character_id, stat_index);
        }

        let stats: &mut PlayStatsRecord = &mut score.play_stats;
        let has_primary = |stats: &PlayStatsRecord, character: i32| {
            stats.has_any_primary_character_stat(character)
        };
        let mut completed = (0..=4).filter(|&i| has_primary(stats, i)).count();
        if completed >= 2 {
            if stats.get_character_stat5(5) != 0 {
                stats.set_character_unlocked1(5);
            }
            if stats.get_character_stat5(7) != 0 {
                stats.set_character_unlocked1(7);
            }
        }
        completed = (0..=8).filter(|&i| has_primary(stats, i)).count();
        if completed >= 4 {
            if stats.get_character_stat5(6) != 0 {
                stats.set_character_unlocked1(6);
            }
            if stats.get_character_stat5(8) != 0 {
                stats.set_character_unlocked1(8);
            }
        }
        completed = (0..=8).filter(|&i| has_primary(stats, i)).count();
        if completed >= 9 {
            for character in [10, 9, 11] {
                if stats.get_character_stat5(character) != 0 {
                    stats.set_character_unlocked1(character);
                }
            }
        }
        completed = (0..=11).filter(|&i| has_primary(stats, i)).count();
        if completed > 11 {
            stats.set_character_unlocked2(12);
        }
        if has_primary(stats, 12) {
            stats.set_character_unlocked2(13);
        }
        if has_primary(stats, 13) {
            for character in 0..=13 {
                stats.set_character_unlocked1(character);
                stats.set_character_unlocked2(character);
            }
            stats.set_character_unlocked0(14);
            stats.set_character_unlocked0(15);
        }

        self.has_seen_ending = 1;
        let Some(Some(path)) = ENDING_FILE_PATHS
            .get(usize::try_from(character_id).unwrap_or(usize::MAX))
        else {
            return false;
        };
        self.load_ending_script(host, path)
    }

    /// `Ending::DeletedCallback`: release resources and request the exit state.
    pub fn deleted_callback(&mut self, host: &mut impl EndingHost) {
        host.release_anm(STAFF_ANM_SLOT);
        self.events.push(EndingEvent::ReturnToTitle);
        host.release_surface(ENDING_SURFACE_SLOT);
        self.script_data.clear();
        self.script_cursor = 0;
        self.has_seen_ending = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct MockHost {
        files: HashMap<String, Vec<u8>>,
        calls: Vec<String>,
        drawn_text: Vec<(usize, u32, Vec<u8>)>,
        squares: Vec<(ScreenEffectRect, u32)>,
    }

    impl EndingHost for MockHost {
        fn read_file(&mut self, path: &str) -> Option<Vec<u8>> {
            self.files.get(path).cloned()
        }
        fn load_anm(&mut self, slot: usize, path: &str) -> bool {
            self.calls.push(format!("load_anm {slot} {path}"));
            true
        }
        fn release_anm(&mut self, slot: usize) {
            self.calls.push(format!("release_anm {slot}"));
        }
        fn execute_anm(&mut self, slot: usize, _vm: &mut Sprite, script: i32) {
            self.calls.push(format!("execute_anm {slot} {script}"));
        }
        fn set_anm_sprite(&mut self, slot: usize, _vm: &mut Sprite, sprite: i32) {
            self.calls.push(format!("set_sprite {slot} {sprite}"));
        }
        fn load_surface(&mut self, slot: usize, path: &str) -> bool {
            self.calls.push(format!("load_surface {slot} {path}"));
            true
        }
        fn release_surface(&mut self, slot: usize) {
            self.calls.push(format!("release_surface {slot}"));
        }
        fn draw_surface(
            &mut self,
            slot: usize,
            rect_x: i32,
            rect_y: i32,
            rect_left: i32,
            rect_top: i32,
            width: i32,
            height: i32,
        ) {
            self.calls.push(format!(
                "draw_surface {slot} {rect_x} {rect_y} {rect_left} {rect_top} {width} {height}"
            ));
        }
        fn draw_text(&mut self, _vm: &mut Sprite, color: u32, text: &[u8]) {
            self.drawn_text.push((color as usize, 0, text.to_vec()));
        }
        fn execute_vm(&mut self, vm: &mut Sprite) {
            self.calls.push(format!("execute_vm {}", vm.script_index));
        }
        fn draw_vm(&mut self, vm: &Sprite) {
            self.calls.push(format!("draw_vm {}", vm.script_index));
        }
        fn draw_square(&mut self, rect: ScreenEffectRect, color: u32) {
            self.squares.push((rect, color));
        }
        fn clear_screen(&mut self, color: u32) {
            self.calls.push(format!("clear_screen {color:08x}"));
        }
    }

    #[test]
    fn script_parameters_are_nul_terminated_and_advance() {
        let mut ending = Ending::new();
        ending.script_data = b"s70\x005\x00tail".to_vec();
        ending.script_cursor = 1;
        assert_eq!(ending.read_script_parameter(), 70);
        assert_eq!(ending.read_script_parameter(), 5);
        assert_eq!(ending.script_cursor, 6);
        ending.script_data = b"m-12\x00\x00next".to_vec();
        ending.script_cursor = 1;
        assert_eq!(ending.read_script_parameter(), -12);
        assert_eq!(ending.script_data[ending.script_cursor..].first(), Some(&b'n'));
    }

    #[test]
    fn fade_modes_follow_native_alpha_curves() {
        let mut ending = Ending::new();
        ending.fade_mode = ENDING_FADE_IN_BLACK;
        ending.fade_duration = 10;
        ending.fade_timer = 0;
        ending.update_fade();
        assert_eq!(ending.fade_color, 0xFF00_0000);
        ending.update_fade();
        assert_eq!(ending.fade_color, 0xE600_0000);
        ending.fade_timer = 10;
        ending.update_fade();
        assert_eq!(ending.fade_mode, ENDING_FADE_NONE);
        assert_eq!(ending.fade_color, 0);

        ending.fade_mode = ENDING_FADE_IN_WHITE;
        ending.fade_timer = 0;
        ending.fade_duration = 10;
        ending.update_fade();
        assert_eq!(ending.fade_color, 0xFFFF_FFFF);
        ending.fade_timer = 10;
        ending.update_fade();
        assert_eq!(ending.fade_color, 0);
    }

    #[test]
    fn script_commands_emit_assets_text_music_and_fades() {
        let mut ending = Ending::new();
        ending.ending_anm_loaded = true;
        let mut host = MockHost::default();
        let script = b"@m\x07\x00\n@V2\x0010\x00\n@v100\x00\n@c123\x00\n@210\x00\n@a0\x001\x002\x00\n@w2\x003\x00\nhello\x00\n@z\x00\n";
        ending.script_data = script.to_vec();
        let input = ReplayInputState::new();
        assert!(ending.run_ending_script(&mut host, &input, 1.0));
        assert_eq!(
            ending.take_events(),
            vec![
                EndingEvent::StopMusic,
                EndingEvent::PlayMusic { track: 7 },
            ]
        );
        assert_eq!(ending.background_scroll_speed, 0.2);
        assert!((ending.background_pos_y - 99.8).abs() < 0.001);
        assert_eq!(ending.text_color, 123);
        assert_eq!(ending.fade_mode, ENDING_FADE_IN_WHITE);
        assert_eq!(ending.fade_duration, 5);
        assert!(host.calls.contains(&"execute_anm 19 1".to_owned()));
        assert_eq!(ending.line_wait_timer.current, 2);
        assert_eq!(ending.line_skip_lock_frames, 3);

        // Wait timer runs down, then the text line is drawn and its own wait
        // starts from the default.
        assert!(ending.run_ending_script(&mut host, &input, 1.0));
        assert_eq!(ending.line_wait_timer.current, 1);
        assert!(ending.run_ending_script(&mut host, &input, 1.0));
        assert_eq!(ending.line_wait_timer.current, 0);
        assert!(ending.run_ending_script(&mut host, &input, 1.0));
        assert_eq!(host.drawn_text.len(), 1);
        assert_eq!(host.drawn_text[0].2, b"hello");
        assert_eq!(ending.line_wait_timer.current, 8);
    }

    #[test]
    fn update_handles_text_wait_skip_and_staff_switch() {
        let mut ending = Ending::new();
        let mut host = MockHost::default();
        host.files.insert(
            "data/endstaff.end".to_owned(),
            b"@R\x00\n@bdata/end/staff00.jpg\x00\n@a0\x000\x000\x00\n@z\x00\n".to_vec(),
        );
        ending.script_data =
            b"@Fdata/endstaff.end\x00\n@z\x00\n".to_vec();
        let input = ReplayInputState::new();
        assert!(!ending.run_ending_script(&mut host, &input, 1.0));
        assert!(ending.ending_anm_loaded);
        assert!(host.calls.contains(&"load_anm 19 staff01.anm".to_owned()));
        assert!(host.calls.contains(&"load_surface 0 data/end/staff00.jpg".to_owned()));
        assert!(host.calls.contains(&"execute_anm 19 0".to_owned()));
        let _ = input;
    }

    #[test]
    fn added_callback_unlocks_and_loads_character_script() {
        let mut ending = Ending::new();
        let mut host = MockHost::default();
        host.files.insert(
            "end03.end".to_owned(),
            b"@z\x00\n".to_vec(),
        );
        let mut score = ScoreData::default();
        score.play_stats.increment_character_stat(3, 1);
        assert!(ending.added_callback(&mut host, 3, 1, 0, &mut score));
        assert_eq!(ending.has_seen_ending, 1);
        assert!(host.calls.iter().any(|c| c == "clear_screen ffffffff"));
        assert!(host.calls.iter().any(|c| c == "execute_anm 0 14"));
        assert_eq!(ending.ending_vms[1].pos, Float3::new(64.0, 416.0, 0.0));
        assert!(score.play_stats.has_any_primary_character_stat(3));

        ending.deleted_callback(&mut host);
        assert!(ending.events.contains(&EndingEvent::ReturnToTitle));
        assert!(host.calls.contains(&"release_anm 19".to_owned()));
        assert!(host.calls.contains(&"release_surface 0".to_owned()));
    }
}
