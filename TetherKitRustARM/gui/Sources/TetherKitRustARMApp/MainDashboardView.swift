import SwiftUI
import TetherKitRustIPC

enum DashboardPane: String, CaseIterable, Identifiable, Hashable {
    case overview, devices, routing, profiles, history, settings

    var id: Self { self }

    @MainActor
    func title(for model: AppModel) -> String {
        switch self {
        case .overview: return model.tr(.navOverview)
        case .devices: return model.tr(.navDevices)
        case .routing: return model.tr(.navRouting)
        case .profiles: return model.tr(.navProfiles)
        case .history: return model.tr(.navHistory)
        case .settings: return model.tr(.navSettings)
        }
    }

    var icon: String {
        switch self {
        case .overview: return "gauge.with.dots.needle.67percent"
        case .devices: return "cable.connector"
        case .routing: return "arrow.triangle.branch"
        case .profiles: return "slider.horizontal.3"
        case .history: return "clock.arrow.circlepath"
        case .settings: return "gearshape"
        }
    }
}

struct MainDashboardView: View {
    @Bindable var model: AppModel
    @State private var selectedPane: DashboardPane = .overview

    var body: some View {
        NavigationSplitView {
            List(DashboardPane.allCases, selection: $selectedPane) { pane in
                Label(pane.title(for: model), systemImage: pane.icon)
                    .tag(pane)
            }
            .navigationSplitViewColumnWidth(min: 205, ideal: 225, max: 260)
            .safeAreaInset(edge: .bottom) {
                sidebarStatusFooter
            }
        } detail: {
            VStack(spacing: 0) {
                ScrollView {
                    VStack(alignment: .leading, spacing: 18) {
                        topGlobalBanner
                        if let banner = model.statusBanner {
                            Text(banner)
                                .font(.callout)
                                .foregroundStyle(.orange)
                                .padding(10)
                                .frame(maxWidth: .infinity, alignment: .leading)
                                .background(.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 12))
                        }
                        switch selectedPane {
                        case .overview:
                            overviewGrid
                        case .devices:
                            devicesSection
                        case .routing, .profiles, .history:
                            roadmapPreviewCard(for: selectedPane)
                        case .settings:
                            settingsAndCreditsSection
                        }
                    }
                    .padding(20)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                Divider()
                OfficialCreditsBar(model: model)
            }
            .navigationTitle(selectedPane.title(for: model))
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Button {
                        model.refreshAll()
                    } label: {
                        Label(model.tr(.refresh), systemImage: "arrow.clockwise")
                    }
                    .disabled(model.isBusy)
                }
            }
        }
    }

    private var sidebarStatusFooter: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                Circle()
                    .fill(model.activeSessions.isEmpty ? Color.blue : Color.green)
                    .frame(width: 8, height: 8)
                Text(model.activeSessions.isEmpty
                     ? model.tr(.statusUsbReadyDisconnected)
                     : "\(model.tr(.statusConnected)) (\(model.activeSessions.count))")
                    .font(.caption.weight(.medium))
            }
            if !model.activeSessions.isEmpty {
                let totalRx = model.activeSessions.reduce(0.0) { $0 + $1.rxBps }
                let totalTx = model.activeSessions.reduce(0.0) { $0 + $1.txBps }
                Text("↓ \(model.formatRate(totalRx))")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
                Text("↑ \(model.formatRate(totalTx))")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
            } else if let ms = model.lastProbeElapsedMs {
                Text("XPC Ping: \(ms) ms")
                    .font(.caption2.monospacedDigit())
                    .foregroundStyle(.secondary)
            }
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 12))
        .padding(10)
    }

    private var topGlobalBanner: some View {
        HStack(spacing: 16) {
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 8) {
                    Text("TetherKitRustARM v2.0")
                        .font(.title2.bold())
                    Text("ARM64 • macOS 26+")
                        .font(.caption.monospaced().weight(.semibold))
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Color.accentColor.opacity(0.15), in: Capsule())
                }
                Text(model.tr(.creditsFooter))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
            if !model.activeSessions.isEmpty {
                let totalRx = model.activeSessions.reduce(0.0) { $0 + $1.rxBps }
                let totalTx = model.activeSessions.reduce(0.0) { $0 + $1.txBps }
                VStack(alignment: .trailing, spacing: 2) {
                    Text("↓ \(model.formatRate(totalRx))")
                        .font(.callout.monospacedDigit().weight(.semibold))
                        .foregroundStyle(.blue)
                    Text("↑ \(model.formatRate(totalTx))")
                        .font(.callout.monospacedDigit().weight(.semibold))
                        .foregroundStyle(.purple)
                }
            } else if let count = model.rustSnapshot?.devices.count {
                VStack(alignment: .trailing, spacing: 2) {
                    Text("\(count) USB")
                        .font(.headline.monospacedDigit())
                    Text(model.tr(.statusUsbReadyDisconnected))
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
            }
        }
        .padding(16)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 16))
    }

    private var overviewGrid: some View {
        LazyVGrid(columns: [GridItem(.adaptive(minimum: 340), spacing: 16)], spacing: 16) {
            devicesSection
            kernelEnvironmentCard
            officialCreditsInlineCard
        }
    }

    private var devicesSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label(model.tr(.devicesSectionTitle), systemImage: "iphone.gen3")
                    .font(.headline)
                Spacer()
                Toggle(model.tr(.routePrimaryActive), isOn: $model.setDefaultRoute)
                    .toggleStyle(.switch)
                    .controlSize(.small)
            }

            if let devices = model.rustSnapshot?.devices, !devices.isEmpty {
                ForEach(devices) { dev in
                    let session = model.session(for: dev)
                    let isDeviceBusy = model.busyDeviceIds.contains(dev.stableId)

                    VStack(alignment: .leading, spacing: 8) {
                        HStack {
                            Image(systemName: session != nil
                                  ? "antenna.radiowaves.left.and.right"
                                  : (dev.isRndisReady ? "cable.connector" : "iphone"))
                                .foregroundStyle(session != nil ? .green : (dev.isRndisReady ? .blue : .orange))
                            Text(dev.displayName)
                                .font(.body.weight(.semibold))
                            Spacer()

                            if let session {
                                Text("\(model.tr(.statusConnected)) (\(session.interface))")
                                    .font(.caption.weight(.semibold))
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 3)
                                    .background(Color.green.opacity(0.18), in: Capsule())
                                    .foregroundStyle(.green)

                                Button(model.tr(.disconnect)) {
                                    Task { await model.disconnectDevice(dev) }
                                }
                                .buttonStyle(.bordered)
                                .tint(.red)
                                .controlSize(.small)
                                .disabled(isDeviceBusy)
                            } else if dev.isRndisReady {
                                Text(model.tr(.statusUsbReadyDisconnected))
                                    .font(.caption.weight(.medium))
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 3)
                                    .background(Color.orange.opacity(0.16), in: Capsule())
                                    .foregroundStyle(.orange)

                                Button {
                                    Task { await model.connectDevice(dev) }
                                } label: {
                                    if isDeviceBusy {
                                        HStack(spacing: 4) {
                                            ProgressView().controlSize(.mini)
                                            Text(model.tr(.connecting))
                                        }
                                    } else {
                                        Text(model.tr(.connect))
                                    }
                                }
                                .buttonStyle(.borderedProminent)
                                .controlSize(.small)
                                .disabled(isDeviceBusy)
                            } else {
                                Text(model.tr(.statusRndisOff))
                                    .font(.caption.weight(.medium))
                                    .padding(.horizontal, 8)
                                    .padding(.vertical, 3)
                                    .background(Color.secondary.opacity(0.16), in: Capsule())
                            }
                        }

                        if let session {
                            HStack(spacing: 12) {
                                Text("IP: \(session.network.hasAddress ? session.network.address : "DHCP…")")
                                Text("GW: \(session.network.router.isEmpty ? "—" : session.network.router)")
                                if session.network.isDefaultRoute {
                                    Text("★ Default Route")
                                        .foregroundStyle(.green)
                                        .fontWeight(.medium)
                                }
                            }
                            .font(.caption.monospaced())

                            HStack(spacing: 16) {
                                Text("↓ \(model.formatRate(session.rxBps))")
                                    .foregroundStyle(.blue)
                                Text("↑ \(model.formatRate(session.txBps))")
                                    .foregroundStyle(.purple)
                            }
                            .font(.caption.monospacedDigit().weight(.medium))
                        }

                        Text(String(format: "VID:PID %04x:%04x · SN %@ · Bus %@ Port %@",
                                    dev.vendorId, dev.productId, dev.serialNumber ?? "—", dev.busId, dev.portChain))
                            .font(.caption2.monospaced())
                            .foregroundStyle(.secondary)

                        if let adb = dev.adb {
                            HStack(spacing: 12) {
                                if let bat = adb.batteryLevel {
                                    Label("\(bat)%\(adb.isCharging ? " ⚡️" : "")", systemImage: "battery.75percent")
                                }
                                if let temp = adb.temperatureCelsius {
                                    Label(String(format: "%.1f °C", temp), systemImage: "thermometer.medium")
                                }
                                if let cfg = adb.usbConfig {
                                    Label(cfg, systemImage: "gear")
                                }
                            }
                            .font(.caption)
                            .foregroundStyle(.secondary)

                            if !dev.isRndisReady {
                                Button(model.tr(.enableAdbTethering)) {
                                    Task { await model.enableAdbTethering(serial: adb.serial) }
                                }
                                .buttonStyle(.borderedProminent)
                                .controlSize(.small)
                            }
                        }
                    }
                    .padding(12)
                    .background(.quaternary.opacity(0.35), in: RoundedRectangle(cornerRadius: 12))
                }
            } else {
                Text(model.tr(.noDevicesDetected))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 16))
    }

    private var kernelEnvironmentCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            Label(model.tr(.kernelEnvTitle), systemImage: "cpu")
                .font(.headline)
            if let env = model.rustSnapshot?.environment {
                Grid(alignment: .leading, horizontalSpacing: 16, verticalSpacing: 8) {
                    GridRow {
                        Text("feth max MTU").foregroundStyle(.secondary)
                        Text(env.fethMaxMtu.map { "\($0) bytes" } ?? "—").monospaced()
                    }
                    GridRow {
                        Text("feth bsd_mode").foregroundStyle(.secondary)
                        Text(env.fethBsdMode.map { "\($0)" } ?? "—").monospaced()
                    }
                    GridRow {
                        Text("BPF max devices").foregroundStyle(.secondary)
                        Text(env.bpfMaxDevices.map { "\($0)" } ?? "—").monospaced()
                    }
                    GridRow {
                        Text("Helper Daemon").foregroundStyle(.secondary)
                        Text(model.tr(.helperActiveTitle)).foregroundStyle(.green)
                    }
                }
                .font(.callout)
            }
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 16))
    }

    private var officialCreditsInlineCard: some View {
        VStack(alignment: .leading, spacing: 10) {
            Label(model.tr(.creditsSectionTitle), systemImage: "star.circle.fill")
                .font(.headline)
            VStack(alignment: .leading, spacing: 6) {
                Text(model.tr(.creditsLineOriginal))
                Text(model.tr(.creditsLineUpstream))
                Text(model.tr(.creditsLineFork))
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 16))
    }

    private func roadmapPreviewCard(for pane: DashboardPane) -> some View {
        VStack(alignment: .leading, spacing: 10) {
            Label("\(pane.title(for: model)) — Next Steps", systemImage: pane.icon)
                .font(.headline)
            VStack(alignment: .leading, spacing: 4) {
                Text("• Step 3: Async HTTP/SOCKS Proxy (`tether-proxy` + `IP_BOUND_IF` + per-device throttle) & Ping/Jitter/Packet-loss telemetry")
                Text("• Step 4: Gaming / Max Speed / Battery Protection Profiles + Session History & Diagnostic Export")
                Text("• Step 6: Live Menu Bar speed widget & Distraction-Free floating pill")
            }
            .font(.caption)
            .foregroundStyle(.secondary)
        }
        .padding(16)
        .frame(maxWidth: .infinity, alignment: .leading)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 16))
    }

    private var settingsAndCreditsSection: some View {
        VStack(alignment: .leading, spacing: 16) {
            VStack(alignment: .leading, spacing: 10) {
                Label(model.tr(.languageSectionTitle), systemImage: "globe")
                    .font(.headline)
                Picker(model.tr(.languageLabel), selection: $model.language) {
                    ForEach(AppLanguage.allCases) { lang in
                        Text(lang.nativeDisplayName).tag(lang)
                    }
                }
                .pickerStyle(.menu)
                .frame(maxWidth: 320)
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 16))

            officialCreditsInlineCard

            VStack(alignment: .leading, spacing: 12) {
                Label(model.tr(.helperActiveTitle), systemImage: "checkmark.shield")
                    .font(.headline)
                Text(model.helperDiagnostic.detail)
                    .font(.callout)
                    .foregroundStyle(.secondary)
                HStack {
                    Button(model.tr(.openSystemSettings)) {
                        model.openSystemSettings()
                    }
                    .buttonStyle(.bordered)
                    Button(model.tr(.repairHelper)) {
                        Task { await model.registerOrRepairHelper() }
                    }
                    .buttonStyle(.bordered)
                }
            }
            .padding(16)
            .frame(maxWidth: .infinity, alignment: .leading)
            .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 16))
        }
    }
}
