<p align="center">
  <img src="./TetherKitRustARM/assets/app_logo_icon.png" width="128" alt="TetherKitRustARM logo" />
</p>

<h1 align="center">TetherKitRustARM</h1>

<p align="center">
  <strong>Pilote RNDIS espace utilisateur &amp; gestionnaire de partage de connexion Android / iPhone pour Apple Silicon</strong>
</p>

<p align="center">
  <img alt="Platform" src="https://img.shields.io/badge/macOS-26%2B%20Tahoe-080A0F?logo=apple&logoColor=00D2FF" />
  <img alt="Arch" src="https://img.shields.io/badge/arch-arm64%20(Apple%20Silicon)-00D2FF" />
  <img alt="Rust" src="https://img.shields.io/badge/Rust-2024-CE422B?logo=rust&logoColor=white" />
  <img alt="License" src="https://img.shields.io/badge/license-MIT-green" />
</p>

---

## Aperçu

**TetherKitRustARM** (v2.0.0) est une réécriture native **Rust + SwiftUI (*Liquid Glass*)** pensée exclusivement pour **Apple Silicon (`aarch64-apple-darwin`)** sous **macOS 26.0+ (Tahoe)** :

- **Démarrage instantané sans chargement infini** : machine d'état explicite et non bloquante (`Booting → DetectingDevice → Ready | Degraded | Error(reason)`), timeouts stricts (2–4 s) sur `nusb`, `adb`, `networksetup`, `ifconfig` et XPC, bouton **Retry** et tiroir **Logs horodatés**.
- **Support multi-appareils universel (`DeviceProvider` / `DeviceType`)** :
  - **Android** : partage de connexion USB **RNDIS** pur espace utilisateur (via `feth` + `BPF`, zéro kext) + activation & télémétrie batterie/température **ADB** optionnelles.
  - **iPhone / iPad** : détection USB `0x05AC` + suivi de l'interface système native `iPhone USB` (aucun assistant root requis).
- **Module `plexo_core` isolé & paresseux (lazy)** : inspiré d’[anmolkapil/plexo](https://github.com/anmolkapil/plexo) (licence MIT). Ne s'initialise jamais au lancement de l'app ; agrégation HTTP/HTTPS `Range` multi-interfaces (Wi-Fi + USB), quotas quotidiens et limite de débit par interface, erreurs typées et isolées.
- **Interface Apple Liquid Glass en 2 colonnes** : rendus 3D universels ([iPhone](./TetherKitRustARM/assets/phone_iphone.png) / [Android](./TetherKitRustARM/assets/phone_android.png)) réactifs à l'état, contrôleur d'updates via GitHub Releases (`releases/latest`, sans auto-update silencieux pour respecter Gatekeeper) et tiroir **Patch Notes** avec fallback sur `CHANGELOG.md` embarqué.

> **Vidéo promo** : dossier réservé [`promo/`](./promo/) (à venir).

## Installation & Compilation (Apple Silicon)

### Prérequis
- Mac **Apple Silicon** (M1 / M2 / M3 / M4+)
- **macOS 26.0 (Tahoe)** ou supérieur
- Toolchain Rust (`aarch64-apple-darwin`) et Swift 6.2+
- Optionnel : `adb` (`brew install android-platform-tools`)

### Compiler & tester
```bash
cd TetherKitRustARM
./scripts/build-rust.sh   # cargo build --release --target aarch64-apple-darwin + tests
./scripts/build-app.sh    # Compile SwiftUI + assemble dist/TetherKitRustARM.app
./scripts/make-dmg.sh     # Génère dist/TetherKitRustARM-2.0.0-arm64.dmg
```

Copiez ensuite `dist/TetherKitRustARM.app` dans `/Applications` (requis par macOS `SMAppService` pour le démon Android RNDIS).

## Structure du projet

```text
TetherKitRustARM/
├── assets/                   # Visuels Liquid Glass (logo, phone_iphone.png, phone_android.png)
├── crates/
│   ├── tether-rndis/         # Protocole RNDIS pur Rust
│   ├── tether-net/           # Interfaces virtuelles Darwin feth & BPF + timeouts réseau
│   ├── tether-usb/           # DeviceProvider (AndroidProvider + IPhoneProvider) + ADB borné
│   ├── plexo_core/           # Module isolé & lazy (HTTP Range multi-interfaces, MIT)
│   ├── tether-core/          # BootState, FFI C ABI, CHANGELOG embarqué, façade lazy Plexo
│   └── tether-helperd/       # Démon privilégié Rust (com.tetherkitrustarm.helperd)
├── gui/                      # Interface native Swift 6 / SwiftUI Liquid Glass
├── scripts/                  # build-rust.sh, build-app.sh, make-dmg.sh
├── CHANGELOG.md              # Journal des modifications (embarqué dans le binaire)
├── CREDITS.md                # Crédits détaillés
├── THIRD_PARTY_NOTICES.md    # Notices open-source (TetherKit, TetherKitNext, Plexo)
└── LICENSE                   # Licence MIT
```

## Crédits & Licences

**TetherKitRustARM** est un *fork d'un fork* préservant intégralement les attributions d'origine :
- **TetherKit** — [XiaoMiku01/TetherKit](https://github.com/XiaoMiku01/TetherKit) (Licence MIT)
- **TetherKitNext** — [AA-EION/TetherKitNext](https://github.com/AA-EION/TetherKitNext) / *Issen Software Group* (Licence MIT)
- **Plexo** (inspiration du module isolé `crates/plexo_core`) — [anmolkapil/plexo](https://github.com/anmolkapil/plexo) / *Anmol Kapil* (Licence MIT)

Voir [TetherKitRustARM/THIRD_PARTY_NOTICES.md](./TetherKitRustARM/THIRD_PARTY_NOTICES.md), [TetherKitRustARM/CREDITS.md](./TetherKitRustARM/CREDITS.md) et [LICENSE](./LICENSE).
