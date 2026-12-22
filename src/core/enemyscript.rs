//! Enemy stage timeline runtime (`EnemyScheduleRuntime::Run`): file-backed
//! timeline instructions, spawn emission, remote-slot waits and event slots.

use crate::core::ecl::vm::EclTiming;
use crate::core::gamemanager::GameManagerState;
use crate::core::unsorted::rng::Rng;
use crate::core::timer::ZunTimer;
use crate::core::unsorted::types::Float3;
use crate::formats::ecl::EclFile;

pub const ENEMY_TIMELINE_REMOTE_SLOTS: usize = 9;
pub const ENEMY_TIMELINE_EVENT_SLOTS: usize = 4;
pub const ENEMY_TIMELINE_INITIAL_DELAY: i32 = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnemyTimelineInstruction {
    pub offset: usize,
    pub time: i32,
    pub opcode: i16,
    pub size: u8,
    pub mask: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RemoteEnemyTimelineView {
    pub active: bool,
    pub pending_subroutine_id: i16,
}

/// Spawn request emitted by the timeline runtime; the stage EnemyManager
/// consumer creates the real Enemy and applies the trailing modifiers.
#[derive(Clone, Debug, PartialEq)]
pub struct EnemyTimelineSpawn {
    pub opcode: i16,
    pub subroutine: i32,
    pub position: Float3,
    pub life: i32,
    pub defeat_token_type: i32,
    pub score: i32,
    pub mirror_movement_x: i32,
    pub use_opposing_ecl_manager: i32,
    pub item_drop_count: Option<i32>,
    pub item_drop_extra_count: Option<i32>,
    pub set_movement_flag: bool,
}

/// External manager state touched by timeline opcodes. The front-end blocked
/// predicate is supplied by the caller, while remote slots/event slots/spawn
/// output live here until the full EnemyManager is wired in.
#[derive(Clone, Debug, PartialEq)]
pub struct EnemyTimelineHost {
    pub front_blocked: bool,
    pub remote_slots: [Option<RemoteEnemyTimelineView>; ENEMY_TIMELINE_REMOTE_SLOTS],
    pub timeline_event_slots: [i32; ENEMY_TIMELINE_EVENT_SLOTS],
    pub spawns: Vec<EnemyTimelineSpawn>,
}

impl Default for EnemyTimelineHost {
    fn default() -> Self {
        Self {
            front_blocked: false,
            remote_slots: [None; ENEMY_TIMELINE_REMOTE_SLOTS],
            timeline_event_slots: [-1; ENEMY_TIMELINE_EVENT_SLOTS],
            spawns: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnemyScheduleRuntime {
    pub timer00: ZunTimer,
    pub delay_timer0c: ZunTimer,
    pub mirror_movement_x18: i32,
    pub instruction_offset: Option<usize>,
}

impl EnemyScheduleRuntime {
    /// Start a fresh schedule timeline with the original 200-frame delay.
    pub fn begin(&mut self, instruction_offset: usize, initial_delay: i32) {
        self.timer00.set_current(0);
        self.delay_timer0c.set_current(initial_delay);
        self.mirror_movement_x18 = 0;
        self.instruction_offset = Some(instruction_offset);
    }

    pub fn is_finished(&self) -> bool {
        self.instruction_offset.is_none()
    }

    fn finish(
        &mut self,
        program: &EclFile,
        game_manager: &GameManagerState,
        timing: EclTiming,
    ) -> i32 {
        if let Some(offset) = self.instruction_offset
            && let Some(ins) = parse_timeline_instruction(program.data(), offset)
        {
            if ins.time < 0 {
                self.instruction_offset = None;
                self.timer00.set_current(0);
                return 1;
            }
            self.timer00.increment(
                game_manager.speed,
                timing.framerate_multiplier,
                timing.volatile_flags,
            );
            return 0;
        }
        self.instruction_offset = None;
        self.timer00.set_current(0);
        1
    }

    /// `EnemyScheduleRuntime::Run`: advance one frame of the active timeline.
    pub fn run(
        &mut self,
        program: &EclFile,
        game_manager: &mut GameManagerState,
        rng: &mut Rng,
        timing: EclTiming,
        host: &mut EnemyTimelineHost,
    ) -> i32 {
        if host.front_blocked {
            return 0;
        }
        if self.delay_timer0c.sub_frame > 0.0 {
            self.delay_timer0c.decrement_i(
                1,
                timing.framerate_multiplier,
                timing.volatile_flags,
            );
            return 0;
        }
        let data = program.data();
        while let Some(offset) = self.instruction_offset {
            let Some(ins) = parse_timeline_instruction(data, offset) else {
                break;
            };
            if ins.time < 0 {
                break;
            }
            if self.timer00.current == ins.time {
                let mask_low = (game_manager.instruction_mask & 0xff) as u8;
                if (mask_low & ins.mask) != 0 {
                    match ins.opcode {
                        16 => {
                            game_manager.menu_state_97c8_active = 1;
                        }
                        0 | 1 | 15 => {
                            self.spawn_simple(data, offset, &ins, host, false);
                        }
                        17 => {
                            self.spawn_simple(data, offset, &ins, host, true);
                        }
                        12 => {
                            self.mirror_movement_x18 = 1;
                            self.spawn_with_drop_counts(data, offset, &ins, host);
                        }
                        11 => {
                            self.spawn_with_drop_counts(data, offset, &ins, host);
                        }
                        4 => {
                            self.mirror_movement_x18 = 1;
                            self.spawn_random_x_range(data, offset, &ins, host, rng);
                        }
                        2 => {
                            self.spawn_random_x_range(data, offset, &ins, host, rng);
                        }
                        5 => {
                            self.mirror_movement_x18 = 1;
                            self.spawn_random_x_playfield(data, offset, &ins, host, rng);
                        }
                        3 => {
                            self.spawn_random_x_playfield(data, offset, &ins, host, rng);
                        }
                        8 => {
                            let slot = arg_i(data, offset, 0);
                            let pending = arg_i(data, offset, 1);
                            if let Some(remote) = usize::try_from(slot)
                                .ok()
                                .and_then(|i| host.remote_slots.get_mut(i))
                                .and_then(Option::as_mut)
                            {
                                remote.pending_subroutine_id = pending as i16;
                            }
                        }
                        10 => {
                            let slot = arg_i(data, offset, 0);
                            let active = usize::try_from(slot)
                                .ok()
                                .and_then(|i| host.remote_slots.get(i))
                                .and_then(|slot| *slot)
                                .is_some_and(|remote| remote.active);
                            if active {
                                self.timer00.decrement_i(
                                    1,
                                    timing.framerate_multiplier,
                                    timing.volatile_flags,
                                );
                                return self.finish(program, game_manager, timing);
                            }
                        }
                        13 => {
                            let event_id = arg_i(data, offset, 0);
                            let mut match_count = 0;
                            for event_slot in &mut host.timeline_event_slots {
                                if *event_slot == event_id {
                                    match_count += 1;
                                    *event_slot = -1;
                                }
                            }
                            if match_count == 0 {
                                self.timer00.decrement_i(
                                    1,
                                    timing.framerate_multiplier,
                                    timing.volatile_flags,
                                );
                                return self.finish(program, game_manager, timing);
                            }
                        }
                        14 => {
                            let event_id = arg_i(data, offset, 0);
                            for event_slot in &mut host.timeline_event_slots {
                                if *event_slot < 0 {
                                    *event_slot = event_id;
                                }
                            }
                        }
                        _ => {}
                    }
                }
            } else if self.timer00.current < ins.time {
                break;
            }
            self.instruction_offset = Some(offset.wrapping_add(usize::from(ins.size)));
        }
        self.finish(program, game_manager, timing)
    }

    fn spawn_simple(
        &self,
        data: &[u8],
        offset: usize,
        ins: &EnemyTimelineInstruction,
        host: &mut EnemyTimelineHost,
        set_movement_flag: bool,
    ) {
        host.spawns.push(EnemyTimelineSpawn {
            opcode: ins.opcode,
            subroutine: arg_i(data, offset, 0),
            position: Float3::new(arg_f(data, offset, 1), arg_f(data, offset, 2), 0.0),
            life: arg_i(data, offset, 3),
            defeat_token_type: arg_i(data, offset, 4),
            score: arg_i(data, offset, 5),
            mirror_movement_x: self.mirror_movement_x18,
            use_opposing_ecl_manager: 0,
            item_drop_count: None,
            item_drop_extra_count: None,
            set_movement_flag,
        });
    }

    fn spawn_with_drop_counts(
        &self,
        data: &[u8],
        offset: usize,
        ins: &EnemyTimelineInstruction,
        host: &mut EnemyTimelineHost,
    ) {
        host.spawns.push(EnemyTimelineSpawn {
            opcode: ins.opcode,
            subroutine: arg_i(data, offset, 0),
            position: Float3::new(arg_f(data, offset, 1), arg_f(data, offset, 2), 0.0),
            life: arg_i(data, offset, 3),
            defeat_token_type: -1,
            score: arg_i(data, offset, 6),
            mirror_movement_x: self.mirror_movement_x18,
            use_opposing_ecl_manager: 0,
            item_drop_count: Some(arg_i(data, offset, 4)),
            item_drop_extra_count: Some(arg_i(data, offset, 5)),
            set_movement_flag: false,
        });
    }

    fn spawn_random_x_range(
        &self,
        data: &[u8],
        offset: usize,
        ins: &EnemyTimelineInstruction,
        host: &mut EnemyTimelineHost,
        rng: &mut Rng,
    ) {
        let min_x = arg_f(data, offset, 1);
        let max_x = arg_f(data, offset, 2);
        let x = rng.f32_in_range(max_x - min_x) + min_x;
        host.spawns.push(EnemyTimelineSpawn {
            opcode: ins.opcode,
            subroutine: arg_i(data, offset, 0),
            position: Float3::new(x, arg_f(data, offset, 3), 0.0),
            life: arg_i(data, offset, 4),
            defeat_token_type: arg_i(data, offset, 5),
            score: arg_i(data, offset, 6),
            mirror_movement_x: self.mirror_movement_x18,
            use_opposing_ecl_manager: 0,
            item_drop_count: None,
            item_drop_extra_count: None,
            set_movement_flag: false,
        });
    }

    fn spawn_random_x_playfield(
        &self,
        data: &[u8],
        offset: usize,
        ins: &EnemyTimelineInstruction,
        host: &mut EnemyTimelineHost,
        rng: &mut Rng,
    ) {
        let x = rng.f32_in_range(384.0);
        host.spawns.push(EnemyTimelineSpawn {
            opcode: ins.opcode,
            subroutine: arg_i(data, offset, 0),
            position: Float3::new(x, arg_f(data, offset, 1), 0.0),
            life: arg_i(data, offset, 2),
            defeat_token_type: arg_i(data, offset, 3),
            score: arg_i(data, offset, 4),
            mirror_movement_x: self.mirror_movement_x18,
            use_opposing_ecl_manager: 0,
            item_drop_count: None,
            item_drop_extra_count: None,
            set_movement_flag: false,
        });
    }
}

pub fn parse_timeline_instruction(
    data: &[u8],
    offset: usize,
) -> Option<EnemyTimelineInstruction> {
    let header = data.get(offset..offset.checked_add(8)?)?;
    Some(EnemyTimelineInstruction {
        offset,
        time: i32::from_le_bytes([header[0], header[1], header[2], header[3]]),
        opcode: i16::from_le_bytes([header[4], header[5]]),
        size: header[6],
        mask: header[7],
    })
}

fn arg_word(data: &[u8], offset: usize, index: usize) -> Option<u32> {
    let at = offset
        .checked_add(8)?
        .checked_add(index.checked_mul(4)?)?;
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn arg_i(data: &[u8], offset: usize, index: usize) -> i32 {
    arg_word(data, offset, index).map_or(0, u32::cast_signed)
}

fn arg_f(data: &[u8], offset: usize, index: usize) -> f32 {
    arg_word(data, offset, index).map_or(0.0, f32::from_bits)
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    struct TimelineRecord {
        time: i32,
        opcode: i16,
        size: u8,
        mask: u8,
        args: Vec<u32>,
    }

    impl TimelineRecord {
        fn new(time: i32, opcode: i16, args: &[u32]) -> Self {
            Self {
                time,
                opcode,
                size: (8 + 4 * args.len()) as u8,
                mask: 0xff,
                args: args.to_vec(),
            }
        }
    }

    fn fbits(value: f32) -> u32 {
        value.to_bits()
    }

    fn build_timeline(records: &[TimelineRecord], end_arg_time: i32) -> EclFile {
        let mut data = Vec::new();
        data.extend_from_slice(&crate::formats::ecl::VERSION.to_le_bytes());
        data.extend_from_slice(&0i16.to_le_bytes()); // subroutine count
        data.extend_from_slice(&1i16.to_le_bytes()); // timeline count
        let timeline_offset = 12usize;
        data.extend_from_slice(&(timeline_offset as u32).to_le_bytes());
        for r in records {
            data.extend_from_slice(&r.time.to_le_bytes());
            data.extend_from_slice(&r.opcode.to_le_bytes());
            data.push(r.size);
            data.push(r.mask);
            for arg in &r.args {
                data.extend_from_slice(&arg.to_le_bytes());
            }
        }
        // End sentinel: time=-1, opcode=-1, 8-byte record.
        data.extend_from_slice(&end_arg_time.to_le_bytes());
        data.extend_from_slice(&(-1i16).to_le_bytes());
        data.push(8);
        data.push(0);
        EclFile::parse(data).expect("timeline ecl")
    }

    fn defaults() -> (GameManagerState, Rng, EclTiming) {
        let mut gm = GameManagerState::default();
        gm.speed = 1.0;
        gm.instruction_mask = 0xff;
        (gm, Rng::new(1), EclTiming::default())
    }

    #[test]
    fn timeline_spawns_events_delay_and_completion() {
        let records = vec![
            TimelineRecord::new(0, 0, &[3, fbits(-64.0), fbits(-16.0), 20, 1, 1000]),
            TimelineRecord::new(1, 14, &[7]),
            TimelineRecord::new(2, 13, &[7]),
            TimelineRecord::new(3, 16, &[]),
        ];
        let program = build_timeline(&records, -1);
        let mut rt = EnemyScheduleRuntime::default();
        rt.begin(program.timelines[0], 0);
        let mut host = EnemyTimelineHost::default();
        let (mut gm, mut rng, timing) = defaults();
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 0);
        assert_eq!(host.spawns.len(), 1);
        let spawn = host.spawns[0].clone();
        assert_eq!(spawn.subroutine, 3);
        assert_eq!(spawn.position.x, -64.0);
        assert_eq!(spawn.position.y, -16.0);
        assert_eq!(spawn.position.z, 0.0);
        assert_eq!(spawn.life, 20);
        assert_eq!(spawn.defeat_token_type, 1);
        assert_eq!(spawn.score, 1000);
        assert_eq!(spawn.mirror_movement_x, 0);
        assert_eq!(rt.timer00.current, 1);
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 0);
        assert_eq!(host.timeline_event_slots, [7, 7, 7, 7]);
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 0);
        assert_eq!(host.timeline_event_slots, [-1, -1, -1, -1]);
        assert_eq!(gm.menu_state_97c8_active, 0);
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 1);
        assert_eq!(gm.menu_state_97c8_active, 1);
        assert!(rt.is_finished());
        assert_eq!(rt.timer00.current, 0);
    }

    #[test]
    fn timeline_delay_blocks_and_front_blocked_predicate() {
        let records = vec![TimelineRecord::new(0, 16, &[])];
        let program = build_timeline(&records, -1);
        let mut rt = EnemyScheduleRuntime::default();
        rt.begin(program.timelines[0], 2);
        let mut host = EnemyTimelineHost::default();
        let (mut gm, mut rng, timing) = defaults();
        host.front_blocked = true;
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 0);
        assert_eq!(rt.delay_timer0c.current, 2);
        host.front_blocked = false;
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 0);
        assert_eq!(rt.delay_timer0c.current, 1);
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 0);
        assert_eq!(rt.delay_timer0c.current, 0);
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 1);
        assert_eq!(gm.menu_state_97c8_active, 1);
    }

    #[test]
    fn timeline_random_mirrored_spawns_and_remote_waits() {
        let records = vec![
            TimelineRecord::new(
                0,
                4,
                &[
                    2,
                    fbits(10.0),
                    fbits(20.0),
                    fbits(5.0),
                    15,
                    2,
                    500,
                ],
            ),
            TimelineRecord::new(
                0,
                12,
                &[
                    4,
                    fbits(1.0),
                    fbits(2.0),
                    30,
                    8,
                    9,
                    700,
                ],
            ),
            TimelineRecord::new(0, 8, &[0, 42]),
            TimelineRecord::new(0, 10, &[0]),
        ];
        let program = build_timeline(&records, -1);
        let mut rt = EnemyScheduleRuntime::default();
        rt.begin(program.timelines[0], 0);
        let mut host = EnemyTimelineHost::default();
        host.remote_slots[0] = Some(RemoteEnemyTimelineView {
            active: true,
            pending_subroutine_id: 0,
        });
        let (mut gm, mut rng, timing) = defaults();
        let mut expected_rng = Rng::new(1);
        let expected_x = expected_rng.f32_in_range(10.0) + 10.0;
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 0);
        assert_eq!(host.spawns.len(), 2);
        assert_eq!(host.spawns[0].opcode, 4);
        assert_eq!(host.spawns[0].position.x, expected_x);
        assert_eq!(host.spawns[0].position.y, 5.0);
        assert_eq!(host.spawns[0].mirror_movement_x, 1);
        assert_eq!(host.spawns[1].opcode, 12);
        assert_eq!(host.spawns[1].life, 30);
        assert_eq!(host.spawns[1].defeat_token_type, -1);
        assert_eq!(host.spawns[1].score, 700);
        assert_eq!(host.spawns[1].item_drop_count, Some(8));
        assert_eq!(host.spawns[1].item_drop_extra_count, Some(9));
        assert_eq!(host.remote_slots[0].unwrap_or_default().pending_subroutine_id, 42);
        // The wait-while-active opcode decrements timer00 and retries the record.
        assert_eq!(rt.timer00.current, 0);
        assert_eq!(rt.instruction_offset, Some(program.timelines[0] + 88));
        host.remote_slots[0] = Some(RemoteEnemyTimelineView {
            active: false,
            pending_subroutine_id: 42,
        });
        assert_eq!(rt.run(&program, &mut gm, &mut rng, timing, &mut host), 1);
        assert!(rt.is_finished());
    }
}
