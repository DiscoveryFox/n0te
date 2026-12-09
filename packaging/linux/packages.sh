#!/usr/bin/env bash
# Packs the Linux build (after build.sh) three more ways, into dist/:
#   n0te-<version>-linux-amd64.deb       Ubuntu, Debian, Mint …  (sudo apt install ./n0te-….deb)
#   n0te-<version>-linux-x86_64.rpm      openSUSE, Fedora …      (sudo zypper install ./n0te-….rpm)
#   n0te-<version>-linux-x86_64.AppImage any distribution, no install (n0te; "… sync" runs n0te-sync)
# The packages put n0te in /usr/bin (pdfium in /usr/lib/n0te, where n0te looks next to itself)
# and n0te-sync's user service in /usr/lib/systemd/user (systemctl --user enable --now n0te-sync).
# The AppImage is built with appimagetool and the AppImage runtime, both pinned by SHA-256.
set -euo pipefail
version="${1:?usage: $0 <version>}"
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
dist="$root/dist"
work="$dist/work"
rm -rf "$work" && mkdir -p "$work"

APPIMAGETOOL_URL="https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage"
APPIMAGETOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
RUNTIME_URL="https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64"
RUNTIME_SHA256="2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"

summary="Handwritten notebooks on the laptop and the tablet"
about="n0te Laptop and n0te Tablet (one program, n0te): read, type, search and export the notebooks
written on the tablet, live with it, PDFs, graphs, formulas; and n0te-sync, which keeps them in
step with the tablet and guests. The browser pane uses WebKitGTK (webkit2gtk-4.1) if installed."

