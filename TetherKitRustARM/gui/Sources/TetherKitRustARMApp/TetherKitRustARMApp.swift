import AppKit
import SwiftUI
import TetherKitRustIPC

@main
struct TetherKitRustARMApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup("TetherKitRustARM", id: "main") {
            MainDashboardView(model: model)
                .frame(minWidth: 920, minHeight: 620)
                .task {
                    model.start()
                }
                .sheet(isPresented: $model.showingCredits) {
                    CreditsSheetView(model: model)
                }
                .sheet(isPresented: $model.showingLogs) {
                    LogsSheetView(model: model)
                }
                .sheet(isPresented: $model.showingPlexo) {
                    PlexoSheetView(model: model)
                }
                .sheet(isPresented: $model.showingPatchNotes) {
                    PatchNotesSheetView(model: model)
                }
        }
        .defaultSize(width: 1020, height: 680)
        .windowStyle(.hiddenTitleBar)

        MenuBarExtra {
            VStack(alignment: .leading, spacing: 8) {
                Text("TetherKitRustARM v\(model.appSemver)")
                    .font(.headline)
                Text("État : \(model.bootState.frenchLabel)")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                if model.activeSessions.isEmpty {
                    if let dev = model.selectedDevice {
                        Text("\(dev.displayName) (\(dev.deviceType.displayLabel))")
                            .font(.caption)
                    } else {
                        Text("En attente d'appareil")
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                } else {
                    ForEach(model.activeSessions) { session in
                        Text("\(session.displayName): ↓ \(model.formatRate(session.rxBps))")
                            .font(.caption.monospacedDigit())
                    }
                }
                Divider()
                Button("Ouvrir Plexo (lazy)") {
                    model.openPlexoAndLazyInit()
                }
                Button("Rafraîchir") {
                    model.retry()
                }
                Button("Quitter") {
                    NSApp.terminate(nil)
                }
            }
            .padding(12)
        } label: {
            if let menuIcon = AppAssets.menuBarLogoImage() {
                Image(nsImage: menuIcon)
            } else {
                Label("TetherKitRustARM", systemImage: "link")
            }
        }
    }
}
