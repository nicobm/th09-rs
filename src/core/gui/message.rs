//! FrontMessage dialogue/message runtime (`FrontMessageRuntimeView::Setup`,
//! `SetupRandomForSide`, `Reset`, `Update`), decoupled from ANM/Player through
//! typed events.

use std::sync::Arc;

use crate::core::gamemanager::GameManagerState;
use crate::core::unsorted::input::ReplayInputState;
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::formats::frontmsg::MessageFile;

pub const FRONT_MESSAGE_OPCODE_END: u8 = 0x00;
pub const FRONT_MESSAGE_OPCODE_LOAD_PORTRAIT_SCRIPTS: u8 = 0x01;
pub const FRONT_MESSAGE_OPCODE_SET_PORTRAIT_SPRITE: u8 = 0x02;
pub const FRONT_MESSAGE_OPCODE_DRAW_TEXT_LINE: u8 = 0x03;
pub const FRONT_MESSAGE_OPCODE_WAIT: u8 = 0x04;
pub const FRONT_MESSAGE_OPCODE_INTERRUPT_PORTRAIT: u8 = 0x05;
pub const FRONT_MESSAGE_OPCODE_INCREMENT_IGNORE_WAIT: u8 = 0x06;
pub const FRONT_MESSAGE_OPCODE_SET_MUSIC: u8 = 0x07;
pub const FRONT_MESSAGE_OPCODE_SHOW_INTRO_GRAPHIC: u8 = 0x08;
pub const FRONT_MESSAGE_OPCODE_INIT_RESULT_BONUS_AND_FADE_MUSIC: u8 = 0x09;
pub const FRONT_MESSAGE_OPCODE_PAUSE_SCRIPT: u8 = 0x0A;
pub const FRONT_MESSAGE_OPCODE_TRIGGER_STAGE_TRANSITION: u8 = 0x0B;
pub const FRONT_MESSAGE_OPCODE_FADE_OUT_MUSIC: u8 = 0x0C;
pub const FRONT_MESSAGE_OPCODE_SET_SKIPPABLE: u8 = 0x0D;
pub const FRONT_MESSAGE_OPCODE_START_SCREEN_FADE: u8 = 0x0E;
pub const FRONT_MESSAGE_OPCODE_FOCUS_SIDE_AND_SET_BOTH_PORTRAITS: u8 = 0x0F;
pub const FRONT_MESSAGE_OPCODE_DRAW_NEXT_TEXT_LINE: u8 = 0x10;
pub const FRONT_MESSAGE_OPCODE_FOCUS_PORTRAIT_AND_SET_SPRITE: u8 = 0x11;
pub const FRONT_MESSAGE_OPCODE_SET_TEXT_BOX_VISIBLE: u8 = 0x12;
pub const FRONT_MESSAGE_OPCODE_SET_PLAYER_UPDATE_STATE_1: u8 = 0x17;
pub const FRONT_MESSAGE_OPCODE_START_SECONDARY_TIMER: u8 = 0x18;
pub const FRONT_MESSAGE_OPCODE_LOAD_BOTH_FRONT_SIDE_SCRIPT_67: u8 = 0x19;
pub const FRONT_MESSAGE_OPCODE_SET_TEXT_COLOR_AND_RESET: u8 = 0x1A;
pub const FRONT_MESSAGE_OPCODE_SET_PENDING_STAGE_LABEL: u8 = 0x1C;

