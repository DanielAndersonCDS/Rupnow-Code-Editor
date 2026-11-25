#!/usr/bin/env bash
# Developer install for Linux: build from source and install for the current user (no root).
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release
install -Dm755 target/release/rupnow "$HOME/.local/bin/rupnow"
install -Dm644 assets/icon.png "$HOME/.local/share/icons/hicolor/512x512/apps/rupnow.png"
install -d "$HOME/.local/share/applications"
sed "s|@BIN@|$HOME/.local/bin/rupnow|" packaging/rupnow.desktop > "$HOME/.local/share/applications/rupnow.desktop"
command -v update-desktop-database >/dev/null && update-desktop-database "$HOME/.local/share/applications" || true
echo "Installed. Launch 'Rupnow' from your app menu, or run: rupnow"
