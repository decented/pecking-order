#!/usr/bin/env bash
# Cross-build the standalone 64-bit Windows game with its icon and version information.
set -euo pipefail
cd "$(dirname "$0")/.."
# The 600B council characters come from the characters submodule (git submodule update --init).
if [[ -z ${PECK_RIDER_PACK:-} && -f characters/roster.json ]]; then
    export PECK_RIDER_PACK="$(realpath characters)"
fi
version=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys;print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"]=="pecking-order"))')
mkdir -p target
stage=$(mktemp -d -p target win-stage.XXXXXX)
trap 'rm -rf -- "$stage"' EXIT
stage=$(realpath "$stage")
python3 - "$stage" <<'PY'
import io, sys
from pathlib import Path
import cairosvg
from PIL import Image
with Image.open(io.BytesIO(cairosvg.svg2png(url="assets/source/crest.svg"))) as art:
    art.thumbnail((240, 240), Image.Resampling.LANCZOS)
    badge = Image.new("RGBA", (256, 256))
    badge.alpha_composite(art.convert("RGBA"), ((256 - art.width) // 2, (256 - art.height) // 2))
    badge.save(Path(sys.argv[1]) / "game.ico", sizes=[(n,n) for n in (16,24,32,48,64,128,256)])
PY
cat > "$stage/game.rc" <<RC
1 ICON "$stage/game.ico"
1 VERSIONINFO
FILEVERSION ${version//./,},0
PRODUCTVERSION ${version//./,},0
FILEOS 0x40004
FILETYPE 1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904B0"
  BEGIN
   VALUE "ProductName", "Pecking Order"
   VALUE "FileDescription", "Pecking Order"
   VALUE "FileVersion", "$version"
   VALUE "ProductVersion", "$version"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END
101 RCDATA "$PWD/assets/fonts/OFL.txt"
RC
if [[ -f "${PECK_RIDER_PACK:-characters}/roster.json" ]]; then
    pack=$(realpath "${PECK_RIDER_PACK:-characters}")
    cat >> "$stage/game.rc" <<RC
102 RCDATA "$pack/credits/lead.json"
103 RCDATA "$pack/credits/second.json"
104 RCDATA "$pack/roster.json"
RC
    if [[ -f "$pack/LICENSE" ]]; then
        echo "105 RCDATA \"$pack/LICENSE\"" >> "$stage/game.rc"
    fi
fi
x86_64-w64-mingw32-windres --preprocessor=x86_64-w64-mingw32-gcc --preprocessor-arg=-E --preprocessor-arg=-xc -i "$stage/game.rc" -O coff -o "$stage/game.o"
cargo rustc --locked --release -j 3 --target x86_64-pc-windows-gnu -p pecking-order --bin pecking-order -- -C "link-arg=$stage/game.o"
mkdir -p dist
x86_64-w64-mingw32-strip -s -o "$stage/game.exe" target/x86_64-pc-windows-gnu/release/pecking-order.exe
cp "$stage/game.exe" "dist/Pecking-Order-$version-Windows-x64.exe"
# The installer adds a Start menu entry, an optional desktop shortcut and an uninstaller.
docs="$stage/docs"
mkdir -p "$docs"
install -m644 LICENSE "$docs/LICENSE.txt"
install -m644 assets/fonts/OFL.txt "$docs/Barlow-LICENSE.txt"
installer_options=()
if [[ -n ${pack:-} && -f "$pack/LICENSE" ]]; then
    install -m644 "$pack/LICENSE" "$docs/600B-Character-LICENSE.txt"
    installer_options+=(-DWITH_CHARACTER_LICENSE)
fi
makensis -WX -V2 "${installer_options[@]}" -DVERSION="$version" -DGAME="$stage/game.exe" -DICON="$stage/game.ico" -DDOCS="$docs" \
    -DOUT="$PWD/dist/Pecking-Order-$version-Windows-x64-Setup.exe" tools/windows-installer.nsi
# The no-install download: the game exe on its own, zipped.
rm -f "dist/Pecking-Order-$version-Windows-x64.zip"
(cd dist && zip -q -9 "Pecking-Order-$version-Windows-x64.zip" "Pecking-Order-$version-Windows-x64.exe")
