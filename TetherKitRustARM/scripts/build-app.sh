#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
GUI_DIR="${ROOT_DIR}/gui"
RUST_RELEASE="${ROOT_DIR}/target/aarch64-apple-darwin/release"
DIST_DIR="${ROOT_DIR}/dist"
APP_DIR="${DIST_DIR}/TetherKitRustARM.app"
CONTENTS="${APP_DIR}/Contents"
VERSION="2.0.0"
BUILD="200"

if [[ ! -f "${RUST_RELEASE}/libtether_core.dylib" ]]; then
  "${ROOT_DIR}/scripts/build-rust.sh"
fi

echo "==> Compiling Swift 6 GUI for arm64 (macOS 26.0 Tahoe+)"
TETHER_RUST_LIB_DIR="${RUST_RELEASE}" swift build \
  --package-path "${GUI_DIR}" \
  --configuration release \
  --arch arm64

BIN_PATH="$(TETHER_RUST_LIB_DIR="${RUST_RELEASE}" swift build --package-path "${GUI_DIR}" --configuration release --arch arm64 --show-bin-path)"

echo "==> Assembling ${APP_DIR}"
rm -rf "${APP_DIR}"
mkdir -p "${CONTENTS}/MacOS" \
         "${CONTENTS}/Frameworks" \
         "${CONTENTS}/Resources" \
         "${CONTENTS}/Library/LaunchDaemons"

cp "${BIN_PATH}/TetherKitRustARMApp" "${CONTENTS}/MacOS/TetherKitRustARM"
cp "${RUST_RELEASE}/tetherkitrustarm-helperd" "${CONTENTS}/MacOS/tetherkitrustarm-helperd"
cp "${RUST_RELEASE}/libtether_core.dylib" "${CONTENTS}/Frameworks/libtether_core.dylib"

install_name_tool -id "@rpath/libtether_core.dylib" "${CONTENTS}/Frameworks/libtether_core.dylib"
# Fix dylib path cleanly even when repository path contains spaces
old_dep="$(otool -L "${CONTENTS}/MacOS/TetherKitRustARM" | grep 'libtether_core\.dylib' | sed -E 's/^[[:space:]]+//; s/ \(compatibility version.*$//' | head -1 || true)"
if [[ -n "${old_dep}" && "${old_dep}" != "@rpath/libtether_core.dylib" ]]; then
  install_name_tool -change "${old_dep}" "@rpath/libtether_core.dylib" "${CONTENTS}/MacOS/TetherKitRustARM"
fi
install_name_tool -delete_rpath "${RUST_RELEASE}" "${CONTENTS}/MacOS/TetherKitRustARM" 2>/dev/null || true

sed -e "s/__VERSION__/${VERSION}/g" -e "s/__BUILD__/${BUILD}/g" \
  "${GUI_DIR}/Resources/App-Info.plist" > "${CONTENTS}/Info.plist"
plutil -lint "${CONTENTS}/Info.plist" >/dev/null

cp "${GUI_DIR}/Resources/com.tetherkitrustarm.helperd.plist" "${CONTENTS}/Library/LaunchDaemons/"
plutil -lint "${CONTENTS}/Library/LaunchDaemons/com.tetherkitrustarm.helperd.plist" >/dev/null

if [[ -f "${GUI_DIR}/Resources/AppIcon.icns" ]]; then
  cp "${GUI_DIR}/Resources/AppIcon.icns" "${CONTENTS}/Resources/AppIcon.icns"
fi
if [[ -d "${ROOT_DIR}/assets" ]]; then
  mkdir -p "${CONTENTS}/Resources/assets"
  cp "${ROOT_DIR}/assets/"*.png "${CONTENTS}/Resources/assets/"
fi
cp "${ROOT_DIR}/LICENSE" "${CONTENTS}/Resources/LICENSE.txt"
cp "${ROOT_DIR}/CREDITS.md" "${CONTENTS}/Resources/CREDITS.md"
cp "${ROOT_DIR}/THIRD_PARTY_NOTICES.md" "${CONTENTS}/Resources/THIRD_PARTY_NOTICES.md"
cp "${ROOT_DIR}/CHANGELOG.md" "${CONTENTS}/Resources/CHANGELOG.md"

echo "==> Signing bundle (ad-hoc with explicit identifiers)"
codesign --force --sign - --timestamp=none "${CONTENTS}/Frameworks/libtether_core.dylib"
codesign --force --sign - --timestamp=none --identifier com.tetherkitrustarm.helperd "${CONTENTS}/MacOS/tetherkitrustarm-helperd"
codesign --force --sign - --timestamp=none --identifier com.tetherkitrustarm.app "${APP_DIR}"
codesign --verify --deep --strict "${APP_DIR}"

echo "==> Built & verified (arm64 only):"
for bin in "${CONTENTS}/MacOS/TetherKitRustARM" "${CONTENTS}/MacOS/tetherkitrustarm-helperd" "${CONTENTS}/Frameworks/libtether_core.dylib"; do
  echo "  $(basename "${bin}"): $(lipo -archs "${bin}")"
done