# The files as a system package lays them out, under $1.
lay_out() {
	local r="$1"
	install -Dm755 target/release/n0te "$r/usr/bin/n0te"
	install -Dm755 target/release/n0te-sync "$r/usr/bin/n0te-sync"
	install -Dm644 third_party/pdfium/linux-x64/lib/libpdfium.so "$r/usr/lib/n0te/libpdfium.so"
	install -Dm644 packaging/n0te.desktop "$r/usr/share/applications/n0te.desktop"
	install -Dm644 packaging/n0te.svg "$r/usr/share/icons/hicolor/scalable/apps/n0te.svg"
	install -Dm644 packaging/n0te-mime.xml "$r/usr/share/mime/packages/n0te.xml"
	mkdir -p "$r/usr/lib/systemd/user"
	sed -e 's#^ExecStart=.*#ExecStart=/usr/bin/n0te-sync#' -e 's#^Documentation=.*#Documentation=https://github.com/DiscoveryFox/n0te#' \
		packaging/n0te-sync.service > "$r/usr/lib/systemd/user/n0te-sync.service"
	chmod 644 "$r/usr/lib/systemd/user/n0te-sync.service"
	local lic="$r/usr/share/licenses/n0te"
	install -Dm644 LICENSE "$lic/LICENSE"
	install -Dm644 THIRD_PARTY_NOTICES.md "$lic/THIRD_PARTY_NOTICES.md"
	mkdir -p "$lic/pdfium" "$lic/fonts" "$lic/formulas"
	cp third_party/pdfium/linux-x64/LICENSE "$lic/pdfium/LICENSE"
	cp -r third_party/pdfium/linux-x64/licenses/. "$lic/pdfium/"
	cp crates/desktop/fonts/*-OFL.txt "$lic/fonts/"
	cp crates/desktop/typst/typst-assets-NOTICE.txt "$lic/formulas/"
	cp crates/desktop/typst/mitex/LICENSE "$lic/formulas/MiTeX-LICENSE.txt"
}

# --- .deb ----------------------------------------------------------------------------------------
deb="$work/deb"
lay_out "$deb"
mkdir -p "$deb/usr/share/doc/n0te"
cp LICENSE "$deb/usr/share/doc/n0te/copyright"
mkdir -p "$deb/DEBIAN"
{
	echo "Package: n0te"
	echo "Version: ${version/-/\~}"
	echo "Section: text"
	echo "Priority: optional"
	echo "Architecture: amd64"
	echo "Maintainer: DiscoveryFox <DiscoveryFox@users.noreply.github.com>"
	echo "Depends: libc6 (>= 2.35), libgcc-s1"
	echo "Recommends: libwebkit2gtk-4.1-0, libxkbcommon0, libwayland-client0"
	echo "Installed-Size: $(du -sk --exclude=DEBIAN "$deb" | cut -f1)"
	echo "Homepage: https://github.com/DiscoveryFox/n0te"
	echo "Description: $summary"
	echo "$about" | sed 's/^/ /'
} > "$deb/DEBIAN/control"
dpkg-deb --build --root-owner-group "$deb" "$dist/n0te-$version-linux-amd64.deb"

# --- .rpm ----------------------------------------------------------------------------------------
rpmroot="$work/rpmroot"
lay_out "$rpmroot"
rpmver="${version%%-*}"
if [[ "$version" == *-* ]]; then rpmrel="0.${version#*-}"; rpmrel="${rpmrel//-/.}"; else rpmrel=1; fi
spec="$work/n0te.spec"
cat > "$spec" <<SPEC
%global debug_package %{nil}
%global __os_install_post %{nil}
%define _build_id_links none
Name:           n0te
Version:        $rpmver
Release:        $rpmrel
Summary:        $summary
License:        LicenseRef-n0te
URL:            https://github.com/DiscoveryFox/n0te
BuildArch:      x86_64
AutoReqProv:    no
Requires:       glibc >= 2.35
Recommends:     (libwebkit2gtk-4_1-0 or webkit2gtk4.1)

%description
$about

%install
cp -a $rpmroot/. %{buildroot}/

%post
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || :
command -v update-mime-database >/dev/null 2>&1 && update-mime-database /usr/share/mime || :

%postun
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || :
command -v update-mime-database >/dev/null 2>&1 && update-mime-database /usr/share/mime || :

%files
/usr/bin/n0te
/usr/bin/n0te-sync
%dir /usr/lib/n0te
/usr/lib/n0te/libpdfium.so
/usr/share/applications/n0te.desktop
/usr/share/icons/hicolor/scalable/apps/n0te.svg
/usr/share/mime/packages/n0te.xml
/usr/lib/systemd/user/n0te-sync.service
/usr/share/licenses/n0te
SPEC
rpmbuild -bb --define "_topdir $work/rpm" "$spec"
cp "$work"/rpm/RPMS/x86_64/n0te-*.rpm "$dist/n0te-$version-linux-x86_64.rpm"

# --- AppImage ------------------------------------------------------------------------------------
fetch() { # url sha256 file
	curl -fsSL --retry 3 -o "$3" "$1"
	echo "$2  $3" | sha256sum -c -
}
fetch "$APPIMAGETOOL_URL" "$APPIMAGETOOL_SHA256" "$work/appimagetool"
fetch "$RUNTIME_URL" "$RUNTIME_SHA256" "$work/runtime"
chmod +x "$work/appimagetool"
app="$work/n0te.AppDir"
install -Dm755 target/release/n0te "$app/usr/bin/n0te"
install -Dm755 target/release/n0te-sync "$app/usr/bin/n0te-sync"
install -Dm644 third_party/pdfium/linux-x64/lib/libpdfium.so "$app/usr/lib/n0te/libpdfium.so"
install -Dm644 packaging/n0te.svg "$app/usr/share/icons/hicolor/scalable/apps/n0te.svg"
install -Dm644 packaging/n0te-mime.xml "$app/usr/share/mime/packages/n0te.xml"
cp -r "$rpmroot/usr/share/licenses" "$app/usr/share/"
install -Dm644 packaging/n0te.desktop "$app/n0te.desktop"
install -Dm644 packaging/n0te.svg "$app/n0te.svg"
ln -s n0te.svg "$app/.DirIcon"
cat > "$app/AppRun" <<'RUN'
#!/bin/sh
# n0te's AppImage: n0te itself; "sync" as the first argument runs n0te-sync instead.
here="$(dirname "$(readlink -f "$0")")"
case "${1:-}" in
	sync|--sync) shift; exec "$here/usr/bin/n0te-sync" "$@" ;;
esac
exec "$here/usr/bin/n0te" "$@"
RUN
chmod 755 "$app/AppRun"
ARCH=x86_64 "$work/appimagetool" --appimage-extract-and-run --no-appstream --runtime-file "$work/runtime" "$app" "$dist/n0te-$version-linux-x86_64.AppImage"

rm -rf "$work"
ls -la "$dist"
