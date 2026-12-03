#!/usr/bin/env bash
# Build the native Apple Silicon game and package it as a Finder application.
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ $(uname -s) != Darwin || $(uname -m) != arm64 ]]; then
    echo "Run this script from a native Apple Silicon macOS shell." >&2
    exit 1
fi
if ! command -v magick >/dev/null; then
    echo "Install ImageMagick to build the application icon." >&2
    exit 1
fi
if [[ -n ${PECK_MAC_NOTARY_PROFILE:-} && -z ${PECK_MAC_SIGN_IDENTITY:-} ]]; then
    echo "Set PECK_MAC_SIGN_IDENTITY to a Developer ID Application identity for notarisation." >&2
    exit 1
fi

pack=${PECK_RIDER_PACK:-characters}
if [[ ! -f "$pack/roster.json" || ! -f "$pack/LICENSE" ]]; then
    echo "Initialise the characters submodule with git submodule update --init." >&2
    exit 1
fi
if [[ -n ${PECK_RIDER_PACK:-} ]]; then
    PECK_RIDER_PACK=$(cd "$pack" && pwd -P)
    export PECK_RIDER_PACK
fi

metadata=$(cargo metadata --locked --no-deps --format-version 1)
version=$(python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="pecking-order"))' <<< "$metadata")
target=$(python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])' <<< "$metadata")
cargo build --locked --release -j 3 -p pecking-order --bin pecking-order
binary="$target/release/pecking-order"
if [[ $(lipo -archs "$binary") != arm64 ]]; then
    echo "Expected an arm64 game binary." >&2
    exit 1
fi
minimum_macos=$(xcrun vtool -show-build "$binary" | awk '$1 == "minos" { print $2 }')
if [[ -z "$minimum_macos" ]]; then
    echo "Could not read the macOS deployment target from the game binary." >&2
    exit 1
fi

stage=$(mktemp -d "$target/macos-stage.XXXXXX")
trap 'rm -rf -- "$stage"' EXIT
app="$stage/Pecking Order.app"
resources="$app/Contents/Resources"
mkdir -p "$app/Contents/MacOS" "$resources"
install -m755 "$binary" "$app/Contents/MacOS/pecking-order"
install -m644 LICENSE "$resources/LICENSE.txt"
install -m644 assets/fonts/OFL.txt "$resources/Barlow-LICENSE.txt"
install -m644 "$pack/LICENSE" "$resources/600B-Character-LICENSE.txt"
install -m644 "$pack/roster.json" "$pack/credits/"*.json "$resources/"

iconset="$stage/PeckingOrder.iconset"
mkdir "$iconset"
magick -background none -density 384 assets/source/crest.svg -thumbnail 960x960 \
    -gravity center -extent 1024x1024 "$stage/crest.png"
for size in 16 32 128 256 512; do
    magick "$stage/crest.png" -resize "${size}x${size}" "$iconset/icon_${size}x${size}.png"
    retina=$((size * 2))
    magick "$stage/crest.png" -resize "${retina}x${retina}" "$iconset/icon_${size}x${size}@2x.png"
done
iconutil -c icns "$iconset" -o "$resources/PeckingOrder.icns"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "https://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>pecking-order</string>
    <key>CFBundleIconFile</key>
    <string>PeckingOrder.icns</string>
    <key>CFBundleIdentifier</key>
    <string>org.peckingorder.Game</string>
    <key>CFBundleName</key>
    <string>Pecking Order</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.games</string>
    <key>LSMinimumSystemVersion</key>
    <string>$minimum_macos</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

if [[ -n ${PECK_MAC_SIGN_IDENTITY:-} ]]; then
    codesign --force --options runtime --timestamp --sign "$PECK_MAC_SIGN_IDENTITY" "$app"
else
    codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"

archive="Pecking-Order-$version-macOS-arm64.zip"
if [[ -n ${PECK_MAC_NOTARY_PROFILE:-} ]]; then
    ditto -c -k --sequesterRsrc --keepParent "$app" "$stage/notarise.zip"
    xcrun notarytool submit "$stage/notarise.zip" --keychain-profile "$PECK_MAC_NOTARY_PROFILE" --wait
    xcrun stapler staple "$app"
    xcrun stapler validate "$app"
else
    archive="Pecking-Order-$version-macOS-arm64-local.zip"
fi
ditto -c -k --sequesterRsrc --keepParent "$app" "$stage/$archive"
mkdir -p dist
mv -f "$stage/$archive" "dist/$archive"
printf '%s\n' "dist/$archive"
