//! TH09 ECL control/arithmetic interpreter (`EclManager::RunEcl` families
//! opcodes 1..53, operand read/write helpers, interpolation slot lifecycle
//! and the per-frame timing loop).

use crate::core::bullet::{EclBulletEvent, Laser};
use crate::core::ecl::{
    angle_to_player, initialize_context_subroutine, EclAnmEvent, EclChildBlock,
    EclFloatLvalue, EclHostEvent, EclIntLvalue, EclRuntime, EclVariableBanks,
    ECL_INTERPOLATION_SLOT_COUNT, ECL_MAIN_CALL_STACK_CAPACITY,
    OPERAND_OPPOSING_PLAYER_INITIAL_STATE,
};
use crate::core::unsorted::fmath::{atan2_f, cos_f, sin_f};
use crate::core::gamemanager::GameManagerState;
use crate::core::unsorted::rng::Rng;
use crate::core::unsorted::types::{Float3, PI, TWO_PI};
use crate::formats::ecl::{EclFile, Instruction};

const _: () = assert!(OPERAND_OPPOSING_PLAYER_INITIAL_STATE == 0x2775);

pub(crate) const PRIMARY_MOVEMENT_MODE_MASK: u32 = 0x0000_0600;
pub(crate) const PRIMARY_MOVEMENT_EASING_SHIFT: u32 = 11;
pub(crate) const PRIMARY_MIRROR_MOVEMENT_X: u32 = 0x0000_8000;
pub(crate) const PRIMARY_CLAMP_POSITION: u32 = 0x0001_0000;
pub(crate) const SECONDARY_INTERACTION_TRIGGERED: u32 = 0x0000_1000;

/// Per-frame supervisor timing inputs used by ECL timers and slot updates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EclTiming {
    pub framerate_multiplier: f32,
    pub volatile_flags: u32,
}

impl Default for EclTiming {
    fn default() -> Self {
        Self {
            framerate_multiplier: 1.0,
            volatile_flags: 0,
        }
    }
}

/// Host bridge for remote-enemy opcodes 86..89. The default implementation
/// acts as if no remote slot exists / raw operands are already resolved.
pub trait EclRemoteHost {
    fn remote_exists(&self, slot: i32) -> bool {
        let _ = slot;
        true
    }

    fn read_remote_int(
        &mut self,
        slot: i32,
        raw: i32,
        rng: &mut Rng,
        game_manager: &GameManagerState,
    ) -> i32 {
        let _ = (slot, rng, game_manager);
        raw
    }

    fn read_remote_float(
        &mut self,
        slot: i32,
        raw: f32,
        rng: &mut Rng,
        game_manager: &GameManagerState,
    ) -> f32 {
        let _ = (slot, rng, game_manager);
        raw
    }

    fn call_remote(&mut self, slot: i32, program: &EclFile, raw_subroutine_id: i32) {
        let _ = (slot, program, raw_subroutine_id);
    }

    fn schedule_remote_pending(&mut self, slot: i32, value: i16) {
        let _ = (slot, value);
    }
}

pub struct NoRemoteHost;

impl EclRemoteHost for NoRemoteHost {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Advance,
    Jump(usize),
    RestartContext,
    ReturnFromMain,
    Terminate,
}

pub(crate) fn add_normalize_angle(mut angle: f32, addend: f32) -> f32 {
    let mut iterations = 0i32;
    angle += addend;
    while angle > PI {
        angle -= TWO_PI;
        let old = iterations;
        iterations = iterations.wrapping_add(1);
        if old > 16 {
            break;
        }
    }
    while angle < -PI {
        angle += TWO_PI;
        let old = iterations;
        iterations = iterations.wrapping_add(1);
        if old > 16 {
            break;
        }
    }
    angle
}

fn add_displacement(off: usize, delta: i32) -> usize {
    (off as u32).wrapping_add(delta as u32) as usize
}

fn read_int(
    runtime: &EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    index: usize,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) -> i32 {
    let raw = program.arg_i(ins, index);
    if ins.arg_mask(index) {
        runtime.resolve_int(raw, rng, game_manager)
    } else {
        raw
    }
}

fn read_float(
    runtime: &EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    index: usize,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) -> f32 {
    let raw = program.arg_f(ins, index);
    if ins.arg_mask(index) {
        runtime.resolve_float(raw, rng, game_manager)
    } else {
        raw
    }
}

fn read_int_destination(
    runtime: &EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    index: usize,
    game_manager: &GameManagerState,
) -> i32 {
    let raw = program.arg_i(ins, index);
    let target = EclRuntime::int_lvalue_target(raw, ins.parameter_mask, index as i32);
    match target {
        EclIntLvalue::Literal => raw,
        _ => runtime.read_int_target(game_manager, target),
    }
}

fn read_float_destination(
    runtime: &EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    index: usize,
) -> f32 {
    let raw = program.arg_f(ins, index);
    let target = EclRuntime::float_lvalue_target(raw, ins.parameter_mask, index as i32);
    match target {
        EclFloatLvalue::Literal => raw,
        _ => runtime.read_float_target(target),
    }
}

fn write_int(
    runtime: &mut EclRuntime,
    program: &mut EclFile,
    ins: &Instruction,
    index: usize,
    value: i32,
    game_manager: &mut GameManagerState,
) {
    let raw = program.arg_i(ins, index);
    let target = EclRuntime::int_lvalue_target(raw, ins.parameter_mask, index as i32);
    match target {
        EclIntLvalue::Literal => program.set_arg_u32(ins, index, value as u32),
        _ => runtime.write_int_target(game_manager, target, value),
    }
}

fn write_float(
    runtime: &mut EclRuntime,
    program: &mut EclFile,
    ins: &Instruction,
    index: usize,
    value: f32,
) {
    let raw = program.arg_f(ins, index);
    let target = EclRuntime::float_lvalue_target(raw, ins.parameter_mask, index as i32);
    match target {
        EclFloatLvalue::Literal => program.set_arg_u32(ins, index, value.to_bits()),
        _ => runtime.write_float_target(target, value),
    }
}

fn call_stack_disabled(runtime: &EclRuntime) -> bool {
    (runtime.primary_flags >> 23) & 1 != 0
}

fn call_subroutine(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    raw_subroutine_id: i32,
) {
    runtime.context.current_instruction = Some(ins.next());
    if !call_stack_disabled(runtime)
        && let Some(depth) = usize::try_from(runtime.active_call_depth).ok()
        && let Some(slot) = runtime.call_stack.get_mut(depth)
    {
        *slot = runtime.context.clone();
    }
    let _ = runtime.initialize_subroutine(program, raw_subroutine_id as i16);
    runtime.context.int_variables_74 = runtime.shared_ints;
    if !call_stack_disabled(runtime)
        && runtime.active_call_depth < (ECL_MAIN_CALL_STACK_CAPACITY - 1) as i16
    {
        runtime.active_call_depth = runtime.active_call_depth.wrapping_add(1);
    }
}

fn pending_subroutine(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
) {
    runtime.context.current_instruction = Some(ins.next());
    if !call_stack_disabled(runtime)
        && let Some(depth) = usize::try_from(runtime.active_call_depth).ok()
        && let Some(slot) = runtime.call_stack.get_mut(depth)
    {
        *slot = runtime.context.clone();
    }
    let pending = i32::from(runtime.pending_subroutine_id);
    let slot_id = usize::try_from(pending)
        .ok()
        .and_then(|index| runtime.subroutine_slots.get(index))
        .copied()
        .unwrap_or(-1);
    let _ = runtime.initialize_subroutine(program, slot_id);
    if runtime.active_call_depth < (ECL_MAIN_CALL_STACK_CAPACITY - 1) as i16 {
        runtime.active_call_depth = runtime.active_call_depth.wrapping_add(1);
    }
    runtime.pending_subroutine_id = -1;
}

fn pop_context(runtime: &mut EclRuntime) -> bool {
    runtime.active_call_depth = runtime.active_call_depth.wrapping_sub(1);
    if runtime.active_call_depth < 0 {
        runtime.active_call_depth = runtime.main_call_depth;
        return true;
    }
    if let Some(depth) = usize::try_from(runtime.active_call_depth).ok()
        && let Some(slot) = runtime.call_stack.get(depth)
    {
        runtime.context = slot.clone();
    }
    false
}

fn install_interpolation_slot(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) {
    let affected_variable = program.arg_f(ins, 0);
    let slot_index = runtime
        .context
        .interpolation_slots
        .iter()
        .position(|slot| {
            slot.callback.is_none() || slot.affected_variable == affected_variable
        });
    let Some(slot_index) = slot_index else {
        return;
    };
    let duration = read_int(runtime, program, ins, 1, rng, game_manager);
    let callback_index = read_int(runtime, program, ins, 2, rng, game_manager);
    let easing = read_int(runtime, program, ins, 3, rng, game_manager);
    let callback = u8::try_from(callback_index)
        .ok()
        .filter(|&index| index < ECL_INTERPOLATION_SLOT_COUNT as u8);
    let mut parameters = [0.0f32; 4];
    for (i, parameter) in parameters.iter_mut().enumerate() {
        *parameter = read_float(runtime, program, ins, 4 + i, rng, game_manager);
    }
    if let Some(slot) = runtime.context.interpolation_slots.get_mut(slot_index) {
        slot.timer.initialize();
        slot.affected_variable = affected_variable;
        slot.duration = duration;
        slot.callback_index = callback_index;
        slot.easing = easing;
        slot.callback = callback;
        slot.parameters = parameters;
    }
}

fn apply_interpolation_operation(
    runtime: &mut EclRuntime,
    program: &mut EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &mut GameManagerState,
) {
    // The helper reads delta from operands 1/2 and re-reads operands 3/2 for
    // the final blend before writing operand 0.
    let end = read_float(runtime, program, ins, 1, rng, game_manager);
    let start = read_float(runtime, program, ins, 2, rng, game_manager);
    let delta = end - start;
    let progress = read_float(runtime, program, ins, 3, rng, game_manager);
    let start_again = read_float(runtime, program, ins, 2, rng, game_manager);
    let value = delta * progress + start_again;
    write_float(runtime, program, ins, 0, value);
}

fn compare_operands(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) -> Option<usize> {
    let succeeded = match ins.opcode {
        40 => {
            let a = read_int(runtime, program, ins, 0, rng, game_manager);
            let b = read_int(runtime, program, ins, 1, rng, game_manager);
            a == b
        }
        41 => {
            let a = read_float(runtime, program, ins, 0, rng, game_manager);
            let b = read_float(runtime, program, ins, 1, rng, game_manager);
            a == b
        }
        42 => {
            let a = read_int(runtime, program, ins, 0, rng, game_manager);
            let b = read_int(runtime, program, ins, 1, rng, game_manager);
            a != b
        }
        43 => {
            let a = read_float(runtime, program, ins, 0, rng, game_manager);
            let b = read_float(runtime, program, ins, 1, rng, game_manager);
            a != b
        }
        44 => {
            let a = read_int(runtime, program, ins, 0, rng, game_manager);
            let b = read_int(runtime, program, ins, 1, rng, game_manager);
            a < b
        }
        45 => {
            let a = read_float(runtime, program, ins, 0, rng, game_manager);
            let b = read_float(runtime, program, ins, 1, rng, game_manager);
            a < b
        }
        46 => {
            let a = read_int(runtime, program, ins, 0, rng, game_manager);
            let b = read_int(runtime, program, ins, 1, rng, game_manager);
            a <= b
        }
        47 => {
            let a = read_float(runtime, program, ins, 0, rng, game_manager);
            let b = read_float(runtime, program, ins, 1, rng, game_manager);
            a <= b
        }
        48 => {
            let a = read_int(runtime, program, ins, 0, rng, game_manager);
            let b = read_int(runtime, program, ins, 1, rng, game_manager);
            a > b
        }
        49 => {
            let a = read_float(runtime, program, ins, 0, rng, game_manager);
            let b = read_float(runtime, program, ins, 1, rng, game_manager);
            a > b
        }
        50 => {
            let a = read_int(runtime, program, ins, 0, rng, game_manager);
            let b = read_int(runtime, program, ins, 1, rng, game_manager);
            a >= b
        }
        51 => {
            let a = read_float(runtime, program, ins, 0, rng, game_manager);
            let b = read_float(runtime, program, ins, 1, rng, game_manager);
            a >= b
        }
        _ => return None,
    };
    if !succeeded {
        return None;
    }
    runtime.context.time.current = program.arg_i(ins, 2);
    let displacement = program.arg_i(ins, 3);
    Some(add_displacement(ins.off, displacement))
}

fn execute_control_opcode(
    runtime: &mut EclRuntime,
    program: &mut EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &mut GameManagerState,
    timing: EclTiming,
    remote: &mut dyn EclRemoteHost,
) -> Step {
    match ins.opcode {
        1 => return Step::Terminate,
        2 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.context.secondary_time.set_current(value);
        }
        4 | 5 => {
            if ins.opcode == 5 {
                let current = read_int_destination(runtime, program, ins, 2, game_manager);
                let decremented = current.wrapping_sub(1);
                write_int(runtime, program, ins, 2, decremented, game_manager);
                let recheck = read_int(runtime, program, ins, 2, rng, game_manager);
                if recheck <= 0 {
                    return Step::Advance;
                }
            }
            let new_time = program.arg_i(ins, 0);
            runtime.context.time.set_current(new_time);
            let displacement = program.arg_i(ins, 1);
            return Step::Jump(add_displacement(ins.off, displacement));
        }
        6 => {
            let value = read_int(runtime, program, ins, 1, rng, game_manager);
            write_int(runtime, program, ins, 0, value, game_manager);
        }
        7 => {
            let value = read_float(runtime, program, ins, 1, rng, game_manager);
            write_float(runtime, program, ins, 0, value);
        }
        8 => {
            let rhs = read_int(runtime, program, ins, 1, rng, game_manager);
            let sign: u32 = if rng.next_u16() & 1 != 0 {
                1
            } else {
                u32::MAX
            };
            let value = (rhs as u32).wrapping_mul(sign).cast_signed();
            write_int(runtime, program, ins, 0, value, game_manager);
        }
        9 => {
            let sign = if rng.next_u16() & 1 != 0 { 1.0 } else { -1.0 };
            let rhs = read_float(runtime, program, ins, 1, rng, game_manager);
            write_float(runtime, program, ins, 0, rhs * sign);
        }
        10..=14 => {
            let rhs = read_int(runtime, program, ins, 1, rng, game_manager);
            let lhs = read_int_destination(runtime, program, ins, 0, game_manager);
            let value = match ins.opcode {
                10 => (lhs as u32).wrapping_add(rhs as u32).cast_signed(),
                11 => (lhs as u32).wrapping_sub(rhs as u32).cast_signed(),
                12 => (lhs as u32).wrapping_mul(rhs as u32).cast_signed(),
                13 => {
                    if rhs == 0 {
                        0
                    } else {
                        lhs.wrapping_div(rhs)
                    }
                }
                _ => {
                    if rhs == 0 {
                        0
                    } else {
                        lhs.wrapping_rem(rhs)
                    }
                }
            };
            write_int(runtime, program, ins, 0, value, game_manager);
        }
        15..=18 => {
            let rhs = read_float(runtime, program, ins, 1, rng, game_manager);
            let lhs = read_float_destination(runtime, program, ins, 0);
            let value = match ins.opcode {
                15 => lhs + rhs,
                16 => lhs - rhs,
                17 => lhs * rhs,
                _ => lhs / rhs,
            };
            write_float(runtime, program, ins, 0, value);
        }
        19 => {
            let dividend = read_float(runtime, program, ins, 0, rng, game_manager);
            let divisor = read_float(runtime, program, ins, 1, rng, game_manager);
            write_float(runtime, program, ins, 0, libm::fmodf(dividend, divisor));
        }
        20..=24 => {
            let lhs = read_int(runtime, program, ins, 1, rng, game_manager);
            let rhs = read_int(runtime, program, ins, 2, rng, game_manager);
            let value = match ins.opcode {
                20 => (lhs as u32).wrapping_add(rhs as u32).cast_signed(),
                21 => (lhs as u32).wrapping_sub(rhs as u32).cast_signed(),
                22 => (lhs as u32).wrapping_mul(rhs as u32).cast_signed(),
                23 => {
                    if rhs == 0 {
                        0
                    } else {
                        lhs.wrapping_div(rhs)
                    }
                }
                _ => {
                    if rhs == 0 {
                        0
                    } else {
                        lhs.wrapping_rem(rhs)
                    }
                }
            };
            write_int(runtime, program, ins, 0, value, game_manager);
        }
        25..=29 => {
            let lhs = read_float(runtime, program, ins, 1, rng, game_manager);
            let rhs = read_float(runtime, program, ins, 2, rng, game_manager);
            let value = match ins.opcode {
                25 => lhs + rhs,
                26 => lhs - rhs,
                27 => lhs * rhs,
                28 => lhs / rhs,
                _ => libm::fmodf(lhs, rhs),
            };
            write_float(runtime, program, ins, 0, value);
        }
        30 | 31 => {
            let value = read_int_destination(runtime, program, ins, 0, game_manager);
            let value = if ins.opcode == 30 {
                value.wrapping_add(1)
            } else {
                value.wrapping_sub(1)
            };
            write_int(runtime, program, ins, 0, value, game_manager);
        }
        32 => {
            let angle = read_float(runtime, program, ins, 1, rng, game_manager);
            write_float(runtime, program, ins, 0, sin_f(angle));
        }
        33 => {
            let angle = read_float(runtime, program, ins, 1, rng, game_manager);
            write_float(runtime, program, ins, 0, cos_f(angle));
        }
        34 => {
            let x2 = read_float(runtime, program, ins, 1, rng, game_manager);
            let x1 = read_float(runtime, program, ins, 2, rng, game_manager);
            let y2 = read_float(runtime, program, ins, 3, rng, game_manager);
            let y1 = read_float(runtime, program, ins, 4, rng, game_manager);
            let angle = atan2_f(y2 - y1, x2 - x1);
            write_float(runtime, program, ins, 0, angle);
        }
        35 => {
            apply_interpolation_operation(runtime, program, ins, rng, game_manager);
        }
        36 => {
            install_interpolation_slot(runtime, program, ins, rng, game_manager);
        }
        37 => {
            let angle = read_float(runtime, program, ins, 0, rng, game_manager);
            write_float(runtime, program, ins, 0, add_normalize_angle(angle, 0.0));
        }
        38 => {
            let angle = read_float(runtime, program, ins, 2, rng, game_manager);
            let angle = add_normalize_angle(angle, 0.0);
            let magnitude = read_float(runtime, program, ins, 3, rng, game_manager);
            write_float(runtime, program, ins, 0, cos_f(angle) * magnitude);
            write_float(runtime, program, ins, 1, sin_f(angle) * magnitude);
        }
        39 => {
            let x1 = read_float(runtime, program, ins, 1, rng, game_manager);
            let x2 = read_float(runtime, program, ins, 3, rng, game_manager);
            let y1 = read_float(runtime, program, ins, 2, rng, game_manager);
            let y2 = read_float(runtime, program, ins, 4, rng, game_manager);
            let x_delta = x1 - x2;
            let y_delta = y1 - y2;
            write_float(
                runtime,
                program,
                ins,
                0,
                libm::sqrtf(x_delta * x_delta + y_delta * y_delta),
            );
        }
        40..=51 => {
            if let Some(target) = compare_operands(runtime, program, ins, rng, game_manager) {
                return Step::Jump(target);
            }
        }
        52 => {
            let raw_subroutine_id = program.arg_i(ins, 0);
            call_subroutine(runtime, program, ins, raw_subroutine_id);
            return Step::RestartContext;
        }
        53 => {
            if pop_context(runtime) {
                return Step::ReturnFromMain;
            }
            return Step::RestartContext;
        }
        54..=82 | 178 => {
            execute_movement_opcode(runtime, program, ins, rng, game_manager);
        }
        86..=95 => {
            return execute_remote_opcode(runtime, program, ins, rng, game_manager, remote);
        }
        96..=123 | 138 | 154 | 163 | 167 | 170..=172 => {
            execute_bullet_opcode(runtime, program, ins, rng, game_manager);
        }
        124..=137
        | 139..=153
        | 155..=157
        | 159..=162
        | 165..=166
        | 169
        | 173
        | 175
        | 177
        | 182..=183
        | 185..=187 => {
            return execute_state_late_opcode(
                runtime,
                program,
                ins,
                rng,
                game_manager,
                timing,
            );
        }
        // Unhandled default slots remain no-ops.
        _ => {}
    }
    Step::Advance
}

