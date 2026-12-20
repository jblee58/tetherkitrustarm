import Foundation
import ServiceManagement

public enum HelperServiceDiagnostic: Equatable, Sendable {
    case checking
    case ready(HelperVersionPayload)
    case requiresApproval
    case notRegistered
    case notFound
    case wrongBundleLocation(String)
    case ipcTimedOutOrFailed(smStatus: String, reason: String)

    public var isReady: Bool {
        if case .ready = self { return true }
        return false
    }

    public var title: String {
        switch self {
        case .checking:
            return "Vérification rapide de l'assistant privilégié (timeout 3s)…"
        case .ready:
            return "Assistant Rust privilégié actif"
        case .requiresApproval:
            return "Autorisation requise dans Réglages Système"
        case .notRegistered:
            return "Assistant privilégié non enregistré"
        case .notFound:
            return "Plist du démon introuvable dans le bundle"
        case .wrongBundleLocation:
            return "Déplacez TetherKitRustARM dans Applications"
        case .ipcTimedOutOrFailed:
            return "L'assistant privilégié ne répond pas (timeout 3s)"
        }
    }

    public var detail: String {
        switch self {
        case .checking:
            return "Interrogation du statut SMAppService et test IPC Mach…"
        case .ready(let v):
            return "Version \(v.version) · \(v.arch) · root=\(v.isRoot ? "oui" : "non")"
        case .requiresApproval:
            return "macOS bloque le démon tant qu'il n'est pas autorisé dans Réglages Système › Général › Ouverture et extensions."
        case .notRegistered:
            return "Le démon Rust (`\(HelperConstants.machServiceName)`) n'est pas encore enregistré auprès de launchd."
        case .notFound:
            return "Fichier `Contents/Library/LaunchDaemons/\(HelperConstants.daemonPlistName)` manquant ou invalide."
        case .wrongBundleLocation(let path):
            return "macOS interdit SMAppService depuis ce chemin (\(path)). Copiez l'application dans `/Applications` puis relancez-la."
        case .ipcTimedOutOrFailed(let smStatus, let reason):
            return "SMAppService status: \(smStatus).\nIf you just updated the app, click 'Reinstall / Repair Helper' once so macOS refreshes the daemon signature.\nDetail: \(reason)"
        }
    }
}

public enum HelperInstaller {
    public static var service: SMAppService {
        SMAppService.daemon(plistName: HelperConstants.daemonPlistName)
    }

    public static var status: SMAppService.Status {
        service.status
    }

    public static func statusLabel(_ st: SMAppService.Status = status) -> String {
        switch st {
        case .notRegistered: return "notRegistered"
        case .enabled: return "enabled"
        case .requiresApproval: return "requiresApproval"
        case .notFound: return "notFound"
        @unknown default: return "unknown(\(st.rawValue))"
        }
    }

    public static var bundleLocationProblem: String? {
        let path = Bundle.main.bundleURL.resolvingSymlinksInPath().path
        if path.hasPrefix("/Volumes/") || path.contains("/AppTranslocation/") {
            return path
        }
        return nil
    }

    public static func register() throws {
        if let badPath = bundleLocationProblem {
            throw NSError(domain: "TetherKitRustARM", code: 1, userInfo: [
                NSLocalizedDescriptionKey: "Déplacez l'application vers /Applications (chemin actuel : \(badPath)).",
            ])
        }
        do {
            try service.register()
        } catch {
            let current = service.status
            if current == .requiresApproval || current == .enabled {
                return
            }
            throw error
        }
    }

    public static func repairAndReregister() async throws {
        if let badPath = bundleLocationProblem {
            throw NSError(domain: "TetherKitRustARM", code: 1, userInfo: [
                NSLocalizedDescriptionKey: "Move the app to /Applications first (current path: \(badPath)).",
            ])
        }
        try? await service.unregister()
        for _ in 0..<20 where service.status == .enabled {
            try? await Task.sleep(for: .milliseconds(250))
        }
        var lastError: Error?
        for attempt in 0..<8 {
            if attempt > 0 {
                try? await Task.sleep(for: .milliseconds(400 * attempt))
            }
            do {
                try register()
                return
            } catch {
                lastError = error
            }
        }
        if let lastError {
            throw lastError
        }
    }

    public static func openApprovalSettings() {
        SMAppService.openSystemSettingsLoginItems()
    }
}
