#!/usr/bin/env bash
# Builds dist/rupnow_<version>_<arch>.deb from an already-built release binary.
#   cargo build --release && packaging/build-deb.sh
#   packaging/build-deb.sh path/to/rupnow     (use a specific binary)
set -euo pipefail
cd "$(dirname "$0")/.."

BIN="${1:-target/release/rupnow}"
[ -f "$BIN" ] || { echo "binary not found: $BIN (run: cargo build --release)"; exit 1; }
VERSION="$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)"
ARCH="$(dpkg --print-architecture)"
PKG="rupnow_${VERSION}_${ARCH}"
ROOT="dist/${PKG}"

rm -rf "$ROOT"
install -Dm755 "$BIN"                    "$ROOT/usr/bin/rupnow"
install -Dm644 assets/icon.png           "$ROOT/usr/share/icons/hicolor/512x512/apps/rupnow.png"
install -d "$ROOT/usr/share/applications"
sed 's|@BIN@|rupnow|' packaging/rupnow.desktop > "$ROOT/usr/share/applications/rupnow.desktop"
chmod 644 "$ROOT/usr/share/applications/rupnow.desktop"

install -d "$ROOT/DEBIAN"
SIZE="$(du -sk "$ROOT/usr" | cut -f1)"
cat > "$ROOT/DEBIAN/control" <<CTL
Package: rupnow
Version: ${VERSION}
Section: devel
Priority: optional
Architecture: ${ARCH}
Installed-Size: ${SIZE}
Maintainer: Rupnow <rupnow@localhost>
Depends: libc6 (>= 2.31)
Recommends: build-essential, python3, python3-venv, python3-pip, curl, ca-certificates, rustc, cargo, xdg-desktop-portal-gtk | xdg-desktop-portal-gnome | xdg-desktop-portal-kde | xdg-desktop-portal, libgl1, libxkbcommon0, libwayland-client0
Description: Light, fast code editor for Rust, C and Python
 One-button build and run for Rust, C and Python, with a Catppuccin theme.
 Python imports are installed automatically into a private virtualenv.
 Installing this package also installs a C compiler, Python and Rust
 (via Recommends, which apt installs by default).
CTL

cat > "$ROOT/DEBIAN/postinst" <<'PST'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache  >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
exit 0
PST
chmod 755 "$ROOT/DEBIAN/postinst"

dpkg-deb --build --root-owner-group "$ROOT" "dist/${PKG}.deb" >/dev/null
echo "built dist/${PKG}.deb"