const PRIMARY_MOVEMENT_EASING_MASK: u32 = 0x0000_3800;
const PRIMARY_ALTERNATE_ANM_BANK: u32 = 0x8000_0000;
const SECONDARY_NO_DEATH: u32 = 0x0000_0008;

fn set_movement_mode(runtime: &mut EclRuntime, mode: u32) {
    runtime.primary_flags = (runtime.primary_flags & !PRIMARY_MOVEMENT_MODE_MASK)
        | ((mode & 3) << 9);
}

fn set_movement_easing(runtime: &mut EclRuntime, easing: i32) {
    runtime.primary_flags = (runtime.primary_flags & !PRIMARY_MOVEMENT_EASING_MASK)
        | (((easing as u32) & 7) << 11);
}

fn clamp_position_to_movement_bounds(runtime: &mut EclRuntime) {
    if runtime.primary_flags & PRIMARY_CLAMP_POSITION == 0 {
        return;
    }
    if runtime.position.x < runtime.movement_lower_bounds.x {
        runtime.position.x = runtime.movement_lower_bounds.x;
    } else if runtime.position.x > runtime.movement_upper_bounds.x {
        runtime.position.x = runtime.movement_upper_bounds.x;
    }
    if runtime.position.y < runtime.movement_lower_bounds.y {
        runtime.position.y = runtime.movement_lower_bounds.y;
    } else if runtime.position.y > runtime.movement_upper_bounds.y {
        runtime.position.y = runtime.movement_upper_bounds.y;
    }
}

fn set_primary_anm_scripts(
    runtime: &mut EclRuntime,
    script0: i32,
    script1: i32,
    script2: i32,
    script3: i32,
    script4: i32,
    special: i32,
) {
    runtime.idle_initial_anm = script0 as i16;
    runtime.move_left_anm = script1 as i16;
    runtime.move_right_anm = script2 as i16;
    runtime.idle_from_left_anm = script3 as i16;
    runtime.idle_from_right_anm = script4 as i16;
    runtime.special_anm_script = special as i16;
    runtime.anm_direction = -1;
}

fn set_extra_anm_script(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) {
    let _unused_index = read_int(runtime, program, ins, 0, rng, game_manager);
    let script = read_int(runtime, program, ins, 1, rng, game_manager);
    if script >= 0 {
        let alternate = runtime.primary_flags & PRIMARY_ALTERNATE_ANM_BANK != 0;
        let vm_index = read_int(runtime, program, ins, 0, rng, game_manager);
        let script_index = read_int(runtime, program, ins, 1, rng, game_manager);
        runtime.anm_events.push(EclAnmEvent::SetExtraScript {
            alternate,
            vm_index,
            script: script_index,
        });
    } else {
        let vm_index = read_int(runtime, program, ins, 0, rng, game_manager);
        runtime.anm_events.push(EclAnmEvent::ClearExtraScript { vm_index });
    }
}

fn configure_polar_motion(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) {
    let angle = add_normalize_angle(
        read_float(runtime, program, ins, 2, rng, game_manager),
        0.0,
    );
    let delta_x = cos_f(angle)
        * read_float(runtime, program, ins, 3, rng, game_manager)
        * read_int(runtime, program, ins, 0, rng, game_manager) as f32;
    let delta_y = sin_f(angle)
        * read_float(runtime, program, ins, 3, rng, game_manager)
        * read_int(runtime, program, ins, 0, rng, game_manager) as f32;
    runtime.movement_delta_floats = [delta_x, delta_y, 0.0];
    runtime.movement_origin = runtime.world_position;
    let duration = read_int(runtime, program, ins, 0, rng, game_manager);
    runtime.movement_duration = duration;
    runtime.movement_timer.set_current(duration);
    let easing = read_int(runtime, program, ins, 1, rng, game_manager);
    set_movement_easing(runtime, easing);
    set_movement_mode(runtime, 2);
    if runtime.primary_flags & PRIMARY_MIRROR_MOVEMENT_X != 0 {
        runtime.movement_delta_floats[0] = -runtime.movement_delta_floats[0];
    }
}

fn configure_relative_motion(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) {
    let target = Float3::new(
        read_float(runtime, program, ins, 2, rng, game_manager),
        read_float(runtime, program, ins, 3, rng, game_manager),
        0.0,
    );
    let delta = target - runtime.world_position;
    runtime.movement_delta_floats = delta.to_array();
    runtime.movement_origin = runtime.position;
    let duration = read_int(runtime, program, ins, 0, rng, game_manager);
    runtime.movement_duration = duration;
    runtime.movement_timer.set_current(duration);
    let easing = read_int(runtime, program, ins, 1, rng, game_manager);
    set_movement_easing(runtime, easing);
    set_movement_mode(runtime, 2);
    runtime.velocity = Float3::default();
    if runtime.primary_flags & PRIMARY_MIRROR_MOVEMENT_X != 0 {
        runtime.movement_delta_floats[0] = -runtime.movement_delta_floats[0];
    }
}

fn start_timed_polar_displacement(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    angle: f32,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) {
    let cosine = cos_f(angle);
    let sine = sin_f(angle);
    let cos_delta = cosine
        * read_float(runtime, program, ins, 2, rng, game_manager)
        * read_int(runtime, program, ins, 0, rng, game_manager) as f32;
    let sin_delta = sine
        * read_float(runtime, program, ins, 2, rng, game_manager)
        * read_int(runtime, program, ins, 0, rng, game_manager) as f32;
    runtime.movement_delta_floats = [cos_delta, sin_delta, 0.0];
    runtime.movement_origin = runtime.world_position;
    let duration = read_int(runtime, program, ins, 0, rng, game_manager);
    runtime.movement_duration = duration;
    runtime.movement_timer.set_current(duration);
    let easing = read_int(runtime, program, ins, 1, rng, game_manager);
    set_movement_easing(runtime, easing);
    set_movement_mode(runtime, 2);
}

fn begin_boundary_aware_move(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) {
    let mut angle = if runtime.side_player_position.x < runtime.position.x {
        add_normalize_angle(rng.f32_in_range(1.5707964) + 2.3561945, 0.0)
    } else {
        rng.f32_in_range(PI / 2.0) - PI / 4.0
    };
    let position = runtime.position;
    if position.x < runtime.movement_lower_bounds.x + 96.0 {
        if angle > 1.5707964 {
            angle = PI - angle;
        } else if angle < -1.5707964 {
            angle = -PI - angle;
        }
    }
    if position.x > runtime.movement_upper_bounds.x - 96.0 {
        if (0.0..1.5707964).contains(&angle) {
            angle = PI - runtime.movement_angle;
        } else if (-1.5707964..=0.0).contains(&angle) {
            angle = -PI - angle;
        }
    }
    if position.y < runtime.movement_lower_bounds.y + 48.0 && angle < 0.0 {
        angle = -angle;
    }
    if position.y > runtime.movement_upper_bounds.y - 48.0 && angle > 0.0 {
        angle = -angle;
    }
    if read_int(runtime, program, ins, 0, rng, game_manager) <= 0 {
        runtime.movement_angle = angle;
        runtime.speed = read_float(runtime, program, ins, 2, rng, game_manager);
        set_movement_mode(runtime, 1);
        runtime.movement_duration = 0;
        runtime.movement_timer.set_current(0);
    } else {
        start_timed_polar_displacement(runtime, program, ins, angle, rng, game_manager);
    }
}

fn execute_movement_opcode(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &mut GameManagerState,
) {
    match ins.opcode {
        54 => {
            let script = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.anm_events.push(EclAnmEvent::SetMainScript {
                alternate: false,
                script,
            });
            runtime.primary_flags &= !PRIMARY_ALTERNATE_ANM_BANK;
        }
        55 => {
            let base = read_int(runtime, program, ins, 0, rng, game_manager);
            set_primary_anm_scripts(
                runtime,
                base,
                base.wrapping_add(1),
                base.wrapping_add(2),
                base.wrapping_add(3),
                base.wrapping_add(4),
                base.wrapping_add(5),
            );
            runtime.primary_flags &= !PRIMARY_ALTERNATE_ANM_BANK;
        }
        56 => {
            let s0 = read_int(runtime, program, ins, 0, rng, game_manager);
            let s1 = read_int(runtime, program, ins, 1, rng, game_manager);
            let s2 = read_int(runtime, program, ins, 2, rng, game_manager);
            let s3 = read_int(runtime, program, ins, 3, rng, game_manager);
            let s4 = read_int(runtime, program, ins, 4, rng, game_manager);
            let s5 = read_int(runtime, program, ins, 5, rng, game_manager);
            set_primary_anm_scripts(runtime, s0, s1, s2, s3, s4, s5);
            runtime.primary_flags &= !PRIMARY_ALTERNATE_ANM_BANK;
        }
        57 => {
            set_extra_anm_script(runtime, program, ins, rng, game_manager);
            runtime.primary_flags &= !PRIMARY_ALTERNATE_ANM_BANK;
        }
        58 => {
            let script = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.anm_events.push(EclAnmEvent::SetMainScript {
                alternate: true,
                script,
            });
            runtime.primary_flags |= PRIMARY_ALTERNATE_ANM_BANK;
        }
        59 => {
            let base = read_int(runtime, program, ins, 0, rng, game_manager);
            set_primary_anm_scripts(
                runtime,
                base,
                base.wrapping_add(1),
                base.wrapping_add(2),
                base.wrapping_add(3),
                base.wrapping_add(4),
                base.wrapping_add(5),
            );
            runtime.primary_flags |= PRIMARY_ALTERNATE_ANM_BANK;
        }
        60 => {
            let s0 = read_int(runtime, program, ins, 0, rng, game_manager);
            let s1 = read_int(runtime, program, ins, 1, rng, game_manager);
            let s2 = read_int(runtime, program, ins, 2, rng, game_manager);
            let s3 = read_int(runtime, program, ins, 3, rng, game_manager);
            let s4 = read_int(runtime, program, ins, 4, rng, game_manager);
            let s5 = read_int(runtime, program, ins, 5, rng, game_manager);
            set_primary_anm_scripts(runtime, s0, s1, s2, s3, s4, s5);
            runtime.primary_flags |= PRIMARY_ALTERNATE_ANM_BANK;
        }
        61 => {
            runtime.primary_flags |= PRIMARY_ALTERNATE_ANM_BANK;
            set_extra_anm_script(runtime, program, ins, rng, game_manager);
        }
        62 => {
            let alternate = runtime.primary_flags & PRIMARY_ALTERNATE_ANM_BANK != 0;
            runtime.anm_events.push(EclAnmEvent::PlaySpecial {
                alternate,
                script: runtime.special_anm_script,
            });
        }
        63 => {
            let x = read_float(runtime, program, ins, 0, rng, game_manager);
            let y = read_float(runtime, program, ins, 1, rng, game_manager);
            runtime.position.x = x;
            runtime.position.y = y;
            runtime.position.z = 0.0;
            clamp_position_to_movement_bounds(runtime);
        }
        64 => configure_relative_motion(runtime, program, ins, rng, game_manager),
        65 => {
            let angle = read_float(runtime, program, ins, 0, rng, game_manager);
            runtime.movement_angle = add_normalize_angle(angle, 0.0);
            runtime.speed = read_float(runtime, program, ins, 1, rng, game_manager);
            set_movement_mode(runtime, 1);
            runtime.movement_duration = 0;
            runtime.movement_timer.set_current(0);
        }
        66 => {
            if read_int(runtime, program, ins, 0, rng, game_manager) <= 0 {
                let angle = read_float(runtime, program, ins, 2, rng, game_manager);
                runtime.movement_angle = add_normalize_angle(angle, 0.0);
                runtime.speed = read_float(runtime, program, ins, 3, rng, game_manager);
                set_movement_mode(runtime, 1);
                runtime.movement_duration = 0;
                runtime.movement_timer.set_current(0);
            } else {
                configure_polar_motion(runtime, program, ins, rng, game_manager);
            }
        }
        67 => begin_boundary_aware_move(runtime, program, ins, rng, game_manager),
        68 => {
            let offset = read_float(runtime, program, ins, 0, rng, game_manager);
            let player_angle = angle_to_player(runtime.side_player_position, runtime.position);
            runtime.movement_angle = add_normalize_angle(offset, player_angle);
            runtime.speed = read_float(runtime, program, ins, 1, rng, game_manager);
        }
        69 => {
            if read_int(runtime, program, ins, 0, rng, game_manager) <= 0 {
                let offset = read_float(runtime, program, ins, 2, rng, game_manager);
                let player_angle = angle_to_player(runtime.side_player_position, runtime.position);
                runtime.movement_angle = add_normalize_angle(offset, player_angle);
                runtime.speed = read_float(runtime, program, ins, 3, rng, game_manager);
                set_movement_mode(runtime, 1);
                let duration = read_int(runtime, program, ins, 0, rng, game_manager);
                runtime.movement_duration = duration;
                runtime.movement_timer.set_current(duration);
            } else {
                configure_polar_motion(runtime, program, ins, rng, game_manager);
            }
        }
        70 => {
            runtime.angular_velocity = read_float(runtime, program, ins, 0, rng, game_manager);
            set_movement_mode(runtime, 1);
        }
        71 => {
            runtime.acceleration = read_float(runtime, program, ins, 0, rng, game_manager);
            set_movement_mode(runtime, 1);
        }
        72 => {
            let duration = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.movement_duration = duration;
            runtime.movement_timer.set_current(duration);
            runtime.movement_origin.x = read_float(runtime, program, ins, 1, rng, game_manager);
            runtime.movement_origin.y = read_float(runtime, program, ins, 2, rng, game_manager);
            runtime.orbit_angle = read_float(runtime, program, ins, 3, rng, game_manager);
            runtime.orbit_angular_velocity =
                read_float(runtime, program, ins, 4, rng, game_manager);
            runtime.orbit_radius = read_float(runtime, program, ins, 5, rng, game_manager);
            runtime.radial_velocity = read_float(runtime, program, ins, 6, rng, game_manager);
            set_movement_mode(runtime, 3);
        }
        73 => {
            let duration = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.movement_duration = duration;
            runtime.movement_timer.set_current(duration);
            runtime.movement_origin = runtime.position;
            runtime.orbit_angle = read_float(runtime, program, ins, 1, rng, game_manager);
            runtime.orbit_angular_velocity =
                read_float(runtime, program, ins, 2, rng, game_manager);
            runtime.orbit_radius = 0.0;
            runtime.radial_velocity = read_float(runtime, program, ins, 3, rng, game_manager);
            set_movement_mode(runtime, 3);
        }
        74 => {
            let duration = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.movement_duration = duration;
            runtime.movement_timer.set_current(duration);
            runtime.orbit_angular_velocity =
                read_float(runtime, program, ins, 1, rng, game_manager);
            runtime.radial_velocity = read_float(runtime, program, ins, 2, rng, game_manager);
            set_movement_mode(runtime, 3);
        }
        75 => {
            runtime.movement_lower_bounds.x =
                read_float(runtime, program, ins, 0, rng, game_manager);
            runtime.movement_lower_bounds.y =
                read_float(runtime, program, ins, 1, rng, game_manager);
            runtime.movement_upper_bounds.x =
                read_float(runtime, program, ins, 2, rng, game_manager);
            runtime.movement_upper_bounds.y =
                read_float(runtime, program, ins, 3, rng, game_manager);
            runtime.primary_flags |= PRIMARY_CLAMP_POSITION;
        }
        76 => runtime.primary_flags &= !PRIMARY_CLAMP_POSITION,
        77 => {
            runtime.hitbox_dimensions.x =
                read_float(runtime, program, ins, 0, rng, game_manager);
            runtime.hitbox_dimensions.y =
                read_float(runtime, program, ins, 1, rng, game_manager);
        }
        78 => {
            runtime.secondary_hitbox_dimensions.x =
                read_float(runtime, program, ins, 0, rng, game_manager);
            runtime.secondary_hitbox_dimensions.y =
                read_float(runtime, program, ins, 1, rng, game_manager);
        }
        79 => {
            let movement = read_int(runtime, program, ins, 0, rng, game_manager);
            let previous_secondary = runtime.secondary_flags;
            let previous_primary = runtime.primary_flags;
            runtime.primary_flags = (previous_primary & !0x0200_005C)
                | (u32::from(movement & 0x01 == 0) << 6)
                | (u32::from(movement & 0x02 == 0) << 2)
                | (u32::from(movement & 0x04 == 0) << 3)
                | (u32::from(movement & 0x08 != 0) << 4)
                | (u32::from(movement & 0x10 != 0) << 25);
            runtime.secondary_flags =
                (previous_secondary & !SECONDARY_NO_DEATH)
                    | (u32::from(movement & 0x20 != 0) << 3);
        }
        80 => {
            let movement = read_int(runtime, program, ins, 0, rng, game_manager);
            if movement & 0x01 != 0 {
                runtime.primary_flags &= !(1 << 6);
            }
            if movement & 0x02 != 0 {
                runtime.primary_flags &= !(1 << 2);
            }
            if movement & 0x04 != 0 {
                runtime.primary_flags &= !(1 << 3);
            }
            if movement & 0x08 != 0 {
                runtime.primary_flags |= 1 << 4;
            }
            if movement & 0x10 != 0 {
                runtime.primary_flags |= 1 << 25;
            }
            if movement & 0x20 != 0 {
                runtime.secondary_flags |= SECONDARY_NO_DEATH;
            }
        }
        81 => {
            let movement = read_int(runtime, program, ins, 0, rng, game_manager);
            if movement & 0x01 != 0 {
                runtime.primary_flags |= 1 << 6;
            }
            if movement & 0x02 != 0 {
                runtime.primary_flags |= 1 << 2;
            }
            if movement & 0x04 != 0 {
                runtime.primary_flags |= 1 << 3;
            }
            if movement & 0x08 != 0 {
                runtime.primary_flags &= !(1 << 4);
            }
            if movement & 0x10 != 0 {
                runtime.primary_flags &= !(1 << 25);
            }
            if movement & 0x20 != 0 {
                runtime.secondary_flags &= !SECONDARY_NO_DEATH;
            }
        }
        82 => {
            let magnitude = read_float(runtime, program, ins, 0, rng, game_manager);
            runtime.minimum_player_distance_squared = magnitude * magnitude;
        }
        178 => move_random_biased(runtime, program, ins, rng, game_manager),
        _ => {}
    }
}

