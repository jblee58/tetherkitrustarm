#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="${ROOT_DIR}/dist"
APP_DIR="${DIST_DIR}/TetherKitRustARM.app"
DMG_PATH="${DIST_DIR}/TetherKitRustARM-2.0.0-arm64.dmg"

if [[ ! -d "${APP_DIR}" ]]; then
  "${ROOT_DIR}/scripts/build-app.sh"
fi

STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "${STAGE_DIR}"' EXIT

cp -R "${APP_DIR}" "${STAGE_DIR}/TetherKitRustARM.app"
ln -s /Applications "${STAGE_DIR}/Applications"
cp "${ROOT_DIR}/CREDITS.md" "${STAGE_DIR}/CREDITS.md"
cp "${ROOT_DIR}/THIRD_PARTY_NOTICES.md" "${STAGE_DIR}/THIRD_PARTY_NOTICES.md"
cp "${ROOT_DIR}/CHANGELOG.md" "${STAGE_DIR}/CHANGELOG.md"
cp "${ROOT_DIR}/LICENSE" "${STAGE_DIR}/LICENSE.txt"

rm -f "${DMG_PATH}"
hdiutil create -volname "TetherKitRustARM 2.0" \
  -srcfolder "${STAGE_DIR}" \
  -ov -format UDZO \
  "${DMG_PATH}"

echo "==> DMG ready: ${DMG_PATH}"
ls -lh "${DMG_PATH}"
