import Foundation

// MARK: - Explicit Non-Blocking State Machine

public enum BootState: Equatable, Sendable {
    case booting
    case detectingDevice
    case ready
    case degraded(String)
    case error(String)

    public var label: String {
        switch self {
        case .booting: return "Booting"
        case .detectingDevice: return "Detecting"
        case .ready: return "Ready"
        case .degraded: return "Degraded"
        case .error: return "Error"
        }
    }

    public var frenchLabel: String {
        switch self {
        case .booting: return "Démarrage"
        case .detectingDevice: return "Recherche…"
        case .ready: return "Prêt"
        case .degraded: return "Dégradé"
        case .error: return "Erreur"
        }
    }

    public var reason: String? {
        switch self {
        case .degraded(let r), .error(let r): return r
        default: return nil
        }
    }

    public var isSearching: Bool {
        switch self {
        case .booting, .detectingDevice: return true
        default: return false
        }
    }
}

extension BootState: Codable {
    private enum CodingKeys: String, CodingKey { case state, reason }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        let state = try c.decode(String.self, forKey: .state)
        let reason = try c.decodeIfPresent(String.self, forKey: .reason)
        switch state {
        case "booting": self = .booting
        case "detecting_device": self = .detectingDevice
        case "ready": self = .ready
        case "degraded": self = .degraded(reason ?? "Conditions partielles")
        case "error": self = .error(reason ?? "Erreur inconnue")
        default: self = .ready
        }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.container(keyedBy: CodingKeys.self)
        switch self {
        case .booting:
            try c.encode("booting", forKey: .state)
        case .detectingDevice:
            try c.encode("detecting_device", forKey: .state)
        case .ready:
            try c.encode("ready", forKey: .state)
        case .degraded(let r):
            try c.encode("degraded", forKey: .state)
            try c.encode(r, forKey: .reason)
        case .error(let r):
            try c.encode("error", forKey: .state)
            try c.encode(r, forKey: .reason)
        }
    }
}

// MARK: - Universal Multi-Device Provider Models

public enum DeviceType: String, Codable, Sendable, Equatable {
    case android
    case iphone
    case unknown

    public var displayLabel: String {
        switch self {
        case .android: return "Android"
        case .iphone: return "iPhone"
        case .unknown: return "Inconnu"
        }
    }

    public var symbolName: String {
        switch self {
        case .android: return "candybarphone"
        case .iphone: return "iphone"
        case .unknown: return "cable.connector"
        }
    }
}

public struct DetectedDevice: Codable, Sendable, Identifiable, Equatable {
    public let id: String
    public let deviceType: DeviceType
    public let displayName: String
    public let transport: String
    public let vendorId: UInt16?
    public let productId: UInt16?
    public let serialNumber: String?
    public let networkInterface: String?
    public let ipAddress: String?
    public let isTetheringReady: Bool
    public let isConnected: Bool
    public let batteryLevel: UInt8?
    public let isCharging: Bool
    public let temperatureCelsius: Float?
    public let adbSerial: String?
    public let legacyUsb: UsbDeviceSummary?

    enum CodingKeys: String, CodingKey {
        case id
        case deviceType = "device_type"
        case displayName = "display_name"
        case transport
        case vendorId = "vendor_id"
        case productId = "product_id"
        case serialNumber = "serial_number"
        case networkInterface = "network_interface"
        case ipAddress = "ip_address"
        case isTetheringReady = "is_tethering_ready"
        case isConnected = "is_connected"
        case batteryLevel = "battery_level"
        case isCharging = "is_charging"
        case temperatureCelsius = "temperature_celsius"
        case adbSerial = "adb_serial"
        case legacyUsb = "legacy_usb"
    }
}

// MARK: - Core & Legacy USB Models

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
    public let semver: String
    public let arch: String
    public let bootState: BootState
    public let environment: DarwinEnvStatus
    public let devices: [UsbDeviceSummary]
    public let unifiedDevices: [DetectedDevice]
    public let providerWarnings: [String]
    public let timestampUnixMs: UInt64

    enum CodingKeys: String, CodingKey {
        case version
        case semver
        case arch
        case bootState = "boot_state"
        case environment
        case devices
        case unifiedDevices = "unified_devices"
        case providerWarnings = "provider_warnings"
        case timestampUnixMs = "timestamp_unix_ms"
    }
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

// MARK: - Isolated Plexo Module Models

public struct PlexoErrorPayload: Codable, Sendable, Equatable, LocalizedError {
    public let kind: String
    public let detail: String?

    public var errorDescription: String? {
        if let detail, !detail.isEmpty {
            return "Plexo [\(kind)]: \(detail)"
        }
        return "Plexo [\(kind)]"
    }
}

public struct PlexoInterfaceInfo: Codable, Sendable, Identifiable, Equatable {
    public let name: String
    public let displayName: String
    public let ipv4: String
    public let isLikelyTether: Bool
    public let isWifi: Bool
    public let dailyUsedBytes: UInt64
    public let dailyCapBytes: UInt64?
    public let speedLimitKbps: UInt64?

    public var id: String { name }

    enum CodingKeys: String, CodingKey {
        case name
        case displayName = "display_name"
        case ipv4
        case isLikelyTether = "is_likely_tether"
        case isWifi = "is_wifi"
        case dailyUsedBytes = "daily_used_bytes"
        case dailyCapBytes = "daily_cap_bytes"
        case speedLimitKbps = "speed_limit_kbps"
    }
}

public struct PlexoInterfacePolicy: Codable, Sendable, Equatable {
    public let interface: String
    public let dailyCapBytes: UInt64?
    public let speedLimitKbps: UInt64?