fn wire_slice<'a>(program: &'a EclFile, ins: &Instruction, offset: usize, len: usize) -> &'a [u8] {
    let start = ins
        .off
        .checked_add(crate::formats::ecl::INSTRUCTION_HEADER_BYTES)
        .and_then(|base| base.checked_add(offset));
    let Some(start) = start else {
        return &[];
    };
    program
        .data()
        .get(start..start.saturating_add(len))
        .unwrap_or(&[])
}

fn wire_u16(program: &EclFile, ins: &Instruction, offset: usize) -> u16 {
    let bytes = wire_slice(program, ins, offset, 2);
    if bytes.len() < 2 {
        return 0;
    }
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn wire_i16(program: &EclFile, ins: &Instruction, offset: usize) -> i16 {
    wire_u16(program, ins, offset) as i16
}

fn wire_u32(program: &EclFile, ins: &Instruction, offset: usize) -> u32 {
    let bytes = wire_slice(program, ins, offset, 4);
    if bytes.len() < 4 {
        return 0;
    }
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

fn wire_i32(program: &EclFile, ins: &Instruction, offset: usize) -> i32 {
    wire_u32(program, ins, offset).cast_signed()
}

fn wire_f32(program: &EclFile, ins: &Instruction, offset: usize) -> f32 {
    f32::from_bits(wire_u32(program, ins, offset))
}

fn wire_u8(program: &EclFile, ins: &Instruction, offset: usize) -> u8 {
    wire_slice(program, ins, offset, 1).first().copied().unwrap_or(0)
}

fn operand_mask_bit(ins: &Instruction, flag_index: usize) -> bool {
    flag_index < 16 && (ins.parameter_mask & (1u16 << flag_index)) != 0
}

fn read_laser_float(
    runtime: &EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    byte_offset: usize,
    flag_index: usize,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) -> f32 {
    let raw = wire_f32(program, ins, byte_offset);
    if operand_mask_bit(ins, flag_index) {
        runtime.resolve_float(raw, rng, game_manager)
    } else {
        raw
    }
}

fn read_laser_int(
    runtime: &EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    byte_offset: usize,
    flag_index: usize,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) -> i32 {
    let raw = wire_i32(program, ins, byte_offset);
    if operand_mask_bit(ins, flag_index) {
        runtime.resolve_int(raw, rng, game_manager)
    } else {
        raw
    }
}

fn dispatch_shot_instruction(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) {
    let mut descriptor = runtime.bullet_descriptor.clone();
    descriptor.position = runtime.world_position + runtime.shoot_offset;
    let raw_bullet_type = wire_i16(program, ins, 0);
    descriptor.bullet_type = if operand_mask_bit(ins, 0) {
        runtime.resolve_int(i32::from(raw_bullet_type), rng, game_manager) as i16
    } else {
        raw_bullet_type
    };
    descriptor.aim_mode = (ins.opcode - 96) as u16;
    let raw_count1 = wire_i32(program, ins, 4);
    descriptor.count1 = if operand_mask_bit(ins, 2) {
        runtime.resolve_int(raw_count1, rng, game_manager) as i16
    } else {
        raw_count1 as i16
    };
    let raw_count2 = wire_i32(program, ins, 8);
    descriptor.count2 = if operand_mask_bit(ins, 3) {
        runtime.resolve_int(raw_count2, rng, game_manager) as i16
    } else {
        raw_count2 as i16
    };
    let raw_angle = wire_f32(program, ins, 20);
    descriptor.angle = if operand_mask_bit(ins, 6) {
        runtime.resolve_float(raw_angle, rng, game_manager)
    } else {
        raw_angle
    };
    let raw_speed1 = wire_f32(program, ins, 12);
    descriptor.speed1 = if operand_mask_bit(ins, 4) {
        runtime.resolve_float(raw_speed1, rng, game_manager)
    } else {
        raw_speed1
    };
    let raw_angle_step = wire_f32(program, ins, 24);
    descriptor.angle_step = if operand_mask_bit(ins, 7) {
        runtime.resolve_float(raw_angle_step, rng, game_manager)
    } else {
        raw_angle_step
    };
    let raw_speed2 = wire_f32(program, ins, 16);
    descriptor.speed2 = if operand_mask_bit(ins, 5) {
        runtime.resolve_float(raw_speed2, rng, game_manager)
    } else {
        raw_speed2
    };
    descriptor.unknown_1fa = 0;
    descriptor.transform_flags = wire_u32(program, ins, 28);
    let raw_color = i32::from(wire_i16(program, ins, 2));
    descriptor.color = if operand_mask_bit(ins, 1) {
        runtime.resolve_int(raw_color, rng, game_manager) as i16
    } else {
        raw_color as i16
    };
    runtime.bullet_descriptor = descriptor.clone();
    runtime
        .bullet_events
        .push(EclBulletEvent::SpawnBulletPattern { descriptor });
}

fn execute_bullet_opcode(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &mut GameManagerState,
) {
    match ins.opcode {
        96..=104 => {
            if runtime.life > 0 {
                if runtime.primary_flags & 0x4000 != 0 {
                    runtime.pending_shot_instruction = [0; 0x2C];
                    let bytes = program
                        .data()
                        .get(ins.off..ins.off.saturating_add(0x2C))
                        .unwrap_or(&[]);
                    let count = bytes.len().min(0x2C);
                    runtime.pending_shot_instruction[..count].copy_from_slice(&bytes[..count]);
                } else {
                    dispatch_shot_instruction(runtime, program, ins, rng, game_manager);
                }
            }
        }
        105 => {
            let frames = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.shoot_interval_frames = frames;
            if frames != 0 {
                runtime.shoot_interval_timer.set_current(0);
            }
        }
        106 => {
            let frames = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.shoot_interval_frames = frames;
            if frames != 0 {
                let offset = rng.u32_mod(frames as u32) as i32;
                runtime.shoot_interval_timer.set_current(offset);
            }
        }
        107 => runtime.primary_flags |= 0x4000,
        108 => runtime.primary_flags &= !0x4000,
        109 => {
            runtime.bullet_descriptor.position = runtime.position + runtime.shoot_offset;
            let descriptor = runtime.bullet_descriptor.clone();
            runtime
                .bullet_events
                .push(EclBulletEvent::SpawnBulletPattern { descriptor });
        }
        110 => {
            let x = read_float(runtime, program, ins, 0, rng, game_manager);
            let y = read_float(runtime, program, ins, 1, rng, game_manager);
            runtime.shoot_offset.x = x;
            runtime.shoot_offset.y = y;
            runtime.shoot_offset.z = 0.0;
        }
        111 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            let kind = read_int(runtime, program, ins, 1, rng, game_manager) as u32;
            let allow = read_int(runtime, program, ins, 2, rng, game_manager);
            let int0 = read_int(runtime, program, ins, 3, rng, game_manager);
            let int1 = read_int(runtime, program, ins, 4, rng, game_manager);
            let float0 = read_float(runtime, program, ins, 5, rng, game_manager);
            let float1 = read_float(runtime, program, ins, 6, rng, game_manager);
            if let Ok(index) = usize::try_from(index)
                && let Some(record) = runtime.bullet_descriptor.transforms.get_mut(index)
            {
                record.kind = kind;
                record.allow_while_active = allow;
                record.int0 = int0;
                record.int1 = int1;
                record.float0 = float0;
                record.float1 = float1;
            }
        }
        112 => runtime
            .bullet_events
            .push(EclBulletEvent::ClearBulletsForTransition),
        113 => {
            let sound = read_int(runtime, program, ins, 0, rng, game_manager);
            if sound >= 0 {
                runtime.bullet_descriptor.spawn_sound =
                    read_int(runtime, program, ins, 0, rng, game_manager);
                runtime.bullet_descriptor.transform_flags |= 0x200;
            } else {
                runtime.bullet_descriptor.transform_flags &= !0x200;
            }
            runtime.bullet_descriptor.transform_sound =
                read_int(runtime, program, ins, 1, rng, game_manager);
        }
        114 | 115 => {
            let mut descriptor = runtime.laser_descriptor.clone();
            descriptor.position = runtime.world_position + runtime.shoot_offset;
            descriptor.bullet_type = wire_u16(program, ins, 0) as i16;
            let raw_color = i32::from(wire_i16(program, ins, 2));
            descriptor.color = if operand_mask_bit(ins, 1) {
                runtime.resolve_int(raw_color, rng, game_manager) as i16
            } else {
                raw_color as i16
            };
            descriptor.angle = read_laser_float(runtime, program, ins, 4, 2, rng, game_manager);
            descriptor.speed1 = read_laser_float(runtime, program, ins, 8, 3, rng, game_manager);
            descriptor.laser_start_offset =
                read_laser_float(runtime, program, ins, 0x0C, 4, rng, game_manager);
            descriptor.laser_end_offset =
                read_laser_float(runtime, program, ins, 0x10, 5, rng, game_manager);
            descriptor.laser_start_length =
                read_laser_float(runtime, program, ins, 0x14, 6, rng, game_manager);
            descriptor.laser_width =
                read_laser_float(runtime, program, ins, 0x18, 7, rng, game_manager);
            descriptor.laser_start_time =
                read_laser_int(runtime, program, ins, 0x1C, 8, rng, game_manager);
            descriptor.laser_duration =
                read_laser_int(runtime, program, ins, 0x20, 9, rng, game_manager);
            descriptor.laser_despawn_duration =
                read_laser_int(runtime, program, ins, 0x24, 10, rng, game_manager);
            descriptor.laser_hitbox_start_time = wire_i32(program, ins, 0x28);
            descriptor.laser_hitbox_end_delay = wire_i32(program, ins, 0x2C);
            descriptor.transform_flags = wire_u32(program, ins, 0x30);
            descriptor.aim_mode = u16::from(ins.opcode != 115);
            let laser = Laser::from_descriptor(&descriptor, runtime.side_player_position);
            let slot = runtime.selected_laser_slot;
            runtime.laser_descriptor = descriptor.clone();
            if let Ok(index) = usize::try_from(slot)
                && let Some(entry) = runtime.laser_slots.get_mut(index)
            {
                *entry = Some(laser);
            }
            runtime.bullet_events.push(EclBulletEvent::SpawnLaserPattern {
                slot_index: slot,
                descriptor,
            });
        }
        116 => {
            runtime.selected_laser_slot = read_int(runtime, program, ins, 0, rng, game_manager);
        }
        117 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            let exists = usize::try_from(index)
                .ok()
                .and_then(|i| runtime.laser_slots.get(i))
                .is_some_and(Option::is_some);
            if exists {
                let delta = read_float(runtime, program, ins, 1, rng, game_manager);
                if let Some(laser) = usize::try_from(index)
                    .ok()
                    .and_then(|i| runtime.laser_slots.get_mut(i))
                    .and_then(Option::as_mut)
                {
                    laser.angle = add_normalize_angle(laser.angle, delta);
                }
            }
        }
        118 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if let Some(laser) = usize::try_from(index)
                .ok()
                .and_then(|i| runtime.laser_slots.get(i))
                .and_then(Option::as_ref)
            {
                let laser_position = laser.position;
                let offset = read_float(runtime, program, ins, 1, rng, game_manager);
                let aimed =
                    angle_to_player(runtime.side_player_position, laser_position) + offset;
                if let Some(laser) = usize::try_from(index)
                    .ok()
                    .and_then(|i| runtime.laser_slots.get_mut(i))
                    .and_then(Option::as_mut)
                {
                    laser.angle = aimed;
                }
            }
        }
        119 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if runtime
                .laser_slots
                .get(usize::try_from(index).unwrap_or(usize::MAX))
                .is_some_and(Option::is_some)
            {
                let x = read_float(runtime, program, ins, 1, rng, game_manager)
                    + runtime.world_position.x;
                let y = read_float(runtime, program, ins, 2, rng, game_manager)
                    + runtime.world_position.y;
                let z = read_float(runtime, program, ins, 3, rng, game_manager)
                    + runtime.world_position.z;
                if let Some(laser) = usize::try_from(index)
                    .ok()
                    .and_then(|i| runtime.laser_slots.get_mut(i))
                    .and_then(Option::as_mut)
                {
                    laser.position = Float3::new(x, y, z);
                }
            }
        }
        120 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            let active = usize::try_from(index)
                .ok()
                .and_then(|i| runtime.laser_slots.get(i))
                .and_then(Option::as_ref)
                .is_some_and(|laser| laser.in_use != 0);
            runtime.context.int_variables_5c[2] = i32::from(active);
        }
        121 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if let Some(laser) = usize::try_from(index)
                .ok()
                .and_then(|i| runtime.laser_slots.get_mut(i))
                .and_then(Option::as_mut)
                && laser.in_use != 0
                && laser.state < 2
            {
                laser.state = 2;
                laser.timer.set_current(0);
                laser.width = laser.current_width;
            }
        }
        138 => {
            runtime.death_effect_variant0 = wire_u8(program, ins, 0) as i8;
            runtime.death_effect_variant1 = wire_u8(program, ins, 1);
            runtime.death_effect_variant2 = wire_u8(program, ins, 2);
        }
        154 => {
            runtime.laser_slots.fill(None);
        }
        163 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime
                .bullet_events
                .push(EclBulletEvent::SetManagerProtocolValue(value));
        }
        167 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if usize::try_from(index)
                .ok()
                .and_then(|i| runtime.laser_slots.get(i))
                .is_some_and(Option::is_some)
            {
                let angle = read_float(runtime, program, ins, 1, rng, game_manager);
                if let Some(laser) = usize::try_from(index)
                    .ok()
                    .and_then(|i| runtime.laser_slots.get_mut(i))
                    .and_then(Option::as_mut)
                {
                    laser.angle = angle;
                }
            }
        }
        170 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if usize::try_from(index)
                .ok()
                .and_then(|i| runtime.laser_slots.get(i))
                .is_some_and(Option::is_some)
            {
                let hide = read_int(runtime, program, ins, 1, rng, game_manager) as u8;
                if let Some(laser) = usize::try_from(index)
                    .ok()
                    .and_then(|i| runtime.laser_slots.get_mut(i))
                    .and_then(Option::as_mut)
                {
                    laser.hide_cap_during_startup = hide;
                }
            }
        }
        171 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if usize::try_from(index)
                .ok()
                .and_then(|i| runtime.laser_slots.get(i))
                .is_some_and(Option::is_some)
            {
                let length = read_float(runtime, program, ins, 1, rng, game_manager);
                if let Some(laser) = usize::try_from(index)
                    .ok()
                    .and_then(|i| runtime.laser_slots.get_mut(i))
                    .and_then(Option::as_mut)
                {
                    laser.start_length = length;
                }
            }
        }
        172 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if usize::try_from(index)
                .ok()
                .and_then(|i| runtime.laser_slots.get(i))
                .is_some_and(Option::is_some)
            {
                let start = read_float(runtime, program, ins, 1, rng, game_manager);
                let end = read_float(runtime, program, ins, 2, rng, game_manager);
                if let Some(laser) = usize::try_from(index)
                    .ok()
                    .and_then(|i| runtime.laser_slots.get_mut(i))
                    .and_then(Option::as_mut)
                {
                    laser.start_offset = start;
                    laser.end_offset = end;
                }
            }
        }
        _ => {}
    }
}

