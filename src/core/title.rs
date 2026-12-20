//! TH09 TitleScreen state machine (start menu and options subscreen).
//!
//! Faithful translation of the N0zoM1z0/th09 `TitleScreen.cpp`,
//! `TitleScreenOptions.cpp` and `TitleCalcCallback.cpp`/`TitleDrawCallback.cpp`
//! paths exercised by the main menu. Additional title subscreens are added
//! incrementally on top of this owner.

use crate::core::anm_manager::AnmManager;
use crate::core::anmvm::{AnmVm, F_DRAW_ENABLED};
use crate::core::input::{DOWN, LEFT, RIGHT, UP};
use crate::core::rng::Rng;
use crate::core::types::Float3;
use crate::formats::cfg::GameConfig;
use crate::formats::score::ScoreData;
use crate::formats::sjis;
use crate::out::drawlist::Recorder;

pub const TEXT_ANM_SLOT: usize = 0;
pub const TITLE_ANM_SLOT: usize = 15;
pub const RESULT_TEXT_ANM_SLOT: usize = 17;

pub const TITLE_SCREEN_START_MENU: i32 = 1;
pub const TITLE_SCREEN_DIFFICULTY_STORY: i32 = 2;
pub const TITLE_SCREEN_CHARACTER_STORY: i32 = 3;
pub const TITLE_SCREEN_DIFFICULTY_EXTRA: i32 = 4;
pub const TITLE_SCREEN_CHARACTER_EXTRA: i32 = 5;
pub const TITLE_SCREEN_MODE_SELECT: i32 = 6;
pub const TITLE_SCREEN_DIFFICULTY_MATCH: i32 = 7;
pub const TITLE_SCREEN_MATCH_CHARACTER_SELECT: i32 = 8;
pub const TITLE_SCREEN_OPTIONS: i32 = 9;
pub const TITLE_SCREEN_KEY_CONFIG: i32 = 10;
pub const TITLE_SCREEN_REPLAY_MENU: i32 = 11;
pub const TITLE_SCREEN_MUSIC_ROOM: i32 = 12;
pub const TITLE_SCREEN_RESULT_VIEW: i32 = 13;
pub const TITLE_SCREEN_RESULT_NAME_ENTRY: i32 = 14;
pub const TITLE_SCREEN_REPLAY_SAVE: i32 = 15;
pub const TITLE_SCREEN_NETWORK_LOBBY: i32 = 16;

pub const TITLE_SUBSCREEN_STATE_INIT: i32 = 0;
pub const TITLE_SUBSCREEN_STATE_ACTIVE: i32 = 1;
pub const TITLE_SUBSCREEN_STATE_EXIT_QUIT: i32 = 2;
pub const TITLE_SUBSCREEN_STATE_EXIT_TRANSITION: i32 = 3;

const TITLE_START_MENU_STORY: i32 = 0;
const TITLE_START_MENU_EXTRA: i32 = 1;
const TITLE_START_MENU_MATCH: i32 = 2;
const TITLE_START_MENU_REPLAY: i32 = 3;
const TITLE_START_MENU_PLAYER_DATA: i32 = 4;
const TITLE_START_MENU_MUSIC_ROOM: i32 = 5;
const TITLE_START_MENU_OPTIONS: i32 = 6;
const TITLE_START_MENU_QUIT: i32 = 7;

const TITLE_OPTIONS_ITEM_STARTING_LIVES: i32 = 0;
const TITLE_OPTIONS_ITEM_COLOR_DEPTH: i32 = 1;
const TITLE_OPTIONS_ITEM_BGM_MODE: i32 = 2;
const TITLE_OPTIONS_ITEM_BGM_VOLUME: i32 = 3;
const TITLE_OPTIONS_ITEM_SFX_VOLUME: i32 = 4;
const TITLE_OPTIONS_ITEM_WINDOW_MODE: i32 = 5;
const TITLE_OPTIONS_ITEM_RESET_DEFAULTS: i32 = 6;
const TITLE_OPTIONS_ITEM_KEY_CONFIG: i32 = 7;
const TITLE_OPTIONS_ITEM_QUIT: i32 = 8;

pub const SOUND_SELECT: usize = 10;
pub const SOUND_BACK: usize = 11;
pub const SOUND_MOVE_MENU: usize = 12;
pub const SOUND_SFX_TEST: usize = 29;
pub const SOUND_INVALID_ACTION: usize = 39;

const TITLE_HELP: [&str; 8] = [
    "花映塚モードを開始します",
    "エキストラモードを開始します",
    "対人戦、対CPU戦、ウォッチモードを開始します",
    "リプレイを再生します",
    "記録を見ます",
    "音楽室に入ります",
    "各種設定できます",
    "いろいろと終了します",
];

