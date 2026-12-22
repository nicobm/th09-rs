//! TH09 stage background `.std` script interpreter, camera interpolation,
//! fog and procedural camera motion (`BackgroundRunStageScriptPhase`,
//! `ApplyPendingStageLabel`).

use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::{Float3, PI};
use crate::formats::std::ScriptIns;

pub const INTERP_NONE: i32 = 0;
pub const INTERP_LINEAR: i32 = 0;
pub const INTERP_EASE_OUT_QUAD: i32 = 1;
pub const INTERP_EASE_OUT_CUBIC: i32 = 2;
pub const INTERP_EASE_OUT_QUARTIC: i32 = 3;
pub const INTERP_EASE_IN_QUAD: i32 = 4;
pub const INTERP_EASE_IN_CUBIC: i32 = 5;
pub const INTERP_EASE_IN_QUARTIC: i32 = 6;
pub const INTERP_CUBIC_HERMITE: i32 = 7;

// The stage script opcodes are the TH09 `BackgroundStageOpcode` values.
pub const OP_SET_STAGE_POSITION_KEYFRAME: i16 = 0;
pub const OP_SET_FOG: i16 = 1;
pub const OP_START_FOG_INTERPOLATION: i16 = 2;
pub const OP_WAIT_FOR_STAGE_LABEL: i16 = 3;
pub const OP_JUMP: i16 = 4;
pub const OP_SET_CAMERA_POSITION: i16 = 5;
pub const OP_START_CAMERA_POSITION_INTERPOLATION: i16 = 6;
pub const OP_SET_CAMERA_LOOK_AT_OFFSET: i16 = 7;
pub const OP_START_CAMERA_LOOK_AT_INTERPOLATION: i16 = 8;
pub const OP_SET_CAMERA_UP: i16 = 9;
pub const OP_START_CAMERA_UP_INTERPOLATION: i16 = 10;
pub const OP_SET_CAMERA_FIELD_OF_VIEW: i16 = 11;
pub const OP_START_CAMERA_FIELD_OF_VIEW_INTERPOLATION: i16 = 12;
pub const OP_SET_CLEAR_COLOR: i16 = 13;
pub const OP_SET_CAMERA_POSITION_START: i16 = 14;
pub const OP_SET_CAMERA_POSITION_TARGET: i16 = 15;
pub const OP_SET_CAMERA_POSITION_START_TANGENT: i16 = 16;
pub const OP_SET_CAMERA_POSITION_END_TANGENT: i16 = 17;
pub const OP_START_CAMERA_POSITION_HERMITE: i16 = 18;
pub const OP_SET_CAMERA_LOOK_AT_START: i16 = 19;
pub const OP_SET_CAMERA_LOOK_AT_TARGET: i16 = 20;
pub const OP_SET_CAMERA_LOOK_AT_START_TANGENT: i16 = 21;
pub const OP_SET_CAMERA_LOOK_AT_END_TANGENT: i16 = 22;
pub const OP_START_CAMERA_LOOK_AT_HERMITE: i16 = 23;
pub const OP_SET_CAMERA_UP_START: i16 = 24;
pub const OP_SET_CAMERA_UP_TARGET: i16 = 25;
pub const OP_SET_CAMERA_UP_START_TANGENT: i16 = 26;
pub const OP_SET_CAMERA_UP_END_TANGENT: i16 = 27;
pub const OP_START_CAMERA_UP_HERMITE: i16 = 28;
pub const OP_SET_STAGE_VM_0_SCRIPT: i16 = 29;
pub const OP_SET_STAGE_VM_1_SCRIPT: i16 = 30;
pub const OP_LABEL: i16 = 31;
pub const OP_SET_CAMERA_POSITION_OFFSET: i16 = 32;
pub const OP_SET_CAMERA_MOTION_MODE: i16 = 33;
pub const OP_SET_STAGE_VM_2_SCRIPT: i16 = 34;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FogState {
    pub near: f32,
    pub far: f32,
    pub color: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraState {
    pub position: Float3,
    pub look_at_offset: Float3,
    pub up: Float3,
    pub forward: Float3,
    pub right: Float3,
    pub position_offset: Float3,
    pub fov: f32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            position: Float3::new(0.0, 0.0, 1000.0),
            look_at_offset: Float3::default(),
            up: Float3::new(0.0, 1.0, 0.0),
            forward: Float3::default(),
            right: Float3::default(),
            position_offset: Float3::default(),
            fov: std::f32::consts::FRAC_PI_6,
        }
    }
}

