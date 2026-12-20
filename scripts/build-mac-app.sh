#!/bin/bash
# Builds "OMF AAF Viewer.app" (Apple Silicon + Intel) and the omf2aaf command line tool on a Mac.
# Needs Rust (https://rustup.rs) and the Xcode command line tools (xcode-select --install).
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
APP="dist/OMF AAF Viewer.app"
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)

rustup target add "${TARGETS[@]}"
for t in "${TARGETS[@]}"; do
  MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release --target "$t" -p omf2aaf-app -p omf2aaf
done

rm -rf dist && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/OMF AAF Viewer" \
  target/aarch64-apple-darwin/release/omf2aaf-app target/x86_64-apple-darwin/release/omf2aaf-app
lipo -create -output dist/omf2aaf \
  target/aarch64-apple-darwin/release/omf2aaf target/x86_64-apple-darwin/release/omf2aaf

# Licences of the fonts built into the app (SIL Open Font Licence).
mkdir -p "$APP/Contents/Resources/Licences"
cp crates/omf2aaf-app/assets/fonts/*-LICENSE.txt "$APP/Contents/Resources/Licences/"

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>OMF AAF Viewer</string>
  <key>CFBundleDisplayName</key><string>OMF AAF Viewer</string>
  <key>CFBundleExecutable</key><string>OMF AAF Viewer</string>
  <key>CFBundleIdentifier</key><string>local.omf2aaf.app</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <!-- OMF and AAF files can be dropped on the app's icon (Dock or Finder) or opened with "Open With".
       Rank "Alternate" keeps whichever app already opens them by double-click (e.g. Nuendo). -->
  <key>CFBundleDocumentTypes</key>
  <array>
    <dict>
      <key>CFBundleTypeName</key><string>OMF interchange file</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>local.omf2aaf.omf</string></array>
    </dict>
    <dict>
      <key>CFBundleTypeName</key><string>AAF file</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>LSItemContentTypes</key><array><string>local.omf2aaf.aaf</string></array>
    </dict>
    <!-- By extension too, for Macs where another app has already declared its own type for these files. -->
    <dict>
      <key>CFBundleTypeName</key><string>OMF or AAF file</string>
      <key>CFBundleTypeRole</key><string>Viewer</string>
      <key>LSHandlerRank</key><string>Alternate</string>
      <key>CFBundleTypeExtensions</key><array><string>omf</string><string>omfi</string><string>aaf</string></array>
    </dict>
  </array>
  <key>UTImportedTypeDeclarations</key>
  <array>
    <dict>
      <key>UTTypeIdentifier</key><string>local.omf2aaf.omf</string>
      <key>UTTypeDescription</key><string>OMF interchange file</string>
      <key>UTTypeConformsTo</key><array><string>public.data</string></array>
      <key>UTTypeTagSpecification</key>
      <dict><key>public.filename-extension</key><array><string>omf</string><string>omfi</string></array></dict>
    </dict>
    <dict>
      <key>UTTypeIdentifier</key><string>local.omf2aaf.aaf</string>
      <key>UTTypeDescription</key><string>AAF file</string>
      <key>UTTypeConformsTo</key><array><string>public.data</string></array>
      <key>UTTypeTagSpecification</key>
      <dict><key>public.filename-extension</key><array><string>aaf</string></array></dict>
    </dict>
  </array>
</dict>
</plist>
PLIST

# Signing. With MACOS_SIGN_IDENTITY set (a "Developer ID Application: ..." certificate in a keychain)
# the app and tool are signed with the hardened runtime and a secure timestamp. Without it they get
# an ad-hoc signature, which Apple Silicon Macs need to run them at all (not notarised).
# The app only plays audio, so the hardened runtime needs no extra entitlements.
ZIP="OMF-AAF-Viewer-${VERSION}-mac.zip"
if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
  echo "Signing with: $MACOS_SIGN_IDENTITY"
  codesign --force --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY" dist/omf2aaf
  codesign --force --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY" "$APP"
  codesign --verify --strict --verbose=2 "$APP"
  codesign --verify --strict --verbose=2 dist/omf2aaf
else
  echo "No MACOS_SIGN_IDENTITY: ad-hoc signing (not notarised)."
  codesign --force --deep --sign - "$APP"
  codesign --force --sign - dist/omf2aaf
fi

# Notarising. Needs a Developer ID signature plus APPLE_ID, APPLE_APP_PASSWORD (an app-specific
# password) and APPLE_TEAM_ID. The app and the tool go to Apple in one zip; the app then gets the
# ticket stapled to it so it opens offline. A bare tool can't hold a ticket: Gatekeeper looks it up
# online the first time it runs.
if [[ -n "${MACOS_SIGN_IDENTITY:-}" && -n "${APPLE_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
  SUBMIT="dist/notarise.zip"
  rm -rf dist/notarise && mkdir dist/notarise
  ditto "$APP" "dist/notarise/OMF AAF Viewer.app" && cp dist/omf2aaf dist/notarise/
  (cd dist/notarise && ditto -c -k --sequesterRsrc . ../notarise.zip)
  rm -rf dist/notarise
  echo "Sending to Apple for notarising (this usually takes a few minutes)..."
  OUT=$(xcrun notarytool submit "$SUBMIT" --apple-id "$APPLE_ID" --password "$APPLE_APP_PASSWORD" \
        --team-id "$APPLE_TEAM_ID" --wait --timeout 1h --output-format json) || true
  echo "$OUT"
  ID=$(echo "$OUT" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("id",""))' 2>/dev/null || true)
  STATUS=$(echo "$OUT" | python3 -c 'import json,sys; print(json.load(sys.stdin).get("status",""))' 2>/dev/null || true)
  rm -f "$SUBMIT"
  if [[ "$STATUS" != "Accepted" ]]; then
    echo "Notarising failed (status: ${STATUS:-unknown})."
    if [[ -n "$ID" ]]; then
      xcrun notarytool log "$ID" --apple-id "$APPLE_ID" --password "$APPLE_APP_PASSWORD" --team-id "$APPLE_TEAM_ID" || true
    fi
    exit 1
  fi
  xcrun stapler staple "$APP"
  xcrun stapler validate "$APP"
  spctl --assess --type execute --verbose=4 "$APP"
  echo "Notarised and stapled."
elif [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
  echo "Signed but not notarised: APPLE_ID, APPLE_APP_PASSWORD or APPLE_TEAM_ID is missing."
fi

(cd dist && ditto -c -k --keepParent "OMF AAF Viewer.app" "$ZIP")
echo "Built: $APP and dist/omf2aaf"