const TITLE_OPTIONS_HELP: [&str; 9] = [
    "プレイヤーの初期数を変更します。（初期設定　３）",
    "画面の色数を変更します。３２ＢＩＴだと最も綺麗に表示されます。",
    "ＢＧＭの再生方法を変更します。＊現在まだMIDIは未対応です",
    "ＢＧＭの音量を調整します",
    "効果音の音量を調整します",
    "ウィンドウかフルスクリーンか選択します",
    "全て初期設定にします",
    "操作系の設定をします",
    "おいそれと終了します",
];

/// Side effects emitted by the title state machine to the app/audio layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TitleEvent {
    PlaySe { id: usize, pan: i32 },
    PlayMusic(i32),
    StopMusic,
    LoadSurface(&'static str),
    VolumesChanged { bgm: u8, sfx: u8 },
    FullscreenChanged(bool),
    Quit,
}

pub struct TitleScreen {
    pub keyboard_selection: i32,
    pub previous_cursor: i32,
    pub current_screen_state: i32,
    pub state_timer: i32,
    pub screen_frame_counter: i32,
    pub previous_screen: i32,
    pub current_screen: i32,
    pub state_timer2: i32,
    pub idle_frames: i32,
    pub chain_state: i32,
    pub registration_context: i32,
    pub resume_state: i32,
    pub practice_state: i32,
    pub menu_vm_start: i32,
    pub menu_item_count: i32,
    pub options_frame_counter: i32,
    pub options_ui_ready: i32,
    pub option_reset_counter: i32,
    pub config_snapshot: GameConfig,
    pub vms: Vec<AnmVm>,
    pub embedded_vms: Vec<AnmVm>,
    pub current_help_text_vm: Option<usize>,
    pub surface_name: &'static str,
    pub loaded_surface: Option<&'static str>,
}

impl TitleScreen {
    pub fn new() -> Self {
        let mut title = Self {
            keyboard_selection: 0,
            previous_cursor: 0,
            current_screen_state: TITLE_SUBSCREEN_STATE_INIT,
            state_timer: 0,
            screen_frame_counter: 0,
            previous_screen: 0,
            current_screen: 0,
            state_timer2: 0,
            idle_frames: 0,
            chain_state: 1,
            registration_context: 0,
            resume_state: 0,
            practice_state: 0,
            menu_vm_start: 0,
            menu_item_count: 0,
            options_frame_counter: 0,
            options_ui_ready: 0,
            option_reset_counter: 0,
            config_snapshot: GameConfig::initialize(),
            vms: Vec::new(),
            embedded_vms: vec![AnmVm::default(); 57],
            current_help_text_vm: None,
            surface_name: "title/title00.png",
            loaded_surface: None,
        };
        title.current_screen = TITLE_SCREEN_START_MENU;
        title.previous_screen = 0;
        title.chain_state = 0;
        title
    }

    /// `TitleScreen::TitleSetupThread`: load the 14 help/card text VMs, the
    /// result-text sprites, and the initial title surface. Resources
    /// (`text.anm`, `title01.anm`, `resulttext.anm`) are loaded by the app.
    pub fn setup_after_anm(&mut self, manager: &mut AnmManager, rng: &mut Rng) {
        for i in 0..14 {
            let _ = manager.set_and_execute_script_idx(
                TEXT_ANM_SLOT,
                &mut self.embedded_vms[i],
                5,
                rng,
            );
            let active = i32::from(self.embedded_vms[i].active_sprite_index);
            manager.set_sprite(TEXT_ANM_SLOT, &mut self.embedded_vms[i], active + i as i32);
            manager.set_sprite(TEXT_ANM_SLOT, &mut self.embedded_vms[i + 35], i as i32 + 21);
            let y = i as f32 * 16.0;
            self.embedded_vms[i + 35].pos = Float3::new(
                64.0,
                y + if i <= 4 { 352.0 } else { 362.0 },
                0.0,
            );
            self.embedded_vms[i + 35].flags |= 0x1802;
            self.embedded_vms[i + 35].font_width = 15;
            self.embedded_vms[i + 35].font_height = 15;
        }
        self.current_help_text_vm = Some(0);
        self.loaded_surface = None;
        self.surface_name = "title/title00.png";
    }

    pub fn change_current_screen(&mut self, screen: i32) {
        self.previous_screen = self.current_screen;
        self.current_screen = screen;
        self.state_timer = 0;
        self.state_timer2 = 0;
        self.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
        self.screen_frame_counter = 0;
    }

    fn play_se(&self, events: &mut Vec<TitleEvent>, id: usize, pan: i32) {
        events.push(TitleEvent::PlaySe { id, pan });
    }

    fn score_extra_unlocked(score: &ScoreData) -> bool {
        score
            .play_stats
            .character_unlocked
            .get(2)
            .and_then(|row| row.get(12))
            .is_some_and(|&v| v != 0)
    }

