#!/usr/bin/env bash
# Builds n0te for Linux x64 on a GitHub runner (Ubuntu) and packs it: n0te (n0te Laptop and
# n0te Tablet, one program) and n0te-sync, with pdfium, the launcher entry, the icon, the .n0te
# file type, the user service and install.sh, as dist/n0te-<version>-linux-x64.tar.gz; then
# packages.sh makes the .deb, the .rpm and the AppImage from the same build.
#
#   packaging/linux/build.sh 0.48.0
#
# Used by .github/workflows/release.yml (every tag) and linux-release.yml (an existing release).
# Not meant for the laptop: building locally fills the disk; the laptop installs the archive.
set -euo pipefail
version="${1:?usage: $0 <version>}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

sudo apt-get update -q
sudo apt-get install -yq --no-install-recommends pkg-config libwayland-dev libxkbcommon-dev rpm
scripts/fetch-pdfium.sh linux-x64
cargo build --release --locked -p n0te-desktop -p n0te-sync

name="n0te-$version-linux-x64"
stage="$root/dist/$name"
rm -rf "$stage" && mkdir -p "$stage"
install -Dm755 target/release/n0te "$stage/bin/n0te"
install -Dm755 target/release/n0te-sync "$stage/bin/n0te-sync"
install -Dm644 third_party/pdfium/linux-x64/lib/libpdfium.so "$stage/lib/n0te/libpdfium.so"
install -Dm644 packaging/n0te.desktop "$stage/share/applications/n0te.desktop"
install -Dm644 packaging/n0te.svg "$stage/share/icons/hicolor/scalable/apps/n0te.svg"
install -Dm644 packaging/n0te-mime.xml "$stage/share/mime/packages/n0te.xml"
install -Dm644 packaging/n0te-sync.service "$stage/systemd/n0te-sync.service"
install -Dm755 packaging/linux/install.sh "$stage/install.sh"
install -Dm644 LICENSE "$stage/LICENSE"
install -Dm644 THIRD_PARTY_NOTICES.md "$stage/THIRD_PARTY_NOTICES.md"
mkdir -p "$stage/licenses/pdfium"
cp third_party/pdfium/linux-x64/LICENSE "$stage/licenses/pdfium/LICENSE"
cp -r third_party/pdfium/linux-x64/licenses/. "$stage/licenses/pdfium/"
mkdir -p "$stage/licenses/fonts" "$stage/licenses/formulas"
cp crates/desktop/fonts/*-OFL.txt "$stage/licenses/fonts/"
cp crates/desktop/typst/typst-assets-NOTICE.txt "$stage/licenses/formulas/typst-assets-NOTICE.txt"
cp crates/desktop/typst/mitex/LICENSE "$stage/licenses/formulas/MiTeX-LICENSE.txt"
echo "$version" > "$stage/VERSION"
tar -C "$root/dist" -czf "$root/dist/$name.tar.gz" "$name"
rm -rf "$stage"
"$root/packaging/linux/packages.sh" "$version"
