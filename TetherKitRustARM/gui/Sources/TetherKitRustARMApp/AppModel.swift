import AppKit
import Foundation
import Observation
import ServiceManagement
import SwiftUI
import TetherKitRustIPC

@Observable
@MainActor
final class AppModel {
    private static let languageDefaultsKey = "TetherKitRustLanguage"
    private static let autoUpdateCheckDefaultsKey = "TetherKitRustAutoUpdateCheck"
    private static let maxLogs = 250

    var language: AppLanguage = {
        if let saved = UserDefaults.standard.string(forKey: AppModel.languageDefaultsKey),
           let parsed = AppLanguage(rawValue: saved) {
            return parsed
        }
        return .french
    }() {
        didSet {
            UserDefaults.standard.set(language.rawValue, forKey: Self.languageDefaultsKey)
        }
    }

    var autoCheckUpdates: Bool = UserDefaults.standard.bool(forKey: AppModel.autoUpdateCheckDefaultsKey) {
        didSet {
            UserDefaults.standard.set(autoCheckUpdates, forKey: Self.autoUpdateCheckDefaultsKey)
        }
    }

    // MARK: - Explicit Non-Blocking State Machine
    private(set) var bootState: BootState = .booting
    private(set) var helperDiagnostic: HelperServiceDiagnostic = .checking
    private(set) var lastProbeElapsedMs: Int?
    private(set) var rustSnapshot: CoreSnapshot?
    private(set) var activeSessions: [SessionSnapshot] = []
    private(set) var selectedDeviceId: String?
    private(set) var busyDeviceIds: Set<String> = []
    private(set) var isBusy: Bool = false
    private(set) var isRefreshing: Bool = false

    // MARK: - Timestamped Logs
    private(set) var logs: [LogEntry] = []

    // MARK: - User Controls & Sheets
    var setDefaultRoute: Bool = true
    var requestedMtu: UInt32 = 1500
    var statusBanner: String?
    var showingCredits: Bool = false
    var showingLogs: Bool = false
    var showingPlexo: Bool = false
    var showingPatchNotes: Bool = false

    // MARK: - Isolated Lazy Plexo State
    private(set) var plexoStatus: PlexoStatusSnapshot?
    private(set) var plexoAlert: String?
    private(set) var plexoProbeResult: PlexoUrlProbeResult?
    private(set) var plexoIsBusy: Bool = false
    private var plexoPollingTask: Task<Void, Never>?

    // MARK: - GitHub Releases & Patch Notes
    private(set) var updateState: UpdateCheckState = .idle
    private(set) var latestRelease: GitHubReleaseInfo?
    let embeddedChangelog: String = RustCoreBridge.embeddedChangelog()

    private var pollingTask: Task<Void, Never>?
    private var didStart = false

    var coreVersion: String { RustCoreBridge.version }
    var appSemver: String { RustCoreBridge.semver }

    var unifiedDevices: [DetectedDevice] {
        rustSnapshot?.unifiedDevices ?? []
    }

    var selectedDevice: DetectedDevice? {
        if let id = selectedDeviceId, let found = unifiedDevices.first(where: { $0.id == id }) {
            return found
        }
        return unifiedDevices.first
    }

    var heroDeviceType: DeviceType {
        selectedDevice?.deviceType ?? .android
    }

    var isSelectedDeviceConnected: Bool {
        guard let dev = selectedDevice else { return !activeSessions.isEmpty }
        if dev.isConnected { return true }
        return session(forDeviceId: dev.id) != nil
    }

    func tr(_ key: TrKey) -> String {
        L10n.t(key, lang: language)
    }

    // MARK: - Logging

    func log(_ level: LogLevel, _ source: String, _ message: String) {
        logs.append(LogEntry(level: level, source: source, message: message))
        if logs.count > Self.maxLogs {
            logs.removeFirst(logs.count - Self.maxLogs)
        }
    }

    func clearLogs() {
        logs.removeAll()
        log(.info, "app", "Journal effacé.")
    }

    func logsAsText() -> String {
        logs.map { "[\($0.formattedTime)] [\($0.level.rawValue)] [\($0.source)] \($0.message)" }
            .joined(separator: "\n")
    }

