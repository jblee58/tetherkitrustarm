<p align="center">
  <img src="./assets/app_logo_icon.png" width="112" alt="TetherKitRustARM logo" />
</p>

# TetherKitRustARM (v2.0.0)

Pilote **RNDIS** en espace utilisateur et gestionnaire de partage de connexion **Android & iPhone** pour **macOS 26.0+ (Tahoe)** exclusivement sur **Apple Silicon (`arm64`)**.

![macOS 26+](https://img.shields.io/badge/macOS-26%2B%20Tahoe-080A0F?logo=apple&logoColor=00D2FF)
![Apple Silicon](https://img.shields.io/badge/arch-arm64-00D2FF)
![Rust 2024](https://img.shields.io/badge/Rust-2024-CE422B?logo=rust&logoColor=white)
![MIT License](https://img.shields.io/badge/license-MIT-green)

> **Fork of [TetherKitNext](https://github.com/AA-EION/TetherKitNext)** (*Issen Software Group*), lui-même basé sur **[TetherKit](https://github.com/XiaoMiku01/TetherKit)** (*XiaoMiku01*).  
> Module isolé `crates/plexo_core` inspiré de **[Plexo](https://github.com/anmolkapil/plexo)** (*Anmol Kapil*, MIT).

## Points clés
- **Zéro chargement infini** : machine d'état `Booting → DetectingDevice → Ready | Degraded | Error(reason)` et timeouts stricts (2–4 s) sur toute détection matérielle ou réseau.
- **Multi-appareils universel** : `DeviceProvider` / `DeviceType` (`Android`, `IPhone`, `Unknown`).
- **`plexo_core` isolé et paresseux (lazy)** : jamais initialisé au lancement ; téléchargement HTTP/HTTPS `Range` multi-interfaces, quotas quotidiens et limites de débit.
- **UI SwiftUI Apple Liquid Glass (2 colonnes)** : visuels 3D `assets/phone_iphone.png` & `assets/phone_android.png`, nouveau logo `assets/app_logo.png`, **Vérifier les mises à jour** (GitHub Releases en lecture seule) et tiroir **Patch Notes** (`CHANGELOG.md` embarqué).

## Compilation & Release (Apple Silicon)
```bash
cargo build --release --target aarch64-apple-darwin
./scripts/build-app.sh
./scripts/make-dmg.sh
```

## Crédits & Notices
Voir [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md), [CREDITS.md](./CREDITS.md), [CHANGELOG.md](./CHANGELOG.md) et [LICENSE](./LICENSE).
