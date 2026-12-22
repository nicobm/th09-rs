//! TH09 `Supervisor` owner state: configuration queries, audio/music command
//! routing, viewport/camera math, loading VMs, snapshots, executable checksum,
//! version checking, network service/frame synchronization, FPS measurement,
//! the Update/OnUpdate state machine and startup/teardown orchestration.
//!
//! Windows/Direct3D/DirectInput/threads and the global sound/MIDI singletons
//! are represented by the [`SupervisorHost`] callbacks. Tests drive them with
//! deterministic mocks; the Wayland host maps the callbacks to wgpu, winit,
//! audio, title, gameplay and the network state owner.

use crate::core::sprite::AnmVm;
use crate::core::unsorted::input::{ReplayInputState, INPUT_STATE_COUNT};
use crate::core::spriteengine::matrix::{Mat4, Viewport};
use crate::core::unsorted::rng::Rng;
use crate::core::network::{
    NetworkFramePacket, NetworkFrameQueues, NetworkHandshakePacket,
    SupervisorNetworkState, NETWORK_FRAMES_PER_SECOND, NETWORK_PREFILL_FRAME_OFFSET,
    NETWORK_PREFILL_START_FRAME,
};
use crate::core::unsorted::types::Float3;
use crate::formats::cfg::{ControllerBinding, GameConfig};
use crate::formats::score::PlayStatsRecord;
use std::f32::consts::PI;

pub const SUPERVISOR_STATE_EXIT: i32 = -1;
pub const SUPERVISOR_STATE_INIT: i32 = 0;
pub const SUPERVISOR_STATE_MAIN_MENU: i32 = 1;
pub const SUPERVISOR_STATE_GAME_MANAGER: i32 = 2;
pub const SUPERVISOR_STATE_GAME_MANAGER_REINIT: i32 = 3;
pub const SUPERVISOR_STATE_RESTART_APP: i32 = 4;
pub const SUPERVISOR_STATE_RETURN_TO_TITLE_5: i32 = 5;
pub const SUPERVISOR_STATE_MAIN_MENU_RELOAD: i32 = 6;
pub const SUPERVISOR_STATE_GAME_TO_MAIN_MENU_RELOAD: i32 = 7;
pub const SUPERVISOR_STATE_RETURN_TO_TITLE_8: i32 = 8;
pub const SUPERVISOR_STATE_ENDING: i32 = 9;
pub const SUPERVISOR_STATE_GAME_STAGE_TRANSITION_10: i32 = 10;
pub const SUPERVISOR_STATE_GAME_STAGE_TRANSITION_11: i32 = 11;
pub const SUPERVISOR_STATE_GAME_STAGE_TRANSITION_12: i32 = 12;
pub const SUPERVISOR_STATE_GAME_STAGE_TRANSITION_13: i32 = 13;

pub const NETWORK_SERVICE_FRAME_READY: i32 = 0;
pub const NETWORK_SERVICE_RETRY_FRAME: i32 = 1;
pub const NETWORK_SERVICE_WAIT: i32 = 2;
pub const NETWORK_SERVICE_RESET: i32 = 3;
pub const NETWORK_SERVICE_STOP: i32 = 4;

pub const NETWORK_SESSION_IDLE: i32 = 0;
pub const NETWORK_SESSION_SEARCHING: i32 = 1;
pub const NETWORK_SESSION_HOST_WAIT: i32 = 2;
pub const NETWORK_SESSION_PEER_READY: i32 = 3;

pub const NETWORK_FRAME_PREPARING: i32 = 0;
pub const NETWORK_FRAME_AWAITING_PACKET: i32 = 1;
pub const NETWORK_FRAME_PREDICTING: i32 = 2;

const NETWORK_HOST_POLL_MS: u32 = 100;
const NETWORK_PEER_JITTER_MS: u32 = 4000;
const NETWORK_JOIN_RETRY_MS: u32 = 4000;
const NETWORK_PEER_RETRY_MS: u32 = 6000;
const NETWORK_FRAME_WAIT_MS: u32 = 20000;
const NETWORK_DISCONNECT_TIMEOUT_MS: u32 = 60000;

pub const NETWORK_DISCONNECTED_MESSAGE: &str = "妖怪からの通信が途絶えています";
pub const NETWORK_WAITING_MESSAGE: &str = "妖怪の接続を待っています";
pub const NETWORK_SEARCHING_MESSAGE: &str = "接続可能な妖怪を探しています";

pub const DIDFT_AXIS: u32 = 0x3;
pub const D3DRS_FOGENABLE: i32 = 28;

/// One native 0xF0-byte `SupervisorCtorArrayElement` camera/viewport record.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewportConfig {
    pub camera_position: Float3,
    pub camera_look_at_offset: Float3,
    pub camera_up: Float3,
    pub camera_forward: Float3,
    pub camera_right: Float3,
    pub camera_position_offset: Float3,
    pub field_of_view: f32,
    pub view_matrix: Mat4,
    pub projection_matrix: Mat4,
    pub viewport: Viewport,
    pub viewport_mode: i32,
    pub screen_shake_offset: [f32; 2],
}

impl Default for ViewportConfig {
    fn default() -> Self {
        Self {
            camera_position: Float3::default(),
            camera_look_at_offset: Float3::default(),
            camera_up: Float3::default(),
            camera_forward: Float3::default(),
            camera_right: Float3::default(),
            camera_position_offset: Float3::default(),
            field_of_view: 0.0,
            view_matrix: Mat4::zero(),
            projection_matrix: Mat4::zero(),
            viewport: Viewport::new(0, 0, 0, 0),
            viewport_mode: 0,
            screen_shake_offset: [0.0, 0.0],
        }
    }
}

/// `SupervisorNetworkFrameTiming` fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkTiming {
    pub frame_counter: i32,
    pub confirmed_frame: i32,
    pub frame_mode: i32,
    pub frame_start_time: u32,
    pub last_frame_time: u32,
    pub wait_time: u32,
    pub connection_time: u32,
}

/// Runtime `DIDEVCAPS` record placeholder for the DirectInput compatibility
/// layer (the Linux joystick backend replaces device enumeration).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DInputDeviceCaps {
    pub raw: [u8; 0x2C],
}