    // MARK: - Non-Blocking Boot Sequence

    func start() {
        guard !didStart else { return }
        didStart = true
        bootState = .booting
        log(.info, "boot", "Lancement TetherKitRustARM v\(appSemver) (\(coreVersion)) — UI immédiate sans blocage.")
        log(.info, "plexo", "Module Plexo maintenu en veille (chargement paresseux).")

        // Passive read that never initializes plexo_core
        if let passivePlexo = try? RustCoreBridge.plexoStatus() {
            plexoStatus = passivePlexo
        }

        Task { [weak self] in
            guard let self else { return }
            self.bootState = .detectingDevice
            self.log(.info, "boot", "État -> DetectingDevice (timeouts 3s max).")

            async let snapTask: Void = self.refreshRustSnapshot(logOnEmpty: true)
            async let helperTask: Void = self.checkHelperHealth()
            _ = await (snapTask, helperTask)

            if self.helperDiagnostic.isReady {
                await self.refreshSessions()
            }
            self.reconcileBootState()

            if self.autoCheckUpdates {
                Task { await self.checkForUpdates(manual: false) }
            }
        }

        startPolling()
    }

    func retry() {
        log(.info, "boot", "Relance manuelle (Retry) demandée.")
        statusBanner = nil
        bootState = .detectingDevice
        refreshAll()
    }

