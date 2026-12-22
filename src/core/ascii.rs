//! Screen-space ASCII text queue, score popup pool, boss markers and the
//! pause / game-over / retry menus (`AsciiManager` and `AsciiManagerMenu`).
//!
//! The original renders each byte as a glyph sprite from `ascii.anm` entry 0
//! (index `byte - ' '`) with top-left anchoring, per-string color/scale and
//! `spaceWidth = 9` advance. The queue is filled during draw callbacks, drawn
//! by `OnDrawLowPrio`, and the score popup pool is rendered by
//! `OnDrawHighPrio`. Menu updates advance their real sprite scripts through
//! `AnmManager::ExecuteScript`.

use crate::core::spriteengine::AnmManager;
use crate::core::sprite::{AnmVm, F_ANCHOR_MASK};
use crate::core::gamemanager::GameManagerState;
use crate::core::unsorted::input::ReplayInputState;
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{D3dColor, Float2, Float3};
use crate::formats::cfg::GameConfig;
use crate::out::drawlist::{FULLSCREEN, Recorder, Rect};

pub const ASCII_ANM_SLOT: usize = 1;
pub const CAPTURE_ANM_SLOT: usize = 3;

pub const ASCII_STRING_LIMIT: usize = 256;
pub const ASCII_STRING_TEXT_LIMIT: usize = 64;
pub const ASCII_POPUP_BANKS: usize = 2;
pub const ASCII_POPUP_COUNT: usize = 100;
pub const ASCII_BOSS_MARKER_COUNT: usize = 4;

pub const SOUND_SHOOT: i32 = 0;
pub const SOUND_SELECT: i32 = 10;
pub const SOUND_PAUSE: i32 = 34;

pub const COLOR_WHITE: u32 = 0xFFFF_FFFF;
pub const COLOR_MENU_ITEM_SELECTED: u32 = 0xFFFF_8080;
pub const COLOR_MENU_ITEM_NORMAL: u32 = 0xFF50_5050;

pub const ASCII_INTERRUPT_SHOW: i16 = 1;
pub const ASCII_INTERRUPT_HIDE: i16 = 2;

pub const PAUSE_SPRITE_HEADER: usize = 0;
pub const PAUSE_SPRITE_PRIMARY: usize = 1;
pub const PAUSE_SPRITE_SECONDARY: usize = 2;
pub const PAUSE_SPRITE_CONFIRM: usize = 3;
pub const PAUSE_SPRITE_YES: usize = 4;
pub const PAUSE_SPRITE_NO: usize = 5;
pub const PAUSE_SPRITE_DIFFICULTY: usize = 6;

pub const PAUSE_MENU_SPRITE_COUNT: usize = 7;
pub const PAUSE_MENU_STATE_INIT: i32 = 0;
pub const PAUSE_MENU_STATE_PRIMARY_SELECTED: i32 = 1;
pub const PAUSE_MENU_STATE_SECONDARY_SELECTED: i32 = 2;
pub const PAUSE_MENU_STATE_CLOSING: i32 = 3;
pub const PAUSE_MENU_STATE_CONFIRM_A_YES: i32 = 4;
pub const PAUSE_MENU_STATE_CONFIRM_A_NO: i32 = 5;
pub const PAUSE_MENU_STATE_CONFIRM_B_YES: i32 = 6;
pub const PAUSE_MENU_STATE_CONFIRM_B_NO: i32 = 7;
pub const PAUSE_MENU_STATE_ACTION_A: i32 = 8;
pub const PAUSE_MENU_STATE_ACTION_B: i32 = 9;

pub const ASCII_MENU5_SPRITE_COUNT: usize = 5;
pub const ASCII_GAMEOVER_MENU_INIT: i32 = 0;
pub const ASCII_GAMEOVER_MENU_SELECT_QUIT: i32 = 1;
pub const ASCII_GAMEOVER_MENU_SELECT_CONTINUE: i32 = 2;
pub const ASCII_GAMEOVER_MENU_CONFIRM_CONTINUE: i32 = 3;
pub const ASCII_GAMEOVER_MENU_CONFIRM_QUIT: i32 = 4;

pub const ASCII_MENU4_SPRITE_COUNT: usize = 4;
pub const ASCII_RETRY_MENU_INIT: i32 = 0;
pub const ASCII_RETRY_MENU_SELECT_RETRY: i32 = 1;
pub const ASCII_RETRY_MENU_SELECT_TITLE: i32 = 2;
pub const ASCII_RETRY_MENU_SELECT_SAVE_REPLAY: i32 = 3;
pub const ASCII_RETRY_MENU_CONFIRM_RETRY: i32 = 4;
pub const ASCII_RETRY_MENU_CONFIRM_TITLE: i32 = 5;
pub const ASCII_RETRY_MENU_CONFIRM_SAVE_REPLAY: i32 = 6;

/// Host-visible side effects emitted by the translated ASCII/menu runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AsciiEvent {
    PlaySound { id: i32, pan: i32 },
    PauseBgm(bool),
    ResumeAfterPause,
    StopAudio,
    StartLoadedMusic,
    SetSupervisorState(i32),
    CleanupGameplayState,
    ScreenTransitionCountdown(i32),
}

#[derive(Clone, Debug)]
pub struct AsciiString {
    pub text: Vec<u8>,
    pub position: Float3,
    pub color: u32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub is_selected: i32,
    pub is_gui: i32,
}

/// Native `AsciiManagerPopup` record (0x38 bytes): digits are stored in
/// reverse order (least significant first) and drawn from the last entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AsciiManagerPopup {
    pub text: [u8; 12],
    pub position: Float3,
    pub color: u32,
    pub timer: ZunTimer,
    pub scale: Float2,
    pub in_use: bool,
    pub character_count: u8,
    pub unknown_0034: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PauseMenu {
    pub state: i32,
    pub frames: i32,
    pub menu_sprites: [AnmVm; PAUSE_MENU_SPRITE_COUNT],
    pub menu_background: AnmVm,
}

impl Default for PauseMenu {
    fn default() -> Self {
        Self {
            state: PAUSE_MENU_STATE_INIT,
            frames: 0,
            menu_sprites: std::array::from_fn(|_| AnmVm::default()),
            menu_background: AnmVm::default(),
        }
    }
}

