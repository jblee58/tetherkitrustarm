# Crédits & Attributions — TetherKitRustARM

**TetherKitRustARM (v2.0)** est un fork open-source de **TetherKitNext**, repris et réécrit en profondeur avec un moteur et un démon privilégié en **Rust** et une interface **SwiftUI** native pour **Apple Silicon (ARM64)** sous **macOS 26.0+ (Tahoe)**.

## Projets d'origine
- **TetherKitNext** — Créé à l'origine par **Issen Software Group** (licence MIT). Base conceptuelle, ABI Darwin `feth` / `BPF`, protocole RNDIS et architecture multi-appareils.
- **TetherKit** — Créé à l'origine par **XiaoMiku01** (https://github.com/XiaoMiku01/TetherKit, licence MIT).
- **Plexo** — Créé par **Anmol Kapil** (https://github.com/anmolkapil/plexo, licence MIT). Inspiration architecturale du module isolé `crates/plexo_core` (téléchargement multi-interfaces HTTP `Range` à chargement paresseux, limites de débit et quotas quotidiens).

Voir aussi [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) pour les notices détaillées.

## Bibliothèques & Technologies
- **Rust (`aarch64-apple-darwin`)** : `nusb` (USB natif IOKit sans libusb), `tokio` (runtime async & proxy), `serde` / `serde_json`, `libc`, `thiserror`, `tracing`.
- **Apple / Swift 6 / SwiftUI** : `ServiceManagement` (`SMAppService`), `libxpc`, `Network`, `Charts`, design natif macOS 26 Tahoe (*Liquid Glass*).
- **Android Debug Bridge (`adb`)** : utilisé de manière optionnelle pour l'activation automatique du partage USB et la télémétrie batterie/température.