fn move_random_biased(
    runtime: &mut EclRuntime,
    program: &EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &GameManagerState,
) {
    let mut angle = if rng.u32_mod(4) != 0 {
        if runtime.side_player_position.x < runtime.position.x {
            if runtime.position.x - runtime.side_player_position.x
                < runtime.side_player_position.x + 384.0 - runtime.position.x
            {
                add_normalize_angle(rng.f32_in_range(PI / 2.0) + 2.356_194_5, 0.0)
            } else {
                add_normalize_angle(rng.f32_in_range(PI / 2.0) - PI / 4.0, 0.0)
            }
        } else if runtime.side_player_position.x - runtime.position.x
            < runtime.position.x - (runtime.side_player_position.x - 384.0)
        {
            rng.f32_in_range(PI / 2.0) - PI / 4.0
        } else {
            add_normalize_angle(rng.f32_in_range(PI / 2.0) + 2.356_194_5, 0.0)
        }
    } else {
        rng.f32_signed_in_range(PI)
    };
    if runtime.position.y < runtime.movement_lower_bounds.y + 48.0 && angle < 0.0 {
        angle = -angle;
    }
    if runtime.position.y > runtime.movement_upper_bounds.y - 48.0 && angle > 0.0 {
        angle = -angle;
    }
    if read_int(runtime, program, ins, 0, rng, game_manager) <= 0 {
        runtime.movement_angle = angle;
        runtime.speed = read_float(runtime, program, ins, 2, rng, game_manager);
        set_movement_mode(runtime, 1);
        runtime.movement_duration = 0;
        runtime.movement_timer.set_current(0);
    } else {
        start_timed_polar_displacement(runtime, program, ins, angle, rng, game_manager);
    }
}

fn spawn_ex_attack(runtime: &mut EclRuntime, kind: i32, position: Float3) {
    let side = 1i32.wrapping_sub(runtime.side_index);
    runtime.host_events.push(EclHostEvent::SpawnExAttack {
        kind,
        position,
        side,
        parameter_point: None,
    });
}

fn execute_remote_opcode(
    runtime: &mut EclRuntime,
    program: &mut EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &mut GameManagerState,
    remote: &mut dyn EclRemoteHost,
) -> Step {
    match ins.opcode {
        86 => {
            let value = if operand_mask_bit(ins, 1) {
                let remote_index =
                    read_int(runtime, program, ins, 2, rng, game_manager);
                remote.read_remote_int(
                    remote_index,
                    program.arg_i(ins, 1),
                    rng,
                    game_manager,
                )
            } else {
                program.arg_i(ins, 1)
            };
            write_int(runtime, program, ins, 0, value, game_manager);
        }
        87 => {
            let remote_index = read_int(runtime, program, ins, 2, rng, game_manager);
            if remote.remote_exists(remote_index) {
                let value = if operand_mask_bit(ins, 1) {
                    let remote_index =
                        read_int(runtime, program, ins, 2, rng, game_manager);
                    remote.read_remote_float(
                        remote_index,
                        program.arg_f(ins, 1),
                        rng,
                        game_manager,
                    )
                } else {
                    program.arg_f(ins, 1)
                };
                write_float(runtime, program, ins, 0, value);
            }
        }
        88 => {
            let remote_index = read_int(runtime, program, ins, 0, rng, game_manager);
            remote.call_remote(remote_index, program, program.arg_i(ins, 1));
        }
        89 => {
            let remote_index = read_int(runtime, program, ins, 0, rng, game_manager);
            if remote.remote_exists(remote_index) {
                let value = read_int(runtime, program, ins, 1, rng, game_manager);
                let remote_index = read_int(runtime, program, ins, 0, rng, game_manager);
                remote.schedule_remote_pending(remote_index, value as i16);
            }
        }
        93 | 94 => {
            if runtime.life > 0 {
                let subroutine = program.arg_i(ins, 0);
                let x = read_float(runtime, program, ins, 1, rng, game_manager);
                let y = read_float(runtime, program, ins, 2, rng, game_manager);
                let z = read_float(runtime, program, ins, 3, rng, game_manager);
                let score = read_int(runtime, program, ins, 6, rng, game_manager);
                let defeat_token_type =
                    read_int(runtime, program, ins, 5, rng, game_manager);
                let life = read_int(runtime, program, ins, 4, rng, game_manager);
                let mut position = Float3::new(x, y, z);
                if ins.opcode == 94 {
                    position += runtime.position;
                }
                let initial_variables =
                    EclVariableBanks::from_context(&runtime.context);
                runtime.host_events.push(EclHostEvent::SpawnEnemyRequest {
                    subroutine,
                    position,
                    life,
                    defeat_token_type,
                    score,
                    use_opposing_ecl_manager: 1,
                    relative: ins.opcode == 94,
                    initial_variables,
                });
            }
        }
        95 => {
            runtime.host_events.push(EclHostEvent::KillAllNonBossEnemies {
                transition_value: 8000,
                starting_value: 0,
            });
        }
        _ => {}
    }
    Step::Advance
}

fn execute_ex_instruction(
    runtime: &mut EclRuntime,
    index: i32,
    program: &EclFile,
    ins: &Instruction,
) {
    match index {
        0 => spawn_ex_attack(runtime, 1, runtime.position),
        1 => {
            let value10 = wire_i32(program, ins, 4);
            runtime
                .host_events
                .push(EclHostEvent::SetBothSideFlagBit0 { value: value10 });
            if value10 != 0 {
                runtime.host_events.push(EclHostEvent::PlaySound { id: 52 });
            }
        }
        2 => {
            let acceleration_magnitude = runtime.context.float_variables_3c[0];
            runtime.host_events.push(EclHostEvent::ResetBulletsForTimeStop {
                source_side: runtime.side_index,
                acceleration_magnitude,
            });
            runtime.host_events.push(EclHostEvent::PlaySound { id: 52 });
        }
        3 => spawn_ex_attack(runtime, 7, runtime.position),
        4 => spawn_ex_attack(runtime, 9, runtime.position),
        5 => spawn_ex_attack(runtime, 8, runtime.position),
        6 => {
            let position = Float3::new(
                runtime.context.float_variables_6c[0],
                runtime.context.float_variables_6c[1],
                0.0,
            );
            spawn_ex_attack(runtime, 10, position);
        }
        7 => {
            let position = Float3::new(
                runtime.context.float_variables_6c[0],
                runtime.context.float_variables_6c[1],
                runtime.context.float_variables_3c[0],
            );
            spawn_ex_attack(runtime, 11, position);
        }
        8 => {
            let position = Float3::new(
                runtime.context.float_variables_6c[0],
                runtime.context.float_variables_6c[1],
                runtime.context.float_variables_3c[0],
            );
            spawn_ex_attack(runtime, 12, position);
        }
        9 => {
            let angles = [PI / 2.0, 1.256_637_1, 1.884_955_6];
            let base = runtime.position;
            let side = 1i32.wrapping_sub(runtime.side_index);
            for angle in angles {
                let mut parameter = Float3::new(
                    cos_f(angle) * 64.0,
                    sin_f(angle) * 64.0,
                    0.0,
                );
                parameter += base;
                parameter.z = angle;
                runtime.host_events.push(EclHostEvent::SpawnExAttack {
                    kind: 22,
                    position: base,
                    side,
                    parameter_point: Some(parameter),
                });
            }
        }
        10 => spawn_ex_attack(runtime, 0x17, runtime.position),
        11 => spawn_ex_attack(runtime, 0x18, runtime.position),
        _ => {}
    }
}

fn execute_state_late_opcode(
    runtime: &mut EclRuntime,
    program: &mut EclFile,
    ins: &Instruction,
    rng: &mut Rng,
    game_manager: &mut GameManagerState,
    timing: EclTiming,
) -> Step {
    match ins.opcode {
        124 => {
            let sound_id = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.host_events.push(EclHostEvent::PlayPositionedSound {
                sound_id,
                x: runtime.position.x,
            });
        }
        125 => {
            let subroutine_id = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.pending_subroutine_id = subroutine_id as i16;
            runtime.context.current_instruction = Some(ins.off);
            return Step::RestartContext;
        }
        126 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            let index = read_int(runtime, program, ins, 1, rng, game_manager);
            if let Ok(index) = usize::try_from(index)
                && let Some(slot) = runtime.subroutine_slots.get_mut(index)
            {
                *slot = value as i16;
            }
        }
        127 => {
            let state = read_int(runtime, program, ins, 0, rng, game_manager);
            if state >= 0 {
                let _remote_slot = read_int(runtime, program, ins, 0, rng, game_manager);
                runtime.primary_flags |= 1 << 1;
                let slot = read_int(runtime, program, ins, 0, rng, game_manager);
                runtime.boss_slot = slot as u8;
                runtime.host_events.push(EclHostEvent::SetBossSlot {
                    slot,
                    active: true,
                });
                runtime
                    .host_events
                    .push(EclHostEvent::BossMarkerInterrupt { slot, state: 1 });
                runtime.minimum_player_distance_squared = 0.0;
            } else {
                let slot = i32::from(runtime.boss_slot);
                runtime.host_events.push(EclHostEvent::SetBossSlot {
                    slot,
                    active: false,
                });
                runtime.primary_flags &= !(1 << 1);
                runtime
                    .host_events
                    .push(EclHostEvent::BossMarkerInterrupt { slot, state: 2 });
                runtime.attached_effect_count = 0;
                runtime.host_events.push(EclHostEvent::BossMarkerPosition {
                    slot,
                    position: Float3::new(-999.0, -999.0, 0.0),
                });
            }
        }
        128 => {
            runtime.attached_effect_distance = program.arg_f(ins, 4);
            runtime.attached_effect_count =
                runtime.attached_effect_count.wrapping_add(1);
        }
        129 => {
            let byte = wire_u8(program, ins, 0);
            runtime.primary_flags =
                (runtime.primary_flags & !(7 << 17)) | ((u32::from(byte) & 7) << 17);
        }
        130 => {
            runtime.death_callback_sub_id = wire_i16(program, ins, 0);
        }
        131 => {
            let life = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.max_life = life;
            runtime.life = life;
            runtime.phase_starting_life = life;
        }
        132 => {
            let timer = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.boss_timer.set_current(timer);
        }
        133 => {
            let threshold = read_int(runtime, program, ins, 1, rng, game_manager);
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if let Ok(index) = usize::try_from(index)
                && let Some(slot) = runtime.life_callback_thresholds.get_mut(index)
            {
                *slot = threshold;
            }
            let callback = read_int(runtime, program, ins, 2, rng, game_manager);
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if let Ok(index) = usize::try_from(index)
                && let Some(slot) = runtime.life_callback_sub_ids.get_mut(index)
            {
                *slot = callback;
            }
        }
        134 => {
            runtime.timer_callback_threshold =
                read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.timer_callback_sub_id =
                read_int(runtime, program, ins, 1, rng, game_manager);
            runtime.boss_timer.set_current(0);
        }
        135 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if let Ok(i) = usize::try_from(index)
                && let Some(slot) = runtime.child_ecl_blocks.get_mut(i)
            {
                *slot = None;
            }
            let subroutine = read_int(runtime, program, ins, 1, rng, game_manager);
            if subroutine < 0 {
                return Step::Advance;
            }
            let subroutine = read_int(runtime, program, ins, 1, rng, game_manager);
            let mut child = Box::new(EclChildBlock::default());
            child.subroutine_id = subroutine;
            let _ = initialize_context_subroutine(
                &mut child.context,
                program,
                subroutine as i16,
            );
            child.context.copy_variable_banks_from(&runtime.context);
            if let Ok(i) = usize::try_from(index)
                && let Some(slot) = runtime.child_ecl_blocks.get_mut(i)
            {
                *slot = Some(child);
            }
        }
        136 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            execute_ex_instruction(runtime, index, program, ins);
        }
        137 => {
            let index = read_int(runtime, program, ins, 0, rng, game_manager);
            if index >= 0 {
                let index = read_int(runtime, program, ins, 0, rng, game_manager);
                runtime.context.per_frame_callback =
                    usize::try_from(index).ok();
                runtime.context.per_frame_instruction = Some(ins.off);
            } else {
                runtime.context.per_frame_callback = None;
            }
        }
        139 => {
            let id = read_int(runtime, program, ins, 0, rng, game_manager);
            let argument1 = read_int(runtime, program, ins, 1, rng, game_manager);
            let argument2 =
                read_int_destination(runtime, program, ins, 2, game_manager) as u32;
            runtime.host_events.push(EclHostEvent::SpawnEffect {
                id,
                position: runtime.position,
                argument1,
                argument2,
                velocity: None,
            });
        }
        140 => {
            let velocity = Float3::new(
                read_float(runtime, program, ins, 3, rng, game_manager),
                read_float(runtime, program, ins, 4, rng, game_manager),
                read_float(runtime, program, ins, 5, rng, game_manager),
            );
            let id = read_int(runtime, program, ins, 0, rng, game_manager);
            let argument1 = read_int(runtime, program, ins, 1, rng, game_manager);
            let argument2 =
                read_int_destination(runtime, program, ins, 2, game_manager) as u32;
            runtime.host_events.push(EclHostEvent::SpawnEffect {
                id,
                position: runtime.position,
                argument1,
                argument2,
                velocity: Some(velocity),
            });
        }
        143 => {
            runtime.item_drop_type =
                read_int(runtime, program, ins, 0, rng, game_manager);
        }
        144 => {
            runtime.item_drop_count =
                read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.item_drop_extra_count =
                read_int(runtime, program, ins, 1, rng, game_manager);
        }
        145 => {
            let byte = wire_u8(program, ins, 0);
            runtime.primary_flags =
                (runtime.primary_flags & !(1 << 22)) | ((u32::from(byte) & 1) << 22);
        }
        146 => {
            let delta = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.context.time.increment(
                delta as f32,
                timing.framerate_multiplier,
                timing.volatile_flags,
            );
        }
        147 => {
            let label = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime
                .host_events
                .push(EclHostEvent::SetBackgroundScriptLabel { label });
        }
        148 => {
            game_manager.value_380 = (game_manager.value_380 as u32)
                .wrapping_add(1800)
                .cast_signed();
        }
        149 => {
            let interrupt = read_int(runtime, program, ins, 0, rng, game_manager) as i16;
            runtime
                .anm_events
                .push(EclAnmEvent::InterruptMain { interrupt });
        }
        150 => {
            let vm_index = wire_i32(program, ins, 0);
            let interrupt = wire_i16(program, ins, 4);
            runtime.anm_events.push(EclAnmEvent::InterruptSecondary {
                vm_index,
                interrupt,
            });
        }
        151 => {
            let byte = wire_u8(program, ins, 0);
            runtime.primary_flags =
                (runtime.primary_flags & !(1 << 23)) | ((u32::from(byte) & 1) << 23);
        }
        152 => {
            runtime.bullet_rank_speed_low =
                read_float(runtime, program, ins, 0, rng, game_manager);
            runtime.bullet_rank_speed_high =
                read_float(runtime, program, ins, 1, rng, game_manager);
            runtime.bullet_rank_count1_low =
                read_int(runtime, program, ins, 2, rng, game_manager) as i16;
            runtime.bullet_rank_count1_high =
                read_int(runtime, program, ins, 3, rng, game_manager) as i16;
            runtime.bullet_rank_count2_low =
                read_int(runtime, program, ins, 4, rng, game_manager) as i16;
            runtime.bullet_rank_count2_high =
                read_int(runtime, program, ins, 5, rng, game_manager) as i16;
        }
        153 => {
            runtime.timer_callback_sub_id = i32::from(runtime.death_callback_sub_id);
            runtime.boss_timer.set_current(0);
        }
        155 => {
            let byte = wire_u8(program, ins, 0);
            runtime.primary_flags =
                (runtime.primary_flags & !(1 << 24)) | ((u32::from(byte) & 1) << 24);
        }
        156 => {
            let byte = wire_u8(program, ins, 0);
            runtime.primary_flags =
                (runtime.primary_flags & !(1 << 7)) | ((u32::from(byte) & 1) << 7);
            runtime.draw_group = 2;
        }
        157 => {
            let flags = wire_u8(program, ins, 0);
            let raw_history = wire_i32(program, ins, 4);
            let history = if operand_mask_bit(ins, 1) {
                runtime.resolve_int(raw_history, rng, game_manager)
            } else {
                raw_history
            };
            let raw_collision = wire_i32(program, ins, 8);
            let collision = if operand_mask_bit(ins, 2) {
                runtime.resolve_int(raw_collision, rng, game_manager)
            } else {
                raw_collision
            };
            let raw_stride = wire_i32(program, ins, 12);
            let stride = if operand_mask_bit(ins, 3) {
                runtime.resolve_int(raw_stride, rng, game_manager)
            } else {
                raw_stride
            };
            runtime.trail_flags = flags;
            runtime.trail_history_length = history as i16;
            runtime.trail_collision_length = collision as i16;
            runtime.trail_sample_stride = stride as i16;
            if flags & 8 != 0 {
                let history = runtime.trail_history_length;
                let stride = runtime.trail_sample_stride;
                if stride != 0 {
                    let vertex_count =
                        i32::from(2i16.wrapping_mul(history / stride));
                    runtime
                        .anm_events
                        .push(EclAnmEvent::InitializeHorizontalTextureStrip {
                            vertex_count,
                        });
                }
            }
        }
        159 => {
            runtime.draw_group =
                read_int(runtime, program, ins, 0, rng, game_manager) as u8;
        }
        160 => {
            let timer = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.damage_reduction_timer.set_current(timer);
        }
        161 => {
            let radius = read_float(runtime, program, ins, 0, rng, game_manager);
            runtime.host_events.push(EclHostEvent::RemoveBulletsInRadius {
                position: runtime.world_position,
                radius,
            });
        }
        162 => {
            runtime
                .host_events
                .push(EclHostEvent::RemoveAllBullets { mode: 4 });
        }
        165 => {
            runtime.primary_anm_rotation_z =
                read_float(runtime, program, ins, 0, rng, game_manager);
        }
        166 => {
            let sin_value = sin_f(read_float(runtime, program, ins, 2, rng, game_manager))
                * read_float(runtime, program, ins, 3, rng, game_manager);
            write_float(runtime, program, ins, 1, sin_value);
            let cos_value = cos_f(read_float(runtime, program, ins, 2, rng, game_manager))
                * read_float(runtime, program, ins, 3, rng, game_manager);
            write_float(runtime, program, ins, 0, cos_value);
        }
        169 => {
            let value = if (runtime.side_player_position.x < runtime.position.x
                && runtime.position.x > 96.0)
                || runtime.position.x > 288.0
            {
                add_normalize_angle(
                    rng.f32_in_range(PI / 2.0) + 2.356_194_5,
                    0.0,
                )
            } else {
                rng.f32_in_range(PI / 2.0) - PI / 4.0
            };
            write_float(runtime, program, ins, 0, value);
        }
        173 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.primary_flags =
                (runtime.primary_flags & !(1 << 27)) | ((value as u32 & 1) << 27);
        }
        175 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime
                .host_events
                .push(EclHostEvent::SetTimelineSpawnsSuppressed { value });
        }
        177 => {
            runtime.phase_starting_life =
                read_int(runtime, program, ins, 0, rng, game_manager);
        }
        182 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.secondary_flags =
                (runtime.secondary_flags & !(1 << 5)) | ((value as u32 & 1) << 5);
        }
        183 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.primary_flags =
                (runtime.primary_flags & !(1 << 28)) | ((value as u32 & 1) << 28);
        }
        185 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.secondary_flags = (runtime.secondary_flags & !0x0C00)
                | ((value as u32 & 3) << 10);
        }
        186 => {
            let side_category = (runtime.secondary_flags >> 10) & 3;
            runtime
                .host_events
                .push(EclHostEvent::TriggerSideOwnerState { side_category });
        }
        187 => {
            let value = read_int(runtime, program, ins, 0, rng, game_manager);
            runtime.secondary_flags = (runtime.secondary_flags & !(1 << 14))
                | ((value as u32 & 1) << 14);
        }
        _ => {}
    }
    Step::Advance
}

