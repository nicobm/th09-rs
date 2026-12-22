//! TH09 `SupervisorNetwork` state, IP.txt configuration, packet layout,
//! DirectPlay-style session state and frame-queue message handling.
//!
//! The native COM/DirectPlay transport is replaced by an in-process,
//! deterministic state machine (`sent_packets` records outgoing packets and
//! received `NetworkEvent`s drive the same callback logic).

use crate::core::unsorted::rng::Rng;

pub const NETWORK_SESSION_IDLE: i32 = 0;
pub const NETWORK_SESSION_SEARCHING: i32 = 1;
pub const NETWORK_SESSION_HOST_WAIT: i32 = 2;
pub const NETWORK_SESSION_PEER_READY: i32 = 3;

pub const NETWORK_FRAME_PREPARING: i32 = 0;
pub const NETWORK_FRAME_AWAITING_PACKET: i32 = 1;
pub const NETWORK_FRAME_PREDICTING: i32 = 2;

pub const NETWORK_MESSAGE_INPUT_FRAME: u8 = 0;
pub const NETWORK_MESSAGE_HANDSHAKE: u8 = 2;

pub const NETWORK_FRAMES_PER_SECOND: i32 = 60;
pub const NETWORK_PREFILL_START_FRAME: i32 = -9998;
pub const NETWORK_PREFILL_FRAME_OFFSET: i32 = 9998;

pub const NETWORK_OK: i32 = 0;
pub const NETWORK_E_FAIL: i32 = 0x8000_4005u32 as i32;
pub const NETWORK_DPNERR_PENDING: i32 = 0x8373_0002u32 as i32;

/// `SupervisorNetworkHandshakeWire` (12 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkHandshakePacket {
    pub packet_type: u8,
    pub side: i8,
    pub seed: u16,
    pub sync_rate: u8,
    pub unknown05: [u8; 3],
    pub sync_value: u32,
}

impl NetworkHandshakePacket {
    pub fn to_bytes(self) -> [u8; 12] {
        let mut b = [0u8; 12];
        b[0] = self.packet_type;
        b[1] = self.side as u8;
        b[2..4].copy_from_slice(&self.seed.to_le_bytes());
        b[4] = self.sync_rate;
        b[5..8].copy_from_slice(&self.unknown05);
        b[8..12].copy_from_slice(&self.sync_value.to_le_bytes());
        b
    }

    pub fn from_bytes(b: &[u8; 12]) -> Self {
        Self {
            packet_type: b[0],
            side: b[1] as i8,
            seed: u16::from_le_bytes([b[2], b[3]]),
            sync_rate: b[4],
            unknown05: [b[5], b[6], b[7]],
            sync_value: u32::from_le_bytes([b[8], b[9], b[10], b[11]]),
        }
    }
}

/// `SupervisorNetworkState::LastReceivedFramePacketView` (12 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NetworkFramePacket {
    pub packet_type: u8,
    pub side: i8,
    pub seed: u16,
    pub frame: i32,
    pub input: u16,
    pub checksum: u16,
}

impl NetworkFramePacket {
    pub fn from_bytes(b: &[u8; 12]) -> Self {
        Self {
            packet_type: b[0],
            side: b[1] as i8,
            seed: u16::from_le_bytes([b[2], b[3]]),
            frame: i32::from_le_bytes([b[4], b[5], b[6], b[7]]),
            input: u16::from_le_bytes([b[8], b[9]]),
            checksum: u16::from_le_bytes([b[10], b[11]]),
        }
    }

    pub fn to_bytes(self) -> [u8; 12] {
        let mut b = [0u8; 12];
        b[0] = self.packet_type;
        b[1] = self.side as u8;
        b[2..4].copy_from_slice(&self.seed.to_le_bytes());
        b[4..8].copy_from_slice(&self.frame.to_le_bytes());
        b[8..10].copy_from_slice(&self.input.to_le_bytes());
        b[10..12].copy_from_slice(&self.checksum.to_le_bytes());
        b
    }

    pub fn packed_input(self) -> u32 {
        u32::from(self.input) | (u32::from(self.checksum) << 16)
    }

    pub fn sync_value_as_packed(self) -> i32 {
        self.packed_input() as i32
    }
}

/// One 0x0C-byte frame queue entry (`SupervisorFrameEntry`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameEntry {
    pub packed_input: i16,
    pub seed: i16,
    pub frame: i32,
    pub predicted: u32,
}

/// The 20 slot frame queues + two last-received records of `Supervisor`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkFrameQueues {
    pub frame_entries: [FrameEntry; 20],
    pub last_received_frames: [FrameEntry; 2],
}

