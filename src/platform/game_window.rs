//! TH09 `GameWindow` host state, timing, render/present decisions, window
//! messages, single-instance check and `.lnk` shortcut resolution.
//!
//! The Windows HWND/Direct3D/COM layer is replaced by the Wayland/wgpu host:
//! `CreateGameWindow` maps to winit window attributes, render-state changes
//! are applied by the wgpu pipeline, single-instance ownership uses an
//! abstract Unix socket instead of a named kernel mutex, and shortcut targets
//! are read from the Shell Link binary format instead of `IShellLink::GetPath`.

use std::path::Path;
use std::sync::OnceLock;
use std::time::Instant;

pub const WINDOW_FLAG_CLOSE_REQUESTED: u32 = 0x80;
pub const WINDOW_FLAG_NO_STARTUP_TITLE: u32 = 0x40;

pub const WM_CLOSE: u32 = 0x0010;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_ACTIVATEAPP: u32 = 0x001c;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const MIDI_HEADER_DONE: u32 = 969;

pub const WINDOW_CLASS_NAME: &str = "BASE";
pub const CLIENT_WIDTH: i32 = 640;
pub const CLIENT_HEIGHT: i32 = 480;
pub const MAX_PATH: usize = 260;
pub const FRAME_STEP: f64 = 1.0 / 60.0;

const DEFAULT_SHELL_LINK_CLSID: [u8; 16] = [
    0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46,
];

/// `GameWindow` (0x44-byte native state): window/activity flags, redraw
/// frameskip counter, performance counter frequency, startup path flag,
/// power settings and the three frame timestamps.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GameWindow {
    pub window: u32,
    pub window_is_closing: i32,
    pub is_active: i32,
    pub is_inactive: i32,
    pub frames_since_redraw: i8,
    pub performance_frequency_low: u32,
    pub startup_path_differs: bool,
    pub screen_saver_active: i32,
    pub low_power_active: i32,
    pub power_off_active: i32,
    pub current_timestamp: f64,
    pub last_timestamp: f64,
    pub last_frame_time: f64,
}

impl GameWindow {
    /// `GameWindow::GameWindow`: zero all fields.
    pub fn new() -> Self {
        Self::default()
    }

    /// WinMain initializes the QueryPerformanceCounter frequency.
    pub fn init_performance_frequency(&mut self) {
        self.performance_frequency_low = 1_000_000_000;
    }

    /// `GameWindow::GetTimestamp` arithmetic for an explicit counter low
    /// dword/frequency low dword. Counter seconds are divided as `f64`;
    /// the `timeGetTime` fallback is a float millisecond value times `0.001f`.
    pub fn timestamp_from_counter(counter_low: u32, frequency_low: u32) -> f64 {
        if frequency_low != 0 {
            f64::from(counter_low) / f64::from(frequency_low)
        } else {
            f64::from(millis_since_epoch() as f32 * 0.001_f32)
        }
    }

    /// `GameWindow::GetTimestamp`: monotonic counter or system-millisecond
    /// fallback when no performance frequency is available.
    pub fn get_timestamp(&self) -> f64 {
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        let origin = *ORIGIN.get_or_init(Instant::now);
        let counter_low = Instant::now()
            .saturating_duration_since(origin)
            .as_nanos() as u32;
        Self::timestamp_from_counter(counter_low, self.performance_frequency_low)
    }

    /// `GameWindow::Render` frame-decision state machine. `host` supplies
    /// `GetTimestamp` calls and the supervisor/chain callbacks in native order;
    /// returns 0 normally, 1 on calc-chain 0, 2 on calc-chain -1.
    pub fn render(
        &mut self,
        frameskip_config: u8,
        host: &mut dyn RenderHost,
    ) -> i32 {
        self.current_timestamp = host.timestamp();
        if self.last_timestamp > self.current_timestamp {
            self.last_frame_time = self.current_timestamp;
        }
        self.last_timestamp = self.current_timestamp;

        if self.last_frame_time < self.current_timestamp {
            while self.last_frame_time < self.current_timestamp {
                self.last_frame_time += FRAME_STEP;
            }

            host.flush_vertex_buffer();
            host.configure_screen_viewport();

            let calc_result = host.run_calc_chain();
            host.process_sound_queues();

            if calc_result == 0 {
                host.thread_close();
                return 1;
            }
            if calc_result == -1 {
                host.thread_close();
                return 2;
            }

            // Native signed-byte increments wrap at 8 bits.
            self.frames_since_redraw = self.frames_since_redraw.wrapping_add(1);
            if i32::from(frameskip_config) < i32::from(self.frames_since_redraw) {
                host.draw_main();
                self.frames_since_redraw = 0;
            }

            self.current_timestamp = host.timestamp();
            host.present();
        } else {
            host.sleep();
        }
        0
    }

    /// `GameWindow::Present` state/effects: failed-present reset countdown,
    /// capture servicing, snapshot hotkey `0x800` and transition countdown.
    pub fn present(
        &mut self,
        present_failed: bool,
        snapshot_pressed: bool,
        state: &mut PresentState,
        snapshot_exists: &mut dyn FnMut(&str) -> bool,
    ) -> PresentEffects {
        let mut effects = PresentEffects::default();
        if present_failed {
            effects.release_surfaces = true;
            effects.reset_device = true;
            effects.reset_render_state = true;
            state.screen_transition_countdown = 2;
        }

        effects.service_capture_requests = true;

        if snapshot_pressed && (state.volatile_flags & 0x400) == 0 {
            effects.mkdir_snapshot = true;
            for i in 0..1000 {
                let path = format!("snapshot/th{i:03}.bmp");
                if !snapshot_exists(&path) {
                    effects.snapshot_path = Some(path);
                    break;
                }
            }
        }

        if state.screen_transition_countdown != 0 && state.in_game_menu == 0 {
            // Native decrements a 32-bit DWORD with wrapping.
            state.screen_transition_countdown =
                state.screen_transition_countdown.wrapping_sub(1);
        }
        effects
    }

