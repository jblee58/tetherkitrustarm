import SwiftUI
import TetherKitRustIPC

struct OnboardingDiagnosticView: View {
    @Bindable var model: AppModel

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(spacing: 20) {
                    headerSection
                    helperDiagnosticCard
                    rustDevicesPreviewCard
                    if let banner = model.statusBanner {
                        Text(banner)
                            .font(.callout)
                            .foregroundStyle(.orange)
                            .padding(10)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .background(.orange.opacity(0.12), in: RoundedRectangle(cornerRadius: 12))
                    }
                }
                .padding(24)
                .frame(maxWidth: 760)
                .frame(maxWidth: .infinity)
            }
            Divider()
            OfficialCreditsBar(model: model)
        }
        .background(
            LinearGradient(
                colors: [Color.accentColor.opacity(0.08), Color.clear],
                startPoint: .topLeading,
                endPoint: .bottomTrailing
            )
        )
    }

    private var headerSection: some View {
        VStack(spacing: 8) {
            HStack(spacing: 12) {
                Image(systemName: "cpu.fill")
                    .font(.system(size: 34))
                    .foregroundStyle(.tint)
                VStack(alignment: .leading, spacing: 2) {
                    Text("TetherKitRustARM v2.0")
                        .font(.system(.largeTitle, design: .rounded).weight(.bold))
                    Text("Rust Engine • Apple Silicon (ARM64) • macOS 26+ Tahoe")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            }
            Text(model.tr(.creditsFooter))
                .font(.caption.weight(.medium))
                .foregroundStyle(.secondary)
                .padding(.horizontal, 12)
                .padding(.vertical, 5)
                .glassEffect(.regular, in: Capsule())
        }
    }

    private var helperDiagnosticCard: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Label(model.helperDiagnostic.title, systemImage: diagnosticIcon)
                    .font(.headline)
                    .foregroundStyle(diagnosticTint)
                Spacer()
                if let ms = model.lastProbeElapsedMs {
                    Text("\(ms) ms")
                        .font(.caption.monospacedDigit())
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(.quaternary, in: Capsule())
                }
            }

            Text(model.helperDiagnostic.detail)
                .font(.callout)
                .foregroundStyle(.secondary)
                .textSelection(.enabled)

            HStack(spacing: 10) {
                Button {
                    model.openSystemSettings()
                } label: {
                    Label(model.tr(.openSystemSettings), systemImage: "gearshape.fill")
                }
                .buttonStyle(.borderedProminent)

                Button {
                    Task { await model.registerOrRepairHelper() }
                } label: {
                    Label(model.tr(.repairHelper), systemImage: "wrench.and.screwdriver")
                }
                .buttonStyle(.bordered)
                .disabled(model.isBusy)

                Spacer()

                Button {
                    model.refreshAll()
                } label: {
                    Label(model.tr(.retestHelper), systemImage: "arrow.clockwise")
                }
                .buttonStyle(.bordered)
                .disabled(model.isBusy)
            }
        }
        .padding(18)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 18))
    }

    private var rustDevicesPreviewCard: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label(model.tr(.devicesSectionTitle), systemImage: "cable.connector")
                    .font(.headline)
                Spacer()
                Text("tether-core \(model.coreVersion)")
                    .font(.caption.monospaced())
                    .foregroundStyle(.secondary)
            }

            if let devices = model.rustSnapshot?.devices, !devices.isEmpty {
                ForEach(devices) { dev in
                    HStack(spacing: 12) {
                        Image(systemName: dev.isRndisReady ? "cable.connector" : "iphone")
                            .font(.title2)
                            .foregroundStyle(dev.isRndisReady ? .blue : .orange)
                        VStack(alignment: .leading, spacing: 3) {
                            Text(dev.displayName)
                                .font(.body.weight(.semibold))
                            Text(String(format: "VID:PID %04x:%04x • SN %@ • %@",
                                        dev.vendorId,
                                        dev.productId,
                                        dev.serialNumber ?? "—",
                                        dev.isRndisReady ? model.tr(.statusUsbReadyDisconnected) : model.tr(.statusRndisOff)))
                                .font(.caption.monospaced())
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                    }
                    .padding(12)
                    .background(.quaternary.opacity(0.4), in: RoundedRectangle(cornerRadius: 12))
                }
            } else {
                Text(model.rustProbeError ?? model.tr(.noDevicesDetected))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(18)
        .glassEffect(.regular, in: RoundedRectangle(cornerRadius: 18))
    }

    private var diagnosticIcon: String {
        switch model.helperDiagnostic {
        case .checking: return "hourglass"
        case .ready: return "checkmark.shield.fill"
        case .requiresApproval: return "hand.raised.fill"
        case .notRegistered, .notFound, .wrongBundleLocation: return "exclamationmark.triangle.fill"
        case .ipcTimedOutOrFailed: return "clock.badge.exclamationmark.fill"
        }
    }

    private var diagnosticTint: Color {
        switch model.helperDiagnostic {
        case .checking: return .blue
        case .ready: return .green
        case .requiresApproval, .notRegistered: return .orange
        case .notFound, .wrongBundleLocation, .ipcTimedOutOrFailed: return .red
        }
    }
}

struct OfficialCreditsBar: View {
    @Bindable var model: AppModel

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: "person.2.badge.gearshape")
                .foregroundStyle(.secondary)
            Text(model.tr(.creditsFooter))
                .font(.caption)
                .foregroundStyle(.secondary)
                .lineLimit(1)
            Spacer()
            Button(model.tr(.creditsSectionTitle)) {
                model.showingCredits = true
            }
            .buttonStyle(.link)
            .font(.caption.weight(.medium))
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 8)
        .background(.bar)
    }
}