impl EclRuntime {
    /// `Enemy::ClampPositionToMovementBounds`.
    pub fn clamp_position_to_movement_bounds(&mut self) {
        if self.primary_flags & PRIMARY_CLAMP_POSITION == 0 {
            return;
        }
        if self.position.x < self.movement_lower_bounds.x {
            self.position.x = self.movement_lower_bounds.x;
        } else if self.position.x > self.movement_upper_bounds.x {
            self.position.x = self.movement_upper_bounds.x;
        }
        if self.position.y < self.movement_lower_bounds.y {
            self.position.y = self.movement_lower_bounds.y;
        } else if self.position.y > self.movement_upper_bounds.y {
            self.position.y = self.movement_upper_bounds.y;
        }
    }

    /// `Enemy::IntegrateMotion`.
    pub fn integrate_motion(&mut self, framerate_multiplier: f32) {
        let displacement = self.position - self.previous_position;
        self.displacement_floats = displacement.to_array();
        self.previous_position = self.position;
        if self.secondary_flags & SECONDARY_INTERACTION_TRIGGERED != 0 {
            self.position.x += framerate_multiplier * self.alternate_velocity.x;
            self.position.y += framerate_multiplier * self.alternate_velocity.y;
        } else {
            if self.primary_flags & PRIMARY_MIRROR_MOVEMENT_X == 0 {
                self.position.x += framerate_multiplier * self.velocity.x;
            } else {
                self.position.x -= framerate_multiplier * self.velocity.x;
            }
            self.position.y += framerate_multiplier * self.velocity.y;
        }
    }

    /// World-position refresh used before/after the ECL and motion steps.
    pub fn update_world_position(&mut self) {
        self.world_position = self.position + self.position_offset;
        self.world_position.z = 0.0;
    }

    /// `EnemyPostEclUpdateMovement` movement-mode integration.
    pub fn update_movement_post_ecl(
        &mut self,
        game_manager: &GameManagerState,
        timing: EclTiming,
    ) {
        let mode = (self.primary_flags & PRIMARY_MOVEMENT_MODE_MASK) >> 9;
        match mode {
            3 => {
                self.orbit_angle = add_normalize_angle(
                    self.orbit_angle,
                    timing.framerate_multiplier * self.orbit_angular_velocity,
                );
                self.orbit_radius += game_manager.speed
                    * self.radial_velocity
                    * timing.framerate_multiplier;
                let polar_x = cos_f(self.orbit_angle) * self.orbit_radius;
                let polar_y = sin_f(self.orbit_angle) * self.orbit_radius;
                self.velocity.x =
                    polar_x + self.movement_origin.x - self.position.x;
                self.velocity.y =
                    polar_y + self.movement_origin.y - self.position.y;
                self.movement_angle = atan2_f(self.velocity.y, self.velocity.x);
                if self.movement_duration > 0 {
                    self.movement_timer.decrement(
                        game_manager.speed,
                        timing.framerate_multiplier,
                        timing.volatile_flags,
                    );
                    if self.movement_timer.current <= 0 {
                        self.primary_flags &= !PRIMARY_MOVEMENT_MODE_MASK;
                    }
                }
            }
            1 => {
                self.movement_angle = add_normalize_angle(
                    self.movement_angle,
                    timing.framerate_multiplier * self.angular_velocity,
                );
                self.speed += timing.framerate_multiplier * self.acceleration;
                self.velocity.x = cos_f(self.movement_angle) * self.speed;
                self.velocity.y = sin_f(self.movement_angle) * self.speed;
                self.velocity.z = 0.0;
                if self.movement_duration > 0 {
                    self.movement_timer.decrement_i(
                        1,
                        timing.framerate_multiplier,
                        timing.volatile_flags,
                    );
                    if self.movement_timer.current <= 0 {
                        self.primary_flags &= !PRIMARY_MOVEMENT_MODE_MASK;
                    }
                }
            }
            2 => {
                self.movement_timer.decrement_i(
                    1,
                    timing.framerate_multiplier,
                    timing.volatile_flags,
                );
                let mut progress =
                    1.0 - self.movement_timer.sub_frame / self.movement_duration as f32;
                if progress < 0.0 {
                    progress = 0.0;
                }
                let movement_flags = self.primary_flags;
                let easing = (movement_flags >> PRIMARY_MOVEMENT_EASING_SHIFT) & 7;
                match easing {
                    1 => progress *= progress,
                    2 => progress = progress * progress * progress,
                    3 => progress = progress * progress * progress * progress,
                    4 => {
                        progress = 1.0 - progress;
                        progress *= progress;
                        progress = 1.0 - progress;
                    }
                    5 => {
                        progress = 1.0 - progress;
                        progress = progress * progress * progress;
                        progress = 1.0 - progress;
                    }
                    6 => {
                        progress = 1.0 - progress;
                        progress =
                            progress * progress * progress * progress;
                        progress = 1.0 - progress;
                    }
                    _ => {}
                }
                self.velocity = self.movement_origin
                    + Float3::from_array(self.movement_delta_floats) * progress
                    - self.position;
                if movement_flags & PRIMARY_MIRROR_MOVEMENT_X != 0 {
                    self.velocity.x = -self.velocity.x;
                }
                self.movement_angle = atan2_f(self.velocity.y, self.velocity.x);
                if self.movement_timer.current <= 0 {
                    self.primary_flags &= !PRIMARY_MOVEMENT_MODE_MASK;
                    self.position = self.movement_origin
                        + Float3::from_array(self.movement_delta_floats);
                    self.velocity = Float3::default();
                }
            }
            _ => {}
        }
    }

    /// `EnemyPostEclUpdateShotAndAnm` facing-script selection.
    pub fn update_facing_anm(&mut self) {
        if self.life <= 0 || self.move_left_anm < 0 {
            return;
        }
        let mut horizontal_velocity = self.velocity.x;
        if self.primary_flags & PRIMARY_MIRROR_MOVEMENT_X != 0 {
            horizontal_velocity = -horizontal_velocity;
        }
        let direction: i32 = if horizontal_velocity < -0.01 {
            1
        } else if horizontal_velocity > 0.01 {
            2
        } else {
            0
        };
        if self.anm_direction as u8 == direction as u8 {
            return;
        }
        let alternate = self.primary_flags & 0x8000_0000 != 0;
        let script = match direction {
            0 => {
                if self.anm_direction as u8 == 0xFF {
                    self.idle_initial_anm
                } else if self.anm_direction == 1 {
                    self.idle_from_left_anm
                } else {
                    self.idle_from_right_anm
                }
            }
            1 => self.move_left_anm,
            2 => self.move_right_anm,
            _ => self.move_left_anm,
        };
        self.anm_events.push(EclAnmEvent::SetMainScript {
            alternate,
            script: i32::from(script),
        });
        self.anm_direction = direction as i8;
    }

    /// `EnemyPostEclUpdateShotAndAnm`: shot interval trigger plus facing ANM.
    pub fn update_shot_and_anm_post_ecl(
        &mut self,
        game_manager: &GameManagerState,
        rng: &mut Rng,
        timing: EclTiming,
    ) {
        if self.life <= 0 {
            return;
        }
        if self.shoot_interval_frames > 0 {
            self.shoot_interval_timer.tick(timing.framerate_multiplier);
            if self.shoot_interval_timer.current >= self.shoot_interval_frames {
                self.dispatch_pending_shot_instruction(rng, game_manager);
                self.shoot_interval_timer.set_current(0);
            }
        }
        self.update_facing_anm();
    }

    fn dispatch_pending_shot_instruction(
        &mut self,
        rng: &mut Rng,
        game_manager: &GameManagerState,
    ) {
        let bytes = self.pending_shot_instruction;
        let u16_at = |off: usize| -> u16 {
            u16::from_le_bytes([bytes[off], bytes[off + 1]])
        };
        let i16_at = |off: usize| -> i16 { u16_at(off) as i16 };
        let u32_at = |off: usize| -> u32 {
            u32::from_le_bytes([bytes[off], bytes[off + 1], bytes[off + 2], bytes[off + 3]])
        };
        let i32_at = |off: usize| -> i32 { u32_at(off).cast_signed() };
        let f32_at = |off: usize| -> f32 { f32::from_bits(u32_at(off)) };
        let opcode = i16::from_le_bytes([bytes[4], bytes[5]]);
        let mask = u16_at(10);
        let bit = |index: usize| -> bool { index < 16 && (mask & (1u16 << index)) != 0 };
        let mut descriptor = self.bullet_descriptor.clone();
        descriptor.position = self.world_position + self.shoot_offset;
        let raw_bullet_type = i16_at(12);
        descriptor.bullet_type = if bit(0) {
            self.resolve_int(i32::from(raw_bullet_type), rng, game_manager) as i16
        } else {
            raw_bullet_type
        };
        descriptor.aim_mode = (opcode - 96) as u16;
        let raw_count1 = i32_at(16);
        descriptor.count1 = if bit(2) {
            self.resolve_int(raw_count1, rng, game_manager) as i16
        } else {
            raw_count1 as i16
        };
        let raw_count2 = i32_at(20);
        descriptor.count2 = if bit(3) {
            self.resolve_int(raw_count2, rng, game_manager) as i16
        } else {
            raw_count2 as i16
        };
        let raw_angle = f32_at(32);
        descriptor.angle = if bit(6) {
            self.resolve_float(raw_angle, rng, game_manager)
        } else {
            raw_angle
        };
        let raw_speed1 = f32_at(24);
        descriptor.speed1 = if bit(4) {
            self.resolve_float(raw_speed1, rng, game_manager)
        } else {
            raw_speed1
        };
        let raw_angle_step = f32_at(36);
        descriptor.angle_step = if bit(7) {
            self.resolve_float(raw_angle_step, rng, game_manager)
        } else {
            raw_angle_step
        };
        let raw_speed2 = f32_at(28);
        descriptor.speed2 = if bit(5) {
            self.resolve_float(raw_speed2, rng, game_manager)
        } else {
            raw_speed2
        };
        descriptor.unknown_1fa = 0;
        descriptor.transform_flags = u32_at(40);
        let raw_color = i32::from(i16_at(14));
        descriptor.color = if bit(1) {
            self.resolve_int(raw_color, rng, game_manager) as i16
        } else {
            raw_color as i16
        };
        self.bullet_descriptor = descriptor.clone();
        self.bullet_events
            .push(EclBulletEvent::SpawnBulletPattern { descriptor });
    }
}

