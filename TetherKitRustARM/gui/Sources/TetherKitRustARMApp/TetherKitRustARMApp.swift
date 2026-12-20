import SwiftUI
import TetherKitRustIPC

@main
struct TetherKitRustARMApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup("TetherKitRustARM", id: "main") {
            Group {
                if model.helperDiagnostic.isReady {
                    MainDashboardView(model: model)
                } else {
                    OnboardingDiagnosticView(model: model)
                }
            }
            .environment(\.layoutDirection, model.language.isRTL ? .rightToLeft : .leftToRight)
            .frame(minWidth: 820, minHeight: 580)
            .task {
                model.start()
            }
            .sheet(isPresented: $model.showingCredits) {
                CreditsSheetView(model: model)
            }
        }
        .defaultSize(width: 960, height: 680)

        MenuBarExtra {
            VStack(alignment: .leading, spacing: 8) {
                Text("TetherKitRustARM v2.0 (ARM64)")
                    .font(.headline)
                if model.activeSessions.isEmpty {
                    Text(model.tr(.statusUsbReadyDisconnected))
                        .font(.caption)
                        .foregroundStyle(.secondary)
                } else {
                    ForEach(model.activeSessions) { session in
                        Text("\(session.displayName) (\(session.interface)): ↓ \(model.formatRate(session.rxBps))")
                            .font(.caption.monospacedDigit())
                    }
                }
                Divider()
                Button(model.tr(.refresh)) {
                    model.refreshAll()
                }
                Button("Quit") {
                    NSApp.terminate(nil)
                }
            }
            .padding(12)
        } label: {
            Label("TetherKitRustARM", systemImage: model.activeSessions.isEmpty ? "cable.connector" : "antenna.radiowaves.left.and.right")
        }
    }
}

private struct CreditsSheetView: View {
    @Bindable var model: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(model.tr(.creditsSectionTitle))
                .font(.title2.bold())
            Divider()
            VStack(alignment: .leading, spacing: 8) {
                Text(model.tr(.creditsLineOriginal))
                Text(model.tr(.creditsLineUpstream))
                Text(model.tr(.creditsLineFork))
            }
            .font(.callout)
            .foregroundStyle(.secondary)
            Divider()
            VStack(alignment: .leading, spacing: 4) {
                Text("• Rust 2024 (aarch64-apple-darwin): nusb, serde, libc, libxpc")
                Text("• Swift 6 / SwiftUI: SMAppService, Liquid Glass (macOS 26+ Tahoe)")
                Text("• License: MIT (preserving all upstream notices)")
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button(model.tr(.close)) { dismiss() }
                    .buttonStyle(.borderedProminent)
            }
        }
        .padding(24)
        .frame(width: 560)
    }
}
