//! Network service polling for `App` (`Cirno-Labs/th09`
//! `app_network.cpp: App::UpdateNetPlay`): host/join session setup,
//! handshake/frame packet exchange, prefill, queue synchronization and
//! received-input publication.

use super::{
    App, SupervisorHost, NETWORK_DISCONNECT_TIMEOUT_MS,
    NETWORK_DISCONNECTED_MESSAGE, NETWORK_FRAME_AWAITING_PACKET, NETWORK_FRAME_PREPARING,
    NETWORK_FRAME_PREDICTING,
    NETWORK_FRAME_WAIT_MS, NETWORK_HOST_POLL_MS, NETWORK_JOIN_RETRY_MS,
    NETWORK_PEER_JITTER_MS, NETWORK_PEER_RETRY_MS, NETWORK_PREFILL_FRAME_OFFSET,
    NETWORK_PREFILL_START_FRAME, NETWORK_SEARCHING_MESSAGE, NETWORK_SERVICE_FRAME_READY,
    NETWORK_SERVICE_RESET, NETWORK_SERVICE_RETRY_FRAME, NETWORK_SERVICE_STOP,
    NETWORK_SERVICE_WAIT, NETWORK_SESSION_HOST_WAIT, NETWORK_SESSION_IDLE,
    NETWORK_SESSION_PEER_READY, NETWORK_SESSION_SEARCHING, NETWORK_WAITING_MESSAGE,
};
use crate::core::network::{
    NETWORK_FRAMES_PER_SECOND, Network, NetworkFramePacket, NetworkHandshakePacket,
};
use crate::core::unsorted::rng::Rng;

impl App {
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

    /// `App::UpdateNetworkService` (0x430AA0): host/join session
    /// phases, handshake and frame packet emission, prediction/prefill,
    /// queue sync timeout and PopFrame publication.
    pub fn update_net_play(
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
pub fn network_message_handler(
    state: &mut Network,
    host: &mut crate::core::network::NetworkHost,
    event: &crate::core::network::NetworkEvent,
) -> i32 {
    state.handle_message(event, host)
}