fn update_interpolation_slots(
    runtime: &mut EclRuntime,
    timing: &EclTiming,
    game_manager: &GameManagerState,
    rng: &mut Rng,
) {
    if runtime.life <= 0 {
        return;
    }
    let position_before = runtime.position;
    let mut position_interpolated = false;
    for slot_index in 0..ECL_INTERPOLATION_SLOT_COUNT {
        let Some(slot_before) = runtime.context.interpolation_slots.get(slot_index).copied()
        else {
            continue;
        };
        if slot_before.callback.is_none() {
            continue;
        }
        if let Some(slot) = runtime.context.interpolation_slots.get_mut(slot_index) {
            slot.timer.increment(
                game_manager.speed,
                timing.framerate_multiplier,
                timing.volatile_flags,
            );
            if slot.timer.current >= slot.duration {
                slot.timer.set_current(slot.duration);
            }
        }
        let Some(slot) = runtime.context.interpolation_slots.get(slot_index).copied() else {
            continue;
        };
        let mut progress = slot.timer.sub_frame / slot.duration as f32;
        let inverse_progress = 1.0 - progress;
        match slot.easing {
            1 => progress *= progress,
            2 => progress = progress * progress * progress,
            3 => progress = progress * progress * progress * progress,
            4 => progress = 1.0 - inverse_progress * inverse_progress,
            5 => progress = 1.0 - inverse_progress * inverse_progress * inverse_progress,
            6 => {
                progress = 1.0
                    - inverse_progress
                        * inverse_progress
                        * inverse_progress
                        * inverse_progress;
            }
            _ => {}
        }
        runtime.apply_interpolation_callback(slot_index, progress, rng, game_manager);
        let finished = runtime
            .context
            .interpolation_slots
            .get(slot_index)
            .is_some_and(|slot| slot.timer.current >= slot.duration);
        if finished
            && let Some(slot) = runtime.context.interpolation_slots.get_mut(slot_index)
        {
            slot.callback = None;
        }
        let affected_bits = runtime
            .context
            .interpolation_slots
            .get(slot_index)
            .map_or(0, |slot| slot.affected_variable.to_bits());
        if matches!(affected_bits, 0x461C_E800 | 0x461C_EC00 | 0x461C_F000) {
            position_interpolated = true;
        }
    }
    if position_interpolated {
        let delta_x = runtime.position.x - position_before.x;
        runtime.velocity.x = delta_x;
        let delta_y = runtime.position.y - position_before.y;
        runtime.velocity.y = delta_y;
        runtime.movement_angle = atan2_f(delta_y, delta_x);
        runtime.position.x = position_before.x;
        runtime.position.y = position_before.y;
        runtime.position.z = position_before.z;
    }
}

impl EclRuntime {
    /// `EclManager::RunEcl` fixed-frame execution for the control/arithmetic
    /// opcode family, including instruction timing, call stack, interpolation
    /// installation and post-dispatch interpolation slot updates.
    pub fn run_ecl(
        &mut self,
        program: &mut EclFile,
        game_manager: &mut GameManagerState,
        rng: &mut Rng,
        timing: EclTiming,
    ) -> i32 {
        let mut remote = NoRemoteHost;
        self.run_ecl_with_remote(program, game_manager, rng, timing, &mut remote)
    }