    /// `GameWindowProc`/`DefWindowProc`: message handling for the window
    /// state and cursor. Default messages return 0 like `DefWindowProcA`.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub fn handle_message(
        &mut self,
        message: u32,
        w_param: usize,
        l_param: usize,
        windowed: bool,
        supervisor_flags: &mut u32,
        cursor: &mut CursorState,
        midi_unprepare: Option<&mut dyn FnMut(usize)>,
    ) -> isize {
        match message {
            WM_ERASEBKGND => 1,
            MIDI_HEADER_DONE => {
                if let Some(cb) = midi_unprepare {
                    cb(l_param);
                }
                0
            }
            WM_ACTIVATEAPP => {
                let active = w_param != 0;
                self.is_active = i32::from(active);
                self.is_inactive = i32::from(!active);
                0
            }
            WM_SETCURSOR => {
                if !windowed {
                    if self.is_inactive != 0 {
                        cursor.visible = true;
                        cursor.arrow = true;
                    } else {
                        cursor.visible = false;
                        cursor.arrow = false;
                    }
                } else {
                    cursor.visible = true;
                    cursor.arrow = true;
                }
                1
            }
            WM_CLOSE => {
                *supervisor_flags |= WINDOW_FLAG_CLOSE_REQUESTED;
                1
            }
            _ => 0,
        }
    }
}

