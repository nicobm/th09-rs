//! TH09 ECL container (`enemy.ecl`, `plXX.ecl`) and instruction wire layout.
//!
//! Raw header: `version: u32` (must be 0x900), `subroutine_count: i16`,
//! `timeline_count: i16`, followed by `timeline_count` timeline-data offsets
//! and then `subroutine_count` code subroutine offsets. Each instruction starts
//! with a 0x0C-byte prefix:
//! `time: i32`, `opcode: i16`, `next_offset: u16` (the stride in bytes),
//! `unknown08: u8`, `difficulty_mask: u8`, `parameter_mask: u16`, followed by
//! 32-bit operands (`Th09EclWireArgument`).

use crate::formats::reader::{Reader, Truncated};

#[derive(Debug, thiserror::Error)]
pub enum EclError {
    #[error("not a TH09 ECL file")]
    BadMagic,
    #[error("ECL version mismatch")]
    Version(u32),
    #[error("ECL subroutine table truncated")]
    TableTruncated(#[from] Truncated),
    #[error("ECL offset out of range at {0:#x}")]
    BadOffset(usize),
}

pub type Result<T> = std::result::Result<T, EclError>;

pub const VERSION: u32 = 0x900;
pub const HEADER_BYTES: usize = 8;
pub const INSTRUCTION_HEADER_BYTES: usize = 0x0C;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Instruction {
    pub off: usize,
    pub time: i32,
    pub opcode: i16,
    /// Raw signed stride word from the wire; `next()` applies the original sign extension.
    pub stride: u16,
    pub unknown08: u8,
    pub difficulty_mask: u8,
    pub parameter_mask: u16,
}

impl Instruction {
    /// Next instruction offset: original does `ptr + (u32)(i16)stride`.
    pub fn next(&self) -> usize {
        let delta = i32::from(self.stride.cast_signed()) as u32 as usize;
        self.off.wrapping_add(delta)
    }

    pub fn arg_mask(&self, index: usize) -> bool {
        index < 16 && self.parameter_mask & (1 << index) != 0
    }
}

#[derive(Clone, Debug)]
pub struct EclFile {
    data: Vec<u8>,
    pub subroutines: Vec<usize>,
    pub timelines: Vec<usize>,
}

fn read_i16_table(data: &[u8], mut r: Reader<'_>, count: usize) -> Result<Vec<usize>> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let raw = r.u32()? as usize;
        if raw >= data.len() {
            return Err(EclError::BadOffset(raw));
        }
        out.push(raw);
    }
    Ok(out)
}

