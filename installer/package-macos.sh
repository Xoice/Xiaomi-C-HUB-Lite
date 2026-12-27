#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked
app="target/release/小米音箱控制.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp target/release/xiaomi-speaker-control "$contents/MacOS/"
icons=target/release/speaker.iconset
mkdir -p "$icons"
for size in 16 32 128 256 512; do
    sips -s format png -z "$size" "$size" assets/icon.ico --out "$icons/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -s format png -z "$double" "$double" assets/icon.ico --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$contents/Resources/icon.icns"
version=$(awk -F '"' '/^version =/ {print $2; exit}' Cargo.toml)
cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleName</key><string>小米音箱控制</string>
<key>CFBundleIdentifier</key><string>io.github.xoice.xiaomi-speaker-control</string>
<key>CFBundleExecutable</key><string>xiaomi-speaker-control</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>icon.icns</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --strict "$app"
