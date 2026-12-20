import AppKit
import SwiftUI
import TetherKitRustIPC

// MARK: - Plexo Isolated Multi-Network Sheet

struct PlexoSheetView: View {
    @Bindable var model: AppModel
    @Environment(\.dismiss) private var dismiss

    @State private var urlText: String = ""
    @State private var destDir: String = "~/Downloads"
    @State private var selectedIfaces: Set<String> = []
    @State private var capMBText: String = ""
    @State private var speedLimitKBText: String = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack {
                Label("Module Plexo (isolé · HTTP Range)", systemImage: "square.stack.3d.up.fill")
                    .font(.title3.bold())
                    .foregroundStyle(LiquidTheme.cyan)
                Spacer()
                Button("Rafraîchir interfaces") {
                    Task { await model.refreshPlexoInterfaces() }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                .disabled(model.plexoIsBusy)
            }

            Text("Inspiré de anmolkapil/plexo (licence MIT). Initialisé uniquement à la demande : toute erreur ou timeout reste isolé dans ce module.")
                .font(.caption)
                .foregroundStyle(.secondary)

            if let alert = model.plexoAlert {
                HStack {
                    Image(systemName: "exclamationmark.triangle.fill")
                        .foregroundStyle(LiquidTheme.copper)
                    Text(alert)
                        .font(.caption)
                        .foregroundStyle(.white)
                    Spacer()
                }
                .padding(10)
                .background(LiquidTheme.copper.opacity(0.18), in: RoundedRectangle(cornerRadius: 10))
            }

            // Interfaces list
            VStack(alignment: .leading, spacing: 6) {
                Text("Interfaces actives (sélectionnez 2+ réseaux indépendants pour agréger)")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                if let ifaces = model.plexoStatus?.interfaces, !ifaces.isEmpty {
                    ForEach(ifaces) { iface in
                        Toggle(isOn: Binding(
                            get: { selectedIfaces.contains(iface.name) },
                            set: { checked in
                                if checked { selectedIfaces.insert(iface.name) }
                                else { selectedIfaces.remove(iface.name) }
                            }
                        )) {
                            HStack {
                                Text("\(iface.displayName) (\(iface.name))")
                                    .font(.callout.weight(.medium))
                                Text(iface.ipv4)
                                    .font(.caption.monospaced())
                                    .foregroundStyle(.secondary)
                                if iface.isLikelyTether {
                                    Text("Tether")
                                        .font(.caption2.weight(.semibold))
                                        .padding(.horizontal, 6)
                                        .padding(.vertical, 2)
                                        .background(LiquidTheme.cyan.opacity(0.18), in: Capsule())
                                        .foregroundStyle(LiquidTheme.cyan)
                                }
                                Spacer()
                                Text("Jour: \(model.formatBytes(iface.dailyUsedBytes))")
                                    .font(.caption2.monospacedDigit())
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                } else {
                    Text(model.plexoIsBusy ? "Scan des interfaces…" : "Aucune interface IPv4 active détectée.")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            .padding(12)
            .liquidCard(cornerRadius: 12)

            // URL & Controls
            VStack(alignment: .leading, spacing: 8) {
                HStack {
                    TextField("https://exemple.com/fichier.iso", text: $urlText)
                        .textFieldStyle(.roundedBorder)
                    Button("Sonder URL") {
                        Task { await model.probePlexoUrl(urlText) }
                    }
                    .buttonStyle(.bordered)
                    .disabled(urlText.isEmpty || model.plexoIsBusy)
                }

                if let probe = model.plexoProbeResult {
                    HStack(spacing: 12) {
                        Text("HTTP \(probe.statusCode)")
                        Text("Fichier: \(probe.finalFilename)")
                        if let len = probe.contentLength {
                            Text(model.formatBytes(len))
                        }
                        Text(probe.supportsRanges ? "Range OK (multi-flux)" : "Mono-flux (Range absent)")
                            .foregroundStyle(probe.supportsRanges ? .green : LiquidTheme.copper)
                    }
                    .font(.caption.monospaced())
                }

                HStack(spacing: 10) {
                    TextField("Dossier", text: $destDir)
                        .textFieldStyle(.roundedBorder)
                    TextField("Quota/jour (Mo, opt.)", text: $capMBText)
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 145)
                    TextField("Limite (Ko/s, opt.)", text: $speedLimitKBText)
                        .textFieldStyle(.roundedBorder)
                        .frame(width: 140)
                }
            }

            if let job = model.plexoStatus?.activeJob {
                VStack(alignment: .leading, spacing: 6) {
                    HStack {
                        Text("Tâche : \(job.state.uppercased()) (\(job.completedChunks)/\(job.totalChunks) chunks)")
                            .font(.caption.weight(.semibold))
                        Spacer()
                        Text("\(model.formatBytes(job.downloadedBytes)) • \(model.formatRate(job.speedBps))")
                            .font(.caption.monospacedDigit())
                    }
                    ProgressView(value: job.progressRatio)
                        .tint(LiquidTheme.cyan)
                    if !job.interfaceBytes.isEmpty {
                        HStack(spacing: 10) {
                            ForEach(job.interfaceBytes.sorted(by: { $0.key < $1.key }), id: \.key) { k, v in
                                Text("\(k): \(model.formatBytes(v))")
                                    .font(.caption2.monospaced())
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                    if let err = job.lastError {
                        Text(err.localizedDescription)
                            .font(.caption2)
                            .foregroundStyle(LiquidTheme.copper)
                    }
                }
                .padding(10)
                .liquidCard(cornerRadius: 10, accentBorder: LiquidTheme.cyan)
            }

            Spacer()

            HStack {
                Button("Reset quotas") {
                    Task { await model.resetPlexoUsage() }
                }
                .buttonStyle(.bordered)
                .controlSize(.small)

                if let job = model.plexoStatus?.activeJob, job.state == "downloading" || job.state == "probing" {
                    Button("Annuler tâche") {
                        Task { await model.cancelPlexoDownload() }
                    }
                    .buttonStyle(.bordered)
                    .tint(LiquidTheme.copper)
                }

                Spacer()

                Button("Fermer") { dismiss() }
                    .buttonStyle(.bordered)

                Button("Télécharger") {
                    let capBytes = UInt64(capMBText).map { $0 * 1_000_000 }
                    let speedKbps = UInt64(speedLimitKBText)
                    let ifaces = Array(selectedIfaces).sorted()
                    let policies = ifaces.map {
                        PlexoInterfacePolicy(interface: $0, dailyCapBytes: capBytes, speedLimitKbps: speedKbps)
                    }
                    let req = PlexoDownloadRequest(
                        url: urlText,
                        destinationDir: destDir,
                        interfaces: ifaces,
                        policies: policies
                    )
                    Task { await model.startPlexoDownload(req) }
                }
                .buttonStyle(.borderedProminent)
                .tint(LiquidTheme.cyan)
                .disabled(urlText.isEmpty || selectedIfaces.isEmpty || model.plexoIsBusy)
            }
        }
        .padding(22)
        .frame(width: 660, height: 500)
        .background(LiquidTheme.obsidian)
        .preferredColorScheme(.dark)
        .onChange(of: model.plexoStatus?.interfaces) { _, newList in
            if selectedIfaces.isEmpty, let list = newList {
                selectedIfaces = Set(list.map(\.name))
            }
        }
        .onAppear {
            if let list = model.plexoStatus?.interfaces, selectedIfaces.isEmpty {
                selectedIfaces = Set(list.map(\.name))
            }
        }
    }
}

// MARK: - Timestamped Logs Sheet

struct LogsSheetView: View {
    @Bindable var model: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label("Logs horodatés", systemImage: "text.alignleft")
                    .font(.title3.bold())
                Spacer()
                Button("Copier tout") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(model.logsAsText(), forType: .string)
                }
                .buttonStyle(.bordered)
                .controlSize(.small)
                Button("Effacer") { model.clearLogs() }
                    .buttonStyle(.bordered)
                    .controlSize(.small)
            }

            ScrollView {
                LazyVStack(alignment: .leading, spacing: 4) {
                    ForEach(model.logs.reversed()) { entry in
                        HStack(alignment: .top, spacing: 8) {
                            Text(entry.formattedTime)
                                .foregroundStyle(.secondary)
                            Text(entry.level.rawValue)
                                .foregroundStyle(color(for: entry.level))
                                .frame(width: 36, alignment: .leading)
                            Text("[\(entry.source)]")
                                .foregroundStyle(LiquidTheme.cyan.opacity(0.85))
                                .frame(width: 72, alignment: .leading)
                            Text(entry.message)
                                .foregroundStyle(.white)
                                .textSelection(.enabled)
                            Spacer(minLength: 0)
                        }
                        .font(.system(size: 11, design: .monospaced))
                        .padding(.vertical, 2)
                    }
                }
                .padding(10)
            }
            .background(Color.black.opacity(0.45), in: RoundedRectangle(cornerRadius: 12))

            HStack {
                Spacer()
                Button("Fermer") { dismiss() }
                    .buttonStyle(.borderedProminent)
            }
        }
        .padding(20)
        .frame(width: 720, height: 460)
        .background(LiquidTheme.obsidian)
        .preferredColorScheme(.dark)
    }

    private func color(for level: LogLevel) -> Color {
        switch level {
        case .ok: return .green
        case .warning: return LiquidTheme.copper
        case .error: return .red
        case .info: return .secondary
        }
    }
}

// MARK: - Patch Notes Sheet (GitHub Release + Embedded CHANGELOG Fallback)

struct PatchNotesSheetView: View {
    @Bindable var model: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Label("Patch Notes", systemImage: "doc.text.fill")
                    .font(.title3.bold())
                Spacer()
                if let rel = model.latestRelease {
                    Text("Source : GitHub \(rel.tagName)")
                        .font(.caption.monospaced())
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(LiquidTheme.cyan.opacity(0.18), in: Capsule())
                        .foregroundStyle(LiquidTheme.cyan)
                } else {
                    Text("Source : CHANGELOG.md embarqué")
                        .font(.caption.monospaced())
                        .padding(.horizontal, 8)
                        .padding(.vertical, 3)
                        .background(Color.white.opacity(0.10), in: Capsule())
                        .foregroundStyle(.secondary)
                }
            }

            ScrollView {
                Text(displayedNotes)
                    .font(.system(size: 12, design: .monospaced))
                    .foregroundStyle(.white.opacity(0.92))
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(12)
            }
            .background(Color.black.opacity(0.45), in: RoundedRectangle(cornerRadius: 12))

            HStack {
                Button("Ouvrir GitHub Releases") {
                    model.openReleasePage()
                }
                .buttonStyle(.bordered)
                Spacer()
                Button("Fermer") { dismiss() }
                    .buttonStyle(.borderedProminent)
            }
        }
        .padding(20)
        .frame(width: 660, height: 480)
        .background(LiquidTheme.obsidian)
        .preferredColorScheme(.dark)
    }

    private var displayedNotes: String {
        if let rel = model.latestRelease, !rel.body.isEmpty {
            return "# \(rel.name) (\(rel.tagName))\n\n\(rel.body)"
        }
        return model.embeddedChangelog
    }
}