impl EclFile {
    pub fn parse(data: Vec<u8>) -> Result<Self> {
        if data.len() < HEADER_BYTES {
            return Err(EclError::BadMagic);
        }
        let mut r = Reader::new(&data);
        let version = r.u32()?;
        if version != VERSION {
            return Err(EclError::Version(version));
        }
        let subroutine_count = i32::from(r.i16()?).max(0) as usize;
        let timeline_count = i32::from(r.i16()?).max(0) as usize;
        let timelines = read_i16_table(&data, r, timeline_count)?;
        let r2 = Reader::at(&data, HEADER_BYTES + 4 * timeline_count);
        let subroutines = read_i16_table(&data, r2, subroutine_count)?;
        Ok(Self {
            data,
            subroutines,
            timelines,
        })
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn subroutine_count(&self) -> usize {
        self.subroutines.len()
    }

    pub fn subroutine_offset(&self, id: usize) -> Option<usize> {
        self.subroutines.get(id).copied()
    }

    pub fn instruction(&self, off: usize) -> Option<Instruction> {
        let h = self
            .data
            .get(off..off.checked_add(INSTRUCTION_HEADER_BYTES)?)?;
        Some(Instruction {
            off,
            time: i32::from_le_bytes([h[0], h[1], h[2], h[3]]),
            opcode: i16::from_le_bytes([h[4], h[5]]),
            stride: u16::from_le_bytes([h[6], h[7]]),
            unknown08: h[8],
            difficulty_mask: h[9],
            parameter_mask: u16::from_le_bytes([h[10], h[11]]),
        })
    }

    /// Raw argument word `k` at instruction+0x0C+4*k, or 0 when out of bounds.
    pub fn arg(&self, ins: &Instruction, k: usize) -> u32 {
        let o = ins.off + INSTRUCTION_HEADER_BYTES + 4 * k;
        self.data
            .get(o..o + 4)
            .and_then(|s| s.try_into().ok())
            .map_or(0, u32::from_le_bytes)
    }

    pub fn arg_i(&self, ins: &Instruction, k: usize) -> i32 {
        self.arg(ins, k).cast_signed()
    }

    pub fn arg_f(&self, ins: &Instruction, k: usize) -> f32 {
        f32::from_bits(self.arg(ins, k))
    }

    /// Write one raw 32-bit operand word back into the script image
    /// (`WriteInt`/`WriteFloat` literal destination behavior).
    pub fn set_arg_u32(&mut self, ins: &Instruction, k: usize, value: u32) {
        let o = ins.off + INSTRUCTION_HEADER_BYTES + 4 * k;
        if let Some(slot) = self.data.get_mut(o..o + 4) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }

    /// Instruction byte extent (clamped to the image).
    pub fn raw(&self, ins: &Instruction) -> &[u8] {
        let end = ins
            .next()
            .max(ins.off + INSTRUCTION_HEADER_BYTES)
            .min(self.data.len());
        self.data.get(ins.off..end).unwrap_or(&[])
    }
}

/// TH09 ECL opcode identifiers (wire values 1..=187). Twenty slots
/// (`UNHANDLED_*`) deliberately share the retail default tail.
pub fn opcode_name(op: i16) -> &'static str {
    match op {
        1 => "TERMINATE",
        2 => "SET_SECONDARY_TIME",
        3 => "UNHANDLED_03",
        4 => "JUMP",
        5 => "JUMP_DEC",
        6 => "SET_INT",
        7 => "SET_FLOAT",
        8 => "SET_INT_RANDOM_SIGN",
        9 => "SET_FLOAT_RANDOM_SIGN",
        10 => "INT_ADD_ASSIGN",
        11 => "INT_SUBTRACT_ASSIGN",
        12 => "INT_MULTIPLY_ASSIGN",
        13 => "INT_DIVIDE_ASSIGN",
        14 => "INT_MODULO_ASSIGN",
        15 => "FLOAT_ADD_ASSIGN",
        16 => "FLOAT_SUBTRACT_ASSIGN",
        17 => "FLOAT_MULTIPLY_ASSIGN",
        18 => "FLOAT_DIVIDE_ASSIGN",
        19 => "FLOAT_MODULO_ASSIGN",
        20 => "INT_ADD",
        21 => "INT_SUBTRACT",
        22 => "INT_MULTIPLY",
        23 => "INT_DIVIDE",
        24 => "INT_MODULO",
        25 => "FLOAT_ADD",
        26 => "FLOAT_SUBTRACT",
        27 => "FLOAT_MULTIPLY",
        28 => "FLOAT_DIVIDE",
        29 => "FLOAT_MODULO",
        30 => "INT_INCREMENT",
        31 => "INT_DECREMENT",
        32 => "FLOAT_SINE",
        33 => "FLOAT_COSINE",
        34 => "POINT_ANGLE",
        35 => "INTERPOLATE_VALUE",
        36 => "INSTALL_INTERPOLATION",
        37 => "NORMALIZE_ANGLE",
        38 => "POLAR_TO_CARTESIAN",
        39 => "POINT_DISTANCE",
        40 => "JUMP_IF_INT_EQUAL",
        41 => "JUMP_IF_FLOAT_EQUAL",
        42 => "JUMP_IF_INT_NOT_EQUAL",
        43 => "JUMP_IF_FLOAT_NOT_EQUAL",
        44 => "JUMP_IF_INT_LESS",
        45 => "JUMP_IF_FLOAT_LESS",
        46 => "JUMP_IF_INT_LESS_EQUAL",
        47 => "JUMP_IF_FLOAT_LESS_EQUAL",
        48 => "JUMP_IF_INT_GREATER",
        49 => "JUMP_IF_FLOAT_GREATER",
        50 => "JUMP_IF_INT_GREATER_EQUAL",
        51 => "JUMP_IF_FLOAT_GREATER_EQUAL",
        52 => "CALL",
        53 => "RETURN",
        54 => "SET_MAIN_ANM",
        55 => "SET_PRIMARY_ANM_SEQUENCE",
        56 => "SET_PRIMARY_ANM_SCRIPTS",
        57 => "SET_EXTRA_ANM_SCRIPT",
        58 => "SET_MAIN_ANM_ALTERNATE",
        59 => "SET_PRIMARY_ANM_SEQUENCE_ALTERNATE",
        60 => "SET_PRIMARY_ANM_SCRIPTS_ALTERNATE",
        61 => "SET_EXTRA_ANM_SCRIPT_ALTERNATE",
        62 => "PLAY_SPECIAL_ANM",
        63 => "SET_POSITION",
        64 => "MOVE_TO",
        65 => "SET_DIRECTION_AND_SPEED",
        66 => "MOVE_IN_DIRECTION",
        67 => "MOVE_RANDOM_IN_BOUNDS",
        68 => "SET_AIMED_DIRECTION_AND_SPEED",
        69 => "MOVE_IN_AIMED_DIRECTION",
        70 => "SET_ANGULAR_VELOCITY",
        71 => "SET_ACCELERATION",
        72 => "ORBIT_AROUND_POINT",
        73 => "ORBIT_AROUND_CURRENT_POSITION",
        74 => "SET_ORBIT_VELOCITIES",
        75 => "SET_MOVEMENT_BOUNDS",
        76 => "DISABLE_MOVEMENT_BOUNDS",
        77 => "SET_HITBOX",
        78 => "SET_SECONDARY_HITBOX",
        79 => "SET_INTERACTION_FLAGS",
        80 => "DISABLE_INTERACTION_FLAGS",
        81 => "ENABLE_INTERACTION_FLAGS",
        82 => "SET_MINIMUM_PLAYER_DISTANCE",
        83 => "UNHANDLED_53",
        84 => "UNHANDLED_54",
        85 => "UNHANDLED_55",
        86 => "SET_REMOTE_INT",
        87 => "SET_REMOTE_FLOAT",
        88 => "CALL_REMOTE",
        89 => "SCHEDULE_REMOTE_SUBROUTINE",
        90 => "UNHANDLED_5A",
        91 => "UNHANDLED_5B",
        92 => "UNHANDLED_5C",
        93 => "SPAWN_ENEMY_AT_POSITION",
        94 => "SPAWN_ENEMY_RELATIVE",
        95 => "KILL_ALL_NON_BOSS_ENEMIES",
        96 => "SHOOT_FAN_AIMED",
        97 => "SHOOT_FAN",
        98 => "SHOOT_CIRCLE_AIMED",
        99 => "SHOOT_CIRCLE",
        100 => "SHOOT_OFFSET_CIRCLE_AIMED",
        101 => "SHOOT_OFFSET_CIRCLE",
        102 => "SHOOT_RANDOM_ANGLE",
        103 => "SHOOT_RANDOM_SPEED",
        104 => "SHOOT_RANDOM",
        105 => "SET_SHOOT_INTERVAL",
        106 => "SET_SHOOT_INTERVAL_DELAYED",
        107 => "ENABLE_DEFERRED_SHOOTING",
        108 => "DISABLE_DEFERRED_SHOOTING",
        109 => "SHOOT_NOW",
        110 => "SET_SHOOT_OFFSET",
        111 => "SET_BULLET_TRANSFORM",
        112 => "CLEAR_BULLETS_FOR_TRANSITION",
        113 => "SET_BULLET_SOUNDS",
        114 => "CREATE_LASER",
        115 => "CREATE_LASER_AIMED",
        116 => "SELECT_LASER_SLOT",
        117 => "ROTATE_LASER",
        118 => "AIM_LASER_AT_PLAYER",
        119 => "SET_LASER_POSITION",
        120 => "TEST_LASER_ACTIVE",
        121 => "CANCEL_LASER",
        122 => "UNHANDLED_7A",
        123 => "UNHANDLED_7B",
        124 => "PLAY_POSITIONED_SOUND",
        125 => "CALL_SUBROUTINE_SLOT",
        126 => "SET_SUBROUTINE_SLOT",
        127 => "SET_BOSS",
        128 => "ATTACH_SPELL_EFFECT",
        129 => "SET_DEATH_MODE",
        130 => "SET_DEATH_CALLBACK",
        131 => "SET_LIFE",
        132 => "SET_BOSS_TIMER",
        133 => "SET_LIFE_CALLBACK",
        134 => "SET_TIMER_CALLBACK",
        135 => "SET_CHILD_ECL",
        136 => "CALL_EX_INSTRUCTION",
        137 => "SET_REPEATING_EX_INSTRUCTION",
        138 => "SET_DEATH_ANM_SCRIPTS",
        139 => "SPAWN_EFFECT",
        140 => "SPAWN_EFFECT_WITH_VELOCITY",
        141 => "UNHANDLED_8D",
        142 => "UNHANDLED_8E",
        143 => "SET_ITEM_DROP_TYPE",
        144 => "SET_ITEM_DROP_COUNTS",
        145 => "SET_ANM_ROTATION_ENABLED",
        146 => "ADD_TIME",
        147 => "SET_BACKGROUND_SCRIPT_LABEL",
        148 => "ADD_GAME_MANAGER_VALUE380",
        149 => "INTERRUPT_MAIN_ANM",
        150 => "INTERRUPT_SECONDARY_ANM",
        151 => "SET_CALL_STACK_DISABLED",
        152 => "SET_BULLET_RANK_INFLUENCE",
        153 => "RESET_BOSS_TIMER_CALLBACK",
        154 => "CLEAR_LASER_SLOTS",
        155 => "SET_TIMEOUT_SPELL",
        156 => "SET_SPECIAL_INTERACTION",
        157 => "SET_TRAIL",
        158 => "UNHANDLED_9E",
        159 => "SET_DRAW_GROUP",
        160 => "SET_DAMAGE_REDUCTION_TIMER",
        161 => "REMOVE_BULLETS_IN_RADIUS",
        162 => "REMOVE_ALL_BULLETS",
        163 => "SET_MANAGER_PROTOCOL_VALUE",
        164 => "UNHANDLED_A4",
        165 => "SET_MAIN_ANM_ROTATION",
        166 => "POLAR_TO_CARTESIAN_ALT",
        167 => "SET_LASER_ANGLE",
        168 => "UNHANDLED_A8",
        169 => "RANDOM_HORIZONTAL_ANGLE",
        170 => "SET_LASER_START_CAP_HIDDEN",
        171 => "SET_LASER_START_LENGTH",
        172 => "SET_LASER_OFFSETS",
        173 => "SET_TIMER_PAUSED",
        174 => "UNHANDLED_AE",
        175 => "SET_TIMELINE_SPAWNS_SUPPRESSED",
        176 => "UNHANDLED_B0",
        177 => "SET_PHASE_STARTING_LIFE",
        178 => "MOVE_RANDOM_BIASED",
        179 => "UNHANDLED_B3",
        180 => "UNHANDLED_B4",
        181 => "UNHANDLED_B5",
        182 => "SET_EXTRA_ANM_FIXED_OFFSET",
        183 => "SET_NO_DAMAGE_DURING_STOP",
        184 => "UNHANDLED_B8",
        185 => "SET_SIDE_CATEGORY",
        186 => "TRIGGER_SIDE_OWNER_STATE",
        187 => "SET_SECONDARY_FLAG_4000",
        _ => "UNKNOWN",
    }
}

