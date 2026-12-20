//! TH09 ECL control/arithmetic interpreter (`EclManager::RunEcl` families
//! opcodes 1..53, operand read/write helpers, interpolation slot lifecycle
//! and the per-frame timing loop).

use crate::core::ecl_runtime::{
    EclFloatLvalue, EclIntLvalue, EclRuntime, ECL_INTERPOLATION_SLOT_COUNT,
    ECL_MAIN_CALL_STACK_CAPACITY, OPERAND_OPPOSING_PLAYER_INITIAL_STATE,
};
use crate::core::fmath::{atan2_f, cos_f, sin_f};
use crate::core::game_manager::GameManagerState;
use crate::core::rng::Rng;
use crate::core::types::{PI, TWO_PI};
use crate::formats::ecl::{EclFile, Instruction};

const _: () = assert!(OPERAND_OPPOSING_PLAYER_INITIAL_STATE == 0x2775);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Advance,
    Jump(usize),
    RestartContext,
    ReturnFromMain,
    Terminate,
}

fn add_normalize_angle(mut angle: f32, addend: f32) -> f32 {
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
        // Movement, bullet, remote, state, and late families are translated
        // in subsequent commits; inactive/default opcodes advance.
        _ => {}
    }
    Step::Advance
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
                let step = execute_control_opcode(self, program, &ins, rng, game_manager);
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
            update_interpolation_slots(self, &timing, game_manager, rng);
            self.main_call_depth = self.active_call_depth;
            self.context.current_instruction = Some(instruction_off);
            self.context.time.increment(
                game_manager.speed,
                timing.framerate_multiplier,
                timing.volatile_flags,
            );
            return 0;
        }
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use crate::core::ecl_runtime::EclRuntime;
    use crate::core::game_manager::GameManagerState;
    use crate::core::rng::Rng;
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
}