    pub fn run_ecl_with_remote(
        &mut self,
        program: &mut EclFile,
        game_manager: &mut GameManagerState,
        rng: &mut Rng,
        timing: EclTiming,
        remote: &mut dyn EclRemoteHost,
    ) -> i32 {
        self.active_call_depth = self.main_call_depth;
        loop {
            let Some(instruction_off) = self.context.current_instruction else {
                return 0;
            };
            if self.pending_subroutine_id >= 0 {
                let Some(ins) = program.instruction(instruction_off) else {
                    return 0;
                };
                pending_subroutine(self, program, &ins);
                continue;
            }
            self.world_position = self.position + self.position_offset;
            let mut instruction_off = instruction_off;
            let mut skip_tail = false;
            loop {
                if self.context.secondary_time.current > 0 {
                    self.context.secondary_time.decrement_i(
                        1,
                        timing.framerate_multiplier,
                        timing.volatile_flags,
                    );
                    self.context.time.decrement_i(
                        1,
                        timing.framerate_multiplier,
                        timing.volatile_flags,
                    );
                    break;
                }
                let Some(ins) = program.instruction(instruction_off) else {
                    break;
                };
                if self.context.time.current != ins.time {
                    break;
                }
                let execution_mask =
                    game_manager.instruction_mask | u32::from(self.difficulty_override);
                if (u32::from(ins.difficulty_mask) & execution_mask) != execution_mask {
                    instruction_off = ins.next();
                    continue;
                }
                let step = execute_control_opcode(
                    self,
                    program,
                    &ins,
                    rng,
                    game_manager,
                    timing,
                    remote,
                );
                match step {
                    Step::Advance => {
                        instruction_off = ins.next();
                    }
                    Step::Jump(target) => {
                        instruction_off = target;
                    }
                    Step::RestartContext => {
                        skip_tail = true;
                        break;
                    }
                    Step::ReturnFromMain => {
                        self.update_movement_post_ecl(game_manager, timing);
                        self.update_shot_and_anm_post_ecl(game_manager, rng, timing);
                        return 0;
                    }
                    Step::Terminate => {
                        return -1;
                    }
                }
            }
            if skip_tail {
                continue;
            }
            if self.life > 0
                && let Some(index) = self.context.per_frame_callback
                && let Some(offset) = self.context.per_frame_instruction
                && let Some(ins) = program.instruction(offset)
                && let Ok(index) = i32::try_from(index)
            {
                execute_ex_instruction(self, index, program, &ins);
            }
            update_interpolation_slots(self, &timing, game_manager, rng);
            self.main_call_depth = self.active_call_depth;
            self.context.current_instruction = Some(instruction_off);
            self.context.time.increment(
                game_manager.speed,
                timing.framerate_multiplier,
                timing.volatile_flags,
            );
            self.update_movement_post_ecl(game_manager, timing);
            self.update_shot_and_anm_post_ecl(game_manager, rng, timing);
            return 0;
        }
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::core::ecl::EclRuntime;
    use crate::core::gamemanager::GameManagerState;
    use crate::core::unsorted::rng::Rng;
    use crate::formats::ecl::operand::*;

    #[derive(Clone)]
    struct Ins {
        time: i32,
        opcode: i16,
        diff: u8,
        mask: u16,
        args: Vec<u32>,
    }

    impl Ins {
        fn new(time: i32, opcode: i16, args: &[u32]) -> Self {
            Self {
                time,
                opcode,
                diff: 0xff,
                mask: 0,
                args: args.to_vec(),
            }
        }
        fn masked(time: i32, opcode: i16, mask: u16, args: &[u32]) -> Self {
            Self {
                time,
                opcode,
                diff: 0xff,
                mask,
                args: args.to_vec(),
            }
        }
    }

    fn build_ecl(subroutines: &[Vec<Ins>]) -> EclFile {
        let mut data = Vec::new();
        data.extend_from_slice(&crate::formats::ecl::VERSION.to_le_bytes());
        data.extend_from_slice(&(subroutines.len() as i16).to_le_bytes());
        data.extend_from_slice(&0i16.to_le_bytes());
        let header_len = 8 + 4 * subroutines.len();
        let mut offsets = Vec::new();
        let mut cursor = header_len;
        for sub in subroutines {
            offsets.push(cursor);
            for ins in sub {
                cursor += 12 + 4 * ins.args.len();
            }
        }
        for off in &offsets {
            data.extend_from_slice(&(*off as u32).to_le_bytes());
        }
        for sub in subroutines {
            for ins in sub {
                let size = 12 + 4 * ins.args.len();
                data.extend_from_slice(&ins.time.to_le_bytes());
                data.extend_from_slice(&ins.opcode.to_le_bytes());
                data.extend_from_slice(&(size as u16).to_le_bytes());
                data.push(0);
                data.push(ins.diff);
                data.extend_from_slice(&ins.mask.to_le_bytes());
                for arg in &ins.args {
                    data.extend_from_slice(&arg.to_le_bytes());
                }
            }
        }
        EclFile::parse(data).expect("synthetic ecl")
    }

    fn fbits(value: f32) -> u32 {
        value.to_bits()
    }

    fn defaults() -> (GameManagerState, Rng) {
        let mut gm = GameManagerState::default();
        gm.speed = 1.0;
        gm.instruction_mask = 0xff;
        (gm, Rng::new(1))
    }

    fn init_sub(rt: &mut EclRuntime, program: &EclFile, sub: i16) {
        assert!(rt.initialize_subroutine(program, sub));
    }

    #[test]
    fn arithmetic_and_conversion_control_opcodes() {
        let program_ins = vec![
            // local0 = 5, local1 = 7
            Ins::masked(0, 6, 1, &[LOCAL_INT_0 as u32, 5]),
            Ins::masked(0, 6, 1, &[LOCAL_INT_1 as u32, 7]),
            // local2 = local0 + local1 = 12
            Ins::masked(
                0,
                20,
                0b111,
                &[LOCAL_INT_2 as u32, LOCAL_INT_0 as u32, LOCAL_INT_1 as u32],
            ),
            // local2 *= 3 -> 36
            Ins::masked(0, 12, 0b11, &[LOCAL_INT_2 as u32, 3]),
            // local2 -= 6 -> 30
            Ins::masked(0, 11, 0b11, &[LOCAL_INT_2 as u32, 6]),
            // local2 /= 5 -> 6 ; local2 %= 4 -> 2
            Ins::masked(0, 13, 0b11, &[LOCAL_INT_2 as u32, 5]),
            Ins::masked(0, 14, 0b11, &[LOCAL_INT_2 as u32, 4]),
            // local3 = local2++ -> 3 then local2-- -> 2 again? do inc/dec explicitly
            Ins::masked(0, 6, 1, &[LOCAL_INT_3 as u32, 7]),
            Ins::masked(0, 30, 1, &[LOCAL_INT_3 as u32]),
            // float local0 = 1.5
            Ins::masked(0, 7, 1, &[fbits(10016.0), fbits(1.5)]),
            // float local1 = sin(pi/2) = 1.0
            Ins::masked(0, 32, 1, &[fbits(10017.0), fbits(PI / 2.0)]),
            // float local2 = local0 + local1 = 2.5
            Ins::masked(
                0,
                25,
                0b111,
                &[fbits(10018.0), fbits(10016.0), fbits(10017.0)],
            ),
            // polar to cartesian: local3 = cos(0)*2 = 2, local4 = sin(0)*2 = 0
            Ins::masked(
                0,
                38,
                0b11,
                &[fbits(10019.0), fbits(10020.0), fbits(0.0), fbits(2.0)],
            ),
            // point distance: local0 = sqrt((3-0)^2 + (4-0)^2) = 5
            Ins::masked(
                0,
                39,
                1,
                &[
                    fbits(10016.0),
                    fbits(3.0),
                    fbits(4.0),
                    fbits(0.0),
                    fbits(0.0),
                ],
            ),
            // normalize angle: local3 = 4*pi -> 0? repeated wraps -> wrap near 0
            Ins::masked(0, 37, 1, &[fbits(10019.0)]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        rt.context.float_variables_3c[3] = TWO_PI;
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.context.int_variables_1c[2], 2);
        assert_eq!(rt.context.int_variables_1c[3], 8);
        assert!((rt.context.float_variables_3c[2] - 2.5).abs() < 1e-6);
        assert!((rt.context.float_variables_3c[3] - 2.0).abs() < 1e-6);
        assert!((rt.context.float_variables_3c[4]).abs() < 1e-6);
        assert!((rt.context.float_variables_3c[0] - 5.0).abs() < 1e-6);
    }

    #[test]
    fn branch_jump_and_literal_writeback() {
        // if local0 == local1 jump over next instruction; jump target is
        // relative to the compare instruction's start.
        let cmp_size = 12 + 4 * 4;
        let skip_size = 12 + 4 * 2;
        let program_ins = vec![
            Ins::masked(0, 6, 1, &[LOCAL_INT_0 as u32, 9]),
            Ins::masked(0, 6, 1, &[LOCAL_INT_1 as u32, 9]),
            Ins::masked(
                0,
                40,
                0b11,
                &[
                    LOCAL_INT_0 as u32,
                    LOCAL_INT_1 as u32,
                    0,
                    (cmp_size + skip_size) as u32,
                ],
            ),
            Ins::masked(0, 6, 1, &[LOCAL_INT_2 as u32, 99]),
            Ins::masked(0, 6, 1, &[LOCAL_INT_2 as u32, 1]),
            // literal destination writeback (mask bit 0 clear)
            Ins::new(0, 6, &[0, 77]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.context.int_variables_1c[2], 1);
        let lit_off = {
            // find SET_INT at time 0 with mask 0 and args [0,77]
            let mut off = program.subroutine_offset(0).unwrap_or(0);
            let mut found = None;
            for _ in 0..10 {
                let ins = program.instruction(off).expect("ins");
                if ins.opcode == 6 && ins.parameter_mask == 0 && program.arg_i(&ins, 1) == 77 {
                    found = Some(ins);
                    break;
                }
                off = ins.next();
            }
            found.expect("literal SET_INT")
        };
        assert_eq!(program.arg_i(&lit_off, 0), 77);

        // JUMP_DEC counts down and loops at itself within the same frame.
        let program_ins = vec![
            Ins::masked(0, 6, 1, &[LOCAL_INT_0 as u32, 3]),
            // JUMP_DEC opcode 5: raw time 0, displacement back to itself, operand2 local0
            Ins::masked(0, 5, 0b100, &[0, 0, LOCAL_INT_0 as u32]),
            Ins::masked(0, 6, 1, &[LOCAL_INT_1 as u32, 42]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.context.int_variables_1c[0], 0);
        assert_eq!(rt.context.int_variables_1c[1], 42);
    }

    #[test]
    fn timing_runs_matching_time_and_advances_clock() {
        let program_ins = vec![
            Ins::masked(0, 6, 1, &[LOCAL_INT_0 as u32, 1]),
            Ins::masked(1, 6, 1, &[LOCAL_INT_0 as u32, 2]),
            Ins::new(2, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), 0);
        assert_eq!(rt.context.int_variables_1c[0], 1);
        assert_eq!(rt.context.time.current, 1);
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), 0);
        assert_eq!(rt.context.int_variables_1c[0], 2);
        assert_eq!(rt.context.time.current, 2);
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
    }

    #[test]
    fn call_and_return_restore_caller_context_and_shared_args() {
        let sub0 = vec![
            Ins::new(0, 52, &[1]),
            Ins::masked(0, 6, 1, &[LOCAL_INT_0 as u32, 7]),
            Ins::new(0, 1, &[]),
        ];
        let sub1 = vec![
            Ins::masked(0, 6, 1, &[ENEMY_INT_0 as u32, 9]),
            Ins::masked(0, 6, 0b11, &[ENEMY_INT_0 as u32 + 1, CALL_INT_0 as u32]),
            Ins::new(0, 53, &[]),
        ];
        let mut program = build_ecl(&[sub0, sub1]);
        let mut rt = EclRuntime::default();
        rt.shared_ints[0] = 100;
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.context.int_variables_1c[0], 7);
        // Subroutine locals restore with the pushed caller context, while
        // enemy variables persist across RETURN.
        assert_eq!(rt.context.int_variables_1c[1], 0);
        assert_eq!(rt.int_variables[0], 9);
        assert_eq!(rt.int_variables[1], 100);
        assert_eq!(rt.active_call_depth, 0);
    }

    #[test]
    fn interpolation_slot_installs_ticks_and_moves_enemy_velocity() {
        let program_ins = vec![
            // Install slot on ENEMY_POSITION_X (selector 10042.0f), duration 10,
            // linear callback, easing 0, parameters local float0/local float1.
            Ins::masked(
                0,
                36,
                (1 << 4) | (1 << 5),
                &[
                    fbits(ENEMY_POSITION_X as f32),
                    10,
                    0,
                    0,
                    0,
                    0,
                ],
            ),
            // Next instruction at time 1 keeps the frame waiting after slot tick.
            Ins::new(1, 1, &[]),
        ];
        // Fix the two selector operand words: ECL float selectors are stored
        // as float values equal to the operand id.
        let mut program_ins = program_ins;
        program_ins[0].args[4] = fbits(LOCAL_FLOAT_0 as f32);
        program_ins[0].args[5] = fbits((LOCAL_FLOAT_0 + 1) as f32);
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.life = 1;
        rt.context.float_variables_3c[0] = 0.0;
        rt.context.float_variables_3c[1] = 10.0;
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), 0);
        // timer 1/10 progress 0.1 -> position.x goes 0 -> 1, velocity.x = 1,
        // and position is restored to the pre-callback value.
        assert!((rt.velocity.x - 1.0).abs() < 1e-6);
        assert!((rt.position.x).abs() < 1e-6);
        assert_eq!(rt.context.interpolation_slots[0].timer.current, 1);
        assert!(rt.context.interpolation_slots[0].callback.is_some());
    }
    #[test]
    fn movement_bounds_clamp_position_and_polar_displacement() {
        let program_ins = vec![
            Ins::new(0, 75, &[fbits(0.0), fbits(0.0), fbits(5.0), fbits(5.0)]),
            Ins::new(0, 63, &[fbits(10.0), fbits(20.0)]),
            Ins::new(0, 65, &[fbits(0.5), fbits(2.0)]),
            Ins::new(
                0,
                66,
                &[10, 1, fbits(0.0), fbits(2.0)],
            ),
            Ins::new(0, 71, &[fbits(1.5)]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.movement_lower_bounds.x, 0.0);
        assert_eq!(rt.movement_upper_bounds.y, 5.0);
        assert_ne!(rt.primary_flags & PRIMARY_CLAMP_POSITION, 0);
        assert_eq!(rt.position.x, 5.0);
        assert_eq!(rt.position.y, 5.0);
        assert!((rt.movement_delta_floats[0] - 20.0).abs() < 1e-5);
        assert!((rt.movement_delta_floats[1]).abs() < 1e-5);
        assert!((rt.movement_delta_floats[2]).abs() < 1e-5);
        assert_eq!(rt.movement_duration, 10);
        assert_eq!(rt.movement_timer.current, 10);
        assert_eq!((rt.primary_flags >> 11) & 7, 1);
        assert_eq!((rt.primary_flags >> 9) & 3, 1);
        assert!((rt.acceleration - 1.5).abs() < 1e-6);
        assert!((rt.speed - 2.0).abs() < 1e-6);
    }

    #[test]
    fn aimed_orbit_interaction_and_minimum_distance_opcodes() {
        let program_ins = vec![
            Ins::new(0, 68, &[fbits(PI / 2.0), fbits(3.0)]),
            Ins::new(
                0,
                72,
                &[
                    5,
                    fbits(1.0),
                    fbits(2.0),
                    fbits(0.5),
                    fbits(1.5),
                    fbits(10.0),
                    fbits(0.5),
                ],
            ),
            Ins::new(0, 79, &[0x2a]),
            Ins::new(0, 80, &[0x01]),
            Ins::new(0, 81, &[0x01]),
            Ins::new(0, 82, &[fbits(7.0)]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.side_player_position = Float3::new(10.0, 0.0, 0.0);
        rt.primary_flags = 0x20;
        rt.secondary_flags = 0x100;
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert!((rt.movement_angle - PI / 2.0).abs() < 1e-5);
        assert_eq!(rt.movement_duration, 5);
        assert_eq!(rt.movement_timer.current, 5);
        assert_eq!(rt.movement_origin.x, 1.0);
        assert_eq!(rt.movement_origin.y, 2.0);
        assert!((rt.orbit_angle - 0.5).abs() < 1e-6);
        assert!((rt.orbit_angular_velocity - 1.5).abs() < 1e-6);
        assert!((rt.orbit_radius - 10.0).abs() < 1e-6);
        assert!((rt.radial_velocity - 0.5).abs() < 1e-6);
        assert_eq!((rt.primary_flags >> 9) & 3, 3);
        assert_eq!(rt.primary_flags & 0x0200_005C, 0x58);
        assert_eq!(rt.secondary_flags & SECONDARY_NO_DEATH, SECONDARY_NO_DEATH);
        assert!((rt.minimum_player_distance_squared - 49.0).abs() < 1e-5);
    }

    #[test]
    fn anm_script_and_interaction_events_are_queued() {
        let program_ins = vec![
            Ins::new(0, 55, &[10]),
            Ins::new(0, 58, &[6]),
            Ins::new(0, 61, &[1, 2]),
            Ins::new(0, 62, &[]),
            Ins::new(0, 54, &[3]),
            Ins::new(0, 57, &[0, (-1i32) as u32]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.idle_initial_anm, 10);
        assert_eq!(rt.move_left_anm, 11);
        assert_eq!(rt.move_right_anm, 12);
        assert_eq!(rt.idle_from_left_anm, 13);
        assert_eq!(rt.idle_from_right_anm, 14);
        assert_eq!(rt.special_anm_script, 15);
        assert_eq!(rt.anm_direction, -1);
        assert_eq!(rt.primary_flags & PRIMARY_ALTERNATE_ANM_BANK, 0);
        assert_eq!(
            rt.anm_events,
            vec![
                EclAnmEvent::SetMainScript {
                    alternate: true,
                    script: 6
                },
                EclAnmEvent::SetExtraScript {
                    alternate: true,
                    vm_index: 1,
                    script: 2
                },
                EclAnmEvent::PlaySpecial {
                    alternate: true,
                    script: 15
                },
                EclAnmEvent::SetMainScript {
                    alternate: false,
                    script: 3
                },
                EclAnmEvent::ClearExtraScript { vm_index: 0 },
            ]
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn pack_shot_args(
        bullet_type: i16,
        color: i16,
        count1: i32,
        count2: i32,
        speed1: f32,
        speed2: f32,
        angle: f32,
        angle_step: f32,
        transform_flags: u32,
    ) -> Vec<u32> {
        let word0 = u32::from(bullet_type as u16) | (u32::from(color as u16) << 16);
        vec![
            word0,
            count1 as u32,
            count2 as u32,
            fbits(speed1),
            fbits(speed2),
            fbits(angle),
            fbits(angle_step),
            transform_flags,
        ]
    }

    #[test]
    fn shoot_patterns_dispatch_descriptor_and_deferred_copy() {
        let shot_args = pack_shot_args(3, 2, 5, 4, 1.5, 2.5, 0.5, 0.25, 0x123);
        let program_ins = vec![
            Ins::new(0, 110, &[fbits(0.5), fbits(-0.5)]),
            Ins::new(0, 96, &shot_args),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.life = 10;
        rt.position = Float3::new(10.0, 20.0, 0.0);
        rt.position_offset = Float3::new(1.0, 2.0, 0.0);
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.bullet_events.len(), 1);
        let EclBulletEvent::SpawnBulletPattern { descriptor } = &rt.bullet_events[0] else {
            return;
        };
        let descriptor = descriptor.clone();
        assert_eq!(descriptor.bullet_type, 3);
        assert_eq!(descriptor.color, 2);
        assert_eq!(descriptor.count1, 5);
        assert_eq!(descriptor.count2, 4);
        assert_eq!(descriptor.speed1, 1.5);
        assert_eq!(descriptor.speed2, 2.5);
        assert_eq!(descriptor.angle, 0.5);
        assert_eq!(descriptor.angle_step, 0.25);
        assert_eq!(descriptor.aim_mode, 0);
        assert_eq!(descriptor.transform_flags, 0x123);
        assert_eq!(descriptor.position, Float3::new(11.5, 21.5, 0.0));
        assert_eq!(rt.bullet_descriptor.count1, 5);

        // Deferred shooting copies the raw 0x2C instruction bytes instead.
        let program_ins = vec![
            Ins::new(0, 107, &[]),
            Ins::new(0, 96, &shot_args),
            Ins::new(0, 1, &[]),
        ];
        let program = build_ecl(&[program_ins]);
        let ins0_size = 12usize;
        let shot_off = program.subroutine_offset(0).unwrap_or(0) + ins0_size;
        let expected: Vec<u8> = program
            .data()
            .get(shot_off..shot_off + 0x2C)
            .unwrap_or(&[])
            .to_vec();
        let mut deferred_program = build_ecl(&[vec![
            Ins::new(0, 107, &[]),
            Ins::new(0, 96, &shot_args),
            Ins::new(0, 1, &[]),
        ]]);
        let mut rt = EclRuntime::default();
        rt.life = 10;
        init_sub(&mut rt, &deferred_program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(
            rt.run_ecl(
                &mut deferred_program,
                &mut gm,
                &mut rng,
                EclTiming::default()
            ),
            -1
        );
        assert!(rt.bullet_events.is_empty());
        assert_eq!(&rt.pending_shot_instruction[..expected.len()], &expected[..]);
        assert_eq!(rt.primary_flags & 0x4000, 0x4000);
    }

    #[test]
    fn shoot_interval_transform_shoot_now_and_sounds() {
        let program_ins = vec![
            Ins::new(0, 110, &[fbits(0.5), fbits(-0.5)]),
            Ins::new(0, 111, &[2, 0x10, 1, 10, 20, fbits(1.5), fbits(2.5)]),
            Ins::new(0, 105, &[30]),
            Ins::new(0, 106, &[10]),
            Ins::new(0, 109, &[]),
            Ins::new(0, 113, &[7, 9]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.life = 10;
        rt.position = Float3::new(3.0, 4.0, 0.0);
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        let mut expected_rng = Rng::new(1);
        let expected_offset = expected_rng.u32_mod(10) as i32;
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        let transform = rt.bullet_descriptor.transforms[2];
        assert_eq!(transform.kind, 0x10);
        assert_eq!(transform.allow_while_active, 1);
        assert_eq!(transform.int0, 10);
        assert_eq!(transform.int1, 20);
        assert_eq!(transform.float0, 1.5);
        assert_eq!(transform.float1, 2.5);
        assert_eq!(rt.shoot_interval_frames, 10);
        assert_eq!(rt.shoot_interval_timer.current, expected_offset);
        assert_eq!(rt.shoot_offset, Float3::new(0.5, -0.5, 0.0));
        assert_eq!(rt.bullet_descriptor.spawn_sound, 7);
        assert_eq!(rt.bullet_descriptor.transform_sound, 9);
        assert_eq!(rt.bullet_descriptor.transform_flags & 0x200, 0x200);
        assert_eq!(rt.bullet_events.len(), 1);
        let EclBulletEvent::SpawnBulletPattern { descriptor } = &rt.bullet_events[0] else {
            return;
        };
        // SHOOT_NOW uses local position + shoot offset.
        assert_eq!(descriptor.position, Float3::new(3.5, 3.5, 0.0));
    }

    #[test]
    fn laser_create_select_aim_move_and_slot_controls() {
        let laser_args = vec![
            u32::from(4u16) | (u32::from(3u16) << 16),
            fbits(0.75),
            fbits(1.25),
            fbits(2.0),
            fbits(3.0),
            fbits(4.0),
            fbits(5.0),
            6,
            7,
            8,
            9,
            10,
            0x55,
        ];
        let program_ins = vec![
            Ins::new(0, 116, &[3]),
            Ins::new(0, 115, &laser_args),
            Ins::new(0, 118, &[3, fbits(PI / 2.0)]),
            Ins::new(0, 117, &[3, fbits(-PI / 2.0)]),
            Ins::new(0, 167, &[3, fbits(1.25)]),
            Ins::new(0, 119, &[3, fbits(2.0), fbits(3.0), fbits(4.0)]),
            Ins::new(0, 170, &[3, 1]),
            Ins::new(0, 171, &[3, fbits(12.0)]),
            Ins::new(0, 172, &[3, fbits(1.5), fbits(2.5)]),
            Ins::new(0, 120, &[3]),
            Ins::new(0, 121, &[3]),
            Ins::new(0, 154, &[]),
            Ins::new(0, 120, &[3]),
            Ins::new(0, 112, &[]),
            Ins::new(0, 138, &[0x0003_0201]),
            Ins::new(0, 163, &[0x55]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.side_player_position = Float3::new(10.0, 0.0, 0.0);
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.laser_descriptor.bullet_type, 4);
        assert_eq!(rt.laser_descriptor.color, 3);
        assert_eq!(rt.laser_descriptor.aim_mode, 0);
        assert_eq!(rt.laser_descriptor.laser_start_time, 6);
        assert_eq!(rt.laser_descriptor.laser_hitbox_end_delay, 10);
        assert_eq!(rt.laser_descriptor.transform_flags, 0x55);
        assert_eq!(rt.laser_slots[3], None);
        assert_eq!(rt.context.int_variables_5c[2], 0);
        assert_eq!(rt.death_effect_variant0, 1);
        assert_eq!(rt.death_effect_variant1, 2);
        assert_eq!(rt.death_effect_variant2, 3);
        let has_laser_spawn = rt
            .bullet_events
            .iter()
            .any(|event| matches!(event, EclBulletEvent::SpawnLaserPattern { slot_index: 3, .. }));
        assert!(has_laser_spawn);
        assert!(rt.bullet_events.contains(&EclBulletEvent::ClearBulletsForTransition));
        assert!(rt.bullet_events.contains(&EclBulletEvent::SetManagerProtocolValue(0x55)));
    }

    #[test]
    fn created_laser_persists_control_values_until_cleared() {
        let laser_args = vec![
            u32::from(2u16) | (u32::from(1u16) << 16),
            fbits(0.5),
            fbits(1.0),
            fbits(1.0),
            fbits(2.0),
            fbits(3.0),
            fbits(4.0),
            1,
            20,
            10,
            2,
            3,
            0x10,
        ];
        let program_ins = vec![
            Ins::new(0, 116, &[1]),
            Ins::new(0, 115, &laser_args),
            Ins::new(0, 118, &[1, fbits(0.5)]),
            Ins::new(0, 117, &[1, fbits(0.25)]),
            Ins::new(0, 119, &[1, fbits(2.0), fbits(3.0), fbits(4.0)]),
            Ins::new(0, 170, &[1, 1]),
            Ins::new(0, 171, &[1, fbits(12.0)]),
            Ins::new(0, 172, &[1, fbits(1.5), fbits(2.5)]),
            Ins::new(0, 121, &[1]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.side_player_position = Float3::new(0.0, 10.0, 0.0);
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        let Some(laser) = rt.laser_slots[1].as_ref() else {
            return;
        };
        assert_eq!(laser.position, Float3::new(2.0, 3.0, 4.0));
        assert!((laser.start_length - 12.0).abs() < 1e-6);
        assert_eq!(laser.start_offset, 1.5);
        assert_eq!(laser.end_offset, 2.5);
        assert_eq!(laser.hide_cap_during_startup, 1);
        assert_eq!(laser.state, 2);
        assert_eq!(laser.timer.current, 0);
        assert_eq!(laser.width, 0.0);
        let aimed = atan2_f(10.0, 0.0) + 0.5 + 0.25;
        assert!((laser.angle - add_normalize_angle(aimed, 0.0)).abs() < 1e-4);
    }

    #[test]
    fn state_callbacks_child_slots_and_events() {
        let program_ins = vec![
            Ins::new(0, 131, &[50]),
            Ins::new(0, 132, &[7]),
            Ins::new(0, 133, &[2, 25, 9]),
            Ins::new(0, 134, &[100, 5]),
            Ins::new(0, 130, &[12]),
            Ins::new(0, 153, &[]),
            Ins::new(0, 126, &[7, 1]),
            Ins::new(0, 127, &[0]),
            Ins::new(0, 127, &[(-1i32) as u32]),
            Ins::new(0, 128, &[0, 0, 0, 0, fbits(12.5)]),
            Ins::new(0, 124, &[33]),
            Ins::new(0, 143, &[2]),
            Ins::new(0, 144, &[8, 9]),
            Ins::new(0, 145, &[1]),
            Ins::new(0, 151, &[1]),
            Ins::new(0, 155, &[1]),
            Ins::new(0, 156, &[1]),
            Ins::new(0, 136, &[4]),
            Ins::new(0, 137, &[5]),
            Ins::new(0, 139, &[11, 22, 33]),
            Ins::new(0, 140, &[1, 2, 3, fbits(4.0), fbits(5.0), fbits(6.0)]),
            Ins::new(0, 149, &[17]),
            Ins::new(0, 150, &[2, 3]),
            Ins::new(0, 147, &[77]),
            Ins::new(0, 148, &[]),
            Ins::new(0, 157, &[0x08, 10, 20, 2]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.position = Float3::new(7.0, 8.0, 0.0);
        rt.attached_effect_count = 1;
        rt.life_callback_thresholds = [-1; 4];
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        gm.value_380 = i32::MAX - 100;
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.life, 50);
        assert_eq!(rt.max_life, 50);
        assert_eq!(rt.phase_starting_life, 50);
        assert_eq!(rt.boss_timer.current, 0);
        assert_eq!(rt.life_callback_thresholds, [-1, -1, 25, -1]);
        assert_eq!(rt.life_callback_sub_ids[2], 9);
        assert_eq!(rt.timer_callback_threshold, 100);
        assert_eq!(rt.timer_callback_sub_id, 12);
        assert_eq!(rt.death_callback_sub_id, 12);
        assert_eq!(rt.subroutine_slots[1], 7);
        assert_eq!(rt.boss_slot, 0);
        assert_eq!(rt.primary_flags & (1 << 1), 0);
        assert_eq!(rt.minimum_player_distance_squared, 0.0);
        assert_eq!(rt.attached_effect_distance, 12.5);
        assert_eq!(rt.attached_effect_count, 1);
        assert_eq!(rt.item_drop_type, 2);
        assert_eq!(rt.item_drop_count, 8);
        assert_eq!(rt.item_drop_extra_count, 9);
        assert_ne!(rt.primary_flags & (1 << 22), 0);
        assert_ne!(rt.primary_flags & (1 << 23), 0);
        assert_ne!(rt.primary_flags & (1 << 24), 0);
        assert_ne!(rt.primary_flags & (1 << 7), 0);
        assert_eq!(rt.draw_group, 2);
        assert_eq!(rt.context.per_frame_callback, Some(5));
        assert!(rt.context.per_frame_instruction.is_some());
        assert_eq!(rt.trail_flags, 0x08);
        assert_eq!(rt.trail_history_length, 10);
        assert_eq!(rt.trail_collision_length, 20);
        assert_eq!(rt.trail_sample_stride, 2);
        assert_eq!(gm.value_380, (i32::MAX as u32).wrapping_add(1700).cast_signed());
        assert!(rt.host_events.contains(&EclHostEvent::PlayPositionedSound { sound_id: 33, x: 7.0 }));
        assert!(rt.host_events.contains(&EclHostEvent::SetBossSlot { slot: 0, active: true }));
        assert!(rt.host_events.contains(&EclHostEvent::SetBossSlot { slot: 0, active: false }));
        assert!(rt.host_events.contains(&EclHostEvent::BossMarkerInterrupt { slot: 0, state: 1 }));
        assert!(rt.host_events.contains(&EclHostEvent::BossMarkerInterrupt { slot: 0, state: 2 }));
        assert!(rt.host_events.contains(&EclHostEvent::BossMarkerPosition {
            slot: 0,
            position: Float3::new(-999.0, -999.0, 0.0)
        }));
        assert!(rt.host_events.contains(&EclHostEvent::SpawnExAttack {
            kind: 9,
            position: Float3::new(7.0, 8.0, 0.0),
            side: 1,
            parameter_point: None,
        }));
        assert!(rt.host_events.contains(&EclHostEvent::SetBackgroundScriptLabel { label: 77 }));
        assert!(rt.host_events.iter().any(|event| matches!(
            event,
            EclHostEvent::SpawnEffect {
                id: 11,
                argument1: 22,
                argument2: 33,
                velocity: None,
                ..
            }
        )));
        assert!(rt.host_events.iter().any(|event| matches!(
            event,
            EclHostEvent::SpawnEffect {
                id: 1,
                argument1: 2,
                argument2: 3,
                velocity: Some(v),
                ..
            } if *v == Float3::new(4.0, 5.0, 6.0)
        )));
        assert!(rt.anm_events.contains(&EclAnmEvent::InterruptMain { interrupt: 17 }));
        assert!(rt.anm_events.contains(&EclAnmEvent::InterruptSecondary {
            vm_index: 2,
            interrupt: 3
        }));
        assert!(rt.anm_events.contains(&EclAnmEvent::InitializeHorizontalTextureStrip {
            vertex_count: 10
        }));

        // CALL_SUBROUTINE_SLOT enters the pending subroutine immediately and
        // RETURN restores the caller context.
        let make_sub = |ins: Vec<Ins>| ins;
        let mut subs = vec![
            make_sub(vec![
                Ins::new(0, 126, &[7, 1]),
                Ins::new(0, 125, &[1]),
                Ins::masked(0, 6, 1, &[LOCAL_INT_1 as u32, 99]),
                Ins::new(0, 1, &[]),
            ]),
        ];
        for _ in 1..7 {
            subs.push(vec![Ins::new(0, 1, &[])]);
        }
        subs.push(vec![
            Ins::masked(0, 6, 1, &[ENEMY_INT_0 as u32, 42]),
            Ins::new(0, 53, &[]),
        ]);
        let mut program = build_ecl(&subs);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.int_variables[0], 42);
        assert_eq!(rt.context.int_variables_1c[1], 99);
        assert_eq!(rt.active_call_depth, 0);
    }

    #[test]
    fn add_time_child_block_and_trail_polar_alt() {
        let program_ins = vec![
            Ins::masked(0, 6, 1, &[LOCAL_INT_0 as u32, 55]),
            Ins::new(0, 135, &[1, 0]),
            Ins::new(0, 146, &[5]),
            Ins::masked(5, 6, 1, &[LOCAL_INT_1 as u32, 77]),
            Ins::new(6, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), 0);
        assert_eq!(rt.context.int_variables_1c[1], 77);
        assert_eq!(rt.context.time.current, 6);
        let Some(child) = rt.child_ecl_blocks[1].as_ref() else {
            return;
        };
        assert_eq!(child.subroutine_id, 0);
        assert_eq!(child.context.int_variables_1c[0], 55);
        assert!(child.context.current_instruction.is_some());
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);

        let program_ins = vec![
            Ins::masked(
                0,
                166,
                0b11,
                &[
                    fbits(LOCAL_FLOAT_0 as f32),
                    fbits((LOCAL_FLOAT_0 + 1) as f32),
                    fbits(PI / 2.0),
                    fbits(2.0),
                ],
            ),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert!(rt.context.float_variables_3c[0].abs() < 1e-6);
        assert!((rt.context.float_variables_3c[1] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn late_state_flags_events_random_angle_and_biased_move() {
        let program_ins = vec![
            Ins::new(0, 160, &[44]),
            Ins::new(0, 161, &[fbits(5.0)]),
            Ins::new(0, 162, &[]),
            Ins::new(0, 165, &[fbits(1.25)]),
            Ins::masked(
                0,
                169,
                1,
                &[fbits((LOCAL_FLOAT_0 + 2) as f32)],
            ),
            Ins::new(0, 173, &[1]),
            Ins::new(0, 175, &[9]),
            Ins::new(0, 177, &[77]),
            Ins::new(0, 182, &[1]),
            Ins::new(0, 183, &[1]),
            Ins::new(0, 185, &[2]),
            Ins::new(0, 186, &[]),
            Ins::new(0, 187, &[1]),
            Ins::new(0, 159, &[3]),
            Ins::new(0, 178, &[0, 0, fbits(2.5)]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.position = Float3::new(3.0, 4.0, 0.0);
        rt.position_offset = Float3::new(1.0, 1.0, 0.0);
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        let mut expected_rng = Rng::new(1);
        let expected_angle = expected_rng.f32_in_range(PI / 2.0) - PI / 4.0;
        let expected_move_angle = expected_rng.f32_signed_in_range(PI);
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.damage_reduction_timer.current, 44);
        assert_eq!(rt.primary_anm_rotation_z, 1.25);
        assert!((rt.context.float_variables_3c[2] - expected_angle).abs() < 1e-6);
        assert_ne!(rt.primary_flags & (1 << 27), 0);
        assert_ne!(rt.primary_flags & (1 << 28), 0);
        assert_ne!(rt.secondary_flags & (1 << 5), 0);
        assert_ne!(rt.secondary_flags & (1 << 14), 0);
        assert_eq!((rt.secondary_flags >> 10) & 3, 2);
        assert_eq!(rt.phase_starting_life, 77);
        assert_eq!(rt.draw_group, 3);
        assert_eq!(rt.movement_duration, 0);
        assert_eq!(rt.movement_timer.current, 0);
        assert!((rt.speed - 2.5).abs() < 1e-6);
        assert_eq!((rt.primary_flags >> 9) & 3, 1);
        assert!(rt.movement_angle.abs() <= PI + 1e-5 || (rt.movement_angle - expected_move_angle).abs() < 1e-6);
        assert!(rt.host_events.contains(&EclHostEvent::RemoveBulletsInRadius {
            position: Float3::new(4.0, 5.0, 0.0),
            radius: 5.0
        }));
        assert!(rt.host_events.contains(&EclHostEvent::RemoveAllBullets { mode: 4 }));
        assert!(rt.host_events.contains(&EclHostEvent::SetTimelineSpawnsSuppressed { value: 9 }));
        assert!(rt.host_events.contains(&EclHostEvent::TriggerSideOwnerState { side_category: 2 }));
    }

    #[test]
    fn run_ecl_applies_post_movement_and_facing_update() {
        let program_ins = vec![
            Ins::new(0, 65, &[fbits(0.0), fbits(2.0)]),
            Ins::new(1, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.life = 10;
        rt.move_left_anm = 5;
        rt.move_right_anm = 6;
        rt.idle_initial_anm = 4;
        rt.anm_direction = -1;
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), 0);
        assert!((rt.velocity.x - 2.0).abs() < 1e-6);
        assert_eq!(rt.velocity.z, 0.0);
        assert_eq!(rt.anm_direction, 2);
        assert!(rt.anm_events.contains(&EclAnmEvent::SetMainScript {
            alternate: false,
            script: 6
        }));
    }

    #[test]
    fn run_ecl_ticks_shoot_interval_and_dispatches_pending_shot() {
        let shot_args = pack_shot_args(2, 1, 3, 1, 1.25, 0.0, 0.5, 0.1, 0x44);
        let program_ins = vec![
            Ins::new(0, 107, &[]),
            Ins::new(0, 105, &[1]),
            Ins::new(0, 96, &shot_args),
            Ins::new(1, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.life = 10;
        rt.position = Float3::new(1.0, 2.0, 0.0);
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), 0);
        assert_eq!(rt.bullet_events.len(), 1);
        let EclBulletEvent::SpawnBulletPattern { descriptor } = &rt.bullet_events[0] else {
            return;
        };
        assert_eq!(descriptor.bullet_type, 2);
        assert_eq!(descriptor.color, 1);
        assert_eq!(descriptor.count1, 3);
        assert_eq!(descriptor.count2, 1);
        assert_eq!(descriptor.speed1, 1.25);
        assert_eq!(descriptor.angle, 0.5);
        assert_eq!(descriptor.angle_step, 0.1);
        assert_eq!(descriptor.transform_flags, 0x44);
        assert_eq!(descriptor.position, Float3::new(1.0, 2.0, 0.0));
        assert_eq!(rt.shoot_interval_timer.current, 0);
    }

    #[test]
    fn ex_instruction_table_and_per_frame_callback_events() {
        let program_ins = vec![
            Ins::new(0, 136, &[0]),
            Ins::new(0, 136, &[1, 7]),
            Ins::new(0, 136, &[2]),
            Ins::new(0, 136, &[4]),
            Ins::new(0, 136, &[6]),
            Ins::new(0, 136, &[7]),
            Ins::new(0, 136, &[9]),
            Ins::new(0, 137, &[0]),
            Ins::new(1, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.life = 10;
        rt.side_index = 1;
        rt.position = Float3::new(10.0, 20.0, 0.0);
        rt.context.float_variables_3c[0] = 2.5;
        rt.context.float_variables_6c[0] = 3.0;
        rt.context.float_variables_6c[1] = 4.0;
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), 0);
        // Ex0 (kind 1) ran once explicitly and once via the repeating callback.
        let kind1_count = rt
            .host_events
            .iter()
            .filter(|event| matches!(event, EclHostEvent::SpawnExAttack { kind: 1, side: 0, .. }))
            .count();
        assert_eq!(kind1_count, 2);
        assert!(rt.host_events.contains(&EclHostEvent::SetBothSideFlagBit0 { value: 7 }));
        assert!(rt.host_events.contains(&EclHostEvent::PlaySound { id: 52 }));
        assert!(rt.host_events.contains(&EclHostEvent::ResetBulletsForTimeStop {
            source_side: 1,
            acceleration_magnitude: 2.5
        }));
        assert!(rt.host_events.contains(&EclHostEvent::SpawnExAttack {
            kind: 9,
            position: Float3::new(10.0, 20.0, 0.0),
            side: 0,
            parameter_point: None
        }));
        assert!(rt.host_events.contains(&EclHostEvent::SpawnExAttack {
            kind: 10,
            position: Float3::new(3.0, 4.0, 0.0),
            side: 0,
            parameter_point: None
        }));
        assert!(rt.host_events.contains(&EclHostEvent::SpawnExAttack {
            kind: 11,
            position: Float3::new(3.0, 4.0, 2.5),
            side: 0,
            parameter_point: None
        }));
        let kind22: Vec<_> = rt
            .host_events
            .iter()
            .filter_map(|event| match event {
                EclHostEvent::SpawnExAttack {
                    kind: 22,
                    position,
                    side: 0,
                    parameter_point: Some(parameter),
                } => Some((*position, *parameter)),
                _ => None,
            })
            .collect();
        assert_eq!(kind22.len(), 3);
        for (position, parameter) in kind22 {
            assert_eq!(position, Float3::new(10.0, 20.0, 0.0));
            assert!(parameter.z > 1.0 && parameter.z < 2.0);
        }
        assert_eq!(rt.context.per_frame_callback, Some(0));
        // Second frame reaches TERMINATE; per-frame callback does not run on -1.
        let before = rt.host_events.len();
        assert_eq!(rt.run_ecl(&mut program, &mut gm, &mut rng, EclTiming::default()), -1);
        assert_eq!(rt.host_events.len(), before);
    }

    struct TestRemoteHost {
        runtime: EclRuntime,
        valid: [bool; 9],
        calls: Vec<(i32, i32)>,
        pending: [Option<i16>; 9],
    }

    impl TestRemoteHost {
        fn new() -> Self {
            Self {
                runtime: EclRuntime::default(),
                valid: [false; 9],
                calls: Vec::new(),
                pending: [None; 9],
            }
        }
    }

    impl EclRemoteHost for TestRemoteHost {
        fn remote_exists(&self, slot: i32) -> bool {
            usize::try_from(slot)
                .ok()
                .and_then(|i| self.valid.get(i))
                .copied()
                .unwrap_or(false)
        }

        fn read_remote_int(
            &mut self,
            slot: i32,
            raw: i32,
            rng: &mut Rng,
            game_manager: &GameManagerState,
        ) -> i32 {
            if self.remote_exists(slot) {
                self.runtime.resolve_int(raw, rng, game_manager)
            } else {
                raw
            }
        }

        fn read_remote_float(
            &mut self,
            slot: i32,
            raw: f32,
            rng: &mut Rng,
            game_manager: &GameManagerState,
        ) -> f32 {
            if self.remote_exists(slot) {
                self.runtime.resolve_float(raw, rng, game_manager)
            } else {
                raw
            }
        }

        fn call_remote(&mut self, slot: i32, _program: &EclFile, raw_subroutine_id: i32) {
            self.calls.push((slot, raw_subroutine_id));
        }

        fn schedule_remote_pending(&mut self, slot: i32, value: i16) {
            if let Ok(index) = usize::try_from(slot)
                && let Some(slot) = self.pending.get_mut(index)
            {
                *slot = Some(value);
            }
        }
    }

    #[test]
    fn remote_operands_call_pending_and_enemy_spawn_request_events() {
        let program_ins = vec![
            Ins::masked(0, 86, 0b11, &[LOCAL_INT_1 as u32, LOCAL_INT_0 as u32, 0]),
            Ins::masked(
                0,
                87,
                0b11,
                &[
                    fbits((LOCAL_FLOAT_0 + 1) as f32),
                    fbits(LOCAL_FLOAT_0 as f32),
                    0,
                ],
            ),
            Ins::masked(
                0,
                87,
                0b11,
                &[
                    fbits((LOCAL_FLOAT_0 + 2) as f32),
                    fbits(LOCAL_FLOAT_0 as f32),
                    1,
                ],
            ),
            Ins::new(0, 88, &[0, 4]),
            Ins::new(0, 89, &[0, 9]),
            Ins::new(
                0,
                93,
                &[
                    2,
                    fbits(10.0),
                    fbits(20.0),
                    fbits(0.0),
                    30,
                    1,
                    500,
                ],
            ),
            Ins::new(
                0,
                94,
                &[
                    3,
                    fbits(5.0),
                    fbits(6.0),
                    fbits(7.0),
                    40,
                    2,
                    600,
                ],
            ),
            Ins::new(0, 95, &[]),
            Ins::new(0, 1, &[]),
        ];
        let mut program = build_ecl(&[program_ins]);
        let mut rt = EclRuntime::default();
        rt.life = 10;
        rt.position = Float3::new(1.0, 2.0, 0.0);
        rt.context.float_variables_3c[2] = 7.0;
        let mut host = TestRemoteHost::new();
        host.runtime.context.int_variables_1c[0] = 55;
        host.runtime.context.float_variables_3c[0] = 2.5;
        host.valid[0] = true;
        init_sub(&mut rt, &program, 0);
        let (mut gm, mut rng) = defaults();
        assert_eq!(
            rt.run_ecl_with_remote(
                &mut program,
                &mut gm,
                &mut rng,
                EclTiming::default(),
                &mut host
            ),
            -1
        );
        assert_eq!(rt.context.int_variables_1c[1], 55);
        assert_eq!(rt.context.float_variables_3c[1], 2.5);
        assert_eq!(rt.context.float_variables_3c[2], 7.0);
        assert_eq!(host.calls, vec![(0, 4)]);
        assert_eq!(host.pending[0], Some(9));

        let spawn_events: Vec<_> = rt
            .host_events
            .iter()
            .filter_map(|event| match event {
                EclHostEvent::SpawnEnemyRequest {
                    subroutine,
                    position,
                    life,
                    defeat_token_type,
                    score,
                    use_opposing_ecl_manager,
                    relative,
                    initial_variables,
                } => Some((
                    *subroutine,
                    *position,
                    *life,
                    *defeat_token_type,
                    *score,
                    *use_opposing_ecl_manager,
                    *relative,
                    initial_variables.clone(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(spawn_events.len(), 2);
        assert_eq!(spawn_events[0].0, 2);
        assert_eq!(spawn_events[0].1, Float3::new(10.0, 20.0, 0.0));
        assert_eq!(spawn_events[0].2, 30);
        assert_eq!(spawn_events[0].3, 1);
        assert_eq!(spawn_events[0].4, 500);
        assert_eq!(spawn_events[0].5, 1);
        assert!(!spawn_events[0].6);
        assert_eq!(spawn_events[0].7.int_variables_1c[1], 55);
        assert_eq!(spawn_events[0].7.float_variables_3c[1], 2.5);
        assert_eq!(spawn_events[1].0, 3);
        assert_eq!(spawn_events[1].1, Float3::new(6.0, 8.0, 7.0));
        assert_eq!(spawn_events[1].2, 40);
        assert_eq!(spawn_events[1].3, 2);
        assert_eq!(spawn_events[1].4, 600);
        assert!(spawn_events[1].6);
        assert!(rt.host_events.contains(&EclHostEvent::KillAllNonBossEnemies {
            transition_value: 8000,
            starting_value: 0
        }));
    }

}
