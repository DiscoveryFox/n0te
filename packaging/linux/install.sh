#!/bin/sh
# Installs n0te (n0te Laptop / n0te Tablet) and n0te-sync for this user into ~/.local, as
# `make n0te-desktop n0te-sync` does from a source checkout. From the unpacked folder:
#
#   ./install.sh            install or update (restarts n0te-sync if it is running)
#   ./install.sh --enable   also start n0te-sync now and at every login
#
# The browser pane uses the system's WebKitGTK (webkit2gtk-4.1) if it is installed.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
prefix="${PREFIX:-$HOME/.local}"
config="${XDG_CONFIG_HOME:-$HOME/.config}"

install -Dm755 "$here/bin/n0te" "$prefix/bin/n0te"
install -Dm755 "$here/bin/n0te-sync" "$prefix/bin/n0te-sync"
install -Dm644 "$here/lib/n0te/libpdfium.so" "$prefix/lib/n0te/libpdfium.so"
install -Dm644 "$here/share/applications/n0te.desktop" "$prefix/share/applications/n0te.desktop"
install -Dm644 "$here/share/icons/hicolor/scalable/apps/n0te.svg" "$prefix/share/icons/hicolor/scalable/apps/n0te.svg"
install -Dm644 "$here/share/mime/packages/n0te.xml" "$prefix/share/mime/packages/n0te.xml"
install -Dm644 "$here/systemd/n0te-sync.service" "$config/systemd/user/n0te-sync.service"

command -v update-mime-database >/dev/null 2>&1 && update-mime-database "$prefix/share/mime" || true
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$prefix/share/applications" || true
command -v xdg-mime >/dev/null 2>&1 && xdg-mime default n0te.desktop application/x-n0te || true

if command -v systemctl >/dev/null 2>&1; then
	systemctl --user daemon-reload || true
	if [ "${1:-}" = "--enable" ]; then
		systemctl --user enable --now n0te-sync
	elif systemctl --user is-active --quiet n0te-sync; then
		systemctl --user restart n0te-sync
		echo "n0te-sync restarted"
	fi
fi
echo "n0te $(cat "$here/VERSION" 2>/dev/null || echo '?') installed in $prefix (start it with: n0te)"
