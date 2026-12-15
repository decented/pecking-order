#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
# Packaged files and folders get 0644 and 0755 whatever the caller's umask.
umask 022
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
install -Dm644 LICENSE "$stage/usr/share/doc/pecking-order/copyright"
install -Dm644 README.md "$stage/usr/share/doc/pecking-order/README.md"
if [[ -f "${PECK_RIDER_PACK:-characters}/roster.json" ]]; then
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
Comment=Ride a racing ostrich in arena matches, courses and internet rooms
Exec=/usr/games/pecking-order %u
MimeType=x-scheme-handler/pecking-order;
Icon=pecking-order
StartupWMClass=org.peckingorder.Game
Terminal=false
Categories=Game;ActionGame;
ENTRY
# AppStream metadata for software centres (GNOME Software, KDE Discover, Mint Software Manager).
# A new version may be staged before the release commit exists. Avoid
# dating its store listing with the previous release's commit.
released=$(git log -1 --format=%cs -S"version = \"$version\"" -- Cargo.toml 2>/dev/null || true)
released=${released:-$(date -u +%F)}
licence="MIT AND OFL-1.1"
if [[ -n ${pack:-} ]]; then
    licence="$licence AND LicenseRef-proprietary=https://github.com/decented/600b-characters/blob/main/LICENSE"
fi
mkdir -p "$stage/usr/share/metainfo"
cat > "$stage/usr/share/metainfo/org.peckingorder.Game.metainfo.xml" <<METAINFO
<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <id>org.peckingorder.Game</id>
  <name>Pecking Order</name>
  <summary>Mounted momentum arena shooter</summary>
  <metadata_license>MIT</metadata_license>
  <project_license>$licence</project_license>
  <developer id="io.github.decented">
    <name>decented</name>
  </developer>
  <description>
    <p>
      Ride a racing ostrich through four arenas, including the wider Coop XL.
      Bank into a turn, race for airdrops and knock rivals out of the saddle.
    </p>
    <ul>
      <li>Arena skirmishes against Rookie, Club or Pro bots</li>
      <li>Solo courses, the Gorge Run and the Gallop Gallery, with ghosts and a daily gorge</li>
      <li>Split-screen for up to four players on one computer</li>
      <li>LAN matches and internet rooms joined by a six-letter code, with public rooms and quick play</li>
      <li>Optional My Signet sign-in for friends, invites and passes back to your room</li>
      <li>Replays with photo mode and GIF clips</li>
    </ul>
  </description>
  <launchable type="desktop-id">org.peckingorder.Game.desktop</launchable>
  <icon type="stock">pecking-order</icon>
  <url type="homepage">https://github.com/decented/pecking-order</url>
  <url type="bugtracker">https://github.com/decented/pecking-order/issues</url>
  <categories>
    <category>Game</category>
    <category>ActionGame</category>
  </categories>
  <provides>
    <binary>pecking-order</binary>
  </provides>
  <supports>
    <control>keyboard</control>
    <control>pointing</control>
    <control>gamepad</control>
  </supports>
  <requires>
    <display_length compare="ge">768</display_length>
  </requires>
  <content_rating type="oars-1.1">
    <content_attribute id="violence-cartoon">moderate</content_attribute>
    <content_attribute id="social-info">mild</content_attribute>
  </content_rating>
  <releases>
    <release version="$version" date="$released"/>
  </releases>
</component>
METAINFO
# Fail the build on invalid menu or AppStream data when the validators are installed.
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$stage/usr/share/applications/org.peckingorder.Game.desktop"
else
    echo "warning: desktop-file-validate not found; the menu entry is not validated" >&2
fi
if command -v appstreamcli >/dev/null; then
    appstreamcli validate --no-net "$stage/usr/share/metainfo/org.peckingorder.Game.metainfo.xml"
else
    echo "warning: appstreamcli not found; the AppStream metadata is not validated" >&2
fi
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
# TODO(owner): set a real Maintainer address
cat > "$stage/DEBIAN/control" <<CONTROL
Package: pecking-order
Version: $version
Architecture: amd64
Maintainer: Pecking Order Project <maintainers@localhost>
Homepage: https://github.com/decented/pecking-order
Depends: libc6 (>= 2.39), libgcc-s1, libasound2t64 | libasound2, libudev1, libxkbcommon0, libvulkan1 | libegl1, libwayland-client0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxkbcommon-x11-0
Recommends: libdbus-1-3, xdg-desktop-portal
Section: games
Priority: optional
Description: Mounted momentum arena shooter
 Ride a racing ostrich through four arenas, including the wider Coop XL.
 Race for airdrops, spar against bots or tackle solo courses and the Gorge Run.
 Share one screen with up to four players, play over a LAN or join internet
 rooms by code. Optional My Signet sign-in adds friends, invites and passes
 back to your room.
CONTROL
artifact="$stage.deb"
trap 'rm -rf -- "$stage"; rm -f -- "$artifact"' EXIT
dpkg-deb -Zzstd --root-owner-group --build "$stage" "$artifact"
mv -f -- "$artifact" "dist/pecking-order_${version}_amd64.deb"