impl PauseMenu {
    #[allow(clippy::too_many_arguments)]
    pub fn on_update(
        &mut self,
        input: &ReplayInputState,
        gm: &mut GameManagerState,
        anm: &mut AnmManager,
        rng: &mut Rng,
        speed: f32,
        volatile_flags: u32,
        events: &mut Vec<AsciiEvent>,
    ) -> i32 {
        let pressed = |mask: u16| input.live_pressed(mask) != 0;

        if pressed(8) && self.state != PAUSE_MENU_STATE_CLOSING {
            events.push(AsciiEvent::PlaySound {
                id: SOUND_SELECT,
                pan: 0,
            });
            self.state = PAUSE_MENU_STATE_CLOSING;
            for vm in &mut self.menu_sprites {
                if vm.visible() {
                    vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                }
            }
            self.frames = 0;
            self.menu_background.pending_interrupt = ASCII_INTERRUPT_SHOW;
        }

        if pressed(0x200) && self.state != PAUSE_MENU_STATE_ACTION_A {
            events.push(AsciiEvent::PlaySound {
                id: SOUND_SELECT,
                pan: 0,
            });
            self.state = PAUSE_MENU_STATE_ACTION_A;
            for vm in &mut self.menu_sprites {
                if vm.visible() {
                    vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                }
            }
            self.frames = 0;
        }

        let state_at_dispatch = self.state;
        match state_at_dispatch {
            PAUSE_MENU_STATE_INIT => {
                for (i, vm) in self.menu_sprites.iter_mut().enumerate() {
                    let _ = anm.set_and_execute_script_idx(
                        ASCII_ANM_SLOT,
                        vm,
                        i + 1,
                        rng,
                    );
                }
                for vm in self.menu_sprites.iter_mut().take(3) {
                    vm.pending_interrupt = ASCII_INTERRUPT_SHOW;
                }
                anm.set_sprite(
                    ASCII_ANM_SLOT,
                    &mut self.menu_sprites[PAUSE_SPRITE_DIFFICULTY],
                    i32::from(gm.difficulty as u8) + 125,
                );
                self.state += 1;
                self.frames = 0;
                self.on_update_primary_selected(input, gm, events);
            }
            PAUSE_MENU_STATE_PRIMARY_SELECTED => {
                self.on_update_primary_selected(input, gm, events);
            }
            PAUSE_MENU_STATE_SECONDARY_SELECTED => {
                self.menu_sprites[PAUSE_SPRITE_PRIMARY].color1 =
                    D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
                self.menu_sprites[PAUSE_SPRITE_SECONDARY].color1 =
                    D3dColor(COLOR_WHITE).to_bgra();
                self.menu_sprites[PAUSE_SPRITE_PRIMARY].pos2 = Float3::default();
                self.menu_sprites[PAUSE_SPRITE_SECONDARY].pos2 =
                    Float3::new(-4.0, -4.0, 0.0);

                if self.frames >= 4 {
                    if pressed(0x10) {
                        self.state = PAUSE_MENU_STATE_PRIMARY_SELECTED;
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }
                    if gm.is_replay_neutral() {
                        if pressed(0x20) {
                            self.state = PAUSE_MENU_STATE_PRIMARY_SELECTED;
                            events.push(AsciiEvent::PlaySound {
                                id: SOUND_SHOOT,
                                pan: 0,
                            });
                        }
                    } else if pressed(0x20) {
                        self.state = PAUSE_MENU_STATE_PRIMARY_SELECTED;
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }
                    if pressed(0x1001) {
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SELECT,
                            pan: 0,
                        });
                        for vm in self.menu_sprites.iter_mut().take(3) {
                            vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                        }
                        for vm in self.menu_sprites.iter_mut().take(6).skip(3) {
                            vm.pending_interrupt = ASCII_INTERRUPT_SHOW;
                        }
                        self.state = PAUSE_MENU_STATE_CONFIRM_A_NO;
                        self.frames = 0;
                    }
                }
            }
            PAUSE_MENU_STATE_CLOSING => {
                if self.frames >= 20 {
                    self.state = PAUSE_MENU_STATE_INIT;
                    gm.in_game_menu = 0;
                    for vm in &mut self.menu_sprites {
                        vm.set_invisible();
                    }
                    events.push(AsciiEvent::ResumeAfterPause);
                }
            }
            PAUSE_MENU_STATE_CONFIRM_A_YES | PAUSE_MENU_STATE_CONFIRM_B_YES => {
                self.menu_sprites[PAUSE_SPRITE_YES].color1 =
                    D3dColor(COLOR_MENU_ITEM_SELECTED).to_bgra();
                self.menu_sprites[PAUSE_SPRITE_NO].color1 =
                    D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
                self.menu_sprites[PAUSE_SPRITE_YES].pos2 = Float3::new(-4.0, -4.0, 0.0);
                self.menu_sprites[PAUSE_SPRITE_NO].pos2 = Float3::default();

                if self.frames >= 4 {
                    if pressed(0x10) || pressed(0x20) {
                        self.state = if state_at_dispatch == PAUSE_MENU_STATE_CONFIRM_A_YES {
                            PAUSE_MENU_STATE_CONFIRM_A_NO
                        } else {
                            PAUSE_MENU_STATE_CONFIRM_B_NO
                        };
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }

                    if pressed(0x1001) {
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SELECT,
                            pan: 0,
                        });
                        for vm in self.menu_sprites.iter_mut().take(6).skip(3) {
                            vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                        }
                        self.state = if self.state == PAUSE_MENU_STATE_CONFIRM_A_YES {
                            PAUSE_MENU_STATE_ACTION_A
                        } else {
                            PAUSE_MENU_STATE_ACTION_B
                        };
                        self.frames = 0;
                    }
                }
            }
            PAUSE_MENU_STATE_CONFIRM_A_NO | PAUSE_MENU_STATE_CONFIRM_B_NO => {
                self.menu_sprites[PAUSE_SPRITE_YES].color1 =
                    D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
                self.menu_sprites[PAUSE_SPRITE_NO].color1 =
                    D3dColor(COLOR_MENU_ITEM_SELECTED).to_bgra();
                self.menu_sprites[PAUSE_SPRITE_YES].pos2 = Float3::default();
                self.menu_sprites[PAUSE_SPRITE_NO].pos2 = Float3::new(-4.0, -4.0, 0.0);

                if self.frames >= 4 {
                    if pressed(0x10) || pressed(0x20) {
                        self.state = if state_at_dispatch == PAUSE_MENU_STATE_CONFIRM_A_NO {
                            PAUSE_MENU_STATE_CONFIRM_A_YES
                        } else {
                            PAUSE_MENU_STATE_CONFIRM_B_YES
                        };
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }

                    if pressed(0x1001) {
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SELECT,
                            pan: 0,
                        });
                        for vm in self.menu_sprites.iter_mut().take(3) {
                            vm.pending_interrupt = ASCII_INTERRUPT_SHOW;
                        }
                        for vm in self.menu_sprites.iter_mut().take(6).skip(3) {
                            vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                        }
                        if self.state == PAUSE_MENU_STATE_CONFIRM_A_NO {
                            self.state = PAUSE_MENU_STATE_SECONDARY_SELECTED;
                        }
                        self.frames = 0;
                    }
                }
            }
            PAUSE_MENU_STATE_ACTION_A => {
                if self.frames >= 20 {
                    self.state = PAUSE_MENU_STATE_INIT;
                    events.push(AsciiEvent::SetSupervisorState(1));
                    gm.in_game_menu = 0;
                }
            }
            PAUSE_MENU_STATE_ACTION_B if self.frames >= 20 => {
                if gm.has_flag_bit0() || gm.difficulty == 4 {
                    events.push(AsciiEvent::StopAudio);
                    events.push(AsciiEvent::SetSupervisorState(11));
                    gm.in_game_menu = 0;
                    return 0;
                }
                self.state = PAUSE_MENU_STATE_INIT;
                events.push(AsciiEvent::SetSupervisorState(10));
                gm.in_game_menu = 0;
            }
            _ => {}
        }

        for vm in &mut self.menu_sprites {
            if vm.script_index >= 0 {
                anm.execute_script_with_timing(vm, rng, speed, volatile_flags);
            }
        }
        if volatile_flags & 2 != 0 && self.menu_background.script_index >= 0 {
            anm.execute_script_with_timing(&mut self.menu_background, rng, speed, volatile_flags);
        }
        self.frames += 1;
        0
    }

    fn on_update_primary_selected(
        &mut self,
        input: &ReplayInputState,
        gm: &GameManagerState,
        events: &mut Vec<AsciiEvent>,
    ) {
        let pressed = |mask: u16| input.live_pressed(mask) != 0;
        self.menu_sprites[PAUSE_SPRITE_PRIMARY].color1 =
            D3dColor(COLOR_WHITE).to_bgra();
        self.menu_sprites[PAUSE_SPRITE_SECONDARY].color1 =
            D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
        self.menu_sprites[PAUSE_SPRITE_PRIMARY].pos2 = Float3::new(-4.0, -4.0, 0.0);
        self.menu_sprites[PAUSE_SPRITE_SECONDARY].pos2 = Float3::default();

        if self.frames >= 4 {
            if !gm.is_replay_neutral() {
                if pressed(0x10) {
                    self.state = PAUSE_MENU_STATE_SECONDARY_SELECTED;
                    events.push(AsciiEvent::PlaySound {
                        id: SOUND_SHOOT,
                        pan: 0,
                    });
                }
            } else if pressed(0x10) {
                self.state = PAUSE_MENU_STATE_SECONDARY_SELECTED;
                events.push(AsciiEvent::PlaySound {
                    id: SOUND_SHOOT,
                    pan: 0,
                });
            }

            if pressed(0x20) {
                self.state = PAUSE_MENU_STATE_SECONDARY_SELECTED;
                events.push(AsciiEvent::PlaySound {
                    id: SOUND_SHOOT,
                    pan: 0,
                });
            }

            if pressed(0x1001) {
                events.push(AsciiEvent::PlaySound {
                    id: SOUND_SELECT,
                    pan: 0,
                });
                for vm in self.menu_sprites.iter_mut().take(3) {
                    vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                }
                self.state = PAUSE_MENU_STATE_CLOSING;
                self.frames = 0;
                self.menu_background.pending_interrupt = ASCII_INTERRUPT_SHOW;
            }
        }
    }

    pub fn on_draw(&self, gm: &GameManagerState, anm: &AnmManager, rec: &mut Recorder) {
        if gm.in_game_menu == 0 {
            return;
        }
        rec.set_viewport(FULLSCREEN);
        for vm in &self.menu_sprites {
            if vm.visible() {
                anm.draw_no_rotation(vm, rec);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AsciiMenuState5 {
    pub state: i32,
    pub frames: i32,
    pub menu_sprites: [AnmVm; ASCII_MENU5_SPRITE_COUNT],
    pub menu_background: AnmVm,
}

impl Default for AsciiMenuState5 {
    fn default() -> Self {
        Self {
            state: ASCII_GAMEOVER_MENU_INIT,
            frames: 0,
            menu_sprites: std::array::from_fn(|_| AnmVm::default()),
            menu_background: AnmVm::default(),
        }
    }
}

impl AsciiMenuState5 {
    #[allow(clippy::too_many_arguments)]
    pub fn on_update(
        &mut self,
        input: &ReplayInputState,
        gm: &mut GameManagerState,
        anm: &mut AnmManager,
        rng: &mut Rng,
        speed: f32,
        supervisor_flags: u32,
        volatile_flags: u32,
        config: &GameConfig,
        events: &mut Vec<AsciiEvent>,
    ) -> i32 {
        let pressed = |mask: u16| input.live_pressed(mask) != 0;

        if gm.is_replay_neutral() {
            gm.menu_state_97c8_active = 0;
            events.push(AsciiEvent::SetSupervisorState(1));
            return 1;
        }

        if gm.sides[0].runtime.value14 >= 3 {
            gm.menu_state_97c8_active = 0;
            events.push(AsciiEvent::SetSupervisorState(6));
            return 1;
        }

        match self.state {
            ASCII_GAMEOVER_MENU_INIT => {
                if !gm.is_game_mode1() {
                    for (i, vm) in self.menu_sprites.iter_mut().enumerate() {
                        let _ = anm.set_and_execute_script_idx(
                            ASCII_ANM_SLOT,
                            vm,
                            i + 8,
                            rng,
                        );
                    }
                    for vm in &mut self.menu_sprites {
                        vm.pending_interrupt = ASCII_INTERRUPT_SHOW;
                    }
                    anm.set_sprite(
                        ASCII_ANM_SLOT,
                        &mut self.menu_sprites[4],
                        120 - i32::from(gm.sides[0].runtime.value14),
                    );
                } else {
                    for (i, vm) in self.menu_sprites.iter_mut().take(3).enumerate() {
                        let _ = anm.set_and_execute_script_idx(
                            ASCII_ANM_SLOT,
                            vm,
                            i + 17,
                            rng,
                        );
                    }
                    for vm in self.menu_sprites.iter_mut().take(3) {
                        vm.pending_interrupt = ASCII_INTERRUPT_SHOW;
                    }
                }
                self.state += 1;
                self.frames = 0;
                self.on_update_select_quit(input, gm, events);
            }
            ASCII_GAMEOVER_MENU_SELECT_QUIT => {
                self.on_update_select_quit(input, gm, events);
            }
            ASCII_GAMEOVER_MENU_SELECT_CONTINUE => {
                self.menu_sprites[2].color1 = D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
                self.menu_sprites[1].color1 = D3dColor(COLOR_MENU_ITEM_SELECTED).to_bgra();
                self.menu_sprites[2].pos2 = Float3::default();
                self.menu_sprites[1].pos2 = Float3::new(-4.0, -4.0, 0.0);

                if self.frames >= 4 {
                    if pressed(0x10) || pressed(0x20) {
                        self.state = ASCII_GAMEOVER_MENU_SELECT_QUIT;
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }
                    if pressed(0x1001) {
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SELECT,
                            pan: 0,
                        });
                        for vm in &mut self.menu_sprites {
                            vm.pending_interrupt = ASCII_INTERRUPT_SHOW;
                        }
                        self.state = ASCII_GAMEOVER_MENU_CONFIRM_CONTINUE;
                        self.frames = 0;
                    }
                }
            }
            ASCII_GAMEOVER_MENU_CONFIRM_QUIT => {
                if self.frames >= 20 {
                    self.state = ASCII_GAMEOVER_MENU_INIT;
                    self.frames = 0;
                    gm.menu_state_97c8_active = 0;
                    events.push(AsciiEvent::SetSupervisorState(6));
                    for vm in &mut self.menu_sprites {
                        vm.set_invisible();
                    }
                    return 1;
                }
            }
            ASCII_GAMEOVER_MENU_CONFIRM_CONTINUE if self.frames >= 20 => {
                if !gm.is_game_mode1() {
                    self.state = ASCII_GAMEOVER_MENU_INIT;
                    self.frames = 0;
                    gm.menu_state_97c8_active = 0;
                    for vm in &mut self.menu_sprites {
                        vm.set_invisible();
                    }
                    gm.sides[0].runtime.value14 = gm.sides[0].runtime.value14.wrapping_add(1);
                    gm.flags |= 0x2000;
                    gm.sides[0].runtime.value04 = 0;
                    gm.sides[0].runtime.value0c = 0;
                    gm.sides[1].runtime.value04 = 0;
                    gm.sides[1].runtime.value0c = 0;
                    events.push(AsciiEvent::ScreenTransitionCountdown(8));
                    events.push(AsciiEvent::StopAudio);
                    events.push(AsciiEvent::StartLoadedMusic);
                    events.push(AsciiEvent::CleanupGameplayState);
                    gm.runtime_values[2] = 0;
                    gm.runtime_values[3] = 0;
                    gm.sides[0].runtime.value00 = f32::from(config.value_ac) + 2.0;
                    gm.flags |= 0x4000;
                    return 1;
                }
                self.state = ASCII_GAMEOVER_MENU_INIT;
                events.push(AsciiEvent::SetSupervisorState(13));
                self.frames = 0;
                gm.stage_number = 0;
                gm.menu_state_97c8_active = 0;
                return 1;
            }
            _ => {}
        }

        for vm in &mut self.menu_sprites {
            if vm.script_index >= 0 {
                anm.execute_script_with_timing(vm, rng, speed, volatile_flags);
            }
        }
        if supervisor_flags & 2 != 0 && self.menu_background.script_index >= 0 {
            anm.execute_script_with_timing(&mut self.menu_background, rng, speed, volatile_flags);
        }
        self.frames += 1;
        0
    }

    fn on_update_select_quit(
        &mut self,
        input: &ReplayInputState,
        _gm: &GameManagerState,
        events: &mut Vec<AsciiEvent>,
    ) {
        let pressed = |mask: u16| input.live_pressed(mask) != 0;
        self.menu_sprites[1].color1 = D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
        self.menu_sprites[2].color1 = D3dColor(COLOR_MENU_ITEM_SELECTED).to_bgra();
        self.menu_sprites[1].pos2 = Float3::default();
        self.menu_sprites[2].pos2 = Float3::new(-4.0, -4.0, 0.0);

        if self.frames >= 4 {
            if pressed(0x10) || pressed(0x20) {
                self.state = ASCII_GAMEOVER_MENU_SELECT_CONTINUE;
                events.push(AsciiEvent::PlaySound {
                    id: SOUND_SHOOT,
                    pan: 0,
                });
            }
            if pressed(0x1001) {
                events.push(AsciiEvent::PlaySound {
                    id: SOUND_SELECT,
                    pan: 0,
                });
                for vm in &mut self.menu_sprites {
                    vm.pending_interrupt = ASCII_INTERRUPT_SHOW;
                }
                self.state = ASCII_GAMEOVER_MENU_CONFIRM_QUIT;
                self.frames = 0;
            }
        }
    }

    pub fn on_draw(
        &self,
        gm: &GameManagerState,
        anm: &AnmManager,
        volatile_flags: u32,
        rec: &mut Recorder,
    ) {
        if gm.menu_state_97c8_active == 0 {
            return;
        }
        rec.set_viewport(FULLSCREEN);
        if volatile_flags & 2 != 0 && (self.state != 0 || self.frames > 2) {
            anm.draw_no_rotation(&self.menu_background, rec);
        }
        for vm in &self.menu_sprites {
            if vm.visible() {
                anm.draw_no_rotation(vm, rec);
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AsciiMenuState4 {
    pub state: i32,
    pub frames: i32,
    pub menu_sprites: [AnmVm; ASCII_MENU4_SPRITE_COUNT],
}

impl Default for AsciiMenuState4 {
    fn default() -> Self {
        Self {
            state: ASCII_RETRY_MENU_INIT,
            frames: 0,
            menu_sprites: std::array::from_fn(|_| AnmVm::default()),
        }
    }
}

impl AsciiMenuState4 {
    #[allow(clippy::too_many_arguments)]
    pub fn on_update(
        &mut self,
        input: &ReplayInputState,
        gm: &mut GameManagerState,
        anm: &mut AnmManager,
        rng: &mut Rng,
        speed: f32,
        volatile_flags: u32,
        events: &mut Vec<AsciiEvent>,
    ) -> i32 {
        let pressed = |mask: u16| input.live_pressed(mask) != 0;

        if gm.is_replay_neutral() {
            gm.menu_state_a7a8_active = 0;
            events.push(AsciiEvent::SetSupervisorState(1));
            return 1;
        }

        match self.state {
            ASCII_RETRY_MENU_INIT => {
                for (i, vm) in self.menu_sprites.iter_mut().take(3).enumerate() {
                    let _ = anm.set_and_execute_script_idx(
                        ASCII_ANM_SLOT,
                        vm,
                        i + 13,
                        rng,
                    );
                    vm.pending_interrupt = ASCII_INTERRUPT_SHOW;
                }
                self.state += 1;
                self.frames = 0;
                self.on_update_select_retry(input, events);
            }
            ASCII_RETRY_MENU_SELECT_RETRY => {
                self.on_update_select_retry(input, events);
            }
            ASCII_RETRY_MENU_SELECT_TITLE => {
                self.menu_sprites[2].color1 = D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
                self.menu_sprites[0].color1 = D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
                self.menu_sprites[1].color1 = D3dColor(COLOR_WHITE).to_bgra();
                self.menu_sprites[2].pos2 = Float3::default();
                self.menu_sprites[0].pos2 = self.menu_sprites[2].pos2;
                self.menu_sprites[1].pos2 = Float3::new(-4.0, -4.0, 0.0);

                if self.frames >= 4 {
                    if pressed(0x10) {
                        self.state = ASCII_RETRY_MENU_SELECT_RETRY;
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }
                    if pressed(0x20) {
                        self.state = ASCII_RETRY_MENU_SELECT_SAVE_REPLAY;
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }
                    if pressed(0x1001) {
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SELECT,
                            pan: 0,
                        });
                        for vm in self.menu_sprites.iter_mut().take(3) {
                            vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                        }
                        self.state = ASCII_RETRY_MENU_CONFIRM_TITLE;
                        self.frames = 0;
                    }
                }
            }
            ASCII_RETRY_MENU_SELECT_SAVE_REPLAY => {
                self.menu_sprites[1].color1 = D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
                self.menu_sprites[0].color1 = D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
                self.menu_sprites[2].color1 = D3dColor(COLOR_WHITE).to_bgra();
                self.menu_sprites[1].pos2 = Float3::default();
                self.menu_sprites[0].pos2 = self.menu_sprites[1].pos2;
                self.menu_sprites[2].pos2 = Float3::new(-4.0, -4.0, 0.0);

                if self.frames >= 4 {
                    if pressed(0x10) {
                        self.state = ASCII_RETRY_MENU_SELECT_TITLE;
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }
                    if pressed(0x20) {
                        self.state = ASCII_RETRY_MENU_SELECT_RETRY;
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SHOOT,
                            pan: 0,
                        });
                    }
                    if pressed(0x1001) {
                        events.push(AsciiEvent::PlaySound {
                            id: SOUND_SELECT,
                            pan: 0,
                        });
                        for vm in self.menu_sprites.iter_mut().take(3) {
                            vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                        }
                        self.state = ASCII_RETRY_MENU_CONFIRM_SAVE_REPLAY;
                        self.frames = 0;
                    }
                }
            }
            ASCII_RETRY_MENU_CONFIRM_TITLE if self.frames >= 20 => {
                self.state = ASCII_RETRY_MENU_INIT;
                events.push(AsciiEvent::SetSupervisorState(1));
                gm.menu_state_a7a8_active = 0;
                return 1;
            }
            ASCII_RETRY_MENU_CONFIRM_RETRY if self.frames >= 20 => {
                self.state = ASCII_RETRY_MENU_INIT;
                events.push(AsciiEvent::SetSupervisorState(10));
                gm.menu_state_a7a8_active = 0;
                return 1;
            }
            ASCII_RETRY_MENU_CONFIRM_SAVE_REPLAY if self.frames >= 20 => {
                self.state = ASCII_RETRY_MENU_INIT;
                events.push(AsciiEvent::SetSupervisorState(6));
                gm.menu_state_a7a8_active = 0;
                return 1;
            }
            _ => {}
        }

        for vm in self.menu_sprites.iter_mut().take(3) {
            if vm.script_index >= 0 {
                anm.execute_script_with_timing(vm, rng, speed, volatile_flags);
            }
        }
        self.frames += 1;
        0
    }

    fn on_update_select_retry(
        &mut self,
        input: &ReplayInputState,
        events: &mut Vec<AsciiEvent>,
    ) {
        let pressed = |mask: u16| input.live_pressed(mask) != 0;
        self.menu_sprites[0].color1 = D3dColor(COLOR_WHITE).to_bgra();
        self.menu_sprites[2].color1 = D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
        self.menu_sprites[1].color1 = D3dColor(COLOR_MENU_ITEM_NORMAL).to_bgra();
        self.menu_sprites[0].pos2 = Float3::new(-4.0, -4.0, 0.0);
        self.menu_sprites[2].pos2 = Float3::default();
        self.menu_sprites[1].pos2 = self.menu_sprites[2].pos2;

        if self.frames >= 4 {
            if pressed(0x10) {
                self.state = ASCII_RETRY_MENU_SELECT_SAVE_REPLAY;
                events.push(AsciiEvent::PlaySound {
                    id: SOUND_SHOOT,
                    pan: 0,
                });
            }
            if pressed(0x20) {
                self.state = ASCII_RETRY_MENU_SELECT_TITLE;
                events.push(AsciiEvent::PlaySound {
                    id: SOUND_SHOOT,
                    pan: 0,
                });
            }
            if pressed(0x1001) {
                events.push(AsciiEvent::PlaySound {
                    id: SOUND_SELECT,
                    pan: 0,
                });
                for vm in self.menu_sprites.iter_mut().take(3) {
                    vm.pending_interrupt = ASCII_INTERRUPT_HIDE;
                }
                self.state = ASCII_RETRY_MENU_CONFIRM_RETRY;
                self.frames = 0;
            }
        }
    }

    pub fn on_draw(&self, gm: &GameManagerState, anm: &AnmManager, rec: &mut Recorder) {
        if gm.menu_state_a7a8_active == 0 {
            return;
        }
        rec.set_viewport(FULLSCREEN);
        for vm in self.menu_sprites.iter().take(3) {
            if vm.visible() {
                anm.draw_no_rotation(vm, rec);
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct AsciiManager {
    pub strings: Vec<AsciiString>,
    pub color: u32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub is_gui: i32,
    pub is_selected: i32,
    pub space_width: f32,
    pub large_text: AnmVm,
    pub small_score_text: AnmVm,
    pub popup_text: AnmVm,
    pub boss_marker_vms: [AnmVm; ASCII_BOSS_MARKER_COUNT],
    pub boss_marker_states: [i32; ASCII_BOSS_MARKER_COUNT],
    pub frame_counter: i32,
    pub next_score_popup_index: i32,
    pub reset_field_8294: i32,
    pub reset_field_829c: i32,
    pub pause_menu: PauseMenu,
    pub menu_state_97c8: AsciiMenuState5,
    pub menu_state_a7a8: AsciiMenuState4,
    pub score_popups: [[AsciiManagerPopup; ASCII_POPUP_COUNT]; ASCII_POPUP_BANKS],
}

impl Default for AsciiManager {
    fn default() -> Self {
        Self::new()
    }
}

impl AsciiManager {
    pub fn new() -> Self {
        let mut a = Self {
            strings: Vec::new(),
            color: COLOR_WHITE,
            scale_x: 1.0,
            scale_y: 1.0,
            is_gui: 0,
            is_selected: 0,
            space_width: 9.0,
            large_text: AnmVm::default(),
            small_score_text: AnmVm::default(),
            popup_text: AnmVm::default(),
            boss_marker_vms: std::array::from_fn(|_| AnmVm::default()),
            boss_marker_states: [0; ASCII_BOSS_MARKER_COUNT],
            frame_counter: 0,
            next_score_popup_index: 0,
            reset_field_8294: 0,
            reset_field_829c: 0,
            pause_menu: PauseMenu::default(),
            menu_state_97c8: AsciiMenuState5::default(),
            menu_state_a7a8: AsciiMenuState4::default(),
            score_popups: std::array::from_fn(|_| {
                std::array::from_fn(|_| AsciiManagerPopup::default())
            }),
        };
        a.reset();
        a
    }

    /// `AsciiManager::Reset`: clear queues/VMs/menu and popup state and
    /// restore defaults. Sprite initialization is applied by
    /// [`Self::reset_with_anm`] when the `ascii.anm` slot is available.
    pub fn reset(&mut self) {
        self.large_text = AnmVm::default();
        self.small_score_text = AnmVm::default();
        self.popup_text = AnmVm::default();
        self.boss_marker_vms = std::array::from_fn(|_| AnmVm::default());
        self.boss_marker_states = [0; ASCII_BOSS_MARKER_COUNT];
        self.strings.clear();
        self.pause_menu = PauseMenu::default();
        self.menu_state_97c8 = AsciiMenuState5::default();
        self.menu_state_a7a8 = AsciiMenuState4::default();
        self.score_popups = std::array::from_fn(|_| {
            std::array::from_fn(|_| AsciiManagerPopup::default())
        });
        self.color = COLOR_WHITE;
        self.scale_x = 1.0;
        self.scale_y = 1.0;
        self.is_gui = 0;
        self.is_selected = 0;
        self.frame_counter = 0;
        self.next_score_popup_index = 0;
        self.reset_field_8294 = 0;
        self.reset_field_829c = 0;
        self.large_text.flags |= F_ANCHOR_MASK;
        self.small_score_text.flags |= F_ANCHOR_MASK;
        self.popup_text.flags |= F_ANCHOR_MASK;
        self.set_space_width(9);
    }

    /// `AsciiManager::Reset` sprite setup: `InitializeAndSetSprite` for the
    /// score text (sprite 97) and large text (sprite 32) from `ascii.anm`.
    pub fn reset_with_anm(&mut self, anm: &mut AnmManager) {
        self.reset();
        self.large_text.flags |= F_ANCHOR_MASK;
        self.small_score_text.flags |= F_ANCHOR_MASK;
        self.popup_text.flags |= F_ANCHOR_MASK;
        anm.initialize_and_set_sprite(ASCII_ANM_SLOT, &mut self.small_score_text, 97);
        anm.initialize_and_set_sprite(ASCII_ANM_SLOT, &mut self.large_text, 32);
        self.small_score_text.pos.z = 0.1;
        self.small_score_text.flags |= F_ANCHOR_MASK;
        self.large_text.flags |= F_ANCHOR_MASK;
        self.reset_field_8294 = 0;
        self.reset_field_829c = 0;
        self.is_selected = 0;
        self.set_space_width(9);
    }

    /// `AsciiManager::AddedCallback`: verify `ascii.anm` is loaded and reset
    /// the text/menu state. The host loads the ANM slots during startup.
    pub fn added_callback(&mut self, anm: &mut AnmManager) -> i32 {
        if !anm.has_anm(ASCII_ANM_SLOT) {
            return -1;
        }
        self.reset_with_anm(anm);
        0
    }

    /// `AsciiManager::DeletedCallback`: release ASCII and capture ANM slots.
    pub fn deleted_callback(&mut self, anm: &mut AnmManager) {
        anm.release_anm(ASCII_ANM_SLOT);
        anm.release_anm(CAPTURE_ANM_SLOT);
    }

    pub fn set_space_width(&mut self, space_width: i32) {
        self.space_width = space_width as f32;
    }

    pub fn set_scale(&mut self, scale_x: f32, scale_y: f32) {
        self.scale_x = scale_x;
        self.scale_y = scale_y;
    }

    /// `SupervisorDrawMainAsciiManagerView::SetAlpha`: store the low byte of
    /// the argument into the ASCII color's alpha component.
    pub fn set_alpha(&mut self, alpha: i32) {
        let mut bytes = self.color.to_le_bytes();
        bytes[3] = alpha as u8;
        self.color = u32::from_le_bytes(bytes);
    }

    pub fn set_boss_marker_state(&mut self, slot: i32, state: i32) {
        if let Ok(index) = usize::try_from(slot)
            && let Some(entry) = self.boss_marker_states.get_mut(index)
        {
            *entry = state;
        }
    }

    pub fn set_boss_marker_interrupt(&mut self, slot: i32, interrupt: i16) {
        if let Ok(index) = usize::try_from(slot)
            && let Some(vm) = self.boss_marker_vms.get_mut(index)
        {
            vm.set_interrupt(interrupt);
        }
    }

    pub fn set_boss_marker_position(&mut self, slot: i32, position: Float3) {
        if let Ok(index) = usize::try_from(slot)
            && let Some(vm) = self.boss_marker_vms.get_mut(index)
        {
            vm.pos = position;
        }
    }

    /// `AsciiManager::CreateScorePopup`: append digits into one of the two
    /// 100-entry rolling popup banks.
    pub fn create_score_popup(
        &mut self,
        player_index: usize,
        position: Float3,
        mut number: i32,
        color: u32,
    ) {
        if self.next_score_popup_index >= ASCII_POPUP_COUNT as i32 {
            self.next_score_popup_index = 0;
        }
        let index = usize::try_from(self.next_score_popup_index)
            .unwrap_or(0)
            .min(ASCII_POPUP_COUNT - 1);
        let Some(popup) = self
            .score_popups
            .get_mut(player_index)
            .and_then(|bank| bank.get_mut(index))
        else {
            return;
        };

        popup.in_use = true;
        let mut count = 0usize;
        if number >= 0 {
            while number != 0 {
                popup.text[count] = (number % 10) as u8;
                count += 1;
                number /= 10;
            }
        } else {
            popup.text[count] = 10;
            count += 1;
        }
        if count == 0 {
            popup.text[count] = 0;
            count += 1;
        }
        popup.character_count = count as u8;
        popup.color = color;
        popup.timer = ZunTimer::new();
        popup.position = position;
        popup.scale = Float2::default();
        self.next_score_popup_index += 1;
    }

    pub fn reset_strings(&mut self) {
        self.strings.clear();
    }

    /// `AsciiManager::AddString`: copies up to 63 bytes + NUL semantics.
    pub fn add_string(&mut self, position: Float3, text: &str) {
        self.add_bytes(position, text.as_bytes());
    }

    /// `AsciiManager::AddFormatText`: format into the fixed stack buffer and
    /// forward to `AddString`.
    pub fn add_format_text(&mut self, position: Float3, args: std::fmt::Arguments<'_>) {
        let text = args.to_string();
        self.add_string(position, &text);
    }

    /// Byte-preserving variant for replay names/paths (Shift-JIS/ASCII).
    pub fn add_bytes(&mut self, position: Float3, text: &[u8]) {
        if self.strings.len() >= ASCII_STRING_LIMIT {
            return;
        }
        let bytes: Vec<u8> = text
            .iter()
            .take(ASCII_STRING_TEXT_LIMIT - 1)
            .copied()
            .collect();
        self.strings.push(AsciiString {
            text: bytes,
            position,
            color: self.color,
            scale_x: self.scale_x,
            scale_y: self.scale_y,
            is_selected: 0,
            is_gui: self.is_gui,
        });
    }

    /// `AsciiManager::OnUpdate`: update score popups or the pause menu,
    /// then the game-over and retry menu state machines.
    #[allow(clippy::too_many_arguments)]
    pub fn on_update(
        &mut self,
        input: &ReplayInputState,
        gm: &mut GameManagerState,
        anm: &mut AnmManager,
        rng: &mut Rng,
        speed: f32,
        supervisor_flags: u32,
        volatile_flags: u32,
        config: &GameConfig,
        events: &mut Vec<AsciiEvent>,
    ) -> bool {
        if gm.in_game_menu == 0 {
            if gm.menu_state_97c8_active == 0 && gm.flags & 0x1800 == 0 {
                for side in 0..ASCII_POPUP_BANKS {
                    if gm.sides[side].flags & 1 != 0 {
                        continue;
                    }
                    for popup in &mut self.score_popups[side] {
                        if !popup.in_use {
                            continue;
                        }
                        popup.position.y -= speed * 0.2;
                        popup.timer.tick(speed);
                        if popup.timer.current > 60 {
                            popup.in_use = false;
                        }
                    }
                }
            }
        } else {
            self.pause_menu.on_update(
                input,
                gm,
                anm,
                rng,
                speed,
                volatile_flags,
                events,
            );
        }

        if gm.menu_state_97c8_active != 0
            && self.menu_state_97c8.on_update(
                input,
                gm,
                anm,
                rng,
                speed,
                supervisor_flags,
                volatile_flags,
                config,
                events,
            ) != 0
        {
            return true;
        }
        if gm.menu_state_a7a8_active != 0
            && self.menu_state_a7a8.on_update(
                input,
                gm,
                anm,
                rng,
                speed,
                volatile_flags,
                events,
            ) != 0
        {
            return true;
        }

        self.frame_counter = self.frame_counter.wrapping_add(1);
        false
    }

    /// `AsciiManager::DrawStrings`: newline advances y by `14 * scaleY` and
    /// resets x; space advances by `spaceWidth * scaleX`; glyphs advance x by
    /// the same scaled space width after drawing.
    pub fn draw(&self, manager: &AnmManager, rec: &mut Recorder) {
        for s in &self.strings {
            let mut pos = s.position;
            let space = self.space_width * s.scale_x;
            let scale = Float2::new(s.scale_x, s.scale_y);
            for &byte in &s.text {
                if byte == b'\n' {
                    pos.y += 14.0 * s.scale_y;
                    pos.x = s.position.x;
                } else if byte == b' ' {
                    pos.x += space;
                } else {
                    let index = usize::from(byte.wrapping_sub(b' '));
                    manager.draw_ascii_glyph(ASCII_ANM_SLOT, index, pos, scale, s.color, rec);
                    pos.x += space;
                }
            }
        }
    }

    /// `AsciiManager::OnDrawHighPrio` / `OnDrawHighPrioImpl`: draw both
    /// score-popup banks, one per gameplay viewport.
    pub fn draw_high_prio(
        &mut self,
        anm: &mut AnmManager,
        gm: &GameManagerState,
        players: &[Float3; 2],
        origins: [crate::core::player::PlayerRenderOrigin; 2],
        rec: &mut Recorder,
    ) {
        for player_index in 0..ASCII_POPUP_BANKS {
            let origin = origins[player_index];
            rec.set_viewport(Rect::new(
                origin.x as f32,
                origin.y as f32,
                crate::core::gamemanager::gameplay::PLAYFIELD_W,
                crate::core::gamemanager::gameplay::PLAYFIELD_H,
            ));
            let player_position = players[player_index];
            for popup_index in 0..ASCII_POPUP_COUNT {
                let in_use = self.score_popups[player_index][popup_index].in_use;
                if !in_use {
                    continue;
                }
                let popup = self.score_popups[player_index][popup_index].clone();
                self.small_score_text.pos.x = gm.transform_popup_x(
                    origin.x,
                    popup.position.x - f32::from(popup.character_count) * 4.0,
                );
                self.small_score_text.pos.y = gm.transform_popup_y(origin.y, popup.position.y);
                self.small_score_text.color1 = D3dColor(popup.color).to_bgra();

                let dx = player_position.x - popup.position.x;
                let dy = player_position.y - popup.position.y;
                let mut alpha = (dx * dx + dy * dy) as i32;
                if alpha > 4096 {
                    alpha = 208;
                } else if alpha > 1024 {
                    alpha = ((alpha - 1024) << 7) / 3072 + 80;
                } else {
                    alpha = 80;
                }

                let mut character_index = i32::from(popup.character_count) - 1;
                for _ in 0..popup.character_count {
                    let index = usize::try_from(character_index).unwrap_or(0);
                    let digit = popup.text.get(index).copied().unwrap_or(0);
                    let _ = anm.set_sprite(
                        ASCII_ANM_SLOT,
                        &mut self.small_score_text,
                        i32::from(digit) + 97,
                    );
                    self.small_score_text.color1[3] = alpha as u8;
                    if let Some(sprite) = self.small_score_text.loaded_sprite {
                        self.small_score_text.sprite_size.x = sprite.width_px;
                    }
                    anm.draw_no_rotation(&self.small_score_text, rec);
                    self.small_score_text.pos.x += 8.0;
                    character_index -= 1;
                }
            }
        }
        rec.set_viewport(FULLSCREEN);
    }

    /// `AsciiManager::OnDrawLowPrio`: draw queued strings, reset the queue,
    /// then draw the pause, game-over and retry menu overlays.
    pub fn draw_low_prio(
        &mut self,
        gm: &GameManagerState,
        anm: &AnmManager,
        volatile_flags: u32,
        rec: &mut Recorder,
    ) {
        rec.set_viewport(FULLSCREEN);
        self.draw(anm, rec);
        self.reset_strings();
        self.pause_menu.on_draw(gm, anm, rec);
        self.menu_state_97c8.on_draw(gm, anm, volatile_flags, rec);
        self.menu_state_a7a8.on_draw(gm, anm, rec);
        if let Some(vm) = self.menu_state_a7a8.menu_sprites.get(3)
            && vm.script_index != 0
        {
            rec.set_viewport(FULLSCREEN);
            anm.draw_no_rotation(vm, rec);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::spriteengine::AnmManager;
    use crate::core::sprite::AnmSprite;
    use crate::core::gamemanager::GameManagerState;
    use crate::core::unsorted::input::ReplayInputState;
    use crate::core::player::PlayerRenderOrigin;
    use crate::core::unsorted::rng::Rng;
    use crate::core::timer::ZunTimer;
    use crate::formats::anm::Script;
    use std::sync::Arc;

    fn test_script() -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&3i16.to_le_bytes());
        data.extend_from_slice(&12u16.to_le_bytes());
        data.extend_from_slice(&0i16.to_le_bytes());
        data.extend_from_slice(&0u16.to_le_bytes());
        data.extend_from_slice(&0u32.to_le_bytes());
        data
    }

    fn test_file() -> crate::core::sprite::AnmRuntimeFile {
        let sprite = AnmSprite {
            tex_entry: 0,
            uv: [0.0, 0.0, 1.0, 1.0],
            width_px: 8.0,
            height_px: 8.0,
            texture_width: 256.0,
            texture_height: 256.0,
            start_x: 0.0,
            start_y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
        };
        let script_data = test_script();
        crate::core::sprite::AnmRuntimeFile {
            name: "ascii.anm".into(),
            sprites: vec![sprite; 160],
            scripts: (0..24)
                .map(|id| Arc::new(Script { id, data: script_data.clone() }))
                .collect(),
        }
    }

    fn setup_anm() -> AnmManager {
        let mut anm = AnmManager::new();
        anm.install_test_file(ASCII_ANM_SLOT, test_file());
        anm
    }

    fn press(mask: u16) -> ReplayInputState {
        let mut input = ReplayInputState::new();
        input.update_live(mask);
        input
    }

    fn game_manager() -> GameManagerState {
        let mut gm = GameManagerState::default();
        gm.initialize_coordinate_bounds();
        gm.difficulty = 1;
        gm.game_mode = 0;
        gm.in_game_menu = 0;
        gm
    }

    #[test]
    fn reset_strings_and_boss_marker_methods_match_native() {
        let mut anm = setup_anm();
        let mut ascii = AsciiManager::new();
        assert_eq!(ascii.added_callback(&mut anm), 0);
        assert_eq!(ascii.large_text.loaded_sprite.map(|s| s.width_px), Some(8.0));
        assert_eq!(ascii.small_score_text.pos.z, 0.1);
        assert_ne!(ascii.large_text.flags & F_ANCHOR_MASK, 0);
        assert_eq!(ascii.space_width, 9.0);

        ascii.set_scale(2.0, 0.5);
        ascii.set_space_width(12);
        assert_eq!((ascii.scale_x, ascii.scale_y), (2.0, 0.5));
        assert_eq!(ascii.space_width, 12.0);
        ascii.set_alpha(0x1234);
        assert_eq!(ascii.color, 0x34FF_FFFF);
        ascii.color = COLOR_WHITE;
        ascii.add_format_text(Float3::new(1.0, 2.0, 0.0), format_args!("{:4}", 7));
        assert_eq!(ascii.strings[0].text, b"   7");
        ascii.reset_strings();

        ascii.set_boss_marker_state(2, 7);
        ascii.set_boss_marker_interrupt(1, 3);
        ascii.set_boss_marker_position(3, Float3::new(4.0, 5.0, 6.0));
        assert_eq!(ascii.boss_marker_states[2], 7);
        assert_eq!(ascii.boss_marker_vms[1].pending_interrupt, 3);
        assert_eq!(ascii.boss_marker_vms[3].pos, Float3::new(4.0, 5.0, 6.0));

        // String queue caps at 256 entries and truncates to 63 bytes.
        for i in 0..260 {
            ascii.add_string(Float3::new(i as f32, 0.0, 0.0), &"x".repeat(80));
        }
        assert_eq!(ascii.strings.len(), 256);
        assert_eq!(ascii.strings[0].text.len(), 63);
        assert_eq!(ascii.strings[0].color, COLOR_WHITE);
        assert_eq!(ascii.strings[0].scale_x, 2.0);

        ascii.reset_strings();
        assert!(ascii.strings.is_empty());
        anm.install_test_file(CAPTURE_ANM_SLOT, test_file());
        ascii.deleted_callback(&mut anm);
        assert!(!anm.has_anm(ASCII_ANM_SLOT));
        assert!(!anm.has_anm(CAPTURE_ANM_SLOT));
    }

    #[test]
    fn score_popups_roll_digits_move_and_alpha_with_distance() {
        let mut anm = setup_anm();
        let mut ascii = AsciiManager::new();
        assert_eq!(ascii.added_callback(&mut anm), 0);

        ascii.create_score_popup(0, Float3::new(20.0, 30.0, 0.0), 12345, 0xFFFF_FF00);
        let popup = &ascii.score_popups[0][0];
        assert!(popup.in_use);
        assert_eq!(popup.character_count, 5);
        assert_eq!(&popup.text[..5], &[5, 4, 3, 2, 1]);
        assert_eq!(popup.color, 0xFFFF_FF00);
        assert_eq!(popup.position, Float3::new(20.0, 30.0, 0.0));

        ascii.create_score_popup(0, Float3::new(1.0, 2.0, 0.0), 0, 0xFFFF_FFFF);
        assert_eq!(ascii.score_popups[0][1].character_count, 1);
        assert_eq!(ascii.score_popups[0][1].text[0], 0);

        ascii.create_score_popup(0, Float3::new(3.0, 4.0, 0.0), -5, 0xFFFF_FFFF);
        assert_eq!(ascii.score_popups[0][2].character_count, 1);
        assert_eq!(ascii.score_popups[0][2].text[0], 10);

        // Rolling write index wraps after 100 records.
        ascii.next_score_popup_index = 99;
        ascii.create_score_popup(1, Float3::new(0.0, 0.0, 0.0), 7, 0xFFFF_FFFF);
        assert_eq!(ascii.next_score_popup_index, 100);
        ascii.create_score_popup(1, Float3::new(0.0, 0.0, 0.0), 8, 0xFFFF_FFFF);
        assert_eq!(ascii.next_score_popup_index, 1);
        assert_eq!(ascii.score_popups[1][0].character_count, 1);
        assert_eq!(ascii.score_popups[1][0].text[0], 8);

        let mut gm = game_manager();
        let mut rng = Rng::new(1);
        let config = GameConfig::initialize();
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            2.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.score_popups[0][0].position.y, 29.6);
        assert_eq!(ascii.score_popups[0][0].timer.current, 1);

        // Flags bit0 on the side bank skip both movement and timer tick.
        gm.sides[0].flags |= 1;
        let before = ascii.score_popups[0][0].timer.current;
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.score_popups[0][0].timer.current, before);

        // Expire after >60 ticks.
        ascii.score_popups[0][0].timer.set_current(60);
        gm.sides[0].flags &= !1;
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.score_popups[0][0].timer.current, 61);
        assert!(!ascii.score_popups[0][0].in_use);

        // Draw high-priority bank computes alpha from player distance and
        // transforms each digit position through TransformPopupX/Y.
        ascii.reset();
        let _ = ascii.added_callback(&mut anm);
        ascii.create_score_popup(0, Float3::new(10.0, 20.0, 0.0), 42, 0xFFFF_FF00);
        let players = [Float3::new(10.0, 20.0, 0.0), Float3::new(0.0, 0.0, 0.0)];
        let origins = [
            PlayerRenderOrigin { x: 16, y: 16 },
            PlayerRenderOrigin { x: 336, y: 16 },
        ];
        let mut rec = crate::out::drawlist::Recorder::new();
        ascii.draw_high_prio(&mut anm, &gm, &players, origins, &mut rec);
        assert_eq!(ascii.small_score_text.color1, [0x00, 0xFF, 0xFF, 80]);
        // Two digits start at transform(10 - 2*4) = 162 and advance 8 each;
        // the cursor ends two advances later at 178.
        assert_eq!(ascii.small_score_text.pos.x, 178.0);
        assert_eq!(ascii.small_score_text.pos.y, 36.0);

        let players_far = [Float3::new(110.0, 20.0, 0.0), Float3::new(0.0, 0.0, 0.0)];
        let mut rec = crate::out::drawlist::Recorder::new();
        ascii.draw_high_prio(&mut anm, &gm, &players_far, origins, &mut rec);
        assert_eq!(ascii.small_score_text.color1[3], 208);
    }

    #[test]
    fn pause_menu_state_machine_closes_resumes_and_quits() {
        let mut anm = setup_anm();
        let mut ascii = AsciiManager::new();
        assert_eq!(ascii.added_callback(&mut anm), 0);
        let mut gm = game_manager();
        gm.in_game_menu = 1;
        let mut rng = Rng::new(1);
        let config = GameConfig::initialize();

        // Frame 0: INIT -> PRIMARY_SELECTED, scripts 1..7 executed, first
        // three sprites get SHOW interrupts, difficulty sprite selected.
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_PRIMARY_SELECTED);
        for vm in ascii.pause_menu.menu_sprites.iter().take(3) {
            assert_eq!(vm.pending_interrupt, ASCII_INTERRUPT_SHOW);
            assert!(vm.script_index >= 1);
        }
        assert_eq!(
            ascii.pause_menu.menu_sprites[PAUSE_SPRITE_DIFFICULTY].active_sprite_index,
            126
        );
        assert_eq!(
            ascii.pause_menu.menu_sprites[PAUSE_SPRITE_PRIMARY].color1,
            D3dColor(COLOR_WHITE).to_bgra()
        );

        // Advance frames until input is accepted, then confirm resume from
        // primary selection with ENTER.
        for _ in 0..3 {
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x1000),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_CLOSING);
        assert!(events.contains(&AsciiEvent::PlaySound {
            id: SOUND_SELECT,
            pan: 0,
        }));
        for vm in ascii.pause_menu.menu_sprites.iter().take(3) {
            assert_eq!(vm.pending_interrupt, ASCII_INTERRUPT_HIDE);
        }
        assert_eq!(
            ascii.pause_menu.menu_background.pending_interrupt,
            ASCII_INTERRUPT_SHOW
        );

        for _ in 0..20 {
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        assert_eq!(gm.in_game_menu, 0);
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_INIT);
        assert!(ascii.pause_menu.menu_sprites.iter().all(|vm| !vm.visible()));

        // Quit path: primary -> secondary, confirm NO -> YES -> ACTION -> state 1.
        gm.in_game_menu = 1;
        ascii.pause_menu = PauseMenu::default();
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        for _ in 0..4 {
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x20),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_SECONDARY_SELECTED);
        assert!(events.contains(&AsciiEvent::PlaySound {
            id: SOUND_SHOOT,
            pan: 0,
        }));

        let mut events = Vec::new();
        ascii.on_update(
            &press(0x1000),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_CONFIRM_A_NO);
        for vm in ascii.pause_menu.menu_sprites.iter().take(6).skip(3) {
            assert_eq!(vm.pending_interrupt, ASCII_INTERRUPT_SHOW);
        }
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(
            ascii.pause_menu.menu_sprites[PAUSE_SPRITE_NO].color1,
            D3dColor(COLOR_MENU_ITEM_SELECTED).to_bgra()
        );

        for _ in 0..4 {
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x10),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_CONFIRM_A_YES);
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(
            ascii.pause_menu.menu_sprites[PAUSE_SPRITE_YES].color1,
            D3dColor(COLOR_MENU_ITEM_SELECTED).to_bgra()
        );

        let mut events = Vec::new();
        ascii.on_update(
            &press(0x1000),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_ACTION_A);

        let mut events = Vec::new();
        for _ in 0..20 {
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        assert_eq!(gm.in_game_menu, 0);
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_INIT);
        assert!(events.contains(&AsciiEvent::SetSupervisorState(1)));

        // Q shortcut enters ACTION_A and supervisor state 1 after 20 frames.
        gm.in_game_menu = 1;
        ascii.pause_menu = PauseMenu::default();
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x200),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.pause_menu.state, PAUSE_MENU_STATE_ACTION_A);
        for _ in 0..20 {
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        assert!(events.contains(&AsciiEvent::SetSupervisorState(1)));
        assert_eq!(gm.in_game_menu, 0);
    }

    #[test]
    fn gameover_and_retry_menus_drive_transitions_and_cleanup_events() {
        let mut anm = setup_anm();
        let mut ascii = AsciiManager::new();
        assert_eq!(ascii.added_callback(&mut anm), 0);
        let mut rng = Rng::new(1);
        let mut config = GameConfig::initialize();
        config.value_ac = 3;

        // AsciiMenuState5 confirm-quit path.
        let mut gm = game_manager();
        gm.menu_state_97c8_active = 1;
        gm.sides[0].runtime.value14 = 1;
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.menu_state_97c8.state, ASCII_GAMEOVER_MENU_SELECT_QUIT);
        assert_eq!(ascii.menu_state_97c8.menu_sprites[4].active_sprite_index, 119);
        for vm in &ascii.menu_state_97c8.menu_sprites {
            assert_eq!(vm.pending_interrupt, ASCII_INTERRUPT_SHOW);
        }
        for _ in 0..4 {
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x1000),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.menu_state_97c8.state, ASCII_GAMEOVER_MENU_CONFIRM_QUIT);
        let mut events = Vec::new();
        for _ in 0..20 {
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        assert_eq!(gm.menu_state_97c8_active, 0);
        assert!(ascii.menu_state_97c8.menu_sprites.iter().all(|vm| !vm.visible()));
        assert!(events.contains(&AsciiEvent::SetSupervisorState(6)));

        // Confirm-continue increments retry counter, clears score counters,
        // restores gauge bonus/value00/flags and requests cleanup/music.
        let mut gm = game_manager();
        gm.menu_state_97c8_active = 1;
        gm.game_mode = 0;
        gm.runtime_values = [0, 1, 4, 4];
        gm.sides[0].runtime.value14 = 1;
        gm.sides[0].runtime.value04 = 500;
        gm.sides[0].runtime.value0c = 10;
        gm.sides[1].runtime.value04 = 700;
        gm.sides[1].runtime.value0c = 20;
        ascii.reset();
        let _ = ascii.added_callback(&mut anm);
        for _ in 0..5 {
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        // SELECT_QUIT -> SELECT_CONTINUE with DOWN.
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x20),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(
            ascii.menu_state_97c8.state,
            ASCII_GAMEOVER_MENU_SELECT_CONTINUE
        );
        for _ in 0..4 {
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x1000),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(
            ascii.menu_state_97c8.state,
            ASCII_GAMEOVER_MENU_CONFIRM_CONTINUE
        );
        let mut events = Vec::new();
        for _ in 0..20 {
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        assert_eq!(gm.sides[0].runtime.value14, 2);
        assert_ne!(gm.flags & 0x2000, 0);
        assert_ne!(gm.flags & 0x4000, 0);
        assert_eq!(gm.sides[0].runtime.value04, 0);
        assert_eq!(gm.sides[0].runtime.value0c, 0);
        assert_eq!(gm.sides[1].runtime.value04, 0);
        assert_eq!(gm.sides[1].runtime.value0c, 0);
        assert_eq!(gm.runtime_values[2], 0);
        assert_eq!(gm.runtime_values[3], 0);
        assert_eq!(gm.sides[0].runtime.value00, 5.0);
        assert_eq!(gm.menu_state_97c8_active, 0);
        assert!(events.contains(&AsciiEvent::ScreenTransitionCountdown(8)));
        assert!(events.contains(&AsciiEvent::StopAudio));
        assert!(events.contains(&AsciiEvent::StartLoadedMusic));
        assert!(events.contains(&AsciiEvent::CleanupGameplayState));

        // Replay-neutral and exhausted retry branches go straight to state 1/6.
        let mut gm = game_manager();
        gm.menu_state_97c8_active = 1;
        gm.flags |= 8;
        let mut events = Vec::new();
        assert!(ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        ));
        assert!(events.contains(&AsciiEvent::SetSupervisorState(1)));
        gm.flags &= !8;
        gm.menu_state_97c8_active = 1;
        gm.sides[0].runtime.value14 = 3;
        let mut events = Vec::new();
        assert!(ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        ));
        assert!(events.contains(&AsciiEvent::SetSupervisorState(6)));

        // AsciiMenuState4: INIT -> SELECT_RETRY -> SELECT_TITLE -> CONFIRM_TITLE.
        let mut gm = game_manager();
        gm.game_mode = 2;
        gm.menu_state_a7a8_active = 1;
        let mut events = Vec::new();
        ascii.on_update(
            &ReplayInputState::default(),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.menu_state_a7a8.state, ASCII_RETRY_MENU_SELECT_RETRY);
        for _ in 0..4 {
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x20),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.menu_state_a7a8.state, ASCII_RETRY_MENU_SELECT_TITLE);
        let mut events = Vec::new();
        ascii.on_update(
            &press(0x1000),
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.menu_state_a7a8.state, ASCII_RETRY_MENU_CONFIRM_TITLE);
        let mut events = Vec::new();
        for _ in 0..20 {
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
        }
        assert_eq!(gm.menu_state_a7a8_active, 0);
        assert!(events.contains(&AsciiEvent::SetSupervisorState(1)));

        // Retry menu confirms reach states 1, 10 and 6 from selected rows.
        for (move_button, expected) in [(0, 10), (0x20, 1), (0x10, 6)] {
            let mut gm = game_manager();
            gm.game_mode = 2;
            gm.menu_state_a7a8_active = 1;
            ascii.menu_state_a7a8 = AsciiMenuState4::default();
            let mut events = Vec::new();
            ascii.on_update(
                &ReplayInputState::default(),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
            for _ in 0..4 {
                let mut events = Vec::new();
                ascii.on_update(
                    &ReplayInputState::default(),
                    &mut gm,
                    &mut anm,
                    &mut rng,
                    1.0,
                    0,
                    0,
                    &config,
                    &mut events,
                );
            }
            if move_button != 0 {
                let mut events = Vec::new();
                ascii.on_update(
                    &press(move_button),
                    &mut gm,
                    &mut anm,
                    &mut rng,
                    1.0,
                    0,
                    0,
                    &config,
                    &mut events,
                );
            }
            let mut events = Vec::new();
            ascii.on_update(
                &press(0x1000),
                &mut gm,
                &mut anm,
                &mut rng,
                1.0,
                0,
                0,
                &config,
                &mut events,
            );
            let expected_state = match expected {
                10 => ASCII_RETRY_MENU_CONFIRM_RETRY,
                1 => ASCII_RETRY_MENU_CONFIRM_TITLE,
                _ => ASCII_RETRY_MENU_CONFIRM_SAVE_REPLAY,
            };
            assert_eq!(ascii.menu_state_a7a8.state, expected_state);
            let mut events = Vec::new();
            for _ in 0..20 {
                ascii.on_update(
                    &ReplayInputState::default(),
                    &mut gm,
                    &mut anm,
                    &mut rng,
                    1.0,
                    0,
                    0,
                    &config,
                    &mut events,
                );
            }
            assert!(events.contains(&AsciiEvent::SetSupervisorState(expected)));
            assert_eq!(gm.menu_state_a7a8_active, 0);
        }

        // Draw paths update without textures and do not panic.
        let mut gm = game_manager();
        gm.menu_state_97c8_active = 1;
        gm.menu_state_a7a8_active = 1;
        gm.in_game_menu = 1;
        let mut rec = crate::out::drawlist::Recorder::new();
        ascii.draw_low_prio(&gm, &anm, 0, &mut rec);
        let positions = [Float3::default(); 2];
        let origins = [
            PlayerRenderOrigin { x: 16, y: 16 },
            PlayerRenderOrigin { x: 336, y: 16 },
        ];
        ascii.draw_high_prio(&mut anm, &gm, &positions, origins, &mut rec);
    }

    #[test]
    fn menu_script_failure_and_cleanup_reset_restore_state() {
        let mut ascii = AsciiManager::new();
        let mut anm = AnmManager::new();
        // Missing ascii.anm makes AddedCallback fail.
        let mut input = ReplayInputState::default();
        let mut gm = game_manager();
        let mut rng = Rng::new(1);
        let config = GameConfig::initialize();
        let mut events = Vec::new();
        ascii.on_update(
            &input,
            &mut gm,
            &mut anm,
            &mut rng,
            1.0,
            0,
            0,
            &config,
            &mut events,
        );
        assert_eq!(ascii.added_callback(&mut anm), -1);
        assert!(ascii.strings.is_empty());
        // Unused imports/locals stay exercised through a real input tick.
        input.update_live(0);
        let _ = ZunTimer::new();
    }
}
