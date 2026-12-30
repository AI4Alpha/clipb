#!/usr/bin/env bash
#
# Builds the macOS .dmg, for both Apple silicon and Intel, without opening a Finder window.
#
# Tauri's own DMG step shells out to create-dmg, which can only lay out a disk image by
# mounting it and driving Finder over AppleScript: a volume window pops up on screen, and
# an interrupted run leaves the temporary volume mounted, which makes every later build
# fail. Setting CI=1 skips that AppleScript, but then the image has no icon layout at all.
#
# appdmg writes the layout straight into the volume's .DS_Store instead, so the image gets
# its icon positions with no Finder involved and nothing left mounted afterwards.
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET=universal-apple-darwin
BUNDLE=src-tauri/target/$TARGET/release/bundle
APP=$BUNDLE/macos/Clipb.app
ICON=src-tauri/icons/icon.icns
VERSION=$(node -p "require('./package.json').version")
OUT="$BUNDLE/dmg/Clipb_${VERSION}_universal.dmg"

rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run desktop:build -- --target "$TARGET" --bundles app

# Nothing may touch the signed app from here on. Hiding its filename extension with SetFile,
# for example, breaks strict signature checks, and a downloaded copy could then be reported
# as damaged instead of offering "Open Anyway".
codesign --verify --strict "$APP"

mkdir -p "$(dirname "$OUT")"
rm -f "$OUT"
npx appdmg appdmg.json "$OUT"

# appdmg's "icon" only themes the mounted volume. Giving the .dmg file itself an icon in
# Finder means attaching an icns resource to the file and flagging it as customised.
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
cp "$ICON" "$TMP/icon.icns"
sips -i "$TMP/icon.icns" >/dev/null
DeRez -only icns "$TMP/icon.icns" >"$TMP/icon.rsrc"
Rez -append "$TMP/icon.rsrc" -o "$OUT"
SetFile -a C "$OUT"

echo "Built $OUT"
