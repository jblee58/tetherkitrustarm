import CTetherCore
import Foundation

public enum RustCoreBridge {
    public static var version: String {
        guard let ptr = tether_core_version() else { return "unknown" }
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
        guard let data = json.data(using: .utf8) else {
            throw NSError(domain: "TetherKitRustARM", code: 3, userInfo: [
                NSLocalizedDescriptionKey: "Invalid UTF-8 from tether-core",
            ])
        }
        return try JSONDecoder().decode(CoreSnapshot.self, from: data)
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
        let data = Data(json.utf8)
        return try JSONDecoder().decode(ActionResult.self, from: data)
    }
}
