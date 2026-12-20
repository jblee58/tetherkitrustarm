# Third-Party Notices & Open-Source Attributions

**TetherKitRustARM** builds upon and preserves the open-source attributions of the following projects.

---

## 1. TetherKit (Original Upstream)
- **Author**: XiaoMiku01
- **Repository**: https://github.com/XiaoMiku01/TetherKit
- **License**: MIT License
- **Role**: Original concept and foundation for userspace RNDIS USB tethering on macOS.

## 2. TetherKitNext (Direct Upstream Fork)
- **Author**: Issen Software Group (AA-EION)
- **Repository**: https://github.com/AA-EION/TetherKitNext
- **License**: MIT License
- **Role**: Architectural lineage, Darwin `feth` / `BPF` ABI design, multi-device UX inspiration, and helper daemon patterns.

## 3. Plexo (Isolated Module Inspiration)
- **Author**: Anmol Kapil (`anmolkapil`)
- **Repository**: https://github.com/anmolkapil/plexo
- **License**: MIT License
- **Role**: Conceptual basis for `crates/plexo_core` — an isolated, lazily-initialized application-layer multi-network HTTP `Range` downloader with per-interface speed limits and daily data caps.

> Copyright (c) Anmol Kapil — MIT License.
> Permission is hereby granted, free of charge, to any person obtaining a copy of Plexo to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies subject to the standard MIT notice and disclaimer.

## 4. Rust Crates (`aarch64-apple-darwin`)
- `nusb` (MIT/Apache-2.0) — native IOKit USB access
- `tokio` (MIT) — async runtime
- `serde` / `serde_json` (MIT/Apache-2.0) — JSON serialization
- `thiserror` (MIT/Apache-2.0) — typed error enums
- `libc` (MIT/Apache-2.0) — Darwin system & ioctl bindings
- `tracing` / `tracing-subscriber` (MIT) — structured logging

## 5. System Tools & Frameworks (macOS 26+ Tahoe)
- Apple Swift 6 / SwiftUI (*Liquid Glass*), `ServiceManagement` (`SMAppService`), `libxpc`, `IOKit`, `CoreFoundation`, `Security`.
- Optional: Android Debug Bridge (`adb` from Android Platform Tools, Apache-2.0) for one-click RNDIS activation and battery/thermal telemetry.
- System `/usr/bin/curl` (curl license) used by `plexo_core` for TLS-verified per-interface HTTP/HTTPS `Range` requests.
