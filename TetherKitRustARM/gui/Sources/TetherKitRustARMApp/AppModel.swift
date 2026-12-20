import Foundation
import Observation
import ServiceManagement
import SwiftUI
import TetherKitRustIPC

@Observable
@MainActor
final class AppModel {
    private static let languageDefaultsKey = "TetherKitRustLanguage"

    var language: AppLanguage = {
        if let saved = UserDefaults.standard.string(forKey: AppModel.languageDefaultsKey),
           let parsed = AppLanguage(rawValue: saved) {
            return parsed
        }
        return .english
    }() {
        didSet {
            UserDefaults.standard.set(language.rawValue, forKey: Self.languageDefaultsKey)
        }
    }

    private(set) var helperDiagnostic: HelperServiceDiagnostic = .checking
    private(set) var lastProbeElapsedMs: Int?
    private(set) var rustSnapshot: CoreSnapshot?
    private(set) var rustProbeError: String?
    private(set) var activeSessions: [SessionSnapshot] = []
    private(set) var busyDeviceIds: Set<String> = []
    private(set) var isBusy: Bool = false
    var setDefaultRoute: Bool = true
    var requestedMtu: UInt32 = 1500
    var statusBanner: String?
    var showingCredits: Bool = false

    private var pollingTask: Task<Void, Never>?

    var coreVersion: String { RustCoreBridge.version }

    func tr(_ key: TrKey) -> String {
        L10n.t(key, lang: language)
    }

    func start() {
        refreshAll()
        startPolling()
    }

    func startPolling() {
        guard pollingTask == nil else { return }
        pollingTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(1))
                guard let self else { return }
                await self.refreshRustSnapshot()
                if self.helperDiagnostic.isReady {
                    await self.refreshSessions()
                }
            }
        }
    }

    func refreshAll() {
        Task { [weak self] in
            guard let self else { return }
            await self.refreshRustSnapshot()
            await self.checkHelperHealth()
            if self.helperDiagnostic.isReady {
                await self.refreshSessions()
            }
        }
    }

    func refreshRustSnapshot() async {
        do {
            let snap = try await Task.detached(priority: .userInitiated) {
                try RustCoreBridge.fetchSnapshot()
            }.value
            self.rustSnapshot = snap
            self.rustProbeError = nil
        } catch {
            self.rustProbeError = error.localizedDescription
        }
    }

    func refreshSessions() async {
        do {
            let list = try await HelperXPCClient.sessionsStatus()
            self.activeSessions = list
        } catch {
            // Keep existing sessions or clear on unreachable if needed
        }
    }

    func session(for device: UsbDeviceSummary) -> SessionSnapshot? {
        activeSessions.first(where: { $0.stableId == device.stableId })
    }

    func checkHelperHealth() async {
        let clock = ContinuousClock()
        let start = clock.now
        helperDiagnostic = .checking

        if let badPath = HelperInstaller.bundleLocationProblem {
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .wrongBundleLocation(badPath)
            return
        }

        let smStatus = HelperInstaller.status
        switch smStatus {
        case .notRegistered:
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .notRegistered
            return
        case .requiresApproval:
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .requiresApproval
            return
        case .notFound:
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .notFound
            return
        case .enabled:
            break
        @unknown default:
            break
        }

        do {
            let payload = try await HelperXPCClient.probeVersion(timeoutMs: HelperConstants.xpcTimeoutMs)
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            if payload.protocolRevision != HelperConstants.protocolRevision {
                helperDiagnostic = .ipcTimedOutOrFailed(
                    smStatus: "protocol mismatch (\(payload.protocolRevision) != \(HelperConstants.protocolRevision))",
                    reason: "Click Reinstall / Repair Helper to restart the updated Rust daemon."
                )
            } else {
                helperDiagnostic = .ready(payload)
            }
        } catch {
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .ipcTimedOutOrFailed(
                smStatus: HelperInstaller.statusLabel(smStatus),
                reason: error.localizedDescription
            )
        }
    }

    func connectDevice(_ device: UsbDeviceSummary) async {
        busyDeviceIds.insert(device.stableId)
        statusBanner = nil
        defer { busyDeviceIds.remove(device.stableId) }

        do {
            let snap = try await HelperXPCClient.startSession(
                stableId: device.stableId,
                mtu: requestedMtu,
                setDefaultRoute: setDefaultRoute
            )
            activeSessions.removeAll { $0.stableId == snap.stableId }
            activeSessions.append(snap)
        } catch {
            statusBanner = error.localizedDescription
        }
    }

    func disconnectDevice(_ device: UsbDeviceSummary) async {
        busyDeviceIds.insert(device.stableId)
        statusBanner = nil
        defer { busyDeviceIds.remove(device.stableId) }

        do {
            _ = try await HelperXPCClient.stopSession(stableId: device.stableId)
            activeSessions.removeAll { $0.stableId == device.stableId }
        } catch {
            statusBanner = error.localizedDescription
        }
    }

    func registerOrRepairHelper() async {
        isBusy = true
        defer { isBusy = false }
        statusBanner = nil
        do {
            try await HelperInstaller.repairAndReregister()
            await checkHelperHealth()
            if helperDiagnostic.isReady {
                await refreshSessions()
            }
        } catch {
            statusBanner = error.localizedDescription
            await checkHelperHealth()
        }
    }

    func openSystemSettings() {
        HelperInstaller.openApprovalSettings()
    }

    func enableAdbTethering(serial: String) async {
        isBusy = true
        defer { isBusy = false }
        do {
            let res = try await Task.detached(priority: .userInitiated) {
                try RustCoreBridge.enableAdbTethering(serial: serial)
            }.value
            statusBanner = res.ok
                ? "USB tethering (RNDIS) enabled on \(serial)."
                : "ADB error: \(res.message)"
            try? await Task.sleep(for: .milliseconds(900))
            await refreshRustSnapshot()
        } catch {
            statusBanner = error.localizedDescription
        }
    }

    func formatRate(_ bps: Double) -> String {
        let bytesPerSec = max(0, bps / 8.0)
        let isFr = (language == .french)
        let byteStr: String
        if bytesPerSec >= 1_000_000_000 {
            byteStr = String(format: "%.1f %@", bytesPerSec / 1_000_000_000, isFr ? "Go/s" : "GB/s")
        } else if bytesPerSec >= 1_000_000 {
            byteStr = String(format: "%.1f %@", bytesPerSec / 1_000_000, isFr ? "Mo/s" : "MB/s")
        } else if bytesPerSec >= 1_000 {
            byteStr = String(format: "%.1f %@", bytesPerSec / 1_000, isFr ? "Ko/s" : "KB/s")
        } else {
            byteStr = String(format: "%.0f %@", bytesPerSec, isFr ? "o/s" : "B/s")
        }

        let bitStr: String
        if bps >= 1_000_000_000 {
            bitStr = String(format: "%.1f Gbps", bps / 1_000_000_000)
        } else if bps >= 1_000_000 {
            bitStr = String(format: "%.1f Mbps", bps / 1_000_000)
        } else if bps >= 1_000 {
            bitStr = String(format: "%.1f Kbps", bps / 1_000)
        } else {
            bitStr = String(format: "%.0f bps", max(0, bps))
        }
        return "\(byteStr) (\(bitStr))"
    }

    private func elapsedMs(since start: ContinuousClock.Instant, clock: ContinuousClock) -> Int {
        let d = clock.now - start
        return Int(d.components.seconds * 1000) + Int(d.components.attoseconds / 1_000_000_000_000_000)
    }
}