    func startPolling() {
        guard pollingTask == nil else { return }
        pollingTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(3))
                guard let self else { return }
                if self.isRefreshing { continue }
                await self.refreshRustSnapshot(logOnEmpty: false)
                if self.helperDiagnostic.isReady {
                    await self.refreshSessions()
                }
                self.reconcileBootState()
            }
        }
    }

    func refreshAll() {
        guard !isRefreshing else { return }
        Task { [weak self] in
            guard let self else { return }
            if self.bootState.isSearching == false && self.rustSnapshot == nil {
                self.bootState = .detectingDevice
            }
            async let snapTask: Void = self.refreshRustSnapshot(logOnEmpty: false)
            async let helperTask: Void = self.checkHelperHealth()
            _ = await (snapTask, helperTask)
            if self.helperDiagnostic.isReady {
                await self.refreshSessions()
            }
            self.reconcileBootState()
        }
    }

    private func reconcileBootState() {
        guard let snap = rustSnapshot else {
            bootState = .error("Impossible d'obtenir l'état du cœur Rust (tether-core).")
            return
        }
        if case .error = snap.bootState {
            bootState = snap.bootState
            return
        }
        if !snap.providerWarnings.isEmpty && snap.unifiedDevices.isEmpty {
            bootState = .degraded(snap.providerWarnings.joined(separator: " | "))
            return
        }
        if !snap.environment.sysctlIssues.isEmpty && snap.unifiedDevices.isEmpty {
            bootState = .degraded(snap.environment.sysctlIssues.joined(separator: " | "))
            return
        }
        // App is fully ready even when no phone is plugged in!
        bootState = .ready
    }

    func refreshRustSnapshot(logOnEmpty: Bool) async {
        guard !isRefreshing else { return }
        isRefreshing = true
        defer { isRefreshing = false }

        do {
            let snap = try await Task.detached(priority: .userInitiated) {
                try RustCoreBridge.fetchSnapshot()
            }.value
            let prevCount = rustSnapshot?.unifiedDevices.count ?? 0
            rustSnapshot = snap
            if selectedDeviceId == nil || !snap.unifiedDevices.contains(where: { $0.id == selectedDeviceId }) {
                selectedDeviceId = snap.unifiedDevices.first?.id
            }
            if snap.unifiedDevices.count != prevCount {
                if snap.unifiedDevices.isEmpty {
                    log(.info, "usb", "Aucun appareil Android ou iPhone détecté (état prêt / en attente).")
                } else {
                    let names = snap.unifiedDevices.map { "\($0.displayName) [\($0.deviceType.displayLabel)]" }.joined(separator: ", ")
                    log(.ok, "usb", "Appareil(s) détecté(s) : \(names)")
                }
            } else if logOnEmpty && snap.unifiedDevices.isEmpty {
                log(.info, "usb", "Scan initial terminé : aucun téléphone branché (prêt).")
            }
            for warn in snap.providerWarnings {
                log(.warning, "provider", warn)
            }
        } catch {
            log(.error, "core", "Erreur snapshot Rust : \(error.localizedDescription)")
            bootState = .error(error.localizedDescription)
        }
    }

    func refreshSessions() async {
        do {
            let list = try await HelperXPCClient.sessionsStatus()
            activeSessions = list
        } catch {
            log(.warning, "xpc", "Polling sessions échoué : \(error.localizedDescription)")
        }
    }

    func selectDevice(_ id: String) {
        selectedDeviceId = id
    }

    func session(forDeviceId id: String) -> SessionSnapshot? {
        activeSessions.first(where: { $0.stableId == id })
    }

    func session(for device: UsbDeviceSummary) -> SessionSnapshot? {
        session(forDeviceId: device.stableId)
    }

    // MARK: - Helper Daemon (Non-Blocking)

    func checkHelperHealth() async {
        let clock = ContinuousClock()
        let start = clock.now
        helperDiagnostic = .checking

        if let badPath = HelperInstaller.bundleLocationProblem {
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .wrongBundleLocation(badPath)
            log(.warning, "helper", "Bundle hors /Applications : \(badPath)")
            return
        }

        let smStatus = HelperInstaller.status
        switch smStatus {
        case .notRegistered:
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .notRegistered
            log(.warning, "helper", "Assistant privilégié non enregistré (optionnel pour iPhone USB).")
            return
        case .requiresApproval:
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .requiresApproval
            log(.warning, "helper", "Autorisation requise dans Réglages Système.")
            return
        case .notFound:
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .notFound
            log(.warning, "helper", "Plist du démon introuvable (mode dégradé sans RNDIS).")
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
                    reason: "Cliquez sur Réinstaller / Réparer l'assistant."
                )
                log(.warning, "helper", "Version protocole XPC incompatible (\(payload.protocolRevision)).")
            } else {
                helperDiagnostic = .ready(payload)
                log(.ok, "helper", "Assistant Rust actif (\(payload.version), \(lastProbeElapsedMs ?? 0) ms).")
            }
        } catch {
            lastProbeElapsedMs = elapsedMs(since: start, clock: clock)
            helperDiagnostic = .ipcTimedOutOrFailed(
                smStatus: HelperInstaller.statusLabel(smStatus),
                reason: error.localizedDescription
            )
            log(.warning, "helper", "Timeout / échec XPC : \(error.localizedDescription)")
        }
    }

    func registerOrRepairHelper() async {
        isBusy = true
        defer { isBusy = false }
        statusBanner = nil
        log(.info, "helper", "Réenregistrement de l'assistant privilégié…")
        do {
            try await HelperInstaller.repairAndReregister()
            await checkHelperHealth()
            if helperDiagnostic.isReady {
                await refreshSessions()
            }
        } catch {
            statusBanner = error.localizedDescription
            log(.error, "helper", error.localizedDescription)
            await checkHelperHealth()
        }
    }

    func openSystemSettings() {
        HelperInstaller.openApprovalSettings()
    }

    func openNetworkSettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.Network-Settings.extension") {
            NSWorkspace.shared.open(url)
        }
    }

    // MARK: - Device Actions

    func connectDevice(_ device: DetectedDevice) async {
        guard device.deviceType == .android else {
            openNetworkSettings()
            return
        }
        guard helperDiagnostic.isReady else {
            statusBanner = "Activez ou réparez l'assistant privilégié pour le partage Android RNDIS."
            log(.warning, "connect", "Connexion RNDIS refusée : assistant privilégié inactif.")
            return
        }
        busyDeviceIds.insert(device.id)
        statusBanner = nil
        defer { busyDeviceIds.remove(device.id) }
        log(.info, "connect", "Démarrage session RNDIS pour \(device.displayName)…")

        do {
            let snap = try await HelperXPCClient.startSession(
                stableId: device.id,
                mtu: requestedMtu,
                setDefaultRoute: setDefaultRoute
            )
            activeSessions.removeAll { $0.stableId == snap.stableId }
            activeSessions.append(snap)
            log(.ok, "connect", "\(device.displayName) connecté sur \(snap.interface) (IP \(snap.network.address)).")
        } catch {
            statusBanner = error.localizedDescription
            log(.error, "connect", error.localizedDescription)
        }
    }

    func disconnectDevice(_ device: DetectedDevice) async {
        busyDeviceIds.insert(device.id)
        statusBanner = nil
        defer { busyDeviceIds.remove(device.id) }
        log(.info, "connect", "Déconnexion de \(device.displayName)…")

        do {
            _ = try await HelperXPCClient.stopSession(stableId: device.id)
            activeSessions.removeAll { $0.stableId == device.id }
            log(.ok, "connect", "\(device.displayName) déconnecté.")
        } catch {
            statusBanner = error.localizedDescription
            log(.error, "connect", error.localizedDescription)
        }
    }

    func enableAdbTethering(serial: String) async {
        isBusy = true
        defer { isBusy = false }
        log(.info, "adb", "Activation partage USB (RNDIS) via ADB sur \(serial)…")
        do {
            let res = try await Task.detached(priority: .userInitiated) {
                try RustCoreBridge.enableAdbTethering(serial: serial)
            }.value
            statusBanner = res.ok
                ? "Partage USB (RNDIS) activé sur \(serial)."
                : "Erreur ADB : \(res.message)"
            log(res.ok ? .ok : .error, "adb", res.ok ? "RNDIS activé sur \(serial)" : res.message)
            try? await Task.sleep(for: .milliseconds(900))
            await refreshRustSnapshot(logOnEmpty: false)
        } catch {
            statusBanner = error.localizedDescription
            log(.error, "adb", error.localizedDescription)
        }
    }

    // MARK: - Isolated Lazy Plexo Module

    func openPlexoAndLazyInit() {
        showingPlexo = true
        Task { await refreshPlexoInterfaces() }
    }

    func refreshPlexoInterfaces() async {
        plexoIsBusy = true
        plexoAlert = nil
        defer { plexoIsBusy = false }
        do {
            let snap = try await Task.detached(priority: .userInitiated) {
                try RustCoreBridge.plexoInitAndScan()
            }.value
            plexoStatus = snap
            log(.ok, "plexo", "Module Plexo initialisé à la demande (\(snap.interfaces.count) interface(s) IPv4).")
            startPlexoPollingIfNeeded()
        } catch {
            plexoAlert = error.localizedDescription
            log(.error, "plexo", error.localizedDescription)
        }
    }

    func probePlexoUrl(_ url: String) async {
        plexoIsBusy = true
        plexoAlert = nil
        plexoProbeResult = nil
        defer { plexoIsBusy = false }
        do {
            let probe = try await Task.detached(priority: .userInitiated) {
                try RustCoreBridge.plexoProbeUrl(url)
            }.value
            plexoProbeResult = probe
            log(.ok, "plexo", "Sonde URL OK (\(probe.statusCode), ranges=\(probe.supportsRanges)).")
        } catch {
            plexoAlert = error.localizedDescription
            log(.error, "plexo", "Sonde URL échouée : \(error.localizedDescription)")
        }
    }

    func startPlexoDownload(_ request: PlexoDownloadRequest) async {
        plexoIsBusy = true
        plexoAlert = nil
        defer { plexoIsBusy = false }
        do {
            let job = try await Task.detached(priority: .userInitiated) {
                try RustCoreBridge.plexoStartDownload(request)
            }.value
            if let cur = plexoStatus {
                plexoStatus = PlexoStatusSnapshot(
                    initialized: true,
                    version: cur.version,
                    curlAvailable: cur.curlAvailable,
                    interfaces: cur.interfaces,
                    activeJob: job,
                    lastError: nil
                )
            }
            log(.info, "plexo", "Téléchargement multi-interfaces lancé (\(request.interfaces.joined(separator: "+"))).")
            startPlexoPollingIfNeeded()
        } catch {
            plexoAlert = error.localizedDescription
            log(.error, "plexo", error.localizedDescription)
        }
    }

    func cancelPlexoDownload() async {
        do {
            _ = try await Task.detached { try RustCoreBridge.plexoCancel() }.value
            log(.info, "plexo", "Annulation du téléchargement demandée.")
            let snap = try? await Task.detached(priority: .utility, operation: {
                try RustCoreBridge.plexoStatus()
            }).value
            if let snap {
                plexoStatus = snap
            }
        } catch {
            plexoAlert = error.localizedDescription
        }
    }

    func resetPlexoUsage() async {
        do {
            _ = try await Task.detached { try RustCoreBridge.plexoResetUsage() }.value
            log(.ok, "plexo", "Quotas quotidiens Plexo réinitialisés.")
            await refreshPlexoInterfaces()
        } catch {
            plexoAlert = error.localizedDescription
        }
    }

    private func startPlexoPollingIfNeeded() {
        guard plexoPollingTask == nil else { return }
        plexoPollingTask = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(700))
                guard let self, self.showingPlexo else {
                    self?.plexoPollingTask = nil
                    return
                }
                let snap = try? await Task.detached(priority: .utility, operation: {
                    try RustCoreBridge.plexoStatus()
                }).value
                if let snap {
                    self.plexoStatus = PlexoStatusSnapshot(
                        initialized: snap.initialized,
                        version: snap.version,
                        curlAvailable: snap.curlAvailable,
                        interfaces: self.plexoStatus?.interfaces ?? snap.interfaces,
                        activeJob: snap.activeJob,
                        lastError: snap.lastError
                    )
                }
            }
        }
    }

    // MARK: - GitHub Releases Update Check & Patch Notes

    func checkForUpdates(manual: Bool) async {
        updateState = .checking
        if manual {
            log(.info, "update", "Vérification GitHub Releases (timeout 4s)…")
        }
        let result = await UpdateChecker.checkLatest(currentVersion: appSemver, timeoutSeconds: 4.0)
        updateState = result
        switch result {
        case .updateAvailable(let info):
            latestRelease = info
            log(.ok, "update", "Nouvelle version disponible : \(info.tagName)")
        case .upToDate(let current, let latest):
            log(.ok, "update", "À jour (locale v\(current), GitHub \(latest ?? current)).")
        case .noReleasePublished:
            log(.info, "update", "Aucune Release GitHub publiée pour l'instant (fallback CHANGELOG local).")
        case .failed(let msg):
            log(.warning, "update", "Check mise à jour échoué : \(msg)")
        case .idle, .checking:
            break
        }
    }

    func openReleasePage() {
        let target = latestRelease?.htmlURL ?? UpdateChecker.releasesPageURL
        NSWorkspace.shared.open(target)
    }

    // MARK: - Formatting

    func formatRate(_ bps: Double) -> String {
        let bytesPerSec = max(0, bps / 8.0)
        let byteStr: String
        if bytesPerSec >= 1_000_000_000 {
            byteStr = String(format: "%.1f Go/s", bytesPerSec / 1_000_000_000)
        } else if bytesPerSec >= 1_000_000 {
            byteStr = String(format: "%.1f Mo/s", bytesPerSec / 1_000_000)
        } else if bytesPerSec >= 1_000 {
            byteStr = String(format: "%.1f Ko/s", bytesPerSec / 1_000)
        } else {
            byteStr = String(format: "%.0f o/s", bytesPerSec)
        }
        return byteStr
    }

    func formatBytes(_ bytes: UInt64) -> String {
        if bytes >= 1_000_000_000 {
            return String(format: "%.2f Go", Double(bytes) / 1_000_000_000.0)
        } else if bytes >= 1_000_000 {
            return String(format: "%.1f Mo", Double(bytes) / 1_000_000.0)
        } else if bytes >= 1_000 {
            return String(format: "%.0f Ko", Double(bytes) / 1_000.0)
        }
        return "\(bytes) o"
    }

    private func elapsedMs(since start: ContinuousClock.Instant, clock: ContinuousClock) -> Int {
        let d = clock.now - start
        return Int(d.components.seconds * 1000) + Int(d.components.attoseconds / 1_000_000_000_000_000)
    }
}
