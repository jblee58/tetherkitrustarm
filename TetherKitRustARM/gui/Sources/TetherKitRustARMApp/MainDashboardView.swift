import SwiftUI
import TetherKitRustIPC

struct MainDashboardView: View {
    @Bindable var model: AppModel
    @State private var pulseActive = false

    var body: some View {
        ZStack {
            backgroundLayer
            VStack(spacing: 0) {
                HStack(alignment: .top, spacing: 20) {
                    leftHeroColumn
                        .frame(minWidth: 340, idealWidth: 400, maxWidth: 440)
                    rightControlsColumn
                        .frame(maxWidth: .infinity)
                }
                .padding(20)
                .frame(maxWidth: .infinity, maxHeight: .infinity)

                Divider().opacity(0.18)
                OfficialCreditsBar(model: model)
            }
        }
        .preferredColorScheme(.dark)
        .onAppear {
            withAnimation(.easeInOut(duration: 1.8).repeatForever(autoreverses: true)) {
                pulseActive = true
            }
        }
    }

    // MARK: - Ambient Liquid Glass Background

    private var backgroundLayer: some View {
        ZStack {
            LiquidTheme.obsidian.ignoresSafeArea()
            RadialGradient(
                colors: [heroGlowColor.opacity(0.22), Color.clear],
                center: .leading,
                startRadius: 20,
                endRadius: 520
            )
            .ignoresSafeArea()
            RadialGradient(
                colors: [LiquidTheme.copper.opacity(0.10), Color.clear],
                center: .bottomTrailing,
                startRadius: 40,
                endRadius: 480
            )
            .ignoresSafeArea()
        }
    }

    private var heroGlowColor: Color {
        if model.isSelectedDeviceConnected { return LiquidTheme.cyan }
        switch model.bootState {
        case .booting, .detectingDevice: return LiquidTheme.cyan.opacity(0.7)
        case .degraded, .error: return LiquidTheme.copper
        case .ready: return Color.white.opacity(0.45)
        }
    }

    // MARK: - Left Column: Hero 3D Visual

