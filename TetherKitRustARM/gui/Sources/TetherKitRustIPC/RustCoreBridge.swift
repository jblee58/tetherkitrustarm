import CTetherCore
import Foundation

public enum RustCoreBridge {
    public static var version: String {
        guard let ptr = tether_core_version() else { return "unknown" }
        return String(cString: ptr)
    }

    public static var semver: String {
        guard let ptr = tether_core_semver() else { return "2.0.0" }
        return String(cString: ptr)
    }

    public static func embeddedChangelog() -> String {
        guard let ptr = tether_core_embedded_changelog() else {
            return "# Changelog\n\nAucun changelog embarqué disponible."
        }
        defer { tether_core_free_string(ptr) }
        return String(cString: ptr)
    }

    public static func fetchSnapshot() throws -> CoreSnapshot {
        guard let ptr = tether_core_snapshot_json() else {
            throw NSError(domain: "TetherKitRustARM", code: 2, userInfo: [
                NSLocalizedDescriptionKey: "tether_core_snapshot_json returned NULL",
            ])
        }
        defer { tether_core_free_string(ptr) }
        let json = String(cString: ptr)
        return try JSONDecoder().decode(CoreSnapshot.self, from: Data(json.utf8))
    }

    public static func enableAdbTethering(serial: String) throws -> ActionResult {
        let ptr = serial.withCString { tether_core_enable_adb_tethering_json($0) }
        guard let ptr else {
            throw NSError(domain: "TetherKitRustARM", code: 4, userInfo: [
                NSLocalizedDescriptionKey: "tether_core_enable_adb_tethering_json returned NULL",
            ])
        }
        defer { tether_core_free_string(ptr) }
        let json = String(cString: ptr)
        return try JSONDecoder().decode(ActionResult.self, from: Data(json.utf8))
    }

    // MARK: - Isolated Lazy Plexo Bridge

    private static func decodePlexo<T: Decodable & Sendable>(_ type: T.Type, ptr: UnsafeMutablePointer<CChar>?) throws -> T {
        guard let ptr else {
            throw PlexoErrorPayload(kind: "NullPointer", detail: "Plexo FFI returned NULL")
        }
        defer { tether_core_free_string(ptr) }
        let json = String(cString: ptr)
        let env = try JSONDecoder().decode(PlexoEnvelope<T>.self, from: Data(json.utf8))
        if !env.ok {
            throw env.error ?? PlexoErrorPayload(kind: "Unknown", detail: "Plexo operation failed")
        }
        guard let data = env.data else {
            throw PlexoErrorPayload(kind: "MalformedReply", detail: "Missing data payload")
        }
        return data
    }

    /// Passive status check — NEVER initializes `plexo_core`.
    public static func plexoStatus() throws -> PlexoStatusSnapshot {
        try decodePlexo(PlexoStatusSnapshot.self, ptr: tether_plexo_status_json())
    }

    /// Explicit lazy initialization + active network interface scan.
    public static func plexoInitAndScan() throws -> PlexoStatusSnapshot {
        try decodePlexo(PlexoStatusSnapshot.self, ptr: tether_plexo_init_and_scan_json())
    }

    public static func plexoProbeUrl(_ url: String) throws -> PlexoUrlProbeResult {
        let ptr = url.withCString { tether_plexo_probe_url_json($0) }
        return try decodePlexo(PlexoUrlProbeResult.self, ptr: ptr)
    }

    public static func plexoStartDownload(_ request: PlexoDownloadRequest) throws -> PlexoDownloadJobStatus {
        let data = try JSONEncoder().encode(request)
        let raw = String(data: data, encoding: .utf8) ?? "{}"
        let ptr = raw.withCString { tether_plexo_start_download_json($0) }
        return try decodePlexo(PlexoDownloadJobStatus.self, ptr: ptr)
    }

    public static func plexoCancel() throws -> Bool {
        try decodePlexo(Bool.self, ptr: tether_plexo_cancel_json())
    }

    public static func plexoSetPolicy(_ policy: PlexoInterfacePolicy) throws -> Bool {
        let data = try JSONEncoder().encode(policy)
        let raw = String(data: data, encoding: .utf8) ?? "{}"
        let ptr = raw.withCString { tether_plexo_set_policy_json($0) }
        return try decodePlexo(Bool.self, ptr: ptr)
    }

    public static func plexoResetUsage() throws -> Bool {
        try decodePlexo(Bool.self, ptr: tether_plexo_reset_usage_json())
    }
}
