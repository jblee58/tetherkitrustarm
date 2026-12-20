# Changelog — TetherKitRustARM

Toutes les modifications notables de **TetherKitRustARM** (Apple Silicon `arm64`, macOS 26+) sont documentées dans ce fichier.

## [2.0.0] — 2026-12-20

### Corrigé
- **Chargement infini au lancement éradiqué** : remplacement de l'écran bloquant `OnboardingDiagnosticView` par l'interface principale immédiate dès le démarrage (`Booting → DetectingDevice → Ready | Degraded | Error(reason)`).
- **Timeouts stricts (2–4 s)** sur l'énumération USB (`nusb`), `adb`, `networksetup`, `ifconfig`, `ipconfig` et `route` avec lecture asynchrone des pipes pour éviter tout blocage.
- **Protection contre l'empilement de requêtes** lors du polling de rafraîchissement.

### Ajouté
- **Support multi-appareils universel (`DeviceProvider` / `DeviceType`)** : détection non bloquante **Android** (`USB RNDIS` / `ADB`) et **iPhone / iPad** (`USB 0x05AC` + interface système native `iPhone USB`).
- **Module `plexo_core` strictement isolé et paresseux (lazy)** : inspiré de [anmolkapil/plexo](https://github.com/anmolkapil/plexo) (licence MIT). Ne s'initialise jamais au démarrage, expose des `Result<_, PlexoError>` typés avec timeouts et permet le téléchargement HTTP/HTTPS multi-interfaces (`Range`) avec quotas quotidiens et limite de débit par interface.
- **Refonte UI Apple Liquid Glass en 2 colonnes** :
  - Colonne gauche Hero avec rendus 3D universels (`assets/phone_iphone.png` et `assets/phone_android.png`) et halo dynamique selon l'état (`cyan #00D2FF` connecté, pulsation recherche, neutre veille, cuivre `#CE422B` alerte/dégradé).
  - Colonne droite compacte : état & actions, assistant privilégié non bloquant, tiroir **Logs horodatés**, accès **Plexo (lazy)**, **Vérifier les mises à jour** via GitHub Releases (`releases/latest`, sans auto-update silencieux) et tiroir **Patch Notes** avec fallback sur ce `CHANGELOG.md` embarqué.
- **Nouveau logo Liquid Glass** (`assets/app_logo.png` & `AppIcon.icns`) intégré comme icône d'application et de barre de menus.
- **Crédits et licences complets** : ajout de `THIRD_PARTY_NOTICES.md` en préservant intégralement les attributions *TetherKit* (`XiaoMiku01`) et *TetherKitNext* (`Issen Software Group`) plus *Plexo* (`anmolkapil/plexo`).

### Sécurité & Distribution
- Compilation exclusive **Apple Silicon (`aarch64-apple-darwin`)** en mode `--release`.
- Vérification de mises à jour en lecture seule (redirection navigateur vers GitHub Releases pour respecter Gatekeeper).