impl NetworkFrameQueues {
    pub fn new() -> Self {
        Self::default()
    }

    fn entry_mut(&mut self, index: usize) -> Option<&mut FrameEntry> {
        self.frame_entries.get_mut(index)
    }

    /// `Supervisor::InsertReceivedFrame`.
    pub fn insert_received_frame(
        &mut self,
        side: i32,
        frame: i32,
        packed_input: u16,
        seed: i16,
    ) {
        let Some(side_index) = usize::try_from(side).ok().filter(|&s| s < 2) else {
            return;
        };
        self.last_received_frames[side_index] = FrameEntry {
            packed_input: packed_input as i16,
            seed,
            frame,
            predicted: 0,
        };
        let base = side_index * 10;
        let mut i = 0usize;
        while i < 10 {
            let entry = &self.frame_entries[base + i];
            if entry.frame == 0 || entry.frame > frame {
                break;
            }
            i += 1;
        }
        if i < 10 {
            let target = &self.frame_entries[base + i];
            if target.frame != 0 && i < 9 {
                for j in (i + 1..10).rev() {
                    let prev = self.frame_entries[base + j - 1];
                    self.frame_entries[base + j] = prev;
                }
            }
            if let Some(entry) = self.entry_mut(base + i) {
                *entry = FrameEntry {
                    packed_input: packed_input as i16,
                    seed,
                    frame,
                    predicted: 0,
                };
            }
        }
    }

    /// `Supervisor::InsertPredictedFrame`.
    pub fn insert_predicted_frame(&mut self, side: i32, frame: i32, seed: i16) {
        let Some(side_index) = usize::try_from(side).ok().filter(|&s| s < 2) else {
            return;
        };
        let base = side_index * 10;
        let mut i = 0usize;
        while i < 10 {
            let entry = &self.frame_entries[base + i];
            if entry.frame == 0 || entry.frame > frame {
                break;
            }
            i += 1;
        }
        if i >= 10 {
            return;
        }
        let target = self.frame_entries[base + i];
        if target.frame != 0 && i < 9 {
            for j in (i + 1..10).rev() {
                let prev = self.frame_entries[base + j - 1];
                self.frame_entries[base + j] = prev;
            }
        }
        let packed_input = self.last_received_frames[side_index].packed_input;
        self.frame_entries[base + i] = FrameEntry {
            packed_input,
            seed,
            frame,
            predicted: 1,
        };
    }

    /// `Supervisor::PopFrame`.
    pub fn pop_frame(
        &mut self,
        side: i32,
        replay_current_input: u16,
        seed: &mut u16,
        predicted: &mut u32,
    ) -> u16 {
        let side_index = match usize::try_from(side) {
            Ok(s) if s < 2 => s,
            _ => return 0,
        };
        let base = side_index * 10;
        let first = self.frame_entries[base];
        let input = if first.predicted == 0 {
            first.packed_input as u16
        } else {
            replay_current_input
        };
        *seed = first.seed as u16;
        *predicted = first.predicted;
        for i in 0..9 {
            let next = self.frame_entries[base + i + 1];
            self.frame_entries[base + i] = next;
        }
        input
    }