impl CameraState {
    pub fn look_at(&self) -> Float3 {
        self.look_at_offset + self.position
    }
    pub fn eye(&self) -> Float3 {
        self.position_offset + self.position
    }
    pub fn update_right(&mut self) {
        // D3DXVec3Cross(cameraRight, cameraLookAtOffset, cameraUp); D3DXVec3Normalize.
        let v = cross(self.look_at_offset, self.up);
        self.right = normalize(v);
    }
}

/// Events emitted by the background script toward the ANM layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageScriptEvent {
    SetVmScript { vm: u8, script: i32 },
    DisableVm { vm: u8 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct StageScriptState {
    pub camera_target: [Float3; 3],
    pub camera_start: [Float3; 3],
    pub camera_tangent_start: [Float3; 3],
    pub camera_tangent_end: [Float3; 3],
    pub target_fov: f32,
    pub start_fov: f32,
    pub interpolation_duration: [i32; 5],
    pub interpolation_timers: [ZunTimer; 5],
    pub interpolation_modes: [i32; 5],
    pub script_timer: ZunTimer,
    pub instruction_index: usize,
    pub pending_stage_label: i32,
    pub stage_position: Float3,
    pub stage_position_initial: Float3,
    pub stage_position_target: Float3,
    pub stage_position_start_frame: i32,
    pub stage_position_end_frame: i32,
    pub clear_color: u32,
    pub fog: FogState,
    pub fog_initial: FogState,
    pub fog_final: FogState,
    pub fog_interp_duration: i32,
    pub fog_interp_timer: ZunTimer,
    pub compensate_camera_jump: bool,
    pub camera_motion_mode: u8,
}

impl Default for StageScriptState {
    fn default() -> Self {
        Self {
            camera_target: [Float3::default(); 3],
            camera_start: [Float3::default(); 3],
            camera_tangent_start: [Float3::default(); 3],
            camera_tangent_end: [Float3::default(); 3],
            target_fov: 0.0,
            start_fov: 0.0,
            interpolation_duration: [0; 5],
            interpolation_timers: [ZunTimer::new(); 5],
            interpolation_modes: [0; 5],
            script_timer: ZunTimer::new(),
            instruction_index: 0,
            pending_stage_label: 0,
            stage_position: Float3::default(),
            stage_position_initial: Float3::default(),
            stage_position_target: Float3::default(),
            stage_position_start_frame: 0,
            stage_position_end_frame: 0,
            clear_color: 0,
            fog: FogState {
                near: 200.0,
                far: 500.0,
                color: 0xFF00_0000,
            },
            fog_initial: FogState::default(),
            fog_final: FogState::default(),
            fog_interp_duration: 0,
            fog_interp_timer: ZunTimer::new(),
            compensate_camera_jump: false,
            camera_motion_mode: 0,
        }
    }
}

fn cross(a: Float3, b: Float3) -> Float3 {
    Float3::new(
        a.y * b.z - a.z * b.y,
        a.z * b.x - a.x * b.z,
        a.x * b.y - a.y * b.x,
    )
}

fn normalize(v: Float3) -> Float3 {
    let len = libm::sqrtf(v.x * v.x + v.y * v.y + v.z * v.z);
    if len == 0.0 {
        Float3::default()
    } else {
        Float3::new(v.x / len, v.y / len, v.z / len)
    }
}

fn cubic_hermite_scalar(
    start_value: f32,
    end_value: f32,
    start_tangent: f32,
    end_tangent: f32,
    time: f32,
) -> f32 {
    let start_weight = (time - 1.0) * (time - 1.0) * (2.0 * time + 1.0);
    let end_weight = time * time * (3.0 - 2.0 * time);
    let start_tangent_weight = (1.0 - time) * (1.0 - time) * time;
    let end_tangent_weight = (time - 1.0) * time * time;
    start_weight * start_value
        + end_weight * end_value
        + start_tangent_weight * start_tangent
        + end_tangent_weight * end_tangent
}

#[allow(clippy::too_many_arguments)]
fn interpolate_vec3(
    timers: &mut [ZunTimer; 5],
    durations: &mut [i32; 5],
    modes: &mut [i32; 5],
    index: usize,
    game_speed: f32,
    start: Float3,
    end: Float3,
    tangent_start: Float3,
    tangent_end: Float3,
) -> Float3 {
    let mut time;
    if timers[index].current < durations[index] {
        timers[index].tick(game_speed);
        time = timers[index].current as f32 / durations[index] as f32;
    } else {
        let d = durations[index];
        timers[index].set_current(d);
        time = 1.0;
        durations[index] = 0;
    }
    time = match modes[index] {
        INTERP_EASE_OUT_QUAD => {
            let t = 1.0 - time;
            1.0 - t * t
        }
        INTERP_EASE_OUT_CUBIC => {
            let t = 1.0 - time;
            1.0 - t * t * t
        }
        INTERP_EASE_OUT_QUARTIC => {
            let t = 1.0 - time;
            1.0 - t * t * t * t
        }
        INTERP_EASE_IN_QUAD => time * time,
        INTERP_EASE_IN_CUBIC => time * time * time,
        INTERP_EASE_IN_QUARTIC => time * time * time * time,
        _ => time,
    };
    if modes[index] != INTERP_CUBIC_HERMITE {
        (end - start) * time + start
    } else {
        Float3::new(
            cubic_hermite_scalar(start.x, end.x, tangent_start.x, tangent_end.x, time),
            cubic_hermite_scalar(start.y, end.y, tangent_start.y, tangent_end.y, time),
            cubic_hermite_scalar(start.z, end.z, tangent_start.z, tangent_end.z, time),
        )
    }
}

fn arg_u32(ins: &ScriptIns, k: usize) -> u32 {
    ins.args.get(k).copied().unwrap_or(0)
}
fn arg_i32(ins: &ScriptIns, k: usize) -> i32 {
    arg_u32(ins, k).cast_signed()
}
fn arg_f32(ins: &ScriptIns, k: usize) -> f32 {
    f32::from_bits(arg_u32(ins, k))
}
fn v3(ins: &ScriptIns) -> Float3 {
    Float3::from_array(ins.v())
}

impl StageScriptState {
    /// `Background::ApplyPendingStageLabel`.
    pub fn apply_pending_stage_label(&mut self, script: &[ScriptIns]) {
        let pending = self.pending_stage_label;
        if pending == 0 {
            return;
        }
        self.instruction_index = 0;
        for (index, ins) in script.iter().enumerate() {
            if ins.opcode == OP_LABEL && ins.args[0].cast_signed() == pending {
                if ins.frame != -1 {
                    self.instruction_index = index + 1;
                    self.script_timer.set_current(ins.frame);
                    self.pending_stage_label = 0;
                }
                return;
            }
            if ins.frame == -1 {
                return;
            }
        }
    }

    /// `BackgroundRunStageScriptPhase`: run instructions due at the current
    /// script timer, then advance camera/fog/sway interpolation.
    #[allow(clippy::while_let_loop)]
    pub fn run_phase(
        &mut self,
        camera: &mut CameraState,
        script: &[ScriptIns],
        game_speed: f32,
        events: &mut Vec<StageScriptEvent>,
    ) {
        loop {
            let Some(ins) = script.get(self.instruction_index) else {
                break;
            };
            if self.script_timer.current < ins.frame {
                break;
            }
            if ins.frame == -1 {
                break;
            }
            match ins.opcode {
                OP_SET_STAGE_POSITION_KEYFRAME => {
                    let position = v3(ins);
                    self.stage_position = position;
                    self.stage_position_initial = position;
                    self.stage_position_start_frame = ins.frame;
                    if let Some(next) = script.get(self.instruction_index + 1) {
                        self.stage_position_end_frame = next.frame;
                        self.stage_position_target = v3(next);
                    }
                }
                OP_SET_FOG => {
                    self.fog.color = arg_u32(ins, 0);
                    self.fog.near = arg_f32(ins, 1);
                    self.fog.far = arg_f32(ins, 2);
                    self.fog_final = self.fog;
                }
                OP_START_FOG_INTERPOLATION => {
                    self.fog_initial = self.fog;
                    self.fog_interp_duration = arg_i32(ins, 0);
                    self.fog_interp_timer = ZunTimer::new();
                }
                OP_WAIT_FOR_STAGE_LABEL => {
                    if self.pending_stage_label == 0 {
                        break;
                    }
                    self.pending_stage_label = 0;
                }
                OP_JUMP => {
                    self.instruction_index = arg_i32(ins, 0) as usize;
                    self.script_timer.set_current(arg_i32(ins, 1));
                    self.interpolation_duration[0] = 0;
                    self.compensate_camera_jump = true;
                    break;
                }
                OP_SET_CAMERA_POSITION => {
                    if self.compensate_camera_jump {
                        self.compensate_camera_jump = false;
                    }
                    self.camera_start[0] = self.camera_target[0];
                    self.camera_target[0] = v3(ins);
                    if self.interpolation_duration[0] == 0 {
                        camera.position = v3(ins);
                    }
                }
                OP_START_CAMERA_POSITION_INTERPOLATION => {
                    self.interpolation_duration[0] = arg_i32(ins, 0);
                    self.interpolation_timers[0] = ZunTimer::new();
                    self.interpolation_modes[0] = arg_i32(ins, 1);
                }
                OP_SET_CAMERA_LOOK_AT_OFFSET => {
                    self.camera_start[1] = self.camera_target[1];
                    self.camera_target[1] = v3(ins);
                    if self.interpolation_duration[1] == 0 {
                        camera.look_at_offset = v3(ins);
                    }
                }
                OP_START_CAMERA_LOOK_AT_INTERPOLATION => {
                    self.interpolation_duration[1] = arg_i32(ins, 0);
                    self.interpolation_timers[1] = ZunTimer::new();
                    self.interpolation_modes[1] = arg_i32(ins, 1);
                }
                OP_SET_CAMERA_UP => {
                    self.camera_start[2] = self.camera_target[2];
                    self.camera_target[2] = v3(ins);
                    if self.interpolation_duration[2] == 0 {
                        camera.up = v3(ins);
                    }
                }
                OP_START_CAMERA_UP_INTERPOLATION => {
                    self.interpolation_duration[2] = arg_i32(ins, 0);
                    self.interpolation_timers[2] = ZunTimer::new();
                    self.interpolation_modes[2] = arg_i32(ins, 1);
                }
                OP_SET_CAMERA_FIELD_OF_VIEW => {
                    self.start_fov = self.target_fov;
                    self.target_fov = arg_f32(ins, 0);
                    if self.interpolation_duration[3] == 0 {
                        camera.fov = arg_f32(ins, 0);
                    }
                }
                OP_START_CAMERA_FIELD_OF_VIEW_INTERPOLATION => {
                    self.interpolation_duration[3] = arg_i32(ins, 0);
                    self.interpolation_timers[3] = ZunTimer::new();
                    self.interpolation_modes[3] = arg_i32(ins, 1);
                }
                OP_SET_CLEAR_COLOR => self.clear_color = arg_u32(ins, 0),
                OP_SET_CAMERA_POSITION_START => self.camera_start[0] = v3(ins),
                OP_SET_CAMERA_POSITION_TARGET => self.camera_target[0] = v3(ins),
                OP_SET_CAMERA_POSITION_START_TANGENT => {
                    self.camera_tangent_start[0] = v3(ins)
                }
                OP_SET_CAMERA_POSITION_END_TANGENT => self.camera_tangent_end[0] = v3(ins),
                OP_START_CAMERA_POSITION_HERMITE => {
                    self.interpolation_duration[0] = arg_i32(ins, 0);
                    self.interpolation_timers[0] = ZunTimer::new();
                    self.interpolation_modes[0] = INTERP_CUBIC_HERMITE;
                }
                OP_SET_CAMERA_LOOK_AT_START => self.camera_start[1] = v3(ins),
                OP_SET_CAMERA_LOOK_AT_TARGET => self.camera_target[1] = v3(ins),
                OP_SET_CAMERA_LOOK_AT_START_TANGENT => self.camera_tangent_start[1] = v3(ins),
                OP_SET_CAMERA_LOOK_AT_END_TANGENT => self.camera_tangent_end[1] = v3(ins),
                OP_START_CAMERA_LOOK_AT_HERMITE => {
                    self.interpolation_duration[1] = arg_i32(ins, 0);
                    self.interpolation_timers[1] = ZunTimer::new();
                    self.interpolation_modes[1] = INTERP_CUBIC_HERMITE;
                }
                OP_SET_CAMERA_UP_START => self.camera_start[2] = v3(ins),
                OP_SET_CAMERA_UP_TARGET => self.camera_target[2] = v3(ins),
                OP_SET_CAMERA_UP_START_TANGENT => self.camera_tangent_start[2] = v3(ins),
                OP_SET_CAMERA_UP_END_TANGENT => self.camera_tangent_end[2] = v3(ins),
                OP_START_CAMERA_UP_HERMITE => {
                    self.interpolation_duration[2] = arg_i32(ins, 0);
                    self.interpolation_timers[2] = ZunTimer::new();
                    self.interpolation_modes[2] = INTERP_CUBIC_HERMITE;
                }
                OP_SET_STAGE_VM_0_SCRIPT => {
                    if arg_i32(ins, 0) >= 0 {
                        events.push(StageScriptEvent::SetVmScript {
                            vm: 0,
                            script: arg_i32(ins, 0),
                        });
                    } else {
                        events.push(StageScriptEvent::DisableVm { vm: 0 });
                    }
                }
                OP_SET_STAGE_VM_1_SCRIPT => {
                    if arg_i32(ins, 0) >= 0 {
                        events.push(StageScriptEvent::SetVmScript {
                            vm: 1,
                            script: arg_i32(ins, 0),
                        });
                    } else {
                        // Original quirk: opcode 30 clears stageVm0, not stageVm1.
                        events.push(StageScriptEvent::DisableVm { vm: 0 });
                    }
                }
                OP_SET_STAGE_VM_2_SCRIPT => {
                    if arg_i32(ins, 0) >= 0 {
                        events.push(StageScriptEvent::SetVmScript {
                            vm: 2,
                            script: arg_i32(ins, 0),
                        });
                    } else {
                        events.push(StageScriptEvent::DisableVm { vm: 2 });
                    }
                }
                OP_SET_CAMERA_POSITION_OFFSET => camera.position_offset = v3(ins),
                OP_SET_CAMERA_MOTION_MODE => {
                    self.camera_motion_mode = arg_u32(ins, 0) as u8;
                    self.interpolation_duration[4] = 0;
                    self.interpolation_timers[4] = ZunTimer::new();
                    self.interpolation_modes[4] = INTERP_LINEAR;
                }
                OP_LABEL => {}
                _ => {}
            }
            self.instruction_index = self.instruction_index.wrapping_add(1);
        }

        // Camera vector channels.
        for (slot, target) in [
            (0usize, &mut camera.position),
            (1usize, &mut camera.look_at_offset),
            (2usize, &mut camera.up),
        ] {
            if self.interpolation_duration[slot] != 0 {
                let value = interpolate_vec3(
                    &mut self.interpolation_timers,
                    &mut self.interpolation_duration,
                    &mut self.interpolation_modes,
                    slot,
                    game_speed,
                    self.camera_start[slot],
                    self.camera_target[slot],
                    self.camera_tangent_start[slot],
                    self.camera_tangent_end[slot],
                );
                *target = value;
            }
        }
        // FOV channel 3.
        if self.interpolation_duration[3] != 0 {
            let mut time;
            if self.interpolation_timers[3].current < self.interpolation_duration[3] {
                self.interpolation_timers[3].tick(game_speed);
                time = self.interpolation_timers[3].current as f32
                    / self.interpolation_duration[3] as f32;
            } else {
                let d = self.interpolation_duration[3];
                self.interpolation_timers[3].set_current(d);
                time = 1.0;
                self.interpolation_duration[3] = 0;
            }
            time = match self.interpolation_modes[3] {
                INTERP_EASE_OUT_QUAD => {
                    let t = 1.0 - time;
                    1.0 - t * t
                }
                INTERP_EASE_OUT_CUBIC => {
                    let t = 1.0 - time;
                    1.0 - t * t * t
                }
                INTERP_EASE_OUT_QUARTIC => {
                    let t = 1.0 - time;
                    1.0 - t * t * t * t
                }
                INTERP_EASE_IN_QUAD => time * time,
                INTERP_EASE_IN_CUBIC => time * time * time,
                INTERP_EASE_IN_QUARTIC => time * time * time * time,
                _ => time,
            };
            camera.fov = (self.target_fov - self.start_fov) * time + self.start_fov;
        }

        // Forward is normalized look-at offset.
        camera.forward = normalize(camera.look_at_offset);

        match self.camera_motion_mode {
            1 => {
                let angle = self.interpolation_timers[4].current as f32 * 0.013_089_97 - PI;
                camera.position_offset.x = libm::sinf(angle) * 40.0;
                self.interpolation_timers[4].tick(game_speed);
                if self.interpolation_timers[4].current >= 480 {
                    self.interpolation_timers[4].set_current(0);
                }
            }
            2 => {
                let angle = self.interpolation_timers[4].current as f32 * 0.013_089_97 - PI;
                camera.position_offset.x = libm::sinf(angle) * 70.0;
                camera.up.x = libm::sinf(angle) * -0.1;
                self.interpolation_timers[4].tick(game_speed);
                if self.interpolation_timers[4].current >= 480 {
                    self.interpolation_timers[4].set_current(0);
                }
            }
            3 => {
                let angle = self.interpolation_timers[4].current as f32 * 0.001_308_996_9 - PI;
                camera.up.x = libm::sinf(angle);
                camera.up.z = libm::cosf(angle);
                self.interpolation_timers[4].tick(game_speed);
                if self.interpolation_timers[4].current >= 4800 {
                    self.interpolation_timers[4].set_current(0);
                }
            }
            4 => {
                let angle = self.interpolation_timers[4].current as f32 * 0.003_067_961_7 - PI;
                camera.position_offset.x = libm::sinf(angle) * 30.0;
                camera.position_offset.z = libm::cosf(angle) * 30.0;
                camera.up.x = libm::sinf(angle) * -0.1;
                self.interpolation_timers[4].tick(game_speed);
                if self.interpolation_timers[4].current >= 2048 {
                    self.interpolation_timers[4].set_current(0);
                }
            }
            _ => {}
        }

        if self.fog_interp_duration != 0 {
            self.fog_interp_timer.tick(game_speed);
            let mut ratio =
                self.fog_interp_timer.current as f32 / self.fog_interp_duration as f32;
            if ratio >= 1.0 {
                ratio = 1.0;
            }
            let init = self.fog_initial.color.to_le_bytes();
            let fin = self.fog_final.color.to_le_bytes();
            let mut bytes = [0u8; 4];
            for i in 0..4 {
                bytes[i] = ((f32::from(fin[i]) - f32::from(init[i])) * ratio + f32::from(init[i]))
                    as u8;
            }
            self.fog.color = u32::from_le_bytes(bytes);
            self.fog.near =
                (self.fog_final.near - self.fog_initial.near) * ratio + self.fog_initial.near;
            self.fog.far =
                (self.fog_final.far - self.fog_initial.far) * ratio + self.fog_initial.far;
            if self.fog_interp_timer.current >= self.fog_interp_duration {
                self.fog_interp_duration = 0;
            }
        }
    }

    /// Background `OnUpdate`: apply pending label, run the phase, then tick
    /// the script clock unless the current instruction is WAIT_FOR_STAGE_LABEL.
    pub fn update(
        &mut self,
        camera: &mut CameraState,
        script: &[ScriptIns],
        game_speed: f32,
        events: &mut Vec<StageScriptEvent>,
    ) {
        self.apply_pending_stage_label(script);
        self.run_phase(camera, script, game_speed, events);
        let opcode = script
            .get(self.instruction_index)
            .map_or(-1, |ins| ins.opcode);
        if opcode != OP_WAIT_FOR_STAGE_LABEL {
            self.script_timer.tick(game_speed);
        }
        camera.update_right();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::std::ScriptIns;

    fn ins(frame: i32, opcode: i16, args: [u32; 3]) -> ScriptIns {
        ScriptIns {
            frame,
            opcode,
            size: 0x14,
            args,
        }
    }
    fn f(v: f32) -> u32 {
        v.to_bits()
    }

    #[test]
    fn camera_position_interpolation_and_fov() {
        let mut st = StageScriptState::default();
        let mut cam = CameraState::default();
        let mut events = Vec::new();
        st.camera_target[0] = Float3::new(100.0, 0.0, 0.0);
        st.camera_start[0] = Float3::new(0.0, 0.0, 0.0);
        st.interpolation_duration[0] = 10;
        st.interpolation_modes[0] = INTERP_LINEAR;
        st.start_fov = 1.0;
        st.target_fov = 0.5;
        st.interpolation_duration[3] = 5;
        st.interpolation_modes[3] = INTERP_LINEAR;
        st.run_phase(&mut cam, &[], 1.0, &mut events);
        assert!((cam.position.x - 10.0).abs() < 0.001);
        assert!((cam.fov - 0.9).abs() < 0.001);
        // Direct set path: zero duration updates immediately.
        let script2 = vec![
            ins(0, OP_SET_CAMERA_POSITION, [f(3.0), f(4.0), f(5.0)]),
            ins(0, OP_SET_CAMERA_POSITION_OFFSET, [f(1.0), f(2.0), f(3.0)]),
            ins(0, OP_SET_STAGE_VM_0_SCRIPT, [7, 0, 0]),
            ins(-1, 0, [0, 0, 0]),
        ];
        let mut st2 = StageScriptState::default();
        let mut cam2 = CameraState::default();
        let mut ev = Vec::new();
        st2.run_phase(&mut cam2, &script2, 1.0, &mut ev);
        assert_eq!(cam2.position, Float3::new(3.0, 4.0, 5.0));
        assert_eq!(cam2.position_offset, Float3::new(1.0, 2.0, 3.0));
        assert_eq!(ev, [StageScriptEvent::SetVmScript { vm: 0, script: 7 }]);
        assert_eq!(st2.clear_color, 0);
    }

    #[test]
    fn label_jump_and_fog() {
        let script = vec![
            ins(0, OP_WAIT_FOR_STAGE_LABEL, [0, 0, 0]),
            ins(10, OP_LABEL, [5, 0, 0]),
            ins(10, OP_SET_FOG, [0x0011_2233, f(100.0), f(400.0)]),
            ins(10, OP_START_FOG_INTERPOLATION, [4, 0, 0]),
            ins(10, OP_JUMP, [0, 7, 0]),
            ins(-1, 0, [0, 0, 0]),
        ];
        let mut st = StageScriptState::default();
        let mut cam = CameraState::default();
        let mut events = Vec::new();
        st.pending_stage_label = 5;
        st.apply_pending_stage_label(&script);
        assert_eq!(st.instruction_index, 2);
        assert_eq!(st.script_timer.current, 10);
        // run at frame 10: set fog, start interp, jump back to frame 0/timer 7
        st.run_phase(&mut cam, &script, 1.0, &mut events);
        assert_eq!(st.fog.color, 0x0011_2233);
        assert_eq!(st.fog.near, 100.0);
        st.fog_initial = st.fog;
        st.fog_final = FogState {
            near: 200.0,
            far: 800.0,
            color: 0xFF00_0000,
        };
        st.fog_interp_duration = 4;
        st.fog_interp_timer = ZunTimer::new();
        for _ in 0..4 {
            st.run_phase(&mut cam, &[], 1.0, &mut events);
        }
        assert_eq!(st.fog_interp_duration, 0);
        let b = st.fog.color.to_le_bytes();
        assert_eq!(b[3], 0xFF);
    }
}

pub mod render;