    fn move_cursor_vertical(
        &mut self,
        input: &crate::core::input::ReplayInputState,
        count: i32,
        events: &mut Vec<TitleEvent>,
    ) -> i32 {
        if count == 0 {
            return 0;
        }
        if input.is_pressed_scrolling(UP) {
            self.keyboard_selection = self.keyboard_selection.wrapping_sub(1);
            self.play_se(events, SOUND_MOVE_MENU, 0);
            if self.keyboard_selection < 0 {
                self.keyboard_selection = count - 1;
            }
            if self.keyboard_selection >= count {
                self.keyboard_selection = 0;
            }
            return -1;
        } else if input.is_pressed_scrolling(DOWN) {
            self.keyboard_selection = self.keyboard_selection.wrapping_add(1);
            self.play_se(events, SOUND_MOVE_MENU, 0);
            if self.keyboard_selection < 0 {
                self.keyboard_selection = count - 1;
            }
            if self.keyboard_selection >= count {
                self.keyboard_selection = 0;
            }
            return 1;
        }
        0
    }

    fn set_menu_selection_sprites(&mut self, manager: &mut AnmManager, selected: i32, start: i32, count: i32) {
        for index in start..start + count {
            if let Some(vm) = self.vms.get_mut(index as usize) {
                let base = i32::from(vm.base_sprite_index);
                manager.set_sprite(TITLE_ANM_SLOT, vm, base + 1);
                vm.pending_interrupt = 8;
            }
        }
        let selected_index = selected + start;
        if let Some(vm) = self.vms.get_mut(selected_index as usize) {
            let base = i32::from(vm.base_sprite_index);
            manager.set_sprite(TITLE_ANM_SLOT, vm, base);
            vm.pending_interrupt = 7;
        }
    }

    fn update_menu_selection(&mut self, manager: &mut AnmManager) {
        let (selected, start, count) = (self.keyboard_selection, self.menu_vm_start, self.menu_item_count);
        self.set_menu_selection_sprites(manager, selected, start, count);
    }

    fn draw_help_text(
        manager: &AnmManager,
        vm: &mut AnmVm,
        text: &str,
        rec: &mut Recorder,
    ) {
        let encoded = sjis::encode(text);
        manager.draw_text_centered(vm, 0x00FF_F0E0, 0x0030_0000, encoded.as_bytes(), rec);
    }