    public init(interface: String, dailyCapBytes: UInt64?, speedLimitKbps: UInt64?) {
        self.interface = interface
        self.dailyCapBytes = dailyCapBytes
        self.speedLimitKbps = speedLimitKbps
    }

    enum CodingKeys: String, CodingKey {
        case interface
        case dailyCapBytes = "daily_cap_bytes"
        case speedLimitKbps = "speed_limit_kbps"
    }
}

public struct PlexoUrlProbeResult: Codable, Sendable, Equatable {
    public let url: String
    public let finalFilename: String
    public let contentLength: UInt64?
    public let supportsRanges: Bool
    public let statusCode: UInt16

    enum CodingKeys: String, CodingKey {
        case url
        case finalFilename = "final_filename"
        case contentLength = "content_length"
        case supportsRanges = "supports_ranges"
        case statusCode = "status_code"
    }
}

public struct PlexoDownloadRequest: Codable, Sendable, Equatable {
    public let url: String
    public let destinationDir: String
    public let filename: String?
    public let interfaces: [String]
    public let policies: [PlexoInterfacePolicy]
    public let chunkSizeBytes: UInt64?

    public init(
        url: String,
        destinationDir: String,
        filename: String? = nil,
        interfaces: [String],
        policies: [PlexoInterfacePolicy] = [],
        chunkSizeBytes: UInt64? = nil
    ) {
        self.url = url
        self.destinationDir = destinationDir
        self.filename = filename
        self.interfaces = interfaces
        self.policies = policies
        self.chunkSizeBytes = chunkSizeBytes
    }

    enum CodingKeys: String, CodingKey {
        case url
        case destinationDir = "destination_dir"
        case filename
        case interfaces
        case policies
        case chunkSizeBytes = "chunk_size_bytes"
    }
}

public struct PlexoDownloadJobStatus: Codable, Sendable, Equatable {
    public let id: String
    public let url: String
    public let outputPath: String
    public let state: String
    public let totalBytes: UInt64?
    public let downloadedBytes: UInt64
    public let progressRatio: Double
    public let speedBps: Double
    public let supportsRanges: Bool
    public let totalChunks: Int
    public let completedChunks: Int
    public let interfaceBytes: [String: UInt64]
    public let lastError: PlexoErrorPayload?
    public let startedUnixMs: UInt64
    public let finishedUnixMs: UInt64?

    enum CodingKeys: String, CodingKey {
        case id, url, state
        case outputPath = "output_path"
        case totalBytes = "total_bytes"
        case downloadedBytes = "downloaded_bytes"
        case progressRatio = "progress_ratio"
        case speedBps = "speed_bps"
        case supportsRanges = "supports_ranges"
        case totalChunks = "total_chunks"
        case completedChunks = "completed_chunks"
        case interfaceBytes = "interface_bytes"
        case lastError = "last_error"
        case startedUnixMs = "started_unix_ms"
        case finishedUnixMs = "finished_unix_ms"
    }
}

public struct PlexoStatusSnapshot: Codable, Sendable, Equatable {
    public let initialized: Bool
    public let version: String
    public let curlAvailable: Bool
    public let interfaces: [PlexoInterfaceInfo]
    public let activeJob: PlexoDownloadJobStatus?
    public let lastError: PlexoErrorPayload?

    public init(
        initialized: Bool,
        version: String,
        curlAvailable: Bool,
        interfaces: [PlexoInterfaceInfo],
        activeJob: PlexoDownloadJobStatus?,
        lastError: PlexoErrorPayload?
    ) {
        self.initialized = initialized
        self.version = version
        self.curlAvailable = curlAvailable
        self.interfaces = interfaces
        self.activeJob = activeJob
        self.lastError = lastError
    }

    enum CodingKeys: String, CodingKey {
        case initialized, version, interfaces
        case curlAvailable = "curl_available"
        case activeJob = "active_job"
        case lastError = "last_error"
    }
}

public struct PlexoEnvelope<T: Decodable & Sendable>: Decodable, Sendable {
    public let ok: Bool
    public let error: PlexoErrorPayload?
    public let data: T?
}

// MARK: - Timestamped Logs

public enum LogLevel: String, Sendable {
    case info = "INFO"
    case warning = "WARN"
    case error = "ERR"
    case ok = "OK"
}

public struct LogEntry: Identifiable, Sendable, Equatable {
    public let id = UUID()
    public let timestamp: Date
    public let level: LogLevel
    public let source: String
    public let message: String

    public init(level: LogLevel, source: String, message: String, timestamp: Date = Date()) {
        self.timestamp = timestamp
        self.level = level
        self.source = source
        self.message = message
    }

    public var formattedTime: String {
        Self.formatter.string(from: timestamp)
    }

    private static let formatter: DateFormatter = {
        let f = DateFormatter()
        f.dateFormat = "HH:mm:ss.SSS"
        return f
    }()
}

// MARK: - GitHub Release Update Checker Models

public struct GitHubReleaseInfo: Sendable, Equatable {
    public let tagName: String
    public let name: String
    public let body: String
    public let htmlURL: URL
    public let publishedAt: String?

    public init(tagName: String, name: String, body: String, htmlURL: URL, publishedAt: String?) {
        self.tagName = tagName
        self.name = name
        self.body = body
        self.htmlURL = htmlURL
        self.publishedAt = publishedAt
    }
}

public enum UpdateCheckState: Equatable, Sendable {
    case idle
    case checking
    case upToDate(current: String, latest: String?)
    case updateAvailable(GitHubReleaseInfo)
    case noReleasePublished
    case failed(String)
}
