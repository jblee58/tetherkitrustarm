//! 100% Rust Privileged Helper Daemon (`com.tetherkitrustarm.helperd`)
//!
//! Runs via macOS `SMAppService` (`launchd` on-demand MachServices listener) using
//! `libxpc` directly from Rust without Objective-C runtime overhead.
//! Dispatches XPC requests asynchronously on worker threads so long operations
//! (DHCP handshake) never block concurrent status polls.

use serde::{Deserialize, Serialize};
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_void};
use std::sync::OnceLock;
use tether_core::session::SessionManager;
use tether_core::{build_snapshot, CORE_VERSION};
use tether_net::inspect_environment;
use tether_net::network::cleanup_orphan_feths;
use tether_usb::discover_devices;
use tracing::{error, info, warn};

pub const MACH_SERVICE_NAME: &str = "com.tetherkitrustarm.helperd";
pub const PROTOCOL_REVISION: u32 = 2;

static SESSIONS: OnceLock<SessionManager> = OnceLock::new();

fn session_manager() -> &'static SessionManager {
    SESSIONS.get_or_init(SessionManager::new)
}

#[derive(Debug, Deserialize)]
struct RpcRequest {
    cmd: String,
    #[serde(default)]
    serial: Option<String>,
    #[serde(default)]
    stable_id: Option<String>,
    #[serde(default)]
    mtu: Option<u32>,
    #[serde(default)]
    set_default_route: Option<bool>,
}

#[derive(Debug, Serialize)]
struct RpcResponse<T: Serialize> {
    ok: bool,
    protocol: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<T>,
}

#[derive(Debug, Serialize)]
struct VersionPayload {
    protocol: u32,
    version: String,
    is_root: bool,
    arch: String,
}

#[repr(C)]
struct XpcObject {
    _private: [u8; 0],
}

type XpcObjectT = *mut XpcObject;
type XpcConnectionT = XpcObjectT;
type DispatchQueueT = *mut c_void;

#[derive(Clone, Copy)]
struct SendPtr(XpcObjectT);
unsafe impl Send for SendPtr {}

const XPC_CONNECTION_MACH_SERVICE_LISTENER: u64 = 1 << 0;

unsafe extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_main() -> !;

    fn xpc_connection_create_mach_service(
        name: *const c_char,
        targetq: DispatchQueueT,
        flags: u64,
    ) -> XpcConnectionT;
    fn xpc_connection_set_event_handler(connection: XpcConnectionT, handler: *const c_void);
    fn xpc_connection_resume(connection: XpcConnectionT);
    fn xpc_connection_send_message(connection: XpcConnectionT, message: XpcObjectT);
    fn xpc_get_type(object: XpcObjectT) -> *const c_void;
    fn xpc_dictionary_get_string(xdict: XpcObjectT, key: *const c_char) -> *const c_char;
    fn xpc_dictionary_create_reply(original: XpcObjectT) -> XpcObjectT;
    fn xpc_dictionary_set_string(xdict: XpcObjectT, key: *const c_char, value: *const c_char);
    fn xpc_retain(object: XpcObjectT) -> XpcObjectT;
    fn xpc_release(object: XpcObjectT);

    static _xpc_type_connection: c_void;
    static _xpc_type_dictionary: c_void;
    static _xpc_type_error: c_void;
}

#[repr(C)]
struct BlockDescriptor {
    reserved: u64,
    size: u64,
}

#[repr(C)]
struct XpcHandlerBlock {
    isa: *const c_void,
    flags: i32,
    reserved: i32,
    invoke: unsafe extern "C" fn(*mut XpcHandlerBlock, XpcObjectT),
    descriptor: *const BlockDescriptor,
    conn: XpcConnectionT,
}

unsafe extern "C" {
    static _NSConcreteGlobalBlock: u8;
    static _NSConcreteStackBlock: u8;
}

static BLOCK_DESCRIPTOR: BlockDescriptor = BlockDescriptor {
    reserved: 0,
    size: std::mem::size_of::<XpcHandlerBlock>() as u64,
};