    /// `TitleCalcCallback`: run the active screen update, then all VM scripts
    /// and the current help VM script every logic frame.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        manager: &mut AnmManager,
        input: &crate::core::input::ReplayInputState,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<TitleEvent>,
    ) -> i32 {
        if self.chain_state != 0 {
            return if self.chain_state == 2 { 4 } else { 1 };
        }
        let result = match self.current_screen {
            TITLE_SCREEN_START_MENU => {
                self.on_update_start_menu(manager, input, config, score, rng, rec, events)
            }
            TITLE_SCREEN_OPTIONS => {
                self.on_update_options(manager, input, config, score, rng, rec, events)
            }
            other => {
                log::warn!("title screen {other} not yet translated");
                1
            }
        };
        manager.execute_script_array(&mut self.vms, rng);
        if let Some(index) = self.current_help_text_vm
            && let Some(vm) = self.embedded_vms.get_mut(index)
        {
            manager.execute_script(vm, rng);
        }
        result
    }

    fn ensure_surface(&mut self, name: &'static str, events: &mut Vec<TitleEvent>) {
        self.surface_name = name;
        if self.loaded_surface != Some(name) {
            self.loaded_surface = Some(name);
            events.push(TitleEvent::LoadSurface(name));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_start_menu(
        &mut self,
        manager: &mut AnmManager,
        input: &crate::core::input::ReplayInputState,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<TitleEvent>,
    ) -> i32 {
        switch_start_menu(
            self,
            manager,
            input,
            config,
            score,
            rng,
            rec,
            events,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_options(
        &mut self,
        manager: &mut AnmManager,
        input: &crate::core::input::ReplayInputState,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<TitleEvent>,
    ) -> i32 {
        switch_options_menu(self, manager, input, config, score, rng, rec, events)
    }

    /// `TitleDrawCallback` for the start menu and options screens.
    pub fn draw(&mut self, manager: &AnmManager, rec: &mut Recorder) {
        if self.chain_state != 0 {
            return;
        }
        manager.draw_surface(0, rec);
        for vm in &mut self.vms {
            if manager.sprite_has_texture(vm) {
                manager.draw_vm_with_offset(vm, rec);
            }
        }
        if let Some(index) = self.current_help_text_vm
            && let Some(vm) = self.embedded_vms.get_mut(index)
        {
            manager.draw_no_rotation(vm, rec);
        }
    }
}

impl Default for TitleScreen {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(clippy::too_many_arguments)]
fn switch_start_menu(
    title: &mut TitleScreen,
    manager: &mut AnmManager,
    input: &crate::core::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<TitleEvent>,
) -> i32 {
    let extra_unlocked = TitleScreen::score_extra_unlocked(score);
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                if matches!(
                    title.previous_screen,
                    0 | 14 | 12 | 15
                ) {
                    events.push(TitleEvent::PlayMusic(0));
                }
                if matches!(
                    title.previous_screen,
                    0 | 13 | 14 | 11 | 15 | 12 | 2 | 4 | 7 | 6
                ) {
                    title.ensure_surface("title/title00.png", events);
                }
                if title.vms.is_empty() {
                    title.vms = vec![AnmVm::default(); 223];
                    manager.execute_anm_idx_array(TITLE_ANM_SLOT, &mut title.vms, 0, rng);
                }
                manager.set_interrupt_array(&mut title.vms, 2);
                manager.execute_script_array(&mut title.vms, rng);
                if !extra_unlocked
                    && let Some(vm) = title.vms.get_mut(2)
                {
                    vm.color1 = [0x40, 0x80, 0x90, 0x30];
                }
                if title.resume_state != 0 {
                    title.keyboard_selection = 0;
                    title.change_current_screen(TITLE_SCREEN_MODE_SELECT);
                    manager.set_interrupt_array(&mut title.vms, 5);
                    return 1;
                }
                title.menu_vm_start = 1;
                title.menu_item_count = 8;
                title.update_menu_selection(manager);
            }
            if title.state_timer2 < 8 {
                let index = title.state_timer2 as usize;
                if let Some(vm) = title.embedded_vms.get_mut(index) {
                    TitleScreen::draw_help_text(manager, vm, TITLE_HELP[index], rec);
                }
                title.state_timer2 += 1;
                return 1;
            }
            title.previous_cursor = -1;
            title.state_timer2 = 0;
            title.state_timer = 0;
            title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            title.idle_frames = 0;
            // fall through to active
            switch_start_menu_active(
                title,
                manager,
                input,
                config,
                score,
                extra_unlocked,
                rng,
                rec,
                events,
            );
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            switch_start_menu_active(
                title,
                manager,
                input,
                config,
                score,
                extra_unlocked,
                rng,
                rec,
                events,
            );
        }
        TITLE_SUBSCREEN_STATE_EXIT_QUIT => {
            if title.state_timer >= 60 {
                title.vms.clear();
                title.state_timer2 = 0;
                events.push(TitleEvent::Quit);
                return 0;
            }
        }
        TITLE_SUBSCREEN_STATE_EXIT_TRANSITION if title.state_timer >= 30 => {
            title.change_current_screen(TITLE_SCREEN_OPTIONS);
            title.keyboard_selection = 0;
            title.config_snapshot = config.clone();
            return 1;
        }
        _ => {}
    }
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer = title.state_timer.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

#[allow(clippy::too_many_arguments)]
fn switch_start_menu_active(
    title: &mut TitleScreen,
    manager: &mut AnmManager,
    input: &crate::core::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    extra_unlocked: bool,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<TitleEvent>,
) -> i32 {
    let moved = title.move_cursor_vertical(input, 8, events);
    if moved != 0 {
        if !extra_unlocked && title.keyboard_selection == 1 {
            title.keyboard_selection = moved + 1;
        }
        title.update_menu_selection(manager);
    }
    if title.previous_cursor != title.keyboard_selection {
        let selected = title.keyboard_selection.clamp(0, 7) as usize;
        title.current_help_text_vm = Some(selected);
        if let Some(vm) = title.embedded_vms.get_mut(selected) {
            vm.pending_interrupt = 1;
        }
    }
    title.previous_cursor = title.keyboard_selection;
    if !extra_unlocked
        && let Some(vm) = title.vms.get_mut(2)
    {
        vm.color1 = [0x40, 0xB0, 0xB0, 0xB0];
    }
    if title.state_timer2 >= 10 {
        if input.current_input != 0 {
            title.idle_frames = 0;
        }
        title.idle_frames = title.idle_frames.wrapping_add(1);
        if title.idle_frames > 1500 {
            // Demo playback was not part of this milestone; keep the menu
            // responsive instead of entering an empty stage.
            title.idle_frames = 0;
        }
        if input.word_06 & 0x1001 != 0 {
            match title.keyboard_selection {
                TITLE_START_MENU_STORY => {
                    title.play_se(events, SOUND_SELECT, 0);
                    if title.keyboard_selection >= 4 {
                        title.keyboard_selection = 2;
                    }
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_STORY);
                    manager.set_interrupt_array(&mut title.vms, 5);
                    return 1;
                }
                TITLE_START_MENU_EXTRA => {
                    if extra_unlocked {
                        title.play_se(events, SOUND_SELECT, 0);
                        if title.keyboard_selection >= 4 {
                            title.keyboard_selection = 2;
                        }
                        title.change_current_screen(TITLE_SCREEN_DIFFICULTY_EXTRA);
                        manager.set_interrupt_array(&mut title.vms, 5);
                        return 1;
                    }
                    title.play_se(events, SOUND_INVALID_ACTION, 0);
                    return 1;
                }
                TITLE_START_MENU_MATCH => {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.keyboard_selection = 0;
                    title.change_current_screen(TITLE_SCREEN_MODE_SELECT);
                    manager.set_interrupt_array(&mut title.vms, 5);
                    return 1;
                }
                TITLE_START_MENU_REPLAY => {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.change_current_screen(TITLE_SCREEN_REPLAY_MENU);
                    manager.set_interrupt_array(&mut title.vms, 5);
                    if let Some(vm) = title
                        .current_help_text_vm
                        .and_then(|i| title.embedded_vms.get_mut(i))
                    {
                        vm.pending_interrupt = 2;
                    }
                    return 1;
                }
                TITLE_START_MENU_MUSIC_ROOM => {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.change_current_screen(TITLE_SCREEN_MUSIC_ROOM);
                    manager.set_interrupt_array(&mut title.vms, 5);
                    if let Some(vm) = title
                        .current_help_text_vm
                        .and_then(|i| title.embedded_vms.get_mut(i))
                    {
                        vm.pending_interrupt = 2;
                    }
                    return 1;
                }
                TITLE_START_MENU_PLAYER_DATA => {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.change_current_screen(TITLE_SCREEN_RESULT_VIEW);
                    manager.set_interrupt_array(&mut title.vms, 5);
                    return 1;
                }
                TITLE_START_MENU_OPTIONS => {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                    title.keyboard_selection = 0;
                    title.state_timer2 = 0;
                    title.state_timer = 0;
                    let _ = title.on_update_options(manager, input, config, score, rng, rec, events);
                    title.set_menu_selection_sprites(manager, i32::from(config.value_ac), 18, 5);
                    title.set_menu_selection_sprites(manager, i32::from(config.value_ad), 21, 2);
                    title.set_menu_selection_sprites(manager, i32::from(config.music_mode), 23, 3);
                    title.set_menu_selection_sprites(manager, i32::from(config.windowed), 34, 2);
                    title.current_screen_state = TITLE_SUBSCREEN_STATE_EXIT_TRANSITION;
                    title.state_timer = 0;
                    title.option_reset_counter = 0;
                    title.keyboard_selection = 0;
                }
                TITLE_START_MENU_QUIT => {
                    title.current_screen_state = TITLE_SUBSCREEN_STATE_EXIT_QUIT;
                    title.state_timer = 0;
                    manager.set_interrupt_array(&mut title.vms, 1);
                }
                _ => {}
            }
        }
        if input.word_06 & 0x000A != 0 {
            let index = (title.keyboard_selection + 1).clamp(0, 222) as usize;
            let base = title
                .vms
                .get(index)
                .map_or(0, |vm| i32::from(vm.base_sprite_index));
            if let Some(vm) = title.vms.get_mut(index) {
                manager.set_sprite(TITLE_ANM_SLOT, vm, base + 1);
            }
            title.keyboard_selection = 7;
            if let Some(vm) = title.vms.get_mut(8) {
                let base = i32::from(vm.base_sprite_index);
                manager.set_sprite(TITLE_ANM_SLOT, vm, base);
            }
            title.play_se(events, SOUND_BACK, 0);
        }
    }
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer = title.state_timer.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

#[allow(clippy::too_many_arguments)]
fn switch_options_menu(
    title: &mut TitleScreen,
    manager: &mut AnmManager,
    input: &crate::core::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<TitleEvent>,
) -> i32 {
    if title.current_screen_state == TITLE_SUBSCREEN_STATE_INIT {
        if title.state_timer2 == 0 {
            manager.set_interrupt_array(&mut title.vms, 3);
            manager.execute_script_array(&mut title.vms, rng);
            title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
            title.state_timer = 0;
            title.previous_cursor = -1;
            title.menu_item_count = 9;
            title.menu_vm_start = 9;
            title.update_menu_selection(manager);
            title.options_ui_ready = 1;
        }
        title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
        for (i, text) in TITLE_OPTIONS_HELP.iter().enumerate() {
            if let Some(vm) = title.embedded_vms.get_mut(i) {
                TitleScreen::draw_help_text(manager, vm, text, rec);
            }
        }
    }
    // TITLE_OPTIONS_STATE_ACTIVE (also reached by fallthrough above).
    update_option_volume_sprites(title, manager, config);
    let moved = title.move_cursor_vertical(input, 9, events);
    if moved != 0 {
        title.update_menu_selection(manager);
    }
    if title.previous_cursor != title.keyboard_selection {
        let selected = title.keyboard_selection.clamp(0, 8) as usize;
        title.current_help_text_vm = Some(selected);
        if let Some(vm) = title.embedded_vms.get_mut(selected) {
            vm.pending_interrupt = 1;
        }
    }
    title.previous_cursor = title.keyboard_selection;

    if title.state_timer2 < 4 {
        title.options_frame_counter = title.options_frame_counter.wrapping_add(1);
        title.state_timer = title.state_timer.wrapping_add(1);
        title.state_timer2 = title.state_timer2.wrapping_add(1);
        return 1;
    }

    let left_scroll = input.is_pressed_scrolling(LEFT);
    if left_scroll {
        let mut handled = true;
        match title.keyboard_selection {
            TITLE_OPTIONS_ITEM_STARTING_LIVES => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                config.value_ac = if config.value_ac == 0 { 2 } else { config.value_ac - 1 };
                title.set_menu_selection_sprites(manager, i32::from(config.value_ac), 18, 3);
            }
            TITLE_OPTIONS_ITEM_COLOR_DEPTH => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                config.value_ad = if config.value_ad == 0 { 1 } else { config.value_ad - 1 };
                title.set_menu_selection_sprites(manager, i32::from(config.value_ad), 21, 2);
            }
            TITLE_OPTIONS_ITEM_BGM_MODE => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                events.push(TitleEvent::StopMusic);
                config.music_mode = if config.music_mode == 0 { 1 } else { config.music_mode - 1 };
                events.push(TitleEvent::PlayMusic(0));
                title.set_menu_selection_sprites(manager, i32::from(config.music_mode), 23, 3);
            }
            TITLE_OPTIONS_ITEM_WINDOW_MODE => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                config.windowed = if config.windowed == 0 { 1 } else { config.windowed - 1 };
                title.set_menu_selection_sprites(manager, i32::from(config.windowed), 34, 2);
            }
            _ => handled = false,
        }
        if handled {
            title.play_se(events, SOUND_MOVE_MENU, 0);
        }
    }
    adjust_option_volumes(title, input, config, events, 4);

    if input.is_pressed_scrolling(RIGHT) {
        let mut handled = true;
        match title.keyboard_selection {
            TITLE_OPTIONS_ITEM_STARTING_LIVES => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                config.value_ac = if config.value_ac >= 2 { 0 } else { config.value_ac + 1 };
                title.set_menu_selection_sprites(manager, i32::from(config.value_ac), 18, 3);
            }
            TITLE_OPTIONS_ITEM_COLOR_DEPTH => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                config.value_ad = if config.value_ad >= 1 { 0 } else { config.value_ad + 1 };
                title.set_menu_selection_sprites(manager, i32::from(config.value_ad), 21, 2);
            }
            TITLE_OPTIONS_ITEM_BGM_MODE => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                events.push(TitleEvent::StopMusic);
                config.music_mode = if config.music_mode >= 1 { 0 } else { config.music_mode + 1 };
                events.push(TitleEvent::PlayMusic(0));
                title.set_menu_selection_sprites(manager, i32::from(config.music_mode), 23, 3);
            }
            TITLE_OPTIONS_ITEM_WINDOW_MODE => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                config.windowed = if config.windowed >= 1 { 0 } else { config.windowed + 1 };
                title.set_menu_selection_sprites(manager, i32::from(config.windowed), 34, 2);
            }
            _ => handled = false,
        }
        if handled {
            title.play_se(events, SOUND_MOVE_MENU, 0);
        }
    }

    adjust_option_volumes(title, input, config, events, 1);
    events.push(TitleEvent::VolumesChanged {
        bgm: config.music_volume,
        sfx: config.sfx_volume,
    });

    if title.keyboard_selection >= TITLE_OPTIONS_ITEM_BGM_VOLUME
        && title.keyboard_selection <= TITLE_OPTIONS_ITEM_SFX_VOLUME
        && title.state_timer2 % 50 == 0
    {
        title.play_se(events, SOUND_SFX_TEST, 0);
    }
    title.options_frame_counter = 0;

    if input.word_06 & 0x1001 != 0 {
        match title.keyboard_selection {
            TITLE_OPTIONS_ITEM_RESET_DEFAULTS => {
                config.value_ac = 0;
                config.music_mode = 1;
                config.play_sounds = 1;
                title.play_se(events, SOUND_SELECT, 0);
                title.set_menu_selection_sprites(manager, i32::from(config.value_ac), 18, 3);
                title.set_menu_selection_sprites(manager, i32::from(config.value_ad), 21, 2);
                title.set_menu_selection_sprites(manager, i32::from(config.music_mode), 23, 3);
                title.set_menu_selection_sprites(manager, i32::from(config.windowed), 34, 2);
            }
            TITLE_OPTIONS_ITEM_KEY_CONFIG => {
                title.keyboard_selection = 0;
                title.change_current_screen(TITLE_SCREEN_KEY_CONFIG);
                title.play_se(events, SOUND_SELECT, 0);
                return 1;
            }
            TITLE_OPTIONS_ITEM_QUIT => {
                return options_leave(title, manager, input, config, score, rng, rec, events);
            }
            _ => {}
        }
    }
    if input.word_06 & 0x000A != 0 {
        if title.keyboard_selection == TITLE_OPTIONS_ITEM_QUIT {
            return options_leave(title, manager, input, config, score, rng, rec, events);
        }
        let index = title.keyboard_selection.clamp(0, 8) as usize + 9;
        let base = title.vms.get(index).map_or(0, |vm| i32::from(vm.base_sprite_index));
        if let Some(vm) = title.vms.get_mut(index) {
            manager.set_sprite(TITLE_ANM_SLOT, vm, base + 1);
        }
        title.keyboard_selection = 8;
        if let Some(vm) = title.vms.get_mut(17) {
            let base = i32::from(vm.base_sprite_index);
            manager.set_sprite(TITLE_ANM_SLOT, vm, base);
        }
        title.play_se(events, SOUND_BACK, 0);
    }
    title.options_frame_counter = title.options_frame_counter.wrapping_add(1);
    title.state_timer = title.state_timer.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