// MARK: - Credits & Licenses Sheet

struct CreditsSheetView: View {
    @Bindable var model: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            HStack(spacing: 12) {
                if let logo = AppAssets.loadImage(named: "app_logo_icon.png") {
                    Image(nsImage: logo)
                        .resizable()
                        .aspectRatio(contentMode: .fit)
                        .frame(width: 40, height: 40)
                }
                Text("Crédits & Licences Open-Source")
                    .font(.title2.bold())
            }
            Divider()
            VStack(alignment: .leading, spacing: 8) {
                Text("• TetherKit (original) — XiaoMiku01 (github.com/XiaoMiku01/TetherKit, licence MIT)")
                Text("• TetherKitNext (fork direct) — Issen Software Group (github.com/AA-EION/TetherKitNext, licence MIT)")
                Text("• Plexo (module isolé plexo_core) — Anmol Kapil (github.com/anmolkapil/plexo, licence MIT)")
                Text("• TetherKitRustARM v\(model.appSemver) — Moteur Rust (aarch64-apple-darwin) + UI SwiftUI Liquid Glass (macOS 26+)")
            }
            .font(.callout)
            .foregroundStyle(.secondary)
            Divider()
            VStack(alignment: .leading, spacing: 4) {
                Text("Bibliothèques : nusb, serde, thiserror, libc, tracing, libxpc, SMAppService, /usr/bin/curl.")
                Text("Voir THIRD_PARTY_NOTICES.md, CREDITS.md et LICENSE pour les notices intégrales.")
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            HStack {
                Spacer()
                Button("Fermer") { dismiss() }
                    .buttonStyle(.borderedProminent)
            }
        }
        .padding(24)
        .frame(width: 580)
        .background(LiquidTheme.obsidian)
        .preferredColorScheme(.dark)
    }
}