fn handle_json_request(raw_json: &str) -> String {
    let req: RpcRequest = match serde_json::from_str(raw_json) {
        Ok(r) => r,
        Err(e) => {
            return serde_json::to_string(&RpcResponse::<()> {
                ok: false,
                protocol: PROTOCOL_REVISION,
                error: Some(format!("invalid json request: {e}")),
                data: None,
            })
            .unwrap();
        }
    };

    match req.cmd.as_str() {
        "ping" | "version" => serde_json::to_string(&RpcResponse {
            ok: true,
            protocol: PROTOCOL_REVISION,
            error: None,
            data: Some(VersionPayload {
                protocol: PROTOCOL_REVISION,
                version: CORE_VERSION.to_string(),
                is_root: tether_net::is_running_as_root(),
                arch: std::env::consts::ARCH.to_string(),
            }),
        })
        .unwrap(),
        "environment" => serde_json::to_string(&RpcResponse {
            ok: true,
            protocol: PROTOCOL_REVISION,
            error: None,
            data: Some(inspect_environment()),
        })
        .unwrap(),
        "list_devices" => match discover_devices(true) {
            Ok(devices) => serde_json::to_string(&RpcResponse {
                ok: true,
                protocol: PROTOCOL_REVISION,
                error: None,
                data: Some(devices),
            })
            .unwrap(),
            Err(e) => serde_json::to_string(&RpcResponse::<()> {
                ok: false,
                protocol: PROTOCOL_REVISION,
                error: Some(e.to_string()),
                data: None,
            })
            .unwrap(),
        },
        "snapshot" => match build_snapshot() {
            Ok(snap) => serde_json::to_string(&RpcResponse {
                ok: true,
                protocol: PROTOCOL_REVISION,
                error: None,
                data: Some(snap),
            })
            .unwrap(),
            Err(e) => serde_json::to_string(&RpcResponse::<()> {
                ok: false,
                protocol: PROTOCOL_REVISION,
                error: Some(e),
                data: None,
            })
            .unwrap(),
        },
        "enable_adb_tethering" => {
            let Some(serial) = req.serial else {
                return serde_json::to_string(&RpcResponse::<()> {
                    ok: false,
                    protocol: PROTOCOL_REVISION,
                    error: Some("missing serial".to_string()),
                    data: None,
                })
                .unwrap();
            };
            match tether_usb::enable_adb_tethering(&serial) {
                Ok(msg) => serde_json::to_string(&RpcResponse {
                    ok: true,
                    protocol: PROTOCOL_REVISION,
                    error: None,
                    data: Some(msg),
                })
                .unwrap(),
                Err(e) => serde_json::to_string(&RpcResponse::<()> {
                    ok: false,
                    protocol: PROTOCOL_REVISION,
                    error: Some(e.to_string()),
                    data: None,
                })
                .unwrap(),
            }
        }
        "start_session" => {
            let Some(stable_id) = req.stable_id else {
                return serde_json::to_string(&RpcResponse::<()> {
                    ok: false,
                    protocol: PROTOCOL_REVISION,
                    error: Some("missing stable_id".to_string()),
                    data: None,
                })
                .unwrap();
            };
            let mtu = req.mtu.unwrap_or(1500);
            let default_route = req.set_default_route.unwrap_or(true);
            match session_manager().start_session(&stable_id, mtu, default_route) {
                Ok(snap) => serde_json::to_string(&RpcResponse {
                    ok: true,
                    protocol: PROTOCOL_REVISION,
                    error: None,
                    data: Some(snap),
                })
                .unwrap(),
                Err(err) => serde_json::to_string(&RpcResponse::<()> {
                    ok: false,
                    protocol: PROTOCOL_REVISION,
                    error: Some(err),
                    data: None,
                })
                .unwrap(),
            }
        }
        "stop_session" => {
            let Some(stable_id) = req.stable_id else {
                return serde_json::to_string(&RpcResponse::<()> {
                    ok: false,
                    protocol: PROTOCOL_REVISION,
                    error: Some("missing stable_id".to_string()),
                    data: None,
                })
                .unwrap();
            };
            let stopped = session_manager().stop_session(&stable_id);
            serde_json::to_string(&RpcResponse {
                ok: true,
                protocol: PROTOCOL_REVISION,
                error: None,
                data: Some(stopped),
            })
            .unwrap()
        }
        "stop_all" => {
            let count = session_manager().stop_all();
            serde_json::to_string(&RpcResponse {
                ok: true,
                protocol: PROTOCOL_REVISION,
                error: None,
                data: Some(count),
            })
            .unwrap()
        }
        "sessions_status" => serde_json::to_string(&RpcResponse {
            ok: true,
            protocol: PROTOCOL_REVISION,
            error: None,
            data: Some(session_manager().snapshots()),
        })
        .unwrap(),
        other => serde_json::to_string(&RpcResponse::<()> {
            ok: false,
            protocol: PROTOCOL_REVISION,
            error: Some(format!("unknown command: {other}")),
            data: None,
        })
        .unwrap(),
    }
}

