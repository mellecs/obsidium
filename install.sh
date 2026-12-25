#!/bin/sh
# Installs Obsidium for the current user under ~/.local
set -eu
cd "$(dirname "$0")"
cargo build --release
install -Dm755 target/release/obsidium "$HOME/.local/bin/obsidium"
install -Dm644 assets/obsidium.png "$HOME/.local/share/icons/hicolor/512x512/apps/obsidium.png"
install -Dm644 assets/obsidium.desktop "$HOME/.local/share/applications/obsidium.desktop"
echo "Installed to ~/.local/bin/obsidium"
