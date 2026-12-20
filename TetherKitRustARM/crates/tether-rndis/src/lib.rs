//! Pure Rust RNDIS (Remote NDIS) protocol definitions, control handshake,
//! OID queries/sets, and packet encapsulation/decapsulation for Android USB tethering.

use thiserror::Error;

/// USB interface class/subclass/protocol signature triple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterfaceSignature {
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
}

impl InterfaceSignature {
    pub const fn new(class: u8, subclass: u8, protocol: u8) -> Self {
        Self {
            class,
            subclass,
            protocol,
        }
    }
}

/// Standard RNDIS data interface signature (CDC Data 0x0A / 0x00 / 0x00).
pub const DATA_SIGNATURE: InterfaceSignature = InterfaceSignature::new(0x0A, 0x00, 0x00);

/// Known RNDIS control interface signatures used across Android OEMs.
pub const CONTROL_SIGNATURES: [InterfaceSignature; 3] = [
    InterfaceSignature::new(0xE0, 0x01, 0x03),
    InterfaceSignature::new(0xEF, 0x04, 0x01),
    InterfaceSignature::new(0x02, 0x02, 0xFF),
];

/// RNDIS message types (Microsoft MS-RNDIS specification).
pub mod msg_type {
    pub const PACKET_MSG: u32 = 0x0000_0001;
    pub const INITIALIZE_MSG: u32 = 0x0000_0002;
    pub const INITIALIZE_CMPLT: u32 = 0x8000_0002;
    pub const HALT_MSG: u32 = 0x0000_0003;
    pub const QUERY_MSG: u32 = 0x0000_0004;
    pub const QUERY_CMPLT: u32 = 0x8000_0004;
    pub const SET_MSG: u32 = 0x0000_0005;
    pub const SET_CMPLT: u32 = 0x8000_0005;
    pub const RESET_MSG: u32 = 0x0000_0006;
    pub const RESET_CMPLT: u32 = 0x8000_0006;
    pub const INDICATE_STATUS_MSG: u32 = 0x0000_0007;
    pub const KEEPALIVE_MSG: u32 = 0x0000_0008;
    pub const KEEPALIVE_CMPLT: u32 = 0x8000_0008;
}

/// RNDIS Object Identifiers (OIDs).
pub mod oid {
    pub const GEN_CURRENT_PACKET_FILTER: u32 = 0x0001_010E;
    pub const GEN_MAXIMUM_FRAME_SIZE: u32 = 0x0001_0106;
    pub const GEN_LINK_SPEED: u32 = 0x0001_0107;
    pub const IEEE802_3_PERMANENT_ADDRESS: u32 = 0x0101_0101;
    pub const IEEE802_3_CURRENT_ADDRESS: u32 = 0x0101_0102;
}

/// RNDIS packet filter flags (`OID_GEN_CURRENT_PACKET_FILTER`).
pub mod packet_filter {
    pub const DIRECTED: u32 = 0x0000_0001;
    pub const MULTICAST: u32 = 0x0000_0002;
    pub const ALL_MULTICAST: u32 = 0x0000_0004;
    pub const BROADCAST: u32 = 0x0000_0008;
    pub const DEFAULT: u32 = DIRECTED | MULTICAST | ALL_MULTICAST | BROADCAST;
}

pub const RNDIS_STATUS_SUCCESS: u32 = 0x0000_0000;
pub const RNDIS_PACKET_HEADER_LEN: usize = 44;

