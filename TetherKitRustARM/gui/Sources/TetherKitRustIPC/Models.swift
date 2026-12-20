import Foundation

public struct DarwinEnvStatus: Codable, Sendable, Equatable {
    public let isRoot: Bool
    public let fethMaxMtu: Int32?
    public let fethBsdMode: Int32?
    public let bpfMaxDevices: Int32?
    public let sysctlIssues: [String]

    enum CodingKeys: String, CodingKey {
        case isRoot = "is_root"
        case fethMaxMtu = "feth_max_mtu"
        case fethBsdMode = "feth_bsd_mode"
        case bpfMaxDevices = "bpf_max_devices"
        case sysctlIssues = "sysctl_issues"
    }
}

public struct AdbTelemetry: Codable, Sendable, Equatable {
    public let serial: String
    public let model: String?
    public let usbConfig: String?
    public let batteryLevel: UInt8?
    public let isCharging: Bool
    public let temperatureCelsius: Float?

    enum CodingKeys: String, CodingKey {
        case serial
        case model
        case usbConfig = "usb_config"
        case batteryLevel = "battery_level"
        case isCharging = "is_charging"
        case temperatureCelsius = "temperature_celsius"
    }
}

public struct UsbDeviceSummary: Codable, Sendable, Identifiable, Equatable {
    public let stableId: String
    public let vendorId: UInt16
    public let productId: UInt16
    public let busId: String
    public let deviceAddress: UInt8
    public let portChain: String
    public let manufacturer: String?
    public let product: String?
    public let serialNumber: String?
    public let isRndisReady: Bool
    public let controlInterface: UInt8?
    public let dataInterface: UInt8?
    public let adb: AdbTelemetry?

    public var id: String { stableId }

    public var displayName: String {
        if let model = adb?.model, !model.isEmpty {
            if let mfg = manufacturer, !mfg.isEmpty,
               !model.lowercased().contains(mfg.lowercased()) {
                return "\(mfg) \(model)"
            }
            return model
        }
        switch (manufacturer, product) {
        case let (m?, p?) where !m.isEmpty && !p.isEmpty:
            return p.lowercased().contains(m.lowercased()) ? p : "\(m) \(p)"
        case let (_, p?) where !p.isEmpty:
            return p
        case let (m?, _) where !m.isEmpty:
            return m
        default:
            return String(format: "USB %04x:%04x", vendorId, productId)
        }
    }

    enum CodingKeys: String, CodingKey {
        case stableId = "stable_id"
        case vendorId = "vendor_id"
        case productId = "product_id"
        case busId = "bus_id"
        case deviceAddress = "device_address"
        case portChain = "port_chain"
        case manufacturer
        case product
        case serialNumber = "serial_number"
        case isRndisReady = "is_rndis_ready"
        case controlInterface = "control_interface"
        case dataInterface = "data_interface"
        case adb
    }
}

public struct NetworkState: Codable, Sendable, Equatable {
    public let interface: String
    public let hasAddress: Bool
    public let address: String
    public let netmask: String
    public let router: String
    public let dnsServers: [String]
    public let isDefaultRoute: Bool

    enum CodingKeys: String, CodingKey {
        case interface
        case hasAddress = "has_address"
        case address
        case netmask
        case router
        case dnsServers = "dns_servers"
        case isDefaultRoute = "is_default_route"
    }
}

public struct SessionSnapshot: Codable, Sendable, Identifiable, Equatable {
    public let stableId: String
    public let displayName: String
    public let interface: String
    public let mtu: UInt32
    public let linkSpeedMbps: UInt32
    public let network: NetworkState
    public let rxBytes: UInt64
    public let txBytes: UInt64
    public let rxFrames: UInt64
    public let txFrames: UInt64
    public let rxBps: Double
    public let txBps: Double
    public let uptimeSecs: UInt64
    public let isRunning: Bool
    public let lastError: String?

    public var id: String { stableId }

    enum CodingKeys: String, CodingKey {
        case stableId = "stable_id"
        case displayName = "display_name"
        case interface
        case mtu
        case linkSpeedMbps = "link_speed_mbps"
        case network
        case rxBytes = "rx_bytes"
        case txBytes = "tx_bytes"
        case rxFrames = "rx_frames"
        case txFrames = "tx_frames"
        case rxBps = "rx_bps"
        case txBps = "tx_bps"
        case uptimeSecs = "uptime_secs"
        case isRunning = "is_running"
        case lastError = "last_error"
    }
}

public struct CoreSnapshot: Codable, Sendable, Equatable {
    public let version: String
    public let arch: String
    public let environment: DarwinEnvStatus
    public let devices: [UsbDeviceSummary]
}

public struct ActionResult: Codable, Sendable, Equatable {
    public let ok: Bool
    public let message: String
}

public struct HelperVersionPayload: Codable, Sendable, Equatable {
    public let protocolRevision: Int
    public let version: String
    public let isRoot: Bool
    public let arch: String

    enum CodingKeys: String, CodingKey {
        case protocolRevision = "protocol"
        case version
        case isRoot = "is_root"
        case arch
    }
}

public struct RpcEnvelope<T: Decodable & Sendable>: Decodable, Sendable {
    public let ok: Bool
    public let `protocol`: Int
    public let error: String?
    public let data: T?
}