    /// `Supervisor::AreFrameQueuesSynchronized`.
    pub fn are_frame_queues_synchronized(&self, side: i32) -> bool {
        let side_index = match usize::try_from(side) {
            Ok(s) if s < 2 => s,
            _ => return false,
        };
        let side_head = self.frame_entries[side_index * 10].frame;
        side_head != 0 && self.frame_entries[10].frame == self.frame_entries[0].frame
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkAddress {
    pub provider: &'static str,
    pub hostname: String,
    pub port: u32,
}

/// DirectPlay-style peer/session state.
#[derive(Clone, Debug)]
pub struct SupervisorNetworkState {
    pub peer_initialized: bool,
    pub device_address: Option<NetworkAddress>,
    pub unknown00c_present: bool,
    pub host_address: Option<NetworkAddress>,
    pub send_async_handle: u32,
    pub connect_async_handle: u32,
    pub peer_ids: [u32; 2],
    pub hostname: [u8; 0x80],
    pub port: u32,
    pub active: i32,
    pub local_side: i32,
    pub packet_ready: i32,
    pub initial_frames_queued: i32,
    pub connection_state: i32,
    pub sync_value: i32,
    pub join_mode: i32,
    pub sync_rate: u8,
    pub unknown0c5: [u8; 3],
    pub last_received_c8: NetworkFramePacket,
    pub sent_packets: Vec<Vec<u8>>,
    pub hosting: bool,
    pub connecting: bool,
}

impl Default for SupervisorNetworkState {
    fn default() -> Self {
        Self::new()
    }
}

impl SupervisorNetworkState {
    /// `SupervisorNetworkState::SupervisorNetworkState`: zero all fields and
    /// default `syncRate = 60`.
    pub fn new() -> Self {
        Self {
            peer_initialized: false,
            device_address: None,
            unknown00c_present: false,
            host_address: None,
            send_async_handle: 0,
            connect_async_handle: 0,
            peer_ids: [0; 2],
            hostname: [0; 0x80],
            port: 0,
            active: 0,
            local_side: 0,
            packet_ready: 0,
            initial_frames_queued: 0,
            connection_state: 0,
            sync_value: 0,
            join_mode: 0,
            sync_rate: 60,
            unknown0c5: [0; 3],
            last_received_c8: NetworkFramePacket::default(),
            sent_packets: Vec::new(),
            hosting: false,
            connecting: false,
        }
    }

    pub fn hostname_str(&self) -> String {
        let end = self
            .hostname
            .iter()
            .position(|&b| b == 0)
            .unwrap_or(self.hostname.len());
        String::from_utf8_lossy(&self.hostname[..end]).into_owned()
    }

    pub fn set_hostname(&mut self, name: &str) {
        self.hostname.fill(0);
        let bytes = name.as_bytes();
        let n = bytes.len().min(self.hostname.len() - 1);
        self.hostname[..n].copy_from_slice(&bytes[..n]);
    }

    /// `SupervisorNetworkState::InitializePeer`.
    pub fn initialize_peer(&mut self) -> i32 {
        self.peer_initialized = true;
        if self.is_service_provider_available("TCPIP") != 0 {
            NETWORK_OK
        } else {
            NETWORK_E_FAIL
        }
    }

    /// Side slot holding the remote peer id.
    fn remote_side_index(&self) -> usize {
        usize::from(self.local_side == 0)
    }

    /// `SupervisorNetworkState::GetRemotePeerId`.
    pub fn get_remote_peer_id(&self) -> i32 {
        self.peer_ids[self.remote_side_index()] as i32
    }

    /// `SupervisorNetworkState::IsServiceProviderAvailable`.
    pub fn is_service_provider_available(&self, provider: &str) -> i32 {
        i32::from(provider.eq_ignore_ascii_case("TCPIP"))
    }

    /// `SupervisorNetworkState::SendPacket`: returns `DPN_OK` when a packet
    /// is queued, or `0` when inactive/without a peer id.
    pub fn send_packet(&mut self, packet: &[u8]) -> i32 {
        if self.active == 0 {
            return 0;
        }
        let remote = self.get_remote_peer_id();
        if remote == 0 {
            return 0;
        }
        self.sent_packets.push(packet.to_vec());
        0
    }

    /// `SupervisorNetworkState::ReleaseDirectPlayResources`.
    pub fn release_direct_play_resources(&mut self) {
        self.peer_initialized = false;
        self.device_address = None;
        self.unknown00c_present = false;
        self.host_address = None;
        self.hosting = false;
        self.connecting = false;
    }

    /// `SupervisorNetworkState::CreateDeviceAddress`.
    pub fn create_device_address(&mut self) -> i32 {
        self.peer_ids = [0; 2];
        self.device_address = Some(NetworkAddress {
            provider: "TCPIP",
            hostname: String::new(),
            port: self.port,
        });
        0
    }

    /// `SupervisorNetworkState::CreateHostAddress`.
    pub fn create_host_address(&mut self) -> i32 {
        self.host_address = Some(NetworkAddress {
            provider: "TCPIP",
            hostname: self.hostname_str(),
            port: self.port,
        });
        0
    }

    /// `SupervisorNetworkState::HostSession`.
    pub fn host_session(&mut self) -> i32 {
        if !self.peer_initialized || self.device_address.is_none() {
            return NETWORK_E_FAIL;
        }
        self.hosting = true;
        0
    }

    /// `SupervisorNetworkState::ConnectSession`.
    pub fn connect_session(&mut self) -> i32 {
        if !self.peer_initialized
            || self.device_address.is_none()
            || self.host_address.is_none()
        {
            return NETWORK_E_FAIL;
        }
        self.connecting = true;
        NETWORK_OK
    }

    /// `SupervisorNetworkState::ResetSession`: close/cancel, release
    /// addresses, re-initialize the peer and clear both peer ids. The native
    /// function returns 1 on both successful and failed paths.
    pub fn reset_session(&mut self) -> i32 {
        self.release_direct_play_resources();
        let _ = self.initialize_peer();
        let _ = self.is_service_provider_available("TCPIP");
        self.peer_ids = [0; 2];
        1
    }

    /// `SupervisorNetworkMessageView::HandleMessage`.
    pub fn handle_message(&mut self, event: &NetworkEvent, host: &mut NetworkHost) -> i32 {
        match event {
            NetworkEvent::Receive { data } => {
                if data.len() < 12 {
                    return 0;
                }
                let bytes: [u8; 12] = data[..12].try_into().unwrap_or([0; 12]);
                let packet = NetworkFramePacket::from_bytes(&bytes);
                if packet.packet_type == NETWORK_MESSAGE_INPUT_FRAME {
                    if i32::from(packet.side) != self.local_side {
                        self.last_received_c8 = packet;
                        host.frame_queues.insert_received_frame(
                            i32::from(packet.side),
                            packet.frame,
                            packet.input,
                            packet.seed as i16,
                        );
                    }
                } else if packet.packet_type == 1 {
                    if host.frame_counter == packet.frame
                        && packet.frame == i32::from(packet.seed)
                    {
                        self.packet_ready = 1;
                    }
                } else if packet.packet_type == NETWORK_MESSAGE_HANDSHAKE {
                    if i32::from(packet.side) == self.local_side {
                        self.local_side = 1 - i32::from(packet.side);
                    }
                    if self.local_side == 1 {
                        host.rng.set_seed(packet.seed);
                        self.sync_rate = packet.frame as u8;
                        self.sync_value = packet.sync_value_as_packed();
                        let sync_rate = i32::from(self.sync_rate.max(1));
                        if NETWORK_FRAMES_PER_SECOND / sync_rate > 1 {
                            for i in 0..(NETWORK_FRAMES_PER_SECOND / sync_rate - 1) {
                                let frame = i.wrapping_sub(NETWORK_PREFILL_FRAME_OFFSET);
                                host.frame_queues.insert_received_frame(
                                    0,
                                    frame,
                                    0,
                                    host.rng.get_seed() as i16,
                                );
                                host.frame_queues.insert_received_frame(
                                    1,
                                    frame,
                                    0,
                                    host.rng.get_seed() as i16,
                                );
                            }
                        }
                    }
                }
                host.frame_start_time = host.wait_time;
            }
            NetworkEvent::CreatePlayer { dpnid, local } => {
                if *local {
                    if let Some(slot) = self.peer_ids.get_mut(self.local_side as usize) {
                        *slot = *dpnid;
                    }
                } else {
                    let idx = self.remote_side_index();
                    self.peer_ids[idx] = *dpnid;
                }
            }
            NetworkEvent::DestroyPlayer { dpnid } => {
                if self.peer_ids[0] == *dpnid {
                    self.peer_ids[0] = 0;
                }
                if self.peer_ids[1] == *dpnid {
                    self.peer_ids[1] = 0;
                }
            }
            NetworkEvent::SendComplete => self.packet_ready = 1,
            NetworkEvent::ConnectComplete { success } => {
                if *success && self.connection_state == 1 {
                    self.connection_state = NETWORK_SESSION_PEER_READY;
                    self.local_side = 1;
                }
            }
        }
        0
    }
}

/// Peer-create result used by `CreatePlayer`; the native callback queries
/// `DPN_PLAYER_INFO` flags for this local/remote decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkEvent {
    Receive { data: Vec<u8> },
    CreatePlayer { dpnid: u32, local: bool },
    DestroyPlayer { dpnid: u32 },
    SendComplete,
    ConnectComplete { success: bool },
}

/// Global supervisor fields read/written by network message handling.
#[derive(Clone, Debug, Default)]
pub struct NetworkHost {
    pub frame_queues: NetworkFrameQueues,
    pub rng: Rng,
    pub frame_counter: i32,
    pub confirmed_frame: i32,
    pub frame_mode: i32,
    pub frame_start_time: u32,
    pub last_frame_time: u32,
    pub connection_time: u32,
    pub wait_time: u32,
    pub busy: i32,
}

impl NetworkHost {
    /// `ResetTitleMode4Supervisor`: reset network timing/queues, seed sentinel
    /// frames for both sides and mark the network state active.
    pub fn reset_title_mode_4_supervisor(
        &mut self,
        network: &mut SupervisorNetworkState,
        now_ms: u32,
        rng_seed: u16,
    ) {
        self.frame_counter = 0;
        self.confirmed_frame = 0;
        self.frame_mode = 0;
        self.frame_start_time = now_ms;
        self.last_frame_time = now_ms;
        self.connection_time = now_ms;
        self.busy = 0;
        self.frame_queues = NetworkFrameQueues::new();
        self.frame_queues
            .insert_received_frame(0, -9999, 0, rng_seed as i16);
        self.frame_queues
            .insert_received_frame(1, -9999, 0, rng_seed as i16);
        network.active = 1;
        network.connection_state = 0;
    }
}

fn skip_network_value_whitespace(
    input: &[u8],
    cursor: &mut usize,
    remaining: &mut i32,
    out: &mut [u8; 256],
) -> bool {
    while input.get(*cursor) == Some(&b' ') || input.get(*cursor) == Some(&b'\t') {
        if *remaining <= 0 {
            return false;
        }
        if input.get(*cursor) == Some(&b'\n') {
            out[0] = 0;
            return false;
        }
        *cursor += 1;
        *remaining -= 1;
    }
    true
}

/// `ParseNetworkConfigValue`: parse `key [=] value` from the current cursor,
/// zeroing the 256-byte output buffer and returning whether the key matched.
pub fn parse_network_config_value(
    input: &[u8],
    cursor: &mut usize,
    remaining: &mut i32,
    key: &str,
    out: &mut [u8; 256],
) -> bool {
    out.fill(0);
    let key_bytes = key.as_bytes();
    if input
        .get(*cursor..cursor.saturating_add(key_bytes.len()))
        != Some(key_bytes)
    {
        return false;
    }
    *cursor += key_bytes.len();
    while input.get(*cursor) == Some(&b' ') || input.get(*cursor) == Some(&b'\t') {
        if *remaining <= 0 || input.get(*cursor) == Some(&b'\n') {
            return true;
        }
        *cursor += 1;
        *remaining -= 1;
    }
    if *remaining > 0 && input.get(*cursor) == Some(&b'=') {
        *cursor += 1;
        *remaining -= 1;
        if skip_network_value_whitespace(input, cursor, remaining, out)
            && *remaining > 0
            && input.get(*cursor) != Some(&b';')
        {
            let mut out_index = 0usize;
            while let Some(&c) = input.get(*cursor) {
                if matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b';')
                    || *remaining <= 0
                    || out_index >= 255
                {
                    break;
                }
                out[out_index] = c;
                out_index += 1;
                *cursor += 1;
                *remaining -= 1;
            }
        }
    }
    true
}