#[derive(Debug, Clone)]
pub struct NegotiatedParameters {
    pub mtu: u32,
    pub max_packets_per_message: u32,
    pub device_max_transfer_size: u32,
    pub packet_alignment_factor: u32,
    pub link_speed_mbps: u32,
    pub device_mac: Option<[u8; 6]>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RndisError {
    #[error("buffer too short ({len} bytes)")]
    BufferTooShort { len: usize },
    #[error("unexpected RNDIS message type: 0x{0:08x}")]
    InvalidMessageType(u32),
    #[error("RNDIS command failed with status 0x{0:08x}")]
    RemoteStatus(u32),
    #[error("invalid data offset/length in RNDIS packet (offset={offset}, len={data_len}, total={total})")]
    OutOfBounds {
        offset: usize,
        data_len: usize,
        total: usize,
    },
}

pub fn is_rndis_control_signature(sig: InterfaceSignature) -> bool {
    CONTROL_SIGNATURES.contains(&sig)
}

pub fn encode_initialize_msg(request_id: u32, max_transfer_size: u32) -> Vec<u8> {
    let mut buf = Vec::with_capacity(24);
    buf.extend_from_slice(&msg_type::INITIALIZE_MSG.to_le_bytes());
    buf.extend_from_slice(&24u32.to_le_bytes());
    buf.extend_from_slice(&request_id.to_le_bytes());
    buf.extend_from_slice(&1u32.to_le_bytes()); // MajorVersion = 1
    buf.extend_from_slice(&0u32.to_le_bytes()); // MinorVersion = 0
    buf.extend_from_slice(&max_transfer_size.to_le_bytes());
    buf
}

#[derive(Debug, Clone, Copy)]
pub struct InitializeComplete {
    pub request_id: u32,
    pub status: u32,
    pub max_packets_per_message: u32,
    pub max_transfer_size: u32,
    pub packet_alignment_factor: u32,
}

pub fn decode_initialize_cmplt(buf: &[u8]) -> Result<InitializeComplete, RndisError> {
    if buf.len() < 52 {
        return Err(RndisError::BufferTooShort { len: buf.len() });
    }
    let mtype = u32::from_le_bytes(buf[0..4].try_into().unwrap());
    if mtype != msg_type::INITIALIZE_CMPLT {
        return Err(RndisError::InvalidMessageType(mtype));
    }
    let status = u32::from_le_bytes(buf[12..16].try_into().unwrap());
    if status != RNDIS_STATUS_SUCCESS {
        return Err(RndisError::RemoteStatus(status));
    }
    Ok(InitializeComplete {
        request_id: u32::from_le_bytes(buf[8..12].try_into().unwrap()),
        status,
        max_packets_per_message: u32::from_le_bytes(buf[28..32].try_into().unwrap()).max(1),
        max_transfer_size: u32::from_le_bytes(buf[32..36].try_into().unwrap()),
        packet_alignment_factor: u32::from_le_bytes(buf[36..40].try_into().unwrap()).min(7),
    })
}

pub fn encode_query_msg(request_id: u32, oid: u32, info_buf_len: u32) -> Vec<u8> {
    let total_len = 28 + info_buf_len as usize;
    let mut buf = vec![0u8; total_len];
    buf[0..4].copy_from_slice(&msg_type::QUERY_MSG.to_le_bytes());
    buf[4..8].copy_from_slice(&(total_len as u32).to_le_bytes());
    buf[8..12].copy_from_slice(&request_id.to_le_bytes());
    buf[12..16].copy_from_slice(&oid.to_le_bytes());
    buf[16..20].copy_from_slice(&info_buf_len.to_le_bytes());
    buf[20..24].copy_from_slice(&20u32.to_le_bytes()); // InfoBufferOffset relative to byte 8
    buf
}

pub fn decode_query_cmplt(buf: &[u8]) -> Result<&[u8], RndisError> {
    if buf.len() < 24 {
        return Err(RndisError::BufferTooShort { len: buf.len() });
    }
    let mtype = u32::from_le_bytes(buf[0..4].try_into().unwrap());
    if mtype != msg_type::QUERY_CMPLT {
        return Err(RndisError::InvalidMessageType(mtype));
    }
    let status = u32::from_le_bytes(buf[12..16].try_into().unwrap());
    if status != RNDIS_STATUS_SUCCESS {
        return Err(RndisError::RemoteStatus(status));
    }
    let info_len = u32::from_le_bytes(buf[16..20].try_into().unwrap()) as usize;
    let info_offset = u32::from_le_bytes(buf[20..24].try_into().unwrap()) as usize;
    let start = 8usize.saturating_add(info_offset);
    let end = start.saturating_add(info_len);
    if end > buf.len() || start < 24 {
        return Err(RndisError::OutOfBounds {
            offset: info_offset,
            data_len: info_len,
            total: buf.len(),
        });
    }
    Ok(&buf[start..end])
}

pub fn encode_set_msg(request_id: u32, oid: u32, value: &[u8]) -> Vec<u8> {
    let total_len = 28 + value.len();
    let mut buf = vec![0u8; total_len];
    buf[0..4].copy_from_slice(&msg_type::SET_MSG.to_le_bytes());
    buf[4..8].copy_from_slice(&(total_len as u32).to_le_bytes());
    buf[8..12].copy_from_slice(&request_id.to_le_bytes());
    buf[12..16].copy_from_slice(&oid.to_le_bytes());
    buf[16..20].copy_from_slice(&(value.len() as u32).to_le_bytes());
    buf[20..24].copy_from_slice(&20u32.to_le_bytes()); // InfoBufferOffset relative to byte 8
    buf[28..].copy_from_slice(value);
    buf
}

pub fn decode_set_cmplt(buf: &[u8]) -> Result<(), RndisError> {
    if buf.len() < 16 {
        return Err(RndisError::BufferTooShort { len: buf.len() });
    }
    let mtype = u32::from_le_bytes(buf[0..4].try_into().unwrap());
    if mtype != msg_type::SET_CMPLT {
        return Err(RndisError::InvalidMessageType(mtype));
    }
    let status = u32::from_le_bytes(buf[12..16].try_into().unwrap());
    if status != RNDIS_STATUS_SUCCESS {
        return Err(RndisError::RemoteStatus(status));
    }
    Ok(())
}

pub fn encode_keepalive_msg(request_id: u32) -> Vec<u8> {
    let mut buf = Vec::with_capacity(12);
    buf.extend_from_slice(&msg_type::KEEPALIVE_MSG.to_le_bytes());
    buf.extend_from_slice(&12u32.to_le_bytes());
    buf.extend_from_slice(&request_id.to_le_bytes());
    buf
}

pub fn encode_keepalive_cmplt(request_id: u32) -> Vec<u8> {
    let mut buf = Vec::with_capacity(16);
    buf.extend_from_slice(&msg_type::KEEPALIVE_CMPLT.to_le_bytes());
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&request_id.to_le_bytes());
    buf.extend_from_slice(&RNDIS_STATUS_SUCCESS.to_le_bytes());
    buf
}

