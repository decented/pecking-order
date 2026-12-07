#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
# The 600B council characters come from the characters submodule (git submodule update --init).
if [[ -z ${PECK_RIDER_PACK:-} && -f characters/roster.json ]]; then
    export PECK_RIDER_PACK="$(realpath characters)"
fi
version=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys;print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="pecking-order"))')
profile=${1:-release}
case "$profile" in
    dev) directory=debug ;;
    release) directory=release ;;
    *) echo "Expected dev or release" >&2; exit 2 ;;
esac
cargo build --locked --profile "$profile" -j 2 -p pecking-order -p peck-session --bins
stage=$(mktemp -d -p target deb-stage.XXXXXX)
trap 'rm -rf -- "$stage"' EXIT
install -Dm755 "target/$directory/pecking-order" "$stage/usr/games/pecking-order"
install -Dm755 "target/$directory/peck-host" "$stage/usr/games/peck-host"
install -Dm755 "target/$directory/peck-client" "$stage/usr/games/peck-client"
strip "$stage/usr/games/"*
# Menus expect a square icon: centre the wide crest on a square canvas, as SVG and as PNGs.
icons="$stage/usr/share/icons/hicolor"
mkdir -p "$icons/scalable/apps"
sed -e 's|width="384" height="256" viewBox="0 0 192 128"|width="256" height="256" viewBox="-4 -36 200 200"|' \
    assets/source/crest.svg > "$icons/scalable/apps/pecking-order.svg"
grep -q 'viewBox="-4 -36 200 200"' "$icons/scalable/apps/pecking-order.svg" || { echo "crest.svg size changed: update the icon canvas" >&2; exit 1; }
for size in 16 24 32 48 64 128 256; do
    mkdir -p "$icons/${size}x${size}/apps"
    convert -background none -density 384 "$icons/scalable/apps/pecking-order.svg" \
        -resize "${size}x${size}" "PNG32:$icons/${size}x${size}/apps/pecking-order.png"
done
install -Dm644 assets/fonts/OFL.txt "$stage/usr/share/doc/pecking-order/Barlow-LICENSE.txt"
install -Dm644 README.md "$stage/usr/share/doc/pecking-order/README.md"
if [[ -d "${PECK_RIDER_PACK:-characters}" ]]; then
    pack="${PECK_RIDER_PACK:-characters}"
    install -m644 "$pack/roster.json" "$pack"/credits/*.json "$stage/usr/share/doc/pecking-order/"
    if [[ -f "$pack/LICENSE" ]]; then
        install -m644 "$pack/LICENSE" "$stage/usr/share/doc/pecking-order/600B-Character-LICENSE.txt"
    fi
fi
mkdir -p "$stage/DEBIAN" "$stage/usr/share/applications" dist
cat > "$stage/usr/share/applications/org.peckingorder.Game.desktop" <<'ENTRY'
[Desktop Entry]
Type=Application
Name=Pecking Order
Comment=Ride a Nostrich into three arenas in solo or LAN matches
Exec=/usr/games/pecking-order %u
MimeType=x-scheme-handler/pecking-order;
Icon=pecking-order
StartupWMClass=org.peckingorder.Game
Terminal=false
Categories=Game;ActionGame;
ENTRY
desktop-file-validate "$stage/usr/share/applications/org.peckingorder.Game.desktop"
# Refresh the icon cache and the application menu so the entry shows its icon at once.
for hook in postinst postrm; do
    cat > "$stage/DEBIAN/$hook" <<'HOOK'
#!/bin/sh
set -e
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/share/applications || true
fi
HOOK
    chmod 755 "$stage/DEBIAN/$hook"
done
cat > "$stage/DEBIAN/control" <<CONTROL
Package: pecking-order
Version: $version
Architecture: amd64
Maintainer: Pecking Order Project <maintainers@localhost>
Depends: libc6 (>= 2.39), libgcc-s1, libasound2t64 | libasound2, libudev1, libxkbcommon0, libvulkan1 | libegl1, libwayland-client0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon-x11-0
Section: games
Priority: optional
Description: Mounted momentum arena shooter
 Race the movement course, spar against bots or host a match over a LAN.
CONTROL
artifact="$stage.deb"
trap 'rm -rf -- "$stage"; rm -f -- "$artifact"' EXIT
dpkg-deb -Zzstd --root-owner-group --build "$stage" "$artifact"
mv -f -- "$artifact" "dist/pecking-order_${version}_amd64.deb"