    private var leftHeroColumn: some View {
        VStack(spacing: 14) {
            // App Branding Header with new Liquid Glass Logo
            HStack(spacing: 12) {
                if let logo = AppAssets.loadImage(named: "app_logo_icon.png") {
                    Image(nsImage: logo)
                        .resizable()
                        .interpolation(.high)
                        .aspectRatio(contentMode: .fit)
                        .frame(width: 42, height: 42)
                        .shadow(color: LiquidTheme.cyan.opacity(0.28), radius: 10)
                } else {
                    Image(systemName: "link.circle.fill")
                        .font(.system(size: 32))
                        .foregroundStyle(LiquidTheme.cyan)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text("TetherKitRustARM")
                        .font(.system(.title3, design: .rounded).weight(.bold))
                        .foregroundStyle(.white)
                    HStack(spacing: 6) {
                        Text("v\(model.appSemver)")
                        Text("•")
                        Text("ARM64")
                        Text("•")
                        Text("macOS 26+")
                    }
                    .font(.caption2.monospaced().weight(.medium))
                    .foregroundStyle(LiquidTheme.cyan.opacity(0.88))
                }
                Spacer()
            }

            // Hero Smartphone Stage
            ZStack {
                RoundedRectangle(cornerRadius: 24, style: .continuous)
                    .fill(LiquidTheme.obsidian)

                Circle()
                    .fill(
                        RadialGradient(
                            colors: [
                                heroGlowColor.opacity(model.isSelectedDeviceConnected ? 0.34 : (model.bootState.isSearching ? (pulseActive ? 0.28 : 0.10) : 0.10)),
                                Color.clear,
                            ],
                            center: .center,
                            startRadius: 10,
                            endRadius: 165
                        )
                    )
                    .scaleEffect(model.bootState.isSearching ? (pulseActive ? 1.08 : 0.94) : 1.0)
                    .animation(.easeInOut(duration: 1.6), value: pulseActive)

                let assetName = model.heroDeviceType == .iphone ? "phone_iphone.png" : "phone_android.png"
                if let phoneImg = AppAssets.loadImage(named: assetName) {
                    Image(nsImage: phoneImg)
                        .resizable()
                        .interpolation(.high)
                        .aspectRatio(contentMode: .fit)
                        .padding(14)
                        .scaleEffect(model.isSelectedDeviceConnected ? 1.03 : 0.99)
                        .shadow(color: heroGlowColor.opacity(model.isSelectedDeviceConnected ? 0.45 : 0.12), radius: 22)
                        .animation(.spring(response: 0.45, dampingFraction: 0.8), value: model.heroDeviceType)
                        .animation(.easeInOut(duration: 0.35), value: model.isSelectedDeviceConnected)
                } else {
                    Image(systemName: model.heroDeviceType == .iphone ? "iphone" : "candybarphone")
                        .font(.system(size: 88, weight: .ultraLight))
                        .foregroundStyle(heroGlowColor.opacity(0.75))
                }

                // Floating Status Pill (Top-Left)
                VStack {
                    HStack {
                        statusHaloBadge
                        Spacer()
                        if let dev = model.selectedDevice {
                            Text(dev.deviceType.displayLabel)
                                .font(.caption2.weight(.semibold))
                                .padding(.horizontal, 10)
                                .padding(.vertical, 4)
                                .background(Color.black.opacity(0.55), in: Capsule())
                                .overlay(Capsule().strokeBorder(Color.white.opacity(0.18), lineWidth: 1))
                        }
                    }
                    Spacer()
                    // Bottom Live Throughput or Waiting Label
                    if let dev = model.selectedDevice, let sess = model.session(forDeviceId: dev.id) {
                        HStack(spacing: 14) {
                            Label(model.formatRate(sess.rxBps), systemImage: "arrow.down")
                                .foregroundStyle(LiquidTheme.cyan)
                            Label(model.formatRate(sess.txBps), systemImage: "arrow.up")
                                .foregroundStyle(LiquidTheme.copper)
                        }
                        .font(.caption.monospacedDigit().weight(.semibold))
                        .padding(.horizontal, 14)
                        .padding(.vertical, 7)
                        .background(Color.black.opacity(0.65), in: Capsule())
                        .overlay(Capsule().strokeBorder(LiquidTheme.cyan.opacity(0.35), lineWidth: 1))
                    } else if let dev = model.selectedDevice {
                        Text(dev.displayName)
                            .font(.callout.weight(.semibold))
                            .foregroundStyle(.white)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 6)
                            .background(Color.black.opacity(0.55), in: Capsule())
                            .overlay(Capsule().strokeBorder(Color.white.opacity(0.14), lineWidth: 1))
                    } else {
                        Text("En attente d'un appareil Android ou iPhone")
                            .font(.caption.weight(.medium))
                            .foregroundStyle(.secondary)
                            .padding(.horizontal, 14)
                            .padding(.vertical, 6)
                            .background(Color.black.opacity(0.5), in: Capsule())
                    }
                }
                .padding(14)
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .clipShape(RoundedRectangle(cornerRadius: 24, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 24, style: .continuous)
                    .strokeBorder(
                        LinearGradient(
                            colors: [
                                heroGlowColor.opacity(model.isSelectedDeviceConnected ? 0.65 : 0.25),
                                LiquidTheme.copper.opacity(0.22),
                            ],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        ),
                        lineWidth: 1.2
                    )
            )

            // Multi-device quick selector pills
            if model.unifiedDevices.count > 1 {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 8) {
                        ForEach(model.unifiedDevices) { dev in
                            let selected = model.selectedDevice?.id == dev.id
                            Button {
                                model.selectDevice(dev.id)
                            } label: {
                                Label(dev.displayName, systemImage: dev.deviceType.symbolName)
                                    .font(.caption.weight(.medium))
                                    .padding(.horizontal, 10)
                                    .padding(.vertical, 6)
                                    .background(
                                        selected ? LiquidTheme.cyan.opacity(0.22) : Color.white.opacity(0.06),
                                        in: Capsule()
                                    )
                                    .overlay(
                                        Capsule().strokeBorder(
                                            selected ? LiquidTheme.cyan.opacity(0.7) : Color.white.opacity(0.12),
                                            lineWidth: 1
                                        )
                                    )
                            }
                            .buttonStyle(.plain)
                        }
                    }
                }
            }
        }
        .padding(18)
        .liquidCard(cornerRadius: 24, accentBorder: model.isSelectedDeviceConnected ? LiquidTheme.cyan : nil)
    }

    private var statusHaloBadge: some View {
        let (dotColor, text): (Color, String) = {
            if model.isSelectedDeviceConnected { return (LiquidTheme.cyan, "Connecté") }
            switch model.bootState {
            case .booting: return (LiquidTheme.cyan, "Démarrage…")
            case .detectingDevice: return (LiquidTheme.cyan, "Recherche…")
            case .ready: return (.green, "Prêt")
            case .degraded: return (LiquidTheme.copper, "Dégradé")
            case .error: return (.red, "Erreur")
            }
        }()

        return HStack(spacing: 6) {
            Circle()
                .fill(dotColor)
                .frame(width: 8, height: 8)
                .shadow(color: dotColor.opacity(0.8), radius: 4)
            Text(text)
                .font(.caption.weight(.semibold))
                .foregroundStyle(.white)
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 5)
        .background(Color.black.opacity(0.58), in: Capsule())
        .overlay(Capsule().strokeBorder(dotColor.opacity(0.45), lineWidth: 1))
    }

    // MARK: - Right Column: Compact Liquid Glass Controls

    private var rightControlsColumn: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if let banner = model.statusBanner {
                    HStack(spacing: 8) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundStyle(LiquidTheme.copper)
                        Text(banner)
                            .font(.caption)
                            .foregroundStyle(.white)
                        Spacer()
                        Button("OK") { model.statusBanner = nil }
                            .buttonStyle(.plain)
                            .font(.caption.weight(.semibold))
                    }
                    .padding(10)
                    .liquidCard(cornerRadius: 12, accentBorder: LiquidTheme.copper)
                }

                connectionAndDeviceCard
                helperStatusCard
                plexoCard
                updatesAndPatchNotesCard
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var connectionAndDeviceCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label("État & Appareils", systemImage: "cable.connector")
                    .font(.headline)
                Spacer()
                Button {
                    model.showingLogs = true
                } label: {
                    Label("Logs (\(model.logs.count))", systemImage: "text.alignleft")
                        .font(.caption.weight(.medium))
                }
                .buttonStyle(.bordered)
                .controlSize(.small)

                Button {
                    model.retry()
                } label: {
                    Label("Retry", systemImage: "arrow.clockwise")
                        .font(.caption.weight(.medium))
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(model.isBusy)
            }

            if let reason = model.bootState.reason {
                Text(reason)
                    .font(.caption)
                    .foregroundStyle(LiquidTheme.copper)
                    .padding(8)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .background(LiquidTheme.copper.opacity(0.12), in: RoundedRectangle(cornerRadius: 10))
            }

            if let dev = model.selectedDevice {
                deviceDetailBlock(for: dev)
            } else {
                VStack(alignment: .leading, spacing: 6) {
                    Text(model.bootState.isSearching
                         ? "Détection non bloquante en cours (timeout 3s max)…"
                         : "Aucun téléphone branché actuellement.")
                        .font(.callout.weight(.medium))
                    Text("Branchez un Android (câble data, partage USB ou ADB) ou un iPhone (Partage de connexion USB natif macOS).")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                .padding(12)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color.white.opacity(0.04), in: RoundedRectangle(cornerRadius: 12))
            }

            HStack {
                Toggle("Route principale Mac", isOn: $model.setDefaultRoute)
                    .toggleStyle(.switch)
                    .controlSize(.small)
                    .font(.caption)
                Spacer()
                if let env = model.rustSnapshot?.environment {
                    Text("feth MTU \(env.fethMaxMtu ?? 0) · BPF \(env.bpfMaxDevices ?? 0)")
                        .font(.caption2.monospaced())
                        .foregroundStyle(.secondary)
                }
            }
        }
        .padding(16)
        .liquidCard(cornerRadius: 18, accentBorder: model.isSelectedDeviceConnected ? LiquidTheme.cyan : nil)
    }

    @ViewBuilder
    private func deviceDetailBlock(for dev: DetectedDevice) -> some View {
        let session = model.session(forDeviceId: dev.id)
        let busy = model.busyDeviceIds.contains(dev.id)

        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Image(systemName: dev.deviceType.symbolName)
                    .font(.title3)
                    .foregroundStyle(model.isSelectedDeviceConnected ? LiquidTheme.cyan : .white)
                VStack(alignment: .leading, spacing: 2) {
                    Text(dev.displayName)
                        .font(.body.weight(.semibold))
                    Text("\(dev.deviceType.displayLabel) • \(dev.transport)")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Spacer()

                if dev.deviceType == .android {
                    if session != nil {
                        Button("Déconnecter") {
                            Task { await model.disconnectDevice(dev) }
                        }
                        .buttonStyle(.bordered)
                        .tint(LiquidTheme.copper)
                        .controlSize(.small)
                        .disabled(busy)
                    } else if dev.isTetheringReady {
                        Button(busy ? "Connexion…" : "Connecter") {
                            Task { await model.connectDevice(dev) }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(LiquidTheme.cyan)
                        .controlSize(.small)
                        .disabled(busy)
                    } else if let serial = dev.adbSerial {
                        Button("Activer via ADB") {
                            Task { await model.enableAdbTethering(serial: serial) }
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(LiquidTheme.copper)
                        .controlSize(.small)
                        .disabled(model.isBusy)
                    }
                } else {
                    Button("Réglages Réseau") {
                        model.openNetworkSettings()
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(LiquidTheme.cyan)
                    .controlSize(.small)
                }
            }

            HStack(spacing: 12) {
                if let iface = session?.interface ?? dev.networkInterface {
                    Label(iface, systemImage: "network")
                }
                if let ip = (session?.network.hasAddress == true ? session?.network.address : nil) ?? dev.ipAddress {
                    Label(ip, systemImage: "globe")
                }
                if let bat = dev.batteryLevel {
                    Label("\(bat)%\(dev.isCharging ? " ⚡" : "")", systemImage: "battery.75percent")
                }
                if let temp = dev.temperatureCelsius {
                    Label(String(format: "%.1f°C", temp), systemImage: "thermometer.medium")
                }
            }
            .font(.caption.monospaced())
            .foregroundStyle(.secondary)

            if dev.deviceType == .iphone {
                Text("L'iPhone utilise l'interface USB native macOS (aucun assistant root requis).")
                    .font(.caption2)
                    .foregroundStyle(LiquidTheme.cyan.opacity(0.85))
            }
        }
        .padding(12)
        .background(Color.white.opacity(0.05), in: RoundedRectangle(cornerRadius: 12))
    }

    private var helperStatusCard: some View {
        HStack(spacing: 12) {
            Image(systemName: model.helperDiagnostic.isReady ? "checkmark.shield.fill" : "shield.lefthalf.filled")
                .font(.title3)
                .foregroundStyle(model.helperDiagnostic.isReady ? .green : LiquidTheme.copper)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(model.helperDiagnostic.isReady ? "Assistant Rust actif" : "Assistant RNDIS (optionnel / non bloquant)")
                        .font(.subheadline.weight(.semibold))
                    if let ms = model.lastProbeElapsedMs {
                        Text("\(ms) ms")
                            .font(.caption2.monospacedDigit())
                            .foregroundStyle(.secondary)
                    }
                }
                Text(model.helperDiagnostic.title)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
            }
            Spacer()
            if !model.helperDiagnostic.isReady {
                Button("Réglages") { model.openSystemSettings() }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                Button("Réparer") { Task { await model.registerOrRepairHelper() } }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
                    .disabled(model.isBusy)
            }
        }
        .padding(14)
        .liquidCard(cornerRadius: 16, accentBorder: model.helperDiagnostic.isReady ? .green : LiquidTheme.copper.opacity(0.7))
    }

    private var plexoCard: some View {
        let isInit = model.plexoStatus?.initialized == true
        let activeJob = model.plexoStatus?.activeJob

        return HStack(spacing: 12) {
            Image(systemName: "square.stack.3d.up.fill")
                .font(.title3)
                .foregroundStyle(isInit ? LiquidTheme.cyan : .secondary)
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 8) {
                    Text("Plexo Multi-Réseau")
                        .font(.subheadline.weight(.semibold))
                    Text(isInit ? "Actif (isolé)" : "En veille (lazy)")
                        .font(.caption2.weight(.semibold))
                        .padding(.horizontal, 7)
                        .padding(.vertical, 2)
                        .background((isInit ? LiquidTheme.cyan : Color.white).opacity(0.14), in: Capsule())
                        .foregroundStyle(isInit ? LiquidTheme.cyan : .secondary)
                }
                if let job = activeJob, job.state == "downloading" {
                    Text("En cours : \(Int(job.progressRatio * 100))% • \(model.formatRate(job.speedBps))")
                        .font(.caption.monospacedDigit())
                        .foregroundStyle(LiquidTheme.cyan)
                } else {
                    Text("Agrégation HTTP Range par interface (Wi-Fi + USB), quotas et limites isolés.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                }
            }
            Spacer()
            Button(isInit ? "Ouvrir Plexo" : "Activer Plexo") {
                model.openPlexoAndLazyInit()
            }
            .buttonStyle(.borderedProminent)
            .tint(LiquidTheme.cyan)
            .controlSize(.small)
        }
        .padding(14)
        .liquidCard(cornerRadius: 16, accentBorder: isInit ? LiquidTheme.cyan : nil)
    }

    private var updatesAndPatchNotesCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Label("Mises à jour & Patch Notes", systemImage: "arrow.down.circle")
                    .font(.subheadline.weight(.semibold))
                Spacer()
                Toggle("Auto", isOn: $model.autoCheckUpdates)
                    .toggleStyle(.switch)
                    .controlSize(.mini)
                    .font(.caption2)
            }

            HStack(spacing: 10) {
                Text(updateStatusSummary)
                    .font(.caption)
                    .foregroundStyle(updateStatusColor)
                    .lineLimit(2)
                Spacer()
            }

            HStack(spacing: 8) {
                Button {
                    Task { await model.checkForUpdates(manual: true) }
                } label: {
                    if case .checking = model.updateState {
                        HStack(spacing: 5) {
                            ProgressView().controlSize(.mini)
                            Text("Vérification…")
                        }
                    } else {
                        Label("Vérifier les mises à jour", systemImage: "arrow.triangle.2.circlepath")
                    }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled({ if case .checking = model.updateState { return true } else { return false } }())

                if case .updateAvailable = model.updateState {
                    Button("Télécharger") {
                        model.openReleasePage()
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(LiquidTheme.cyan)
                    .controlSize(.small)
                }

                Spacer()

                Button {
                    model.showingPatchNotes = true
                } label: {
                    Label("Patch Notes", systemImage: "doc.text")
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
            }
        }
        .padding(14)
        .liquidCard(cornerRadius: 16)
    }

    private var updateStatusSummary: String {
        switch model.updateState {
        case .idle:
            return "Version installée : v\(model.appSemver) (aucune mise à jour silencieuse — respect Gatekeeper)."
        case .checking:
            return "Interrogation de GitHub Releases (`releases/latest`, timeout 4s)…"
        case .upToDate(let current, let latest):
            return "À jour : v\(current) (dernière release : \(latest ?? current))."
        case .updateAvailable(let info):
            return "Nouvelle version \(info.tagName) disponible sur GitHub Releases !"
        case .noReleasePublished:
            return "Aucune release publiée sur GitHub pour l'instant — changelog local disponible."
        case .failed(let msg):
            return "Impossible de joindre GitHub (\(msg))."
        }
    }

    private var updateStatusColor: Color {
        switch model.updateState {
        case .updateAvailable: return LiquidTheme.cyan
        case .upToDate: return .green
        case .failed: return LiquidTheme.copper
        default: return .secondary
        }
    }
}

struct OfficialCreditsBar: View {
    @Bindable var model: AppModel

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: "person.2.badge.gearshape")
                .foregroundStyle(.secondary)
            Text("Fork de TetherKitNext (Issen Software Group) • Original TetherKit (XiaoMiku01) • Module inspiré de Plexo (Anmol Kapil)")
                .font(.caption2)
                .foregroundStyle(.secondary)
                .lineLimit(1)
            Spacer()
            Button("Crédits & Licences") {
                model.showingCredits = true
            }
            .buttonStyle(.link)
            .font(.caption2.weight(.semibold))
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 8)
        .background(LiquidTheme.obsidian.opacity(0.92))
    }
}