/// TH09 ECL operand selectors embedded in `parameter_mask` variable arguments.
pub mod operand {
    pub const LOCAL_INT_0: i32 = 0x2710;
    pub const LOCAL_INT_1: i32 = 0x2711;
    pub const LOCAL_INT_2: i32 = 0x2712;
    pub const LOCAL_INT_3: i32 = 0x2713;
    pub const LOCAL_INT_4: i32 = 0x2714;
    pub const LOCAL_INT_5: i32 = 0x2715;
    pub const LOCAL_INT_6: i32 = 0x2716;
    pub const LOCAL_INT_7: i32 = 0x2717;
    pub const ENEMY_INT_0: i32 = 0x2718;
    pub const ENEMY_INT_7: i32 = 0x271F;
    pub const LOCAL_FLOAT_0: i32 = 0x2720;
    pub const LOCAL_FLOAT_7: i32 = 0x2727;
    pub const ENEMY_FLOAT_0: i32 = 0x2728;
    pub const ENEMY_FLOAT_7: i32 = 0x272F;
    pub const RANDOM_NONNEGATIVE_INT: i32 = 0x2730;
    pub const RANDOM_UNIT_FLOAT: i32 = 0x2731;
    pub const RANDOM_RAW_INT: i32 = 0x2732;
    pub const RANDOM_SIGNED_UNIT_FLOAT: i32 = 0x2733;
    pub const EXTRA_INT_0: i32 = 0x2734;
    pub const EXTRA_INT_3: i32 = 0x2737;
    pub const DIFFICULTY: i32 = 0x2738;
    pub const GAME_MANAGER_VALUE_B4: i32 = 0x2739;
    pub const ENEMY_POSITION_X: i32 = 0x273A;
    pub const ENEMY_POSITION_Y: i32 = 0x273B;
    pub const ENEMY_POSITION_Z: i32 = 0x273C;
    pub const PLAYER_POSITION_X: i32 = 0x273D;
    pub const PLAYER_POSITION_Y: i32 = 0x273E;
    pub const PLAYER_POSITION_Z: i32 = 0x273F;
    pub const ANGLE_TO_PLAYER: i32 = 0x2740;
    pub const BOSS_TIMER: i32 = 0x2741;
    pub const DISTANCE_TO_PLAYER: i32 = 0x2742;
    pub const LIFE: i32 = 0x2743;
    pub const CHARACTER_INDEX: i32 = 0x2744;
    pub const CALL_INT_0: i32 = 0x2745;
    pub const CALL_INT_3: i32 = 0x2748;
    pub const CALL_FLOAT_0: i32 = 0x2749;
    pub const CALL_FLOAT_3: i32 = 0x274C;
    pub const SHARED_INT_0: i32 = 0x274D;
    pub const SHARED_INT_3: i32 = 0x2750;
    pub const SHARED_FLOAT_0: i32 = 0x2751;
    pub const SHARED_FLOAT_3: i32 = 0x2754;
    pub const MOVEMENT_ANGLE: i32 = 0x2755;
    pub const ANGULAR_VELOCITY: i32 = 0x2756;
    pub const SPEED: i32 = 0x2757;
    pub const ACCELERATION: i32 = 0x2758;
    pub const ORBIT_RADIUS: i32 = 0x2759;
    pub const MOVEMENT_ORIGIN_X: i32 = 0x275A;
    pub const MOVEMENT_ORIGIN_Y: i32 = 0x275B;
    pub const MOVEMENT_ORIGIN_Z: i32 = 0x275C;
    pub const ORBIT_ANGLE: i32 = 0x275D;
    pub const ORBIT_ANGULAR_VELOCITY: i32 = 0x275E;
    pub const ENEMY_FLOAT_2E10_0: i32 = 0x275F;
    pub const ENEMY_FLOAT_2E10_1: i32 = 0x2760;
    pub const ENEMY_FLOAT_2E10_2: i32 = 0x2761;
    pub const RANDOM_ANGLE: i32 = 0x2762;
    pub const LAST_DAMAGE: i32 = 0x2763;
    pub const BOSS_SLOT: i32 = 0x2764;
    pub const ENEMY_FLOAT_2DB0_0: i32 = 0x2765;
    pub const ENEMY_FLOAT_2DB0_1: i32 = 0x2766;
    pub const ENEMY_FLOAT_2DB0_2: i32 = 0x2767;
    pub const LIFE_CALLBACK_THRESHOLD_0: i32 = 0x2768;
    pub const LIFE_CALLBACK_THRESHOLD_3: i32 = 0x276B;
    pub const ITEM_DROP_TYPE: i32 = 0x276C;
    pub const ENEMY_VALUE_2E54: i32 = 0x276D;
    pub const EXTRA_FLOAT_0: i32 = 0x276E;
    pub const EXTRA_FLOAT_1: i32 = 0x276F;
    pub const OPPOSING_PLAYER_INITIAL_STATE: i32 = 0x2775;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_header_and_instructions() {
        let mut d = Vec::new();
        d.extend_from_slice(&VERSION.to_le_bytes());
        d.extend_from_slice(&2i16.to_le_bytes()); // subroutine count
        d.extend_from_slice(&1i16.to_le_bytes()); // timeline count
        let timeline_off = 8 + 4 * 3;
        let sub0_off = timeline_off + 4;
        let sub1_off = sub0_off + 0x0C + 4;
        d.extend_from_slice(&(timeline_off as u32).to_le_bytes());
        d.extend_from_slice(&(sub0_off as u32).to_le_bytes());
        d.extend_from_slice(&(sub1_off as u32).to_le_bytes());
        // timeline data entry (not executable code)
        d.extend_from_slice(&0u32.to_le_bytes());
        // sub0: time 5, opcode 6 (SET_INT), stride 0x10
        d.extend_from_slice(&5i32.to_le_bytes());
        d.extend_from_slice(&6i16.to_le_bytes());
        d.extend_from_slice(&0x10u16.to_le_bytes());
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&0u16.to_le_bytes());
        d.extend_from_slice(&0x1234u32.to_le_bytes());
        // terminator instruction at sub1
        d.extend_from_slice(&(-1i32).to_le_bytes());
        d.extend_from_slice(&1i16.to_le_bytes());
        d.extend_from_slice(&0x0Cu16.to_le_bytes());
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&0u16.to_le_bytes());
        // secondary instruction stub
        d.extend_from_slice(&0i32.to_le_bytes());
        d.extend_from_slice(&185i16.to_le_bytes());
        d.extend_from_slice(&0x0Cu16.to_le_bytes());
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&0u16.to_le_bytes());

        let ecl = EclFile::parse(d).expect("ecl");
        assert_eq!(ecl.timelines, [timeline_off]);
        assert_eq!(ecl.subroutines, [sub0_off, sub1_off]);
        assert_eq!(ecl.subroutine_count(), 2);
        assert_eq!(ecl.subroutine_offset(1), Some(sub1_off));
        let ins = ecl.instruction(sub0_off).expect("ins");
        assert_eq!((ins.time, ins.opcode, ins.stride), (5, 6, 0x10));
        assert_eq!(ins.next(), sub1_off);
        assert_eq!(ecl.arg(&ins, 0), 0x1234);
        assert_eq!(opcode_name(ins.opcode), "SET_INT");
        let end = ecl.instruction(sub1_off).expect("end");
        assert_eq!((end.time, end.opcode), (-1, 1));
    }

    #[test]
    fn rejects_bad_version() {
        let mut d = vec![0u8; 8];
        d[0..4].copy_from_slice(&0x800u32.to_le_bytes());
        assert!(matches!(EclFile::parse(d), Err(EclError::Version(0x800))));
    }
}
