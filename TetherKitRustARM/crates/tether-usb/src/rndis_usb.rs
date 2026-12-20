//! Pure-Rust `nusb` RNDIS USB device handle, control handshake, and bulk endpoints.

use crate::UsbError;
use nusb::descriptors::TransferType;
use nusb::transfer::{Bulk, ControlIn, ControlOut, ControlType, Direction, In, Out, Recipient};
use nusb::{Endpoint, Interface, MaybeFuture};
use std::time::Duration;
use tether_rndis::{
    decode_initialize_cmplt, decode_query_cmplt, decode_set_cmplt, encode_halt_msg,
    encode_initialize_msg, encode_query_msg, encode_set_msg, is_rndis_control_signature, oid,
    packet_filter, InterfaceSignature, NegotiatedParameters, DATA_SIGNATURE,
};

const SEND_ENCAPSULATED_COMMAND: u8 = 0x00;
const GET_ENCAPSULATED_RESPONSE: u8 = 0x01;
const CONTROL_TIMEOUT: Duration = Duration::from_millis(1500);

pub struct OpenedRndisUsb {
    pub stable_id: String,
    pub display_name: String,
    pub params: NegotiatedParameters,
    pub control_iface_num: u8,
    pub control_iface: Interface,
    pub _data_iface: Interface,
    pub bulk_in: Endpoint<Bulk, In>,
    pub bulk_out: Endpoint<Bulk, Out>,
}

impl OpenedRndisUsb {
    pub fn send_halt(&self) {
        let halt = encode_halt_msg(999);
        let _ = self
            .control_iface
            .control_out(
                ControlOut {
                    control_type: ControlType::Class,
                    recipient: Recipient::Interface,
                    request: SEND_ENCAPSULATED_COMMAND,
                    value: 0,
                    index: self.control_iface_num as u16,
                    data: &halt,
                },
                Duration::from_millis(300),
            )
            .wait();
    }
}