#[allow(clippy::too_many_arguments)]
fn options_leave(
    title: &mut TitleScreen,
    manager: &mut AnmManager,
    input: &crate::core::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<TitleEvent>,
) -> i32 {
    title.keyboard_selection = TITLE_START_MENU_OPTIONS;
    title.change_current_screen(TITLE_SCREEN_START_MENU);
    let _ = switch_start_menu(title, manager, input, config, score, rng, rec, events);
    title.play_se(events, SOUND_BACK, 0);
    if title.config_snapshot.value_ad != config.value_ad
        || title.config_snapshot.windowed != config.windowed
    {
        events.push(TitleEvent::FullscreenChanged(config.windowed == 0));
        return 5;
    }
    1
}

fn update_option_volume_sprites(title: &mut TitleScreen, manager: &mut AnmManager, config: &GameConfig) {
    let bgm = config.music_volume as i8;
    let sfx = config.sfx_volume as i8;
    set_option_digits(title, manager, bgm, [26, 27, 28], 29);
    set_option_digits(title, manager, sfx, [30, 31, 32], 0);
}

fn set_option_digits(
    title: &mut TitleScreen,
    manager: &mut AnmManager,
    value: i8,
    digits: [usize; 3],
    colon: usize,
) {
    let set_alpha = |vm: &mut AnmVm, on: bool| {
        if on {
            vm.color1[crate::core::anmvm::A] = 0xFF;
            vm.flags |= F_DRAW_ENABLED;
        } else {
            vm.color1[crate::core::anmvm::A] = 0;
            vm.flags &= !F_DRAW_ENABLED;
        }
    };
    if let Some(vm) = title.vms.get_mut(digits[0]) {
        let base = i32::from(vm.base_sprite_index);
        manager.set_sprite(TITLE_ANM_SLOT, vm, base);
        set_alpha(vm, value >= 100);
    }
    if let Some(vm) = title.vms.get_mut(digits[1]) {
        let base = i32::from(vm.base_sprite_index);
        if value >= 10 {
            manager.set_sprite(TITLE_ANM_SLOT, vm, base + (i32::from(value) / 10 % 10) * 2);
            set_alpha(vm, true);
        } else {
            set_alpha(vm, false);
        }
    }
    if let Some(vm) = title.vms.get_mut(digits[2]) {
        let base = i32::from(vm.base_sprite_index);
        manager.set_sprite(
            TITLE_ANM_SLOT,
            vm,
            base + (i32::from(value) % 10) * 2,
        );
    }
    if colon != 0
        && let Some(vm) = title.vms.get_mut(colon)
    {
        let base = i32::from(vm.base_sprite_index);
        manager.set_sprite(TITLE_ANM_SLOT, vm, base);
    }
}