/// External values consumed by message portrait/sprite/intro opcodes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrontMessageHost {
    pub neutral_music_id: i32,
    pub side_table_303f0: [i32; 2],
    pub side_table_303f8: [i32; 2],
    pub side_table_303fc: [i32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub enum FrontMessageEvent {
    DrawBlankTextLine {
        vm_index: i32,
        color: u32,
        shadow: u32,
    },
    DrawTextLine {
        vm_index: i32,
        script: i32,
        color_index: i32,
        color: u32,
        shadow: u32,
        font_size: i32,
        text: Vec<u8>,
    },
    SetPortraitInterrupt {
        vm_index: i32,
        interrupt: i16,
    },
    SetPortraitSprite {
        vm_index: i32,
        sprite: i32,
    },
    SetPortraitScript {
        vm_index: i32,
        script: i32,
    },
    PlayMusic {
        music: i32,
    },
    StopMusic,
    FadeOutMusic {
        seconds: f32,
    },
    InitializeResultBonus,
    StartScreenFade {
        duration: i32,
        color: u32,
        countdown: i32,
    },
    ShowIntroGraphic {
        script: i32,
    },
    LoadFrontSideScript67,
    SetPendingStageLabel {
        label: i32,
    },
    SetSupervisorState {
        state: i32,
    },
    SetPlayerUpdateState {
        side: i32,
    },
}

#[derive(Clone, Debug)]
pub struct FrontMessageRuntime {
    pub primary: Option<Arc<MessageFile>>,
    pub secondary: Option<Arc<MessageFile>>,
    pub active_secondary: bool,
    pub current_instruction: Option<usize>,
    pub current_index: i32,
    pub mode: i32,
    pub message_vm_interrupts: [i16; 8],
    pub message_vm_sprites: [i32; 8],
    pub message_vm_scripts: [i32; 8],
    pub text_vm_scripts: [i32; 2],
    pub text_colors: [u32; 4],
    pub shadow_colors: [u32; 4],
    pub timer: ZunTimer,
    pub frames_elapsed: i32,
    pub wait_threshold: i32,
    pub glyph_size: i32,
    pub secondary_timer: ZunTimer,
    pub color_index: u8,
    pub reset_text: u8,
    pub text_line_index: u8,
    pub current_portrait: u8,
    pub ignore_wait: u32,
    pub skippable: u8,
    pub text_box_visible: u8,
    pub events: Vec<FrontMessageEvent>,
}

impl Default for FrontMessageRuntime {
    fn default() -> Self {
        Self {
            primary: None,
            secondary: None,
            active_secondary: false,
            current_instruction: None,
            current_index: -1,
            mode: 0,
            message_vm_interrupts: [0; 8],
            message_vm_sprites: [0; 8],
            message_vm_scripts: [-1; 8],
            text_vm_scripts: [-1; 2],
            text_colors: [0; 4],
            shadow_colors: [0; 4],
            timer: ZunTimer::default(),
            frames_elapsed: 0,
            wait_threshold: 0,
            glyph_size: 0,
            secondary_timer: ZunTimer::default(),
            color_index: 0,
            reset_text: 0,
            text_line_index: 0,
            current_portrait: 0,
            ignore_wait: 0,
            skippable: 0,
            text_box_visible: 0,
            events: Vec::new(),
        }
    }
}

impl FrontMessageRuntime {
    pub fn set_message_files(&mut self, primary: MessageFile, secondary: Option<MessageFile>) {
        self.primary = Some(Arc::new(primary));
        self.secondary = secondary.map(Arc::new);
    }

    pub fn reset(&mut self) {
        let primary = self.primary.take();
        let secondary = self.secondary.take();
        *self = Self::default();
        self.primary = primary;
        self.secondary = secondary;
        self.current_index = -1;
    }

    fn active_file(&self) -> Option<Arc<MessageFile>> {
        if self.active_secondary {
            self.secondary.clone().or_else(|| self.primary.clone())
        } else {
            self.primary.clone()
        }
    }

    fn init_text_state(&mut self) {
        self.message_vm_interrupts = [0; 8];
        self.message_vm_sprites = [0; 8];
        self.message_vm_scripts = [-1; 8];
        self.text_vm_scripts = [0, 1];
        self.glyph_size = 24;
        self.text_colors = [0x00E8_F0FF, 0x00F0_E8FF, 0x00E8_D0FF, 0x00D8_FFFF];
        self.shadow_colors = [0; 4];
        self.skippable = 1;
        self.wait_threshold = 6;
        self.text_box_visible = 1;
        self.color_index = 0;
        self.reset_text = 1;
        self.text_line_index = 0;
        self.current_portrait = 0xFF;
        self.frames_elapsed = 0;
        self.ignore_wait = 0;
        self.secondary_timer = ZunTimer::default();
        self.timer = ZunTimer::default();
        self.events.clear();
        self.events.push(FrontMessageEvent::DrawBlankTextLine {
            vm_index: 0,
            color: self.text_colors[0],
            shadow: self.shadow_colors[0],
        });
        self.events.push(FrontMessageEvent::DrawBlankTextLine {
            vm_index: 1,
            color: self.text_colors[0],
            shadow: self.shadow_colors[0],
        });
    }

    /// `FrontMessageRuntimeView::Setup(messageIndex, mode)`.
    pub fn setup(&mut self, message_index: i32, mode: i32) {
        let primary = self.primary.clone();
        let secondary = self.secondary.clone();
        *self = Self::default();
        self.primary = primary;
        self.secondary = secondary;
        self.mode = mode;
        self.active_secondary = mode == 1;
        self.current_index = message_index;
        let file = if mode == 1 {
            self.secondary.clone().or_else(|| self.primary.clone())
        } else {
            self.primary.clone()
        };
        self.current_instruction = file.and_then(|file| {
            usize::try_from(message_index)
                .ok()
                .and_then(|index| file.entries.get(index))
                .map(|entry| entry.offset as usize)
                .filter(|&offset| offset != 0)
        });
        self.init_text_state();
    }

    /// `FrontMessageRuntimeView::SetupRandomForSide(side)`.
    pub fn setup_random_for_side(
        &mut self,
        side: i32,
        opponent_character_id: i32,
        rng: &mut Rng,
    ) {
        let primary = self.primary.clone();
        let secondary = self.secondary.clone();
        let mut file = if side == 1 {
            secondary.clone().or_else(|| primary.clone())
        } else {
            primary.clone()
        };
        if file.is_none() {
            file = primary.clone();
        }
        *self = Self::default();
        self.primary = primary;
        self.secondary = secondary;
        self.active_secondary = side == 1;
        self.mode = side;
        let first = opponent_character_id.wrapping_mul(10);
        let mut roll = i32::from(rng.u16_mod(0x100));
        let mut index = first;
        if let Some(active) = file.as_ref() {
            while index < first.wrapping_add(10) {
                if let Some(entry) = usize::try_from(index)
                    .ok()
                    .and_then(|i| active.entries.get(i))
                    .filter(|entry| entry.offset != 0)
                {
                    if roll < entry.weight {
                        break;
                    }
                    roll = (roll as u32).wrapping_sub(entry.weight as u32) as i32;
                }
                index += 1;
            }
            if index >= first.wrapping_add(10) {
                roll = i32::from(rng.u16_mod(0x100));
                index = 210;
                while index < 220 {
                    let entry = usize::try_from(index)
                        .ok()
                        .and_then(|i| active.entries.get(i));
                    if let Some(entry) = entry
                        && entry.offset != 0
                        && (index as usize) < active.entries.len()
                    {
                        if roll < entry.weight {
                            break;
                        }
                        roll = (roll as u32).wrapping_sub(entry.weight as u32) as i32;
                    }
                    index += 1;
                }
                if index >= 220 || (index as usize) >= active.entries.len() {
                    index = 210;
                }
            }
        }
        self.current_instruction = file.and_then(|active| {
            usize::try_from(index)
                .ok()
                .and_then(|i| active.entries.get(i))
                .map(|entry| entry.offset as usize)
                .filter(|&offset| offset != 0)
        });
        self.current_index = 0;
        self.init_text_state();
    }

    fn set_portrait_interrupt(&mut self, vm_index: i32, interrupt: i16) {
        if let Ok(index) = usize::try_from(vm_index)
            && let Some(slot) = self.message_vm_interrupts.get_mut(index)
        {
            *slot = interrupt;
            self.events
                .push(FrontMessageEvent::SetPortraitInterrupt {
                    vm_index,
                    interrupt,
                });
        }
    }

    fn set_portrait_sprite(&mut self, vm_index: i32, sprite: i32) {
        if let Ok(index) = usize::try_from(vm_index)
            && let Some(slot) = self.message_vm_sprites.get_mut(index)
        {
            *slot = sprite;
            self.events.push(FrontMessageEvent::SetPortraitSprite {
                vm_index,
                sprite,
            });
        }
    }

    fn set_portrait_script(&mut self, vm_index: i32, script: i32) {
        if let Ok(index) = usize::try_from(vm_index)
            && let Some(slot) = self.message_vm_scripts.get_mut(index)
        {
            *slot = script;
            self.events.push(FrontMessageEvent::SetPortraitScript {
                vm_index,
                script,
            });
        }
    }

    fn text_color(&self, index: i32) -> u32 {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.text_colors.get(i))
            .copied()
            .unwrap_or(0)
    }

    fn shadow_color(&self, index: i32) -> u32 {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.shadow_colors.get(i))
            .copied()
            .unwrap_or(0)
    }

    /// `FrontMessageRuntimeView::Update`.
    pub fn update(
        &mut self,
        shared_input: &ReplayInputState,
        game_manager: &mut GameManagerState,
        host: &FrontMessageHost,
        game_speed: f32,
    ) -> i32 {
        if self.current_index < 0 {
            return -1;
        }
        if self.ignore_wait > 0 {
            self.ignore_wait -= 1;
        }
        let skip_held = self.skippable != 0 && shared_input.is_held(0x100) != 0;
        if skip_held
            && let Some(file) = self.active_file()
            && let Some(offset) = self.current_instruction
            && let Some(ins) = file.instruction(offset)
        {
            self.timer.set_current(i32::from(ins.time));
        }
        let Some(file) = self.active_file() else {
            self.current_index = -1;
            return -1;
        };
        let mut goto_run_scripts = false;
        loop {
            let Some(offset) = self.current_instruction else {
                self.current_index = -1;
                return -1;
            };
            let Some(ins) = file.instruction(offset) else {
                self.current_index = -1;
                return -1;
            };
            if self.timer.current < i32::from(ins.time) {
                break;
            }
            match ins.opcode {
                FRONT_MESSAGE_OPCODE_END => {
                    self.current_index = -1;
                    return -1;
                }
                FRONT_MESSAGE_OPCODE_SET_PLAYER_UPDATE_STATE_1 => {
                    let side = file.i32_arg(&ins, 0);
                    self.events.push(FrontMessageEvent::SetPlayerUpdateState { side });
                }
                FRONT_MESSAGE_OPCODE_FOCUS_SIDE_AND_SET_BOTH_PORTRAITS => {
                    let requested_side = file.i32_arg(&ins, 0);
                    if requested_side >= 0 {
                        let side = if self.mode == 0 {
                            requested_side
                        } else {
                            1i32.wrapping_sub(requested_side)
                        };
                        if i32::from(self.current_portrait) != side {
                            for i in 0..4 {
                                if i != side {
                                    self.set_portrait_interrupt(i * 2, 4);
                                    self.set_portrait_interrupt(i * 2 + 1, 4);
                                }
                            }
                        }
                        self.set_portrait_interrupt(side * 2, 3);
                        self.set_portrait_interrupt(side * 2 + 1, 3);
                        self.current_portrait = side as u8;
                        self.color_index = side as u8;
                        let sprite_self = file.i32_arg(&ins, 1);
                        if sprite_self >= 0 {
                            let side_index = usize::try_from(self.mode).unwrap_or(0);
                            let base = host
                                .side_table_303fc
                                .get(side_index)
                                .copied()
                                .unwrap_or(0)
                                .wrapping_add(sprite_self) as u32
                                as i32;
                            let vm = self.mode * 2;
                            self.set_portrait_sprite(vm, base);
                            self.set_portrait_sprite(vm + 1, base.wrapping_add(9));
                        }
                        let sprite_other = file.i32_arg(&ins, 2);
                        if sprite_other >= 0 {
                            let other = 1 - self.mode;
                            let side_index = usize::try_from(other).unwrap_or(0);
                            let base = host
                                .side_table_303fc
                                .get(side_index)
                                .copied()
                                .unwrap_or(0)
                                .wrapping_add(sprite_other) as u32
                                as i32;
                            let vm = other * 2;
                            self.set_portrait_sprite(vm, base);
                            self.set_portrait_sprite(vm + 1, base.wrapping_add(9));
                        }
                    } else {
                        self.set_portrait_interrupt(0, 4);
                        self.set_portrait_interrupt(2, 4);
                        self.set_portrait_interrupt(1, 4);
                        self.set_portrait_interrupt(3, 4);
                    }
                    self.reset_text = 1;
                }
                FRONT_MESSAGE_OPCODE_FOCUS_PORTRAIT_AND_SET_SPRITE => {
                    let requested = file.i32_arg(&ins, 0);
                    let side = if requested < 2 {
                        if self.mode == 0 {
                            requested
                        } else {
                            1i32.wrapping_sub(requested)
                        }
                    } else {
                        requested
                    };
                    if i32::from(self.current_portrait) != side {
                        for i in 0..4 {
                            if i != side {
                                self.set_portrait_interrupt(i * 2, 4);
                                self.set_portrait_interrupt(i * 2 + 1, 4);
                            }
                        }
                    }
                    self.set_portrait_interrupt(side * 2, 3);
                    self.set_portrait_interrupt(side * 2 + 1, 3);
                    self.current_portrait = side as u8;
                    let sprite = file.i32_arg(&ins, 1);
                    if sprite >= 0 {
                        if side < 2 {
                            let side_index = usize::try_from(side).unwrap_or(0);
                            let base = host
                                .side_table_303fc
                                .get(side_index)
                                .copied()
                                .unwrap_or(0)
                                .wrapping_add(sprite) as u32
                                as i32;
                            self.set_portrait_sprite(side * 2, base);
                            self.set_portrait_sprite(side * 2 + 1, base.wrapping_add(9));
                        } else {
                            self.set_portrait_sprite(side * 2, sprite);
                            self.set_portrait_sprite(side * 2 + 1, sprite.wrapping_add(6));
                        }
                    }
                    self.color_index = side as u8;
                    self.reset_text = 1;
                }
                FRONT_MESSAGE_OPCODE_SET_TEXT_COLOR_AND_RESET => {
                    self.reset_text = 1;
                    self.color_index = file.u8_arg(&ins, 0);
                }
                FRONT_MESSAGE_OPCODE_LOAD_PORTRAIT_SCRIPTS => {
                    let portrait = i32::from(file.i16_arg(&ins, 0));
                    if portrait < 2 {
                        let side = if self.mode == 0 {
                            portrait
                        } else {
                            1i32.wrapping_sub(portrait)
                        };
                        let side_index = usize::try_from(side).unwrap_or(0);
                        let base = host
                            .side_table_303f8
                            .get(side_index)
                            .copied()
                            .unwrap_or(0);
                        let script = base.wrapping_add(side) as u32 as i32;
                        self.set_portrait_script(side * 2, script);
                        let script = base
                            .wrapping_add(side)
                            .wrapping_add(4) as u32 as i32;
                        self.set_portrait_script(side * 2 + 1, script);
                    } else {
                        self.set_portrait_script(portrait * 2, portrait);
                        self.set_portrait_script(
                            portrait * 2 + 1,
                            portrait.wrapping_add(4),
                        );
                    }
                }
                FRONT_MESSAGE_OPCODE_SET_PORTRAIT_SPRITE => {
                    let portrait = i32::from(file.i16_arg(&ins, 0));
                    let sprite = i32::from(file.i16_arg(&ins, 1));
                    if portrait < 2 {
                        let side = if self.mode == 0 {
                            portrait
                        } else {
                            1 - portrait
                        };
                        let side_index = usize::try_from(side).unwrap_or(0);
                        let base = host
                            .side_table_303fc
                            .get(side_index)
                            .copied()
                            .unwrap_or(0)
                            .wrapping_add(sprite) as u32
                            as i32;
                        self.set_portrait_sprite(side * 2, base);
                        self.set_portrait_sprite(side * 2 + 1, base.wrapping_add(9));
                    } else {
                        self.set_portrait_sprite(portrait * 2, sprite);
                        self.set_portrait_sprite(
                            portrait * 2 + 1,
                            sprite.wrapping_add(6),
                        );
                    }
                }
                FRONT_MESSAGE_OPCODE_DRAW_TEXT_LINE => {
                    let color_index = i32::from(file.i16_arg(&ins, 0));
                    let line = i32::from(file.i16_arg(&ins, 1));
                    if line == 0
                        && self.text_vm_scripts.get(1).copied().unwrap_or(-1) >= 0
                    {
                        self.events.push(FrontMessageEvent::DrawBlankTextLine {
                            vm_index: 1,
                            color: self.text_color(color_index),
                            shadow: self.shadow_color(color_index),
                        });
                    }
                    let text = file.string(&ins, 4).as_bytes().to_vec();
                    if let Ok(index) = usize::try_from(line)
                        && let Some(slot) = self.text_vm_scripts.get_mut(index)
                    {
                        *slot = line;
                    }
                    self.events.push(FrontMessageEvent::DrawTextLine {
                        vm_index: line,
                        script: line,
                        color_index,
                        color: self.text_color(color_index),
                        shadow: self.shadow_color(color_index),
                        font_size: self.glyph_size,
                        text,
                    });
                    self.frames_elapsed = 0;
                }
                FRONT_MESSAGE_OPCODE_DRAW_NEXT_TEXT_LINE => {
                    if self.reset_text != 0 {
                        if self.text_vm_scripts.get(1).copied().unwrap_or(-1) >= 0 {
                            let color_index = i32::from(self.color_index);
                            self.events.push(FrontMessageEvent::DrawBlankTextLine {
                                vm_index: 1,
                                color: self.text_color(color_index),
                                shadow: self.shadow_color(color_index),
                            });
                        }
                        self.text_line_index = 0;
                    }
                    let line = i32::from(self.text_line_index);
                    if let Ok(index) = usize::try_from(line)
                        && let Some(slot) = self.text_vm_scripts.get_mut(index)
                    {
                        *slot = line;
                    }
                    let color_index = i32::from(self.color_index);
                    let text = file.string(&ins, 0).as_bytes().to_vec();
                    self.events.push(FrontMessageEvent::DrawTextLine {
                        vm_index: line,
                        script: line,
                        color_index,
                        color: self.text_color(color_index),
                        shadow: self.shadow_color(color_index),
                        font_size: self.glyph_size,
                        text,
                    });
                    self.frames_elapsed = 0;
                    self.reset_text = 0;
                    self.text_line_index = self.text_line_index.wrapping_add(1);
                }
                FRONT_MESSAGE_OPCODE_WAIT => {
                    if self.skippable != 0 && shared_input.is_held(0x100) != 0 {
                        // Break the switch directly to instruction advance.
                    } else if shared_input.was_pressed(1) != 0
                        && self.frames_elapsed >= self.wait_threshold
                    {
                        self.reset_text = 1;
                        self.wait_threshold = 8;
                    } else if self.frames_elapsed < file.i32_arg(&ins, 0) {
                        self.frames_elapsed = self.frames_elapsed.wrapping_add(1);
                        goto_run_scripts = true;
                        break;
                    } else {
                        self.reset_text = 1;
                        self.wait_threshold = 30;
                    }
                }
                FRONT_MESSAGE_OPCODE_INTERRUPT_PORTRAIT => {
                    let portrait = i32::from(file.i16_arg(&ins, 0));
                    let interrupt = i16::from(file.u8_arg(&ins, 2));
                    self.set_portrait_interrupt(portrait * 2, interrupt);
                    self.set_portrait_interrupt(portrait * 2 + 1, interrupt);
                }
                FRONT_MESSAGE_OPCODE_INCREMENT_IGNORE_WAIT => {
                    self.ignore_wait = self.ignore_wait.wrapping_add(1);
                }
                FRONT_MESSAGE_OPCODE_SET_MUSIC => {
                    let music = file.i32_arg(&ins, 0);
                    if music < 0 {
                        self.events.push(FrontMessageEvent::StopMusic);
                    } else {
                        let music_id = if game_manager.is_game_mode2() {
                            host.neutral_music_id
                        } else {
                            music
                        };
                        self.events
                            .push(FrontMessageEvent::PlayMusic { music: music_id });
                    }
                }
                FRONT_MESSAGE_OPCODE_SHOW_INTRO_GRAPHIC => {
                    let script = host
                        .side_table_303f0
                        .get(1)
                        .copied()
                        .unwrap_or(0)
                        .wrapping_add(4) as u32 as i32;
                    self.events.push(FrontMessageEvent::ShowIntroGraphic { script });
                    self.frames_elapsed = 0;
                }
                FRONT_MESSAGE_OPCODE_INIT_RESULT_BONUS_AND_FADE_MUSIC => {
                    self.events.push(FrontMessageEvent::InitializeResultBonus);
                    self.events
                        .push(FrontMessageEvent::FadeOutMusic { seconds: 4.0 });
                }
                FRONT_MESSAGE_OPCODE_PAUSE_SCRIPT => {
                    goto_run_scripts = true;
                    break;
                }
                FRONT_MESSAGE_OPCODE_TRIGGER_STAGE_TRANSITION => {
                    if game_manager.is_game_mode0() {
                        if self.mode == 0 {
                            self.events
                                .push(FrontMessageEvent::SetSupervisorState { state: 3 });
                        } else {
                            game_manager.menu_state_97c8_active = 1;
                        }
                    } else if game_manager.is_game_mode1() {
                        self.events
                            .push(FrontMessageEvent::SetSupervisorState { state: 3 });
                    } else {
                        game_manager.menu_state_a7a8_active = 1;
                    }
                    goto_run_scripts = true;
                    break;
                }
                FRONT_MESSAGE_OPCODE_FADE_OUT_MUSIC => {
                    self.events
                        .push(FrontMessageEvent::FadeOutMusic { seconds: 4.0 });
                }
                FRONT_MESSAGE_OPCODE_SET_SKIPPABLE => {
                    self.skippable = file.u8_arg(&ins, 0);
                }
                FRONT_MESSAGE_OPCODE_START_SCREEN_FADE => {
                    self.events.push(FrontMessageEvent::StartScreenFade {
                        duration: 300,
                        color: 0x00FF_FFFF,
                        countdown: 302,
                    });
                }
                FRONT_MESSAGE_OPCODE_SET_TEXT_BOX_VISIBLE => {
                    self.text_box_visible = file.u8_arg(&ins, 0);
                }
                FRONT_MESSAGE_OPCODE_START_SECONDARY_TIMER => {
                    self.secondary_timer.set_current(1);
                }
                FRONT_MESSAGE_OPCODE_LOAD_BOTH_FRONT_SIDE_SCRIPT_67 => {
                    self.events.push(FrontMessageEvent::LoadFrontSideScript67);
                }
                FRONT_MESSAGE_OPCODE_SET_PENDING_STAGE_LABEL => {
                    let label = file.i32_arg(&ins, 0);
                    self.events
                        .push(FrontMessageEvent::SetPendingStageLabel { label });
                }
                _ => {}
            }
            self.current_instruction = Some(ins.next_offset());
        }
        if !goto_run_scripts {
            self.timer.tick(game_speed);
        }
        if self.timer.current < 60 && self.skippable != 0 && shared_input.is_held(0x100) != 0 {
            self.timer.set_current(60);
        }
        if self.secondary_timer.current >= 1 {
            if self.secondary_timer.current < 60
                && self.skippable != 0
                && shared_input.is_held(0x100) != 0
            {
                self.timer.set_current(60);
            }
            self.secondary_timer.tick(game_speed);
        }
        0
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::core::unsorted::input::ReplayInputState;

    fn encode_string(s: &[u8]) -> Vec<u8> {
        let mut key = 0x77u8;
        let mut step = 7u8;
        let mut out = Vec::new();
        for &b in s {
            out.push(b ^ key);
            key = key.wrapping_add(step);
            step = step.wrapping_add(0x10);
        }
        out.push(key);
        out
    }

    fn instruction(time: u16, opcode: u8, args: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&time.to_le_bytes());
        out.push(opcode);
        out.push(args.len() as u8);
        out.extend_from_slice(args);
        out
    }

    fn build_message_file(scripts: &[Vec<u8>], weights: &[i32]) -> MessageFile {
        let count = weights.len();
        let table_len = 4 + count * 8;
        let mut offsets = Vec::new();
        let mut cursor = table_len;
        for script in scripts {
            if script.is_empty() {
                offsets.push(0u32);
            } else {
                offsets.push(cursor as u32);
                cursor += script.len();
            }
        }
        let mut data = Vec::new();
        data.extend_from_slice(&(count as i32).to_le_bytes());
        for i in 0..count {
            data.extend_from_slice(&offsets[i].to_le_bytes());
            data.extend_from_slice(&weights[i].to_le_bytes());
        }
        for script in scripts {
            data.extend_from_slice(script);
        }
        MessageFile::parse(data).expect("message file")
    }

    #[test]
    fn setup_and_random_selection_set_initial_state() {
        let script0 = instruction(0, FRONT_MESSAGE_OPCODE_END, &[]);
        let script10 = instruction(0, FRONT_MESSAGE_OPCODE_SET_MUSIC, &[42, 0, 0, 0]);
        let _weights = vec![0; 221];
        let mut primary_scripts = vec![Vec::new(); 12];
        primary_scripts[0] = script0;
        primary_scripts[10] = script10.clone();
        let mut weights_primary = vec![0; 12];
        weights_primary[0] = 1;
        weights_primary[10] = 256;
        let primary = build_message_file(&primary_scripts, &weights_primary);
        let secondary = build_message_file(
            &[instruction(0, FRONT_MESSAGE_OPCODE_INTERRUPT_PORTRAIT, &[0, 0, 7, 0])],
            &[10],
        );
        let mut rt = FrontMessageRuntime::default();
        rt.set_message_files(primary, Some(secondary.clone()));
        rt.setup(0, 0);
        assert_eq!(rt.current_index, 0);
        assert_eq!(rt.mode, 0);
        assert!(!rt.active_secondary);
        assert_eq!(rt.glyph_size, 24);
        assert_eq!(rt.skippable, 1);
        assert_eq!(rt.text_box_visible, 1);
        assert_eq!(rt.current_portrait, 0xFF);
        assert_eq!(rt.text_colors[0], 0x00E8_F0FF);
        assert_eq!(rt.text_vm_scripts, [0, 1]);
        assert_eq!(rt.events.len(), 2);
        assert!(matches!(rt.events[0], FrontMessageEvent::DrawBlankTextLine { vm_index: 0, .. }));

        rt.setup(0, 1);
        assert!(rt.active_secondary);
        assert_eq!(rt.mode, 1);
        let current = rt.current_instruction;
        assert!(current.is_some());
        // Reset back to primary for random selection.
        rt.active_secondary = false;
        let mut weights_primary = vec![0; 221];
        weights_primary[0] = 1;
        weights_primary[10] = 256;
        weights_primary[210] = 256;
        let mut scripts = vec![Vec::new(); 221];
        scripts[10] = script10.clone();
        scripts[210] = instruction(0, FRONT_MESSAGE_OPCODE_SET_SKIPPABLE, &[0]);
        let primary2 = build_message_file(&scripts, &weights_primary);
        rt.set_message_files(primary2, None);
        let mut rng = Rng::new(1);
        rt.setup_random_for_side(0, 1, &mut rng);
        assert_eq!(rt.mode, 0);
        assert_eq!(rt.current_index, 0);
        assert_eq!(rt.current_instruction, Some(4 + 221 * 8));
        assert_eq!(rt.current_portrait, 0xFF);
        assert_eq!(rt.wait_threshold, 6);
    }

    #[test]
    fn update_runs_text_wait_music_and_end_flow() {
        let text = encode_string(b"hi");
        let mut script = Vec::new();
        // color reset to 1
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_SET_TEXT_COLOR_AND_RESET, &[1]));
        // draw next text line
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_DRAW_NEXT_TEXT_LINE, &text));
        // wait 2 frames (argument04 is 32-bit at args offset 0)
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_WAIT, &[2, 0, 0, 0]));
        // set music 5
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_SET_MUSIC, &[5, 0, 0, 0]));
        // screen fade, skippable 0, text box visible 0, interrupt portrait, ignore wait,
        // secondary timer, fade out, END
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_START_SCREEN_FADE, &[]));
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_SET_SKIPPABLE, &[0]));
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_SET_TEXT_BOX_VISIBLE, &[0]));
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_INTERRUPT_PORTRAIT, &[2, 0, 7, 0]));
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_INCREMENT_IGNORE_WAIT, &[]));
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_START_SECONDARY_TIMER, &[]));
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_FADE_OUT_MUSIC, &[]));
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_END, &[]));
        let file = build_message_file(&[script], &[1]);
        let mut rt = FrontMessageRuntime::default();
        rt.set_message_files(file, None);
        rt.setup(0, 0);
        rt.events.clear();
        let input = ReplayInputState::default();
        let mut gm = GameManagerState::default();
        let host = FrontMessageHost::default();
        assert_eq!(rt.update(&input, &mut gm, &host, 1.0), 0);
        assert_eq!(rt.frames_elapsed, 1);
        assert!(rt.events.iter().any(|event| matches!(
            event,
            FrontMessageEvent::DrawTextLine { color_index: 1, text, .. } if text == b"hi"
        )));
        assert_eq!(rt.update(&input, &mut gm, &host, 1.0), 0);
        assert_eq!(rt.frames_elapsed, 2);
        assert!(!rt.events.iter().any(|event| matches!(event, FrontMessageEvent::PlayMusic { .. })));
        assert_eq!(rt.update(&input, &mut gm, &host, 1.0), -1);
        assert_eq!(rt.current_index, -1);
        assert!(rt.events.contains(&FrontMessageEvent::PlayMusic { music: 5 }));
        assert!(rt.events.contains(&FrontMessageEvent::StartScreenFade {
            duration: 300,
            color: 0x00FF_FFFF,
            countdown: 302
        }));
        assert!(rt.events.contains(&FrontMessageEvent::FadeOutMusic { seconds: 4.0 }));
        assert_eq!(rt.skippable, 0);
        assert_eq!(rt.text_box_visible, 0);
        assert_eq!(rt.ignore_wait, 1);
        assert_eq!(rt.message_vm_interrupts[4], 7);
        assert_eq!(rt.message_vm_interrupts[5], 7);
        assert_eq!(rt.secondary_timer.current, 1);
    }

    #[test]
    fn update_portrait_focus_scripts_sprites_and_stage_transition() {
        let mut script = Vec::new();
        // Focus side 0 with sprite arg08=3 and other arg0C=4.
        let mut focus = Vec::new();
        focus.extend_from_slice(&0i32.to_le_bytes());
        focus.extend_from_slice(&3i32.to_le_bytes());
        focus.extend_from_slice(&4i32.to_le_bytes());
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_FOCUS_SIDE_AND_SET_BOTH_PORTRAITS, &focus));
        // Load portrait scripts appears in mode 1 as side 1 -> secondary? use primary mode0
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_LOAD_PORTRAIT_SCRIPTS, &[0, 0, 0, 0]));
        // Set portrait sprite portrait 2 sprite 11.
        let mut sprite = Vec::new();
        sprite.extend_from_slice(&2i16.to_le_bytes());
        sprite.extend_from_slice(&11i16.to_le_bytes());
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_SET_PORTRAIT_SPRITE, &sprite));
        // Trigger stage transition (mode0, game_mode0, mode=0 -> supervisor state3)
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_TRIGGER_STAGE_TRANSITION, &[]));
        // Pause script stops execution before following instruction
        let pause_offset = script.len();
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_PAUSE_SCRIPT, &[]));
        script.extend_from_slice(&instruction(0, FRONT_MESSAGE_OPCODE_SET_PENDING_STAGE_LABEL, &[99, 0, 0, 0]));
        let file = build_message_file(&[script], &[1]);
        let mut rt = FrontMessageRuntime::default();
        rt.set_message_files(file, None);
        rt.setup(0, 0);
        rt.events.clear();
        let input = ReplayInputState::default();
        let mut gm = GameManagerState::default();
        let mut host = FrontMessageHost::default();
        host.side_table_303f8 = [100, 200];
        host.side_table_303fc = [10, 20];
        assert_eq!(rt.update(&input, &mut gm, &host, 1.0), 0);
        assert_eq!(rt.current_portrait, 0);
        assert_eq!(rt.color_index, 0);
        assert_eq!(rt.message_vm_sprites[0], 13);
        assert_eq!(rt.message_vm_sprites[1], 22);
        assert_eq!(rt.message_vm_sprites[2], 24);
        assert_eq!(rt.message_vm_sprites[3], 33);
        assert_eq!(rt.message_vm_scripts[0], 100);
        assert_eq!(rt.message_vm_scripts[1], 104);
        assert_eq!(rt.message_vm_sprites[4], 11);
        assert_eq!(rt.message_vm_sprites[5], 17);
        assert!(rt.events.contains(&FrontMessageEvent::SetSupervisorState { state: 3 }));
        // TRIGGER_STAGE_TRANSITION jumps directly to run_scripts without
        // advancing, so the following Pause/Label instructions do not run.
        assert_eq!(rt.current_instruction, Some(4 + 8 + pause_offset - 4));
        assert!(!rt.events.contains(&FrontMessageEvent::SetPendingStageLabel { label: 99 }));
        assert_eq!(rt.timer.current, 0);
    }
}