pub fn open_and_initialize_rndis(
    stable_id: &str,
    desired_mtu: u32,
) -> Result<OpenedRndisUsb, UsbError> {
    let devices = nusb::list_devices()
        .wait()
        .map_err(|e| UsbError::Enumeration(e.to_string()))?;

    let mut matched_info = None;
    let mut ctrl_num = None;
    let mut data_num = None;

    for info in devices {
        let serial = info.serial_number().map(|s| s.to_string());
        let port_chain = info
            .port_chain()
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join(".");
        let cand_id = if let Some(ref sn) = serial {
            format!("{:04x}:{:04x}-{}", info.vendor_id(), info.product_id(), sn)
        } else {
            format!(
                "{:04x}:{:04x}-bus{}-port{}",
                info.vendor_id(),
                info.product_id(),
                info.bus_id(),
                port_chain
            )
        };
        if cand_id != stable_id {
            continue;
        }

        for iface in info.interfaces() {
            let sig = InterfaceSignature::new(iface.class(), iface.subclass(), iface.protocol());
            if is_rndis_control_signature(sig) && ctrl_num.is_none() {
                ctrl_num = Some(iface.interface_number());
            } else if sig == DATA_SIGNATURE && data_num.is_none() {
                data_num = Some(iface.interface_number());
            }
        }
        matched_info = Some(info);
        break;
    }

    let info = matched_info.ok_or_else(|| {
        UsbError::Enumeration(format!("USB device {stable_id} not found or unplugged"))
    })?;
    let c_num = ctrl_num.ok_or_else(|| {
        UsbError::Enumeration(format!(
            "No RNDIS control interface on {stable_id} (enable USB tethering on the phone)"
        ))
    })?;
    let d_num = data_num.ok_or_else(|| {
        UsbError::Enumeration(format!("No RNDIS data interface on {stable_id}"))
    })?;

    let display_name = match (info.manufacturer_string(), info.product_string()) {
        (Some(m), Some(p)) if !m.is_empty() && !p.is_empty() => format!("{m} {p}"),
        (_, Some(p)) if !p.is_empty() => p.to_string(),
        _ => format!("USB {:04x}:{:04x}", info.vendor_id(), info.product_id()),
    };

    let dev = info
        .open()
        .wait()
        .map_err(|e| UsbError::Enumeration(format!("Failed to open USB device: {e}")))?;

    let cfg = dev
        .active_configuration()
        .map_err(|e| UsbError::Enumeration(format!("No active USB configuration: {e}")))?;

    let mut bulk_in_addr = None;
    let mut bulk_out_addr = None;
    for iface in cfg.interfaces() {
        if iface.interface_number() != d_num {
            continue;
        }
        for alt in iface.alt_settings() {
            for ep in alt.endpoints() {
                if ep.transfer_type() == TransferType::Bulk {
                    match ep.direction() {
                        Direction::In if bulk_in_addr.is_none() => {
                            bulk_in_addr = Some(ep.address());
                        }
                        Direction::Out if bulk_out_addr.is_none() => {
                            bulk_out_addr = Some(ep.address());
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    let in_addr = bulk_in_addr
        .ok_or_else(|| UsbError::Enumeration("Bulk IN endpoint missing".to_string()))?;
    let out_addr = bulk_out_addr
        .ok_or_else(|| UsbError::Enumeration("Bulk OUT endpoint missing".to_string()))?;

    let control_iface = dev
        .claim_interface(c_num)
        .wait()
        .map_err(|e| UsbError::Enumeration(format!("Claim control interface {c_num}: {e}")))?;
    let data_iface = dev
        .claim_interface(d_num)
        .wait()
        .map_err(|e| UsbError::Enumeration(format!("Claim data interface {d_num}: {e}")))?;

    let mut req_id: u32 = 1;
    let init_req = encode_initialize_msg(req_id, 16384);
    req_id += 1;
    let init_resp = control_transact(&control_iface, c_num, &init_req)?;
    let init_cmplt = decode_initialize_cmplt(&init_resp)
        .map_err(|e| UsbError::Enumeration(format!("RNDIS INITIALIZE failed: {e}")))?;

    // Query device MAC address
    let mac = query_oid_bytes(&control_iface, c_num, &mut req_id, oid::IEEE802_3_CURRENT_ADDRESS, 48)
        .or_else(|_| {
            query_oid_bytes(
                &control_iface,
                c_num,
                &mut req_id,
                oid::IEEE802_3_PERMANENT_ADDRESS,
                48,
            )
        })
        .ok()
        .and_then(|bytes| {
            if bytes.len() >= 6 {
                let mut m = [0u8; 6];
                m.copy_from_slice(&bytes[..6]);
                Some(m)
            } else {
                None
            }
        });

    let device_mtu = query_oid_u32(&control_iface, c_num, &mut req_id, oid::GEN_MAXIMUM_FRAME_SIZE)
        .unwrap_or(1500)
        .clamp(576, 2048);
    let mtu = desired_mtu.min(device_mtu);

    let link_speed_mbps = query_oid_u32(&control_iface, c_num, &mut req_id, oid::GEN_LINK_SPEED)
        .map(|s| s / 10_000)
        .unwrap_or(425);

    // Enable packet filter (starts data flow on Android RNDIS)
    let set_req = encode_set_msg(
        req_id,
        oid::GEN_CURRENT_PACKET_FILTER,
        &packet_filter::DEFAULT.to_le_bytes(),
    );
    let set_resp = control_transact(&control_iface, c_num, &set_req)?;
    decode_set_cmplt(&set_resp)
        .map_err(|e| UsbError::Enumeration(format!("RNDIS SET packet filter failed: {e}")))?;

    let bulk_in = data_iface
        .endpoint::<Bulk, In>(in_addr)
        .map_err(|e| UsbError::Enumeration(format!("Open bulk IN 0x{in_addr:02x}: {e}")))?;
    let bulk_out = data_iface
        .endpoint::<Bulk, Out>(out_addr)
        .map_err(|e| UsbError::Enumeration(format!("Open bulk OUT 0x{out_addr:02x}: {e}")))?;

    Ok(OpenedRndisUsb {
        stable_id: stable_id.to_string(),
        display_name,
        params: NegotiatedParameters {
            mtu,
            max_packets_per_message: init_cmplt.max_packets_per_message,
            device_max_transfer_size: init_cmplt.max_transfer_size.max(4096),
            packet_alignment_factor: init_cmplt.packet_alignment_factor,
            link_speed_mbps,
            device_mac: mac,
        },
        control_iface_num: c_num,
        control_iface,
        _data_iface: data_iface,
        bulk_in,
        bulk_out,
    })
}

fn control_transact(iface: &Interface, iface_num: u8, req: &[u8]) -> Result<Vec<u8>, UsbError> {
    iface
        .control_out(
            ControlOut {
                control_type: ControlType::Class,
                recipient: Recipient::Interface,
                request: SEND_ENCAPSULATED_COMMAND,
                value: 0,
                index: iface_num as u16,
                data: req,
            },
            CONTROL_TIMEOUT,
        )
        .wait()
        .map_err(|e| UsbError::Enumeration(format!("RNDIS control_out failed: {e}")))?;

    for _ in 0..30 {
        let resp = iface
            .control_in(
                ControlIn {
                    control_type: ControlType::Class,
                    recipient: Recipient::Interface,
                    request: GET_ENCAPSULATED_RESPONSE,
                    value: 0,
                    index: iface_num as u16,
                    length: 1024,
                },
                CONTROL_TIMEOUT,
            )
            .wait();
        if let Ok(bytes) = resp {
            if bytes.len() >= 8 && !(bytes.len() == 1 && bytes[0] == 0) {
                return Ok(bytes);
            }
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    Err(UsbError::Enumeration(
        "RNDIS control response timeout".to_string(),
    ))
}

fn query_oid_bytes(
    iface: &Interface,
    iface_num: u8,
    req_id: &mut u32,
    oid: u32,
    placeholder_len: u32,
) -> Result<Vec<u8>, UsbError> {
    let id = *req_id;
    *req_id += 1;
    let msg = encode_query_msg(id, oid, placeholder_len);
    let resp = control_transact(iface, iface_num, &msg)?;
    let info = decode_query_cmplt(&resp)
        .map_err(|e| UsbError::Enumeration(format!("OID 0x{oid:08x} query failed: {e}")))?;
    Ok(info.to_vec())
}

fn query_oid_u32(
    iface: &Interface,
    iface_num: u8,
    req_id: &mut u32,
    oid: u32,
) -> Result<u32, UsbError> {
    let bytes = query_oid_bytes(iface, iface_num, req_id, oid, 48)?;
    if bytes.len() < 4 {
        return Err(UsbError::Enumeration("OID u32 response too short".into()));
    }
    Ok(u32::from_le_bytes(bytes[0..4].try_into().unwrap()))
}
