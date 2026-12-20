# TetherKitRustARM (v2.0)

Pilote RNDIS en espace utilisateur et gestionnaire de partage de connexion Android multi-USB pour **macOS 26.0+ (Tahoe)** exclusivement sur **Apple Silicon (`arm64`)**.

> **Fork of [TetherKitNext](https://github.com/AA-EION/TetherKitNext)** (created by *Issen Software Group*), itself based on the original **[TetherKit](https://github.com/XiaoMiku01/TetherKit)** by **XiaoMiku01** — rewritten with a **Rust** engine/daemon and a **SwiftUI** *Liquid Glass* UI.

## Prérequis
- Mac **Apple Silicon** (M1 / M2 / M3 / M4+)
- **macOS 26.0 (Tahoe)** ou supérieur
- Rust (`aarch64-apple-darwin`), Swift 6.2+, et optionnellement `adb` (`brew install android-platform-tools`)

## Architecture
- `crates/tether-rndis` : Protocole RNDIS pur Rust
- `crates/tether-net` : Interfaces virtuelles Darwin `feth` & `BPF` sans extension noyau
- `crates/tether-usb` : Découverte USB native IOKit (`nusb`) + contrôleur ADB
- `crates/tether-core` : Cœur métier unifié & FFI C ABI pour Swift
- `crates/tether-helperd` : Démon privilégié 100 % Rust (`com.tetherkitrustarm.helperd`)
- `gui/` : Interface Swift 6 / SwiftUI native

## Crédits
Voir [CREDITS.md](./CREDITS.md) et [LICENSE](./LICENSE).