fn millis_since_epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub trait RenderHost {
    fn timestamp(&mut self) -> f64;
    fn flush_vertex_buffer(&mut self) {}
    fn configure_screen_viewport(&mut self) {}
    fn run_calc_chain(&mut self) -> i32 {
        1
    }
    fn process_sound_queues(&mut self) {}
    fn thread_close(&mut self) {}
    fn draw_main(&mut self) {}
    fn present(&mut self) {}
    fn sleep(&mut self) {}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CursorState {
    pub visible: bool,
    pub arrow: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresentState {
    pub screen_transition_countdown: u32,
    pub in_game_menu: i32,
    pub volatile_flags: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PresentEffects {
    pub release_surfaces: bool,
    pub reset_device: bool,
    pub reset_render_state: bool,
    pub service_capture_requests: bool,
    pub mkdir_snapshot: bool,
    pub snapshot_path: Option<String>,
}

/// `ActivateGameWindow`: Wayland compositor activation request replacing the
/// Win32 foreground-thread attach/timeout dance.
#[cfg(feature = "vulkan")]
pub fn activate_game_window(window: &winit::window::Window) {
    window.focus_window();
    log::debug!("activated game window through compositor focus request");
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WindowFrameMetrics {
    pub frame_x: i32,
    pub frame_y: i32,
    pub caption: i32,
}

/// `CreateGameWindow`: create/initialize the `GameWindow` global state and
/// compute the outer window size. The actual Wayland window is created by
/// winit (`app::window_attrs`).
pub fn create_game_window(
    handle: Option<u32>,
    is_windowed: bool,
    metrics: WindowFrameMetrics,
) -> (GameWindow, i32, i32, i32) {
    let mut window = GameWindow::new();
    window.is_active = 1;
    window.is_inactive = 0;
    window.window = handle.unwrap_or(0);
    let (width, height) = if is_windowed {
        (
            CLIENT_WIDTH + metrics.frame_x * 2,
            CLIENT_HEIGHT + metrics.frame_y * 2 + metrics.caption,
        )
    } else {
        (CLIENT_WIDTH, CLIENT_HEIGHT)
    };
    let result = i32::from(handle.is_none());
    (window, result, width, height)
}

/// `ResetRenderState`: apply the fixed TH09 D3D8 render/texture-stage state
/// table. The wgpu pipeline already uses these fixed states; this snapshot is
/// kept as the translated state contract and for tests.
pub fn reset_render_state(
    fog_disabled: bool,
    raster_caps: u32,
    state: &mut RenderState,
) -> ResetRenderStateEffects {
    state.z_enable = true;
    state.lighting = false;
    state.cull_mode = CullMode::None;
    state.alpha_blend_enable = true;
    state.shade_mode = ShadeMode::Gouraud;
    state.src_blend = BlendFactor::SrcAlpha;
    state.dest_blend = BlendFactor::InvSrcAlpha;
    state.z_func = CompareFunc::Always;
    state.alpha_test_enable = true;
    state.alpha_ref = 4;
    state.alpha_func = CompareFunc::GreaterEqual;
    state.fog_enable = !fog_disabled;
    state.fog_density = 1.0;
    state.fog_table_mode = FogMode::None;
    state.fog_vertex_mode = FogMode::Linear;
    state.fog_color = 0xffa0_a0a0;
    state.fog_start = 1000.0;
    state.fog_end = 5000.0;

    // Preserve the native condition `(RasterCaps | D3DPRASTERCAPS_ANTIALIASEDGES)`,
    // which is always nonzero because the mask bit is nonzero.
    const D3DRASTERCAPS_ANTIALIASEDGES: u32 = 0x0000_2000;
    state.edge_antialias = false;
    let _always_true = raster_caps | D3DRASTERCAPS_ANTIALIASEDGES;
    state.multisample_antialias = false;
    state.texture_stage = TextureStageState::default();
    ResetRenderStateEffects {
        clear_blend_mode: true,
        clear_color_op: true,
        clear_vertex_shader: true,
        clear_texture: true,
        clear_camera_settings: true,
        background_sky_fog_needs_setup: true,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CullMode {
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShadeMode {
    Gouraud,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendFactor {
    SrcAlpha,
    InvSrcAlpha,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareFunc {
    Always,
    GreaterEqual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FogMode {
    None,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexOp {
    Modulate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TexArg {
    Texture,
    TFactor,
    Diffuse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    None,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddressMode {
    Wrap,
    Clamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureStageState {
    pub alpha_op: TexOp,
    pub alpha_arg1: TexArg,
    pub alpha_arg2: TexArg,
    pub color_op: TexOp,
    pub color_arg1: TexArg,
    pub color_arg2: TexArg,
    pub mip_filter: Filter,
    pub mag_filter: Filter,
    pub min_filter: Filter,
    pub texture_transform_flags: u32,
    pub address_w: AddressMode,
    pub address_u: AddressMode,
    pub address_v: AddressMode,
}

impl Default for TextureStageState {
    fn default() -> Self {
        Self {
            alpha_op: TexOp::Modulate,
            alpha_arg1: TexArg::Texture,
            alpha_arg2: TexArg::TFactor,
            color_op: TexOp::Modulate,
            color_arg1: TexArg::Texture,
            color_arg2: TexArg::Diffuse,
            mip_filter: Filter::None,
            mag_filter: Filter::Linear,
            min_filter: Filter::Linear,
            texture_transform_flags: 2,
            address_w: AddressMode::Clamp,
            address_u: AddressMode::Wrap,
            address_v: AddressMode::Wrap,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RenderState {
    pub z_enable: bool,
    pub lighting: bool,
    pub cull_mode: CullMode,
    pub alpha_blend_enable: bool,
    pub shade_mode: ShadeMode,
    pub src_blend: BlendFactor,
    pub dest_blend: BlendFactor,
    pub z_func: CompareFunc,
    pub alpha_test_enable: bool,
    pub alpha_ref: u32,
    pub alpha_func: CompareFunc,
    pub fog_enable: bool,
    pub fog_density: f32,
    pub fog_table_mode: FogMode,
    pub fog_vertex_mode: FogMode,
    pub fog_color: u32,
    pub fog_start: f32,
    pub fog_end: f32,
    pub edge_antialias: bool,
    pub multisample_antialias: bool,
    pub texture_stage: TextureStageState,
}

impl Default for RenderState {
    fn default() -> Self {
        Self {
            z_enable: false,
            lighting: true,
            cull_mode: CullMode::None,
            alpha_blend_enable: false,
            shade_mode: ShadeMode::Gouraud,
            src_blend: BlendFactor::SrcAlpha,
            dest_blend: BlendFactor::InvSrcAlpha,
            z_func: CompareFunc::Always,
            alpha_test_enable: false,
            alpha_ref: 0,
            alpha_func: CompareFunc::Always,
            fog_enable: false,
            fog_density: 0.0,
            fog_table_mode: FogMode::None,
            fog_vertex_mode: FogMode::None,
            fog_color: 0,
            fog_start: 0.0,
            fog_end: 0.0,
            edge_antialias: true,
            multisample_antialias: true,
            texture_stage: TextureStageState::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResetRenderStateEffects {
    pub clear_blend_mode: bool,
    pub clear_color_op: bool,
    pub clear_vertex_shader: bool,
    pub clear_texture: bool,
    pub clear_camera_settings: bool,
    pub background_sky_fog_needs_setup: bool,
}

/// Shell Link (`MS-SHLLINK`) target extraction: `ResolveShortcut` without the
/// Windows COM shell. Local base path + common suffix from `LinkInfo`, or the
/// relative path string joined to the link directory.
pub fn parse_shell_link_target(bytes: &[u8], link_dir: Option<&Path>) -> Option<String> {
    if bytes.len() < 0x4c {
        return None;
    }
    let header_size = le_u32(bytes, 0)? as usize;
    if header_size != 0x4c || bytes.get(4..20)? != DEFAULT_SHELL_LINK_CLSID {
        return None;
    }
    let flags = le_u32(bytes, 20)?;
    let is_unicode = flags & 0x80 != 0;
    let mut cursor = 0x4cusize;

    if flags & 0x1 != 0 {
        let id_list_size = usize::from(le_u16(bytes, cursor)?);
        cursor = cursor.checked_add(2 + id_list_size)?;
    }
    if flags & 0x2 != 0 {
        let link_info = cursor;
        let total_size = le_u32(bytes, link_info)? as usize;
        let info_header = le_u32(bytes, link_info + 4)? as usize;
        if info_header < 0x1c || link_info.checked_add(total_size)? > bytes.len() {
            return None;
        }
        let info_flags = le_u32(bytes, link_info + 8)?;
        let local_ansi_off = le_u32(bytes, link_info + 16)? as usize;
        let suffix_ansi_off = le_u32(bytes, link_info + 24)? as usize;
        let local_wide_off = if info_header >= 0x24 {
            le_u32(bytes, link_info + 28)? as usize
        } else {
            0
        };
        let suffix_wide_off = if info_header >= 0x24 {
            le_u32(bytes, link_info + 32)? as usize
        } else {
            0
        };

        let base = if info_flags & 0x1 != 0 {
            if is_unicode && local_wide_off != 0 {
                utf16_z(bytes, link_info + local_wide_off)
            } else if local_ansi_off != 0 {
                ansi_z(bytes, link_info + local_ansi_off)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(mut target) = base {
            let suffix = if is_unicode && suffix_wide_off != 0 {
                utf16_z(bytes, link_info + suffix_wide_off)
            } else if suffix_ansi_off != 0 {
                ansi_z(bytes, link_info + suffix_ansi_off)
            } else {
                None
            };
            if let Some(suffix) = suffix
                && !suffix.is_empty()
            {
                if !target.is_empty() && !target.ends_with(['\\', '/']) {
                    target.push('\\');
                }
                target.push_str(&suffix);
            }
            if !target.is_empty() {
                return Some(target);
            }
        }
        cursor = link_info.checked_add(total_size)?;
    }

    // Optional StringData: count + length-prefixed entries. Entry 1 is the
    // relative path; entries are Name, RelativePath, WorkingDir, Arguments, IconLocation.
    if cursor + 2 <= bytes.len() {
        let count = usize::from(le_u16(bytes, cursor)?);
        cursor += 2;
        let mut relative = None;
        for index in 0..count {
            if cursor + 2 > bytes.len() {
                break;
            }
            let chars = usize::from(le_u16(bytes, cursor)?);
            cursor += 2;
            let byte_len = if is_unicode {
                chars.checked_mul(2)?
            } else {
                chars
            };
            let entry = bytes.get(cursor..cursor.checked_add(byte_len)?)?;
            cursor += byte_len;
            if index == 1 {
                relative = Some(if is_unicode {
                    decode_utf16(entry)
                } else {
                    String::from_utf8_lossy(entry).into_owned()
                });
            }
        }
        if let Some(rel) = relative
            && !rel.is_empty()
        {
            let normalized = rel.replace('\\', "/");
            if let Some(dir) = link_dir {
                let joined = dir.join(&normalized);
                return Some(joined.to_string_lossy().replace('\\', "/"));
            }
            return Some(rel);
        }
    }

    None
}

fn le_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    let b = bytes.get(offset..offset + 2)?;
    Some(u16::from_le_bytes([b[0], b[1]]))
}

fn le_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let b = bytes.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn ansi_z(bytes: &[u8], offset: usize) -> Option<String> {
    let tail = bytes.get(offset..)?;
    let end = tail.iter().position(|&b| b == 0).unwrap_or(tail.len());
    Some(String::from_utf8_lossy(&tail[..end]).into_owned())
}

fn utf16_z(bytes: &[u8], offset: usize) -> Option<String> {
    let tail = bytes.get(offset..)?;
    let mut units = Vec::new();
    for c in tail.as_chunks::<2>().0 {
        let v = u16::from_le_bytes(*c);
        if v == 0 {
            break;
        }
        units.push(v);
    }
    Some(decode_utf16_units(&units))
}

fn decode_utf16(entry: &[u8]) -> String {
    let units: Vec<u16> = entry
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    decode_utf16_units(&units)
}

fn decode_utf16_units(units: &[u16]) -> String {
    char::decode_utf16(units.iter().copied())
        .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

fn extension_is_lnk(path: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("lnk"))
}

/// `ResolveShortcut`: resolve one `.lnk` file to its target, bounded by
/// `destination_size` characters like the native destination buffer.
pub fn resolve_shortcut(shortcut_path: &Path, destination_size: usize) -> Option<String> {
    if destination_size == 0 {
        return None;
    }
    let bytes = std::fs::read(shortcut_path).ok()?;
    let target = parse_shell_link_target(&bytes, shortcut_path.parent())?;
    if target.len() >= destination_size {
        return None;
    }
    Some(target)
}

/// Exclusive instance lock backed by a Linux abstract Unix socket. The kernel
/// releases the name automatically on process exit (named mutex equivalent).
#[derive(Debug)]
pub struct InstanceLock {
    _listener: std::os::unix::net::UnixListener,
}

impl InstanceLock {
    pub fn acquire(name: &[u8]) -> std::io::Result<Self> {
        use std::os::linux::net::SocketAddrExt;
        use std::os::unix::net::{SocketAddr, UnixListener};
        let addr = SocketAddr::from_abstract_name(name)?;
        let listener = UnixListener::bind_addr(&addr)?;
        Ok(Self { _listener: listener })
    }
}

pub struct RunningInstanceCheck {
    pub result: i32,
    pub lock: Option<InstanceLock>,
    pub startup_path_differs: bool,
    pub supervisor_flags: u32,
}

const ALREADY_RUNNING_FATAL: &str = "二つは起動できません\r\n";

/// `CheckForRunningGameInstance` parameterized for deterministic tests:
/// acquire the instance lock, optionally resolve a startup `.lnk`/title path
/// against the module filename, and update the startup flag bit `0x40`.
pub fn check_for_running_game_instance_with(
    window: &mut GameWindow,
    supervisor_flags: &mut u32,
    instance_name: &[u8],
    module_filename: &str,
    startup_title: Option<&str>,
    exists: &mut dyn FnMut(&str) -> bool,
) -> RunningInstanceCheck {
    let lock = match InstanceLock::acquire(instance_name) {
        Ok(lock) => lock,
        Err(e) => {
            log::error!("{}", ALREADY_RUNNING_FATAL.trim_end());
            if e.kind() != std::io::ErrorKind::AddrInUse {
                log::warn!("instance lock: {e}");
            }
            return RunningInstanceCheck {
                result: -1,
                lock: None,
                startup_path_differs: false,
                supervisor_flags: *supervisor_flags,
            };
        }
    };

    let mut startup_path_differs = window.startup_path_differs;
    match startup_title {
        Some(title) => {
            let has_extension = title.rsplit_once('.').is_some();
            if exists(title) && has_extension {
                let mut resolved = title.to_owned();
                if extension_is_lnk(title) {
                    let path = Path::new(title);
                    for _ in 0..16 {
                        let Some(next) = resolve_shortcut(path, MAX_PATH) else {
                            break;
                        };
                        resolved = next;
                        if !extension_is_lnk(&resolved) {
                            break;
                        }
                    }
                }
                if resolved != module_filename {
                    startup_path_differs = true;
                    window.startup_path_differs = true;
                }
            }
            *supervisor_flags &= !WINDOW_FLAG_NO_STARTUP_TITLE;
        }
        None => {
            *supervisor_flags |= WINDOW_FLAG_NO_STARTUP_TITLE;
        }
    }

    RunningInstanceCheck {
        result: 0,
        lock: Some(lock),
        startup_path_differs,
        supervisor_flags: *supervisor_flags,
    }
}

/// `CheckForRunningGameInstance`: Linux host wrapper using the executable
/// path and no console startup title (Wayland launch).
pub fn check_for_running_game_instance(
    window: &mut GameWindow,
    supervisor_flags: &mut u32,
) -> RunningInstanceCheck {
    let module_filename = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut exists = |path: &str| Path::new(path).exists();
    check_for_running_game_instance_with(
        window,
        supervisor_flags,
        b"Touhou 08 App",
        &module_filename,
        None,
        &mut exists,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MockHost {
        times: Vec<f64>,
        events: Vec<&'static str>,
        calc_result: i32,
    }

    impl RenderHost for MockHost {
        fn timestamp(&mut self) -> f64 {
            self.events.push("timestamp");
            if self.times.is_empty() {
                0.0
            } else {
                self.times.remove(0)
            }
        }
        fn flush_vertex_buffer(&mut self) {
            self.events.push("flush_vertex_buffer");
        }
        fn configure_screen_viewport(&mut self) {
            self.events.push("configure_screen_viewport");
        }
        fn run_calc_chain(&mut self) -> i32 {
            self.events.push("run_calc_chain");
            self.calc_result
        }
        fn process_sound_queues(&mut self) {
            self.events.push("process_sound_queues");
        }
        fn thread_close(&mut self) {
            self.events.push("thread_close");
        }
        fn draw_main(&mut self) {
            self.events.push("draw_main");
        }
        fn present(&mut self) {
            self.events.push("present");
        }
        fn sleep(&mut self) {
            self.events.push("sleep");
        }
    }

    #[test]
    fn timestamp_counter_and_fallback_arithmetic() {
        assert_eq!(
            GameWindow::timestamp_from_counter(500, 1000),
            0.5
        );
        assert_eq!(
            GameWindow::timestamp_from_counter(1_500_000, 1_000_000_000),
            0.0015
        );
        let mut window = GameWindow::new();
        assert_eq!(window.performance_frequency_low, 0);
        window.init_performance_frequency();
        assert_eq!(window.performance_frequency_low, 1_000_000_000);
        let first = window.get_timestamp();
        let second = window.get_timestamp();
        assert!(second >= first);
        let fallback = GameWindow::timestamp_from_counter(123, 0);
        assert!(fallback >= 0.0);
    }

    #[test]
    fn render_timing_frameskip_present_and_calc_exit_paths() {
        let mut window = GameWindow::new();
        // lastFrameTime == currentTimestamp: sleep branch.
        let mut host = MockHost {
            times: vec![0.0],
            calc_result: 1,
            ..Default::default()
        };
        assert_eq!(window.render(0, &mut host), 0);
        assert_eq!(host.events, vec!["timestamp", "sleep"]);

        // Frame at 1/60: lastFrameTime advances to 1/60, runs chain, draws
        // only once framesSinceRedraw passes frameskipConfig (0).
        let mut host = MockHost {
            times: vec![FRAME_STEP, FRAME_STEP],
            calc_result: 1,
            ..Default::default()
        };
        assert_eq!(window.render(0, &mut host), 0);
        assert_eq!(window.frames_since_redraw, 0);
        assert_eq!(window.last_frame_time, FRAME_STEP);
        assert_eq!(
            host.events,
            vec![
                "timestamp",
                "flush_vertex_buffer",
                "configure_screen_viewport",
                "run_calc_chain",
                "process_sound_queues",
                "draw_main",
                "timestamp",
                "present",
            ]
        );
        assert_eq!(window.last_timestamp, FRAME_STEP);

        // frameskipConfig 1 skips this draw (counter 1 not > 1).
        let mut host = MockHost {
            times: vec![2.0 * FRAME_STEP, 2.0 * FRAME_STEP],
            calc_result: 1,
            ..Default::default()
        };
        assert_eq!(window.render(1, &mut host), 0);
        assert_eq!(window.frames_since_redraw, 1);
        assert!(!host.events.contains(&"draw_main"));

        // Native timestamp going backward resets lastFrameTime to now, so
        // the frame-time branch sleeps instead of running a frame.
        window.last_timestamp = 100.0;
        window.last_frame_time = 100.0;
        let mut host = MockHost {
            times: vec![3.0 * FRAME_STEP],
            calc_result: 1,
            ..Default::default()
        };
        assert_eq!(window.render(1, &mut host), 0);
        assert_eq!(window.last_frame_time, 3.0 * FRAME_STEP);
        assert!(host.events.contains(&"sleep"));
        assert!(!host.events.contains(&"run_calc_chain"));

        // calcResult 0 / -1 close the thread and return 1 / 2.
        let mut host = MockHost {
            times: vec![10.0],
            calc_result: 0,
            ..Default::default()
        };
        assert_eq!(window.render(0, &mut host), 1);
        assert!(host.events.contains(&"thread_close"));
        assert!(!host.events.contains(&"present"));
        let mut host = MockHost {
            times: vec![11.0],
            calc_result: -1,
            ..Default::default()
        };
        assert_eq!(window.render(0, &mut host), 2);
        assert!(host.events.contains(&"thread_close"));

        // Signed-byte wrap: 127 increments to -128, so frameskip 0 still
        // skips drawing (0 < -128 is false) and leaves the wrapped value.
        window.last_timestamp = 0.0;
        window.last_frame_time = 0.0;
        window.frames_since_redraw = 127;
        let mut host = MockHost {
            times: vec![20.0, 20.0],
            calc_result: 1,
            ..Default::default()
        };
        assert_eq!(window.render(0, &mut host), 0);
        assert_eq!(window.frames_since_redraw, -128);
        assert!(!host.events.contains(&"draw_main"));
    }

    #[test]
    fn present_snapshot_countdown_and_failed_device_reset() {
        let mut window = GameWindow::new();
        let mut state = PresentState {
            screen_transition_countdown: 0,
            in_game_menu: 0,
            volatile_flags: 0,
        };
        let mut tried = Vec::new();
        let effects = window.present(
            true,
            true,
            &mut state,
            &mut |path| {
                tried.push(path.to_owned());
                path == "snapshot/th000.bmp" || path == "snapshot/th001.bmp"
            },
        );
        assert!(effects.release_surfaces && effects.reset_device && effects.reset_render_state);
        assert!(effects.service_capture_requests);
        assert!(effects.mkdir_snapshot);
        assert_eq!(effects.snapshot_path.as_deref(), Some("snapshot/th002.bmp"));
        assert_eq!(tried.len(), 3);
        // Failed present sets countdown 2, then the same call decrements it.
        assert_eq!(state.screen_transition_countdown, 1);

        // Countdown decrements while inGameMenu is 0.
        let effects = window.present(false, true, &mut state, &mut |_| false);
        assert!(!effects.release_surfaces);
        assert_eq!(effects.snapshot_path.as_deref(), Some("snapshot/th000.bmp"));
        assert_eq!(state.screen_transition_countdown, 0);

        // inGameMenu blocks countdown; volatileFlags 0x400 blocks snapshots.
        state.in_game_menu = 1;
        state.screen_transition_countdown = 5;
        state.volatile_flags = 0x400;
        let effects = window.present(false, true, &mut state, &mut |_| false);
        assert!(!effects.mkdir_snapshot);
        assert!(effects.snapshot_path.is_none());
        assert_eq!(state.screen_transition_countdown, 5);
        state.in_game_menu = 0;
        let effects = window.present(false, false, &mut state, &mut |_| false);
        assert!(effects.snapshot_path.is_none());
        assert_eq!(state.screen_transition_countdown, 4);

        // All 1000 snapshot slots occupied: mkdir still runs, no TakeSnapshot.
        state.screen_transition_countdown = 0;
        state.volatile_flags = 0;
        let effects = window.present(false, true, &mut state, &mut |_| true);
        assert!(effects.mkdir_snapshot);
        assert!(effects.snapshot_path.is_none());

        // Wrapping 0 -> u32::MAX when nonzero check passes with high bit?
        state.screen_transition_countdown = 1;
        let effects = window.present(false, false, &mut state, &mut |_| false);
        assert!(effects.service_capture_requests);
        assert_eq!(state.screen_transition_countdown, 0);
    }

    #[test]
    fn window_messages_cursor_and_close_state() {
        let mut window = GameWindow::new();
        let mut flags = 0u32;
        let mut cursor = CursorState {
            visible: true,
            arrow: true,
        };
        assert_eq!(
            window.handle_message(WM_ERASEBKGND, 0, 0, false, &mut flags, &mut cursor, None),
            1
        );
        assert_eq!(
            window.handle_message(WM_CLOSE, 0, 0, false, &mut flags, &mut cursor, None),
            1
        );
        assert_eq!(flags, WINDOW_FLAG_CLOSE_REQUESTED);

        // Activation updates active/inactive; inactive fullscreen hides cursor.
        assert_eq!(
            window.handle_message(
                WM_ACTIVATEAPP,
                0,
                0,
                false,
                &mut flags,
                &mut cursor,
                None
            ),
            0
        );
        assert_eq!((window.is_active, window.is_inactive), (0, 1));
        assert_eq!(
            window.handle_message(
                WM_SETCURSOR,
                0,
                0,
                false,
                &mut flags,
                &mut cursor,
                None
            ),
            1
        );
        assert_eq!(cursor, CursorState { visible: true, arrow: true });

        assert_eq!(
            window.handle_message(
                WM_ACTIVATEAPP,
                1,
                0,
                false,
                &mut flags,
                &mut cursor,
                None
            ),
            0
        );
        assert_eq!((window.is_active, window.is_inactive), (1, 0));
        window.handle_message(WM_SETCURSOR, 0, 0, false, &mut flags, &mut cursor, None);
        assert_eq!(cursor, CursorState { visible: false, arrow: false });
        // Windowed mode always shows normal arrow even when active.
        window.handle_message(WM_SETCURSOR, 0, 0, true, &mut flags, &mut cursor, None);
        assert_eq!(cursor, CursorState { visible: true, arrow: true });

        // MIDI MM_MOM_DONE (969) unprepares the header from lParam.
        let mut unprepared = Vec::new();
        let mut unprepare = |ptr: usize| unprepared.push(ptr);
        assert_eq!(
            window.handle_message(
                MIDI_HEADER_DONE,
                0,
                0x1234,
                false,
                &mut flags,
                &mut cursor,
                Some(&mut unprepare)
            ),
            0
        );
        assert_eq!(unprepared, vec![0x1234]);
        // Unknown messages fall through to DefWindowProcA (0).
        assert_eq!(
            window.handle_message(0x9999, 0, 0, false, &mut flags, &mut cursor, None),
            0
        );
    }

    #[test]
    fn create_window_and_reset_render_state_tables() {
        let metrics = WindowFrameMetrics {
            frame_x: 8,
            frame_y: 8,
            caption: 31,
        };
        let (window, result, w, h) = create_game_window(None, true, metrics);
        assert_eq!(result, 1);
        assert_eq!(window.window, 0);
        assert_eq!((window.is_active, window.is_inactive), (1, 0));
        assert_eq!((w, h), (656, 527));
        let (window, result, w, h) = create_game_window(Some(42), false, metrics);
        assert_eq!(result, 0);
        assert_eq!(window.window, 42);
        assert_eq!((w, h), (640, 480));

        let mut state = RenderState::default();
        let effects = reset_render_state(false, 0, &mut state);
        assert!(state.z_enable);
        assert!(!state.lighting);
        assert_eq!(state.cull_mode, CullMode::None);
        assert!(state.alpha_blend_enable);
        assert_eq!(state.shade_mode, ShadeMode::Gouraud);
        assert_eq!(state.src_blend, BlendFactor::SrcAlpha);
        assert_eq!(state.dest_blend, BlendFactor::InvSrcAlpha);
        assert_eq!(state.z_func, CompareFunc::Always);
        assert!(state.alpha_test_enable);
        assert_eq!(state.alpha_ref, 4);
        assert_eq!(state.alpha_func, CompareFunc::GreaterEqual);
        assert!(state.fog_enable);
        assert_eq!(state.fog_density, 1.0);
        assert_eq!(state.fog_table_mode, FogMode::None);
        assert_eq!(state.fog_vertex_mode, FogMode::Linear);
        assert_eq!(state.fog_color, 0xffa0_a0a0);
        assert_eq!(state.fog_start, 1000.0);
        assert_eq!(state.fog_end, 5000.0);
        assert!(!state.edge_antialias);
        assert!(!state.multisample_antialias);
        assert_eq!(state.texture_stage.alpha_op, TexOp::Modulate);
        assert_eq!(state.texture_stage.alpha_arg1, TexArg::Texture);
        assert_eq!(state.texture_stage.alpha_arg2, TexArg::TFactor);
        assert_eq!(state.texture_stage.color_arg1, TexArg::Texture);
        // TH09 quirk: DIFFUSE (not TFACTOR) for COLORARG2.
        assert_eq!(state.texture_stage.color_arg2, TexArg::Diffuse);
        assert_eq!(state.texture_stage.mip_filter, Filter::None);
        assert_eq!(state.texture_stage.mag_filter, Filter::Linear);
        assert_eq!(state.texture_stage.min_filter, Filter::Linear);
        assert_eq!(state.texture_stage.texture_transform_flags, 2);
        assert_eq!(state.texture_stage.address_w, AddressMode::Clamp);
        assert_eq!(state.texture_stage.address_u, AddressMode::Wrap);
        assert_eq!(state.texture_stage.address_v, AddressMode::Wrap);
        assert!(effects.clear_blend_mode && effects.clear_camera_settings);
        assert!(effects.background_sky_fog_needs_setup);

        let mut disabled = RenderState::default();
        reset_render_state(true, 0, &mut disabled);
        assert!(!disabled.fog_enable);
    }

    fn shell_link_with_local(base: &str, suffix: &str, unicode: bool) -> Vec<u8> {
        let mut b = vec![0u8; 0x4c];
        b[0..4].copy_from_slice(&0x4cu32.to_le_bytes());
        b[4..20].copy_from_slice(&DEFAULT_SHELL_LINK_CLSID);
        let flags: u32 = 0x2 | if unicode { 0x80 } else { 0 };
        b[20..24].copy_from_slice(&flags.to_le_bytes());
        let base_bytes = if unicode {
            base.encode_utf16()
                .flat_map(|u| u.to_le_bytes())
                .chain([0, 0])
                .collect::<Vec<u8>>()
        } else {
            let mut v = base.as_bytes().to_vec();
            v.push(0);
            v
        };
        let suffix_bytes = if unicode {
            suffix
                .encode_utf16()
                .flat_map(|u| u.to_le_bytes())
                .chain([0, 0])
                .collect::<Vec<u8>>()
        } else {
            let mut v = suffix.as_bytes().to_vec();
            v.push(0);
            v
        };
        let header_size = if unicode { 0x24usize } else { 0x1cusize };
        let base_off = header_size;
        let suffix_off = base_off + base_bytes.len();
        let total = suffix_off + suffix_bytes.len();
        let mut info = vec![0u8; total];
        info[0..4].copy_from_slice(&(total as u32).to_le_bytes());
        info[4..8].copy_from_slice(&(header_size as u32).to_le_bytes());
        info[8..12].copy_from_slice(&1u32.to_le_bytes());
        info[12..16].copy_from_slice(&0x14u32.to_le_bytes());
        if unicode {
            info[28..32].copy_from_slice(&(base_off as u32).to_le_bytes());
            info[32..36].copy_from_slice(&(suffix_off as u32).to_le_bytes());
        } else {
            info[16..20].copy_from_slice(&(base_off as u32).to_le_bytes());
            info[24..28].copy_from_slice(&(suffix_off as u32).to_le_bytes());
        }
        info[base_off..base_off + base_bytes.len()].copy_from_slice(&base_bytes);
        info[suffix_off..suffix_off + suffix_bytes.len()].copy_from_slice(&suffix_bytes);
        b.extend_from_slice(&info);
        b
    }

    #[test]
    fn shell_link_parser_and_shortcut_resolution() {
        let ansi = shell_link_with_local("C:\\Games\\TH09", "game.exe", false);
        assert_eq!(
            parse_shell_link_target(&ansi, None).as_deref(),
            Some("C:\\Games\\TH09\\game.exe")
        );
        let wide = shell_link_with_local("C:\\東方", "花映塚.exe", true);
        assert_eq!(
            parse_shell_link_target(&wide, None).as_deref(),
            Some("C:\\東方\\花映塚.exe")
        );
        assert!(parse_shell_link_target(&[0; 4], None).is_none());
        let mut bad_clsid = ansi.clone();
        bad_clsid[4] = 0;
        assert!(parse_shell_link_target(&bad_clsid, None).is_none());

        // StringData relative path entry (unicode) joined to the link directory.
        let mut b = vec![0u8; 0x4c];
        b[0..4].copy_from_slice(&0x4cu32.to_le_bytes());
        b[4..20].copy_from_slice(&DEFAULT_SHELL_LINK_CLSID);
        b[20..24].copy_from_slice(&(0x80u32 | 0x8).to_le_bytes());
        b.extend_from_slice(&2u16.to_le_bytes()); // two strings
        let name = "name";
        let name_units: Vec<u16> = name.encode_utf16().collect();
        b.extend_from_slice(&(name_units.len() as u16).to_le_bytes());
        for u in name_units {
            b.extend_from_slice(&u.to_le_bytes());
        }
        let rel = "..\\target.exe";
        let units: Vec<u16> = rel.encode_utf16().collect();
        b.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for u in units {
            b.extend_from_slice(&u.to_le_bytes());
        }
        let parsed = parse_shell_link_target(&b, Some(Path::new("/tmp/a"))).unwrap();
        assert_eq!(parsed, "/tmp/a/../target.exe");

        let dir = std::env::temp_dir().join(format!("th09-lnk-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let link = dir.join("game.lnk");
        std::fs::write(&link, &ansi).expect("write link");
        assert_eq!(
            resolve_shortcut(&link, MAX_PATH).as_deref(),
            Some("C:\\Games\\TH09\\game.exe")
        );
        assert!(resolve_shortcut(&link, 8).is_none());
        assert!(resolve_shortcut(&dir.join("missing.lnk"), MAX_PATH).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn instance_lock_and_startup_resolution() {
        let name = format!("th09-test-run-{}", std::process::id());
        let mut window = GameWindow::new();
        let mut flags = 0u32;
        let mut exists = |path: &str| path.ends_with("game.lnk");
        let check = check_for_running_game_instance_with(
            &mut window,
            &mut flags,
            name.as_bytes(),
            "/usr/bin/th09",
            Some("/tmp/game.lnk"),
            &mut exists,
        );
        assert_eq!(check.result, 0);
        assert!(check.lock.is_some());
        assert!(check.startup_path_differs);
        assert!(window.startup_path_differs);
        // Startup title present clears bit 0x40.
        assert_eq!(flags & WINDOW_FLAG_NO_STARTUP_TITLE, 0);

        // Second instance on the same abstract socket is rejected.
        let mut window2 = GameWindow::new();
        let mut flags2 = 0u32;
        let check2 = check_for_running_game_instance_with(
            &mut window2,
            &mut flags2,
            name.as_bytes(),
            "/usr/bin/th09",
            None,
            &mut |_| false,
        );
        assert_eq!(check2.result, -1);
        assert!(check2.lock.is_none());
        drop(check);

        // After releasing the lock another instance can start. Missing startup
        // title sets bit 0x40; matching non-.lnk path leaves differs clear.
        let check3 = check_for_running_game_instance_with(
            &mut window2,
            &mut flags2,
            name.as_bytes(),
            "/usr/bin/th09",
            None,
            &mut |_| false,
        );
        assert_eq!(check3.result, 0);
        assert_ne!(flags2 & WINDOW_FLAG_NO_STARTUP_TITLE, 0);
        assert!(!check3.startup_path_differs);
        drop(check3);

        let mut window3 = GameWindow::new();
        let mut flags3 = 0u32;
        let check4 = check_for_running_game_instance_with(
            &mut window3,
            &mut flags3,
            name.as_bytes(),
            "/usr/bin/th09",
            Some("/usr/bin/th09"),
            &mut |_| true,
        );
        assert_eq!(check4.result, 0);
        assert!(!check4.startup_path_differs);
    }
}