/// `PrepareTitleMode4Network`: read `IP.txt` from the working directory.
pub fn prepare_title_mode_4_network(state: &mut SupervisorNetworkState) {
    let bytes = std::fs::read("IP.txt").ok();
    if let Some(bytes) = bytes {
        prepare_title_mode_4_network_from_bytes(state, &bytes);
    } else {
        state.active = 0;
    }
}

pub fn prepare_title_mode_4_network_from_bytes(
    state: &mut SupervisorNetworkState,
    bytes: &[u8],
) {
    state.active = 0;
    state.hostname.fill(0);
    state.sync_value = 0;
    state.sync_rate = 30;
    let mut cursor = 0usize;
    let mut remaining = bytes.len() as i32;
    let mut value = [0u8; 256];
    while remaining > 0 && cursor < bytes.len() {
        let c = bytes[cursor];
        if matches!(c, b' ' | b'\n' | b'\t' | b'\r') {
            cursor += 1;
            remaining -= 1;
            continue;
        }
        if c == b';' {
            loop {
                if remaining <= 0 || cursor >= bytes.len() {
                    return;
                }
                cursor += 1;
                remaining -= 1;
                if bytes.get(cursor) != Some(&b'\n') {
                    continue;
                }
                break;
            }
            continue;
        }
        if parse_network_config_value(bytes, &mut cursor, &mut remaining, "IPAddress", &mut value)
        {
            state.set_hostname(&String::from_utf8_lossy(
                &value[..value.iter().position(|&b| b == 0).unwrap_or(value.len())],
            ));
        } else if parse_network_config_value(
            bytes,
            &mut cursor,
            &mut remaining,
            "Port",
            &mut value,
        ) {
            let end = value.iter().position(|&b| b == 0).unwrap_or(value.len());
            let text = String::from_utf8_lossy(&value[..end]);
            state.port = text.trim().parse().unwrap_or(0);
        } else if parse_network_config_value(
            bytes,
            &mut cursor,
            &mut remaining,
            "Sync",
            &mut value,
        ) {
            let end = value.iter().position(|&b| b == 0).unwrap_or(value.len());
            match &value[..end] {
                b"LAN" => {
                    state.sync_value = 1;
                    state.sync_rate = 60;
                }
                b"High" => {
                    state.sync_value = 0;
                    state.sync_rate = 60;
                }
                b"Low" => {
                    state.sync_value = 0;
                    state.sync_rate = 30;
                }
                b"Bad" => {
                    state.sync_value = 0;
                    state.sync_rate = 20;
                }
                _ => {}
            }
        } else if parse_network_config_value(
            bytes,
            &mut cursor,
            &mut remaining,
            "Side",
            &mut value,
        ) {
            let end = value.iter().position(|&b| b == 0).unwrap_or(value.len());
            match &value[..end] {
                b"Auto" => state.join_mode = 2,
                b"1P" => state.join_mode = 0,
                b"2P" => state.join_mode = 1,
                _ => {}
            }
        } else {
            cursor += 1;
            remaining -= 1;
        }
    }
}