pub fn encode_halt_msg(request_id: u32) -> Vec<u8> {
    let mut buf = Vec::with_capacity(12);
    buf.extend_from_slice(&msg_type::HALT_MSG.to_le_bytes());
    buf.extend_from_slice(&12u32.to_le_bytes());
    buf.extend_from_slice(&request_id.to_le_bytes());
    buf
}

/// Encodes a single Ethernet frame into an RNDIS `PACKET_MSG` header + payload.
pub fn encode_packet(ethernet_frame: &[u8], out: &mut Vec<u8>) {
    let total_len = (RNDIS_PACKET_HEADER_LEN + ethernet_frame.len()) as u32;
    let data_offset: u32 = 36;
    let data_len = ethernet_frame.len() as u32;

    out.reserve(RNDIS_PACKET_HEADER_LEN + ethernet_frame.len());
    out.extend_from_slice(&msg_type::PACKET_MSG.to_le_bytes());
    out.extend_from_slice(&total_len.to_le_bytes());
    out.extend_from_slice(&data_offset.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&[0u8; 28]);
    out.extend_from_slice(ethernet_frame);
}

/// Decodes one or more aggregated RNDIS `PACKET_MSG` frames from a USB bulk IN buffer.
pub fn decode_packets(mut buffer: &[u8]) -> Result<Vec<&[u8]>, RndisError> {
    let mut frames = Vec::new();
    while buffer.len() >= 8 {
        let mtype = u32::from_le_bytes(buffer[0..4].try_into().unwrap());
        let msg_len = u32::from_le_bytes(buffer[4..8].try_into().unwrap()) as usize;
        if mtype != msg_type::PACKET_MSG {
            return Err(RndisError::InvalidMessageType(mtype));
        }
        if msg_len < RNDIS_PACKET_HEADER_LEN || msg_len > buffer.len() {
            return Err(RndisError::BufferTooShort { len: buffer.len() });
        }
        let data_offset = u32::from_le_bytes(buffer[8..12].try_into().unwrap()) as usize;
        let data_len = u32::from_le_bytes(buffer[12..16].try_into().unwrap()) as usize;
        let payload_start = 8usize.saturating_add(data_offset);
        let payload_end = payload_start.saturating_add(data_len);
        if payload_end > msg_len || payload_start < RNDIS_PACKET_HEADER_LEN {
            return Err(RndisError::OutOfBounds {
                offset: data_offset,
                data_len,
                total: msg_len,
            });
        }
        frames.push(&buffer[payload_start..payload_end]);
        buffer = &buffer[msg_len..];
    }
    Ok(frames)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_single_and_aggregated_frames() {
        let frame1 = vec![0xaa; 60];
        let frame2 = vec![0xbb; 128];
        let mut wire = Vec::new();
        encode_packet(&frame1, &mut wire);
        encode_packet(&frame2, &mut wire);

        let decoded = decode_packets(&wire).expect("decode should succeed");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0], frame1.as_slice());
        assert_eq!(decoded[1], frame2.as_slice());
    }

    #[test]
    fn encode_control_messages_valid_lengths() {
        assert_eq!(encode_initialize_msg(1, 16384).len(), 24);
        assert_eq!(encode_query_msg(2, oid::IEEE802_3_CURRENT_ADDRESS, 48).len(), 76);
        assert_eq!(
            encode_set_msg(3, oid::GEN_CURRENT_PACKET_FILTER, &packet_filter::DEFAULT.to_le_bytes())
                .len(),
            32
        );
    }
}
