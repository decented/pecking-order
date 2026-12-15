#!/usr/bin/env bash
# Publish a built .deb to the Pecking Order apt repository on GitHub Pages.
#
#   tools/publish-apt.sh 0.9.41
#
# The repository lives on the gh-pages branch, served at
# https://decented.github.io/pecking-order/apt. It holds only the latest
# package, and the branch is replaced on each publish so its history stays
# small. The signing key stays outside the repository, in
# ~/.local/opt/peck-apt/gnupg (override with PECK_APT_GNUPG).
set -euo pipefail

version=${1:?usage: tools/publish-apt.sh VERSION}
root=$(cd "$(dirname "$0")/.." && pwd)
deb=$root/dist/pecking-order_${version}_amd64.deb
[ -f "$deb" ] || { echo "missing $deb: run tools/package.sh first" >&2; exit 1; }
[[ $(dpkg-deb --field "$deb" Package) == pecking-order &&
   $(dpkg-deb --field "$deb" Version) == "$version" &&
   $(dpkg-deb --field "$deb" Architecture) == amd64 ]] || {
    echo 'Package metadata does not match this release' >&2
    exit 1
}
# The release must have passed CI, balance probes included, on the commit its
# tag names (PECK_SKIP_CI_CHECK=1 only to republish an already checked build).
if [[ ${PECK_SKIP_CI_CHECK:-} != 1 ]]; then
    "$root/tools/release-check.sh" "$(git -C "$root" rev-list -n 1 "v$version")"
fi
export GNUPGHOME=${PECK_APT_GNUPG:-$HOME/.local/opt/peck-apt/gnupg}
# Existing installs trust this published primary key. Never select another
# key just because it appears first in the developer's keyring.
key=1DC08EA47BEA6E408D8888CE4891C0213B8DEB0F
gpg --batch --list-secret-keys "$key" >/dev/null
remote=$(git -C "$root" remote get-url origin)
expected=${PECK_APT_EXPECTED:-$(git ls-remote --exit-code "$remote" refs/heads/gh-pages | cut -f1)}
[[ $expected =~ ^[0-9a-f]{40}$ ]] || { echo 'Missing Pages revision' >&2; exit 1; }

site=$(mktemp -d)
trap 'rm -rf "$site"' EXIT
apt=$site/apt
mkdir -p "$apt/pool/main" "$apt/dists/stable/main/binary-amd64"
cp "$deb" "$apt/pool/main/"
gpg --export "$key" > "$apt/pecking-order.gpg"

(
    cd "$apt"
    apt-ftparchive packages pool > dists/stable/main/binary-amd64/Packages
    gzip -9kn dists/stable/main/binary-amd64/Packages
    apt-ftparchive \
        -o APT::FTPArchive::Release::Origin="Pecking Order" \
        -o APT::FTPArchive::Release::Label="Pecking Order" \
        -o APT::FTPArchive::Release::Suite=stable \
        -o APT::FTPArchive::Release::Codename=stable \
        -o APT::FTPArchive::Release::Architectures=amd64 \
        -o APT::FTPArchive::Release::Components=main \
        release dists/stable > dists/stable/Release
    gpg --batch --yes --local-user "$key" --clearsign \
        -o dists/stable/InRelease dists/stable/Release
    gpg --batch --yes --local-user "$key" --armor --detach-sign \
        -o dists/stable/Release.gpg dists/stable/Release
    gpgv --keyring "$apt/pecking-order.gpg" dists/stable/InRelease
    gpgv --keyring "$apt/pecking-order.gpg" dists/stable/Release.gpg dists/stable/Release
    grep -Fxq "SHA256: $(sha256sum "$deb" | cut -d' ' -f1)" dists/stable/main/binary-amd64/Packages
)

cat > "$site/index.html" <<'EOF'
<!DOCTYPE html>
<html lang="en"><meta charset="utf-8"><title>Pecking Order apt repository</title>
<body style="font-family:sans-serif;max-width:46em;margin:2em auto;line-height:1.5">
<h1>Pecking Order apt repository</h1>
<p>On Debian, Ubuntu or Linux Mint (64-bit), run this once. After that, new
versions of Pecking Order arrive through your normal software updates.</p>
<pre style="background:#eee;padding:1em;white-space:pre-wrap">curl -fsSL https://decented.github.io/pecking-order/apt/pecking-order.gpg | sudo tee /usr/share/keyrings/pecking-order.gpg > /dev/null
echo "deb [arch=amd64 signed-by=/usr/share/keyrings/pecking-order.gpg] https://decented.github.io/pecking-order/apt stable main" | sudo tee /etc/apt/sources.list.d/pecking-order.list
sudo apt update && sudo apt install pecking-order</pre>
<p><a href="https://github.com/decented/pecking-order">Source and other downloads</a></p>
</body></html>
EOF
touch "$site/.nojekyll"

git -C "$site" init -q -b gh-pages
git -C "$site" add -A
git -C "$site" -c user.name="$(git -C "$root" config user.name)" \
    -c user.email="$(git -C "$root" config user.email)" \
    commit -q -m "apt repository: pecking-order $version"
git -C "$site" push -q --force-with-lease="refs/heads/gh-pages:$expected" "$remote" gh-pages
echo "published pecking-order $version to the apt repository"
