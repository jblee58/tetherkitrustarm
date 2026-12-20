// swift-tools-version: 6.2
import Foundation
import PackageDescription

let rustLibDir: String = {
    if let env = ProcessInfo.processInfo.environment["TETHER_RUST_LIB_DIR"], !env.isEmpty {
        return env
    }
    let pkgDir = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
    return pkgDir.deletingLastPathComponent()
        .appendingPathComponent("target/aarch64-apple-darwin/release")
        .path
}()

let rustLinkerSettings: [LinkerSetting] = [
    .unsafeFlags([
        "-L\(rustLibDir)",
        "-Xlinker", "-rpath", "-Xlinker", "@executable_path/../Frameworks",
        "-Xlinker", "-rpath", "-Xlinker", rustLibDir,
    ]),
    .linkedLibrary("tether_core"),
    .linkedFramework("IOKit"),
    .linkedFramework("CoreFoundation"),
    .linkedFramework("Security"),
]

let package = Package(
    name: "TetherKitRustARM",
    platforms: [.macOS(.v26)],
    products: [
        .executable(name: "TetherKitRustARMApp", targets: ["TetherKitRustARMApp"]),
    ],
    targets: [
        .target(
            name: "CTetherCore",
            path: "Sources/CTetherCore",
            publicHeadersPath: "include"
        ),
        .target(
            name: "TetherKitRustIPC",
            dependencies: ["CTetherCore"],
            path: "Sources/TetherKitRustIPC"
        ),
        .executableTarget(
            name: "TetherKitRustARMApp",
            dependencies: ["CTetherCore", "TetherKitRustIPC"],
            path: "Sources/TetherKitRustARMApp",
            linkerSettings: rustLinkerSettings
        ),
    ]
)