fn adjust_option_volumes(
    title: &mut TitleScreen,
    input: &crate::core::input::ReplayInputState,
    config: &mut GameConfig,
    events: &mut Vec<TitleEvent>,
    step: u8,
) {
    if input.word_06 & LEFT != 0 {
        match title.keyboard_selection {
            TITLE_OPTIONS_ITEM_BGM_VOLUME => {
                config.music_volume = config.music_volume.wrapping_sub(step);
                if (config.music_volume as i8) < 0 {
                    config.music_volume = 0;
                }
            }
            TITLE_OPTIONS_ITEM_SFX_VOLUME => {
                config.sfx_volume = config.sfx_volume.wrapping_sub(step);
                if (config.sfx_volume as i8) < 0 {
                    config.sfx_volume = 0;
                }
            }
            _ => return,
        }
        events.push(TitleEvent::VolumesChanged {
            bgm: config.music_volume,
            sfx: config.sfx_volume,
        });
    }
    if input.word_06 & RIGHT != 0 {
        match title.keyboard_selection {
            TITLE_OPTIONS_ITEM_BGM_VOLUME => {
                if (config.music_volume as i8) < 100 {
                    config.music_volume = config.music_volume.wrapping_add(step);
                }
            }
            TITLE_OPTIONS_ITEM_SFX_VOLUME => {
                if (config.sfx_volume as i8) < 100 {
                    config.sfx_volume = config.sfx_volume.wrapping_add(step);
                }
            }
            _ => return,
        }
        events.push(TitleEvent::VolumesChanged {
            bgm: config.music_volume,
            sfx: config.sfx_volume,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::input::{DOWN, ENTER, PAUSE, RIGHT};

    struct Harness {
        mgr: AnmManager,
        title: TitleScreen,
        config: GameConfig,
        score: ScoreData,
        rng: Rng,
        rec: Recorder,
        input: crate::core::input::ReplayInputState,
        events: Vec<TitleEvent>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                mgr: AnmManager::new(),
                title: TitleScreen::new(),
                config: GameConfig::initialize(),
                score: ScoreData::default(),
                rng: Rng::new(1),
                rec: Recorder::new(),
                input: crate::core::input::ReplayInputState::new(),
                events: Vec::new(),
            }
        }

        fn step(&mut self, keys: u16) {
            self.input.update_live(keys);
            self.title.update(
                &mut self.mgr,
                &self.input,
                &mut self.config,
                &self.score,
                &mut self.rng,
                &mut self.rec,
                &mut self.events,
            );
        }

        fn tap(&mut self, keys: u16) {
            self.step(keys);
            self.step(0);
        }

        fn run(&mut self, frames: usize) {
            for _ in 0..frames {
                self.step(0);
            }
        }
    }

    #[test]
    fn start_menu_skips_locked_extra_and_opens_options() {
        let mut h = Harness::new();
        h.run(9);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_START_MENU);
        assert_eq!(h.title.current_screen_state, TITLE_SUBSCREEN_STATE_ACTIVE);
        assert_eq!(h.title.vms.len(), 223);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 2, "locked Extra is skipped");
        for _ in 0..4 {
            h.tap(DOWN);
        }
        assert_eq!(h.title.keyboard_selection, TITLE_START_MENU_OPTIONS);
        h.run(8);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen_state, TITLE_SUBSCREEN_STATE_EXIT_TRANSITION);
        h.run(32);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_OPTIONS);
        h.run(5);
        assert_eq!(h.title.current_screen_state, TITLE_SUBSCREEN_STATE_ACTIVE);
        h.tap(RIGHT);
        assert_eq!(h.config.value_ac, 1);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 1);
        h.tap(LEFT);
        assert_eq!(h.config.value_ad, 1);
        h.tap(PAUSE);
        assert_eq!(h.title.keyboard_selection, TITLE_OPTIONS_ITEM_QUIT);
        h.tap(PAUSE);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_START_MENU);
        assert_eq!(h.title.keyboard_selection, TITLE_START_MENU_OPTIONS);
        assert!(h.events.contains(&TitleEvent::FullscreenChanged(true)));
        h.title.draw(&h.mgr, &mut h.rec);
    }

    #[test]
    fn options_volume_step_and_quit_event() {
        let mut h = Harness::new();
        h.title.current_screen = TITLE_SCREEN_OPTIONS;
        h.title.previous_screen = TITLE_SCREEN_START_MENU;
        h.title.vms = vec![AnmVm::default(); 223];
        h.title.menu_vm_start = 9;
        h.title.menu_item_count = 9;
        h.run(5);
        h.tap(DOWN);
        h.tap(DOWN);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, TITLE_OPTIONS_ITEM_BGM_VOLUME);
        assert_eq!(h.config.music_volume, 100);
        h.tap(LEFT);
        assert_eq!(h.config.music_volume, 95);
        h.tap(RIGHT);
        assert_eq!(h.config.music_volume, 100);
        for _ in 0..5 {
            h.tap(DOWN);
        }
        assert_eq!(h.title.keyboard_selection, TITLE_OPTIONS_ITEM_QUIT);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_START_MENU);
        assert_eq!(h.title.keyboard_selection, TITLE_START_MENU_OPTIONS);
    }
}
