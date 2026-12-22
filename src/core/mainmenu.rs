//! TH09 MainMenu state machine (start menu and options subscreen).
//!
//! Faithful translation of the N0zoM1z0/th09 `MainMenu.cpp`,
//! `TitleScreenOptions.cpp` and `TitleCalcCallback.cpp`/`TitleDrawCallback.cpp`
//! paths exercised by the main menu. Additional title subscreens are added
//! incrementally on top of this owner.

use crate::core::spriteengine::SpriteEngine;
use crate::core::sprite::{Sprite, B, F_DRAW_ENABLED, G, R, SLOT_POS, SLOT_RGB1};
use crate::core::ascii::AsciiText;
use crate::core::gamemanager::GameManager;
use crate::core::unsorted::input::{DOWN, FOCUS, LEFT, RIGHT, UP};
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::Float3;
use crate::formats::cfg::{ControllerBinding, GameConfig};
use crate::formats::replay::Replay;
use crate::formats::score::{ScoreData, ScoreRecord};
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
pub const SOUND_EXTEND: usize = 28;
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

const TITLE_KEY_CONFIG_HELP: [&str; 10] = [
    "１Ｐ、２Ｐを選択します",
    "PAD1,2:パッド使用、Full,Left,Right:キーボード使用",
    "チャージボタンの動作、Slow:低速移動、Charge:チャージ",
    "ショットボタンを設定します",
    "ボムボタンを設定します",
    "低速、及びチャージボタンを設定します",
    "メッセージスキップボタンを設定します",
    "ポーズボタンを設定します",
    "初期設定に戻します",
    "おおよそ終了します",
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


const TITLE_BGM_NOT_UNLOCKED_WARNING: [&str; 8] = [
    " ***** 注意 ***** ",
    "  この曲はまだゲーム中で再生されたことがありません。",
    "  一応聴くことは出来ますが、曲名とコメントは見ることができません。",
    " ",
    " ",
    " ",
    " ",
    " ",
];

const TITLE_REPLAY_CHARACTER_NAMES: [&str; 17] = [
    "Reimu   ",
    "Marisa  ",
    "Sakuya  ",
    "Youmu   ",
    "Reisen  ",
    "Cirno   ",
    "Lyrica",
    "Mystia  ",
    "Tewi    ",
    "Yuka    ",
    "Aya     ",
    "Medicine",
    "Komachi ",
    "Sikieiki",
    "Marlin  ",
    "Lunasa  ",
    "     ",
];

const TITLE_REPLAY_DIFFICULTY_NAMES: [&str; 5] = [
    "Easy   ",
    "Normal ",
    "Hard   ",
    "Lunatic",
    "Extra  ",
];

const TITLE_REPLAY_MODE_NAMES: [&str; 2] = ["Story Mode", "Extra Mode"];

const TITLE_REPLAY_MATCH_NAMES: [&str; 4] = [
    "Human vs Human",
    "Human vs Com",
    "Com vs Human",
    "Com vs Com",
];

/// One `sprt/musiccmt.txt` descriptor.  `path`/`title` keep vanilla Shift-JIS
/// bytes so formatting into the 512×512 text strips matches the original.
#[derive(Clone, Debug, Default)]
pub struct MusicTune {
    pub path: Vec<u8>,
    pub title: Vec<u8>,
    pub descriptions: Vec<Vec<u8>>,
}

/// Side effects emitted by the title state machine to the app/audio layer.
#[derive(Clone, Debug, PartialEq)]
pub enum MainMenuEvent {
    PlaySe { id: usize, pan: i32 },
    PlayMusic(i32),
    StopMusic,
    LoadSurface(&'static str),
    VolumesChanged { bgm: u8, sfx: u8 },
    FullscreenChanged(bool),
    PlayAudio(String),
    PauseMusic(bool),
    FadeOutMusic,
    SaveScore(Vec<u8>),
    SaveReplay { path: String, name: [u8; 9] },
    ReloadReplays,
    PrepareNetwork,
    StartGame(Box<GameManager>),
    Quit,
}

pub struct MainMenu {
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
    pub vms: Vec<Sprite>,
    pub embedded_vms: Vec<Sprite>,
    pub current_help_text_vm: Option<usize>,
    pub surface_name: &'static str,
    pub loaded_surface: Option<&'static str>,
    pub gm: GameManager,
    pub side0_character_cursor: i32,
    pub side1_character_cursor: i32,
    pub side0_character_confirmed: i32,
    pub side1_character_confirmed: i32,
    pub side0_character_setting: i32,
    pub side1_character_setting: i32,
    pub character_setting_input_active: i32,
    pub screen16_entries: [i8; 16],
    pub finished: bool,
    pub key_config_side: i32,
    pub key_config_ui_ready: i32,
    pub key_config_mapping: [ControllerBinding; 6],
    pub last_controller_button: i16,
    pub music_tracks: Vec<MusicTune>,
    pub music_selected_song_index: i32,
    pub music_listing_offset: i32,
    pub music_paused: i32,
    pub ascii: AsciiText,
    pub replay_slots: Vec<Option<Replay>>,
    pub replay_paths: Vec<Option<String>>,
    pub selected_replay: i32,
    pub replay_slot_count: i32,
    pub name_bank_index: i32,
    pub name_slot_index: i32,
    pub replay_name_cursor: i32,
    pub title_result_unlock_step: i32,
    pub result_score_record: ScoreRecord,
    pub replay_name: [u8; 9],
}

impl MainMenu {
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
            embedded_vms: vec![Sprite::default(); 57],
            current_help_text_vm: None,
            surface_name: "title/title00.png",
            loaded_surface: None,
            gm: GameManager::default(),
            side0_character_cursor: 0,
            side1_character_cursor: 0,
            side0_character_confirmed: 0,
            side1_character_confirmed: 0,
            side0_character_setting: 10,
            side1_character_setting: 10,
            character_setting_input_active: 0,
            screen16_entries: [-1; 16],
            finished: false,
            key_config_side: 0,
            key_config_ui_ready: 0,
            key_config_mapping: GameConfig::initialize().bindings,
            last_controller_button: 32,
            music_tracks: Vec::new(),
            music_selected_song_index: 0,
            music_listing_offset: 0,
            music_paused: 0,
            ascii: AsciiText::new(),
            replay_slots: vec![None; 50],
            replay_paths: vec![None; 50],
            selected_replay: 0,
            replay_slot_count: 50,
            name_bank_index: 0,
            name_slot_index: 0,
            replay_name_cursor: 0,
            title_result_unlock_step: 0,
            result_score_record: ScoreRecord::default_for(0, 0, 0),
            replay_name: *b"--------\0",
        };
        title.current_screen = TITLE_SCREEN_START_MENU;
        title.previous_screen = 0;
        title.chain_state = 0;
        title
    }

    /// `MainMenu::TitleSetupThread`: load the 14 help/card text VMs, the
    /// result-text sprites, and the initial title surface. Resources
    /// (`text.anm`, `title01.anm`, `resulttext.anm`) are loaded by the app.
    pub fn setup_after_anm(&mut self, manager: &mut SpriteEngine, rng: &mut Rng) {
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

    /// Supply the just-finished game's score record for the post-game name
    /// entry screen (normally produced by the gameplay result flow).
    pub fn set_result_score_record(&mut self, record: ScoreRecord) {
        self.result_score_record = record;
    }

    /// Populate the 50 replay menu slots from app-provided parsed files
    /// (0..24 fixed `replay/th9_NN.rpy`, 25..49 `th9_ud????.rpy`).
    pub fn set_replay_slots(&mut self, slots: Vec<(usize, String, Replay)>) {
        self.replay_slots = vec![None; 50];
        self.replay_paths = vec![None; 50];
        for (index, path, replay) in slots {
            if index < 50
                && let (Some(slot), Some(path_slot)) = (
                    self.replay_slots.get_mut(index),
                    self.replay_paths.get_mut(index),
                )
            {
                *slot = Some(replay);
                *path_slot = Some(path);
            }
        }
        self.replay_slot_count = 50;
    }

    /// Load `sprt/musiccmt.txt` into the Music Room track descriptors,
    /// following the original contiguous `@path/title/description...` parse.
    pub fn load_music_comments(&mut self, data: &[u8]) -> usize {
        let mut tracks = Vec::new();
        let mut i = 0usize;
        while i < data.len() && tracks.len() < 32 {
            if data[i] != b'@' {
                i += 1;
                continue;
            }
            i += 1;
            let path = take_music_line(data, &mut i, 64);
            skip_music_newlines(data, &mut i);
            let title = take_music_line(data, &mut i, 66);
            skip_music_newlines(data, &mut i);
            let mut descriptions = Vec::with_capacity(8);
            for _ in 0..7 {
                if i < data.len() && data[i] == b'@' {
                    break;
                }
                descriptions.push(take_music_line(data, &mut i, 66));
                skip_music_newlines(data, &mut i);
            }
            while descriptions.len() < 8 {
                descriptions.push(Vec::new());
            }
            tracks.push(MusicTune {
                path,
                title,
                descriptions,
            });
        }
        self.music_tracks = tracks;
        self.music_tracks.len()
    }

    fn play_se(&self, events: &mut Vec<MainMenuEvent>, id: usize, pan: i32) {
        events.push(MainMenuEvent::PlaySe { id, pan });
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
        input: &crate::core::unsorted::input::ReplayInputState,
        count: i32,
        events: &mut Vec<MainMenuEvent>,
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

    fn set_menu_selection_sprites(&mut self, manager: &mut SpriteEngine, selected: i32, start: i32, count: i32) {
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

    fn update_menu_selection(&mut self, manager: &mut SpriteEngine) {
        let (selected, start, count) = (self.keyboard_selection, self.menu_vm_start, self.menu_item_count);
        self.set_menu_selection_sprites(manager, selected, start, count);
    }

    fn draw_help_text(
        manager: &SpriteEngine,
        vm: &mut Sprite,
        text: &str,
        rec: &mut Recorder,
    ) {
        let encoded = sjis::encode(text);
        manager.draw_text_centered(vm, 0x00FF_F0E0, 0x0030_0000, encoded.as_bytes(), rec);
    }

    /// `TitleCalcCallback`: run the active screen update, then all VM scripts
    /// and the current help VM script every logic frame.
    #[allow(clippy::too_many_arguments)]
    pub fn on_update(
        &mut self,
        manager: &mut SpriteEngine,
        inputs: &crate::core::unsorted::input::InputStates,
        config: &mut GameConfig,
        score: &mut ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        pad_buttons: [u32; 2],
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        if self.chain_state != 0 {
            return if self.chain_state == 2 { 4 } else { 1 };
        }
        let result = match self.current_screen {
            TITLE_SCREEN_START_MENU => self.on_update_start_menu(
                manager,
                inputs.shared(),
                config,
                &*score,
                rng,
                rec,
                events,
            ),
            TITLE_SCREEN_DIFFICULTY_STORY
            | TITLE_SCREEN_DIFFICULTY_EXTRA
            | TITLE_SCREEN_DIFFICULTY_MATCH => self.on_update_difficulty_select(
                manager,
                inputs,
                config,
                &*score,
                rng,
                rec,
                events,
            ),
            TITLE_SCREEN_MODE_SELECT => self.on_update_mode_select(
                manager,
                inputs.shared(),
                config,
                &*score,
                rng,
                rec,
                events,
            ),
            TITLE_SCREEN_CHARACTER_STORY | TITLE_SCREEN_CHARACTER_EXTRA => {
                self.on_update_character_select(
                    manager,
                    inputs.shared(),
                    config,
                    &*score,
                    rng,
                    rec,
                    events,
                )
            }
            TITLE_SCREEN_MATCH_CHARACTER_SELECT => {
                if self.gm.replay_mode == 4 || self.gm.replay_mode == 0 {
                    self.update_screen8_mode0(manager, inputs, config, score, rng, events)
                } else {
                    self.update_screen8_mode123(
                        manager,
                        inputs,
                        config,
                        &*score,
                        rng,
                        events,
                    )
                }
            }
            TITLE_SCREEN_NETWORK_LOBBY => {
                self.update_screen16(manager, inputs, config, score, rng, events)
            }
            TITLE_SCREEN_RESULT_VIEW => self.on_update_result(
                manager,
                inputs.shared(),
                score,
                rng,
                events,
            ),
            TITLE_SCREEN_RESULT_NAME_ENTRY => self.on_update_result_name_entry(
                manager,
                inputs.shared(),
                score,
                rng,
                events,
            ),
            TITLE_SCREEN_REPLAY_SAVE => self.on_update_replay_save(
                manager,
                inputs.shared(),
                score,
                rng,
                events,
            ),
            TITLE_SCREEN_REPLAY_MENU => self.on_update_replay_menu(
                manager,
                inputs.shared(),
                config,
                events,
            ),
            TITLE_SCREEN_MUSIC_ROOM => self.on_update_music_room(
                manager,
                inputs.shared(),
                &*score,
                rng,
                rec,
                events,
            ),
            TITLE_SCREEN_KEY_CONFIG => self.on_update_key_config(
                manager,
                inputs.shared(),
                config,
                &*score,
                rng,
                rec,
                pad_buttons,
                events,
            ),
            TITLE_SCREEN_OPTIONS => self.on_update_options(
                manager,
                inputs.shared(),
                config,
                &*score,
                rng,
                rec,
                events,
            ),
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

    fn ensure_surface(&mut self, name: &'static str, events: &mut Vec<MainMenuEvent>) {
        self.surface_name = name;
        if self.loaded_surface != Some(name) {
            self.loaded_surface = Some(name);
            events.push(MainMenuEvent::LoadSurface(name));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_start_menu(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<MainMenuEvent>,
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
    fn on_update_replay_save(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        score: &mut ScoreData,
        rng: &mut Rng,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_replay_save(self, manager, input, score, rng, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_result(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        score: &mut ScoreData,
        rng: &mut Rng,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_result_view(self, manager, input, score, rng, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_result_name_entry(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        score: &mut ScoreData,
        rng: &mut Rng,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_result_name_entry(self, manager, input, score, rng, events)
    }

    fn on_update_replay_menu(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        config: &GameConfig,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_replay_menu(self, manager, input, config, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_music_room(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_music_room(self, manager, input, score, rng, rec, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_key_config(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        pad_buttons: [u32; 2],
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_key_config(
            self,
            manager,
            input,
            config,
            score,
            rng,
            rec,
            pad_buttons,
            events,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_options(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_options_menu(self, manager, input, config, score, rng, rec, events)
    }

    /// `TitleDrawCallback` for the start menu and options screens.
    pub fn on_draw(&mut self, manager: &SpriteEngine, score: &ScoreData, rec: &mut Recorder) {
        if self.chain_state != 0 {
            return;
        }
        self.ascii.reset_strings();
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
        if self.current_screen == TITLE_SCREEN_MUSIC_ROOM && self.current_screen_state == 1 {
            let song_index = (self.music_selected_song_index.clamp(0, 29) + 159) as usize;
            if let Some(vm) = self.vms.get_mut(song_index) {
                let saved_pos = vm.pos;
                let saved_color = vm.color1;
                vm.color1 = [0xFF; 4];
                vm.pos = Float3::new(208.0, 293.0, 0.0);
                manager.draw_no_rotation(vm, rec);
                vm.pos = saved_pos;
                vm.color1 = saved_color;
            }
            for index in 49..57 {
                if let Some(vm) = self.embedded_vms.get_mut(index) {
                    manager.draw_no_rotation(vm, rec);
                }
            }
        }
        if self.current_screen == TITLE_SCREEN_REPLAY_MENU {
            draw_replay_menu(self);
        }
        if self.current_screen == TITLE_SCREEN_RESULT_VIEW
            || self.current_screen == TITLE_SCREEN_RESULT_NAME_ENTRY
        {
            draw_result(self, score);
        }
        if self.current_screen == TITLE_SCREEN_REPLAY_SAVE {
            draw_replay_save(self);
        }
        manager.flush_vertex_buffer(rec);
        if !self.ascii.strings.is_empty() {
            self.ascii.draw(manager, rec);
        }
    }
}

impl Default for MainMenu {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(clippy::too_many_arguments)]
fn switch_start_menu(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    let extra_unlocked = MainMenu::score_extra_unlocked(score);
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                if matches!(
                    title.previous_screen,
                    0 | 14 | 12 | 15
                ) {
                    events.push(MainMenuEvent::PlayMusic(0));
                }
                if matches!(
                    title.previous_screen,
                    0 | 13 | 14 | 11 | 15 | 12 | 2 | 4 | 7 | 6
                ) {
                    title.ensure_surface("title/title00.png", events);
                }
                if title.vms.is_empty() {
                    title.vms = vec![Sprite::default(); 223];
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
                    title.keyboard_selection = title.gm.replay_mode;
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
                    MainMenu::draw_help_text(manager, vm, TITLE_HELP[index], rec);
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
            if let Some(result) = switch_start_menu_active(
                title,
                manager,
                input,
                config,
                score,
                extra_unlocked,
                rng,
                rec,
                events,
            ) {
                return result;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            if let Some(result) = switch_start_menu_active(
                title,
                manager,
                input,
                config,
                score,
                extra_unlocked,
                rng,
                rec,
                events,
            ) {
                return result;
            }
        }
        TITLE_SUBSCREEN_STATE_EXIT_QUIT => {
            if title.state_timer >= 60 {
                title.vms.clear();
                title.state_timer2 = 0;
                events.push(MainMenuEvent::Quit);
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
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    extra_unlocked: bool,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<MainMenuEvent>,
) -> Option<i32> {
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
                    title.gm.side0_life_setting = 10;
                    title.gm.side1_life_setting = 10;
                    return Some(1);
                }
                TITLE_START_MENU_EXTRA => {
                    if extra_unlocked {
                        title.play_se(events, SOUND_SELECT, 0);
                        if title.keyboard_selection >= 4 {
                            title.keyboard_selection = 2;
                        }
                        title.change_current_screen(TITLE_SCREEN_DIFFICULTY_EXTRA);
                        manager.set_interrupt_array(&mut title.vms, 5);
                        title.gm.side0_life_setting = 10;
                        title.gm.side1_life_setting = 10;
                        return Some(1);
                    }
                    title.play_se(events, SOUND_INVALID_ACTION, 0);
                    return Some(1);
                }
                TITLE_START_MENU_MATCH => {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.keyboard_selection = title.gm.replay_mode;
                    title.change_current_screen(TITLE_SCREEN_MODE_SELECT);
                    manager.set_interrupt_array(&mut title.vms, 5);
                    title.gm.side0_life_setting = 10;
                    title.gm.side1_life_setting = 10;
                    return Some(1);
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
                    return Some(1);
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
                    return Some(1);
                }
                TITLE_START_MENU_PLAYER_DATA => {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.change_current_screen(TITLE_SCREEN_RESULT_VIEW);
                    manager.set_interrupt_array(&mut title.vms, 5);
                    return Some(1);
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
    None
}

#[allow(clippy::too_many_arguments)]
fn switch_options_menu(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<MainMenuEvent>,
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
                MainMenu::draw_help_text(manager, vm, text, rec);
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
                events.push(MainMenuEvent::StopMusic);
                config.music_mode = if config.music_mode == 0 { 1 } else { config.music_mode - 1 };
                events.push(MainMenuEvent::PlayMusic(0));
                title.set_menu_selection_sprites(manager, i32::from(config.music_mode), 23, 3);
            }
            TITLE_OPTIONS_ITEM_WINDOW_MODE => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                let windowed = if config.windowed == 0 { 1 } else { config.windowed - 1 };
                set_window_mode_option(title, manager, config, events, windowed);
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
                events.push(MainMenuEvent::StopMusic);
                config.music_mode = if config.music_mode >= 1 { 0 } else { config.music_mode + 1 };
                events.push(MainMenuEvent::PlayMusic(0));
                title.set_menu_selection_sprites(manager, i32::from(config.music_mode), 23, 3);
            }
            TITLE_OPTIONS_ITEM_WINDOW_MODE => {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                let windowed = if config.windowed >= 1 { 0 } else { config.windowed + 1 };
                set_window_mode_option(title, manager, config, events, windowed);
            }
            _ => handled = false,
        }
        if handled {
            title.play_se(events, SOUND_MOVE_MENU, 0);
        }
    }

    adjust_option_volumes(title, input, config, events, 1);
    events.push(MainMenuEvent::VolumesChanged {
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
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    title.keyboard_selection = TITLE_START_MENU_OPTIONS;
    title.change_current_screen(TITLE_SCREEN_START_MENU);
    let _ = switch_start_menu(title, manager, input, config, score, rng, rec, events);
    title.play_se(events, SOUND_BACK, 0);
    if title.config_snapshot.value_ad != config.value_ad
        || title.config_snapshot.windowed != config.windowed
    {
        events.push(MainMenuEvent::FullscreenChanged(config.windowed == 0));
        return 5;
    }
    1
}

fn set_window_mode_option(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    config: &mut GameConfig,
    events: &mut Vec<MainMenuEvent>,
    windowed: u8,
) {
    if config.windowed == windowed {
        return;
    }
    config.windowed = windowed;
    title.config_snapshot.windowed = windowed;
    title.set_menu_selection_sprites(manager, i32::from(windowed), 34, 2);
    events.push(MainMenuEvent::FullscreenChanged(windowed == 0));
}

fn update_option_volume_sprites(title: &mut MainMenu, manager: &mut SpriteEngine, config: &GameConfig) {
    let bgm = config.music_volume as i8;
    let sfx = config.sfx_volume as i8;
    set_option_digits(title, manager, bgm, [26, 27, 28], 29);
    set_option_digits(title, manager, sfx, [30, 31, 32], 0);
}

fn set_option_digits(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    value: i8,
    digits: [usize; 3],
    colon: usize,
) {
    let set_alpha = |vm: &mut Sprite, on: bool| {
        if on {
            vm.color1[crate::core::sprite::A] = 0xFF;
            vm.flags |= F_DRAW_ENABLED;
        } else {
            vm.color1[crate::core::sprite::A] = 0;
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
    title: &mut MainMenu,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    events: &mut Vec<MainMenuEvent>,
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
        events.push(MainMenuEvent::VolumesChanged {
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
        events.push(MainMenuEvent::VolumesChanged {
            bgm: config.music_volume,
            sfx: config.sfx_volume,
        });
    }
}

const TITLE_CHARACTER_ORDER: [i32; 16] = [0, 1, 2, 3, 4, 5, 6, 14, 15, 7, 8, 10, 11, 9, 12, 13];
const TITLE_CHARACTER_ORDER14: [i32; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 9, 12, 13, 0, 0];
const TITLE_CHARACTER_ORDER_MODE123: [i32; 16] = TITLE_CHARACTER_ORDER;
const TITLE_SCREEN16_ORDER: [i32; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 9, 12, 13, 14, 15];
const TITLE_RESULT_CHARACTER_ORDER: [i32; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 9, 12, 13, 0, 0];
const TITLE_RANK_LABELS: [&str; 5] = ["1st", "2nd", "3rd", "4th", "5th"];
const TITLE_ALPHABET: &[u8; 96] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZ.,:;_@abcdefghijklmnopqrstuvwxyz+-/*=%0123456789#!?'\"$(){}[]<>&\\|~^ --";

const NAME_KEY_COLUMNS: i32 = 16;
const NAME_KEY_ROWS: i32 = 6;
const NAME_KEY_COUNT: i32 = 96;
const NAME_KEY_GAP: i32 = 93;
const NAME_KEY_SPACE: i32 = 94;
const NAME_KEY_CONFIRM: i32 = 95;
const NAME_KEY_SPACE_COLUMN: i32 = 14;
const NAME_KEY_CONFIRM_COLUMN: i32 = 15;

impl MainMenu {
    #[allow(clippy::too_many_arguments)]
    fn on_update_difficulty_select(
        &mut self,
        manager: &mut SpriteEngine,
        inputs: &crate::core::unsorted::input::InputStates,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        let shared = inputs.shared();
        switch_difficulty_select(self, manager, inputs, shared, config, score, rng, rec, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_mode_select(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_mode_select(self, manager, input, config, score, rng, rec, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn on_update_character_select(
        &mut self,
        manager: &mut SpriteEngine,
        input: &crate::core::unsorted::input::ReplayInputState,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        rec: &mut Recorder,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_character_select(self, manager, input, config, score, rng, rec, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn update_screen8_mode0(
        &mut self,
        manager: &mut SpriteEngine,
        inputs: &crate::core::unsorted::input::InputStates,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_screen8_mode0(self, manager, inputs, config, score, rng, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn update_screen8_mode123(
        &mut self,
        manager: &mut SpriteEngine,
        inputs: &crate::core::unsorted::input::InputStates,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_screen8_mode123(self, manager, inputs, config, score, rng, events)
    }

    #[allow(clippy::too_many_arguments)]
    fn update_screen16(
        &mut self,
        manager: &mut SpriteEngine,
        inputs: &crate::core::unsorted::input::InputStates,
        config: &mut GameConfig,
        score: &ScoreData,
        rng: &mut Rng,
        events: &mut Vec<MainMenuEvent>,
    ) -> i32 {
        switch_screen16(self, manager, inputs, config, score, rng, events)
    }
}

fn unlocked(score: &ScoreData, row: usize, character: i32) -> bool {
    if !(0..16).contains(&character) {
        return false;
    }
    score
        .play_stats
        .character_unlocked
        .get(row)
        .and_then(|r| r.get(character as usize))
        .is_some_and(|&v| v != 0)
}

fn wrapped_cursor(cursor: i32, count: i32) -> i32 {
    if count == 0 {
        return 0;
    }
    let mut c = cursor % count;
    if c < 0 {
        c += count;
    }
    c
}

fn move_cursor_unlocked(
    cursor: &mut i32,
    direction: i32,
    order: &[i32; 16],
    count: i32,
    score: &ScoreData,
    row: usize,
) {
    if count <= 0 {
        return;
    }
    let mut guard = 0;
    while !unlocked(score, row, order[wrapped_cursor(*cursor, count) as usize]) && guard < count * 2 {
        *cursor = wrapped_cursor(*cursor + direction, count);
        guard += 1;
    }
    *cursor = wrapped_cursor(*cursor, count);
}

fn character_at(order: &[i32; 16], cursor: i32) -> i32 {
    order[wrapped_cursor(cursor, 16) as usize]
}

fn move_cursor_horizontal_shared(
    title: &mut MainMenu,
    input: &crate::core::unsorted::input::ReplayInputState,
    cursor_side: i32,
    count: i32,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    if count == 0 {
        return 0;
    }
    let direction = if input.is_pressed_scrolling(LEFT) {
        -1
    } else if input.is_pressed_scrolling(RIGHT) {
        1
    } else if input.is_pressed_scrolling(UP) {
        -1
    } else if input.is_pressed_scrolling(DOWN) {
        1
    } else {
        return 0;
    };
    let cursor = if cursor_side == 0 {
        &mut title.side0_character_cursor
    } else {
        &mut title.side1_character_cursor
    };
    *cursor = wrapped_cursor(*cursor + direction, count);
    title.play_se(events, SOUND_MOVE_MENU, 0);
    direction
}

fn assign_timer(timer: &mut crate::core::timer::ZunTimer, current: i32) {
    timer.current = current;
    timer.sub_frame = current as f32;
    timer.previous = -999_999;
}

fn configure_pos_interp(vm: &mut Sprite, duration: i32, mode: u8, start: Float3, end: Float3) {
    assign_timer(&mut vm.interp_current[SLOT_POS], 0);
    assign_timer(&mut vm.interp_end[SLOT_POS], duration);
    vm.interp_mode[SLOT_POS] = mode;
    vm.pos_initial = start;
    vm.pos_final = end;
}

fn configure_color_interp(vm: &mut Sprite, duration: i32, mode: u8, start: u32, end: u32) {
    assign_timer(&mut vm.interp_current[SLOT_RGB1], 0);
    assign_timer(&mut vm.interp_end[SLOT_RGB1], duration);
    vm.interp_mode[SLOT_RGB1] = mode;
    let get = |c: u32, shift: u32| ((c >> shift) & 0xFF) as u8;
    vm.color1_initial[R] = get(start, 16);
    vm.color1_initial[G] = get(start, 8);
    vm.color1_initial[B] = get(start, 0);
    vm.color1_final[R] = get(end, 16);
    vm.color1_final[G] = get(end, 8);
    vm.color1_final[B] = get(end, 0);
}

fn set_vm_rgb(vm: &mut Sprite, v: u8) {
    vm.color1[R] = v;
    vm.color1[G] = v;
    vm.color1[B] = v;
}

fn set_character_cursor_active(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    rng: &mut Rng,
    selected: i32,
    start: i32,
    count: i32,
    stride: i32,
) {
    let end = start + count * stride;
    let mut i = start;
    while i < end {
        if let Some(vm) = title.vms.get_mut(i as usize) {
            let base = i32::from(vm.base_sprite_index);
            manager.set_sprite(TITLE_ANM_SLOT, vm, base + 1);
            vm.pending_interrupt = 8;
            manager.execute_script(vm, rng);
        }
        i += stride.max(1);
    }
    let index = selected * stride + start;
    if let Some(vm) = title.vms.get_mut(index as usize) {
        let base = i32::from(vm.base_sprite_index);
        manager.set_sprite(TITLE_ANM_SLOT, vm, base);
        vm.pending_interrupt = 7;
        manager.execute_script(vm, rng);
    }
}

fn set_character_cursor_reverse(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    selected: i32,
    start: i32,
    count: i32,
    stride: i32,
    reverse: bool,
) {
    let (unselected, selected_id) = if reverse { (15, 14) } else { (18, 17) };
    let end = start + count * stride;
    let mut i = start;
    while i < end {
        if let Some(vm) = title.vms.get_mut(i as usize) {
            let base = i32::from(vm.base_sprite_index);
            manager.set_sprite(TITLE_ANM_SLOT, vm, base + 1);
            vm.pending_interrupt = unselected;
        }
        i += stride.max(1);
    }
    let index = selected * stride + start;
    if let Some(vm) = title.vms.get_mut(index as usize) {
        let base = i32::from(vm.base_sprite_index);
        manager.set_sprite(TITLE_ANM_SLOT, vm, base);
        vm.pending_interrupt = selected_id;
    }
}

fn setting_choice_sprite(value: i32, first: bool) -> i32 {
    if first {
        if value == 0 {
            197
        } else if value == 1 {
            196
        } else {
            195
        }
    } else if value <= 0 {
        197
    } else if value == 1 {
        196
    } else {
        195
    }
}

fn set_character_setting_sprites(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    side0_setting: i32,
    side1_setting: i32,
) {
    let mut s = side0_setting;
    if let Some(vm) = title.vms.get_mut(142) {
        manager.set_sprite(TITLE_ANM_SLOT, vm, setting_choice_sprite(s, true));
    }
    s -= 2;
    for index in 143..=146 {
        if let Some(vm) = title.vms.get_mut(index) {
            manager.set_sprite(TITLE_ANM_SLOT, vm, setting_choice_sprite(s, false));
        }
        s -= 2;
    }
    let mut s = side1_setting;
    if let Some(vm) = title.vms.get_mut(148) {
        manager.set_sprite(TITLE_ANM_SLOT, vm, setting_choice_sprite(s, true));
    }
    s -= 2;
    for index in 149..=152 {
        if let Some(vm) = title.vms.get_mut(index) {
            manager.set_sprite(TITLE_ANM_SLOT, vm, setting_choice_sprite(s, false));
        }
        s -= 2;
    }
}

fn update_character_settings(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    side0_setting: i32,
    side1_setting: i32,
) {
    for index in [141, 147] {
        if let Some(vm) = title.vms.get_mut(index) {
            vm.pending_interrupt = 9;
        }
    }
    for index in (142..=146).chain(148..=152) {
        if let Some(vm) = title.vms.get_mut(index) {
            vm.pending_interrupt = 9;
        }
    }
    set_character_setting_sprites(title, manager, side0_setting, side1_setting);
}

fn set_character_setting_indicator(title: &mut MainMenu, side: usize, value: i32) -> i32 {
    let id: i16 = if value != 0 { 9 } else { 10 };
    if let Some(vm) = title.vms.get_mut(153 + side) {
        vm.pending_interrupt = id;
    }
    i32::from(id)
}

fn update_character_selection_visuals(
    title: &mut MainMenu,
    score: &ScoreData,
    side: usize,
    selected_character: i32,
    other_character: i32,
    order: &[i32; 16],
) {
    let side_count = |want: i32| -> i32 {
        let mut visible = 0;
        for &character in order.iter().take(16) {
            if want != character {
                let row = if title.current_screen == TITLE_SCREEN_MATCH_CHARACTER_SELECT {
                    0
                } else if title.current_screen == TITLE_SCREEN_CHARACTER_STORY {
                    1
                } else {
                    2
                };
                if unlocked(score, row, character) {
                    visible += 1;
                }
            } else {
                break;
            }
        }
        visible
    };
    let selected_visible = side_count(selected_character);
    let other_visible = side_count(other_character);
    let marker = 189 + side;
    if let Some(vm) = title.vms.get_mut(marker) {
        let start = vm.pos;
        let target = Float3::new(start.x, selected_visible as f32 * 16.0 + 128.0, 0.0);
        configure_pos_interp(vm, 8, 4, start, target);
    }
    let mut visible: i32 = 0;
    for &character in order.iter().take(16) {
        if unlocked(score, 0, character) {
            let index = 191 + visible;
            if let Some(vm) = title.vms.get_mut(index as usize) {
                let start = u32::from_le_bytes(vm.color1);
                let end = if selected_visible == visible || other_visible == visible {
                    0xFFFF_FFFF
                } else {
                    0xFFA0_A0A0
                };
                configure_color_interp(vm, 8, 4, start, end);
            }
            visible += 1;
        }
    }
}

fn update_screen16_selection_visuals(
    title: &mut MainMenu,
    score: &ScoreData,
    selected_character: i32,
    order: &[i32; 16],
) {
    let mut selected_visible = 0;
    for (order_index, &character) in order.iter().enumerate() {
        if selected_character != character {
            if order_index > 13 || unlocked(score, 0, character) {
                selected_visible += 1;
            }
        } else {
            break;
        }
    }
    let target_y = selected_visible as f32 * 16.0 + 128.0;
    if let Some(marker) = title.vms.get_mut(189) {
        let start = marker.pos;
        let target = Float3::new(start.x, target_y, 0.0);
        configure_pos_interp(marker, 8, 4, start, target);
    }
    if let Some(marker) = title.vms.get_mut(190) {
        let start = marker.pos;
        let target = Float3::new(start.x, target_y, 0.0);
        configure_pos_interp(marker, 8, 4, start, target);
    }
    let mut visible = 0;
    for (order_index, &character) in order.iter().enumerate() {
        if unlocked(score, 0, character) || order_index > 13 {
            if let Some(vm) = title.vms.get_mut(207 + visible) {
                let start = u32::from_le_bytes(vm.color1);
                let end = if selected_visible == visible as i32 {
                    0xFFFF_FFFF
                } else {
                    0xFFA0_A0A0
                };
                configure_color_interp(vm, 8, 4, start, end);
            }
            visible += 1;
        }
    }
}

fn setting_indicator_value(score: &ScoreData, character: i32, difficulty: u8) -> i32 {
    score
        .play_stats
        .character_stats
        .get(character.max(0) as usize)
        .and_then(|row| row.get(difficulty as usize))
        .copied()
        .unwrap_or(0)
}

fn start_game(title: &mut MainMenu, events: &mut Vec<MainMenuEvent>, extra: bool) {
    title.gm.difficulty = title.gm.difficulty.max(0);
    let _ = extra;
    events.push(MainMenuEvent::StartGame(Box::new(title.gm.clone())));
}

#[allow(clippy::too_many_arguments)]
fn switch_difficulty_select(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    inputs: &crate::core::unsorted::input::InputStates,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                title.ensure_surface("title/select00.png", events);
                if title.current_screen == TITLE_SCREEN_DIFFICULTY_EXTRA {
                    manager.set_interrupt_array(&mut title.vms, 25);
                } else {
                    manager.set_interrupt_array(&mut title.vms, 12);
                }
                manager.execute_script_array(&mut title.vms, rng);
                if title.current_screen == TITLE_SCREEN_DIFFICULTY_MATCH {
                    let index = 131 + title.gm.replay_mode.clamp(0, 4);
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        vm.pending_interrupt = 9;
                    }
                    if title.resume_state == 1 {
                        title.change_current_screen(TITLE_SCREEN_MATCH_CHARACTER_SELECT);
                        if title.gm.replay_mode == 0 {
                            title.update_screen8_mode0(manager, inputs, config, score, rng, events);
                        } else if (1..=3).contains(&title.gm.replay_mode) {
                            title.update_screen8_mode123(
                                manager,
                                inputs,
                                config,
                                score,
                                rng,
                                events,
                            );
                        }
                        let index = 136 + i32::from(config.difficulty);
                        if let Some(vm) = title.vms.get_mut(index as usize) {
                            vm.pending_interrupt = 10;
                        }
                        title.resume_state = 0;
                        return 1;
                    }
                    if title.resume_state == 2 {
                        title.update_screen8_mode0(manager, inputs, config, score, rng, events);
                        let index = 136 + i32::from(config.difficulty);
                        if let Some(vm) = title.vms.get_mut(index as usize) {
                            vm.pending_interrupt = 10;
                        }
                        title.resume_state = 0;
                        title.change_current_screen(TITLE_SCREEN_MATCH_CHARACTER_SELECT);
                        return 1;
                    }
                }
                title.keyboard_selection = i32::from(config.difficulty);
                if title.current_screen == TITLE_SCREEN_DIFFICULTY_EXTRA {
                    title.keyboard_selection = 4;
                } else if title.keyboard_selection >= 4 {
                    title.keyboard_selection = 1;
                }
                title.menu_vm_start = 136;
                title.menu_item_count = 4;
                title.update_menu_selection(manager);
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                title.current_help_text_vm = None;
            }
            if title.state_timer2 == 8 {
                title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            if title.current_screen != TITLE_SCREEN_DIFFICULTY_EXTRA {
                if title.move_cursor_vertical(input, 4, events) != 0 {
                    title.update_menu_selection(manager);
                }
            } else if input.word_06 & 0x0030 != 0 {
                title.play_se(events, SOUND_MOVE_MENU, 0);
            }
            if input.word_06 & 0x1001 != 0 {
                config.difficulty = title.keyboard_selection as u8;
                title.play_se(events, SOUND_SELECT, 0);
                if title.current_screen == TITLE_SCREEN_DIFFICULTY_MATCH {
                    title.change_current_screen(TITLE_SCREEN_MATCH_CHARACTER_SELECT);
                    if title.gm.replay_mode == 0 || title.gm.replay_mode == 4 {
                        title.update_screen8_mode0(manager, inputs, config, score, rng, events);
                    } else if (1..=3).contains(&title.gm.replay_mode) {
                        title.update_screen8_mode123(
                            manager,
                            inputs,
                            config,
                            score,
                            rng,
                            events,
                        );
                    }
                    let index = 136 + i32::from(config.difficulty);
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        vm.pending_interrupt = 10;
                    }
                    return 1;
                }
                if title.current_screen == TITLE_SCREEN_DIFFICULTY_STORY {
                    title.change_current_screen(TITLE_SCREEN_CHARACTER_STORY);
                } else {
                    title.change_current_screen(TITLE_SCREEN_CHARACTER_EXTRA);
                }
                title.on_update_character_select(
                    manager,
                    input,
                    config,
                    score,
                    rng,
                    rec,
                    events,
                );
                let index = 136 + i32::from(config.difficulty);
                if let Some(vm) = title.vms.get_mut(index as usize) {
                    vm.pending_interrupt = 9;
                }
                return 1;
            }
            if title.gm.replay_mode == 4 {
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                if title.current_screen == TITLE_SCREEN_DIFFICULTY_MATCH {
                    title.change_current_screen(TITLE_SCREEN_MODE_SELECT);
                    return 1;
                }
                manager.set_interrupt_array(&mut title.vms, 6);
                title.current_screen_state = TITLE_SUBSCREEN_STATE_EXIT_TRANSITION;
            }
            if input.word_06 & 0x000A != 0 {
                config.difficulty = title.keyboard_selection as u8;
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                if title.current_screen == TITLE_SCREEN_DIFFICULTY_MATCH {
                    title.change_current_screen(TITLE_SCREEN_MODE_SELECT);
                    return 1;
                }
                manager.set_interrupt_array(&mut title.vms, 6);
                title.current_screen_state = TITLE_SUBSCREEN_STATE_EXIT_TRANSITION;
            }
        }
        TITLE_SUBSCREEN_STATE_EXIT_TRANSITION if title.state_timer >= 20 => {
            let old_screen = title.current_screen;
            title.change_current_screen(TITLE_SCREEN_START_MENU);
            title.keyboard_selection = if old_screen != TITLE_SCREEN_DIFFICULTY_STORY { 1 } else { 0 };
            return 1;
        }
        _ => {}
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

#[allow(clippy::too_many_arguments)]
fn switch_mode_select(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                if title.previous_screen != TITLE_SCREEN_DIFFICULTY_MATCH {
                    title.ensure_surface("title/select00.png", events);
                }
                manager.set_interrupt_array(&mut title.vms, 11);
                manager.execute_script_array(&mut title.vms, rng);
                if title.resume_state != 0 {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_MATCH);
                    title.on_update_difficulty_select(
                        manager,
                        &crate::core::unsorted::input::InputStates::default(),
                        config,
                        score,
                        rng,
                        rec,
                        events,
                    );
                    let index = 131 + title.gm.replay_mode;
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        vm.pending_interrupt = 9;
                    }
                    return 1;
                }
                title.keyboard_selection = title.gm.replay_mode;
                title.menu_vm_start = 131;
                title.menu_item_count = 5;
                title.update_menu_selection(manager);
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                title.current_help_text_vm = None;
            }
            if title.state_timer2 == 8 {
                title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            if title.move_cursor_vertical(input, 5, events) != 0 {
                title.update_menu_selection(manager);
            }
            if input.word_06 & 0x1001 != 0 {
                title.gm.replay_mode = title.keyboard_selection;
                if title.gm.replay_mode == 4 {
                    events.push(MainMenuEvent::PrepareNetwork);
                    config.difficulty = 1;
                    title.gm.sides[0].character_id = 0;
                    title.gm.sides[1].character_id = 1;
                }
                title.play_se(events, SOUND_SELECT, 0);
                title.change_current_screen(TITLE_SCREEN_DIFFICULTY_MATCH);
                title.on_update_difficulty_select(
                    manager,
                    &crate::core::unsorted::input::InputStates::default(),
                    config,
                    score,
                    rng,
                    rec,
                    events,
                );
                let index = 131 + title.gm.replay_mode;
                if let Some(vm) = title.vms.get_mut(index as usize) {
                    vm.pending_interrupt = 9;
                }
                return 1;
            }
            if input.word_06 & 0x000A != 0 {
                title.gm.replay_mode = title.keyboard_selection;
                title.play_se(events, SOUND_BACK, 0);
                title.current_screen_state = TITLE_SUBSCREEN_STATE_EXIT_TRANSITION;
                title.state_timer = 0;
                manager.set_interrupt_array(&mut title.vms, 6);
            }
        }
        TITLE_SUBSCREEN_STATE_EXIT_TRANSITION if title.state_timer >= 20 => {
            title.change_current_screen(TITLE_SCREEN_START_MENU);
            title.keyboard_selection = 2;
            return 1;
        }
        _ => {}
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

#[allow(clippy::too_many_arguments)]
fn switch_character_select(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    let _ = rec;
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                manager.set_interrupt_array(&mut title.vms, 13);
                manager.execute_script_array(&mut title.vms, rng);
                let row = if config.difficulty == 4 { 2 } else { 1 };
                let mut visible = 0;
                for &character in TITLE_CHARACTER_ORDER14.iter().take(14) {
                    if unlocked(score, row, character) {
                        let index = 191 + visible;
                        if let Some(vm) = title.vms.get_mut(index) {
                            manager.set_sprite(TITLE_ANM_SLOT, vm, character + 235);
                            vm.flags |= F_DRAW_ENABLED;
                        }
                        visible += 1;
                    }
                }
                for value in visible..16 {
                    if let Some(vm) = title.vms.get_mut(191 + value) {
                        vm.flags &= !F_DRAW_ENABLED;
                    }
                }
                if let Some(vm) = title.vms.get_mut(189) {
                    vm.flags |= F_DRAW_ENABLED;
                }
                if let Some(vm) = title.vms.get_mut(190) {
                    vm.flags &= !F_DRAW_ENABLED;
                }
                title.side0_character_cursor = 0;
                while title.side0_character_cursor < 16
                    && TITLE_CHARACTER_ORDER14[title.side0_character_cursor as usize]
                        != title.gm.sides[0].character_id
                {
                    title.side0_character_cursor += 1;
                }
                title.side0_character_cursor %= 16;
                if config.difficulty == 4 {
                    move_cursor_unlocked(
                        &mut title.side0_character_cursor,
                        1,
                        &TITLE_CHARACTER_ORDER14,
                        14,
                        score,
                        2,
                    );
                } else {
                    move_cursor_unlocked(
                        &mut title.side0_character_cursor,
                        1,
                        &TITLE_CHARACTER_ORDER14,
                        14,
                        score,
                        1,
                    );
                }
                let characters = [
                    character_at(&TITLE_CHARACTER_ORDER14, title.side0_character_cursor),
                    character_at(&TITLE_CHARACTER_ORDER14, title.side1_character_cursor),
                ];
                for &character in &characters {
                    for index in [93 + character * 2, 61 + character * 2] {
                        if let Some(vm) = title.vms.get_mut(index as usize) {
                            set_vm_rgb(vm, 0xFF);
                        }
                    }
                }
                set_character_cursor_active(title, manager, rng, characters[0], 92, 14, 2);
                set_character_cursor_active(title, manager, rng, characters[0], 60, 14, 2);
                title.side0_character_confirmed = 0;
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                title.side1_character_confirmed = 1;
                update_character_selection_visuals(
                    title,
                    score,
                    0,
                    characters[0],
                    characters[0],
                    &TITLE_CHARACTER_ORDER14,
                );
                title.character_setting_input_active = 0;
                title.side0_character_setting = 10;
                title.side1_character_setting = 10;
                if input.current_input & FOCUS != 0 {
                    title.character_setting_input_active = 1;
                    update_character_settings(title, manager, 10, 10);
                }
                let indicator = setting_indicator_value(score, characters[0], config.difficulty);
                set_character_setting_indicator(title, 0, indicator);
            }
            if title.state_timer2 == 8 {
                title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            if title.side0_character_confirmed == 0 {
                if input.current_input & FOCUS == 0 {
                    let value = move_cursor_horizontal_shared(title, input, 0, 14, events);
                    if value != 0 {
                        if config.difficulty == 4 {
                            move_cursor_unlocked(
                                &mut title.side0_character_cursor,
                                value,
                                &TITLE_CHARACTER_ORDER14,
                                14,
                                score,
                                2,
                            );
                        } else {
                            move_cursor_unlocked(
                                &mut title.side0_character_cursor,
                                value,
                                &TITLE_CHARACTER_ORDER14,
                                14,
                                score,
                                1,
                            );
                        }
                        let character =
                            character_at(&TITLE_CHARACTER_ORDER14, title.side0_character_cursor);
                        let indicator =
                            setting_indicator_value(score, character, config.difficulty);
                        set_character_setting_indicator(title, 0, indicator);
                        if value > 0 {
                            set_character_cursor_active(
                                title, manager, rng, character, 92, 14, 2,
                            );
                            set_character_cursor_active(
                                title, manager, rng, character, 60, 14, 2,
                            );
                        } else {
                            set_character_cursor_reverse(
                                title, manager, character, 92, 14, 2, true,
                            );
                            set_character_cursor_reverse(
                                title, manager, character, 60, 14, 2, true,
                            );
                        }
                        update_character_selection_visuals(
                            title,
                            score,
                            0,
                            character,
                            character,
                            &TITLE_CHARACTER_ORDER14,
                        );
                    }
                } else if title.character_setting_input_active != 0 {
                    if input.is_pressed_scrolling(LEFT) {
                        if title.side0_character_setting > 1 {
                            title.side0_character_setting -= 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                    if input.is_pressed_scrolling(RIGHT) {
                        if title.side0_character_setting < 10 {
                            title.side0_character_setting += 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                }
            }
            let character = character_at(&TITLE_CHARACTER_ORDER14, title.side0_character_cursor);
            if input.word_06 & 0x1001 != 0 && title.side0_character_confirmed == 0 {
                title.play_se(events, SOUND_SELECT, 0);
                title.side0_character_confirmed = 1;
                for index in [character * 2 + 92, character * 2 + 60] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0x80);
                    }
                }
                title.gm.sides[0].aux_path_index = i32::from((input.current_input >> 2) & 1);
            }
            if title.side0_character_confirmed != 0 && title.side1_character_confirmed != 0 {
                events.push(MainMenuEvent::StopMusic);
                title.gm.sides[0].character_id = character;
                title.gm.sides[1].character_id = 0;
                title.gm.sides[1].aux_path_index = i32::from((input.current_input >> 14) & 1);
                title.gm.stage_number = 0;
                if title.current_screen == TITLE_SCREEN_CHARACTER_STORY {
                    title.gm.sides[0].selector = 0;
                    title.gm.game_mode = 0;
                    title.gm.sides[1].selector = 1;
                } else {
                    title.gm.sides[0].selector = 0;
                    title.gm.game_mode = 1;
                    title.gm.sides[1].selector = 1;
                }
                title.gm.difficulty = i32::from(config.difficulty);
                title.gm.side0_life_setting = title.side0_character_setting;
                title.gm.side1_life_setting = title.side1_character_setting;
                title.gm.difficulty = i32::from(config.difficulty);
                title.finished = true;
                start_game(title, events, config.difficulty == 4);
                return 0;
            }
            if input.word_06 & 0x000A != 0 && title.side0_character_confirmed == 0 {
                title.gm.difficulty = title.keyboard_selection;
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                title.gm.sides[0].character_id = character;
                if title.current_screen == TITLE_SCREEN_CHARACTER_STORY {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_STORY);
                } else if title.current_screen == TITLE_SCREEN_CHARACTER_EXTRA {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_EXTRA);
                } else {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_MATCH);
                }
                return 1;
            }
        }
        _ => {}
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

fn move_cursor_four_way(
    title: &mut MainMenu,
    input: &crate::core::unsorted::input::ReplayInputState,
    count: i32,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    if count == 0 {
        return 0;
    }
    if input.is_pressed_scrolling(LEFT) {
        title.keyboard_selection = title.keyboard_selection.wrapping_sub(1);
        if title.keyboard_selection < 0 {
            title.keyboard_selection += count;
        }
        title.play_se(events, SOUND_MOVE_MENU, 0);
        return -1;
    }
    if input.is_pressed_scrolling(RIGHT) {
        title.keyboard_selection = title.keyboard_selection.wrapping_add(1);
        if title.keyboard_selection >= count {
            title.keyboard_selection -= count;
        }
        title.play_se(events, SOUND_MOVE_MENU, 0);
        return 1;
    }
    if input.is_pressed_scrolling(UP) {
        title.keyboard_selection = title.keyboard_selection.wrapping_sub(1);
        if title.keyboard_selection < 0 {
            title.keyboard_selection += count;
        }
        title.play_se(events, SOUND_MOVE_MENU, 0);
        return -1;
    }
    if input.is_pressed_scrolling(DOWN) {
        title.keyboard_selection = title.keyboard_selection.wrapping_add(1);
        if title.keyboard_selection >= count {
            title.keyboard_selection -= count;
        }
        title.play_se(events, SOUND_MOVE_MENU, 0);
        return 1;
    }
    0
}

#[allow(clippy::too_many_arguments)]
fn switch_screen8_mode0(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    inputs: &crate::core::unsorted::input::InputStates,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    let _ = config;
    let p0 = &inputs.states[0];
    let p1 = &inputs.states[1];
    let shared = inputs.shared();
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                manager.set_interrupt_array(&mut title.vms, 13);
                manager.execute_script_array(&mut title.vms, rng);
                let mut visible = 0;
                for &character in &TITLE_CHARACTER_ORDER {
                    if unlocked(score, 0, character) {
                        if let Some(vm) = title.vms.get_mut(191 + visible) {
                            manager.set_sprite(TITLE_ANM_SLOT, vm, character + 235);
                            vm.flags |= F_DRAW_ENABLED;
                        }
                        visible += 1;
                    }
                }
                for value in visible..16 {
                    if let Some(vm) = title.vms.get_mut(191 + value) {
                        vm.flags &= !F_DRAW_ENABLED;
                    }
                }
                for index in [189, 190] {
                    if let Some(vm) = title.vms.get_mut(index) {
                        vm.flags |= F_DRAW_ENABLED;
                    }
                }
                let find_cursor = |want: i32| -> i32 {
                    let mut c = 0;
                    while c < 16 && TITLE_CHARACTER_ORDER[c as usize] != want {
                        c += 1;
                    }
                    c % 16
                };
                title.side0_character_cursor = find_cursor(title.gm.sides[0].character_id);
                title.side1_character_cursor = find_cursor(title.gm.sides[1].character_id);
                let mut c0 = title.side0_character_cursor;
                move_cursor_unlocked(&mut c0, 1, &TITLE_CHARACTER_ORDER, 16, score, 0);
                title.side0_character_cursor = c0;
                let mut c1 = title.side1_character_cursor;
                move_cursor_unlocked(&mut c1, 1, &TITLE_CHARACTER_ORDER, 16, score, 0);
                title.side1_character_cursor = c1;
                let characters = [
                    character_at(&TITLE_CHARACTER_ORDER, title.side0_character_cursor),
                    character_at(&TITLE_CHARACTER_ORDER, title.side1_character_cursor),
                ];
                set_character_cursor_active(
                    title,
                    manager,
                    rng,
                    characters[0],
                    92,
                    16,
                    2,
                );
                set_character_cursor_active(
                    title,
                    manager,
                    rng,
                    characters[1],
                    93,
                    16,
                    2,
                );
                set_character_cursor_active(
                    title,
                    manager,
                    rng,
                    characters[0],
                    60,
                    16,
                    2,
                );
                set_character_cursor_active(
                    title,
                    manager,
                    rng,
                    characters[1],
                    61,
                    16,
                    2,
                );
                title.side1_character_confirmed = 0;
                title.side0_character_confirmed = 0;
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                title.side0_character_setting = title.gm.side0_life_setting;
                title.side1_character_setting = title.gm.side1_life_setting;
                update_character_settings(
                    title,
                    manager,
                    title.side0_character_setting,
                    title.side1_character_setting,
                );
                update_character_selection_visuals(
                    title,
                    score,
                    0,
                    characters[0],
                    characters[1],
                    &TITLE_CHARACTER_ORDER,
                );
                update_character_selection_visuals(
                    title,
                    score,
                    1,
                    characters[1],
                    characters[0],
                    &TITLE_CHARACTER_ORDER,
                );
            }
            if title.state_timer2 == 8 {
                title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            if title.gm.replay_mode == 4 {
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                if title.current_screen == TITLE_SCREEN_CHARACTER_STORY {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_STORY);
                } else if title.current_screen == TITLE_SCREEN_CHARACTER_EXTRA {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_EXTRA);
                } else {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_MATCH);
                }
                return 1;
            }
            if title.side0_character_confirmed == 0 {
                if p0.current_input & FOCUS == 0 {
                    let value = move_cursor_horizontal_shared(title, p0, 0, 16, events);
                    if value != 0 {
                        let mut c0 = title.side0_character_cursor;
                        move_cursor_unlocked(
                            &mut c0,
                            value,
                            &TITLE_CHARACTER_ORDER,
                            16,
                            score,
                            0,
                        );
                        title.side0_character_cursor = c0;
                        let characters = [
                            character_at(&TITLE_CHARACTER_ORDER, title.side0_character_cursor),
                            character_at(&TITLE_CHARACTER_ORDER, title.side1_character_cursor),
                        ];
                        if value > 0 {
                            set_character_cursor_active(
                                title,
                                manager,
                                rng,
                                characters[0],
                                92,
                                16,
                                2,
                            );
                            set_character_cursor_active(
                                title,
                                manager,
                                rng,
                                characters[0],
                                60,
                                16,
                                2,
                            );
                        } else {
                            set_character_cursor_reverse(
                                title,
                                manager,
                                characters[0],
                                92,
                                16,
                                2,
                                true,
                            );
                            set_character_cursor_reverse(
                                title,
                                manager,
                                characters[0],
                                60,
                                16,
                                2,
                                true,
                            );
                        }
                        update_character_selection_visuals(
                            title,
                            score,
                            0,
                            characters[0],
                            characters[1],
                            &TITLE_CHARACTER_ORDER,
                        );
                    }
                } else {
                    if p0.is_pressed_scrolling(LEFT) {
                        if title.side0_character_setting > 1 {
                            title.side0_character_setting -= 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                    if p0.is_pressed_scrolling(RIGHT) {
                        if title.side0_character_setting < 10 {
                            title.side0_character_setting += 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                }
                if p0.current_input & 0x100 != 0 {
                    title.side0_character_cursor += (rng.next_u32() & 0xF) as i32;
                    if title.side0_character_cursor >= 16 {
                        title.side0_character_cursor -= 16;
                    }
                    let mut c0 = title.side0_character_cursor;
                    move_cursor_unlocked(
                        &mut c0,
                        1,
                        &TITLE_CHARACTER_ORDER,
                        16,
                        score,
                        0,
                    );
                    title.side0_character_cursor = c0;
                    let characters = [
                        character_at(&TITLE_CHARACTER_ORDER, title.side0_character_cursor),
                        character_at(&TITLE_CHARACTER_ORDER, title.side1_character_cursor),
                    ];
                    set_character_cursor_active(
                        title,
                        manager,
                        rng,
                        characters[0],
                        92,
                        16,
                        2,
                    );
                    set_character_cursor_active(
                        title,
                        manager,
                        rng,
                        characters[0],
                        60,
                        16,
                        2,
                    );
                    update_character_selection_visuals(
                        title,
                        score,
                        0,
                        characters[0],
                        characters[1],
                        &TITLE_CHARACTER_ORDER,
                    );
                }
            }
            if title.side1_character_confirmed == 0 {
                if p1.current_input & FOCUS == 0 {
                    let value = move_cursor_horizontal_shared(title, p1, 1, 16, events);
                    if value != 0 {
                        let mut c1 = title.side1_character_cursor;
                        move_cursor_unlocked(
                            &mut c1,
                            value,
                            &TITLE_CHARACTER_ORDER,
                            16,
                            score,
                            0,
                        );
                        title.side1_character_cursor = c1;
                        let characters = [
                            character_at(&TITLE_CHARACTER_ORDER, title.side0_character_cursor),
                            character_at(&TITLE_CHARACTER_ORDER, title.side1_character_cursor),
                        ];
                        if value < 0 {
                            set_character_cursor_active(
                                title,
                                manager,
                                rng,
                                characters[1],
                                93,
                                16,
                                2,
                            );
                            set_character_cursor_active(
                                title,
                                manager,
                                rng,
                                characters[1],
                                61,
                                16,
                                2,
                            );
                        } else {
                            set_character_cursor_reverse(
                                title,
                                manager,
                                characters[1],
                                93,
                                16,
                                2,
                                true,
                            );
                            set_character_cursor_reverse(
                                title,
                                manager,
                                characters[1],
                                61,
                                16,
                                2,
                                true,
                            );
                        }
                        update_character_selection_visuals(
                            title,
                            score,
                            1,
                            characters[1],
                            characters[0],
                            &TITLE_CHARACTER_ORDER,
                        );
                    }
                } else {
                    if p1.is_pressed_scrolling(LEFT) {
                        if title.side1_character_setting > 1 {
                            title.side1_character_setting -= 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                    if p1.is_pressed_scrolling(RIGHT) {
                        if title.side1_character_setting < 10 {
                            title.side1_character_setting += 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                }
                if p1.current_input & 0x100 != 0 {
                    title.side1_character_cursor += (rng.next_u32() & 0xF) as i32;
                    if title.side1_character_cursor >= 16 {
                        title.side1_character_cursor -= 16;
                    }
                    let mut c1 = title.side1_character_cursor;
                    move_cursor_unlocked(
                        &mut c1,
                        1,
                        &TITLE_CHARACTER_ORDER,
                        16,
                        score,
                        0,
                    );
                    title.side1_character_cursor = c1;
                    let characters = [
                        character_at(&TITLE_CHARACTER_ORDER, title.side0_character_cursor),
                        character_at(&TITLE_CHARACTER_ORDER, title.side1_character_cursor),
                    ];
                    set_character_cursor_active(
                        title,
                        manager,
                        rng,
                        characters[1],
                        93,
                        16,
                        2,
                    );
                    set_character_cursor_active(
                        title,
                        manager,
                        rng,
                        characters[1],
                        61,
                        16,
                        2,
                    );
                    update_character_selection_visuals(
                        title,
                        score,
                        1,
                        characters[1],
                        characters[0],
                        &TITLE_CHARACTER_ORDER,
                    );
                }
            }
            let characters = [
                character_at(&TITLE_CHARACTER_ORDER, title.side0_character_cursor),
                character_at(&TITLE_CHARACTER_ORDER, title.side1_character_cursor),
            ];
            if p0.word_06 & 0x1001 != 0 && title.side0_character_confirmed == 0 {
                title.play_se(events, SOUND_SELECT, 0);
                title.side0_character_confirmed = 1;
                for index in [characters[0] * 2 + 92, characters[0] * 2 + 60] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0x80);
                    }
                }
                title.gm.sides[0].aux_path_index = i32::from((p0.current_input >> 2) & 1);
                if title.side1_character_confirmed != 0 && characters[0] == characters[1] {
                    title.gm.sides[0].aux_path_index =
                        1 - title.gm.sides[1].aux_path_index;
                }
            }
            if p1.word_06 & 0x1001 != 0 && title.side1_character_confirmed == 0 {
                title.play_se(events, SOUND_SELECT, 0);
                title.side1_character_confirmed = 1;
                for index in [characters[1] * 2 + 93, characters[1] * 2 + 61] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0x80);
                    }
                }
                title.gm.sides[1].aux_path_index = i32::from((p1.current_input >> 2) & 1);
                if title.side0_character_confirmed != 0 && characters[0] == characters[1] {
                    title.gm.sides[1].aux_path_index =
                        1 - title.gm.sides[0].aux_path_index;
                }
            }
            if title.side0_character_confirmed != 0 && title.side1_character_confirmed != 0 {
                title.gm.sides[0].character_id = characters[0];
                title.gm.sides[1].character_id = characters[1];
                title.gm.side0_life_setting = title.side0_character_setting;
                title.gm.side1_life_setting = title.side1_character_setting;
                title.play_se(events, SOUND_SELECT, 0);
                title.change_current_screen(TITLE_SCREEN_NETWORK_LOBBY);
                title.update_screen16(manager, inputs, config, score, rng, events);
                return 1;
            }
            let cancel = (p0.word_06 & 0x000A != 0 && title.side0_character_confirmed == 0)
                || (p1.word_06 & 0x000A != 0 && title.side1_character_confirmed == 0);
            if cancel {
                title.gm.difficulty = title.keyboard_selection;
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                title.gm.sides[0].character_id = characters[0];
                title.gm.sides[1].character_id = characters[1];
                if title.current_screen == TITLE_SCREEN_CHARACTER_STORY {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_STORY);
                } else if title.current_screen == TITLE_SCREEN_CHARACTER_EXTRA {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_EXTRA);
                } else {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_MATCH);
                }
                return 1;
            }
            if p0.word_06 & 0x000A != 0 && title.side0_character_confirmed == 1 {
                title.side0_character_confirmed = 0;
                title.play_se(events, SOUND_BACK, 0);
                for index in [characters[0] * 2 + 92, characters[0] * 2 + 60] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0xFF);
                    }
                }
            }
            if p1.word_06 & 0x000A != 0 && title.side1_character_confirmed == 1 {
                title.side1_character_confirmed = 0;
                title.play_se(events, SOUND_BACK, 0);
                for index in [characters[1] * 2 + 93, characters[1] * 2 + 61] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0xFF);
                    }
                }
            }
        }
        _ => {}
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    let _ = shared;
    1
}

#[allow(clippy::too_many_arguments)]
fn switch_screen8_mode123(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    inputs: &crate::core::unsorted::input::InputStates,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    let input = inputs.shared();
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                manager.set_interrupt_array(&mut title.vms, 13);
                manager.execute_script_array(&mut title.vms, rng);
                let mut visible = 0;
                for &character in &TITLE_CHARACTER_ORDER_MODE123 {
                    if unlocked(score, 0, character) {
                        if let Some(vm) = title.vms.get_mut(191 + visible) {
                            manager.set_sprite(TITLE_ANM_SLOT, vm, character + 235);
                            vm.flags |= F_DRAW_ENABLED;
                        }
                        visible += 1;
                    }
                }
                for index in visible..16 {
                    if let Some(vm) = title.vms.get_mut(191 + index) {
                        vm.flags &= !F_DRAW_ENABLED;
                    }
                }
                if let Some(vm) = title.vms.get_mut(189) {
                    vm.flags |= F_DRAW_ENABLED;
                }
                if let Some(vm) = title.vms.get_mut(190) {
                    vm.flags &= !F_DRAW_ENABLED;
                }
                let find_cursor = |want: i32| -> i32 {
                    let mut c = 0;
                    while c < 16 && TITLE_CHARACTER_ORDER_MODE123[c as usize] != want {
                        c += 1;
                    }
                    c % 16
                };
                title.side0_character_cursor = find_cursor(title.gm.sides[0].character_id);
                title.side1_character_cursor = find_cursor(title.gm.sides[1].character_id);
                let mut c0 = title.side0_character_cursor;
                move_cursor_unlocked(
                    &mut c0,
                    1,
                    &TITLE_CHARACTER_ORDER_MODE123,
                    16,
                    score,
                    0,
                );
                title.side0_character_cursor = c0;
                let mut c1 = title.side1_character_cursor;
                move_cursor_unlocked(
                    &mut c1,
                    1,
                    &TITLE_CHARACTER_ORDER_MODE123,
                    16,
                    score,
                    0,
                );
                title.side1_character_cursor = c1;
                let characters = [
                    character_at(&TITLE_CHARACTER_ORDER_MODE123, title.side0_character_cursor),
                    character_at(&TITLE_CHARACTER_ORDER_MODE123, title.side1_character_cursor),
                ];
                for index in [
                    93 + characters[0] * 2,
                    61 + characters[0] * 2,
                    93 + characters[1] * 2,
                    61 + characters[1] * 2,
                ] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0xFF);
                    }
                }
                set_character_cursor_active(
                    title,
                    manager,
                    rng,
                    characters[0],
                    92,
                    16,
                    2,
                );
                set_character_cursor_active(
                    title,
                    manager,
                    rng,
                    characters[1],
                    93,
                    16,
                    2,
                );
                set_character_cursor_active(
                    title,
                    manager,
                    rng,
                    characters[0],
                    60,
                    16,
                    2,
                );
                set_character_cursor_active(
                    title,
                    manager,
                    rng,
                    characters[1],
                    61,
                    16,
                    2,
                );
                title.side1_character_confirmed = 0;
                title.side0_character_confirmed = 0;
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                title.side0_character_setting = title.gm.side0_life_setting;
                title.side1_character_setting = title.gm.side1_life_setting;
                update_character_settings(
                    title,
                    manager,
                    title.side0_character_setting,
                    title.side1_character_setting,
                );
                update_character_selection_visuals(
                    title,
                    score,
                    0,
                    characters[0],
                    characters[0],
                    &TITLE_CHARACTER_ORDER_MODE123,
                );
            }
            if title.state_timer2 == 8 {
                title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            let mut characters = [
                character_at(&TITLE_CHARACTER_ORDER_MODE123, title.side0_character_cursor),
                character_at(&TITLE_CHARACTER_ORDER_MODE123, title.side1_character_cursor),
            ];
            if title.side0_character_confirmed == 0 {
                if input.current_input & FOCUS == 0 {
                    let value = move_cursor_horizontal_shared(title, input, 0, 16, events);
                    if value != 0 {
                        let mut c0 = title.side0_character_cursor;
                        move_cursor_unlocked(
                            &mut c0,
                            value,
                            &TITLE_CHARACTER_ORDER_MODE123,
                            16,
                            score,
                            0,
                        );
                        title.side0_character_cursor = c0;
                        characters[0] = character_at(
                            &TITLE_CHARACTER_ORDER_MODE123,
                            title.side0_character_cursor,
                        );
                        characters[1] = character_at(
                            &TITLE_CHARACTER_ORDER_MODE123,
                            title.side1_character_cursor,
                        );
                        if value > 0 {
                            set_character_cursor_active(
                                title,
                                manager,
                                rng,
                                characters[0],
                                92,
                                16,
                                2,
                            );
                            set_character_cursor_active(
                                title,
                                manager,
                                rng,
                                characters[0],
                                60,
                                16,
                                2,
                            );
                        } else {
                            set_character_cursor_reverse(
                                title,
                                manager,
                                characters[0],
                                92,
                                16,
                                2,
                                true,
                            );
                            set_character_cursor_reverse(
                                title,
                                manager,
                                characters[0],
                                60,
                                16,
                                2,
                                true,
                            );
                        }
                        update_character_selection_visuals(
                            title,
                            score,
                            0,
                            characters[0],
                            characters[0],
                            &TITLE_CHARACTER_ORDER_MODE123,
                        );
                    }
                } else {
                    if input.is_pressed_scrolling(LEFT) {
                        if title.side0_character_setting > 1 {
                            title.side0_character_setting -= 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                    if input.is_pressed_scrolling(RIGHT) {
                        if title.side0_character_setting < 10 {
                            title.side0_character_setting += 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                }
            }
            if title.side0_character_confirmed != 0 && title.side1_character_confirmed == 0 {
                if input.current_input & FOCUS == 0 {
                    let value = move_cursor_horizontal_shared(title, input, 1, 16, events);
                    if value != 0 {
                        let mut c1 = title.side1_character_cursor;
                        move_cursor_unlocked(
                            &mut c1,
                            value,
                            &TITLE_CHARACTER_ORDER_MODE123,
                            16,
                            score,
                            0,
                        );
                        title.side1_character_cursor = c1;
                        characters[0] = character_at(
                            &TITLE_CHARACTER_ORDER_MODE123,
                            title.side0_character_cursor,
                        );
                        characters[1] = character_at(
                            &TITLE_CHARACTER_ORDER_MODE123,
                            title.side1_character_cursor,
                        );
                        if value < 0 {
                            set_character_cursor_active(
                                title,
                                manager,
                                rng,
                                characters[1],
                                93,
                                16,
                                2,
                            );
                            set_character_cursor_active(
                                title,
                                manager,
                                rng,
                                characters[1],
                                61,
                                16,
                                2,
                            );
                        } else {
                            set_character_cursor_reverse(
                                title,
                                manager,
                                characters[1],
                                93,
                                16,
                                2,
                                true,
                            );
                            set_character_cursor_reverse(
                                title,
                                manager,
                                characters[1],
                                61,
                                16,
                                2,
                                true,
                            );
                        }
                        update_character_selection_visuals(
                            title,
                            score,
                            1,
                            characters[1],
                            characters[0],
                            &TITLE_CHARACTER_ORDER_MODE123,
                        );
                    }
                } else {
                    if input.is_pressed_scrolling(LEFT) {
                        if title.side1_character_setting > 1 {
                            title.side1_character_setting -= 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                    if input.is_pressed_scrolling(RIGHT) {
                        if title.side1_character_setting < 10 {
                            title.side1_character_setting += 1;
                        }
                        update_character_settings(
                            title,
                            manager,
                            title.side0_character_setting,
                            title.side1_character_setting,
                        );
                    }
                }
            }
            let confirm = input.word_06 & 0x1001 != 0;
            if confirm && title.side0_character_confirmed == 0 {
                title.play_se(events, SOUND_SELECT, 0);
                title.side0_character_confirmed = 1;
                for index in [92 + characters[0] * 2, 60 + characters[0] * 2] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0x80);
                    }
                }
                title.gm.sides[0].aux_path_index = i32::from((input.current_input >> 2) & 1);
                if title.side1_character_confirmed != 0 && characters[0] == characters[1] {
                    title.gm.sides[0].aux_path_index =
                        1 - title.gm.sides[1].aux_path_index;
                }
                if let Some(vm) = title.vms.get_mut(190) {
                    vm.flags |= F_DRAW_ENABLED;
                }
                update_character_selection_visuals(
                    title,
                    score,
                    1,
                    characters[1],
                    characters[0],
                    &TITLE_CHARACTER_ORDER_MODE123,
                );
            } else if title.side0_character_confirmed != 0
                && confirm
                && title.side1_character_confirmed == 0
            {
                title.play_se(events, SOUND_SELECT, 0);
                title.side1_character_confirmed = 1;
                for index in [93 + characters[1] * 2, 61 + characters[1] * 2] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0x80);
                    }
                }
                title.gm.sides[1].aux_path_index = i32::from((input.current_input >> 2) & 1);
                if title.side0_character_confirmed != 0 && characters[0] == characters[1] {
                    title.gm.sides[1].aux_path_index =
                        1 - title.gm.sides[0].aux_path_index;
                }
            }
            if title.side0_character_confirmed != 0 && title.side1_character_confirmed != 0 {
                title.gm.sides[0].character_id = characters[0];
                title.gm.sides[1].character_id = characters[1];
                title.gm.side0_life_setting = title.side0_character_setting;
                title.gm.side1_life_setting = title.side1_character_setting;
                title.play_se(events, SOUND_SELECT, 0);
                title.change_current_screen(TITLE_SCREEN_NETWORK_LOBBY);
                title.update_screen16(manager, inputs, config, score, rng, events);
                return 1;
            }
            let cancel = input.word_06 & 0x000A != 0;
            if cancel && title.side0_character_confirmed == 0 {
                title.gm.difficulty = title.keyboard_selection;
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                title.gm.sides[0].character_id = characters[0];
                title.gm.sides[1].character_id = characters[1];
                if title.current_screen == TITLE_SCREEN_CHARACTER_STORY {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_STORY);
                } else if title.current_screen == TITLE_SCREEN_CHARACTER_EXTRA {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_EXTRA);
                } else {
                    title.change_current_screen(TITLE_SCREEN_DIFFICULTY_MATCH);
                }
                return 1;
            }
            if title.side0_character_confirmed != 0 && cancel && title.side1_character_confirmed != 0 {
                title.side1_character_confirmed = 0;
                title.play_se(events, SOUND_BACK, 0);
                for index in [93 + characters[1] * 2, 61 + characters[1] * 2] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0xFF);
                    }
                }
            } else if cancel && title.side0_character_confirmed == 1 {
                title.side0_character_confirmed = 0;
                title.play_se(events, SOUND_BACK, 0);
                for index in [92 + characters[0] * 2, 60 + characters[0] * 2] {
                    if let Some(vm) = title.vms.get_mut(index as usize) {
                        set_vm_rgb(vm, 0xFF);
                    }
                }
                if let Some(vm) = title.vms.get_mut(190) {
                    vm.flags &= !F_DRAW_ENABLED;
                }
                update_character_selection_visuals(
                    title,
                    score,
                    0,
                    characters[0],
                    characters[0],
                    &TITLE_CHARACTER_ORDER_MODE123,
                );
            }
        }
        _ => {}
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

#[allow(clippy::too_many_arguments)]
fn switch_screen16(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    inputs: &crate::core::unsorted::input::InputStates,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    let input = inputs.shared();
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                manager.set_interrupt_array(&mut title.vms, 26);
                manager.execute_script_array(&mut title.vms, rng);
                let mut visible = 0;
                for &character in &TITLE_SCREEN16_ORDER {
                    if character > 13 || unlocked(score, 0, character) {
                        if let Some(vm) = title.vms.get_mut(207 + visible) {
                            manager.set_sprite(TITLE_ANM_SLOT, vm, character + 251);
                            vm.flags |= F_DRAW_ENABLED;
                        }
                        title.screen16_entries[visible] = character as i8;
                        visible += 1;
                    }
                }
                title.keyboard_selection = visible as i32 - 2;
                if visible < 16 {
                    for index in visible..16 {
                        if let Some(vm) = title.vms.get_mut(207 + index) {
                            vm.flags &= !F_DRAW_ENABLED;
                        }
                        title.screen16_entries[index] = -1;
                    }
                }
                for index in [189, 190] {
                    if let Some(vm) = title.vms.get_mut(index) {
                        vm.flags |= F_DRAW_ENABLED;
                    }
                }
                let selected_index = wrapped_cursor(title.keyboard_selection, 16);
                let selected = i32::from(title.screen16_entries[selected_index as usize]);
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                update_screen16_selection_visuals(
                    title,
                    score,
                    selected,
                    &TITLE_SCREEN16_ORDER,
                );
            }
            if title.state_timer2 == 8 {
                title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            let direction = move_cursor_four_way(title, input, 16, events);
            if direction != 0 {
                let mut guard = 0;
                while title.screen16_entries[wrapped_cursor(title.keyboard_selection, 16) as usize] < 0
                    && guard < 32
                {
                    title.keyboard_selection =
                        wrapped_cursor(title.keyboard_selection + direction, 16);
                    guard += 1;
                }
                let selected = i32::from(
                    title.screen16_entries[wrapped_cursor(title.keyboard_selection, 16) as usize],
                );
                update_screen16_selection_visuals(
                    title,
                    score,
                    selected,
                    &TITLE_SCREEN16_ORDER,
                );
            }
            if input.current_input & 0x100 != 0 {
                title.keyboard_selection += (rng.next_u32() & 0xF) as i32;
                if title.keyboard_selection >= 16 {
                    title.keyboard_selection -= 16;
                }
                let selected = i32::from(
                    title.screen16_entries[wrapped_cursor(title.keyboard_selection, 16) as usize],
                );
                update_screen16_selection_visuals(
                    title,
                    score,
                    selected,
                    &TITLE_SCREEN16_ORDER,
                );
            }
            if input.word_06 & 0x1001 != 0 {
                title.play_se(events, SOUND_SELECT, 0);
                events.push(MainMenuEvent::StopMusic);
                title.gm.stage_number = 0;
                if title.current_screen == TITLE_SCREEN_CHARACTER_STORY {
                    title.gm.sides[1].selector = 1;
                    title.gm.game_mode = 0;
                    title.gm.sides[0].selector = 0;
                } else if title.current_screen == TITLE_SCREEN_CHARACTER_EXTRA {
                    title.gm.sides[1].selector = 1;
                    title.gm.game_mode = 1;
                    title.gm.sides[0].selector = 0;
                } else if title.gm.replay_mode == 0 || title.gm.replay_mode == 4 {
                    title.gm.sides[1].selector = 0;
                    title.gm.sides[0].selector = 0;
                    title.gm.game_mode = 2;
                } else if title.gm.replay_mode == 1 {
                    title.gm.sides[1].selector = 1;
                    title.gm.sides[0].selector = 0;
                    title.gm.game_mode = 2;
                } else if title.gm.replay_mode == 2 {
                    title.gm.sides[1].selector = 0;
                    title.gm.sides[0].selector = 1;
                    title.gm.game_mode = 2;
                } else if title.gm.replay_mode == 3 {
                    title.gm.sides[1].selector = 1;
                    title.gm.sides[0].selector = 1;
                    title.gm.game_mode = 2;
                }
                title.gm.difficulty = i32::from(config.difficulty);
                title.gm.side0_life_setting = title.side0_character_setting;
                title.gm.side1_life_setting = title.side1_character_setting;
                let mut stage = i32::from(
                    title.screen16_entries[wrapped_cursor(title.keyboard_selection, 16) as usize],
                );
                if stage == 14 {
                    stage = -1;
                } else if stage == 15 {
                    stage = -2;
                }
                title.gm.selected_stage = stage;
                title.finished = true;
                start_game(title, events, config.difficulty == 4);
                return 0;
            }
            if input.word_06 & 0x000A != 0 {
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                title.change_current_screen(TITLE_SCREEN_MATCH_CHARACTER_SELECT);
                if title.gm.replay_mode == 0 {
                    title.update_screen8_mode0(manager, inputs, config, score, rng, events);
                } else if (1..=3).contains(&title.gm.replay_mode) {
                    title.update_screen8_mode123(manager, inputs, config, score, rng, events);
                }
                return 1;
            }
        }
        _ => {}
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

fn set_indexed_sprite_choice(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    choice: i32,
    vm_index: i32,
) {
    let Some(vm) = title.vms.get_mut(vm_index as usize) else {
        return;
    };
    let sprite = i32::from(vm.base_sprite_index) + 2 * choice;
    manager.set_sprite(TITLE_ANM_SLOT, vm, sprite);
    vm.pending_interrupt = 7;
}

fn set_two_digit_vm_value(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    first_index: usize,
    value: i16,
) {
    let base0 = title
        .vms
        .get(first_index)
        .map_or(0, |vm| i32::from(vm.base_sprite_index));
    let base1 = title
        .vms
        .get(first_index + 1)
        .map_or(0, |vm| i32::from(vm.base_sprite_index));
    if value < 0 {
        for index in [first_index, first_index + 1] {
            if let Some(vm) = title.vms.get_mut(index) {
                vm.flags &= !F_DRAW_ENABLED;
            }
        }
    } else {
        let v = i32::from(value);
        if let Some(vm) = title.vms.get_mut(first_index) {
            manager.set_sprite(TITLE_ANM_SLOT, vm, base0 + 2 * (v / 10));
        }
        if let Some(vm) = title.vms.get_mut(first_index + 1) {
            manager.set_sprite(TITLE_ANM_SLOT, vm, base1 + 2 * (v % 10));
        }
        for index in [first_index, first_index + 1] {
            if let Some(vm) = title.vms.get_mut(index) {
                vm.flags |= F_DRAW_ENABLED;
            }
        }
    }
}

fn key_device(config: &GameConfig, side: i32) -> u8 {
    if side == 0 {
        config.value_b7
    } else {
        config.value_b8
    }
}

fn set_key_device(config: &mut GameConfig, side: i32, device: u8) {
    if side == 0 {
        config.value_b7 = device;
    } else {
        config.value_b8 = device;
    }
}

fn key_device_conflict(other: u8, candidate: u8) -> bool {
    (other == 1 && candidate == 1)
        || (other == 0 && candidate == 0)
        || (other == 2 && matches!(candidate, 2..=4))
        || (other == 3 && matches!(candidate, 2 | 3))
        || (other == 4 && matches!(candidate, 2 | 4))
}

fn set_key_config_colors(title: &mut MainMenu, device: u8) {
    let color = if device >= 2 {
        [0x60, 0x60, 0x60, 0xFF]
    } else {
        [0xFF, 0xFF, 0xFF, 0xFF]
    };
    for index in (40..=44).chain(50..=59) {
        if let Some(vm) = title.vms.get_mut(index) {
            vm.color1 = color;
        }
    }
}

fn update_key_config_digits(title: &mut MainMenu, manager: &mut SpriteEngine) {
    let binding = if title.key_config_side == 0 { 0 } else { 3 };
    let words = title.key_config_mapping[binding].words;
    for (pair, slot) in [(50usize, 0usize), (52, 1), (54, 2), (56, 8), (58, 3)] {
        set_two_digit_vm_value(title, manager, pair, words[slot] as i16);
    }
}

fn update_key_config_choices(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    config: &GameConfig,
) {
    let side = title.key_config_side.clamp(0, 1);
    let device = key_device(config, side);
    let focus = config.side_focus_mode[side as usize];
    set_indexed_sprite_choice(title, manager, side, 47);
    set_indexed_sprite_choice(title, manager, i32::from(device), 48);
    set_indexed_sprite_choice(title, manager, i32::from(focus), 49);
    set_indexed_sprite_choice(title, manager, i32::from(focus), 42);
    set_key_config_colors(title, device);
}

fn swap_duplicate_mapping_word(words: &mut [u16; 9], incoming: u16, replacement: u16) {
    for index in [0usize, 1, 2, 4, 5, 6, 7, 3, 8] {
        if words[index] == incoming {
            words[index] = replacement;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn switch_key_config(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &mut GameConfig,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    pad_buttons: [u32; 2],
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    let _ = score;
    if title.current_screen_state == TITLE_SUBSCREEN_STATE_INIT {
        if title.state_timer2 == 0 {
            manager.set_interrupt_array(&mut title.vms, 4);
            manager.execute_script_array(&mut title.vms, rng);
            title.menu_vm_start = 37;
            title.menu_item_count = 10;
            title.update_menu_selection(manager);
            title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
            title.state_timer = 0;
            title.key_config_ui_ready = 1;
            title.key_config_mapping = config.bindings;
            update_key_config_choices(title, manager, config);
            update_key_config_digits(title, manager);
            title.previous_cursor = -1;
        }
        title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
        for (help_index, text) in TITLE_KEY_CONFIG_HELP.iter().enumerate() {
            if let Some(vm) = title.embedded_vms.get_mut(help_index) {
                MainMenu::draw_help_text(manager, vm, text, rec);
            }
        }
    }
    let moved = title.move_cursor_vertical(input, 10, events);
    if moved != 0 {
        let side = title.key_config_side.clamp(0, 1);
        if key_device(config, side) >= 2 {
            let mut guard = 0;
            while (3..=7).contains(&title.keyboard_selection) && guard < 16 {
                title.keyboard_selection += moved;
                guard += 1;
            }
        }
        title.update_menu_selection(manager);
    }
    if title.previous_cursor != title.keyboard_selection {
        let selected = title.keyboard_selection.clamp(0, 9) as usize;
        title.current_help_text_vm = Some(selected);
        if let Some(vm) = title.embedded_vms.get_mut(selected) {
            vm.pending_interrupt = 1;
        }
    }
    title.previous_cursor = title.keyboard_selection;
    update_key_config_digits(title, manager);

    let side = title.key_config_side.clamp(0, 1);
    if key_device(config, side) < 2 {
        let device = usize::from(key_device(config, side));
        let buttons = pad_buttons.get(device).copied().unwrap_or(0);
        let mut key_to_change: i16 = 32;
        for bit in 0..32i16 {
            if buttons & (1u32 << bit) != 0 {
                key_to_change = bit;
                break;
            }
        }
        if key_to_change < 32 && title.last_controller_button != key_to_change {
            let binding = if side == 0 { 0 } else { 3 };
            let slot = match title.keyboard_selection {
                3 => Some(0usize),
                4 => Some(1),
                5 => Some(2),
                6 => Some(8),
                7 => Some(3),
                _ => None,
            };
            if let Some(slot) = slot {
                let old = title.key_config_mapping[binding].words[slot];
                let incoming = key_to_change as u16;
                swap_duplicate_mapping_word(
                    &mut title.key_config_mapping[binding].words,
                    incoming,
                    old,
                );
                title.key_config_mapping[binding].words[slot] = incoming;
                title.play_se(events, SOUND_SELECT, 0);
            }
        }
        title.last_controller_button = key_to_change;
    }

    if input.is_pressed_scrolling(LEFT) {
        match title.keyboard_selection {
            0 => {
                title.key_config_side = 1 - title.key_config_side;
                update_key_config_choices(title, manager, config);
                title.play_se(events, SOUND_MOVE_MENU, 0);
            }
            1 => {
                let side_cfg = title.key_config_side.clamp(0, 1);
                let other = key_device(config, 1 - side_cfg);
                let mut device = key_device(config, side_cfg);
                let mut guard = 0;
                loop {
                    if device == 0 {
                        device += 5;
                    }
                    device -= 1;
                    guard += 1;
                    if !key_device_conflict(other, device) || guard >= 16 {
                        break;
                    }
                }
                set_key_device(config, side_cfg, device);
                set_indexed_sprite_choice(title, manager, i32::from(device), 48);
                set_key_config_colors(title, device);
                title.play_se(events, SOUND_MOVE_MENU, 0);
            }
            2 => {
                let side_cfg = title.key_config_side.clamp(0, 1);
                let focus = &mut config.side_focus_mode[side_cfg as usize];
                if *focus == 0 {
                    *focus += 2;
                }
                *focus -= 1;
                let value = i32::from(*focus);
                set_indexed_sprite_choice(title, manager, value, 49);
                set_indexed_sprite_choice(title, manager, value, 42);
                title.play_se(events, SOUND_MOVE_MENU, 0);
            }
            _ => {}
        }
    }
    if input.is_pressed_scrolling(RIGHT) {
        match title.keyboard_selection {
            0 => {
                title.key_config_side = 1 - title.key_config_side;
                update_key_config_choices(title, manager, config);
                title.play_se(events, SOUND_MOVE_MENU, 0);
            }
            1 => {
                let side_cfg = title.key_config_side.clamp(0, 1);
                let other = key_device(config, 1 - side_cfg);
                let mut device = key_device(config, side_cfg);
                let mut guard = 0;
                loop {
                    device += 1;
                    if device >= 5 {
                        device -= 5;
                    }
                    guard += 1;
                    if !key_device_conflict(other, device) || guard >= 16 {
                        break;
                    }
                }
                set_key_device(config, side_cfg, device);
                set_indexed_sprite_choice(title, manager, i32::from(device), 48);
                set_key_config_colors(title, device);
                title.play_se(events, SOUND_MOVE_MENU, 0);
            }
            2 => {
                let side_cfg = title.key_config_side.clamp(0, 1);
                let focus = &mut config.side_focus_mode[side_cfg as usize];
                *focus += 1;
                if *focus >= 2 {
                    *focus -= 2;
                }
                let value = i32::from(*focus);
                set_indexed_sprite_choice(title, manager, value, 49);
                set_indexed_sprite_choice(title, manager, value, 42);
                title.play_se(events, SOUND_MOVE_MENU, 0);
            }
            _ => {}
        }
    }

    if input.word_06 & 0x1001 != 0 {
        match title.keyboard_selection {
            9 => {
                title.play_se(events, SOUND_BACK, 0);
                title.change_current_screen(TITLE_SCREEN_OPTIONS);
                config.bindings = title.key_config_mapping;
                title.keyboard_selection = TITLE_OPTIONS_ITEM_KEY_CONFIG;
                return 1;
            }
            8 => {
                title.play_se(events, SOUND_SELECT, 0);
                title.key_config_mapping = config.bindings;
                let side_cfg = title.key_config_side.clamp(0, 1);
                config.side_focus_mode[side_cfg as usize] = 0;
                set_key_device(config, side_cfg, side_cfg as u8);
                update_key_config_choices(title, manager, config);
            }
            _ => {}
        }
    }
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer = title.state_timer.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

fn take_music_line(data: &[u8], i: &mut usize, max: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while *i < data.len() && data[*i] != b'\r' && data[*i] != b'\n' {
        if out.len() < max {
            out.push(data[*i]);
        }
        *i += 1;
    }
    out
}

fn skip_music_newlines(data: &[u8], i: &mut usize) {
    while *i < data.len() && (data[*i] == b'\r' || data[*i] == b'\n') {
        *i += 1;
    }
}

fn music_locked_title(title: &[u8]) -> Vec<u8> {
    let short = &title[..title.len().min(5)];
    let mut out = Vec::new();
    if short.len() < 5 {
        out.extend(std::iter::repeat_n(b' ', 5 - short.len()));
    }
    out.extend_from_slice(short);
    out.push(b' ');
    for _ in 0..8 {
        out.extend_from_slice(&[0x81, 0x48]);
    }
    out
}

fn set_music_range_interrupts(title: &mut MainMenu, selected: i32, start: i32, count: i32) {
    for index in start..start + count {
        if let Some(vm) = title.vms.get_mut(index as usize) {
            vm.pending_interrupt = 8;
        }
    }
    if let Some(vm) = title.vms.get_mut((start + selected) as usize) {
        vm.pending_interrupt = 7;
    }
}

fn apply_music_listing(title: &mut MainMenu, track_count: i32) {
    let offset = title.music_listing_offset;
    for i in 0..offset.min(30) {
        if let Some(vm) = title.vms.get_mut(159 + i as usize) {
            vm.flags &= !F_DRAW_ENABLED;
        }
    }
    let visible_end = (offset + 10).min(track_count).max(offset);
    for i in offset..visible_end {
        if let Some(vm) = title.vms.get_mut(159 + i as usize) {
            vm.flags |= F_DRAW_ENABLED;
            vm.pos.y = ((i - offset + 1) * 18 + 104 - 20) as f32;
        }
    }
    for hidden in visible_end..=29 {
        if let Some(vm) = title.vms.get_mut(159 + hidden as usize) {
            vm.flags &= !F_DRAW_ENABLED;
        }
    }
}

fn play_selected_music(title: &MainMenu, events: &mut Vec<MainMenuEvent>) {
    let selected = title.music_selected_song_index.clamp(0, 31) as usize;
    if let Some(track) = title.music_tracks.get(selected) {
        let path = String::from_utf8_lossy(&track.path).into_owned();
        events.push(MainMenuEvent::PlayAudio(path));
    }
}

#[allow(clippy::too_many_arguments)]
fn switch_music_room(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    score: &ScoreData,
    rng: &mut Rng,
    rec: &mut Recorder,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    if title.current_screen_state == TITLE_SUBSCREEN_STATE_INIT {
        if title.state_timer2 == 0 {
            title.ensure_surface("title/music00.png", events);
            manager.set_interrupt_array(&mut title.vms, 16);
            manager.execute_script_array(&mut title.vms, rng);
            title.keyboard_selection = 0;
            title.music_listing_offset = 0;
            title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
            title.state_timer = 0;
            if title.music_tracks.is_empty() {
                log::warn!("music room: sprt/musiccmt.txt was not loaded");
            }
            let track_count = title.music_tracks.len().min(32) as i32;
            if track_count > 0 {
                let mut row_y = 18i32;
                for vm_index in 0..track_count as usize {
                    let script_index = 159 + vm_index;
                    let unlocked = score
                        .play_stats
                        .bgm_unlocked
                        .get(vm_index)
                        .is_some_and(|&v| v != 0);
                    let text = if unlocked {
                        title.music_tracks[vm_index].title.clone()
                    } else {
                        music_locked_title(&title.music_tracks[vm_index].title)
                    };
                    let (color, shadow) = if unlocked {
                        (0x00D0_E0FFu32, 0x0030_2080u32)
                    } else {
                        (0x0080_A0A0u32, 0x0010_0040u32)
                    };
                    if let Some(vm) = title.vms.get_mut(script_index) {
                        let _ = manager.set_and_execute_script_idx(
                            TITLE_ANM_SLOT,
                            vm,
                            script_index,
                            rng,
                        );
                        manager.draw_text_left(vm, color, shadow, &text, rec);
                        vm.pos = Float3::new(93.0, (row_y + 104 - 20) as f32, 0.0);
                        vm.flags = (vm.flags & !0x1800) | 0x1800;
                    }
                    row_y += 18;
                }
            }
            set_music_range_interrupts(title, title.keyboard_selection, 159, track_count);
            apply_music_listing(title, track_count);
            title.music_selected_song_index = title.keyboard_selection;
            for i in 0..8usize {
                if let Some(vm) = title.embedded_vms.get_mut(49 + i) {
                    let _ = manager.set_and_execute_script_idx(
                        TEXT_ANM_SLOT,
                        vm,
                        6 + i,
                        rng,
                    );
                }
            }
            title.music_paused = 0;
        }
        if title.state_timer2 == 8 {
            title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            title.state_timer2 = 0;
        }
        for i in 0..8usize {
            if let Some(vm) = title.embedded_vms.get_mut(49 + i) {
                manager.execute_script(vm, rng);
            }
        }
        title.state_timer = title.state_timer.wrapping_add(1);
        title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
        title.state_timer2 = title.state_timer2.wrapping_add(1);
        return 1;
    }
    if title.current_screen_state == TITLE_SUBSCREEN_STATE_ACTIVE {
        let timer = title.state_timer2;
        if (2..=16).contains(&timer) && timer % 2 == 0 {
            let desc_index = ((timer / 2) - 1) as usize;
            if desc_index < 8 {
                let selected = title.music_selected_song_index.clamp(0, 31) as usize;
                let unlocked = score
                    .play_stats
                    .bgm_unlocked
                    .get(selected)
                    .is_some_and(|&v| v != 0);
                let text = if unlocked {
                    title
                        .music_tracks
                        .get(selected)
                        .and_then(|t| t.descriptions.get(desc_index))
                        .cloned()
                        .unwrap_or_default()
                } else {
                    sjis::encode(TITLE_BGM_NOT_UNLOCKED_WARNING[desc_index])
                        .into_bytes()
                };
                if let Some(vm) = title.embedded_vms.get_mut(49 + desc_index) {
                    vm.pending_interrupt = 1;
                    manager.draw_text_left(vm, 0x00E0_E0FF, 0x0030_2080, &text, rec);
                }
            }
        }
        let track_count = title.music_tracks.len().min(32) as i32;
        if title.move_cursor_vertical(input, track_count, events) != 0 {
            if title.keyboard_selection < title.music_listing_offset {
                title.music_listing_offset = title.keyboard_selection;
            } else if title.keyboard_selection >= title.music_listing_offset + 10 {
                title.music_listing_offset = title.keyboard_selection - 9;
                if title.music_listing_offset < 0 {
                    title.music_listing_offset = 0;
                }
            }
            set_music_range_interrupts(title, title.keyboard_selection, 159, track_count);
            apply_music_listing(title, track_count);
        }
        if input.word_06 & 0x0004 != 0 {
            events.push(MainMenuEvent::FadeOutMusic);
        }
        if input.word_06 & 0x0200 != 0 {
            let will_pause = title.music_paused == 0;
            events.push(MainMenuEvent::PauseMusic(will_pause));
            title.music_paused = 1 - title.music_paused;
        }
        if input.word_06 & 0x4000 != 0 {
            if title.music_paused != 0 {
                events.push(MainMenuEvent::PauseMusic(false));
            }
            title.music_paused = 0;
            play_selected_music(title, events);
        }
        if input.word_06 & 0x1001 != 0 {
            if title.music_paused != 0 {
                events.push(MainMenuEvent::PauseMusic(false));
            }
            title.music_selected_song_index = title.keyboard_selection;
            title.music_paused = 0;
            play_selected_music(title, events);
            title.state_timer2 = 0;
            for i in 0..8usize {
                if let Some(vm) = title.embedded_vms.get_mut(49 + i) {
                    let _ = manager.set_and_execute_script_idx(
                        TEXT_ANM_SLOT,
                        vm,
                        6 + i,
                        rng,
                    );
                }
            }
            for i in 0..8usize {
                if let Some(vm) = title.embedded_vms.get_mut(49 + i) {
                    manager.execute_script(vm, rng);
                }
            }
            title.state_timer = title.state_timer.wrapping_add(1);
            title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
            title.state_timer2 = title.state_timer2.wrapping_add(1);
            return 1;
        }
        if input.word_06 & 0x000A != 0 {
            title.play_se(events, SOUND_BACK, 0);
            title.state_timer = 0;
            title.change_current_screen(TITLE_SCREEN_START_MENU);
            title.keyboard_selection = 5;
            return 1;
        }
        for i in 0..8usize {
            if let Some(vm) = title.embedded_vms.get_mut(49 + i) {
                manager.execute_script(vm, rng);
            }
        }
        title.state_timer = title.state_timer.wrapping_add(1);
        title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
        title.state_timer2 = title.state_timer2.wrapping_add(1);
        return 1;
    }
    1
}

fn replay_c_bytes(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..end]
}

fn replay_field8(bytes: &[u8]) -> Vec<u8> {
    let raw = replay_c_bytes(bytes);
    let mut out = Vec::with_capacity(raw.len().max(8));
    if raw.len() < 8 {
        out.extend(std::iter::repeat_n(b' ', 8 - raw.len()));
    }
    out.extend_from_slice(raw);
    out
}

fn replay_slot_line(title: &MainMenu, index: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let slot = title.replay_slots.get(index).and_then(|s| s.as_ref());
    if index < 25 {
        out.extend_from_slice(format!("No.{:02} ", index + 1).as_bytes());
    } else if let Some(replay) = slot {
        if let Some(path) = title.replay_paths.get(index).and_then(|p| p.as_deref()) {
            let pb = path.as_bytes();
            if pb.len() > 18 {
                out.extend_from_slice(&pb[15..19]);
            } else {
                out.extend_from_slice(b"user");
            }
        } else {
            out.extend_from_slice(b"user");
        }
        out.extend_from_slice(b"  ");
        let _ = replay;
    } else {
        out.extend_from_slice(b"user  ");
    }
    let (name, time) = match slot {
        Some(replay) => (
            replay_field8(&replay.payload.player_name),
            replay_field8(&replay.payload.play_time),
        ),
        None => (b"--------".to_vec(), b"--/--/--".to_vec()),
    };
    out.extend_from_slice(&name);
    out.push(b' ');
    out.extend_from_slice(&time);
    out
}

fn draw_replay_menu(title: &mut MainMenu) {
    match title.current_screen_state {
        1 => {
            let mut pos = Float3::new(32.0, 90.0, 0.0);
            for i in 0..50usize {
                if i == 25 {
                    pos.x = 352.0;
                    pos.y = 90.0;
                }
                title.ascii.color = if i as i32 == title.keyboard_selection {
                    0xFFFF_FFFF
                } else {
                    0xFF80_8080
                };
                let line = replay_slot_line(title, i);
                title.ascii.add_bytes(pos, &line);
                pos.y += 13.0;
            }
        }
        2 => {
            let selected = title.selected_replay.clamp(0, 49) as usize;
            let Some(replay) = title
                .replay_slots
                .get(selected)
                .and_then(|s| s.as_ref())
                .cloned()
            else {
                title.ascii.color = 0xFFFF_FFFF;
                title.ascii.is_selected = 0;
                return;
            };
            let mut pos = Float3::new(
                if selected >= 25 { 352.0 } else { 32.0 },
                selected as f32 * 13.0 + 90.0,
                0.0,
            );
            let target = Float3::new(216.5, 160.0, 0.0);
            if title.state_timer2 < 10 {
                let t = title.state_timer2 as f32 * 0.1;
                pos = pos + (target - pos) * t;
            } else {
                pos = target;
            }
            let line = replay_slot_line(title, selected);
            title.ascii.color = 0xFFFF_FFFF;
            title.ascii.add_bytes(pos, &line);

            let mut info_pos = Float3::new(221.0, 240.0, 0.0);
            let difficulty = TITLE_REPLAY_DIFFICULTY_NAMES
                .get(replay.payload.difficulty as usize)
                .copied()
                .unwrap_or("Normal ");
            let text = match replay.payload.game_mode {
                0 => format!("{}  -{}-", TITLE_REPLAY_MODE_NAMES[0], difficulty),
                1 => TITLE_REPLAY_MODE_NAMES[1].to_owned(),
                2 => {
                    let mode = TITLE_REPLAY_MATCH_NAMES
                        .get(replay.payload.replay_mode as usize)
                        .copied()
                        .unwrap_or(TITLE_REPLAY_MATCH_NAMES[0]);
                    format!("{mode}  -{difficulty}-")
                }
                _ => String::new(),
            };
            if !text.is_empty() {
                info_pos.x = 320.0 - text.len() as f32 * 4.5;
                title.ascii.add_string(info_pos, &text);
            }

            let mut stage_pos = Float3::new(230.0, 270.0, 0.0);
            for i in 0..10usize {
                let Some(stream0) = replay.streams[0][i].as_ref() else {
                    continue;
                };
                let char0 = stream0.header.character_id as usize;
                let char1 = replay.streams[1][i]
                    .as_ref()
                    .map_or(0usize, |s| usize::from(s.header.character_id));
                let name0 = TITLE_REPLAY_CHARACTER_NAMES
                    .get(char0)
                    .copied()
                    .unwrap_or("     ");
                let name1 = TITLE_REPLAY_CHARACTER_NAMES
                    .get(char1)
                    .copied()
                    .unwrap_or("     ");
                let n0 = &name0.as_bytes()[..name0.len().min(8)];
                let n1 = &name1.as_bytes()[..name1.len().min(8)];
                let mut line = Vec::new();
                line.extend_from_slice(n0);
                line.extend_from_slice(b" vs ");
                line.extend_from_slice(n1);
                title.ascii.color = if i as i32 == title.keyboard_selection {
                    0xFFFF_FFFF
                } else {
                    0xFF80_8080
                };
                title.ascii.add_bytes(stage_pos, &line);
                stage_pos.y += 13.0;
            }
        }
        _ => {}
    }
    title.ascii.color = 0xFFFF_FFFF;
    title.ascii.is_selected = 0;
}

fn stage_available(title: &MainMenu, replay_index: i32, stage: i32) -> bool {
    let replay_index = wrapped_cursor(replay_index, 50) as usize;
    let stage = wrapped_cursor(stage, 10) as usize;
    title
        .replay_slots
        .get(replay_index)
        .and_then(|s| s.as_ref())
        .and_then(|r| r.streams[0].get(stage))
        .is_some_and(|s| s.is_some())
}

fn switch_replay_menu(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    config: &GameConfig,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                title.gm.flags &= !8;
                if title.previous_screen != TITLE_SCREEN_REPLAY_MENU {
                    title.ensure_surface("title/replay00.png", events);
                }
                manager.set_interrupt_array(&mut title.vms, 22);
                title.keyboard_selection = 0;
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                title.replay_slot_count = 50;
            }
            if title.state_timer2 >= 8 {
                title.current_screen_state = 1;
                title.state_timer = 0;
            }
        }
        1 => {
            if input.is_pressed_scrolling(UP) {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                title.keyboard_selection = wrapped_cursor(title.keyboard_selection - 1, 50);
                title.state_timer = 0;
            }
            if input.is_pressed_scrolling(DOWN) {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                title.keyboard_selection = wrapped_cursor(title.keyboard_selection + 1, 50);
                title.state_timer = 0;
            }
            if input.is_pressed_scrolling(LEFT) {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                title.keyboard_selection = wrapped_cursor(title.keyboard_selection - 25, 50);
                title.state_timer = 0;
            }
            if input.is_pressed_scrolling(RIGHT) {
                title.play_se(events, SOUND_MOVE_MENU, 0);
                title.keyboard_selection = wrapped_cursor(title.keyboard_selection + 25, 50);
                title.state_timer = 0;
            }
            if input.word_06 & 0x000A != 0 {
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                title.change_current_screen(TITLE_SCREEN_START_MENU);
                title.keyboard_selection = 3;
                return 1;
            }
            if input.word_06 & 0x1001 != 0 {
                let index = wrapped_cursor(title.keyboard_selection, 50) as usize;
                if title
                    .replay_slots
                    .get(index)
                    .and_then(|s| s.as_ref())
                    .is_some()
                {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.selected_replay = title.keyboard_selection;
                    title.current_screen_state = 2;
                    title.state_timer = 0;
                    title.keyboard_selection = 0;
                    title.state_timer2 = 0;
                    let mut guard = 0;
                    while !stage_available(title, title.selected_replay, title.keyboard_selection)
                        && guard < 10
                    {
                        title.keyboard_selection =
                            wrapped_cursor(title.keyboard_selection + 1, 10);
                        guard += 1;
                    }
                } else {
                    title.play_se(events, SOUND_INVALID_ACTION, 0);
                }
            }
        }
        2 => {
            let direction = title.move_cursor_vertical(input, 10, events);
            if direction != 0 {
                let mut guard = 0;
                while !stage_available(title, title.selected_replay, title.keyboard_selection)
                    && guard < 10
                {
                    title.keyboard_selection =
                        wrapped_cursor(title.keyboard_selection + direction, 10);
                    guard += 1;
                }
            }
            if input.word_06 & 0x000A != 0 {
                title.current_screen_state = 1;
                title.state_timer = 0;
                title.keyboard_selection = title.selected_replay;
            }
            if input.word_06 & 0x1001 != 0 {
                let selected = title.selected_replay.clamp(0, 49) as usize;
                let Some(replay) = title
                    .replay_slots
                    .get(selected)
                    .and_then(|s| s.as_ref())
                    .cloned()
                else {
                    return 1;
                };
                title.gm.sides[0].character_id = title.side0_character_cursor;
                title.gm.sides[1].character_id = 0;
                title.gm.stage_number = title.keyboard_selection;
                title.gm.difficulty = i32::from(replay.payload.difficulty);
                title.gm.selected_replay_path = title
                    .replay_paths
                    .get(selected)
                    .and_then(|p| p.clone())
                    .unwrap_or_default();
                title.gm.flags |= 8;
                match replay.payload.game_mode {
                    0 => {
                        title.gm.sides[1].selector = 1;
                        title.gm.game_mode = 0;
                        title.gm.sides[0].selector = 0;
                    }
                    1 => {
                        title.gm.sides[1].selector = 1;
                        title.gm.game_mode = 1;
                        title.gm.sides[0].selector = 0;
                    }
                    _ => match replay.payload.replay_mode {
                        0 => {
                            title.gm.sides[1].selector = 0;
                            title.gm.sides[0].selector = 0;
                            title.gm.game_mode = 2;
                        }
                        1 => {
                            title.gm.sides[1].selector = 1;
                            title.gm.sides[0].selector = 0;
                            title.gm.game_mode = 2;
                        }
                        2 => {
                            title.gm.sides[1].selector = 0;
                            title.gm.sides[0].selector = 1;
                            title.gm.game_mode = 2;
                        }
                        3 => {
                            title.gm.sides[1].selector = 1;
                            title.gm.sides[0].selector = 1;
                            title.gm.game_mode = 2;
                        }
                        4 => {
                            title.gm.sides[1].selector = 0;
                            title.gm.sides[0].selector = 0;
                            title.gm.game_mode = 2;
                        }
                        _ => {}
                    },
                }
                title.gm.difficulty = i32::from(config.difficulty);
                title.finished = true;
                start_game(title, events, config.difficulty == 4);
                return 0;
            }
        }
        _ => {}
    }
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer = title.state_timer.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

fn move_cursor_horizontal_keys(
    title: &mut MainMenu,
    input: &crate::core::unsorted::input::ReplayInputState,
    count: i32,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    if count == 0 {
        return 0;
    }
    if input.is_pressed_scrolling(LEFT) {
        title.keyboard_selection = title.keyboard_selection.wrapping_sub(1);
        if title.keyboard_selection < 0 {
            title.keyboard_selection += count;
        }
        title.play_se(events, SOUND_MOVE_MENU, 0);
        -1
    } else if input.is_pressed_scrolling(RIGHT) {
        title.keyboard_selection = title.keyboard_selection.wrapping_add(1);
        if title.keyboard_selection >= count {
            title.keyboard_selection -= count;
        }
        title.play_se(events, SOUND_MOVE_MENU, 0);
        1
    } else {
        0
    }
}

fn switch_result_view(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    score: &mut ScoreData,
    rng: &mut Rng,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                title.ensure_surface("title/result00.png", events);
                manager.set_interrupt_array(&mut title.vms, 16);
                manager.execute_script_array(&mut title.vms, rng);
                title.keyboard_selection = 0;
                title.name_bank_index = 0;
                set_character_cursor_reverse(
                    title,
                    manager,
                    TITLE_RESULT_CHARACTER_ORDER[0],
                    60,
                    16,
                    2,
                    false,
                );
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                title.current_help_text_vm = None;
                title.name_slot_index = 0;
            }
            if title.state_timer2 == 8 {
                title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            let word = input.word_06;
            let mut step = title.title_result_unlock_step;
            if step < 3 {
                if word & 0x2000 != 0 {
                    step += 1;
                } else if word != 0 {
                    step = 0;
                }
            } else if step < 7 {
                if word & 0x0400 != 0 {
                    step += 1;
                } else if word != 0 {
                    step = 0;
                }
            } else if step < 8 {
                if word & 0x0200 != 0 {
                    step += 1;
                } else if word != 0 {
                    step = 0;
                }
            } else if step < 10 {
                if word & 0x4000 != 0 {
                    step += 1;
                } else if word != 0 {
                    step = 0;
                }
            }
            if step >= 10 {
                score.play_stats.character_unlocked[0].fill(1);
                for i in 0..=13 {
                    score.play_stats.character_unlocked[1][i] = 1;
                    score.play_stats.character_unlocked[2][i] = 1;
                }
                title.play_se(events, SOUND_EXTEND, 0);
                step = 0;
            }
            title.title_result_unlock_step = step;

            let direction = move_cursor_horizontal_keys(title, input, 14, events);
            if direction != 0 {
                let mut guard = 0;
                loop {
                    let idx = title.keyboard_selection.clamp(0, 15) as usize;
                    if score.play_stats.character_unlocked[1][idx] != 0
                        || score.play_stats.character_unlocked[2][idx] != 0
                    {
                        break;
                    }
                    title.keyboard_selection =
                        wrapped_cursor(title.keyboard_selection + direction, 16);
                    guard += 1;
                    if guard >= 32 {
                        break;
                    }
                }
                let idx = title.keyboard_selection.clamp(0, 15) as usize;
                let character = TITLE_RESULT_CHARACTER_ORDER[idx];
                set_character_cursor_reverse(title, manager, character, 60, 16, 2, false);
                title.name_bank_index = character;
            }

            if word & 0x000A != 0 {
                title.play_se(events, SOUND_BACK, 0);
                title.state_timer = 0;
                title.change_current_screen(TITLE_SCREEN_START_MENU);
                title.keyboard_selection = 4;
                return 1;
            }
        }
        _ => {}
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

fn switch_result_name_entry(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    score: &mut ScoreData,
    rng: &mut Rng,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    match title.current_screen_state {
        TITLE_SUBSCREEN_STATE_INIT => {
            if title.state_timer2 == 0 {
                events.push(MainMenuEvent::StopMusic);
                title.ensure_surface("title/result00.png", events);
                if title.vms.is_empty() {
                    title.vms = vec![Sprite::default(); 223];
                    manager.execute_anm_idx_array(TITLE_ANM_SLOT, &mut title.vms, 0, rng);
                }
                manager.set_interrupt_array(&mut title.vms, 16);
                manager.execute_script_array(&mut title.vms, rng);
                if title.gm.game_mode == 2 {
                    title.state_timer = 0;
                    title.change_current_screen(TITLE_SCREEN_REPLAY_SAVE);
                    return 1;
                }
                title.name_bank_index = title.gm.sides[0].character_id;
                title.replay_name_cursor = 0;
                let bank = title.name_bank_index.clamp(0, 15);
                set_character_cursor_reverse(title, manager, bank, 60, 16, 2, false);
                title.keyboard_selection = NAME_KEY_CONFIRM;
                title.current_screen_state = TITLE_SUBSCREEN_STATE_INIT;
                title.state_timer = 0;
                title.name_slot_index =
                    title.result_score_record.insert_into(&mut score.title_table) as i32;
                if title.name_slot_index < 5 {
                    let name = score.last_name.name;
                    if let Some(rec) = score.record_mut(
                        bank.max(0) as usize,
                        title.gm.difficulty.clamp(0, 4) as usize,
                        title.name_slot_index as usize,
                    ) {
                        rec.name = name;
                    }
                }
            }
            if title.state_timer2 == 8 {
                title.current_screen_state = TITLE_SUBSCREEN_STATE_ACTIVE;
            }
        }
        TITLE_SUBSCREEN_STATE_ACTIVE => {
            let slot = title.name_slot_index;
            if slot < 5 {
                if input.is_pressed_scrolling(UP) {
                    title.play_se(events, SOUND_MOVE_MENU, 0);
                    title.keyboard_selection -= NAME_KEY_COLUMNS;
                    if title.keyboard_selection < 0 {
                        title.keyboard_selection += NAME_KEY_COUNT;
                    }
                    if title.keyboard_selection == NAME_KEY_GAP {
                        title.keyboard_selection = 77;
                    }
                    title.state_timer = 0;
                }
                if input.is_pressed_scrolling(DOWN) {
                    title.play_se(events, SOUND_MOVE_MENU, 0);
                    title.keyboard_selection += NAME_KEY_COLUMNS;
                    if title.keyboard_selection >= NAME_KEY_COUNT {
                        title.keyboard_selection -= NAME_KEY_COUNT;
                    }
                    if title.keyboard_selection == NAME_KEY_GAP {
                        title.keyboard_selection = 13;
                    }
                    title.state_timer = 0;
                }
                if input.is_pressed_scrolling(LEFT) {
                    title.play_se(events, SOUND_MOVE_MENU, 0);
                    if title.keyboard_selection % NAME_KEY_COLUMNS == 0 {
                        title.keyboard_selection += NAME_KEY_CONFIRM_COLUMN;
                    } else {
                        title.keyboard_selection -= 1;
                        if title.keyboard_selection == NAME_KEY_GAP {
                            title.keyboard_selection = 92;
                        }
                    }
                    title.state_timer = 0;
                }
                if input.is_pressed_scrolling(RIGHT) {
                    title.play_se(events, SOUND_MOVE_MENU, 0);
                    if title.keyboard_selection % NAME_KEY_COLUMNS == NAME_KEY_CONFIRM_COLUMN {
                        title.keyboard_selection -= NAME_KEY_CONFIRM_COLUMN;
                    } else {
                        title.keyboard_selection += 1;
                        if title.keyboard_selection == NAME_KEY_GAP {
                            title.keyboard_selection = 94;
                        }
                    }
                    title.state_timer = 0;
                }
            }
            if input.word_06 & 0x1001 != 0 {
                if title.keyboard_selection == NAME_KEY_CONFIRM {
                    let encoded = score.encode(rng);
                    events.push(MainMenuEvent::SaveScore(encoded));
                    title.play_se(events, SOUND_BACK, 0);
                    title.state_timer = 0;
                    title.change_current_screen(TITLE_SCREEN_REPLAY_SAVE);
                    if slot < 5
                        && let Some(rec) = score.record_mut(
                            title.name_bank_index.clamp(0, 15) as usize,
                            title.gm.difficulty.clamp(0, 4) as usize,
                            slot as usize,
                        )
                    {
                        score.last_name.name = rec.name;
                    }
                    return 1;
                }
                if slot < 5 {
                    let value = if title.keyboard_selection == NAME_KEY_SPACE {
                        b' '
                    } else {
                        let idx = title.keyboard_selection.clamp(0, 95) as usize;
                        TITLE_ALPHABET[idx]
                    };
                    if let Some(rec) = score.record_mut(
                        title.name_bank_index.clamp(0, 15) as usize,
                        title.gm.difficulty.clamp(0, 4) as usize,
                        slot as usize,
                    ) {
                        let cursor = title.replay_name_cursor.clamp(0, 7) as usize;
                        rec.name[cursor] = value;
                    }
                    title.play_se(events, SOUND_SELECT, 0);
                    if title.replay_name_cursor < 7 {
                        title.replay_name_cursor += 1;
                    } else {
                        title.keyboard_selection = NAME_KEY_CONFIRM;
                    }
                    title.state_timer = 0;
                }
            }
            if input.word_06 & 0x000A != 0 {
                title.play_se(events, SOUND_BACK, 0);
                if slot < 5
                    && let Some(rec) = score.record_mut(
                        title.name_bank_index.clamp(0, 15) as usize,
                        title.gm.difficulty.clamp(0, 4) as usize,
                        slot as usize,
                    )
                {
                    if title.replay_name_cursor == 7 && rec.name[7] != b' ' {
                        rec.name[7] = b' ';
                    } else if title.replay_name_cursor > 0 {
                        title.replay_name_cursor -= 1;
                        let cursor = title.replay_name_cursor.clamp(0, 7) as usize;
                        rec.name[cursor] = b' ';
                    }
                }
                title.state_timer = 0;
            }
        }
        _ => {}
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

fn draw_result(title: &mut MainMenu, score: &ScoreData) {
    let (mask, highlight): (u32, i32) = if title.current_screen == TITLE_SCREEN_RESULT_VIEW {
        (0xFF, 99)
    } else if title.current_screen == TITLE_SCREEN_RESULT_NAME_ENTRY {
        (1u32 << title.gm.difficulty.clamp(0, 30), title.name_slot_index)
    } else {
        return;
    };
    let alpha: u32 = if title.state_timer2 < 30 {
        (title.state_timer2.max(0) as u32 * 255) / 30
    } else {
        255
    };
    let sections: [(usize, f32, f32, &str, u32); 5] = [
        (0, 102.0, 80.0, "Easy Ranking", 0xD0_FF_D0),
        (1, 358.0, 80.0, "Normal Ranking", 0xD0_FF_D0),
        (2, 102.0, 192.0, "Hard Ranking", 0xFF_F0_D0),
        (3, 358.0, 192.0, "Lunatic Ranking", 0xFF_C0_C0),
        (4, 102.0, 304.0, "Extra Ranking", 0xFF_C0_F0),
    ];
    let bank = title.name_bank_index.clamp(0, 15) as usize;
    for (difficulty, x, y, heading, heading_rgb) in sections {
        let heading_color = if mask & (1 << difficulty) != 0 {
            heading_rgb
        } else {
            0x80_80_80
        };
        let mut pos = Float3::new(x, y, 0.0);
        title.ascii.color = (alpha << 24) | heading_color;
        title.ascii.add_string(pos, heading);
        pos.y += 16.0;
        for (rank, rank_label) in TITLE_RANK_LABELS.iter().enumerate() {
            let row_color = if mask & (1 << difficulty) != 0 {
                if highlight == rank as i32 {
                    0xFF_F0_EF
                } else {
                    0xC0_F0_FF
                }
            } else {
                0x80_90_90
            };
            title.ascii.color = (alpha << 24) | row_color;
            if mask & (1 << difficulty) != 0 && highlight == rank as i32 {
                let mut upos = pos;
                upos.x += ((title.replay_name_cursor + 4) * 9) as f32;
                title.ascii.add_bytes(upos, b"_");
            }
            if let Some(record) = score.record(bank, difficulty, rank) {
                let raw_name = replay_c_bytes(&record.name);
                let name = &raw_name[..raw_name.len().min(8)];
                let mut line = Vec::new();
                line.extend_from_slice(rank_label.as_bytes());
                line.push(b' ');
                line.extend_from_slice(name);
                line.push(b' ');
                line.extend_from_slice(format!("{:09}", record.score).as_bytes());
                line.extend_from_slice(record.score_digit.to_string().as_bytes());
                title.ascii.add_bytes(pos, &line);
            }
            pos.y += 16.0;
        }
    }
    if title.current_screen == TITLE_SCREEN_RESULT_NAME_ENTRY
        && title.name_slot_index < 5
        && title.current_screen_state >= 1
    {
        draw_name_keyboard(title, 348.0, 336.0);
    }
    title.ascii.color = 0xFFFF_FFFF;
    title.ascii.scale_x = 1.0;
    title.ascii.scale_y = 1.0;
}

fn name_keyboard_move(
    title: &mut MainMenu,
    input: &crate::core::unsorted::input::ReplayInputState,
    events: &mut Vec<MainMenuEvent>,
) {
    let mut sel = title.keyboard_selection;
    if input.is_pressed_scrolling(UP) {
        title.play_se(events, SOUND_MOVE_MENU, 0);
        sel -= NAME_KEY_COLUMNS;
        if sel < 0 {
            sel += NAME_KEY_COUNT;
        }
        if sel == NAME_KEY_GAP {
            sel = 77;
        }
        title.state_timer = 0;
    }
    if input.is_pressed_scrolling(DOWN) {
        title.play_se(events, SOUND_MOVE_MENU, 0);
        sel += NAME_KEY_COLUMNS;
        if sel >= NAME_KEY_COUNT {
            sel -= NAME_KEY_COUNT;
        }
        if sel == NAME_KEY_GAP {
            sel = 13;
        }
        title.state_timer = 0;
    }
    if input.is_pressed_scrolling(LEFT) {
        title.play_se(events, SOUND_MOVE_MENU, 0);
        if sel % NAME_KEY_COLUMNS == 0 {
            sel += NAME_KEY_CONFIRM_COLUMN;
        } else {
            sel -= 1;
            if sel == NAME_KEY_GAP {
                sel = 92;
            }
        }
        title.state_timer = 0;
    }
    if input.is_pressed_scrolling(RIGHT) {
        title.play_se(events, SOUND_MOVE_MENU, 0);
        if sel % NAME_KEY_COLUMNS == NAME_KEY_CONFIRM_COLUMN {
            sel -= NAME_KEY_CONFIRM_COLUMN;
        } else {
            sel += 1;
            if sel == NAME_KEY_GAP {
                sel = 94;
            }
        }
        title.state_timer = 0;
    }
    title.keyboard_selection = sel;
}

fn replay_save_slot_line(title: &MainMenu, index: usize) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(format!("No.{:02} ", index + 1).as_bytes());
    let slot = title.replay_slots.get(index).and_then(|s| s.as_ref());
    let name = match slot {
        Some(replay) => {
            let raw = replay_c_bytes(&replay.payload.player_name);
            raw[..raw.len().min(8)].to_vec()
        }
        None => b"--------".to_vec(),
    };
    let time = match slot {
        Some(replay) => replay_field8(&replay.payload.play_time),
        None => b"--/--/--".to_vec(),
    };
    out.extend_from_slice(&name);
    out.push(b' ');
    out.extend_from_slice(&time);
    out
}

fn draw_name_keyboard(title: &mut MainMenu, base_x: f32, base_y: f32) {
    let mut pos_y = base_y;
    for row in 0..NAME_KEY_ROWS {
        let mut pos_x = base_x;
        for col in 0..NAME_KEY_COLUMNS {
            pos_x += 12.0;
            let index = col + row * NAME_KEY_COLUMNS;
            let (mut offset_x, mut offset_y) = (0.0f32, 0.0f32);
            if title.keyboard_selection == index {
                title.ascii.color = 0xFFFF_FFC0;
                let t = title.state_timer.rem_euclid(64);
                let scale = if t < 32 {
                    (t % 32) as f32 * 0.025 + 1.2
                } else {
                    2.0 - (t % 32) as f32 * 0.025
                };
                title.ascii.scale_x = scale;
                title.ascii.scale_y = scale;
                offset_x = (scale - 1.0) * -8.0;
                offset_y = offset_x;
            } else {
                title.ascii.color = 0xC0C0_C0C0;
                title.ascii.scale_x = 1.0;
                title.ascii.scale_y = 1.0;
            }
            let mut byte = TITLE_ALPHABET[index.clamp(0, 95) as usize];
            if row == NAME_KEY_ROWS - 1 {
                if col == NAME_KEY_SPACE_COLUMN {
                    byte = 0x7F;
                } else if col == NAME_KEY_CONFIRM_COLUMN {
                    byte = 0x80;
                }
            }
            title.ascii.add_bytes(
                Float3::new(pos_x + offset_x, pos_y + offset_y, 0.0),
                &[byte],
            );
        }
        pos_y += 16.0;
    }
}

fn switch_replay_save(
    title: &mut MainMenu,
    manager: &mut SpriteEngine,
    input: &crate::core::unsorted::input::ReplayInputState,
    score: &mut ScoreData,
    rng: &mut Rng,
    events: &mut Vec<MainMenuEvent>,
) -> i32 {
    let mut early = false;
    match title.current_screen_state {
        0 => {
            if title.state_timer2 == 0 {
                if title.gm.flags & 0x2000 != 0 {
                    title.state_timer = 0;
                    title.change_current_screen(TITLE_SCREEN_START_MENU);
                    title.keyboard_selection = 0;
                    return 1;
                }
                title.ensure_surface("title/replay00.png", events);
                manager.set_interrupt_array(&mut title.vms, 19);
                manager.execute_script_array(&mut title.vms, rng);
                title.keyboard_selection = 0;
                title.replay_name = score.last_name.name;
                title.current_screen_state = 0;
                title.state_timer = 0;
                if title.gm.game_mode == 2 {
                    title.current_screen_state = 2;
                    title.state_timer2 = 0;
                    title.keyboard_selection = 0;
                    events.push(MainMenuEvent::ReloadReplays);
                    manager.set_interrupt_array(&mut title.vms, 22);
                    manager.execute_script_array(&mut title.vms, rng);
                } else {
                    title.menu_vm_start = 125;
                    title.menu_item_count = 2;
                    title.update_menu_selection(manager);
                }
            }
            if title.state_timer2 == 8 && title.current_screen_state == 0 {
                title.current_screen_state = 1;
            }
        }
        1 => {
            if move_cursor_horizontal_keys(title, input, 2, events) != 0 {
                title.update_menu_selection(manager);
            }
            let mut cancel_break = false;
            if input.word_06 & 0x000A != 0 {
                if title.keyboard_selection == 0 {
                    title.play_se(events, SOUND_BACK, 0);
                    title.keyboard_selection = 1;
                    title.update_menu_selection(manager);
                    cancel_break = true;
                } else {
                    title.play_se(events, SOUND_BACK, 0);
                    title.state_timer = 0;
                    title.change_current_screen(TITLE_SCREEN_START_MENU);
                    title.keyboard_selection = 0;
                    if let Some(rec) = score.record(
                        title.name_bank_index.clamp(0, 15) as usize,
                        title.gm.difficulty.clamp(0, 4) as usize,
                        title.name_slot_index.clamp(0, 4) as usize,
                    ) {
                        score.last_name.name = rec.name;
                    }
                    return 1;
                }
            }
            if !cancel_break && input.word_06 & 0x1001 != 0 {
                let cancel = title.keyboard_selection == 1;
                if cancel {
                    title.play_se(events, SOUND_BACK, 0);
                    title.state_timer = 0;
                    title.change_current_screen(TITLE_SCREEN_START_MENU);
                    title.keyboard_selection = 0;
                    if let Some(rec) = score.record(
                        title.name_bank_index.clamp(0, 15) as usize,
                        title.gm.difficulty.clamp(0, 4) as usize,
                        title.name_slot_index.clamp(0, 4) as usize,
                    ) {
                        score.last_name.name = rec.name;
                    }
                    return 1;
                }
                title.current_screen_state = 2;
                title.state_timer2 = 0;
                title.keyboard_selection = 0;
                events.push(MainMenuEvent::ReloadReplays);
                manager.set_interrupt_array(&mut title.vms, 22);
                manager.execute_script_array(&mut title.vms, rng);
            }
        }
        2 => {
            if title.state_timer2 >= 6 {
                if title.move_cursor_vertical(input, 25, events) != 0 {
                    title.update_menu_selection(manager);
                }
                if input.word_06 & 0x000A != 0 {
                    title.play_se(events, SOUND_BACK, 0);
                    title.keyboard_selection = 0;
                    title.state_timer2 = 0;
                    title.current_screen_state = 1;
                    manager.set_interrupt_array(&mut title.vms, 19);
                    manager.execute_script_array(&mut title.vms, rng);
                    title.menu_vm_start = 125;
                    title.menu_item_count = 2;
                    title.update_menu_selection(manager);
                } else if input.word_06 & 0x1001 != 0 {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.selected_replay = title.keyboard_selection;
                    title.keyboard_selection = 0;
                    let occupied = title
                        .replay_slots
                        .get(title.selected_replay.clamp(0, 24) as usize)
                        .and_then(|s| s.as_ref())
                        .is_some();
                    if occupied {
                        title.current_screen_state = 3;
                        manager.set_interrupt_array(&mut title.vms, 21);
                        manager.execute_script_array(&mut title.vms, rng);
                        title.menu_vm_start = 129;
                        title.menu_item_count = 2;
                        title.update_menu_selection(manager);
                    } else {
                        title.keyboard_selection = NAME_KEY_CONFIRM;
                        title.current_screen_state = 4;
                        manager.set_interrupt_array(&mut title.vms, 23);
                        manager.execute_script_array(&mut title.vms, rng);
                    }
                    title.state_timer2 = 0;
                    title.replay_name = score.last_name.name;
                }
            }
        }
        3 => {
            if title.state_timer2 >= 10 {
                if move_cursor_horizontal_keys(title, input, 2, events) != 0 {
                    title.update_menu_selection(manager);
                }
                let flags = input.word_06;
                if flags & 0x000A != 0 || (flags & 0x1001 != 0 && title.keyboard_selection == 1) {
                    title.play_se(events, SOUND_BACK, 0);
                    title.current_screen_state = 2;
                    title.keyboard_selection = 0;
                    manager.set_interrupt_array(&mut title.vms, 22);
                    manager.execute_script_array(&mut title.vms, rng);
                } else if flags & 0x1001 != 0 {
                    title.play_se(events, SOUND_SELECT, 0);
                    title.keyboard_selection = NAME_KEY_CONFIRM;
                    title.current_screen_state = 4;
                    manager.set_interrupt_array(&mut title.vms, 23);
                    manager.execute_script_array(&mut title.vms, rng);
                }
            }
        }
        4 if title.state_timer2 >= 10 => {
            name_keyboard_move(title, input, events);
            if input.word_06 & 0x1001 != 0 {
                if title.keyboard_selection == NAME_KEY_CONFIRM {
                    title.play_se(events, SOUND_SELECT, 0);
                    let path = format!(
                        "replay/th9_{:02}.rpy",
                        title.selected_replay.clamp(0, 49) + 1
                    );
                    events.push(MainMenuEvent::SaveReplay {
                        path,
                        name: title.replay_name,
                    });
                    title.state_timer = 0;
                    title.change_current_screen(TITLE_SCREEN_START_MENU);
                    title.keyboard_selection = 0;
                    score.last_name.name = title.replay_name;
                    early = true;
                } else {
                    let value = if title.keyboard_selection == NAME_KEY_SPACE {
                        b' '
                    } else {
                        TITLE_ALPHABET[title.keyboard_selection.clamp(0, 95) as usize]
                    };
                    let cursor = title.replay_name_cursor.clamp(0, 8) as usize;
                    title.replay_name[cursor] = value;
                    title.play_se(events, SOUND_SELECT, 0);
                    if title.replay_name_cursor < 7 {
                        title.replay_name_cursor += 1;
                    } else {
                        title.keyboard_selection = NAME_KEY_CONFIRM;
                    }
                    title.state_timer = 0;
                }
            }
            if input.word_06 & 0x000A != 0 {
                title.play_se(events, SOUND_BACK, 0);
                if title.replay_name_cursor == 7 && title.replay_name[7] != b' ' {
                    title.replay_name[7] = b' ';
                } else if title.replay_name_cursor > 0 {
                    title.replay_name_cursor -= 1;
                    let cursor = title.replay_name_cursor.clamp(0, 8) as usize;
                    title.replay_name[cursor] = b' ';
                } else {
                    title.keyboard_selection = 0;
                    title.current_screen_state = 2;
                    manager.set_interrupt_array(&mut title.vms, 22);
                    manager.execute_script_array(&mut title.vms, rng);
                    title.state_timer2 = 0;
                }
                title.state_timer = 0;
            }
        }
        _ => {}
    }
    if early {
        return 1;
    }
    title.state_timer = title.state_timer.wrapping_add(1);
    title.screen_frame_counter = title.screen_frame_counter.wrapping_add(1);
    title.state_timer2 = title.state_timer2.wrapping_add(1);
    1
}

fn draw_replay_save(title: &mut MainMenu) {
    let state = title.current_screen_state;
    if state == 2 {
        let mut pos = Float3::new(32.0, 90.0, 0.0);
        for i in 0..25usize {
            title.ascii.color = if i as i32 == title.keyboard_selection {
                0xFFFF_FFFF
            } else {
                0xFF80_8080
            };
            let line = replay_save_slot_line(title, i);
            title.ascii.add_bytes(pos, &line);
            pos.y += 13.0;
        }
    } else if state == 3 || state == 4 {
        let row = title.selected_replay.clamp(0, 49);
        let mut pos = Float3::new(32.0, row as f32 * 13.0 + 90.0, 0.0);
        let end = Float3::new(224.0, 224.0, 0.0);
        if title.state_timer2 < 10 {
            let t = title.state_timer2 as f32 * 0.1;
            pos = pos + (end - pos) * t;
        } else {
            pos = end;
        }
        title.ascii.color = 0xFFFF_FFFF;
        let mut line = Vec::new();
        line.extend_from_slice(format!("No.{:02} ", row + 1).as_bytes());
        let raw_name = replay_c_bytes(&title.replay_name);
        line.extend_from_slice(&raw_name[..raw_name.len().min(8)]);
        line.push(b' ');
        line.extend_from_slice(&replay_field8(&title.result_score_record.date));
        title.ascii.add_bytes(pos, &line);
        let mut upos = pos;
        upos.x += ((title.replay_name_cursor + 6) * 9) as f32;
        title.ascii.add_bytes(upos, b"_");
        if state == 4 {
            draw_name_keyboard(title, 224.0, 320.0);
        }
    }
    title.ascii.color = 0xFFFF_FFFF;
    title.ascii.is_selected = 0;
    title.ascii.scale_x = 1.0;
    title.ascii.scale_y = 1.0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::unsorted::input::{DOWN, ENTER, PAUSE, RIGHT};

    struct Harness {
        mgr: SpriteEngine,
        title: MainMenu,
        config: GameConfig,
        score: ScoreData,
        rng: Rng,
        rec: Recorder,
        inputs: crate::core::unsorted::input::InputStates,
        pad_buttons: [u32; 2],
        events: Vec<MainMenuEvent>,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                mgr: SpriteEngine::new(),
                title: MainMenu::new(),
                config: GameConfig::initialize(),
                score: ScoreData::default(),
                rng: Rng::new(1),
                rec: Recorder::new(),
                inputs: crate::core::unsorted::input::InputStates::new(),
                pad_buttons: [0; 2],
                events: Vec::new(),
            }
        }

        fn step(&mut self, keys: u16) {
            for state in &mut self.inputs.states {
                state.update_live(keys);
            }
            self.title.on_update(
                &mut self.mgr,
                &self.inputs,
                &mut self.config,
                &mut self.score,
                &mut self.rng,
                &mut self.rec,
                self.pad_buttons,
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
        assert!(h.events.contains(&MainMenuEvent::FullscreenChanged(true)));
        h.title.on_draw(&h.mgr, &h.score, &mut h.rec);
    }

    #[test]
    fn window_mode_option_changes_window_state_immediately() {
        let mut h = Harness::new();
        h.title.current_screen = TITLE_SCREEN_OPTIONS;
        h.title.previous_screen = TITLE_SCREEN_START_MENU;
        h.title.vms = vec![Sprite::default(); 223];
        h.title.menu_vm_start = 9;
        h.title.menu_item_count = 9;
        h.run(5);
        for _ in 0..5 {
            h.tap(DOWN);
        }
        assert_eq!(h.title.keyboard_selection, TITLE_OPTIONS_ITEM_WINDOW_MODE);
        h.tap(RIGHT);
        assert_eq!(h.config.windowed, 1);
        assert!(h.events.contains(&MainMenuEvent::FullscreenChanged(false)));
        h.events.clear();
        h.tap(LEFT);
        assert_eq!(h.config.windowed, 0);
        assert!(h.events.contains(&MainMenuEvent::FullscreenChanged(true)));
    }

    #[test]
    fn options_volume_step_and_quit_event() {
        let mut h = Harness::new();
        h.title.current_screen = TITLE_SCREEN_OPTIONS;
        h.title.previous_screen = TITLE_SCREEN_START_MENU;
        h.title.vms = vec![Sprite::default(); 223];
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
    #[test]
    fn story_flow_reaches_character_select_and_requests_start() {
        let mut h = Harness::new();
        h.run(30);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_DIFFICULTY_STORY);
        h.run(20);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_CHARACTER_STORY);
        h.run(20);
        h.tap(ENTER);
        let start = h
            .events
            .iter()
            .find_map(|e| match e {
                MainMenuEvent::StartGame(info) => Some(info),
                _ => None,
            })
            .expect("start game event");
        assert_eq!(start.game_mode, 0);
        assert_eq!(start.difficulty, 1);
        assert_eq!(start.sides[0].character_id, 0);
        assert_eq!(start.sides[1].character_id, 0);
        assert_eq!((start.side0_life_setting, start.side1_life_setting), (10, 10));
        assert!(h.title.finished);
    }

    #[test]
    fn match_flow_reaches_stage_select_and_requests_start() {
        let mut h = Harness::new();
        h.run(30);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, TITLE_START_MENU_MATCH);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_MODE_SELECT);
        h.run(20);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_DIFFICULTY_MATCH);
        h.run(20);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_MATCH_CHARACTER_SELECT);
        h.run(20);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_NETWORK_LOBBY);
        h.run(20);
        h.tap(ENTER);
        let start = h
            .events
            .iter()
            .rev()
            .find_map(|e| match e {
                MainMenuEvent::StartGame(info) => Some(info),
                _ => None,
            })
            .expect("start game event");
        assert_eq!(start.game_mode, 2);
        assert_eq!(start.selected_stage, -1);
        assert_eq!(start.sides[0].selector, 0);
        assert_eq!(start.sides[1].selector, 0);
    }

    #[test]
    fn mode_select_network_option_emits_prepare_network() {
        let mut h = Harness::new();
        h.run(30);
        h.tap(DOWN);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_MODE_SELECT);
        h.run(20);
        h.tap(UP);
        assert_eq!(h.title.keyboard_selection, 4);
        h.tap(ENTER);
        assert!(h.events.contains(&MainMenuEvent::PrepareNetwork));
        assert_eq!(h.config.difficulty, 1);
        assert_eq!(h.title.gm.sides[0].character_id, 0);
        assert_eq!(h.title.gm.sides[1].character_id, 1);
    }

    #[test]
    fn key_config_changes_device_captures_pad_and_commits() {
        let mut h = Harness::new();
        h.title.current_screen = TITLE_SCREEN_KEY_CONFIG;
        h.title.previous_screen = TITLE_SCREEN_OPTIONS;
        h.title.vms = vec![Sprite::default(); 223];
        h.run(5);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 1);
        h.tap(RIGHT);
        assert_eq!(h.config.value_b7, 2);
        h.tap(LEFT);
        assert_eq!(h.config.value_b7, 0);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 2);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 3);
        h.pad_buttons[0] = 1 << 5;
        h.step(0);
        h.pad_buttons = [0; 2];
        assert_eq!(h.title.key_config_mapping[0].words[0], 5);
        for _ in 0..6 {
            h.tap(DOWN);
        }
        assert_eq!(h.title.keyboard_selection, 9);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_OPTIONS);
        assert_eq!(h.title.keyboard_selection, TITLE_OPTIONS_ITEM_KEY_CONFIG);
        assert_eq!(h.config.bindings[0].words[0], 5);
    }

    #[test]
    fn music_room_opened_from_start_menu_navigates_and_plays() {
        let comments = b"@bgm/th09_00.mid\r\nNo.1 Song One\r\nline0\r\nline1\r\nline2\r\nline3\r\nline4\r\nline5\r\nline6\r\n@bgm/th09_01.mid\r\nNo.2 Song Two\r\nd0\r\nd1\r\nd2\r\nd3\r\nd4\r\nd5\r\nd6\r\n";
        let mut h = Harness::new();
        h.title.load_music_comments(comments);
        h.run(30);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_START_MENU);
        // 0 -> skip locked Extra -> Match -> Replay -> Player Data -> Music Room.
        h.tap(DOWN);
        h.tap(DOWN);
        h.tap(DOWN);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, TITLE_START_MENU_MUSIC_ROOM);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_MUSIC_ROOM);
        h.run(20);
        assert_eq!(h.title.current_screen_state, TITLE_SUBSCREEN_STATE_ACTIVE);
        assert_eq!(h.title.keyboard_selection, 0);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 1);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 0);
        h.tap(UP);
        assert_eq!(h.title.keyboard_selection, 1);
        h.tap(ENTER);
        assert!(h
            .events
            .contains(&MainMenuEvent::PlayAudio("bgm/th09_01.mid".into())));
    }

    #[test]
    fn music_room_held_down_repeats_selection() {
        let comments = b"@a\nT1\nl\nl\nl\nl\nl\nl\nl\n@b\nT2\nl\nl\nl\nl\nl\nl\nl\n@c\nT3\nl\nl\nl\nl\nl\nl\nl\n@d\nT4\nl\nl\nl\nl\nl\nl\nl\n";
        let mut h = Harness::new();
        assert_eq!(h.title.load_music_comments(comments), 4);
        h.title.current_screen = TITLE_SCREEN_MUSIC_ROOM;
        h.title.vms = vec![Sprite::default(); 223];
        h.run(14);
        assert_eq!(h.title.current_screen_state, TITLE_SUBSCREEN_STATE_ACTIVE);
        // Edge on the first held frame, then the 26-frame hold repeat.
        for _ in 0..30 {
            h.step(DOWN);
        }
        assert_eq!(h.title.keyboard_selection, 2);
    }

    #[test]
    fn music_room_parses_comments_and_plays_selected_track() {
        let comments = b"@bgm/th09_00.mid\r\nNo.1 Higan Retour\r\nline0\r\nline1\r\nline2\r\nline3\r\nline4\r\nline5\r\nline6\r\n@bgm/th09_01.mid\nNo.2 Second\n d0\n d1\n d2\n d3\n d4\n d5\n d6\n";
        let mut h = Harness::new();
        assert_eq!(h.title.load_music_comments(comments), 2);
        assert_eq!(h.title.music_tracks[0].path, b"bgm/th09_00.mid");
        assert_eq!(h.title.music_tracks[1].title, b"No.2 Second");
        assert_eq!(h.title.music_tracks[0].descriptions[0], b"line0");
        h.title.current_screen = TITLE_SCREEN_MUSIC_ROOM;
        h.title.previous_screen = TITLE_SCREEN_START_MENU;
        h.title.vms = vec![Sprite::default(); 223];
        h.run(14);
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 1);
        h.tap(ENTER);
        assert!(h.events.contains(&MainMenuEvent::PlayAudio("bgm/th09_01.mid".into())));
        h.tap(0x0200);
        assert!(h.events.contains(&MainMenuEvent::PauseMusic(true)));
        h.tap(PAUSE);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_START_MENU);
        assert_eq!(h.title.keyboard_selection, 5);
    }

    #[test]
    fn replay_menu_lists_file_and_starts_replay() {
        let cfg = GameConfig::initialize();
        let mut replay = Replay::new(cfg.clone());
        replay.payload.player_name[..7].copy_from_slice(b"TESTER\0");
        replay.payload.play_time.copy_from_slice(b"07/04/12\0\0");
        replay.payload.difficulty = 2;
        replay.payload.game_mode = 0;
        let frame_header = |character_id: u8| crate::formats::replay::FrameHeader {
            value00: 1,
            stage_seed: 0x1234,
            character_id,
            replay_selector: 0,
            value08: 0,
            selected_stage: 0,
            selected_parameter: 0,
            value0c: 0,
            unknown0d: [0; 3],
            value10: 0,
            unknown14: [0; 12],
        };
        replay.streams[0][0] = Some(crate::formats::replay::FrameStream {
            header: frame_header(0),
            inputs: vec![0, 1],
        });
        replay.streams[1][0] = Some(crate::formats::replay::FrameStream {
            header: frame_header(1),
            inputs: vec![0, 1],
        });

        let mut h = Harness::new();
        h.title
            .set_replay_slots(vec![(0, "./replay/th9_01.rpy".into(), replay)]);
        h.title.current_screen = TITLE_SCREEN_REPLAY_MENU;
        h.title.previous_screen = TITLE_SCREEN_START_MENU;
        h.title.vms = vec![Sprite::default(); 223];
        h.run(12);
        assert_eq!(h.title.current_screen_state, 1);
        h.title.on_draw(&h.mgr, &h.score, &mut h.rec);
        assert_eq!(h.title.ascii.strings.len(), 50);
        assert!(h.title.ascii.strings[0].text.starts_with(b"No.01"));
        assert!(h.title.ascii.strings[0].text.windows(6).any(|w| w == b"TESTER"));
        assert!(h.title.ascii.strings[1].text.starts_with(b"No.02"));
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 1);
        h.tap(UP);
        assert_eq!(h.title.keyboard_selection, 0);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen_state, 2);
        assert_eq!(h.title.keyboard_selection, 0);
        h.run(12);
        h.title.on_draw(&h.mgr, &h.score, &mut h.rec);
        assert!(h.title.ascii.strings.iter().any(|s| {
            String::from_utf8_lossy(&s.text).contains("Story Mode  -Hard   -")
        }));
        h.tap(ENTER);
        let start = h
            .events
            .iter()
            .rev()
            .find_map(|e| match e {
                MainMenuEvent::StartGame(info) => Some(info),
                _ => None,
            })
            .expect("start replay");
        assert_eq!(start.flags & 8, 8);
        assert_eq!(start.game_mode, 0);
        assert_eq!(start.stage_number, 0);
        assert_eq!(start.selected_replay_path, "./replay/th9_01.rpy");
    }

    #[test]
    fn result_view_draws_scores_switches_character_bank_and_cancels() {
        let mut h = Harness::new();
        if let Some(record) = h.score.record_mut(0, 0, 0) {
            record.name = *b"ABCDEFG\0\0";
            record.score = 123456;
            record.score_digit = 7;
        }
        h.title.current_screen = TITLE_SCREEN_RESULT_VIEW;
        h.title.previous_screen = TITLE_SCREEN_START_MENU;
        h.title.vms = vec![Sprite::default(); 223];
        h.run(12);
        assert_eq!(h.title.current_screen_state, TITLE_SUBSCREEN_STATE_ACTIVE);
        h.title.on_draw(&h.mgr, &h.score, &mut h.rec);
        assert!(h.title.ascii.strings.iter().any(|s| s.text == b"Easy Ranking"));
        assert!(h.title.ascii.strings.iter().any(|s| {
            String::from_utf8_lossy(&s.text).contains("1st ABCDEFG 0001234567")
        }));
        h.tap(RIGHT);
        assert_eq!(h.title.keyboard_selection, 1);
        assert_eq!(h.title.name_bank_index, 1);
        h.tap(PAUSE);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_START_MENU);
        assert_eq!(h.title.keyboard_selection, 4);
    }

    #[test]
    fn result_name_entry_edits_score_name_saves_and_opens_replay_save() {
        let mut h = Harness::new();
        h.title.gm.sides[0].character_id = 0;
        h.title.gm.difficulty = 1;
        let mut record = ScoreRecord::default_for(0, 1, 0);
        record.score = 999_999;
        record.magic = crate::formats::score::MAGIC_HSCR;
        h.title.set_result_score_record(record);
        h.title.current_screen = TITLE_SCREEN_RESULT_NAME_ENTRY;
        h.title.previous_screen = TITLE_SCREEN_RESULT_VIEW;
        h.title.vms = vec![Sprite::default(); 223];
        h.run(12);
        assert_eq!(h.title.current_screen_state, TITLE_SUBSCREEN_STATE_ACTIVE);
        assert_eq!(h.title.name_slot_index, 0);
        h.title.on_draw(&h.mgr, &h.score, &mut h.rec);
        assert!(h.title.ascii.strings.len() > 100);
        assert!(h.title.ascii.strings.iter().any(|s| s.text == [0x80]));
        h.title.keyboard_selection = 0;
        h.tap(ENTER);
        assert_eq!(h.score.record(0, 1, 0).unwrap().name[0], b'A');
        assert_eq!(h.title.replay_name_cursor, 1);
        h.tap(PAUSE);
        assert_eq!(h.score.record(0, 1, 0).unwrap().name[0], b' ');
        assert_eq!(h.title.replay_name_cursor, 0);
        h.tap(ENTER);
        h.title.keyboard_selection = 95;
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_REPLAY_SAVE);
        assert_eq!(h.score.last_name.name[0], b'A');
        assert!(h.events.iter().any(|e| matches!(e, MainMenuEvent::SaveScore(bytes) if !bytes.is_empty())));
    }

    #[test]
    fn replay_save_selects_slots_overwrites_and_emits_save_request() {
        let cfg = GameConfig::initialize();
        let mut replay = Replay::new(cfg);
        replay.payload.player_name[..7].copy_from_slice(b"TESTER\0");
        replay.payload.play_time.copy_from_slice(b"07/04/12\0\0");
        let mut h = Harness::new();
        h.title.gm.game_mode = 0;
        h.title
            .set_replay_slots(vec![(0, "./replay/th9_01.rpy".into(), replay)]);
        h.title.current_screen = TITLE_SCREEN_REPLAY_SAVE;
        h.title.previous_screen = TITLE_SCREEN_RESULT_NAME_ENTRY;
        h.title.vms = vec![Sprite::default(); 223];
        h.title.selected_replay = 0;
        h.title.name_bank_index = 0;
        h.title.name_slot_index = 0;
        h.title.gm.difficulty = 0;
        h.title.result_score_record = ScoreRecord::default_for(0, 0, 0);
        h.run(12);
        assert_eq!(h.title.current_screen_state, 1);
        // Prompt: accept on Yes loads the slot list.
        assert_eq!(h.title.keyboard_selection, 0);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen_state, 2);
        assert!(h.events.contains(&MainMenuEvent::ReloadReplays));
        h.run(8);
        h.title.on_draw(&h.mgr, &h.score, &mut h.rec);
        assert_eq!(h.title.ascii.strings.len(), 25);
        assert!(h.title.ascii.strings[0].text.starts_with(b"No.01 TESTER"));
        assert!(h.title.ascii.strings[0].text.windows(8).any(|w| w == b"07/04/12"));
        // Occupied slot opens overwrite confirmation; cancel returns to slot list.
        h.tap(ENTER);
        assert_eq!(h.title.current_screen_state, 3);
        h.run(12);
        h.title.on_draw(&h.mgr, &h.score, &mut h.rec);
        assert!(h.title.ascii.strings[0].text.starts_with(b"No.01 "));
        h.tap(PAUSE);
        assert_eq!(h.title.current_screen_state, 2);
        // Free slot opens the name keyboard.
        h.tap(DOWN);
        assert_eq!(h.title.keyboard_selection, 1);
        h.tap(ENTER);
        assert_eq!(h.title.current_screen_state, 4);
        h.title.replay_name = *b"--------\0";
        h.title.replay_name_cursor = 0;
        h.run(12);
        h.title.keyboard_selection = 0;
        h.tap(ENTER);
        assert_eq!(h.title.replay_name[0], b'A');
        assert_eq!(h.title.replay_name_cursor, 1);
        h.title.on_draw(&h.mgr, &h.score, &mut h.rec);
        assert!(h.title.ascii.strings.iter().any(|s| s.text == [0x80]));
        h.title.keyboard_selection = NAME_KEY_CONFIRM;
        h.tap(ENTER);
        assert_eq!(h.title.current_screen, TITLE_SCREEN_START_MENU);
        assert_eq!(h.title.keyboard_selection, 0);
        assert_eq!(h.score.last_name.name[0], b'A');
        assert!(h.events.iter().any(|e| matches!(
            e,
            MainMenuEvent::SaveReplay { path, .. } if path == "replay/th9_02.rpy"
        )));
    }

}