impl Default for DInputDeviceCaps {
    fn default() -> Self {
        Self { raw: [0; 0x2C] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DInputDeviceInstance {
    pub guid: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DInputObjectInstance {
    pub object_type: u32,
}

impl DInputObjectInstance {
    pub fn is_axis(self) -> bool {
        self.object_type & DIDFT_AXIS != 0
    }
}

/// Backend callbacks for platform/global owners. Every method has a safe
/// default so tests can override only the operations they assert.
#[allow(clippy::too_many_arguments)]
pub trait SupervisorHost {
    fn log(&mut self, _message: &str) {}
    fn fatal(&mut self, _message: &str) {}
    fn now_ms(&mut self) -> u32 {
        0
    }
    fn sleep_ms(&mut self, _ms: u32) {}

    // Filesystem/config.
    fn read_file(&mut self, _path: &str) -> Option<Vec<u8>> {
        None
    }
    fn read_prefix(&mut self, _path: &str, _len: usize) -> Option<Vec<u8>> {
        None
    }
    fn write_file(&mut self, _path: &str, _data: &[u8]) -> i32 {
        0
    }
    fn apply_controller_mapping(&mut self, _bindings: &[ControllerBinding; 6]) {}

    // Audio/MIDI.
    fn midi_play_track(&mut self, _id: i32) {}
    fn midi_play_path(&mut self, _path: &str) {}
    fn midi_load_file(&mut self, _id: i32, _path: &str) {}
    fn midi_play(&mut self) {}
    fn midi_release_file(&mut self, _id: i32) {}
    fn midi_stop(&mut self) {}
    fn midi_set_fade_out(&mut self, _ms: u32) {}
    fn midi_play_file(&mut self, _id: i32) {}
    fn ensure_midi_output(&mut self) -> bool {
        false
    }
    fn sound_queue(&mut self, _cmd: i32, _arg: i32, _text: &str) {}
    fn sound_init_buffers(&mut self) {}
    fn sound_load_fmt(&mut self, _path: &str) -> bool {
        true
    }
    fn sound_set_volumes(&mut self, _bgm: i8, _sfx: i8, _attenuation: i32) {}
    fn sound_bgm_base_offset(&mut self) -> u32 {
        0
    }
    fn sound_start_bgm(&mut self, _file: &str) {}
    fn sound_set_current_bgm_file(&mut self, _file: &str) {}
    fn sound_update_fades(&mut self) {}

    // GameManager context.
    fn game_replay_neutral(&self) -> bool {
        false
    }
    fn game_flags(&self) -> u32 {
        0
    }
    fn reset_game_manager_for_supervisor_added(&mut self) {}
    fn set_game_side_characters(&mut self, _side0: i32, _side1: i32) {}
    fn cut_game_manager_chain(&mut self) {}
    fn register_game_manager_setup(&mut self) -> i32 {
        0
    }
    fn release_game_side_runtimes(&mut self) {}

    // Rendering/ANM/ASCII.
    fn flush_vertex_buffer(&mut self) {}
    fn set_view_transform(&mut self, _matrix: Mat4) {}
    fn set_projection_transform(&mut self, _matrix: Mat4) {}
    fn set_d3d_viewport(&mut self, _viewport: Viewport) {}
    fn set_render_state(&mut self, _state: i32, _value: i32) -> i32 {
        0
    }
    fn set_frame_shake(&mut self, _offset: [f32; 2]) {}
    fn anm_reset_for_supervisor_frame(&mut self) {}
    fn anm_execute_script_array(&mut self, _vms: &mut [AnmVm], _rng: &mut Rng) {}
    fn anm_service_preloaded_anims(&mut self) -> i32 {
        0
    }
    fn anm_reset_draw_state(&mut self) {}
    fn anm_has_surface(&self, _slot: usize) -> bool {
        false
    }
    fn anm_release_surface(&mut self, _slot: usize) {}
    fn anm_copy_surface_to_backbuffer(
        &mut self,
        _slot: usize,
        _x: i32,
        _y: i32,
        _left: i32,
        _top: i32,
    ) {
    }
    fn loading_anm_execute_idx(&mut self, _vm: &mut AnmVm, _index: usize) {}
    fn queue_capture_request(
        &mut self,
        _surface: usize,
        _x: i32,
        _y: i32,
        _width: i32,
        _height: i32,
        _other_x: i32,
        _other_y: i32,
        _other_w: i32,
        _other_h: i32,
    ) {
    }
    fn draw_loading_vm(&mut self, _index: usize, _vm: &AnmVm) {}
    fn draw_network_vm(&mut self, _vm: &AnmVm) {}
    fn set_network_vm_sprite(&mut self, _vm: &mut AnmVm, _sprite: usize) {}
    fn ascii_set_scale(&mut self, _x: f32, _y: f32) {}
    fn ascii_set_alpha(&mut self, _alpha: i32) {}
    fn ascii_add_format_text(&mut self, _position: [f32; 3], _text: &str) {}
    fn ascii_draw_strings(&mut self) {}
    fn ascii_reset_strings(&mut self) {}
    fn ascii_add_fps_string(&mut self, _position: [f32; 3], _text: &str) {}
    fn start_screen_effect(
        &mut self,
        _kind: i32,
        _duration: i32,
        _p0: i32,
        _p1: i32,
        _p2: i32,
        _p3: i32,
        _p4: i32,
    ) {
    }
    fn release_screen_effect(&mut self) {}
    fn decrement_screen_effect_counter(&mut self) {}
    fn discard_d3d_resources(&mut self) {}
    fn create_text_buffer(&mut self) {}
    fn release_text_buffer(&mut self) {}
    fn setup_vertex_buffer(&mut self) {}
    fn release_vertex_buffer(&mut self) {}
    fn release_anm(&mut self, _slot: usize) {}
    fn ascii_cut_chain(&mut self) {}
    fn release_etama_anm(&mut self) {}

    // Title/Ending transitions.
    fn register_title_screen(&mut self, _mode: i32) -> i32 {
        0
    }
    fn register_ending(&mut self) -> i32 {
        0
    }
    fn register_ascii_manager_startup(&mut self) -> i32 {
        0
    }
    fn preload_etama_startup(&mut self) -> i32 {
        0
    }
    fn preload_front_startup(&mut self) -> i32 {
        0
    }
    fn preload_text_anm(&mut self) -> bool {
        true
    }
    fn load_nowloading_anm(&mut self) -> bool {
        true
    }
    fn initialize_score_data_startup(&mut self) {}
    fn save_title_score_data(&mut self) {}
    fn release_subsystem_c(&mut self) {}
    fn release_replay_manager(&mut self) {}
    fn register_chain_element(&mut self, _callback: &str, _draw: bool, _priority: i32) {}

    // Network/message input.
    fn draw_network_message(&mut self, _text: &str) {}
    fn apply_network_input(&mut self, _side: usize, _input: u16) {}
    fn controller_input(&mut self, _side: usize) -> u16 {
        0
    }
    fn replay_current_input(&mut self, _side: usize) -> u16 {
        0
    }
    fn sample_service_input(&mut self, _side: usize) {}

    // Snapshot/checksum/file version.
    fn load_surface(&mut self, _slot: usize, _name: &str) {}
    fn load_dat_archive(&mut self, _path: &str) -> bool {
        false
    }
    fn release_archive(&mut self) {}
    fn save_snapshot_file(&mut self, _path: &str, _bmp: &[u8]) -> bool {
        false
    }
    fn executable_basename(&mut self) -> Option<String> {
        Some("th09.exe".to_owned())
    }
    fn executable_file_bytes(&mut self, _basename: &str) -> Option<Vec<u8>> {
        None
    }

    // Direct3D/DirectInput probes and lifecycle.
    fn create_d3d_interface(&mut self) -> bool {
        true
    }
    fn setup_d3d_present_and_device(&mut self) {}
    fn dinput_create(&mut self) -> bool {
        true
    }
    fn dinput_create_keyboard(&mut self) -> bool {
        true
    }
    fn dinput_keyboard_set_data_format(&mut self) -> bool {
        true
    }
    fn dinput_keyboard_set_cooperative_level(&mut self) -> bool {
        true
    }
    fn dinput_keyboard_acquire(&mut self) {}
    fn dinput_enum_controllers(&mut self) -> Vec<DInputDeviceInstance> {
        Vec::new()
    }
    fn dinput_create_controller(&mut self, _guid: u32) -> Option<u32> {
        None
    }
    fn dinput_controller_set_format(&mut self, _slot: usize) -> bool {
        true
    }
    fn dinput_controller_set_cooperative(&mut self, _slot: usize) -> bool {
        true
    }
    fn dinput_controller_get_caps(&mut self, _slot: usize) -> DInputDeviceCaps {
        DInputDeviceCaps::default()
    }
    fn dinput_controller_enum_objects(&mut self, _slot: usize) -> Vec<DInputObjectInstance> {
        Vec::new()
    }
    fn dinput_controller_set_axis_range(
        &mut self,
        _slot: usize,
        _object_type: u32,
        _min: i32,
        _max: i32,
    ) -> bool {
        true
    }
    fn release_dinput(&mut self) {}

    // Debug FPS probes.
    fn check_fps_probe_frame(&mut self) {}
    fn check_fps_now_ms(&mut self) -> u32 {
        0
    }
    fn query_fps_counter(&mut self) -> u32 {
        0
    }

    // Subthreads.
    fn spawn_subthread(&mut self) -> bool {
        true
    }
    fn wait_subthread(&mut self) -> bool {
        true
    }
    fn close_subthread_handle(&mut self) {}
    fn create_dummy_midi_timer(&mut self) -> bool {
        false
    }
    fn start_dummy_midi_timer(&mut self) {}
    fn stop_and_delete_dummy_midi_timer(&mut self) {}
}

/// `g_SupervisorMusicTracks[19]`.
pub const MUSIC_TRACKS: [(i32, &str, i32, i32); 19] = [
    (0, "th09_00.mid", -1, 0),
    (2, "th09_01.mid", 0, 1),
    (3, "th09_00b.mid", 1, 2),
    (4, "th09_02.mid", 2, 3),
    (5, "th07_10_b.mid", 3, 4),
    (6, "th08_12.mid", 4, 5),
    (7, "th09_05.mid", 5, 6),
    (8, "th07_09.mid", 6, 7),
    (9, "th09_07.mid", 7, 8),
    (10, "th09_10.mid", 8, 9),
    (11, "th09_13.mid", 9, 12),
    (12, "th09_08_2.mid", 10, 10),
    (13, "th09_12.mid", 11, 11),
    (14, "th09_09.mid", 12, 13),
    (15, "th09_11.mid", 13, 14),
    (1, "th09_00c.mid", -1, 15),
    (18, "th09_15.mid", -1, 16),
    (16, "th09_14.mid", -1, 17),
    (17, "th09_17.mid", -1, 18),
];

#[derive(Clone, Debug)]
pub struct Supervisor {
    pub config: GameConfig,
    pub flags: u32,
    pub volatile_flags: u32,
    pub calc_count: i32,
    pub wanted_state: i32,
    pub cur_state: i32,
    pub wanted_state2: i32,
    pub value598: i32,
    pub value59c: i32,
    pub screen_transition_countdown: i32,
    pub screen_effect_counter: i32,
    pub suppress_fps_display: i32,
    pub disable_vsync: i32,
    pub could_set_refresh_rate: i32,
    pub last_frame_time: i32,
    pub game_speed: f32,
    pub recorded_fps: i16,
    pub frame_state: i32,
    pub total_play_time: u32,
    pub system_time: u32,
    pub exe_checksum: i32,
    pub exe_size: i32,
    pub version_data: Option<Vec<u8>>,
    pub fog_state: i32,
    pub cameras: [ViewportConfig; 3],
    pub current_camera: usize,
    pub current_camera_index: i32,
    pub present_parameter_fields: [u32; 13],
    pub network: SupervisorNetworkState,
    pub frame_queues: NetworkFrameQueues,
    pub network_timing: NetworkTiming,
    pub network_busy: i32,
    pub network_connect_start_time: u32,
    pub network_frame_packet: NetworkFramePacket,
    pub network_message_vm: Option<AnmVm>,
    pub network_message_text: String,
    pub network_message_vm_present: bool,
    pub loading_vms: [AnmVm; 3],
    pub loading_vms_have_been_setup: i32,
    pub screen_effect_active: bool,
    pub screen_effect_kind: i32,
    pub startup_thread_state: i32,
    pub running_subthread_handle: bool,
    pub subthread_close_request_active: i32,
    pub subthread_active: i32,
    pub critical_sections_initialized: [bool; 5],
    pub lock_counts: [i32; 5],
    pub midi_output_present: bool,
    pub dummy_midi_timer_present: bool,
    pub text_anm_present: bool,
    pub loading_anm_present: bool,
    pub d3d_interface_present: bool,
    pub d3d_device_present: bool,
    pub dinput_interface_present: bool,
    pub keyboard_present: bool,
    pub controllers: [Option<u32>; 2],
    pub controller_caps: [DInputDeviceCaps; 2],
    pub startup_config: ControllerBindingSet,
    // FPS runtime globals.
    pub fps_sample_count: u32,
    pub fps_last_qpc: u32,
    pub fps_last_time: u32,
    pub fps_time_initialized: u32,
    pub fps_frame_count: u32,
    pub fps_buffer: String,
    pub fps_debug_buffer: String,
    pub lag_numerator: f32,
    pub lag_denominator: f32,
    pub fps_performance_frequency: u32,
    pub frameskip_config: u8,
    pub network_flags_dummy: i32,
    pub recording_fps_warning: i32,
    pub playback_fps_warning: i32,
    pub recording_fps_state: [i32; 4],
    pub last_audio_bgm_value: i32,
    pub last_fade_seconds: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControllerBindingSet {
    pub primary: [ControllerBinding; 3],
    pub secondary: [ControllerBinding; 3],
}

impl Default for ControllerBindingSet {
    fn default() -> Self {
        let zero = ControllerBinding { words: [0; 9] };
        Self {
            primary: [zero; 3],
            secondary: [zero; 3],
        }
    }
}

impl Default for Supervisor {
    fn default() -> Self {
        Self::new()
    }
}

impl Supervisor {
    /// `Supervisor::Supervisor`: zero the object and set `volatileFlags |= 0x140`.
    pub fn new() -> Self {
        let zero_binding = ControllerBinding { words: [0; 9] };
        let config = GameConfig {
            bindings: [zero_binding; 6],
            unknown_006c: [0; 0x38],
            version: 0,
            pad_x_axis: 0,
            pad_y_axis: 0,
            value_ac: 0,
            value_ad: 0,
            music_mode: 0,
            play_sounds: 0,
            difficulty: 0,
            windowed: 0,
            value_b2: 0,
            value_b3: 0,
            side_focus_mode: [0, 0],
            value_b6: 0,
            value_b7: 0,
            value_b8: 0,
            value_b9: 0,
            music_volume: 0,
            sfx_volume: 0,
            unknown_00bc: [0; 0x0C],
            options: 0,
        };
        Self {
            config,
            flags: 0,
            volatile_flags: 0x140,
            calc_count: 0,
            wanted_state: 0,
            cur_state: 0,
            wanted_state2: 0,
            value598: 0,
            value59c: 0,
            screen_transition_countdown: 0,
            screen_effect_counter: 0,
            suppress_fps_display: 0,
            disable_vsync: 0,
            could_set_refresh_rate: 0,
            last_frame_time: 0,
            game_speed: 0.0,
            recorded_fps: 0,
            frame_state: 0,
            total_play_time: 0,
            system_time: 0,
            exe_checksum: 0,
            exe_size: 0,
            version_data: None,
            fog_state: 0,
            cameras: std::array::from_fn(|_| ViewportConfig::default()),
            current_camera: 0,
            current_camera_index: 0,
            present_parameter_fields: [0; 13],
            network: SupervisorNetworkState::new(),
            frame_queues: NetworkFrameQueues::new(),
            network_timing: NetworkTiming::default(),
            network_busy: 0,
            network_connect_start_time: 0,
            network_frame_packet: NetworkFramePacket::default(),
            network_message_vm: None,
            network_message_text: String::new(),
            network_message_vm_present: false,
            loading_vms: std::array::from_fn(|_| AnmVm::default()),
            loading_vms_have_been_setup: 0,
            screen_effect_active: false,
            screen_effect_kind: 0,
            startup_thread_state: 0,
            running_subthread_handle: false,
            subthread_close_request_active: 0,
            subthread_active: 0,
            critical_sections_initialized: [false; 5],
            lock_counts: [0; 5],
            midi_output_present: false,
            dummy_midi_timer_present: false,
            text_anm_present: false,
            loading_anm_present: false,
            d3d_interface_present: false,
            d3d_device_present: false,
            dinput_interface_present: false,
            keyboard_present: false,
            controllers: [None; 2],
            controller_caps: [DInputDeviceCaps::default(); 2],
            startup_config: ControllerBindingSet::default(),
            fps_sample_count: 0,
            fps_last_qpc: 0,
            fps_last_time: 0,
            fps_time_initialized: 0,
            fps_frame_count: 0,
            fps_buffer: String::new(),
            fps_debug_buffer: String::new(),
            lag_numerator: 0.0,
            lag_denominator: 0.0,
            fps_performance_frequency: 0,
            frameskip_config: 0,
            network_flags_dummy: 0,
            recording_fps_warning: 0,
            playback_fps_warning: 0,
            recording_fps_state: [0; 4],
            last_audio_bgm_value: 0,
            last_fade_seconds: 0,
        }
    }

    fn flags_low_byte(&self) -> u8 {
        self.flags as u8
    }

    pub fn is_fog_disabled(&self) -> i32 {
        ((self.config.options >> 2) & 1) as i32
    }

    pub fn is_music_preloaded(&self) -> i32 {
        ((self.config.options >> 4) & 1) as i32
    }

    pub fn is_16_bit_textures_forced(&self) -> i32 {
        (self.config.options & 1) as i32
    }

    pub fn is_windowed(&self) -> i32 {
        i32::from(self.config.windowed)
    }

    pub fn is_reference_rasterizer_forced(&self) -> i32 {
        ((self.config.options >> 1) & 1) as i32
    }

    pub fn is_direct_input_disabled(&self) -> i32 {
        ((self.config.options >> 3) & 1) as i32
    }

    pub fn is_vsync_disabled(&self) -> i32 {
        ((self.config.options >> 5) & 1) as i32
    }

    pub fn is_text_background_detection_disabled(&self) -> i32 {
        ((self.config.options >> 6) & 1) as i32
    }

    pub fn is_speedhack_detected(&self) -> i32 {
        ((self.volatile_flags >> 3) & 1) as i32
    }

    /// `Supervisor::ClearRecordingFpsWarningState`: clears warning and
    /// states 0/1/2/3 while leaving `playbackFpsWarning` untouched.
    pub fn clear_recording_fps_warning_state(&mut self) -> i32 {
        self.recording_fps_warning = 0;
        self.recording_fps_state = [0; 4];
        0
    }

    /// `Supervisor::EnterCriticalSectionWrapper`.
    pub fn enter_critical_section_wrapper(&mut self, id: i32) {
        if let Ok(index) = usize::try_from(id)
            && index < 5
        {
            self.lock_counts[index] = self.lock_counts[index].wrapping_add(1);
        }
    }

    /// `Supervisor::LeaveCriticalSectionWrapper`.
    pub fn leave_critical_section_wrapper(&mut self, id: i32) {
        if let Ok(index) = usize::try_from(id)
            && index < 5
        {
            self.lock_counts[index] = self.lock_counts[index].wrapping_sub(1);
        }
    }

    /// `Supervisor::InitializeCriticalSections`.
    pub fn initialize_critical_sections(&mut self) {
        self.critical_sections_initialized = [true; 5];
    }

    /// `Supervisor::DeleteCriticalSections`.
    pub fn delete_critical_sections(&mut self) {
        self.critical_sections_initialized = [false; 5];
    }

    /// `Supervisor::IsSpeedhackDetected` is also used by replay input.
    pub fn subthread_is_running(&self) -> bool {
        self.running_subthread_handle
    }

    /// `SupervisorThreadCloseView::ThreadClose` (0x41AA97 leaf).
    pub fn thread_close_view(&mut self) {
        self.running_subthread_handle = false;
        self.subthread_close_request_active = 0;
        self.subthread_active = 0;
    }

    /// `SupervisorThreadStartView::ThreadClose`: request and wait for close.
    pub fn thread_close(&mut self, host: &mut dyn SupervisorHost) {
        if self.running_subthread_handle {
            self.subthread_close_request_active = 1;
            while !host.wait_subthread() {
                host.sleep_ms(1);
            }
            host.close_subthread_handle();
            self.running_subthread_handle = false;
            self.subthread_close_request_active = 0;
        }
    }

    /// `SupervisorThreadStartView::ThreadStart`.
    pub fn thread_start(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        self.thread_close(host);
        self.running_subthread_handle = host.spawn_subthread();
        self.subthread_active = 1;
        if self.running_subthread_handle { 0 } else { -1 }
    }

    /// `SupervisorNetworkMarkActive`.
    pub fn network_mark_active(&mut self) {
        self.network.active = 1;
    }

    /// `SupervisorNetworkMarkInactive`.
    pub fn network_mark_inactive(&mut self) {
        self.network.active = 0;
    }

    /// `ResetSupervisorServiceChannels`: sample all three input records.
    pub fn reset_supervisor_service_channels(&mut self, host: &mut dyn SupervisorHost) {
        for side in 0..INPUT_STATE_COUNT {
            host.sample_service_input(side);
        }
    }

    pub fn insert_received_frame(&mut self, side: i32, frame: i32, input: u16, seed: i16) {
        self.frame_queues
            .insert_received_frame(side, frame, input, seed);
    }

    pub fn insert_predicted_frame(&mut self, side: i32, frame: i32, seed: i16) {
        self.frame_queues.insert_predicted_frame(side, frame, seed);
    }

    pub fn pop_frame(&mut self, side: i32, replay_input: u16, seed: &mut u16, predicted: &mut u32) -> u16 {
        self.frame_queues
            .pop_frame(side, replay_input, seed, predicted)
    }

    pub fn are_frame_queues_synchronized(&self, side: i32) -> bool {
        self.frame_queues.are_frame_queues_synchronized(side)
    }

    /// `ResetTitleMode4Supervisor`: clear timing/queues, insert the two
    /// `-9999` sentinels with the replay RNG seed, mark the network state
    /// active and clear `connectionState`.
    pub fn reset_title_mode4_supervisor(&mut self, now: u32, seed: u16) {
        self.network_timing.frame_counter = 0;
        self.network_timing.confirmed_frame = 0;
        self.network_timing.frame_mode = 0;
        self.network_timing.frame_start_time = now;
        self.network_timing.last_frame_time = now;
        self.network_timing.connection_time = now;
        self.network_busy = 0;
        self.frame_queues = NetworkFrameQueues::new();
        self.insert_received_frame(0, -9999, 0, seed as i16);
        self.insert_received_frame(1, -9999, 0, seed as i16);
        self.network_mark_active();
        self.network.connection_state = 0;
    }

    /// `SupervisorCameraTan`.
    pub fn camera_tan(value: f32) -> f32 {
        supervisor_camera_tan(value)
    }

    pub fn select_side(&mut self, index: i32) {
        let index = index.cast_unsigned() as usize;
        if index < self.cameras.len() {
            self.current_camera = index;
        }
    }

    pub fn configure_screen_viewport(&mut self, index: i32, host: &mut dyn SupervisorHost) {
        let index = index.cast_unsigned() as usize;
        if index >= self.cameras.len() {
            return;
        }
        self.current_camera = index;
        self.apply_screen_camera(host);
        host.set_d3d_viewport(self.cameras[index].viewport);
        self.current_camera_index = index as i32;
    }

    pub fn configure_gameplay_viewport(&mut self, index: i32, host: &mut dyn SupervisorHost) {
        let index = index.cast_unsigned() as usize;
        if index >= self.cameras.len() {
            return;
        }
        self.current_camera = index;
        self.apply_gameplay_viewport(host);
        host.set_d3d_viewport(self.cameras[index].viewport);
        self.current_camera_index = index as i32;
    }

    pub fn apply_camera_mode0(&mut self, host: &mut dyn SupervisorHost) {
        self.apply_screen_camera(host);
        let index = self.current_camera;
        host.set_d3d_viewport(self.cameras[index].viewport);
    }

    pub fn apply_camera_mode1(&mut self, host: &mut dyn SupervisorHost) {
        self.apply_gameplay_viewport(host);
        let index = self.current_camera;
        host.set_d3d_viewport(self.cameras[index].viewport);
    }

    fn apply_screen_camera(&mut self, host: &mut dyn SupervisorHost) {
        host.flush_vertex_buffer();
        let index = self.current_camera;
        let vp = self.cameras[index].viewport;
        let mid_w = vp.width as f32 / 2.0;
        let mid_h = vp.height as f32 / 2.0;
        let aspect = if vp.height != 0 {
            vp.width as f32 / vp.height as f32
        } else {
            0.0
        };
        let fov = PI / 10.0;
        let eye = Float3::new(
            mid_w,
            mid_h,
            mid_h / supervisor_camera_tan(fov / 2.0),
        );
        let look_at = Float3::new(mid_w, mid_h, 0.0);
        let up = Float3::new(0.0, -1.0, 0.0);
        let view = Mat4::look_at_lh(eye, look_at, up);
        let projection = Mat4::perspective_fov_lh(fov, aspect, 1.0, 10000.0);
        {
            let cam = &mut self.cameras[index];
            cam.view_matrix = view;
            cam.projection_matrix = projection;
        }
        host.set_view_transform(view);
        host.set_projection_transform(projection);
        let shake = self.cameras[index].screen_shake_offset;
        host.set_frame_shake(shake);
    }

    fn apply_gameplay_viewport(&mut self, host: &mut dyn SupervisorHost) {
        host.flush_vertex_buffer();
        let index = self.current_camera;
        let cam = &mut self.cameras[index];
        let look_at = cam.camera_look_at_offset + cam.camera_position;
        let eye = cam.camera_position_offset + cam.camera_position;
        let view = Mat4::look_at_lh(eye, look_at, cam.camera_up);
        let aspect = if cam.viewport.height != 0 {
            cam.viewport.width as f32 / cam.viewport.height as f32
        } else {
            0.0
        };
        let projection =
            Mat4::perspective_fov_lh(cam.field_of_view, aspect, 30.0, 1800.0);
        cam.view_matrix = view;
        cam.projection_matrix = projection;
        let right = crate::core::spriteengine::matrix::cross(cam.camera_look_at_offset, cam.camera_up)
            .normalize();
        cam.camera_right = right;
        let shake = cam.screen_shake_offset;
        host.set_view_transform(view);
        host.set_projection_transform(projection);
        host.set_frame_shake(shake);
    }

    /// `Supervisor::InitializeViewports`: initialize the three native camera
    /// records.
    pub fn initialize_viewports(&mut self) {
        let mut vp: [ViewportConfig; 3] = std::array::from_fn(|_| ViewportConfig::default());
        for (index, cam) in vp.iter_mut().enumerate() {
            cam.camera_position = Float3::new(0.0, 0.0, 1000.0);
            cam.camera_look_at_offset = Float3::new(0.0, 0.0, 0.0);
            cam.camera_up = Float3::new(0.0, 1.0, 0.0);
            cam.field_of_view = PI / 6.0;
            cam.viewport = match index {
                0 => Viewport::new(16, 16, 288, 448),
                1 => Viewport::new(336, 16, 288, 448),
                _ => Viewport::new(0, 0, 640, 480),
            };
            cam.viewport_mode = index as i32;
            cam.camera_position_offset = Float3::new(0.0, 0.0, 0.0);
        }
        self.cameras = vp;
    }

    /// `Supervisor::EnableFog`.
    pub fn enable_fog(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        host.flush_vertex_buffer();
        if self.fog_state != 1 {
            self.fog_state = 1;
            return host.set_render_state(D3DRS_FOGENABLE, 1);
        }
        0
    }

    /// `Supervisor::DisableFog`.
    pub fn disable_fog(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        host.flush_vertex_buffer();
        if self.fog_state != 0 {
            self.fog_state = 0;
            return host.set_render_state(D3DRS_FOGENABLE, 0);
        }
        0
    }

    /// `Supervisor::SetRenderState`: flushes before applying the state.
    pub fn set_render_state(&mut self, host: &mut dyn SupervisorHost, state: i32, value: i32) {
        host.flush_vertex_buffer();
        let _ = host.set_render_state(state, value);
    }

    /// `Supervisor::TickTimer` with the gameSpeed fractional-timer branch.
    pub fn tick_timer(&self, current: &mut i32, sub_frame: &mut f32) {
        if self.game_speed <= 0.99 {
            *sub_frame += self.game_speed;
            *current = *sub_frame as i32;
        } else {
            *current = current.wrapping_add(1);
            *sub_frame += 1.0;
        }
    }

    /// `Supervisor::UpdatePlayTime`.
    pub fn update_play_time(&mut self, host: &mut dyn SupervisorHost, stats: &mut PlayStatsRecord) {
        let play_time = host.now_ms();
        if play_time < self.total_play_time {
            self.total_play_time = play_time;
        }
        let difference = play_time.wrapping_sub(self.total_play_time);
        stats.add_elapsed_ms(difference, true);
        self.total_play_time = play_time;
    }

    /// `Supervisor::UpdateGameTime`.
    pub fn update_game_time(&mut self, host: &mut dyn SupervisorHost, stats: &mut PlayStatsRecord) {
        let game_time = host.now_ms();
        if game_time < self.system_time {
            self.system_time = 0;
        }
        let difference = game_time.wrapping_sub(self.system_time);
        stats.add_elapsed_ms(difference, false);
        self.system_time = game_time;
    }
}

pub fn supervisor_camera_tan(value: f32) -> f32 {
    libm::tanf(value)
}

/// `SupervisorVersionView::CheckVersion`: scan the loaded `.ver` text for a
/// matching version line followed by `%d %d` exe size/checksum.
pub fn check_version_data(
    data: Option<&[u8]>,
    version: &str,
    exe_size: i32,
    exe_checksum: i32,
) -> i32 {
    let Some(bytes) = data else {
        return 0;
    };
    if version.as_bytes().starts_with(b"debug") {
        return 0;
    }
    let mut remaining = bytes.len();
    let mut cursor = 0usize;
    while remaining > 0 && cursor < bytes.len() {
        let line_start = cursor;
        let line_end = bytes[cursor..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |p| cursor + p);
        if bytes
            .get(line_start..line_start.saturating_add(5))
            .is_some_and(|prefix| prefix == version.as_bytes())
        {
            let scan_start = (line_start + 6).min(bytes.len());
            let scan_end = line_end.min(bytes.len());
            let mut values = [0i32; 2];
            let mut count = 0usize;
            let mut i = scan_start;
            while i < scan_end && count < 2 {
                while i < scan_end
                    && matches!(bytes[i], b' ' | b'\t' | b'\r')
                {
                    i += 1;
                }
                let start = i;
                let negative = bytes.get(i) == Some(&b'-');
                if negative {
                    i += 1;
                }
                while i < scan_end && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                if i == start || (negative && i == start + 1) {
                    break;
                }
                let text = String::from_utf8_lossy(&bytes[start..i]);
                values[count] = text.parse().unwrap_or(0);
                count += 1;
            }
            if count == 2 && values[0] == exe_size && values[1] == exe_checksum {
                return 0;
            }
        }
        let consumed = if line_end < bytes.len() {
            line_end - line_start + 1
        } else {
            remaining.min(bytes.len() - line_start)
        };
        cursor = line_end.saturating_add(1).min(bytes.len());
        remaining = remaining.saturating_sub(consumed);
        if line_end >= bytes.len() {
            break;
        }
    }
    -1
}

impl Supervisor {
    pub fn check_version(&self, version: &str, exe_size: i32, exe_checksum: i32) -> i32 {
        check_version_data(
            self.version_data.as_deref(),
            version,
            exe_size,
            exe_checksum,
        )
    }

    /// `ComputeExecutableChecksum` byte loop: sum signed 32-bit little-endian
    /// words of `file_size / 4 - 1` words.
    pub fn compute_executable_checksum_bytes(&mut self, bytes: &[u8]) -> i32 {
        let mut checksum = 0i32;
        let dword_count = (bytes.len() / 4).saturating_sub(1);
        for i in 0..dword_count {
            let b = &bytes[i * 4..i * 4 + 4];
            checksum = checksum.wrapping_add(i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        }
        self.exe_size = bytes.len() as i32;
        self.exe_checksum = checksum;
        checksum
    }

    pub fn compute_executable_checksum(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        let Some(basename) = host.executable_basename() else {
            return -1;
        };
        let Some(bytes) = host.executable_file_bytes(&basename) else {
            return -1;
        };
        self.compute_executable_checksum_bytes(&bytes)
    }

    /// `SupervisorAddedLoadDat`: load `th09.dat`, then read
    /// `th09_0150a.ver` into the version data slot.
    pub fn added_load_dat(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        if !host.load_dat_archive("th09.dat") {
            host.fatal("error : データファイルが存在しません\r\n");
            return -1;
        }
        let version_file = format!("th09_{:04x}{}.ver", 0x150, 'a');
        let Some(bytes) = host.read_file(&version_file) else {
            host.fatal("error : データのバージョンが違います\r\n");
            return -1;
        };
        self.version_data = Some(bytes);
        0
    }
}

/// `Supervisor::LoadConfig`: read/validate `th09.cfg`, fall back to defaults
/// when missing/abnormal, decide WAV/MIDI music mode from `thbgm.dat` and
/// write the normalized configuration back.
pub fn load_config(
    supervisor: &mut Supervisor,
    host: &mut dyn SupervisorHost,
    config_file: &str,
) -> i32 {
    supervisor.config = GameConfig::initialize();
    let set_default =
        |supervisor: &mut Supervisor, host: &mut dyn SupervisorHost| -> Option<i32> {
            supervisor.config = GameConfig::initialize();
            if let Some(header) = host.read_prefix("./thbgm.dat", 12) {
                if header.len() < 12 {
                    host.fatal("BGM データのバージョンが違います\r\n");
                    return Some(-1);
                }
                let b0 = i32::from_le_bytes([header[0], header[1], header[2], header[3]]);
                let b1 = i32::from_le_bytes([header[4], header[5], header[6], header[7]]);
                let b2 = i32::from_le_bytes([header[8], header[9], header[10], header[11]]);
                if b0 != 0x5641_575a || b1 != 1 || b2 != 0x900 {
                    host.fatal("BGM データのバージョンが違います\r\n");
                    return Some(-1);
                }
                supervisor.config.music_mode = 1;
            } else {
                supervisor.config.music_mode = 2;
            }
            None
        };
    match host.read_file(config_file) {
        None => {
            host.log("コンフィグデータが見つからないので初期化しました\r\n");
            if let Some(code) = set_default(supervisor, host) {
                return code;
            }
        }
        Some(bytes) => match GameConfig::from_bytes(&bytes) {
            Some(config) => {
                supervisor.config = config;
                host.apply_controller_mapping(&supervisor.config.bindings);
            }
            None => {
                host.log("コンフィグデータが異常でしたので再初期化しました\r\n");
                if let Some(code) = set_default(supervisor, host) {
                    return code;
                }
            }
        },
    }
    finish_load_config(supervisor, host, config_file)
}

fn finish_load_config(
    supervisor: &mut Supervisor,
    host: &mut dyn SupervisorHost,
    config_file: &str,
) -> i32 {
    supervisor.disable_vsync = 0;
    if supervisor.is_fog_disabled() != 0 {
        host.log("フォグの使用を抑制します\r\n");
    }
    if supervisor.is_16_bit_textures_forced() != 0 {
        host.log("16Bit のテクスチャの使用を強制します\r\n");
    }
    if supervisor.is_windowed() != 0 {
        host.log("ウィンドウモードで起動します\r\n");
    }
    if supervisor.is_reference_rasterizer_forced() != 0 {
        host.log("リファレンスラスタライザを強制します\r\n");
    }
    if supervisor.is_direct_input_disabled() != 0 {
        host.log("パッド、キーボードの入力に DirectInput を使用しません\r\n");
    }
    if supervisor.is_music_preloaded() != 0 {
        host.log("ＢＧＭをメモリに読み込みます\r\n");
    }
    if supervisor.is_vsync_disabled() != 0 {
        host.log("垂直同期を取りません\r\n");
        supervisor.disable_vsync = 1;
    }
    if supervisor.is_text_background_detection_disabled() != 0 {
        host.log("文字描画の環境を自動検出しません\r\n");
    }
    let bytes = supervisor.config.to_bytes();
    if host.write_file(config_file, &bytes) != 0 {
        host.fatal(&format!("ファイルが書き出せません {config_file}\r\n"));
        host.fatal("フォルダが書込み禁止属性になっているか、ディスクがいっぱいいっぱいになってませんか？\r\n");
        return -1;
    }
    0
}

/// `AppendD3DCapabilitySupportLine`: append the capability name and
/// 可/不可 depending on `flags & mask`.
pub fn append_d3d_capability_support_line(
    capability_name: &str,
    capability_flags: u32,
    mask: u32,
    buffer: &mut String,
) {
    buffer.push_str(capability_name);
    if capability_flags & mask == 0 {
        buffer.push_str("不可\r\n");
    } else {
        buffer.push_str("可\r\n");
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct D3dCaps {
    pub caps: u32,
    pub caps2: u32,
    pub presentation_intervals: u32,
    pub dev_caps: u32,
    pub primitive_misc_caps: u32,
    pub raster_caps: u32,
    pub shade_caps: u32,
    pub texture_caps: u32,
    pub texture_filter_caps: u32,
    pub max_texture_width: i32,
    pub max_texture_height: i32,
}

/// `FormatD3DCapabilities`: format the full Japanese capability report.
pub fn format_d3d_capabilities(caps: &D3dCaps) -> String {
    let mut out = String::from("現在のビデオカード、及びドライバの能力詳細\r\n");
    macro_rules! line {
        ($name:expr, $flags:expr, $mask:expr) => {
            append_d3d_capability_support_line($name, $flags, $mask, &mut out);
        };
    }
    line!("　走査線取得能力 : ", caps.caps, 0x4);
    line!("　ウィンドウモードのレンダリング : ", caps.caps2, 0x2);
    line!("　プレゼンテーション間隔（直接）: ", caps.presentation_intervals, 0x4);
    line!("　プレゼンテーション間隔（垂直同期）: ", caps.presentation_intervals, 0x1);
    out.push_str("　-- デバイス能力 ------------------------------\r\n");
    line!("　System -> 非ローカルVRAMブリット : ", caps.dev_caps, 0x20);
    line!("　ハードウェア T&L : ", caps.dev_caps, 0x8);
    line!("　非ローカルVRAMからのテクスチャ取得 : ", caps.dev_caps, 0x100);
    line!("　システムメモリからのテクスチャ取得 : ", caps.dev_caps, 0x200);
    line!("　VRAM からのテクスチャ取得 : ", caps.dev_caps, 0x400);
    line!("　頂点バッファにシステムメモリを使用 : ", caps.dev_caps, 0x100000);
    line!("　頂点バッファにビデオメモリを使用 : ", caps.dev_caps, 0x200000);
    out.push_str("　-- プリミティブ能力 ---------------------------\r\n");
    line!("　半透明処理 : ", caps.primitive_misc_caps, 0x1);
    line!("　ポイントのクリッピング処理 : ", caps.primitive_misc_caps, 0x10);
    line!("　プリミティブのクリッピング処理 : ", caps.primitive_misc_caps, 0x2);
    line!("　法線クリップ（反時計周り） : ", caps.primitive_misc_caps, 0x4);
    line!("　法線クリップ（時計周り） : ", caps.primitive_misc_caps, 0x8);
    line!("　法線クリップ無し : ", caps.primitive_misc_caps, 0x20);
    line!("　デプステストON/OFF切り替え : ", caps.primitive_misc_caps, 0x40);
    out.push_str("　-- ラスタ能力 --------------------------------\r\n");
    line!("　異方性フィルタリング : ", caps.raster_caps, 0x8);
    line!("　アンチエイリアシング : ", caps.raster_caps, 0x2000);
    line!("　ディザ処理 : ", caps.raster_caps, 0x1);
    line!("　範囲ベースのフォグ : ", caps.raster_caps, 0x20);
    line!("　Zベースのフォグ : ", caps.raster_caps, 0x10);
    line!("　テーブルフォグ : ", caps.raster_caps, 0x8);
    line!("　頂点フォグ : ", caps.raster_caps, 0x4);
    line!("　デプステスト : ", caps.raster_caps, 0x2);
    out.push_str("　-- シェーディング能力 -----------------------\r\n");
    line!("　グーローシェーディング : ", caps.shade_caps, 0x1);
    line!("　α成分のグーローシェーディング : ", caps.shade_caps, 0x4);
    line!("　グーローシェーディングでフォグ : ", caps.shade_caps, 0x8);
    out.push_str("　-- テクスチャ能力 ---------------------------\r\n");
    out.push_str(&format!(
        "　最大テクスチャサイズ : ({}, {})\r\n",
        caps.max_texture_width, caps.max_texture_height
    ));
    line!("　α付きテクスチャ : ", caps.texture_caps, 0x1);
    line!("　テクスチャトランスフォーム : ", caps.texture_caps, 0x4);
    line!("　バイリニア補間（拡大） : ", caps.texture_filter_caps, 0x1);
    line!("　バイリニア補間（縮小） : ", caps.texture_filter_caps, 0x2);
    out.push_str("--------------------------------------------\r\n");
    out
}

/// `SupervisorInitializeD3D`: create the Direct3D interface or log fatal.
pub fn supervisor_initialize_d3d(
    supervisor: &mut Supervisor,
    host: &mut dyn SupervisorHost,
) -> i32 {
    let ok = host.create_d3d_interface();
    supervisor.d3d_interface_present = ok;
    if !ok {
        host.fatal("Direct3D インタフェースは正常に作成されなかった\r\n");
        return 1;
    }
    0
}

impl Supervisor {
    pub fn play_music(
        &mut self,
        track_id: i32,
        host: &mut dyn SupervisorHost,
        stats: &mut PlayStatsRecord,
    ) -> i32 {
        let Some(index) = MUSIC_TRACKS.iter().position(|(id, ..)| *id == track_id) else {
            return 1;
        };
        let (resolved_id, _, _, unlock_index) = MUSIC_TRACKS[index];
        let unlock = usize::try_from(unlock_index).ok();
        if self.config.music_mode == 2 {
            if self.midi_output_present {
                host.midi_play_track(resolved_id);
            }
            if !host.game_replay_neutral() && (host.game_flags() >> 1) & 1 == 0
                && let Some(u) = unlock.and_then(|i| stats.bgm_unlocked.get_mut(i))
            {
                *u = 1;
            }
        } else {
            if self.config.music_mode == 1 {
                if self.is_music_preloaded() != 0 {
                    host.sound_queue(4, 0, "dummy");
                }
                host.sound_queue(2, resolved_id, "dummy");
                if !host.game_replay_neutral() && (host.game_flags() >> 1) & 1 == 0
                    && let Some(u) = unlock.and_then(|i| stats.bgm_unlocked.get_mut(i))
                {
                    *u = 1;
                }
            }
            self.last_audio_bgm_value = MUSIC_TRACKS[index].2;
        }
        0
    }

    pub fn play_audio(
        &mut self,
        path: &str,
        bgm_unlock_index: i32,
        host: &mut dyn SupervisorHost,
        stats: &mut PlayStatsRecord,
    ) -> i32 {
        if self.config.music_mode == 2 {
            if self.midi_output_present {
                host.midi_play_path(path);
            }
            if !host.game_replay_neutral() && (host.game_flags() >> 1) & 1 == 0
                && let Some(u) = usize::try_from(bgm_unlock_index)
                    .ok()
                    .and_then(|i| stats.bgm_unlocked.get_mut(i))
            {
                *u = 1;
            }
        } else if self.config.music_mode == 1 {
            let mut wav_path = path.to_owned();
            if let Some(dot) = wav_path.rfind('.') {
                wav_path.replace_range(dot + 1.., "wav");
            }
            host.sound_queue(2, -1, &wav_path);
            if !host.game_replay_neutral() && (host.game_flags() >> 1) & 1 == 0
                && let Some(u) = usize::try_from(bgm_unlock_index)
                    .ok()
                    .and_then(|i| stats.bgm_unlocked.get_mut(i))
            {
                *u = 1;
            }
        } else {
            return -1;
        }
        0
    }

    pub fn load_music(&mut self, track_id: i32, host: &mut dyn SupervisorHost) -> i32 {
        let Some(index) = MUSIC_TRACKS.iter().position(|(id, ..)| *id == track_id) else {
            return 1;
        };
        let (resolved_id, path, _, _) = MUSIC_TRACKS[index];
        if self.config.music_mode == 2 {
            if self.midi_output_present {
                host.midi_load_file(resolved_id, path);
            }
            return 0;
        } else if self.config.music_mode == 1 {
            let mut wav_path = path.to_owned();
            if let Some(dot) = wav_path.rfind('.') {
                wav_path.replace_range(dot + 1.., "wav");
            }
            host.sound_queue(1, resolved_id, &wav_path);
        }
        1
    }

    pub fn start_loaded_music(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        if self.config.music_mode == 2 {
            if self.midi_output_present {
                host.midi_play();
            }
            return 0;
        } else if self.config.music_mode == 1 {
            host.sound_queue(10, 0, "dummy");
        }
        0
    }

    pub fn release_music(&mut self, track_id: i32, host: &mut dyn SupervisorHost) -> i32 {
        let Some(index) = MUSIC_TRACKS.iter().position(|(id, ..)| *id == track_id) else {
            return 1;
        };
        let resolved_id = MUSIC_TRACKS[index].0;
        if self.config.music_mode == 2 {
            if self.midi_output_present {
                host.midi_release_file(resolved_id);
                return 0;
            }
        } else if self.config.music_mode == 1 {
            host.sound_queue(9, resolved_id, "dummy");
        } else {
            return -1;
        }
        0
    }

    pub fn stop_audio(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        if self.config.music_mode == 2 {
            if self.midi_output_present {
                host.midi_stop();
            }
        } else if self.config.music_mode == 1 {
            if self.is_music_preloaded() != 0 {
                host.sound_queue(4, 0, "dummy");
            } else {
                host.sound_queue(3, 0, "dummy");
            }
        } else {
            return -1;
        }
        0
    }

    pub fn fade_out_music(
        &mut self,
        duration_seconds: f32,
        host: &mut dyn SupervisorHost,
    ) -> i32 {
        if self.config.music_mode == 2 {
            if self.midi_output_present {
                let ms = (1000.0f32 * duration_seconds) as u32;
                host.midi_set_fade_out(ms);
            }
        } else if self.config.music_mode == 1 {
            let fade_time = if self.game_speed == 0.0 || self.game_speed > 1.0 {
                duration_seconds
            } else {
                duration_seconds / self.game_speed
            };
            let fade = fade_time as i32;
            self.last_fade_seconds = fade;
            host.sound_queue(5, fade, "");
        } else {
            return -1;
        }
        0
    }
}

impl Supervisor {
    /// `Supervisor::SetupLoadingVms`: initialize and position the three
    /// loading ANM VMs once.
    pub fn setup_loading_vms(
        &mut self,
        position: Float3,
        host: &mut dyn SupervisorHost,
    ) {
        if self.loading_vms_have_been_setup != 0 {
            return;
        }
        for (index, vm) in self.loading_vms.iter_mut().enumerate() {
            host.loading_anm_execute_idx(vm, index);
            vm.pos = position;
        }
        self.loading_vms_have_been_setup = 1;
    }

    /// `SupervisorSetupLayout::SetupLoadingVmsAndInitCapture`.
    pub fn setup_loading_vms_and_init_capture(
        &mut self,
        position: Float3,
        host: &mut dyn SupervisorHost,
    ) {
        if self.loading_vms_have_been_setup == 0 {
            for (index, vm) in self.loading_vms.iter_mut().enumerate() {
                host.loading_anm_execute_idx(vm, index);
                vm.pos = position;
            }
            self.loading_vms_have_been_setup = 1;
        }
        host.queue_capture_request(8, 0, 0, 640, 480, 0, 0, 640, 480);
    }

    /// `Supervisor::HideLoadingVms`.
    pub fn hide_loading_vms(&mut self, host: &mut dyn SupervisorHost) {
        if self.loading_vms_have_been_setup == 1 {
            for vm in &mut self.loading_vms {
                vm.set_interrupt(1);
            }
            self.loading_vms_have_been_setup = 0;
        }
        if self.screen_effect_active {
            host.release_screen_effect();
            self.screen_effect_active = false;
        }
    }

    /// `FinishLoading`.
    pub fn finish_loading(&mut self, host: &mut dyn SupervisorHost) {
        if self.loading_vms_have_been_setup == 1 {
            for vm in &mut self.loading_vms {
                vm.set_interrupt(2);
            }
            self.loading_vms_have_been_setup = 2;
        }
        if self.screen_effect_active {
            host.release_screen_effect();
            self.screen_effect_active = false;
        }
    }

    /// `SupervisorStartEffectView::StartEffect`.
    pub fn start_effect(&mut self, index: i32, host: &mut dyn SupervisorHost) {
        if !self.screen_effect_active {
            let kind = index + 5;
            self.screen_effect_kind = kind;
            self.screen_effect_active = true;
            host.start_screen_effect(kind, 60, 0, 0, 0, 1, 2);
        }
    }

    /// `SupervisorDrawLoading`: advance and draw the three loading VMs.
    pub fn draw_loading(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        for (index, vm) in self.loading_vms.iter_mut().enumerate() {
            vm.pos += vm.pos2;
            host.draw_loading_vm(index, vm);
            vm.pos -= vm.pos2;
        }
        1
    }

    /// `SupervisorDrawFps`: calculate FPS then draw the network message VM
    /// when the shared `networkBusy`/`drawFpsVm` slot is nonzero.
    pub fn draw_fps(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        self.calculate_fps(1, host);
        if self.network_busy != 0 {
            self.configure_gameplay_viewport(2, host);
            if let Some(vm) = &self.network_message_vm {
                host.draw_network_vm(vm);
            }
        }
        1
    }

    /// `SupervisorDrawMain`: loading text fade and surface 8 backbuffer copy.
    pub fn draw_main(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        host.anm_reset_draw_state();
        if self.loading_vms_have_been_setup >= 2 {
            self.loading_vms_have_been_setup = self.loading_vms_have_been_setup.wrapping_add(1);
            if self.loading_vms_have_been_setup >= 5 {
                host.ascii_set_scale(0.5, 0.5);
                let alpha = if self.loading_vms_have_been_setup < 35 {
                    255 - (((self.loading_vms_have_been_setup - 5) << 7) / 30)
                } else {
                    255 - (((65 - self.loading_vms_have_been_setup) << 7) / 30)
                };
                host.ascii_set_alpha(alpha);
                host.ascii_add_format_text([288.0, 454.0, 0.0], "Press Shot Button");
                host.ascii_set_scale(1.0, 1.0);
                host.ascii_draw_strings();
                host.ascii_reset_strings();
                if self.loading_vms_have_been_setup >= 65 {
                    self.loading_vms_have_been_setup = 5;
                }
            }
        }
        if self.loading_vms_have_been_setup != 0 {
            host.anm_copy_surface_to_backbuffer(8, 0, 0, 0, 0);
        } else if host.anm_has_surface(8) {
            host.anm_release_surface(8);
        }
        1
    }
}

impl Supervisor {
    /// `SupervisorCalculateFps`: 500 ms wall-clock or half-frequency QPC
    /// sampling, lag numerator/denominator update and FPS string display.
    pub fn calculate_fps(&mut self, should_draw: i32, host: &mut dyn SupervisorHost) {
        self.fps_frame_count = self
            .fps_frame_count
            .wrapping_add(u32::from(self.frameskip_config) + 1);
        let mut calculated = false;
        let mut fps = 0.0f32;
        if self.fps_performance_frequency == 0 {
            if (self.fps_time_initialized & 1) == 0 {
                self.fps_time_initialized |= 1;
                self.fps_last_time = host.now_ms();
            }
            let current_time = host.now_ms();
            if current_time < self.fps_last_time {
                self.fps_last_time = current_time;
                self.fps_frame_count = 0;
            }
            if current_time.wrapping_sub(self.fps_last_time) >= 500 {
                let elapsed = current_time.wrapping_sub(self.fps_last_time) as f32 * 0.001;
                self.fps_last_time = current_time;
                fps = self.fps_frame_count as f32 / elapsed;
                self.fps_frame_count = 0;
                self.fps_buffer = format!("{fps:.2}fps");
                calculated = true;
            }
        } else {
            if self.fps_last_qpc == 0 {
                self.fps_last_qpc = host.query_fps_counter();
            }
            let current_qpc = host.query_fps_counter();
            if current_qpc < self.fps_last_qpc {
                self.fps_last_qpc = current_qpc;
                self.fps_frame_count = 0;
            }
            if current_qpc
                >= self
                    .fps_last_qpc
                    .wrapping_add(self.fps_performance_frequency >> 1)
            {
                let elapsed = current_qpc.wrapping_sub(self.fps_last_qpc) as f32
                    / self.fps_performance_frequency as f32;
                self.fps_last_qpc = current_qpc;
                self.fps_sample_count = self.fps_sample_count.wrapping_add(1);
                fps = self.fps_frame_count as f32 / elapsed;
                self.fps_frame_count = 0;
                self.fps_buffer = format!("{fps:.2}fps");
                calculated = true;
            }
        }
        if calculated && (host.game_flags() & 4) != 0 && should_draw != 0 {
            let framerate = 60.0f32;
            self.lag_denominator += framerate;
            if fps > framerate * 0.9 {
                self.lag_numerator += framerate;
            } else if fps > framerate * 0.7 {
                self.lag_numerator += framerate * 0.8;
            } else if fps > framerate * 0.5 {
                self.lag_numerator += framerate * 0.6;
            } else {
                self.lag_numerator += framerate * 0.5;
            }
            if !host.game_replay_neutral() {
                self.recorded_fps = (fps + 0.5) as i16;
            } else {
                self.fps_debug_buffer = format!("{:2}", self.recorded_fps);
            }
        }
        if self.suppress_fps_display == 0
            && should_draw != 0
            && (host.game_flags() & 4) != 0
        {
            host.ascii_add_fps_string([280.0, 466.0, 0.0], &self.fps_buffer);
        }
    }

    /// `SupervisorCheckFps`: probe up to 600 presented frames and force the
    /// 60 Hz mode when the measured refresh average exceeds 65 fps.
    pub fn check_fps(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        let mut samples = [0.0f32; 30];
        let mut sample_count = 0usize;
        let mut frame_index = 0usize;
        let mut frames_in_window = 0i32;
        let mut last_time = host.check_fps_now_ms();
        while frame_index < 600 && sample_count < 4 {
            host.check_fps_probe_frame();
            frame_index += 1;
            let current_time = host.check_fps_now_ms();
            frames_in_window += 1;
            let delta_time = current_time.wrapping_sub(last_time) as i32;
            if delta_time >= 700 {
                last_time = current_time;
                frames_in_window = 0;
            } else if delta_time >= 500 {
                let fps = frames_in_window as f32 * 1000.0 / delta_time as f32;
                if fps >= 57.0 {
                    samples[sample_count] = fps;
                    sample_count += 1;
                    if sample_count >= samples.len() {
                        break;
                    }
                }
                last_time = current_time;
                frames_in_window = 0;
            }
        }
        if self.is_vsync_disabled() != 0 {
            return 0;
        }
        let average = if sample_count >= 2 {
            let mut sum = 0.0f32;
            for sample in samples.iter().take(sample_count) {
                sum += *sample;
            }
            sum / sample_count as f32
        } else {
            1000.0
        };
        if average > 160.0 {
            host.log("垂直同期が取れてないか、リフレッシュレートが高すぎます\r\n");
            host.log("強制６０フレームモードで動作します\r\n");
            self.disable_vsync = 1;
            return -2;
        }
        if average >= 65.0 {
            host.log("垂直同期が取れてないか、リフレッシュレートが高すぎます。\r\n");
            host.log("強制６０フレームモードで動作します\r\n");
            self.disable_vsync = 1;
            return -2;
        }
        0
    }
}

/// `FormatD3DCapabilities` / `AppendD3DCapabilitySupportLine` free wrappers.
pub fn append_capability_line(
    name: &str,
    flags: u32,
    mask: u32,
    buffer: &mut String,
) {
    append_d3d_capability_support_line(name, flags, mask, buffer);
}

impl Supervisor {
    /// `Supervisor::TakeSnapshot`: X8R8G8B8 back buffer -> bottom-up 24-bit
    /// BMP; R5G6B5 and unsupported formats behave like the native switch.
    pub fn take_snapshot(
        &mut self,
        path: &str,
        format: u32,
        backbuffer: Option<&[u8]>,
        pitch: i32,
        host: &mut dyn SupervisorHost,
    ) -> i32 {
        match format {
            0x16 => {
                host.log("16bit は取り扱わない\r\n");
                0
            }
            0x15 => {
                let Some(bmp) = encode_snapshot_bmp_x8r8g8b8(backbuffer, pitch) else {
                    host.log("snapShotScreen : 失敗しました\r\n");
                    return 0;
                };
                host.save_snapshot_file(path, &bmp);
                0
            }
            _ => {
                host.log("error ? .\\system\\mother.cpp\r\n");
                1
            }
        }
    }
}

/// Encode the native `TakeSnapshot` X8R8G8B8 640x480 BMP from a top-down
/// BGRA backbuffer (`pitch` bytes per row) into bottom-up 24-bit BGR rows.
pub fn encode_snapshot_bmp_x8r8g8b8(
    backbuffer: Option<&[u8]>,
    pitch: i32,
) -> Option<Vec<u8>> {
    let pixels = backbuffer?;
    let width = 640usize;
    let height = 480usize;
    let abs_pitch = usize::try_from(pitch.unsigned_abs()).ok()?; // keep i32 type check
    let row_offset = |row: usize| -> Option<usize> {
        if pitch >= 0 {
            row.checked_mul(abs_pitch)
        } else {
            (height - 1 - row).checked_mul(abs_pitch)
        }
    };
    let last = row_offset(height - 1)?.checked_add((width - 1) * 4 + 3)?;
    if last >= pixels.len() {
        return None;
    }
    let width_bytes = width * 3;
    let pixel_size = width_bytes * height;
    let mut out = Vec::with_capacity(0x36 + pixel_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((0x36 + pixel_size) as u32).to_le_bytes());
    out.extend_from_slice(&[0u8; 4]);
    out.extend_from_slice(&0x36u32.to_le_bytes());
    out.extend_from_slice(&0x28u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(height as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&[0u8; 24]);
    // Native walks the source rows bottom-to-top into the BMP pixel array.
    let mut dst = vec![0u8; pixel_size];
    for y in 0..height {
        let src_y = height - 1 - y;
        let src_start = row_offset(src_y)?;
        let dst_start = y * width_bytes;
        for x in 0..width {
            let s = src_start + x * 4;
            let d = dst_start + x * 3;
            dst[d] = pixels[s];
            dst[d + 1] = pixels[s + 1];
            dst[d + 2] = pixels[s + 2];
        }
    }
    out.extend_from_slice(&dst);
    Some(out)
}

impl Supervisor {
    /// `SetupDInputInternal` in `SupervisorStartup.cpp`.
    pub fn setup_dinput_internal(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        if self.is_direct_input_disabled() != 0 {
            return -1;
        }
        if !host.dinput_create() {
            self.dinput_interface_present = false;
            host.log("DirectInput が使用できません\r\n");
            return -1;
        }
        self.dinput_interface_present = true;
        if !host.dinput_create_keyboard() {
            self.dinput_interface_present = false;
            host.log("DirectInput が使用できません\r\n");
            return -1;
        }
        self.keyboard_present = true;
        if !host.dinput_keyboard_set_data_format() {
            self.keyboard_present = false;
            self.dinput_interface_present = false;
            host.log("DirectInput SetDataFormat が使用できません\r\n");
            return -1;
        }
        if !host.dinput_keyboard_set_cooperative_level() {
            self.keyboard_present = false;
            self.dinput_interface_present = false;
            host.log("DirectInput SetCooperativeLevel が使用できません\r\n");
            return -1;
        }
        host.dinput_keyboard_acquire();
        host.log("DirectInput は正常に初期化されました\r\n");
        let devices = host.dinput_enum_controllers();
        for device in devices {
            if !self.startup_enum_controllers(device, host) {
                break;
            }
        }
        for slot in 0..2 {
            if self.controllers[slot].is_some() {
                let _ = host.dinput_controller_set_format(slot);
                let _ = host.dinput_controller_set_cooperative(slot);
                self.controller_caps[slot] = host.dinput_controller_get_caps(slot);
                self.controller_caps[slot].raw[0] = 0x2c;
                let objects = host.dinput_controller_enum_objects(slot);
                for object in objects {
                    let ok = if slot == 0 {
                        self.startup_enum_objects0(object, host)
                    } else {
                        self.startup_enum_objects1(object, host)
                    };
                    let _ = ok;
                }
                host.log(if slot == 0 {
                    "有効なパッドを発見しました\r\n"
                } else {
                    "もひとつ有効なパッドを発見しました\r\n"
                });
            }
        }
        0
    }

    /// `StartupEnumControllers` callback.
    pub fn startup_enum_controllers(
        &mut self,
        instance: DInputDeviceInstance,
        host: &mut dyn SupervisorHost,
    ) -> bool {
        if self.controllers[0].is_none() {
            self.controllers[0] = host.dinput_create_controller(instance.guid);
            return true;
        }
        if self.controllers[1].is_some() {
            return true;
        }
        match host.dinput_create_controller(instance.guid) {
            Some(handle) => {
                self.controllers[1] = Some(handle);
                false
            }
            None => true,
        }
    }

    /// `StartupEnumObjects0` callback.
    pub fn startup_enum_objects0(
        &mut self,
        instance: DInputObjectInstance,
        host: &mut dyn SupervisorHost,
    ) -> bool {
        if instance.is_axis() {
            return host.dinput_controller_set_axis_range(0, instance.object_type, -1000, 1000);
        }
        true
    }

    /// `StartupEnumObjects1` callback.
    pub fn startup_enum_objects1(
        &mut self,
        instance: DInputObjectInstance,
        host: &mut dyn SupervisorHost,
    ) -> bool {
        if instance.is_axis() {
            return host.dinput_controller_set_axis_range(1, instance.object_type, -1000, 1000);
        }
        true
    }

    /// `Supervisor::StartupThread`.
    pub fn startup_thread(&mut self, host: &mut dyn SupervisorHost) {
        self.suppress_fps_display = 0;
        self.screen_transition_countdown = 0;
        self.total_play_time = host.now_ms();
        let _ = self.setup_dinput_internal(host);
        if self.midi_output_present || host.ensure_midi_output() {
            self.midi_output_present = true;
            host.midi_load_file(30, "bgm/init.mid");
        }
        host.sound_init_buffers();
        self.text_anm_present = host.preload_text_anm();
        if !self.text_anm_present {
            self.startup_error(host);
            return;
        }
        let mut vm = AnmVm::default();
        host.set_network_vm_sprite(&mut vm, 31);
        vm.pos = Float3::new(320.0, 240.0, 0.0);
        self.network_message_vm = Some(vm);
        self.network_message_vm_present = true;
        if host.register_ascii_manager_startup() != 0 {
            if self.subthread_close_request_active != 0 {
                return;
            }
            host.log("error : 文字の初期化に失敗しました\r\n");
            self.startup_error(host);
            return;
        }
        if host.preload_etama_startup() != 0 {
            if self.subthread_close_request_active != 0 {
                return;
            }
            host.log("error : 敵弾の初期化に失敗しました\r\n");
            self.startup_error(host);
            return;
        }
        if host.preload_front_startup() != 0 {
            if self.subthread_close_request_active != 0 {
                return;
            }
            host.log("error : 表示物の初期化に失敗しました\r\n");
            self.startup_error(host);
            return;
        }
        if !host.sound_load_fmt("bgm/thbgm.fmt") {
            if self.subthread_close_request_active != 0 {
                return;
            }
            host.log("error : BGM の初期化に失敗しました\r\n");
            self.startup_error(host);
            return;
        }
        let bgm_volume = self.config.music_volume as i8;
        let sfx_volume = self.config.sfx_volume as i8;
        let attenuation = if sfx_volume != 0 {
            let mut bgm = f32::from(bgm_volume) * 0.01;
            bgm = 1.0 - bgm;
            bgm *= bgm;
            bgm *= bgm;
            bgm = 1.0 - bgm;
            -5000 - (bgm * -5000.0) as i32
        } else {
            -10000
        };
        host.sound_set_volumes(bgm_volume, sfx_volume, attenuation);
        let bgm_file = if host.sound_bgm_base_offset() == 0 {
            "thbgm.dat"
        } else {
            "th09.dat"
        };
        if self.is_music_preloaded() == 0 {
            host.sound_start_bgm(bgm_file);
        } else {
            host.sound_set_current_bgm_file(bgm_file);
        }
        host.initialize_score_data_startup();
        if (self.flags & 0x40) != 0 {
            self.dummy_midi_timer_present = host.create_dummy_midi_timer();
            if self.dummy_midi_timer_present {
                host.start_dummy_midi_timer();
            }
        }
        self.thread_close_view();
        self.startup_thread_state = 0;
        host.set_game_side_characters(0, 1);
        self.flags &= !0x100;
    }

    fn startup_error(&mut self, _host: &mut dyn SupervisorHost) {
        self.thread_close_view();
        self.startup_thread_state = 2;
        self.flags |= 0x80;
    }

    /// `Supervisor::AddedCallback`.
    pub fn added_callback(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        self.game_speed = 1.0;
        host.reset_game_manager_for_supervisor_added();
        if self.added_load_dat(host) != 0 {
            return -1;
        }
        host.load_surface(8, "title/th09logo.jpg");
        self.loading_anm_present = host.load_nowloading_anm();
        if !self.loading_anm_present {
            host.anm_release_surface(0);
            return -1;
        }
        self.suppress_fps_display = 1;
        if self.is_vsync_disabled() == 0 && self.check_fps(host) != 0 {
            host.anm_release_surface(0);
            return -2;
        }
        host.setup_vertex_buffer();
        host.create_text_buffer();
        self.setup_loading_vms(Float3::new(500.0, 440.0, 0.0), host);
        self.startup_thread_state = 1;
        let _ = self.thread_start(host);
        0
    }

    /// `SupervisorRegisterChain`: register Update/Added/Deleted/DrawFps/
    /// DrawMain/DrawLoading callbacks in the chain.
    pub fn register_chain(&mut self, host: &mut dyn SupervisorHost) {
        self.wanted_state = 0;
        self.cur_state = -1;
        self.calc_count = 0;
        host.register_chain_element("Supervisor::OnUpdate", false, 0);
        host.register_chain_element("SupervisorDrawFps", true, 31);
        host.register_chain_element("SupervisorDrawMain", true, 0);
        host.register_chain_element("SupervisorDrawLoading", true, 2);
        host.log("register supervisor chain");
    }
}

impl Supervisor {
    /// `SupervisorDeletedCallback`: release version data, runtime pointers,
    /// render resources, sound queues, MIDI, input, archive and timer state.
    pub fn deleted_callback(&mut self, host: &mut dyn SupervisorHost) -> i32 {
        self.thread_close(host);
        self.version_data = None;
        host.release_game_side_runtimes();
        self.network_message_vm = None;
        self.network_message_vm_present = false;
        host.release_vertex_buffer();
        host.release_anm(0);
        host.release_anm(2);
        host.anm_release_surface(8);
        host.ascii_cut_chain();
        host.sound_queue(4, 0, "dummy");
        if self.config.music_mode == 2 && self.midi_output_present {
            host.midi_play_file(30);
        }
        host.release_replay_manager();
        host.release_text_buffer();
        host.release_dinput();
        self.keyboard_present = false;
        self.controllers = [None; 2];
        self.dinput_interface_present = false;
        host.release_archive();
        if self.dummy_midi_timer_present {
            host.stop_and_delete_dummy_midi_timer();
            self.dummy_midi_timer_present = false;
        }
        host.save_title_score_data();
        host.release_etama_anm();
        host.release_subsystem_c();
        0
    }

    /// `Supervisor::OnUpdate`: network service polling, frame reset, loading
    /// VMs, state-transition table, version cadence and effect counter.
    #[allow(clippy::collapsible_match)]
    pub fn on_update(
        &mut self,
        host: &mut dyn SupervisorHost,
        rng: &mut Rng,
    ) -> i32 {
        self.network_busy = 0;
        if self.network.active == 0 {
            self.reset_supervisor_service_channels(host);
        } else if !self.subthread_is_running() {
            loop {
                match self.update_network_service(host, rng) {
                    NETWORK_SERVICE_RETRY_FRAME => {}
                    NETWORK_SERVICE_WAIT => return 3,
                    NETWORK_SERVICE_RESET => {
                        self.network.reset_session();
                        self.network_mark_inactive();
                        self.network.connection_state = 0;
                        self.cur_state = 1;
                        break;
                    }
                    NETWORK_SERVICE_STOP => {
                        self.network.reset_session();
                        return 4;
                    }
                    _ => break,
                }
            }
        }
        if (self.flags_low_byte() >> 7 & 1) != 0 && !self.subthread_is_running() {
            return 4;
        }
        self.frame_state = 0xff;
        host.anm_reset_for_supervisor_frame();
        for camera in &mut self.cameras {
            camera.screen_shake_offset = [0.0, 0.0];
        }
        host.anm_execute_script_array(&mut self.loading_vms, rng);
        if host.anm_service_preloaded_anims() != 0 {
            return 4;
        }
        if self.startup_thread_state != 0 {
            if self.startup_thread_state == 2 {
                return 4;
            }
            if self.subthread_active != 0 {
                return 1;
            }
            self.startup_thread_state = 0;
        }
        host.sound_update_fades();
        if self.wanted_state != self.cur_state {
            self.wanted_state2 = self.wanted_state;
            let mut goto_title = false;
            match self.wanted_state {
                SUPERVISOR_STATE_INIT => goto_title = true,
                SUPERVISOR_STATE_MAIN_MENU => match self.cur_state {
                    SUPERVISOR_STATE_EXIT => return 4,
                    SUPERVISOR_STATE_GAME_MANAGER => {
                        if host.register_game_manager_setup() != 0 {
                            return 4;
                        }
                    }
                    SUPERVISOR_STATE_RESTART_APP => return 5,
                    SUPERVISOR_STATE_MAIN_MENU_RELOAD => {
                        self.cur_state = SUPERVISOR_STATE_MAIN_MENU;
                        host.discard_d3d_resources();
                        if host.register_title_screen(1) != 0 {
                            return 4;
                        }
                    }
                    SUPERVISOR_STATE_ENDING => {
                        if host.register_ending() != 0 {
                            return 4;
                        }
                    }
                    _ => {}
                },
                SUPERVISOR_STATE_RETURN_TO_TITLE_5
                | SUPERVISOR_STATE_MAIN_MENU_RELOAD
                | SUPERVISOR_STATE_RETURN_TO_TITLE_8 => match self.cur_state {
                    SUPERVISOR_STATE_EXIT => return 4,
                    SUPERVISOR_STATE_MAIN_MENU => {
                        self.cur_state = SUPERVISOR_STATE_INIT;
                        goto_title = true;
                    }
                    _ => {}
                },
                SUPERVISOR_STATE_GAME_MANAGER => match self.cur_state {
                    SUPERVISOR_STATE_EXIT => return 4,
                    SUPERVISOR_STATE_MAIN_MENU => {
                        host.cut_game_manager_chain();
                        self.cur_state = SUPERVISOR_STATE_INIT;
                        goto_title = true;
                    }
                    SUPERVISOR_STATE_MAIN_MENU_RELOAD => {
                        host.cut_game_manager_chain();
                        self.cur_state = SUPERVISOR_STATE_MAIN_MENU;
                        host.discard_d3d_resources();
                        if host.register_title_screen(1) != 0 {
                            return 4;
                        }
                    }
                    SUPERVISOR_STATE_GAME_STAGE_TRANSITION_10
                    | SUPERVISOR_STATE_GAME_STAGE_TRANSITION_13 => {
                        host.cut_game_manager_chain();
                        if host.register_game_manager_setup() != 0 {
                            return 4;
                        }
                        self.cur_state = SUPERVISOR_STATE_GAME_MANAGER;
                    }
                    SUPERVISOR_STATE_GAME_STAGE_TRANSITION_11 => {
                        self.value59c = 1;
                        host.cut_game_manager_chain();
                        if host.register_game_manager_setup() != 0 {
                            return 4;
                        }
                        self.cur_state = SUPERVISOR_STATE_GAME_MANAGER;
                    }
                    SUPERVISOR_STATE_GAME_STAGE_TRANSITION_12 => {
                        self.cur_state = SUPERVISOR_STATE_GAME_MANAGER_REINIT;
                        host.cut_game_manager_chain();
                        if host.register_game_manager_setup() != 0 {
                            return 4;
                        }
                        self.cur_state = SUPERVISOR_STATE_GAME_MANAGER;
                    }
                    SUPERVISOR_STATE_GAME_MANAGER_REINIT => {
                        host.cut_game_manager_chain();
                        if host.register_game_manager_setup() != 0 {
                            return 4;
                        }
                        self.cur_state = SUPERVISOR_STATE_GAME_MANAGER;
                    }
                    SUPERVISOR_STATE_GAME_TO_MAIN_MENU_RELOAD => {
                        host.cut_game_manager_chain();
                        self.cur_state = SUPERVISOR_STATE_INIT;
                        self.cur_state = SUPERVISOR_STATE_MAIN_MENU;
                        host.discard_d3d_resources();
                        if host.register_title_screen(1) != 0 {
                            return 4;
                        }
                    }
                    SUPERVISOR_STATE_ENDING => {
                        host.cut_game_manager_chain();
                        if host.register_ending() != 0 {
                            return 4;
                        }
                    }
                    _ => {}
                },
                SUPERVISOR_STATE_ENDING => match self.cur_state {
                    SUPERVISOR_STATE_EXIT => return 4,
                    SUPERVISOR_STATE_MAIN_MENU => {
                        self.cur_state = SUPERVISOR_STATE_INIT;
                        goto_title = true;
                    }
                    SUPERVISOR_STATE_MAIN_MENU_RELOAD => {
                        self.cur_state = SUPERVISOR_STATE_MAIN_MENU;
                        host.discard_d3d_resources();
                        if host.register_title_screen(1) != 0 {
                            return 4;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
            if goto_title {
                self.cur_state = SUPERVISOR_STATE_MAIN_MENU;
                host.discard_d3d_resources();
                if host.register_title_screen(0) != 0 {
                    return 4;
                }
            }
        }
        self.wanted_state = self.cur_state;
        self.calc_count = self.calc_count.wrapping_add(1);
        if self.calc_count % 4000 == 3999
            && self.check_version("0150a", self.exe_size, self.exe_checksum) != 0
        {
            return 4;
        }
        if self.screen_effect_counter != 0 {
            self.screen_effect_counter = self.screen_effect_counter.wrapping_sub(1);
            host.decrement_screen_effect_counter();
        }
        1
    }

    fn return_frame_result(&mut self, result: i32) -> i32 {
        self.leave_critical_section_wrapper(4);
        result
    }

    fn return_network_state(
        &mut self,
        host: &mut dyn SupervisorHost,
        state: i32,
    ) -> i32 {
        self.leave_critical_section_wrapper(4);
        if (host.controller_input(2) & 2) != 0 {
            return NETWORK_SERVICE_RESET;
        }
        if (self.flags_low_byte() & 0x80) == 0 || self.subthread_is_running() {
            return state;
        }
        NETWORK_SERVICE_STOP
    }

    /// `Supervisor::UpdateNetworkService` (0x430AA0): host/join session
    /// phases, handshake and frame packet emission, prediction/prefill,
    /// queue sync timeout and PopFrame publication.
    pub fn update_network_service(
        &mut self,
        host: &mut dyn SupervisorHost,
        rng: &mut Rng,
    ) -> i32 {
        let mut frame_result = NETWORK_SERVICE_FRAME_READY;
        self.enter_critical_section_wrapper(4);

        let mut host_session = false;
        if self.network.connection_state == NETWORK_SESSION_IDLE {
            if self.network.join_mode != 0 {
                self.network.local_side = 1;
                self.network.create_device_address();
                self.network.create_host_address();
                self.network.connect_session();
                self.network_connect_start_time = host.now_ms();
                self.network.connection_state = NETWORK_SESSION_SEARCHING;
                self.network_busy = 1;
                self.draw_network_message(host, NETWORK_SEARCHING_MESSAGE);
            } else {
                host_session = true;
            }
        }
        if !host_session && self.network.connection_state == NETWORK_SESSION_SEARCHING {
            let now = host.now_ms();
            self.network_busy = 1;
            if now < self.network_connect_start_time {
                self.network_connect_start_time = now;
            }
            let jitter = u32_mod(&mut rng_u32(rng), NETWORK_PEER_JITTER_MS);
            let elapsed = now.wrapping_sub(self.network_connect_start_time);
            if elapsed < jitter.wrapping_add(NETWORK_JOIN_RETRY_MS)
                || self.network.join_mode == 1
            {
                return self.return_network_state(host, NETWORK_SERVICE_WAIT);
            }
            self.network.reset_session();
            host_session = true;
        }
        if host_session {
            host.sleep_ms(NETWORK_HOST_POLL_MS);
            self.network.local_side = 0;
            self.network.create_device_address();
            self.network.host_session();
            self.draw_network_message(host, NETWORK_WAITING_MESSAGE);
            self.network.connection_state = NETWORK_SESSION_HOST_WAIT;
            self.network_timing.connection_time = host.now_ms();
        }
        if self.network.connection_state == NETWORK_SESSION_HOST_WAIT
            || self.network.connection_state == NETWORK_SESSION_PEER_READY
        {
            if self.network.get_remote_peer_id() == 0 {
                if self.network_timing.frame_counter != 0 {
                    return self.return_network_state(host, NETWORK_SERVICE_RESET);
                }
                self.network_busy = 1;
                let now = host.now_ms();
                if now < self.network_timing.connection_time {
                    self.network_timing.connection_time = now;
                }
                let jitter = u32_mod(&mut rng_u32(rng), NETWORK_PEER_JITTER_MS);
                let elapsed = now.wrapping_sub(self.network_timing.connection_time);
                if elapsed > jitter.wrapping_add(NETWORK_PEER_RETRY_MS) {
                    self.network.reset_session();
                    self.network.connection_state = NETWORK_SESSION_IDLE;
                    self.network_timing.connection_time = host.now_ms();
                }
                return self.return_network_state(host, NETWORK_SERVICE_WAIT);
            }
            self.network_busy = 0;
            self.network_timing.connection_time = host.now_ms();
        }

        if self.network_timing.frame_mode == NETWORK_FRAME_PREPARING
            || self.network_timing.frame_mode == NETWORK_FRAME_PREDICTING
        {
            let frame = self.network_timing.frame_counter.cast_unsigned();
            let sync_rate = i32::from(self.network.sync_rate.max(1));
            let divisor = NETWORK_FRAMES_PER_SECOND / sync_rate;
            if frame != 0
                && divisor != 0
                && !frame.is_multiple_of(divisor.cast_unsigned())
            {
                let first_seed = rng.get_seed() as i16;
                let local_side = self.network.local_side;
                let frame_i = self.network_timing.frame_counter;
                self.insert_predicted_frame(local_side, frame_i, first_seed);
                let predicted_seed = rng.get_seed() as i16;
                let opponent = 1 - self.network.local_side;
                let current_frame = self.network_timing.frame_counter;
                self.insert_predicted_frame(opponent, current_frame, predicted_seed);
                self.network_timing.frame_counter =
                    self.network_timing.frame_counter.wrapping_add(1);
            } else {
                if self.network_timing.frame_mode == NETWORK_FRAME_PREPARING {
                    if self.network.initial_frames_queued == 0 {
                        if self.network.local_side == 0 && divisor - 1 > 0 {
                            let mut queued = NETWORK_PREFILL_START_FRAME;
                            loop {
                                let seed0 = rng.get_seed() as i16;
                                self.insert_received_frame(0, queued, 0, seed0);
                                let seed1 = rng.get_seed() as i16;
                                self.insert_received_frame(1, queued, 0, seed1);
                                queued += 1;
                                let next = (queued as u32)
                                    .wrapping_add(NETWORK_PREFILL_FRAME_OFFSET as u32);
                                if next as i32 >= divisor - 1 {
                                    break;
                                }
                            }
                        }
                        self.network.packet_ready = 0;
                        let packet = NetworkHandshakePacket {
                            packet_type: 2,
                            side: self.network.local_side as i8,
                            seed: rng.get_seed(),
                            sync_rate: self.network.sync_rate,
                            unknown05: [0; 3],
                            sync_value: self.network.sync_value.cast_unsigned(),
                        };
                        let bytes = packet.to_bytes();
                        self.network.send_packet(&bytes);
                        if self.network.sync_value != 0 {
                            let mut hs = 0u16;
                            let mut hp = 0u32;
                            let current0 = host.replay_current_input(0);
                            self.pop_frame(0, current0, &mut hs, &mut hp);
                            let current1 = host.replay_current_input(1);
                            self.pop_frame(1, current1, &mut hs, &mut hp);
                        }
                        self.network.initial_frames_queued = 1;
                    }
                    if self.network.packet_ready == 0 {
                        frame_result = NETWORK_SERVICE_RETRY_FRAME;
                        return self.return_frame_result(frame_result);
                    }
                    let input = host.controller_input(self.network.local_side.max(0) as usize);
                    self.network_frame_packet.input = input;
                    self.network_timing.frame_counter =
                        self.network_timing.frame_counter.wrapping_add(1);
                    self.network_timing.frame_start_time = host.now_ms();
                }
                self.network_timing.last_frame_time = host.now_ms();
                self.network.packet_ready = 0;
                let packet_side = self.network.local_side as i8;
                let sync_rate = i32::from(self.network.sync_rate.max(1));
                let divisor = NETWORK_FRAMES_PER_SECOND / sync_rate;
                let frame = divisor - 1 + self.network_timing.frame_counter;
                let seed = rng.get_seed();
                let input = self.network_frame_packet.input;
                let checksum = (i32::from(packet_side) as u32)
                    .wrapping_add(frame.cast_unsigned())
                    .wrapping_add(u32::from(seed))
                    .wrapping_add(u32::from(input)) as u16;
                self.network_frame_packet = NetworkFramePacket {
                    packet_type: 0,
                    side: packet_side,
                    seed,
                    frame,
                    input,
                    checksum,
                };
                let bytes = self.network_frame_packet.to_bytes();
                self.network.send_packet(&bytes);
                self.network_timing.frame_mode = NETWORK_FRAME_AWAITING_PACKET;
                let local_side = self.network.local_side;
                self.insert_received_frame(local_side, frame, input, seed as i16);
            }
        }

        let opponent = 1 - self.network.local_side;
        if !self.are_frame_queues_synchronized(opponent) {
            let now = host.now_ms();
            self.network_timing.wait_time = now;
            if now < self.network_timing.frame_start_time {
                self.network_timing.frame_start_time = now;
            }
            let elapsed = now.wrapping_sub(self.network_timing.frame_start_time);
            if elapsed <= NETWORK_FRAME_WAIT_MS {
                frame_result = NETWORK_SERVICE_RETRY_FRAME;
                return self.return_frame_result(frame_result);
            }
            if elapsed > NETWORK_DISCONNECT_TIMEOUT_MS {
                return self.return_network_state(host, NETWORK_SERVICE_RESET);
            }
            self.network_busy = 1;
            self.draw_network_message(host, NETWORK_DISCONNECTED_MESSAGE);
            return self.return_network_state(host, NETWORK_SERVICE_WAIT);
        }

        self.network_timing.confirmed_frame = self.network_timing.frame_counter;
        self.network_timing.frame_mode = NETWORK_FRAME_PREPARING;
        let mut seeds = [0u16; 2];
        let mut predicted = 0u32;
        let current0 = host.replay_current_input(0);
        let input0 = self.pop_frame(0, current0, &mut seeds[0], &mut predicted);
        let current1 = host.replay_current_input(1);
        let input1 = self.pop_frame(1, current1, &mut seeds[1], &mut predicted);
        host.apply_network_input(0, input0);
        host.apply_network_input(1, input1);
        host.apply_network_input(2, input0 | input1);
        self.return_frame_result(frame_result)
    }

    fn draw_network_message(&mut self, host: &mut dyn SupervisorHost, text: &str) {
        self.network_message_text.clear();
        self.network_message_text.push_str(text);
        host.draw_network_message(text);
    }
}

fn rng_u32(rng: &mut Rng) -> u32 {
    rng.next_u32()
}

fn u32_mod(value: &mut u32, maximum: u32) -> u32 {
    *value = if maximum == 0 { 0 } else { *value % maximum };
    *value
}

/// `SupervisorNetworkMessageThunk`: route one event to the state handler.
pub fn supervisor_network_message_thunk(
    state: &mut SupervisorNetworkState,
    host: &mut crate::core::network::NetworkHost,
    event: &crate::core::network::NetworkEvent,
) -> i32 {
    state.handle_message(event, host)
}

/// Translate a persisted `GameConfig` into the active controller mapping
/// copy (six serialized bindings).
pub fn controller_binding_set(config: &GameConfig) -> ControllerBindingSet {
    ControllerBindingSet {
        primary: [config.bindings[0], config.bindings[1], config.bindings[2]],
        secondary: [config.bindings[3], config.bindings[4], config.bindings[5]],
    }
}

/// Replay input key-code view of the controller mapping (`g_ControllerMapping`
/// overlays `g_ReplayInputStates[0].keyCodes58`).
pub fn apply_mapping_to_replay_input(
    state: &mut ReplayInputState,
    config: &GameConfig,
) {
    for (slot, binding) in state
        .key_codes58
        .chunks_mut(9)
        .zip(config.bindings.iter())
        .take(3)
    {
        for (dst, word) in slot.iter_mut().zip(binding.words.iter()) {
            *dst = *word as i16;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::network::NetworkEvent;

    #[derive(Default)]
    struct MockHost {
        logs: Vec<String>,
        fatals: Vec<String>,
        time: u32,
        sleep_calls: Vec<u32>,
        files: Vec<(String, Vec<u8>)>,
        written: Vec<(String, Vec<u8>)>,
        writes_fail: bool,
        prefix_files: Vec<(String, Vec<u8>)>,
        midi_commands: Vec<String>,
        sound_commands: Vec<(i32, i32, String)>,
        midi_present: bool,
        bgm_base_offset: u32,
        bgm_started: Option<String>,
        current_bgm: Option<String>,
        game_flags: u32,
        replay_neutral: bool,
        view_matrices: Vec<Mat4>,
        projection_matrices: Vec<Mat4>,
        d3d_viewports: Vec<Viewport>,
        render_states: Vec<(i32, i32)>,
        shakes: Vec<[f32; 2]>,
        flush_count: usize,
        reset_supervisor_frames: usize,
        service_preloaded: i32,
        title_registrations: Vec<i32>,
        title_fail: bool,
        discard_calls: usize,
        cut_calls: usize,
        setup_registrations: usize,
        ending_registrations: usize,
        playing_vms: Vec<AnmVm>,
        draw_calls: Vec<String>,
        loading_vm_draws: usize,
        network_vm_draws: usize,
        applied_inputs: Vec<(usize, u16)>,
        controller_inputs: [u16; 3],
        replay_current: [u16; 3],
        now_values: Vec<u32>,
        now_index: usize,
        d3d_create: bool,
        dinput_create: bool,
        dinput_kb_create: bool,
        dinput_kb_format: bool,
        dinput_kb_coop: bool,
        dinput_devices: Vec<DInputDeviceInstance>,
        dinput_creations: Vec<u32>,
        dinput_objects: Vec<Vec<DInputObjectInstance>>,
        set_ranges: Vec<(usize, u32, i32, i32)>,
        range_fail_slot: Option<usize>,
        exec_loading_idx: Vec<usize>,
        queue_captures: Vec<[i32; 9]>,
        screen_effects: Vec<(i32, i32, i32, i32, i32, i32, i32)>,
        screen_effect_releases: usize,
        loading_alpha: Vec<i32>,
        ascii_scale: Vec<(f32, f32)>,
        fps_texts: Vec<String>,
        fps_probe_times: Vec<u32>,
        fps_probe_index: usize,
        qpc_values: Vec<u32>,
        qpc_index: usize,
        fps_probe_frames: usize,
        subthread_waits: usize,
        subthread_wait_failures: usize,
        snapshot_files: Vec<(String, Vec<u8>)>,
        released_anm_slots: Vec<usize>,
        released_surfaces: Vec<usize>,
        exe_bytes: Option<Vec<u8>>,
        archive_loaded: bool,
        preload_text: bool,
        load_loading: bool,
        chain_elements: Vec<(String, bool, i32)>,
        replay_released: usize,
        ascii_cut: usize,
        save_score: usize,
        release_subsystem: usize,
        release_side_runtimes: usize,
        release_text_buffers: usize,
        release_etama: usize,
        release_archive: usize,
        release_dinput_releases: usize,
        dummy_timer_created: bool,
        dummy_timer_started: usize,
        dummy_timer_stopped: usize,
        spawn_ok: bool,
        create_surface: bool,
        score_init: usize,
        gm_reset: usize,
        side_chars: (i32, i32),
        ascii_initialized: usize,
        etama_preloaded: usize,
        front_preloaded: usize,
        volume_set: Option<(i8, i8, i32)>,
        network_message_vm_sprite: Option<usize>,
        middleware_names: Vec<String>,
        surface_loads: Vec<(usize, String)>,
        midi_play_file_calls: Vec<i32>,
    }

    impl MockHost {
        fn new() -> Self {
            Self {
                d3d_create: true,
                dinput_create: true,
                dinput_kb_create: true,
                dinput_kb_format: true,
                dinput_kb_coop: true,
                spawn_ok: true,
                dummy_timer_created: true,
                archive_loaded: true,
                create_surface: true,
                preload_text: true,
                load_loading: true,
                ..Default::default()
            }
        }
        fn add_file(&mut self, path: &str, bytes: &[u8]) {
            self.files.push((path.to_owned(), bytes.to_vec()));
        }
        fn add_prefix(&mut self, path: &str, bytes: &[u8]) {
            self.prefix_files.push((path.to_owned(), bytes.to_vec()));
        }
    }

    impl SupervisorHost for MockHost {
        fn log(&mut self, message: &str) {
            self.logs.push(message.to_owned());
        }
        fn fatal(&mut self, message: &str) {
            self.fatals.push(message.to_owned());
        }
        fn now_ms(&mut self) -> u32 {
            if self.now_values.is_empty() {
                return self.time;
            }
            let value = self
                .now_values
                .get(self.now_index)
                .copied()
                .unwrap_or(self.time);
            self.now_index += 1;
            self.time = value;
            value
        }
        fn sleep_ms(&mut self, ms: u32) {
            self.sleep_calls.push(ms);
        }
        fn read_file(&mut self, path: &str) -> Option<Vec<u8>> {
            self.files
                .iter()
                .find(|(p, _)| p == path)
                .map(|(_, b)| b.clone())
        }
        fn read_prefix(&mut self, path: &str, len: usize) -> Option<Vec<u8>> {
            self.prefix_files
                .iter()
                .find(|(p, _)| p == path)
                .map(|(_, b)| b[..b.len().min(len)].to_vec())
        }
        fn write_file(&mut self, path: &str, data: &[u8]) -> i32 {
            if self.writes_fail {
                return -1;
            }
            self.written.push((path.to_owned(), data.to_vec()));
            0
        }
        fn apply_controller_mapping(&mut self, bindings: &[ControllerBinding; 6]) {
            self.middleware_names.push(format!("{bindings:?}"));
        }
        fn midi_play_track(&mut self, id: i32) {
            self.midi_commands.push(format!("play_track:{id}"));
        }
        fn midi_play_path(&mut self, path: &str) {
            self.midi_commands.push(format!("play_path:{path}"));
        }
        fn midi_load_file(&mut self, id: i32, path: &str) {
            self.midi_commands.push(format!("load:{id}:{path}"));
        }
        fn midi_play(&mut self) {
            self.midi_commands.push("play".into());
        }
        fn midi_release_file(&mut self, id: i32) {
            self.midi_commands.push(format!("release:{id}"));
        }
        fn midi_stop(&mut self) {
            self.midi_commands.push("stop".into());
        }
        fn midi_set_fade_out(&mut self, ms: u32) {
            self.midi_commands.push(format!("fade:{ms}"));
        }
        fn midi_play_file(&mut self, id: i32) {
            self.midi_play_file_calls.push(id);
        }
        fn ensure_midi_output(&mut self) -> bool {
            self.midi_present
        }
        fn sound_queue(&mut self, cmd: i32, arg: i32, text: &str) {
            self.sound_commands.push((cmd, arg, text.to_owned()));
        }
        fn sound_init_buffers(&mut self) {
            self.draw_calls.push("init_buffers".into());
        }
        fn sound_load_fmt(&mut self, _path: &str) -> bool {
            true
        }
        fn sound_set_volumes(&mut self, bgm: i8, sfx: i8, attenuation: i32) {
            self.volume_set = Some((bgm, sfx, attenuation));
        }
        fn sound_bgm_base_offset(&mut self) -> u32 {
            self.bgm_base_offset
        }
        fn sound_start_bgm(&mut self, file: &str) {
            self.bgm_started = Some(file.to_owned());
        }
        fn sound_set_current_bgm_file(&mut self, file: &str) {
            self.current_bgm = Some(file.to_owned());
        }
        fn sound_update_fades(&mut self) {
            self.draw_calls.push("update_fades".into());
        }
        fn game_replay_neutral(&self) -> bool {
            self.replay_neutral
        }
        fn game_flags(&self) -> u32 {
            self.game_flags
        }
        fn reset_game_manager_for_supervisor_added(&mut self) {
            self.gm_reset += 1;
        }
        fn set_game_side_characters(&mut self, side0: i32, side1: i32) {
            self.side_chars = (side0, side1);
        }
        fn cut_game_manager_chain(&mut self) {
            self.cut_calls += 1;
        }
        fn register_game_manager_setup(&mut self) -> i32 {
            self.setup_registrations += 1;
            0
        }
        fn release_game_side_runtimes(&mut self) {
            self.release_side_runtimes += 1;
        }
        fn flush_vertex_buffer(&mut self) {
            self.flush_count += 1;
        }
        fn set_view_transform(&mut self, matrix: Mat4) {
            self.view_matrices.push(matrix);
        }
        fn set_projection_transform(&mut self, matrix: Mat4) {
            self.projection_matrices.push(matrix);
        }
        fn set_d3d_viewport(&mut self, viewport: Viewport) {
            self.d3d_viewports.push(viewport);
        }
        fn set_render_state(&mut self, state: i32, value: i32) -> i32 {
            self.render_states.push((state, value));
            0
        }
        fn set_frame_shake(&mut self, offset: [f32; 2]) {
            self.shakes.push(offset);
        }
        fn anm_reset_for_supervisor_frame(&mut self) {
            self.reset_supervisor_frames += 1;
        }
        fn anm_execute_script_array(&mut self, _vms: &mut [AnmVm], _rng: &mut Rng) {
            self.playing_vms.push(AnmVm::default());
        }
        fn anm_service_preloaded_anims(&mut self) -> i32 {
            self.service_preloaded
        }
        fn anm_reset_draw_state(&mut self) {
            self.draw_calls.push("reset_draw_state".into());
        }
        fn anm_has_surface(&self, _slot: usize) -> bool {
            self.create_surface
        }
        fn anm_release_surface(&mut self, slot: usize) {
            self.released_surfaces.push(slot);
        }
        fn anm_copy_surface_to_backbuffer(
            &mut self,
            slot: usize,
            x: i32,
            y: i32,
            left: i32,
            top: i32,
        ) {
            self.draw_calls
                .push(format!("copy:{slot}:{x}:{y}:{left}:{top}"));
        }
        fn loading_anm_execute_idx(&mut self, _vm: &mut AnmVm, index: usize) {
            self.exec_loading_idx.push(index);
        }
        fn queue_capture_request(
            &mut self,
            surface: usize,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            other_x: i32,
            other_y: i32,
            other_w: i32,
            other_h: i32,
        ) {
            self.queue_captures
                .push([surface as i32, x, y, width, height, other_x, other_y, other_w, other_h]);
        }
        fn draw_loading_vm(&mut self, _index: usize, _vm: &AnmVm) {
            self.loading_vm_draws += 1;
        }
        fn draw_network_vm(&mut self, _vm: &AnmVm) {
            self.network_vm_draws += 1;
        }
        fn set_network_vm_sprite(&mut self, _vm: &mut AnmVm, sprite: usize) {
            self.network_message_vm_sprite = Some(sprite);
        }
        fn ascii_set_scale(&mut self, x: f32, y: f32) {
            self.ascii_scale.push((x, y));
        }
        fn ascii_set_alpha(&mut self, alpha: i32) {
            self.loading_alpha.push(alpha);
        }
        fn ascii_add_format_text(&mut self, _position: [f32; 3], text: &str) {
            self.draw_calls.push(format!("text:{text}"));
        }
        fn ascii_draw_strings(&mut self) {
            self.draw_calls.push("draw_strings".into());
        }
        fn ascii_reset_strings(&mut self) {
            self.draw_calls.push("reset_strings".into());
        }
        fn ascii_add_fps_string(&mut self, _position: [f32; 3], text: &str) {
            self.fps_texts.push(text.to_owned());
        }
        fn start_screen_effect(
            &mut self,
            kind: i32,
            duration: i32,
            p0: i32,
            p1: i32,
            p2: i32,
            p3: i32,
            p4: i32,
        ) {
            self.screen_effects.push((kind, duration, p0, p1, p2, p3, p4));
        }
        fn release_screen_effect(&mut self) {
            self.screen_effect_releases += 1;
        }
        fn discard_d3d_resources(&mut self) {
            self.discard_calls += 1;
        }
        fn create_text_buffer(&mut self) {
            self.draw_calls.push("create_text_buffer".into());
        }
        fn release_text_buffer(&mut self) {
            self.release_text_buffers += 1;
        }
        fn setup_vertex_buffer(&mut self) {
            self.draw_calls.push("setup_vertex_buffer".into());
        }
        fn release_vertex_buffer(&mut self) {
            self.released_anm_slots.push(999);
        }
        fn release_anm(&mut self, slot: usize) {
            self.released_anm_slots.push(slot);
        }
        fn ascii_cut_chain(&mut self) {
            self.ascii_cut += 1;
        }
        fn release_etama_anm(&mut self) {
            self.release_etama += 1;
        }
        fn register_title_screen(&mut self, mode: i32) -> i32 {
            self.title_registrations.push(mode);
            i32::from(self.title_fail)
        }
        fn register_ending(&mut self) -> i32 {
            self.ending_registrations += 1;
            0
        }
        fn register_ascii_manager_startup(&mut self) -> i32 {
            self.ascii_initialized += 1;
            0
        }
        fn preload_etama_startup(&mut self) -> i32 {
            self.etama_preloaded += 1;
            0
        }
        fn preload_front_startup(&mut self) -> i32 {
            self.front_preloaded += 1;
            0
        }
        fn preload_text_anm(&mut self) -> bool {
            self.preload_text
        }
        fn load_nowloading_anm(&mut self) -> bool {
            self.load_loading
        }
        fn register_chain_element(&mut self, callback: &str, draw: bool, priority: i32) {
            self.chain_elements
                .push((callback.to_owned(), draw, priority));
        }
        fn release_replay_manager(&mut self) {
            self.replay_released += 1;
        }
        fn initialize_score_data_startup(&mut self) {
            self.score_init += 1;
        }
        fn save_title_score_data(&mut self) {
            self.save_score += 1;
        }
        fn release_subsystem_c(&mut self) {
            self.release_subsystem += 1;
        }
        fn draw_network_message(&mut self, text: &str) {
            self.draw_calls.push(format!("network_message:{text}"));
        }
        fn apply_network_input(&mut self, side: usize, input: u16) {
            self.applied_inputs.push((side, input));
            if let Some(slot) = self.replay_current.get_mut(side) {
                *slot = input;
            }
        }
        fn controller_input(&mut self, side: usize) -> u16 {
            self.controller_inputs.get(side).copied().unwrap_or(0)
        }
        fn replay_current_input(&mut self, side: usize) -> u16 {
            self.replay_current.get(side).copied().unwrap_or(0)
        }
        fn sample_service_input(&mut self, _side: usize) {
            self.draw_calls.push("sample".into());
        }
        fn load_surface(&mut self, slot: usize, name: &str) {
            self.surface_loads.push((slot, name.to_owned()));
        }
        fn load_dat_archive(&mut self, _path: &str) -> bool {
            self.archive_loaded
        }
        fn release_archive(&mut self) {
            self.release_archive += 1;
        }
        fn save_snapshot_file(&mut self, path: &str, bmp: &[u8]) -> bool {
            self.snapshot_files.push((path.to_owned(), bmp.to_vec()));
            true
        }
        fn executable_file_bytes(&mut self, _basename: &str) -> Option<Vec<u8>> {
            self.exe_bytes.clone()
        }
        fn create_d3d_interface(&mut self) -> bool {
            self.d3d_create
        }
        fn setup_d3d_present_and_device(&mut self) {}
        fn dinput_create(&mut self) -> bool {
            self.dinput_create
        }
        fn dinput_create_keyboard(&mut self) -> bool {
            self.dinput_kb_create
        }
        fn dinput_keyboard_set_data_format(&mut self) -> bool {
            self.dinput_kb_format
        }
        fn dinput_keyboard_set_cooperative_level(&mut self) -> bool {
            self.dinput_kb_coop
        }
        fn dinput_keyboard_acquire(&mut self) {}
        fn dinput_enum_controllers(&mut self) -> Vec<DInputDeviceInstance> {
            self.dinput_devices.clone()
        }
        fn dinput_create_controller(&mut self, guid: u32) -> Option<u32> {
            self.dinput_creations.push(guid);
            Some(guid + 100)
        }
        fn dinput_controller_set_format(&mut self, _slot: usize) -> bool {
            true
        }
        fn dinput_controller_set_cooperative(&mut self, _slot: usize) -> bool {
            true
        }
        fn dinput_controller_get_caps(&mut self, _slot: usize) -> DInputDeviceCaps {
            DInputDeviceCaps::default()
        }
        fn dinput_controller_enum_objects(&mut self, slot: usize) -> Vec<DInputObjectInstance> {
            self.dinput_objects
                .get(slot)
                .cloned()
                .unwrap_or_default()
        }
        fn dinput_controller_set_axis_range(
            &mut self,
            slot: usize,
            object_type: u32,
            min: i32,
            max: i32,
        ) -> bool {
            self.set_ranges.push((slot, object_type, min, max));
            self.range_fail_slot != Some(slot)
        }
        fn release_dinput(&mut self) {
            self.release_dinput_releases += 1;
        }
        fn check_fps_probe_frame(&mut self) {
            self.fps_probe_frames += 1;
        }
        fn check_fps_now_ms(&mut self) -> u32 {
            let value = self
                .fps_probe_times
                .get(self.fps_probe_index)
                .copied()
                .unwrap_or(self.time);
            self.fps_probe_index += 1;
            value
        }
        fn query_fps_counter(&mut self) -> u32 {
            let value = self
                .qpc_values
                .get(self.qpc_index)
                .copied()
                .unwrap_or(0);
            self.qpc_index += 1;
            value
        }
        fn spawn_subthread(&mut self) -> bool {
            self.spawn_ok
        }
        fn wait_subthread(&mut self) -> bool {
            self.subthread_waits += 1;
            if self.subthread_wait_failures > 0 {
                self.subthread_wait_failures -= 1;
                false
            } else {
                true
            }
        }
        fn close_subthread_handle(&mut self) {}
        fn create_dummy_midi_timer(&mut self) -> bool {
            self.dummy_timer_created
        }
        fn start_dummy_midi_timer(&mut self) {
            self.dummy_timer_started += 1;
        }
        fn stop_and_delete_dummy_midi_timer(&mut self) {
            self.dummy_timer_stopped += 1;
        }
    }

    fn init_config(sup: &mut Supervisor) {
        sup.config = GameConfig::initialize();
    }

    #[test]
    fn constructor_config_queries_effects_and_critical_sections() {
        let mut sup = Supervisor::new();
        assert_eq!(sup.volatile_flags, 0x140);
        assert_eq!(sup.is_fog_disabled(), 0);
        assert_eq!(sup.is_speedhack_detected(), 0);
        sup.volatile_flags |= 1 << 3;
        assert_eq!(sup.is_speedhack_detected(), 1);

        sup.config = GameConfig::initialize();
        sup.config.options = 0b111_1111;
        assert_eq!(sup.is_16_bit_textures_forced(), 1);
        assert_eq!(sup.is_reference_rasterizer_forced(), 1);
        assert_eq!(sup.is_fog_disabled(), 1);
        assert_eq!(sup.is_direct_input_disabled(), 1);
        assert_eq!(sup.is_music_preloaded(), 1);
        assert_eq!(sup.is_vsync_disabled(), 1);
        assert_eq!(sup.is_text_background_detection_disabled(), 1);
        sup.config.windowed = 1;
        assert_eq!(sup.is_windowed(), 1);

        sup.recording_fps_warning = 1;
        sup.playback_fps_warning = 1;
        sup.recording_fps_state = [1, 1, 1, 1];
        assert_eq!(sup.clear_recording_fps_warning_state(), 0);
        assert_eq!(sup.recording_fps_warning, 0);
        assert_eq!(sup.recording_fps_state, [0, 0, 0, 0]);
        assert_eq!(sup.playback_fps_warning, 1);

        sup.initialize_critical_sections();
        assert!(sup.critical_sections_initialized.iter().all(|b| *b));
        sup.enter_critical_section_wrapper(4);
        assert_eq!(sup.lock_counts[4], 1);
        sup.leave_critical_section_wrapper(4);
        assert_eq!(sup.lock_counts[4], 0);
        sup.delete_critical_sections();
        assert!(sup.critical_sections_initialized.iter().all(|b| !*b));

        let mut host = MockHost::new();
        sup.fog_state = 0;
        assert_eq!(sup.enable_fog(&mut host), 0);
        assert_eq!(sup.fog_state, 1);
        assert_eq!(host.render_states.last(), Some(&(D3DRS_FOGENABLE, 1)));
        assert_eq!(sup.enable_fog(&mut host), 0);
        assert_eq!(host.render_states.len(), 1);
        assert_eq!(host.flush_count, 2);
        assert_eq!(sup.disable_fog(&mut host), 0);
        assert_eq!(sup.fog_state, 0);
        assert_eq!(host.render_states.last(), Some(&(D3DRS_FOGENABLE, 0)));
        assert_eq!(sup.disable_fog(&mut host), 0);
        sup.set_render_state(&mut host, 9, 2);
        assert_eq!(host.render_states.last(), Some(&(9, 2)));
        assert_eq!(host.flush_count, 5);
    }

    #[test]
    fn timers_play_stats_and_version_checksum() {
        let mut sup = Supervisor::new();
        let mut host = MockHost::new();
        let mut stats = PlayStatsRecord::default();
        host.now_values = vec![0, 3_723_456, 3_723_456, 3_600_000, 1_500];
        assert_eq!(sup.total_play_time, 0);
        // time went from 0 to 3,723,456ms then back? first UpdatePlayTime.
        let mut host2 = MockHost::new();
        host2.now_values = vec![3_723_456, 3_723_456];
        sup.update_play_time(&mut host2, &mut stats);
        assert_eq!(stats.total_ms, [1, 2, 3, 456]);
        sup.update_play_time(&mut host2, &mut stats);
        assert_eq!(stats.total_ms, [1, 2, 3, 456]);
        sup.system_time = 0;
        let mut host3 = MockHost::new();
        host3.now_values = vec![3_600_000, 3_600_000];
        sup.update_game_time(&mut host3, &mut stats);
        assert_eq!(stats.game_ms, [1, 0, 0, 0]);
        sup.update_game_time(&mut host3, &mut stats);
        assert_eq!(stats.game_ms, [1, 0, 0, 0]);
        // Wrapping clock resets systemTime to 0.
        sup.system_time = 100;
        host3.now_index = 0;
        host3.now_values = vec![50, 50];
        sup.update_game_time(&mut host3, &mut stats);
        assert_eq!(stats.game_ms[3], 50);

        // TickTimer fractional and integer branches.
        sup.game_speed = 0.5;
        let (mut current, mut sub) = (0, 0.0f32);
        sup.tick_timer(&mut current, &mut sub);
        assert_eq!((current, sub), (0, 0.5));
        sup.tick_timer(&mut current, &mut sub);
        assert_eq!((current, sub), (1, 1.0));
        sup.game_speed = 1.0;
        let (mut current, mut sub) = (5, 0.0f32);
        sup.tick_timer(&mut current, &mut sub);
        assert_eq!((current, sub), (6, 1.0));

        // Version matching / mismatch / debug.
        let data = b"0150a 1234 -567\n0150b 1 2\n";
        assert_eq!(check_version_data(Some(data), "0150a", 1234, -567), 0);
        assert_eq!(check_version_data(Some(data), "0150a", 1, 2), -1);
        assert_eq!(check_version_data(Some(data), "0150b", 1, 2), 0);
        assert_eq!(check_version_data(Some(data), "debug", 0, 0), 0);
        assert_eq!(check_version_data(None, "0150a", 0, 0), 0);
        assert_eq!(check_version_data(Some(b""), "0150a", 0, 0), -1);
        assert_eq!(check_version_data(Some(b"no newline"), "0150a", 0, 0), -1);
        sup.version_data = Some(data.to_vec());
        assert_eq!(sup.check_version("0150a", 1234, -567), 0);
        // Empty non-NULL version buffer reaches the scan and fails.
        sup.version_data = Some(Vec::new());
        assert_eq!(check_version_data(Some(&[]), "0150a", 0, 0), -1);

        // Executable checksum sums fileSize/4 - 1 signed dwords.
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&10i32.to_le_bytes());
        bytes.extend_from_slice(&(-5i32).to_le_bytes());
        bytes.extend_from_slice(&7i32.to_le_bytes()); // last dword skipped
        sup.exe_size = 0;
        assert_eq!(sup.compute_executable_checksum_bytes(&bytes), 5);
        assert_eq!(sup.exe_size, 12);
        assert_eq!(sup.exe_checksum, 5);
        host.exe_bytes = Some(bytes);
        assert_eq!(sup.compute_executable_checksum(&mut host), 5);
        host.exe_bytes = None;
        assert_eq!(sup.compute_executable_checksum(&mut host), -1);
    }

    #[test]
    fn config_load_branches_bgm_probe_and_writeback() {
        let mut sup = Supervisor::new();
        sup.config.music_mode = 2;
        sup.config.value_b7 = 4;

        // Missing config: defaults + thbgm header valid => WAV mode, writeback.
        let mut host = MockHost::new();
        host.add_prefix("./thbgm.dat", &{
            let mut v = vec![0u8; 12];
            v[0..4].copy_from_slice(&(0x5641_575au32).to_le_bytes());
            v[4..8].copy_from_slice(&1u32.to_le_bytes());
            v[8..12].copy_from_slice(&0x900u32.to_le_bytes());
            v
        });
        assert_eq!(load_config(&mut sup, &mut host, "th09.cfg"), 0);
        assert_eq!(sup.config.music_mode, 1);
        assert_eq!(sup.config.bindings[0].words[0], 0);
        assert_eq!(host.written.len(), 1);
        assert_eq!(host.written[0].0, "th09.cfg");
        assert_eq!(host.written[0].1.len(), 0xCC);
        assert!(host.logs.iter().any(|l| l.contains("コンフィグ")));

        // Missing config and missing thbgm => MIDI mode (2).
        let mut host = MockHost::new();
        assert_eq!(load_config(&mut sup, &mut host, "th09.cfg"), 0);
        assert_eq!(sup.config.music_mode, 2);

        // Bad BGM header -> Fatal and -1.
        let mut host = MockHost::new();
        host.add_prefix("./thbgm.dat", &[0u8; 12]);
        assert_eq!(load_config(&mut sup, &mut host, "th09.cfg"), -1);
        assert!(host.fatals.iter().any(|f| f.contains("BGM")));

        // Valid config file with options bits logs each enabled mode and
        // applies controller bindings.
        let mut cfg = GameConfig::initialize();
        cfg.options = 0b111_1111;
        cfg.windowed = 1;
        let mut host = MockHost::new();
        host.add_file("th09.cfg", &cfg.to_bytes());
        assert_eq!(load_config(&mut sup, &mut host, "th09.cfg"), 0);
        assert_eq!(sup.config, cfg);
        assert_eq!(sup.disable_vsync, 1);
        assert!(!host.middleware_names.is_empty());
        for needle in [
            "フォグ",
            "16Bit",
            "ウィンドウ",
            "リファレンス",
            "DirectInput",
            "ＢＧＭ",
            "垂直同期",
            "文字描画",
        ] {
            assert!(host.logs.iter().any(|l| l.contains(needle)), "{needle}");
        }

        // Abnormal config or wrong length falls back to defaults.
        let mut host = MockHost::new();
        let mut bad = cfg.to_bytes();
        bad[0xB0] = 9;
        host.add_file("th09.cfg", &bad);
        assert_eq!(load_config(&mut sup, &mut host, "th09.cfg"), 0);
        assert_eq!(sup.config.music_mode, 2);
        assert!(host.logs.iter().any(|l| l.contains("異常")));

        // Write failure calls both fatals and returns -1.
        let mut host = MockHost::new();
        host.writes_fail = true;
        assert_eq!(load_config(&mut sup, &mut host, "th09.cfg"), -1);
        assert!(host.fatals.iter().any(|f| f.contains("書き出せません")));
        assert!(host.fatals.iter().any(|f| f.contains("書込み禁止")));
    }

    #[test]
    fn d3d_capability_formatting_and_initialization() {
        let caps = D3dCaps {
            max_texture_width: 4096,
            max_texture_height: 4096,
            caps: 0x4,
            dev_caps: 0x8,
            ..D3dCaps::default()
        };
        let report = format_d3d_capabilities(&caps);
        assert!(report.contains("現在のビデオカード"));
        assert!(report.contains("走査線取得能力 : 可"));
        assert!(report.contains("ハードウェア T&L : 可"));
        assert!(report.contains("半透明処理 : 不可"));
        assert!(report.contains("最大テクスチャサイズ : (4096, 4096)"));
        assert!(report.ends_with("--------------------------------------------\r\n"));

        let mut line = String::new();
        append_capability_line("X : ", 0x10, 0x10, &mut line);
        assert_eq!(line, "X : 可\r\n");
        line.clear();
        append_d3d_capability_support_line("Y : ", 0, 1, &mut line);
        assert_eq!(line, "Y : 不可\r\n");

        let mut sup = Supervisor::new();
        let mut host = MockHost::new();
        host.d3d_create = false;
        assert_eq!(supervisor_initialize_d3d(&mut sup, &mut host), 1);
        assert!(!sup.d3d_interface_present);
        assert!(host.fatals.iter().any(|f| f.contains("Direct3D")));
        host.d3d_create = true;
        assert_eq!(supervisor_initialize_d3d(&mut sup, &mut host), 0);
        assert!(sup.d3d_interface_present);
    }

    #[test]
    fn audio_music_table_command_routing_and_unlocks() {
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        let mut stats = PlayStatsRecord {
            bgm_unlocked: [0; 32],
            ..PlayStatsRecord::default()
        };
        sup.midi_output_present = true;
        sup.config.music_mode = 2;
        // Track 2 resolves to path/table entry; unlock index 1 set.
        assert_eq!(sup.play_music(2, &mut host, &mut stats), 0);
        assert_eq!(host.midi_commands, vec!["play_track:2"]);
        assert_eq!(stats.bgm_unlocked[1], 1);
        // Replay neutral or game flag bit1 does not unlock.
        stats.bgm_unlocked[2] = 0;
        host.replay_neutral = true;
        assert_eq!(sup.play_music(3, &mut host, &mut stats), 0);
        assert_eq!(stats.bgm_unlocked[2], 0);
        host.replay_neutral = false;
        host.game_flags = 2;
        assert_eq!(sup.play_music(3, &mut host, &mut stats), 0);
        assert_eq!(stats.bgm_unlocked[2], 0);
        host.game_flags = 0;
        // Unknown track returns 1.
        assert_eq!(sup.play_music(999, &mut host, &mut stats), 1);
        // MIDI PlayAudio/PlayPath unlock and command.
        assert_eq!(sup.play_audio("bgm/test.mid", 3, &mut host, &mut stats), 0);
        assert_eq!(host.midi_commands.last().map(String::as_str), Some("play_path:bgm/test.mid"));
        assert_eq!(stats.bgm_unlocked[3], 1);
        // Load/Start/Release/Stop/Fade.
        assert_eq!(sup.load_music(0, &mut host), 0);
        assert_eq!(host.midi_commands.last().map(String::as_str), Some("load:0:th09_00.mid"));
        assert_eq!(sup.start_loaded_music(&mut host), 0);
        assert_eq!(host.midi_commands.last().map(String::as_str), Some("play"));
        assert_eq!(sup.release_music(0, &mut host), 0);
        assert_eq!(host.midi_commands.last().map(String::as_str), Some("release:0"));
        assert_eq!(sup.stop_audio(&mut host), 0);
        assert_eq!(host.midi_commands.last().map(String::as_str), Some("stop"));
        assert_eq!(sup.fade_out_music(1.5, &mut host), 0);
        assert_eq!(host.midi_commands.last().map(String::as_str), Some("fade:1500"));

        // WAV mode: play/load convert .mid extension/table to .wav; commands.
        sup.config.music_mode = 1;
        host.midi_commands.clear();
        host.sound_commands.clear();
        stats.bgm_unlocked = [0; 32];
        assert_eq!(sup.play_music(4, &mut host, &mut stats), 0);
        assert_eq!(host.sound_commands.last().cloned(), Some((2, 4, "dummy".into())));
        assert_eq!(sup.last_audio_bgm_value, 2);
        assert_eq!(stats.bgm_unlocked[3], 1);
        host.sound_commands.clear();
        assert_eq!(sup.play_audio("th09_01.mid", 1, &mut host, &mut stats), 0);
        assert_eq!(
            host.sound_commands.last().cloned(),
            Some((2, -1, "th09_01.wav".into()))
        );
        assert_eq!(sup.load_music(5, &mut host), 1);
        assert_eq!(
            host.sound_commands.last().cloned(),
            Some((1, 5, "th07_10_b.wav".into()))
        );
        assert_eq!(sup.load_music(999, &mut host), 1);
        host.sound_commands.clear();
        assert_eq!(sup.start_loaded_music(&mut host), 0);
        assert_eq!(host.sound_commands.last().cloned(), Some((10, 0, "dummy".into())));
        host.sound_commands.clear();
        assert_eq!(sup.release_music(0, &mut host), 0);
        assert_eq!(host.sound_commands.last().cloned(), Some((9, 0, "dummy".into())));
        host.sound_commands.clear();
        sup.config.options &= !(1 << 4);
        assert_eq!(sup.stop_audio(&mut host), 0);
        assert_eq!(host.sound_commands.last().cloned(), Some((3, 0, "dummy".into())));
        sup.config.options |= 1 << 4;
        host.sound_commands.clear();
        assert_eq!(sup.stop_audio(&mut host), 0);
        assert_eq!(host.sound_commands.last().cloned(), Some((4, 0, "dummy".into())));
        // Fade duration scales by gameSpeed when in (0,1], truncated to int.
        sup.game_speed = 0.5;
        host.sound_commands.clear();
        assert_eq!(sup.fade_out_music(3.0, &mut host), 0);
        assert_eq!(host.sound_commands.last().cloned(), Some((5, 6, String::new())));
        sup.game_speed = 1.0;
        host.sound_commands.clear();
        assert_eq!(sup.fade_out_music(2.9, &mut host), 0);
        assert_eq!(host.sound_commands.last().cloned(), Some((5, 2, String::new())));
        sup.game_speed = 0.0;
        host.sound_commands.clear();
        assert_eq!(sup.fade_out_music(2.9, &mut host), 0);
        assert_eq!(host.sound_commands.last().cloned(), Some((5, 2, String::new())));
        // Unsupported musicMode returns 0 for PlayMusic (sets value) and -1 others.
        sup.config.music_mode = 0;
        assert_eq!(sup.play_music(0, &mut host, &mut stats), 0);
        assert_eq!(sup.play_audio("x", 0, &mut host, &mut stats), -1);
        assert_eq!(sup.release_music(0, &mut host), -1);
        assert_eq!(sup.stop_audio(&mut host), -1);
        assert_eq!(sup.fade_out_music(1.0, &mut host), -1);
        // MIDI mode with absent midiOutput returns 0 for release/stop/load etc.
        sup.config.music_mode = 2;
        sup.midi_output_present = false;
        host.midi_commands.clear();
        assert_eq!(sup.release_music(0, &mut host), 0);
        assert_eq!(sup.stop_audio(&mut host), 0);
        assert_eq!(sup.load_music(0, &mut host), 0);
        assert_eq!(sup.start_loaded_music(&mut host), 0);
        assert!(host.midi_commands.is_empty());
    }

    #[test]
    fn viewports_camera_modes_and_shake_state() {
        let mut sup = Supervisor::new();
        let mut host = MockHost::new();
        sup.initialize_viewports();
        assert_eq!(sup.cameras[0].viewport, Viewport::new(16, 16, 288, 448));
        assert_eq!(sup.cameras[1].viewport, Viewport::new(336, 16, 288, 448));
        assert_eq!(sup.cameras[2].viewport, Viewport::new(0, 0, 640, 480));
        assert_eq!(sup.cameras[0].viewport_mode, 0);
        assert_eq!(sup.cameras[1].viewport_mode, 1);
        assert_eq!(sup.cameras[2].viewport_mode, 2);
        assert_eq!(sup.cameras[2].field_of_view, PI / 6.0);
        assert_eq!(sup.cameras[2].camera_position, Float3::new(0.0, 0.0, 1000.0));

        sup.cameras[0].screen_shake_offset = [3.0, -4.0];
        sup.cameras[0].camera_position_offset = Float3::new(10.0, 20.0, 30.0);
        sup.cameras[0].camera_look_at_offset = Float3::new(0.0, 0.0, 100.0);
        sup.cameras[0].camera_position = Float3::new(1.0, 2.0, 3.0);
        sup.configure_gameplay_viewport(0, &mut host);
        assert_eq!(sup.current_camera, 0);
        assert_eq!(sup.current_camera_index, 0);
        assert_eq!(host.d3d_viewports.last(), Some(&Viewport::new(16, 16, 288, 448)));
        assert_eq!(host.shakes.last(), Some(&[3.0, -4.0]));
        assert_eq!(
            sup.cameras[0].camera_right,
            crate::core::spriteengine::matrix::cross(Float3::new(0.0, 0.0, 100.0), Float3::new(0.0, 1.0, 0.0))
                .normalize()
        );
        // Camera mode1 re-applies gameplay viewport with current camera.
        sup.apply_camera_mode1(&mut host);
        assert_eq!(host.d3d_viewports.len(), 2);
        assert_eq!(host.flush_count, 2);

        // Screen camera uses PI/10 FOV, centered eye/at and -Y up.
        sup.configure_screen_viewport(2, &mut host);
        assert_eq!(sup.current_camera, 2);
        assert_eq!(host.d3d_viewports.last(), Some(&Viewport::new(0, 0, 640, 480)));
        assert_eq!(
            host.shakes.last(),
            Some(&sup.cameras[2].screen_shake_offset)
        );
        let screen_view = sup.cameras[2].view_matrix;
        let projected = screen_view.transform_vec4(Float3::new(320.0, 240.0, 0.0));
        assert!(projected[2] > 0.0);
        let proj = sup.cameras[2].projection_matrix;
        assert!(proj.m[0][0] > 0.0);
        assert!(proj.m[1][1] > 0.0);
        sup.apply_camera_mode0(&mut host);
        assert_eq!(host.d3d_viewports.len(), 4);

        sup.select_side(1);
        assert_eq!(sup.current_camera, 1);
        sup.configure_screen_viewport(99, &mut host);
        assert_eq!(sup.current_camera, 1);
        assert_eq!(Supervisor::camera_tan(0.0), 0.0);

        // Loading/hide/finish/start effect transitions.
        assert_eq!(sup.loading_vms_have_been_setup, 0);
        sup.start_effect(2, &mut host);
        assert_eq!(host.screen_effects, vec![(7, 60, 0, 0, 0, 1, 2)]);
        assert!(sup.screen_effect_active);
        sup.start_effect(3, &mut host);
        assert_eq!(host.screen_effects.len(), 1);
        sup.setup_loading_vms(Float3::new(10.0, 20.0, 0.0), &mut host);
        assert_eq!(host.exec_loading_idx, vec![0, 1, 2]);
        assert_eq!(sup.loading_vms_have_been_setup, 1);
        assert_eq!(sup.loading_vms[1].pos, Float3::new(10.0, 20.0, 0.0));
        sup.setup_loading_vms(Float3::new(99.0, 99.0, 0.0), &mut host);
        assert_eq!(host.exec_loading_idx.len(), 3);
        sup.setup_loading_vms_and_init_capture(Float3::new(7.0, 8.0, 0.0), &mut host);
        assert_eq!(host.queue_captures, vec![[8, 0, 0, 640, 480, 0, 0, 640, 480]]);
        assert_eq!(sup.loading_vms[0].pos, Float3::new(10.0, 20.0, 0.0));
        sup.hide_loading_vms(&mut host);
        assert_eq!(sup.loading_vms_have_been_setup, 0);
        assert_eq!(sup.loading_vms[0].pending_interrupt, 1);
        assert_eq!(host.screen_effect_releases, 1);
        assert!(!sup.screen_effect_active);
        sup.setup_loading_vms(Float3::new(1.0, 2.0, 0.0), &mut host);
        sup.finish_loading(&mut host);
        assert_eq!(sup.loading_vms_have_been_setup, 2);
        assert_eq!(sup.loading_vms[0].pending_interrupt, 2);
        sup.loading_vms[0].pos2 = Float3::new(2.0, -1.0, 0.0);
        sup.draw_loading(&mut host);
        assert_eq!(host.loading_vm_draws, 3);
        assert_eq!(sup.loading_vms[0].pos, Float3::new(1.0, 2.0, 0.0));
    }

    #[test]
    fn snapshot_bmp_encoding_and_format_switch() {
        let mut width = 640usize;
        let height = 480usize;
        let pitch = width as i32 * 4;
        let mut back = vec![0u8; width * height * 4];
        // Top-left red-ish pixel, bottom-right green-ish pixel (BGRA memory).
        back[0] = 10;
        back[1] = 20;
        back[2] = 30;
        let last = (height - 1) * pitch as usize + (width - 1) * 4;
        back[last] = 40;
        back[last + 1] = 50;
        back[last + 2] = 60;
        let bmp = encode_snapshot_bmp_x8r8g8b8(Some(&back), pitch).unwrap();
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(u32::from_le_bytes(bmp[2..6].try_into().unwrap()), 0x36 + 640 * 480 * 3);
        assert_eq!(u32::from_le_bytes(bmp[10..14].try_into().unwrap()), 0x36);
        assert_eq!(u32::from_le_bytes(bmp[14..18].try_into().unwrap()), 0x28);
        assert_eq!(i32::from_le_bytes(bmp[18..22].try_into().unwrap()), 640);
        assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), 480);
        assert_eq!(u16::from_le_bytes(bmp[26..28].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(bmp[28..30].try_into().unwrap()), 24);
        // Pixel array starts 0x36; first output row is source bottom row.
        let px = &bmp[0x36..];
        assert_eq!(&px[0..3], &[0, 0, 0]);
        let bottom_right = (width - 1) * 3;
        assert_eq!(&px[bottom_right..bottom_right + 3], &[40, 50, 60]);
        let top_left = (height - 1) * width * 3;
        assert_eq!(&px[top_left..top_left + 3], &[10, 20, 30]);
        assert!(encode_snapshot_bmp_x8r8g8b8(None, pitch).is_none());
        assert!(encode_snapshot_bmp_x8r8g8b8(Some(&back[..100]), pitch).is_none());
        // Negative pitch reads rows from the other end safely.
        let bmp2 = encode_snapshot_bmp_x8r8g8b8(Some(&back), -pitch).unwrap();
        assert_eq!(&bmp2[0x36..0x39], &[10, 20, 30]);

        let mut sup = Supervisor::new();
        let mut host = MockHost::new();
        assert_eq!(sup.take_snapshot("out.bmp", 0x16, Some(&back), pitch, &mut host), 0);
        assert!(host.logs.iter().any(|l| l.contains("16bit")));
        assert!(host.snapshot_files.is_empty());
        assert_eq!(sup.take_snapshot("out.bmp", 0x15, Some(&back), pitch, &mut host), 0);
        assert_eq!(host.snapshot_files.len(), 1);
        assert_eq!(host.snapshot_files[0].0, "out.bmp");
        assert_eq!(sup.take_snapshot("out.bmp", 0x99, Some(&back), pitch, &mut host), 1);
        assert!(host.logs.iter().any(|l| l.contains("mother.cpp")));
        // Width/height locals intentionally retained for clarity.
        width += 0;
        let _ = &mut width;
    }

    #[test]
    fn dinput_setup_enumeration_and_error_paths() {
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        sup.config.options |= 1 << 3;
        assert_eq!(sup.setup_dinput_internal(&mut host), -1);
        assert!(!sup.dinput_interface_present);

        sup.config.options &= !(1 << 3);
        host.dinput_create = false;
        assert_eq!(sup.setup_dinput_internal(&mut host), -1);
        assert!(host.logs.last().unwrap().contains("DirectInput が使用できません"));
        host.dinput_create = true;
        host.dinput_kb_format = false;
        assert_eq!(sup.setup_dinput_internal(&mut host), -1);
        assert!(host.logs.last().unwrap().contains("SetDataFormat"));
        host.dinput_kb_create = true;
        host.dinput_kb_format = true;
        host.dinput_kb_coop = false;
        assert_eq!(sup.setup_dinput_internal(&mut host), -1);
        assert!(host.logs.last().unwrap().contains("SetCooperativeLevel"));
        assert!(!sup.keyboard_present);
        host.dinput_kb_coop = true;
        host.dinput_devices = vec![
            DInputDeviceInstance { guid: 1 },
            DInputDeviceInstance { guid: 2 },
            DInputDeviceInstance { guid: 3 },
        ];
        host.dinput_objects = vec![
            vec![
                DInputObjectInstance { object_type: 0x10 },
                DInputObjectInstance { object_type: 0x1 },
            ],
            vec![DInputObjectInstance { object_type: 0x2 }],
        ];
        assert_eq!(sup.setup_dinput_internal(&mut host), 0);
        assert_eq!(sup.controllers, [Some(101), Some(102)]);
        assert_eq!(host.dinput_creations, vec![1, 2]);
        assert_eq!(host.set_ranges[0], (0, 1, -1000, 1000));
        assert_eq!(host.set_ranges[1], (1, 2, -1000, 1000));
        assert_eq!(sup.controller_caps[0].raw[0], 0x2c);
        assert!(host.logs.iter().any(|l| l.contains("有効なパッド")));
        assert!(host.logs.iter().any(|l| l.contains("もひとつ")));
        // Callbacks directly: controller1 failure returns true; axis failure false.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        host.dinput_creations.clear();
        assert!(sup.startup_enum_controllers(DInputDeviceInstance { guid: 5 }, &mut host));
        assert_eq!(sup.controllers[0], Some(105));
        // Controller1 success returns FALSE (stop enumerating).
        assert!(!sup.startup_enum_controllers(DInputDeviceInstance { guid: 6 }, &mut host));
        assert_eq!(sup.controllers[1], Some(106));
        // Once both slots are filled, further devices keep enumeration running.
        assert!(sup.startup_enum_controllers(DInputDeviceInstance { guid: 7 }, &mut host));
        host.range_fail_slot = Some(0);
        assert!(!sup.startup_enum_objects0(DInputObjectInstance { object_type: 3 }, &mut host));
        assert!(sup.startup_enum_objects0(DInputObjectInstance { object_type: 0x10 }, &mut host));
        host.range_fail_slot = None;
        assert!(sup.startup_enum_objects1(DInputObjectInstance { object_type: 2 }, &mut host));
        assert!(sup.startup_enum_objects1(DInputObjectInstance { object_type: 0 }, &mut host));
        // d3d setup holds controller0 failure path in startup_enum_controllers.
        let mut host = MockHost::new();
        host.dinput_devices = vec![DInputDeviceInstance { guid: 9 }];
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        assert_eq!(sup.setup_dinput_internal(&mut host), 0);
        assert_eq!(sup.controllers[0], Some(109));
        assert_eq!(sup.controllers[1], None);
    }

    #[test]
    fn startup_and_added_callbacks_loading_and_error_flows() {
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.config.music_volume = 100;
        sup.config.sfx_volume = 50;
        sup.loading_anm_present = true;
        sup.flags = 0x40 | 0x100;
        sup.subthread_close_request_active = 0;
        let mut host = MockHost::new();
        host.now_values = vec![1000];
        host.midi_present = true;
        sup.startup_thread(&mut host);
        assert_eq!(sup.startup_thread_state, 0);
        assert_eq!(sup.flags & 0x100, 0);
        assert_eq!(sup.flags & 0x40, 0x40);
        assert_eq!(host.midi_commands.first().map(String::as_str), Some("load:30:bgm/init.mid"));
        assert_eq!(host.score_init, 1);
        assert!(host.volume_set.is_some());
        let (_, _, attenuation) = host.volume_set.unwrap();
        assert!((-10000..=0).contains(&attenuation));
        assert_eq!(host.bgm_started.as_deref(), Some("thbgm.dat"));
        assert!(sup.dummy_midi_timer_present);
        assert_eq!(host.dummy_timer_started, 1);
        assert_eq!(host.side_chars, (0, 1));
        assert_eq!(host.network_message_vm_sprite, Some(31));
        assert_eq!(
            sup.network_message_vm.as_ref().map(|vm| vm.pos),
            Some(Float3::new(320.0, 240.0, 0.0))
        );
        assert_eq!(host.ascii_initialized, 1);
        assert_eq!(host.etama_preloaded, 1);
        assert_eq!(host.front_preloaded, 1);
        // sfx_volume == 0 forces -10000 attenuation; preloaded music just names file.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.config.sfx_volume = 0;
        sup.config.options |= 1 << 4;
        let mut host = MockHost::new();
        host.bgm_base_offset = 1;
        sup.startup_thread(&mut host);
        assert_eq!(host.volume_set.unwrap().2, -10000);
        assert_eq!(host.current_bgm.as_deref(), Some("th09.dat"));
        assert_eq!(host.bgm_started, None);

        // AddedCallback loads dat, configures loading and starts thread.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        host.add_file("th09_0150a.ver", b"0150a 1234 567\n");
        assert_eq!(sup.calc_count, 0);
        // Probe check_fps returns values within normal range when vsync disabled.
        sup.config.options |= 1 << 5;
        sup.loading_anm_present = true;
        assert_eq!(sup.added_callback(&mut host), 0);
        assert_eq!(host.gm_reset, 1);
        assert_eq!(host.surface_loads, vec![(8, "title/th09logo.jpg".into())]);
        assert!(sup.version_data.is_some());
        assert_eq!(sup.startup_thread_state, 1);
        assert!(sup.running_subthread_handle);
        assert_eq!(host.side_chars, (0, 0));
        assert_eq!(host.exec_loading_idx, vec![0, 1, 2]);
        assert!(host.draw_calls.contains(&"create_text_buffer".to_string()));
        // Missing archive => -1.
        let mut host = MockHost::new();
        host.archive_loaded = false;
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        assert_eq!(sup.added_callback(&mut host), -1);
        assert!(!host.fatals.is_empty());
        // CheckFps failure path returns -2 and releases surface 0.
        let mut host = MockHost::new();
        host.add_file("th09_0150a.ver", b"0150a 1 2\n");
        host.fps_probe_times = (0..10).map(|i| i * 20).collect();
        host.fps_probe_times.resize(1200, 10);
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.loading_anm_present = true;
        // average 1000 => -2 when vsync enabled
        assert_eq!(sup.added_callback(&mut host), -2);
        assert_eq!(host.released_surfaces, vec![0]);
    }

    #[test]
    fn fps_calculation_and_check_fps_paths() {
        let mut sup = Supervisor::new();
        let mut host = MockHost::new();
        host.game_flags = 4;
        sup.frameskip_config = 1;
        sup.fps_last_time = 0;
        sup.fps_time_initialized = 0;
        host.now_values = vec![1000, 1000, 1500, 1500];
        // First call initializes lastTime to 1000 then current=1000 -> no calc.
        sup.calculate_fps(1, &mut host);
        assert_eq!(sup.fps_last_time, 1000);
        // Next call current=1500 -> elapsed 0.5, frames 4 (2 calls * 2).
        sup.calculate_fps(1, &mut host);
        assert_eq!(sup.fps_buffer, "8.00fps");
        assert_eq!(sup.fps_frame_count, 0);
        assert_eq!(sup.lag_denominator, 60.0);
        assert!(sup.lag_numerator > 0.0);
        assert_eq!(sup.recorded_fps, 8);
        assert_eq!(host.fps_texts.last().map(String::as_str), Some("8.00fps"));
        // Replay-neutral path fills debug buffer; suppress hides display.
        host.replay_neutral = true;
        sup.suppress_fps_display = 1;
        host.fps_texts.clear();
        sup.fps_last_time = 2000;
        host.now_index = 0;
        host.now_values = vec![2500];
        sup.fps_frame_count = 30;
        sup.calculate_fps(1, &mut host);
        assert_eq!(sup.fps_debug_buffer, " 8");
        assert!(host.fps_texts.is_empty());
        // QPC branch: frequency 1000, half = 500.
        sup.fps_performance_frequency = 1000;
        sup.fps_last_qpc = 0;
        sup.fps_frame_count = 30;
        host.qpc_values = vec![1000, 1000, 1600, 1600];
        sup.calculate_fps(0, &mut host);
        assert_eq!(sup.fps_last_qpc, 1000);
        sup.calculate_fps(0, &mut host);
        assert_eq!(sup.fps_buffer, "56.67fps");
        assert_eq!(sup.fps_sample_count, 1);
        // Clock going backwards resets frame count to 0.
        sup.fps_performance_frequency = 0;
        sup.fps_last_time = 100;
        sup.fps_frame_count = 7;
        host.now_values = vec![50, 50];
        sup.calculate_fps(0, &mut host);
        assert_eq!(sup.fps_last_time, 50);
        assert_eq!(sup.fps_frame_count, 0);

        // CheckFps normal 60Hz samples returns 0.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        host.fps_probe_times = (0..200).map(|i| i * 16).collect();
        assert_eq!(sup.check_fps(&mut host), 0);
        assert_eq!(sup.disable_vsync, 0);
        // High refresh >160 triggers -2 and disables vsync.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        // sample windows: 500ms at 4ms/frame = 125 fps.
        host.fps_probe_times = (0..400).map(|i| i * 4).collect();
        assert_eq!(sup.check_fps(&mut host), -2);
        assert_eq!(sup.disable_vsync, 1);
        assert!(host.logs.iter().any(|l| l.contains("強制６０")));
        // Vsync-disabled early return skips error.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.config.options |= 1 << 5;
        let mut host = MockHost::new();
        assert_eq!(sup.check_fps(&mut host), 0);
        assert!(host.logs.is_empty());
        // 65..160 branch: ~70fps => log with period and -2.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        host.fps_probe_times = (0..400).map(|i| i * 7).collect();
        assert_eq!(sup.check_fps(&mut host), -2);
        assert!(host.logs.iter().any(|l| l.contains("高すぎます。")));
        // >700ms gaps reset the window so no samples => average 1000 -> -2.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        host.fps_probe_times = (0..10).map(|i| i * 800).collect();
        assert_eq!(sup.check_fps(&mut host), -2);
    }

    #[test]
    fn network_service_update_flow_handshake_frames_sync_and_stop() {
        // Inactive state: OnUpdate samples service inputs, resets frame state,
        // clears shakes and runs scripts.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cameras[0].screen_shake_offset = [4.0, 5.0];
        let mut host = MockHost::new();
        let mut rng = Rng::new(7);
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.frame_state, 0xff);
        assert_eq!(sup.cameras[0].screen_shake_offset, [0.0, 0.0]);
        assert_eq!(host.reset_supervisor_frames, 1);
        assert_eq!(host.draw_calls.iter().filter(|c| *c == "sample").count(), 3);
        assert_eq!(host.playing_vms.len(), 1);
        assert_eq!(host.discard_calls, 0);
        assert_eq!(sup.calc_count, 1);
        // calc_count cadence: reaching 3999 checks version; no version data => 0.
        sup.calc_count = 3998;
        sup.loading_vms_have_been_setup = 0;
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.calc_count, 3999);

        // Unit-local handshake/frame packet path with pre-connected peer.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.reset_title_mode4_supervisor(100, 0x1234);
        sup.network.connection_state = NETWORK_SESSION_PEER_READY;
        sup.network.local_side = 0;
        sup.network.sync_rate = 30;
        sup.network.peer_ids = [10, 20];
        sup.network_timing.frame_start_time = 100;
        let mut host = MockHost::new();
        host.time = 100;
        host.controller_inputs = [0x55, 0x66, 0];
        let mut rng = Rng::new(0x77);
        // First call queues handshake (packet_ready=0 -> RETRY_FRAME).
        assert_eq!(sup.update_network_service(&mut host, &mut rng), NETWORK_SERVICE_RETRY_FRAME);
        assert_eq!(sup.network.initial_frames_queued, 1);
        assert_eq!(sup.network.packet_ready, 0);
        assert_eq!(sup.network_timing.frame_mode, NETWORK_FRAME_PREPARING);
        // The prefill appends -9998 behind the -9999 sentinel heads.
        assert_eq!(sup.frame_queues.frame_entries[0].frame, -9999);
        assert_eq!(sup.frame_queues.frame_entries[1].frame, -9998);
        assert_eq!(sup.frame_queues.frame_entries[10].frame, -9999);
        assert_eq!(sup.frame_queues.frame_entries[11].frame, -9998);
        // Handshake packet was sent when peer id present.
        assert_eq!(sup.network.sent_packets.len(), 1);
        let hs = NetworkHandshakePacket::from_bytes(
            sup.network.sent_packets[0].as_slice().try_into().unwrap(),
        );
        assert_eq!(hs.packet_type, 2);
        assert_eq!(hs.side, 0);
        assert_eq!(hs.sync_rate, 30);
        // packet_ready=1 next time -> sends the first input frame and inserts it.
        sup.network.packet_ready = 1;
        sup.network.initial_frames_queued = 1;
        host.time = 100;
        let result = sup.update_network_service(&mut host, &mut rng);
        // Sentinel heads on both sides match, so the service is synchronized and
        // publishes the popped sentinel inputs in the same call.
        assert_eq!(result, NETWORK_SERVICE_FRAME_READY);
        assert_eq!(sup.network_timing.frame_mode, NETWORK_FRAME_PREPARING);
        assert_eq!(sup.network.sent_packets.len(), 2);
        let frame = NetworkFramePacket::from_bytes(
            sup.network.sent_packets[1].as_slice().try_into().unwrap(),
        );
        assert_eq!(frame.packet_type, 0);
        assert_eq!(frame.side, 0);
        assert_eq!(frame.frame, 2);
        assert_eq!(frame.input, 0x55);
        assert_eq!(
            frame.checksum,
            frame.input.wrapping_add(frame.seed).wrapping_add(frame.frame as u16)
        );
        assert_eq!(sup.network_timing.frame_counter, 1);
        assert_eq!(sup.network_timing.frame_start_time, 100);
        assert_eq!(sup.network_timing.confirmed_frame, 1);
        assert_eq!(host.applied_inputs, vec![(0, 0), (1, 0), (2, 0)]);
        assert_eq!(sup.lock_counts[4], 0);

        // Prediction branch for syncRate 30 at frameCounter 1 inserts predicted
        // frames for local/opponent sides and does not send a packet.
        sup.frame_queues = NetworkFrameQueues::new();
        sup.insert_received_frame(0, 5, 0x11, 1);
        sup.insert_received_frame(1, 5, 0x22, 2);
        sup.network_timing.frame_mode = NETWORK_FRAME_PREPARING;
        sup.network_timing.frame_counter = 1;
        let sent_before = sup.network.sent_packets.len();
        host.applied_inputs.clear();
        let result = sup.update_network_service(&mut host, &mut rng);
        assert_eq!(result, NETWORK_SERVICE_FRAME_READY);
        assert_eq!(sup.network.sent_packets.len(), sent_before);
        assert_eq!(sup.network_timing.frame_counter, 2);
        // Prediction inserted frame 1 at the heads, so PopFrame published
        // replay-current inputs 0 instead of the queued 0x11/0x22, then shifted
        // the original frame-5 entries back to the heads.
        assert_eq!(host.applied_inputs, vec![(0, 0), (1, 0), (2, 0)]);
        assert_eq!(sup.frame_queues.frame_entries[0].frame, 5);
        assert_eq!(sup.frame_queues.frame_entries[10].frame, 5);

        // Full ready path with syncRate 60, frameCounter 4 -> 5 and matching
        // heads; PopFrame publishes inputs 0x11/0x22 and their OR.
        sup.frame_queues = NetworkFrameQueues::new();
        sup.insert_received_frame(0, 5, 0x11, 1);
        sup.insert_received_frame(1, 5, 0x22, 2);
        sup.network.sync_rate = 60;
        sup.network_timing.frame_mode = NETWORK_FRAME_PREPARING;
        sup.network_timing.frame_counter = 4;
        sup.network.initial_frames_queued = 1;
        sup.network.packet_ready = 1;
        host.time = 100;
        host.applied_inputs.clear();
        let result = sup.update_network_service(&mut host, &mut rng);
        assert_eq!(result, NETWORK_SERVICE_FRAME_READY);
        assert_eq!(
            host.applied_inputs,
            vec![(0, 0x11), (1, 0x22), (2, 0x33)]
        );
        assert_eq!(sup.network_timing.confirmed_frame, 5);
        assert_eq!(sup.network_timing.frame_mode, NETWORK_FRAME_PREPARING);
        assert_eq!(sup.lock_counts[4], 0);

        // Wait expansion: elapsed <=20s returns RETRY; >20s <=60s returns WAIT
        // and draws disconnected message; >60s returns RESET.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 1;
        sup.network.connection_state = NETWORK_SESSION_PEER_READY;
        sup.network.local_side = 0;
        sup.network.peer_ids = [1, 2];
        sup.network.sync_rate = 60;
        sup.network_timing.frame_mode = NETWORK_FRAME_PREPARING;
        sup.network_timing.frame_start_time = 1000;
        sup.network.initial_frames_queued = 1;
        sup.network.packet_ready = 1;
        sup.frame_queues = NetworkFrameQueues::new();
        // Side 0 has head 1, side 1 has head 2 -> not synchronized.
        sup.insert_received_frame(0, 1, 1, 1);
        sup.insert_received_frame(1, 2, 2, 2);
        let mut host = MockHost::new();
        host.time = 1000;
        let mut rng = Rng::new(1);
        // frameMode preparing, frameCounter 0 => prepare branch; packet_ready=1.
        // After own insert frame=0, side0 gets frame 0? Actually frame_counter++ ->1 -> packet frame 0.
        // Side1 head 2, side0 head 0 -> mismatch; elapsed 0 <=20s => retry.
        assert_eq!(sup.update_network_service(&mut host, &mut rng), NETWORK_SERVICE_RETRY_FRAME);
        // Now time 30s later, frameMode awaiting_packet, queues still mismatched.
        host.time = 31_000;
        let res = sup.update_network_service(&mut host, &mut rng);
        assert_eq!(res, NETWORK_SERVICE_WAIT);
        assert!(sup.network_busy == 1);
        assert_eq!(sup.network_message_text, NETWORK_DISCONNECTED_MESSAGE);
        assert!(host.draw_calls.iter().any(|c| c.contains(NETWORK_DISCONNECTED_MESSAGE)));
        // >60s returns RESET, but controller input(2)&2 override also returns RESET.
        host.time = 70_000;
        assert_eq!(sup.update_network_service(&mut host, &mut rng), NETWORK_SERVICE_RESET);
        // Controller reset override from WAIT.
        host.time = 31_000;
        host.controller_inputs[2] = 2;
        assert_eq!(sup.update_network_service(&mut host, &mut rng), NETWORK_SERVICE_RESET);
        // Close flag & no subthread returns STOP from state return.
        host.controller_inputs[2] = 0;
        sup.flags |= 0x80;
        sup.network_timing.frame_start_time = 1000;
        host.time = 31_000;
        assert_eq!(sup.update_network_service(&mut host, &mut rng), NETWORK_SERVICE_STOP);

        // Session idle host path sleeps 100ms, draws waiting and sets HOST_WAIT;
        // then no remote peer -> WAIT.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 1;
        sup.network.join_mode = 0;
        sup.network.connection_state = NETWORK_SESSION_IDLE;
        let mut host = MockHost::new();
        host.now_values = vec![5000, 5000, 5000, 5000, 5000];
        let mut rng = Rng::new(1);
        assert_eq!(sup.update_network_service(&mut host, &mut rng), NETWORK_SERVICE_WAIT);
        assert_eq!(host.sleep_calls, vec![100]);
        assert_eq!(sup.network.connection_state, NETWORK_SESSION_HOST_WAIT);
        assert_eq!(sup.network_message_text, NETWORK_WAITING_MESSAGE);
        // Searching join path: local side set 1, connect called, searching message.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 1;
        sup.network.join_mode = 1;
        sup.network.connection_state = NETWORK_SESSION_IDLE;
        let mut host = MockHost::new();
        host.now_values = vec![100, 100, 100];
        let mut rng = Rng::new(1);
        assert_eq!(sup.update_network_service(&mut host, &mut rng), NETWORK_SERVICE_WAIT);
        assert_eq!(sup.network.local_side, 1);
        assert_eq!(sup.network.connection_state, NETWORK_SESSION_SEARCHING);
        assert_eq!(sup.network_message_text, NETWORK_SEARCHING_MESSAGE);
        assert_eq!(sup.network_busy, 1);
        // ResetTitleMode4 state.
        let mut sup = Supervisor::new();
        sup.network_timing.frame_counter = 5;
        sup.reset_title_mode4_supervisor(42, 0xBEEF);
        assert_eq!(sup.network.active, 1);
        assert_eq!(sup.network.connection_state, 0);
        assert_eq!(sup.network_timing.frame_counter, 0);
        assert_eq!(sup.network_timing.frame_start_time, 42);
        assert_eq!(sup.frame_queues.frame_entries[0].frame, -9999);
        assert_eq!(sup.frame_queues.frame_entries[10].frame, -9999);
        assert_eq!(sup.frame_queues.frame_entries[0].seed, 0xBEEFu16 as i16);
    }

    #[test]
    fn on_update_state_machine_transitions_and_failures() {
        let mut host = MockHost::new();
        let mut rng = Rng::new(1);
        // Normal title re-entry transitions.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_INIT;
        sup.wanted_state = SUPERVISOR_STATE_INIT;
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        // curState != wantedState: INIT wanted from MAIN_MENU goes to title mode 0.
        sup.cur_state = SUPERVISOR_STATE_MAIN_MENU;
        sup.wanted_state = SUPERVISOR_STATE_INIT;
        host.title_registrations.clear();
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.cur_state, SUPERVISOR_STATE_MAIN_MENU);
        assert_eq!(host.title_registrations, vec![0]);
        assert_eq!(host.discard_calls, 1);
        // MAIN_MENU wanted from GAME_MANAGER registers GameManager setup.
        sup.cur_state = SUPERVISOR_STATE_GAME_MANAGER;
        sup.wanted_state = SUPERVISOR_STATE_MAIN_MENU;
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(host.setup_registrations, 1);
        // EXIT -> 4.
        sup.cur_state = SUPERVISOR_STATE_EXIT;
        sup.wanted_state = SUPERVISOR_STATE_MAIN_MENU;
        assert_eq!(sup.on_update(&mut host, &mut rng), 4);
        // RESTART_APP -> 5.
        sup.cur_state = SUPERVISOR_STATE_RESTART_APP;
        sup.wanted_state = SUPERVISOR_STATE_MAIN_MENU;
        assert_eq!(sup.on_update(&mut host, &mut rng), 5);
        // MAIN_MENU_RELOAD registers title mode 1.
        sup.cur_state = SUPERVISOR_STATE_MAIN_MENU_RELOAD;
        sup.wanted_state = SUPERVISOR_STATE_MAIN_MENU;
        host.title_registrations.clear();
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(host.title_registrations, vec![1]);
        // ENDING cur + MAIN_MENU wanted registers Ending chain.
        sup.cur_state = SUPERVISOR_STATE_ENDING;
        sup.wanted_state = SUPERVISOR_STATE_MAIN_MENU;
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(host.ending_registrations, 1);
        // RETURN_TO_TITLE with cur MAIN_MENU goes INIT -> title mode 0.
        sup.cur_state = SUPERVISOR_STATE_MAIN_MENU;
        sup.wanted_state = SUPERVISOR_STATE_RETURN_TO_TITLE_5;
        host.title_registrations.clear();
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.cur_state, SUPERVISOR_STATE_MAIN_MENU);
        assert_eq!(host.title_registrations, vec![0]);
        // GAME_MANAGER wanted transitions from stage stages.
        let cases = [
            (SUPERVISOR_STATE_GAME_STAGE_TRANSITION_10, 0),
            (SUPERVISOR_STATE_GAME_STAGE_TRANSITION_13, 0),
            (SUPERVISOR_STATE_GAME_STAGE_TRANSITION_11, 1),
            (SUPERVISOR_STATE_GAME_STAGE_TRANSITION_12, 0),
            (SUPERVISOR_STATE_GAME_MANAGER_REINIT, 0),
        ];
        for (from, sets_value) in cases {
            let mut sup = Supervisor::new();
            init_config(&mut sup);
            sup.network.active = 0;
            sup.cur_state = from;
            sup.wanted_state = SUPERVISOR_STATE_GAME_MANAGER;
            let before = host.setup_registrations;
            let before_cut = host.cut_calls;
            assert_eq!(sup.on_update(&mut host, &mut rng), 1);
            assert_eq!(sup.cur_state, SUPERVISOR_STATE_GAME_MANAGER);
            assert_eq!(host.setup_registrations, before + 1);
            assert_eq!(host.cut_calls, before_cut + 1);
            assert_eq!(sup.value59c, sets_value);
        }
        // GAME_MANAGER with cur MAIN_MENU cuts chain -> title.
        sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_MAIN_MENU;
        sup.wanted_state = SUPERVISOR_STATE_GAME_MANAGER;
        host.title_registrations.clear();
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(host.title_registrations, vec![0]);
        // GAME_MANAGER with cur MAIN_MENU_RELOAD cuts and registers title 1.
        sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_MAIN_MENU_RELOAD;
        sup.wanted_state = SUPERVISOR_STATE_GAME_MANAGER;
        host.title_registrations.clear();
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.cur_state, SUPERVISOR_STATE_MAIN_MENU);
        assert_eq!(host.title_registrations, vec![1]);
        // GAME_TO_MAIN_MENU_RELOAD -> MAIN_MENU + title mode 1.
        sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_GAME_TO_MAIN_MENU_RELOAD;
        sup.wanted_state = SUPERVISOR_STATE_GAME_MANAGER;
        host.title_registrations.clear();
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.cur_state, SUPERVISOR_STATE_MAIN_MENU);
        assert_eq!(host.title_registrations, vec![1]);
        // GAME_MANAGER ending cur ending registers ending.
        sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_ENDING;
        sup.wanted_state = SUPERVISOR_STATE_GAME_MANAGER;
        let endings = host.ending_registrations;
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(host.ending_registrations, endings + 1);
        // ENDING wanted with cur MAIN_MENU -> title.
        sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_MAIN_MENU;
        sup.wanted_state = SUPERVISOR_STATE_ENDING;
        host.title_registrations.clear();
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(host.title_registrations, vec![0]);
        // ENDING wanted with cur EXIT ->4; MAIN_MENU_RELOAD -> title 1.
        sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_EXIT;
        sup.wanted_state = SUPERVISOR_STATE_ENDING;
        assert_eq!(sup.on_update(&mut host, &mut rng), 4);
        sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_MAIN_MENU_RELOAD;
        sup.wanted_state = SUPERVISOR_STATE_ENDING;
        host.title_registrations.clear();
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.cur_state, SUPERVISOR_STATE_MAIN_MENU);
        assert_eq!(host.title_registrations, vec![1]);
        // Service preloaded failure -> 4.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        host.service_preloaded = 1;
        assert_eq!(sup.on_update(&mut host, &mut rng), 4);
        host.service_preloaded = 0;
        // Startup thread states.
        sup.startup_thread_state = 2;
        assert_eq!(sup.on_update(&mut host, &mut rng), 4);
        sup.startup_thread_state = 1;
        sup.subthread_active = 1;
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        sup.subthread_active = 0;
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.startup_thread_state, 0);
        // Close flag without subthread -> 4.
        sup.flags |= 0x80;
        assert_eq!(sup.on_update(&mut host, &mut rng), 4);
        // Screen effect counter decrements and calls host.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.screen_effect_counter = 2;
        assert_eq!(sup.on_update(&mut host, &mut rng), 1);
        assert_eq!(sup.screen_effect_counter, 1);
        // Title registration failure ->4.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.cur_state = SUPERVISOR_STATE_MAIN_MENU;
        sup.wanted_state = SUPERVISOR_STATE_INIT;
        host.title_fail = true;
        assert_eq!(sup.on_update(&mut host, &mut rng), 4);
        host.title_fail = false;
        // Version mismatch at cadence ->4.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 0;
        sup.calc_count = 3998;
        sup.version_data = Some(b"0150a 1 2\n".to_vec());
        assert_eq!(sup.on_update(&mut host, &mut rng), 4);
        // Network active + subthread waits returns 3; service preloaded etc.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.network.active = 1;
        sup.running_subthread_handle = false;
        sup.network.connection_state = NETWORK_SESSION_HOST_WAIT;
        sup.network.peer_ids = [1, 0]; // remote 0 => wait
        sup.network.join_mode = 0;
        let mut host = MockHost::new();
        host.now_values = vec![0, 0, 0, 0, 0, 0];
        assert_eq!(sup.on_update(&mut host, &mut rng), 3);
    }

    #[test]
    fn startup_deleted_threads_draw_main_and_loading_fps_helpers() {
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = MockHost::new();
        // Thread start/close waits with sleep and clears state.
        host.subthread_wait_failures = 2;
        assert_eq!(sup.thread_start(&mut host), 0);
        assert!(sup.running_subthread_handle);
        assert_eq!(sup.subthread_active, 1);
        sup.thread_close(&mut host);
        assert!(!sup.running_subthread_handle);
        assert_eq!(host.subthread_waits, 3);
        assert_eq!(host.sleep_calls, vec![1, 1]);
        assert_eq!(sup.subthread_close_request_active, 0);
        sup.thread_close_view();
        assert_eq!(sup.subthread_active, 0);
        // Spawn failure returns -1 but still sets subthreadActive.
        host.spawn_ok = false;
        assert_eq!(sup.thread_start(&mut host), -1);
        assert_eq!(sup.subthread_active, 1);

        // DrawMain surfaces/text fade.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.initialize_viewports();
        let mut host = MockHost::new();
        sup.loading_vms_have_been_setup = 0;
        host.create_surface = true;
        assert_eq!(sup.draw_main(&mut host), 1);
        assert_eq!(host.released_surfaces, vec![8]);
        sup.loading_vms_have_been_setup = 1;
        assert_eq!(sup.draw_main(&mut host), 1);
        assert!(host.draw_calls.iter().any(|c| c.starts_with("copy:8")));
        sup.loading_vms_have_been_setup = 5;
        assert_eq!(sup.draw_main(&mut host), 1);
        assert_eq!(sup.loading_vms_have_been_setup, 6);
        assert_eq!(host.ascii_scale, vec![(0.5, 0.5), (1.0, 1.0)]);
        assert!(!host.loading_alpha.is_empty());
        sup.loading_vms_have_been_setup = 65;
        assert_eq!(sup.draw_main(&mut host), 1);
        assert_eq!(sup.loading_vms_have_been_setup, 5);
        // DrawFps draws network VM when network_busy/drawFpsVm nonzero.
        sup.network_busy = 1;
        sup.network_message_vm = Some(AnmVm::default());
        assert_eq!(sup.draw_fps(&mut host), 1);
        assert_eq!(host.network_vm_draws, 1);
        assert_eq!(host.d3d_viewports.last(), Some(&Viewport::new(0, 0, 640, 480)));
        sup.network_busy = 0;
        assert_eq!(sup.draw_fps(&mut host), 1);
        assert_eq!(host.network_vm_draws, 1);

        // Direct startup error-path tests.
        struct FailHost {
            fail: usize,
            logs: Vec<String>,
        }
        impl SupervisorHost for FailHost {
            fn log(&mut self, message: &str) {
                self.logs.push(message.to_owned());
            }
            fn register_ascii_manager_startup(&mut self) -> i32 {
                i32::from(self.fail == 0)
            }
            fn preload_etama_startup(&mut self) -> i32 {
                i32::from(self.fail == 1)
            }
            fn preload_front_startup(&mut self) -> i32 {
                i32::from(self.fail == 2)
            }
            fn sound_load_fmt(&mut self, _path: &str) -> bool {
                self.fail != 3
            }
            fn ensure_midi_output(&mut self) -> bool {
                false
            }
            fn set_game_side_characters(&mut self, _a: i32, _b: i32) {}
            fn spawn_subthread(&mut self) -> bool {
                true
            }
            fn setup_vertex_buffer(&mut self) {}
            fn create_text_buffer(&mut self) {}
            fn create_dummy_midi_timer(&mut self) -> bool {
                false
            }
            fn start_dummy_midi_timer(&mut self) {}
            fn sound_init_buffers(&mut self) {}
            fn set_network_vm_sprite(&mut self, _vm: &mut AnmVm, _s: usize) {}
            fn initialize_score_data_startup(&mut self) {}
            fn sound_bgm_base_offset(&mut self) -> u32 {
                0
            }
            fn sound_start_bgm(&mut self, _f: &str) {}
            fn sound_set_current_bgm_file(&mut self, _f: &str) {}
            fn sound_set_volumes(&mut self, _a: i8, _b: i8, _c: i32) {}
        }
        impl FailHost {
            fn new(fail: usize) -> Self {
                Self { fail, logs: Vec::new() }
            }
        }
        for (fail, needle) in [
            (0, "文字の初期化"),
            (1, "敵弾の初期化"),
            (2, "表示物の初期化"),
            (3, "BGM の初期化"),
        ] {
            let mut sup = Supervisor::new();
            init_config(&mut sup);
            let mut host = FailHost::new(fail);
            sup.startup_thread(&mut host);
            assert_eq!(sup.startup_thread_state, 2);
            assert_eq!(sup.flags & 0x80, 0x80);
            assert!(host.logs.iter().any(|l| l.contains(needle)), "{needle}");
        }
        // If close requested during startup failure, early return without error.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        let mut host = FailHost::new(0);
        sup.subthread_close_request_active = 1;
        sup.startup_thread(&mut host);
        assert_eq!(sup.startup_thread_state, 0);
        assert!(host.logs.iter().all(|l| !l.contains("文字の初期化")));
        // Deleted callback calls every cleanup hook.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        sup.config.music_mode = 2;
        sup.midi_output_present = true;
        sup.version_data = Some(vec![1]);
        sup.network_message_vm = Some(AnmVm::default());
        sup.dummy_midi_timer_present = true;
        let mut host = MockHost::new();
        assert_eq!(sup.deleted_callback(&mut host), 0);
        assert!(sup.version_data.is_none());
        assert!(sup.network_message_vm.is_none());
        assert_eq!(host.midi_play_file_calls, vec![30]);
        assert_eq!(host.release_text_buffers, 1);
        assert_eq!(host.release_archive, 1);
        assert_eq!(host.save_score, 1);
        assert_eq!(host.release_etama, 1);
        assert_eq!(host.release_subsystem, 1);
        assert_eq!(host.dummy_timer_stopped, 1);
        assert_eq!(host.release_dinput_releases, 1);
        assert!(host.released_anm_slots.contains(&0));
        assert!(host.released_anm_slots.contains(&2));
        // Register chain resets state and logs.
        let mut sup = Supervisor::new();
        let mut host = MockHost::new();
        sup.wanted_state = 7;
        sup.cur_state = 7;
        sup.calc_count = 9;
        sup.register_chain(&mut host);
        assert_eq!(sup.wanted_state, 0);
        assert_eq!(sup.cur_state, -1);
        assert_eq!(sup.calc_count, 0);
        assert_eq!(host.logs.len(), 1);
    }

    #[test]
    fn network_message_thunk_and_controller_mapping_conversion() {
        let mut state = SupervisorNetworkState::new();
        let mut host = crate::core::network::NetworkHost::default();
        state.local_side = 0;
        let event = NetworkEvent::CreatePlayer {
            dpnid: 77,
            local: true,
        };
        assert_eq!(supervisor_network_message_thunk(&mut state, &mut host, &event), 0);
        assert_eq!(state.peer_ids[0], 77);
        let mut cfg = GameConfig::initialize();
        cfg.bindings[0].words[0] = 123;
        let bset = controller_binding_set(&cfg);
        assert_eq!(bset.primary[0].words[0], 123);
        assert_eq!(bset.secondary[0].words[0], 0);
        let mut input = ReplayInputState::new();
        apply_mapping_to_replay_input(&mut input, &cfg);
        assert_eq!(input.key_codes58[0], 123);
        // game speed / BMG unlock out-of-range guards.
        let mut sup = Supervisor::new();
        init_config(&mut sup);
        assert_eq!(sup.load_music(999, &mut MockHost::new()), 1);
    }
}
