import AppKit
import SwiftUI

enum LiquidTheme {
    static let obsidian = Color(red: 0x08 / 255.0, green: 0x0A / 255.0, blue: 0x0F / 255.0)
    static let obsidianSurface = Color(red: 0x0F / 255.0, green: 0x13 / 255.0, blue: 0x1B / 255.0)
    static let cyan = Color(red: 0x00 / 255.0, green: 0xD2 / 255.0, blue: 0xFF / 255.0)
    static let copper = Color(red: 0xCE / 255.0, green: 0x42 / 255.0, blue: 0x2B / 255.0)
    static let borderLight = Color.white.opacity(0.14)
    static let borderSubtle = Color.white.opacity(0.08)
}

struct LiquidGlassCardModifier: ViewModifier {
    var cornerRadius: CGFloat = 18
    var accentBorder: Color? = nil

    func body(content: Content) -> some View {
        content
            .background(
                ZStack {
                    RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                        .fill(LiquidTheme.obsidianSurface.opacity(0.72))
                    RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                        .fill(
                            LinearGradient(
                                colors: [Color.white.opacity(0.06), Color.clear],
                                startPoint: .topLeading,
                                endPoint: .bottomTrailing
                            )
                        )
                }
            )
            .glassEffect(.regular, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(
                        LinearGradient(
                            colors: [
                                (accentBorder ?? Color.white).opacity(accentBorder == nil ? 0.18 : 0.45),
                                Color.white.opacity(0.05),
                            ],
                            startPoint: .topLeading,
                            endPoint: .bottomTrailing
                        ),
                        lineWidth: 1
                    )
            )
    }
}

extension View {
    func liquidCard(cornerRadius: CGFloat = 18, accentBorder: Color? = nil) -> some View {
        modifier(LiquidGlassCardModifier(cornerRadius: cornerRadius, accentBorder: accentBorder))
    }
}

enum AppAssets {
    static func loadImage(named filename: String) -> NSImage? {
        // 1. Packaged .app bundle (`Contents/Resources/assets/<filename>`)
        if let resURL = Bundle.main.resourceURL {
            let bundled = resURL.appendingPathComponent("assets").appendingPathComponent(filename)
            if let img = NSImage(contentsOf: bundled) {
                return img
            }
        }
        // 2. Fallback relative to source tree during local development
        let devURL = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent() // TetherKitRustARMApp
            .deletingLastPathComponent() // Sources
            .deletingLastPathComponent() // gui
            .deletingLastPathComponent() // TetherKitRustARM
            .appendingPathComponent("assets")
            .appendingPathComponent(filename)
        if let img = NSImage(contentsOf: devURL) {
            return img
        }
        return nil
    }

    static func menuBarLogoImage() -> NSImage? {
        guard let src = loadImage(named: "app_logo_icon.png") else { return nil }
        let target = NSSize(width: 18, height: 18)
        let out = NSImage(size: target)
        out.lockFocus()
        src.draw(in: NSRect(origin: .zero, size: target),
                 from: NSRect(origin: .zero, size: src.size),
                 operation: .sourceOver,
                 fraction: 1.0)
        out.unlockFocus()
        out.isTemplate = false
        return out
    }
}
