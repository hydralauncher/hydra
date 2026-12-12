#!/bin/zsh
# Build "Hydra.app" so the dev build launches through LaunchServices
# like a shipped Mac app. Usage: tools/bundle.sh
#
# Not a release build: FFmpeg/dav1d are still linked from Homebrew. Ad-hoc
# signed only.
set -e
cd "$(dirname "$0")/.."
cargo build --release -p hydra-gpui
APP="target/Hydra.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/hydra "$APP/Contents/MacOS/"
if [[ -f packaging/macos/icon.icns ]]; then
  cp packaging/macos/icon.icns "$APP/Contents/Resources/icon.icns"
fi
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Hydra</string>
  <key>CFBundleIdentifier</key><string>gg.hydralauncher.hydra-dev</string>
  <key>CFBundleExecutable</key><string>hydra</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>CFBundleURLTypes</key>
  <array>
    <dict>
      <key>CFBundleURLName</key><string>Hydra Launcher</string>
      <key>CFBundleURLSchemes</key><array><string>hydralauncher</string></array>
    </dict>
  </array>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP" >/dev/null 2>&1 || true
# hydralauncher:// links (the theme store's Install, install-source, profile)
# open this app from now on
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP" || true
echo "$APP"
