#!/usr/bin/env bash
set -euo pipefail

fail() {
    printf '%s\n' "$*" >&2
    exit 1
}

[[ $# -le 2 ]] || fail "Usage: $0 [version] [arm64|x86_64]"
[[ $(uname -s) == Darwin ]] || fail "Building the DMG requires macOS."

arch=${2:-$(uname -m)}
case "$arch" in
    arm64) target=aarch64-apple-darwin ;;
    x86_64) target=x86_64-apple-darwin ;;
    *) fail "Unsupported architecture: $arch. Use arm64 or x86_64." ;;
esac

command -v cargo >/dev/null || fail "Install Cargo and Rust for $target."
command -v python3 >/dev/null || fail "Install Python 3."
xcrun --sdk macosx --show-sdk-path >/dev/null || fail "Select a full Xcode installation."

cd "$(dirname "$0")/../.."
metadata=$(cargo metadata --format-version 1 --no-deps --locked)
version=${1:-$(python3 -c '
import json, sys
print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "plannerslayer"))
' <<< "$metadata")}
target_dir=$(python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])' <<< "$metadata")

if [[ $version =~ ^v?([0-9]+\.[0-9]+\.[0-9]+)([-+][0-9A-Za-z.+-]+)?$ ]]; then
    bundle_version=${BASH_REMATCH[1]}
else
    fail "Expected a release version such as 1.2.3 or 1.2.3-beta.1."
fi

cargo build --release --locked --package plannerslayer --target "$target"
executable="$target_dir/$target/release/plannerslayer"
lipo -verify_arch "$arch" "$executable"

mkdir -p dist
work=$(mktemp -d "$PWD/dist/.macos.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
stage="$work/staging"
app="$stage/PLANNERSLAYER.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources" "$work/PLANNERSLAYER.iconset"
install -m 755 "$executable" "$contents/MacOS/plannerslayer"
install -m 644 crates/app/assets/fonts/OFL.txt "$contents/Resources/OFL.txt"

for size in 16 32 128 256 512; do
    sips -z "$size" "$size" packaging/plannerslayer.png \
        --out "$work/PLANNERSLAYER.iconset/icon_${size}x${size}.png" >/dev/null
    sips -z "$((size * 2))" "$((size * 2))" packaging/plannerslayer.png \
        --out "$work/PLANNERSLAYER.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$work/PLANNERSLAYER.iconset" -o "$contents/Resources/PLANNERSLAYER.icns"

cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>plannerslayer</string>
    <key>CFBundleIconFile</key>
    <string>PLANNERSLAYER</string>
    <key>CFBundleIdentifier</key>
    <string>com.alissonforatto.plannerslayer</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>PLANNERSLAYER</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$bundle_version</string>
    <key>CFBundleVersion</key>
    <string>$bundle_version</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

plutil -lint "$contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ln -s /Applications "$stage/Applications"

artifact="dist/plannerslayer-$version-macos-$arch.dmg"
hdiutil create -volname PLANNERSLAYER -srcfolder "$stage" -fs HFS+ -format UDZO "$work/image.dmg"
hdiutil verify "$work/image.dmg"
mv -f "$work/image.dmg" "$artifact"
printf 'Created %s\n' "$artifact"