unsafe extern "C" fn peer_event_handler(block: *mut XpcHandlerBlock, event: XpcObjectT) {
    unsafe {
        let obj_type = xpc_get_type(event);
        if obj_type == &_xpc_type_error as *const c_void {
            return;
        }
        if obj_type != &_xpc_type_dictionary as *const c_void {
            return;
        }

        let peer = (*block).conn;
        let payload_ptr = xpc_dictionary_get_string(event, c"payload".as_ptr());
        let raw_json = if payload_ptr.is_null() {
            String::new()
        } else {
            CStr::from_ptr(payload_ptr).to_string_lossy().into_owned()
        };

        let reply = xpc_dictionary_create_reply(event);
        if reply.is_null() {
            return;
        }

        xpc_retain(peer);
        let peer_send = SendPtr(peer);
        let reply_send = SendPtr(reply);

        std::thread::spawn(move || {
            let p = peer_send;
            let r = reply_send;
            let reply_str = if raw_json.is_empty() {
                r#"{"ok":false,"protocol":2,"error":"missing payload key"}"#.to_string()
            } else {
                handle_json_request(&raw_json)
            };
            if let Ok(c_reply) = CString::new(reply_str) {
                xpc_dictionary_set_string(r.0, c"payload".as_ptr(), c_reply.as_ptr());
            }
            xpc_connection_send_message(p.0, r.0);
            xpc_release(r.0);
            xpc_release(p.0);
        });
    }
}

unsafe extern "C" fn listener_event_handler(_block: *mut XpcHandlerBlock, event: XpcObjectT) {
    unsafe {
        let obj_type = xpc_get_type(event);
        if obj_type == &_xpc_type_connection as *const c_void {
            let peer = event;
            let handler = XpcHandlerBlock {
                isa: (&raw const _NSConcreteStackBlock) as *const c_void,
                flags: 0,
                reserved: 0,
                invoke: peer_event_handler,
                descriptor: &BLOCK_DESCRIPTOR,
                conn: peer,
            };
            xpc_connection_set_event_handler(peer, (&raw const handler) as *const c_void);
            xpc_connection_resume(peer);
        } else if obj_type == &_xpc_type_error as *const c_void {
            warn!("XPC listener received error event");
        }
    }
}

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("info")
        .with_writer(std::io::stderr)
        .init();

    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--probe") {
        match build_snapshot() {
            Ok(snap) => {
                println!("{}", serde_json::to_string_pretty(&snap).unwrap());
                return;
            }
            Err(e) => {
                eprintln!("Probe error: {e}");
                std::process::exit(1);
            }
        }
    }

    if tether_net::is_running_as_root() {
        let cleaned = cleanup_orphan_feths();
        if cleaned > 0 {
            info!("Cleaned up {cleaned} orphan feth interface(s) on startup");
        }
    }

    info!(
        "Starting {} (v{}, proto={}, arch={})",
        MACH_SERVICE_NAME,
        CORE_VERSION,
        PROTOCOL_REVISION,
        std::env::consts::ARCH
    );

    unsafe {
        let service_name = CString::new(MACH_SERVICE_NAME).unwrap();
        let listener = xpc_connection_create_mach_service(
            service_name.as_ptr(),
            (&raw const _dispatch_main_q) as DispatchQueueT,
            XPC_CONNECTION_MACH_SERVICE_LISTENER,
        );
        if listener.is_null() {
            error!("Failed to create XPC Mach service listener");
            std::process::exit(1);
        }

        let listener_block = XpcHandlerBlock {
            isa: (&raw const _NSConcreteGlobalBlock) as *const c_void,
            flags: 0,
            reserved: 0,
            invoke: listener_event_handler,
            descriptor: &BLOCK_DESCRIPTOR,
            conn: std::ptr::null_mut(),
        };
        xpc_connection_set_event_handler(
            listener,
            (&raw const listener_block) as *const c_void,
        );
        xpc_connection_resume(listener);
        dispatch_main();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpc_ping_and_sessions_status_succeed() {
        let pong = handle_json_request(r#"{"cmd":"ping"}"#);
        assert!(pong.contains(r#""ok":true"#));
        assert!(pong.contains("2.0.0-rust-arm64"));

        let sessions = handle_json_request(r#"{"cmd":"sessions_status"}"#);
        assert!(sessions.contains(r#""ok":true"#));
        assert!(sessions.contains(r#""data":[]"#));
    }
}