/// `ReportDirectPlayError`: format a DirectPlay error message for logging.
pub fn report_directplay_error(error: i32) -> String {
    let message = format!(
        "DirectPlay error 0x{:08X}\r\n",
        error as u32
    );
    log::error!("{}", message.trim_end());
    message
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_parser_handles_keys_values_whitespace_and_comments() {
        let input = b"  ; comment line\n IPAddress =\t 127.0.0.1 ; trailing\nPort= 12345\nSync = LAN\nSide = 2P\n";
        let mut state = SupervisorNetworkState::new();
        prepare_title_mode_4_network_from_bytes(&mut state, input);
        assert_eq!(state.active, 0);
        assert_eq!(state.hostname_str(), "127.0.0.1");
        assert_eq!(state.port, 12345);
        assert_eq!(state.sync_value, 1);
        assert_eq!(state.sync_rate, 60);
        assert_eq!(state.join_mode, 1);

        for (name, sync_value, rate) in [
            ("High", 0, 60),
            ("Low", 0, 30),
            ("Bad", 0, 20),
            ("Unknown", 0, 30),
        ] {
            let mut s = SupervisorNetworkState::new();
            prepare_title_mode_4_network_from_bytes(
                &mut s,
                format!("Sync = {name}\n").as_bytes(),
            );
            assert_eq!((s.sync_value, s.sync_rate), (sync_value, rate), "{name}");
        }
        for (name, mode) in [("Auto", 2), ("1P", 0), ("2P", 1)] {
            let mut s = SupervisorNetworkState::new();
            prepare_title_mode_4_network_from_bytes(
                &mut s,
                format!("Side = {name}\n").as_bytes(),
            );
            assert_eq!(s.join_mode, mode, "{name}");
        }
        // Missing file/key leaves the defaults.
        let mut missing = SupervisorNetworkState::new();
        prepare_title_mode_4_network_from_bytes(&mut missing, b"garbage\n");
        assert_eq!(missing.hostname_str(), "");
        assert_eq!(missing.sync_rate, 30);
        let mut value = [0u8; 256];
        let mut cursor = 0;
        let mut remaining = 5;
        assert!(!parse_network_config_value(
            b"Other",
            &mut cursor,
            &mut remaining,
            "Port",
            &mut value,
        ));
        let mut s = SupervisorNetworkState::new();
        prepare_title_mode_4_network_from_bytes(&mut s, b"Port = 0x10;");
        // C++ atol("0x10") stops at 'x' and yields 0.
        assert_eq!(s.port, 0);
    }

    #[test]
    fn packet_wire_layouts_match_12_bytes() {
        let handshake = NetworkHandshakePacket {
            packet_type: NETWORK_MESSAGE_HANDSHAKE,
            side: 1,
            seed: 0x1234,
            sync_rate: 30,
            unknown05: [0; 3],
            sync_value: 7,
        };
        let bytes = handshake.to_bytes();
        assert_eq!(bytes.len(), 12);
        assert_eq!(
            (bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[8]),
            (2, 1, 0x34, 0x12, 30, 7)
        );
        assert_eq!(NetworkHandshakePacket::from_bytes(&bytes), handshake);
        let as_frame = NetworkFramePacket::from_bytes(&bytes);
        assert_eq!(as_frame.frame as u8, 30);
        assert_eq!(as_frame.sync_value_as_packed(), 7);

        let frame = NetworkFramePacket {
            packet_type: 0,
            side: 1,
            seed: 0xABCD,
            frame: 42,
            input: 0x1122,
            checksum: 0x3344,
        };
        let frame_bytes = frame.to_bytes();
        assert_eq!(NetworkFramePacket::from_bytes(&frame_bytes), frame);
        assert_eq!(frame.packed_input(), 0x3344_1122);
    }

    #[test]
    fn frame_queues_insert_shift_predict_pop_and_sync() {
        let mut q = NetworkFrameQueues::new();
        assert!(!q.are_frame_queues_synchronized(0));
        q.insert_received_frame(0, 1, 0x11, 1);
        q.insert_received_frame(0, 3, 0x13, 3);
        q.insert_received_frame(0, 2, 0x12, 2);
        assert_eq!(q.frame_entries[0].frame, 1);
        assert_eq!(q.frame_entries[1].frame, 2);
        assert_eq!(q.frame_entries[2].frame, 3);
        assert_eq!(q.last_received_frames[0].frame, 2);

        q.insert_predicted_frame(0, 4, 9);
        assert_eq!(q.frame_entries[3].frame, 4);
        assert_eq!(q.frame_entries[3].predicted, 1);
        assert_eq!(q.frame_entries[3].packed_input, 0x12);

        let mut seed = 0;
        let mut predicted = 0;
        assert_eq!(q.pop_frame(0, 0x9999, &mut seed, &mut predicted), 0x11);
        assert_eq!((seed, predicted), (1, 0));
        assert_eq!(q.frame_entries[0].frame, 2);
        assert_eq!(q.pop_frame(0, 0, &mut seed, &mut predicted), 0x12);
        assert_eq!(q.pop_frame(0, 0, &mut seed, &mut predicted), 0x13);
        // Predicted head uses replay current input and reports predicted=1.
        let input = q.pop_frame(0, 0x7777, &mut seed, &mut predicted);
        assert_eq!(input, 0x7777);
        assert_eq!((seed, predicted), (9, 1));

        let mut sync = NetworkFrameQueues::new();
        sync.insert_received_frame(0, 10, 1, 1);
        sync.insert_received_frame(1, 10, 2, 2);
        assert!(sync.are_frame_queues_synchronized(0));
        assert!(sync.are_frame_queues_synchronized(1));
    }

    #[test]
    fn session_state_send_message_and_prefill_flow() {
        let mut state = SupervisorNetworkState::new();
        assert_eq!(state.sync_rate, 60);
        assert_eq!(state.initialize_peer(), NETWORK_OK);
        assert!(state.peer_initialized);
        assert_eq!(state.is_service_provider_available("TCPIP"), 1);
        assert_eq!(state.is_service_provider_available("Modem"), 0);
        state.port = 1234;
        state.set_hostname("host");
        assert_eq!(state.create_device_address(), 0);
        assert_eq!(state.create_host_address(), 0);
        assert_eq!(state.device_address.as_ref().map(|a| a.port), Some(1234));
        assert_eq!(state.host_address.as_ref().map(|a| a.hostname.as_str()), Some("host"));
        assert_eq!(state.host_session(), 0);
        assert!(state.hosting);

        let mut host = NetworkHost::default();
        // CreatePlayer assigns local/remote peer ids.
        state.local_side = 0;
        state.handle_message(
            &NetworkEvent::CreatePlayer {
                dpnid: 100,
                local: true,
            },
            &mut host,
        );
        state.handle_message(
            &NetworkEvent::CreatePlayer {
                dpnid: 200,
                local: false,
            },
            &mut host,
        );
        assert_eq!(state.peer_ids, [100, 200]);
        assert_eq!(state.get_remote_peer_id(), 200);
        state.local_side = 1;
        assert_eq!(state.get_remote_peer_id(), 100);
        state.local_side = 0;
        assert_eq!(state.handle_message(&NetworkEvent::SendComplete, &mut host), 0);
        assert_eq!(state.packet_ready, 1);

        // ConnectSession requires a peer, device address and host address.
        assert_eq!(state.initialize_peer(), NETWORK_OK);
        state.device_address = None;
        state.host_address = None;
        assert_eq!(state.connect_session(), NETWORK_E_FAIL);
        assert!(!state.connecting);
        state.create_device_address();
        state.create_host_address();
        assert_eq!(state.connect_session(), NETWORK_OK);
        assert!(state.connecting);
        state.release_direct_play_resources();
        assert!(!state.peer_initialized);
        assert!(state.device_address.is_none());
        assert!(state.host_address.is_none());
        assert!(!state.hosting);
        assert!(!state.connecting);
        assert_eq!(state.host_session(), NETWORK_E_FAIL);
        assert_eq!(state.initialize_peer(), NETWORK_OK);
        state.create_device_address();
        assert_eq!(state.host_session(), 0);
        assert!(state.hosting);
        // CreateDeviceAddress clears peer ids; a new CreatePlayer repopulates them.
        state.handle_message(
            &NetworkEvent::CreatePlayer {
                dpnid: 100,
                local: true,
            },
            &mut host,
        );
        state.handle_message(
            &NetworkEvent::CreatePlayer {
                dpnid: 200,
                local: false,
            },
            &mut host,
        );
        assert_eq!(state.peer_ids, [100, 200]);

        // Inactive or missing remote peer drops packets; active sends queue bytes.
        assert_eq!(state.send_packet(&[1, 2]), 0);
        assert!(state.sent_packets.is_empty());
        state.active = 1;
        assert_eq!(state.send_packet(&[1, 2, 3]), 0);
        assert_eq!(state.sent_packets, vec![vec![1, 2, 3]]);

        // Receive type 0 from the remote side stores and queues; own side ignored.
        let frame = NetworkFramePacket {
            packet_type: 0,
            side: 1,
            seed: 7,
            frame: 12,
            input: 0x55,
            checksum: 0,
        };
        state.handle_message(
            &NetworkEvent::Receive {
                data: frame.to_bytes().to_vec(),
            },
            &mut host,
        );
        assert_eq!(state.last_received_c8, frame);
        assert_eq!(host.frame_queues.frame_entries[10].frame, 12);
        let own = NetworkFramePacket {
            side: 0,
            ..frame
        };
        state.handle_message(
            &NetworkEvent::Receive {
                data: own.to_bytes().to_vec(),
            },
            &mut host,
        );
        assert_eq!(state.last_received_c8, frame);

        // Type 1 only sets packet_ready when frame == frame_counter == seed.
        state.packet_ready = 0;
        host.frame_counter = 5;
        let ready = NetworkFramePacket {
            packet_type: 1,
            side: 0,
            seed: 5,
            frame: 5,
            input: 0,
            checksum: 0,
        };
        state.handle_message(
            &NetworkEvent::Receive {
                data: ready.to_bytes().to_vec(),
            },
            &mut host,
        );
        assert_eq!(state.packet_ready, 1);

        // Handshake type 2 flips localSide when side == localSide, then applies
        // sync fields and prefills 60/syncRate - 1 frame pairs.
        let handshake = NetworkHandshakePacket {
            packet_type: 2,
            side: 0,
            seed: 0x1234,
            sync_rate: 30,
            unknown05: [0; 3],
            sync_value: 9,
        };
        state.local_side = 1;
        state.handle_message(
            &NetworkEvent::Receive {
                data: handshake.to_bytes().to_vec(),
            },
            &mut host,
        );
        assert_eq!(state.local_side, 1);
        assert_eq!(host.rng.get_seed(), 0x1234);
        assert_eq!(state.sync_rate, 30);
        assert_eq!(state.sync_value, 9);
        assert_eq!(host.frame_queues.frame_entries[0].frame, -9998);
        assert_eq!(host.frame_queues.frame_entries[10].frame, -9998);
        // A handshake from our own side flips localSide to the other side.
        state.local_side = 0;
        state.handle_message(
            &NetworkEvent::Receive {
                data: handshake.to_bytes().to_vec(),
            },
            &mut host,
        );
        assert_eq!(state.local_side, 1);

        // Destroy and ConnectComplete state transitions.
        state.connection_state = NETWORK_SESSION_SEARCHING;
        state.handle_message(
            &NetworkEvent::DestroyPlayer { dpnid: 200 },
            &mut host,
        );
        assert_eq!(state.peer_ids[1], 0);
        state.handle_message(&NetworkEvent::ConnectComplete { success: true }, &mut host);
        assert_eq!(state.connection_state, NETWORK_SESSION_PEER_READY);
        assert_eq!(state.local_side, 1);

        // Reset releases resources, reinitializes peer and clears ids.
        state.active = 1;
        assert_eq!(state.reset_session(), 1);
        assert_eq!(state.peer_ids, [0, 0]);
        assert!(state.peer_initialized);
        assert!(state.device_address.is_none());
        state.release_direct_play_resources();
        assert!(!state.peer_initialized);
        assert!(report_directplay_error(NETWORK_E_FAIL).contains("80004005"));

        // ResetTitleMode4Supervisor clears timing, seeds sentinel frames and
        // marks the network state active with connectionState cleared.
        host.frame_counter = 9;
        host.confirmed_frame = 8;
        host.frame_mode = 2;
        host.busy = 1;
        state.active = 0;
        state.connection_state = 3;
        host.reset_title_mode_4_supervisor(&mut state, 500, 0xBEEF);
        assert_eq!(state.active, 1);
        assert_eq!(state.connection_state, 0);
        assert_eq!(
            (
                host.frame_counter,
                host.confirmed_frame,
                host.frame_mode,
                host.frame_start_time,
                host.last_frame_time,
                host.connection_time,
                host.busy
            ),
            (0, 0, 0, 500, 500, 500, 0)
        );
        assert_eq!(host.frame_queues.frame_entries[0].frame, -9999);
        assert_eq!(host.frame_queues.frame_entries[10].frame, -9999);
        assert_eq!(host.frame_queues.frame_entries[0].seed, 0xBEEFu16 as i16);
    }
}
