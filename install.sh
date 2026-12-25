#!/bin/sh
# Installs obsidianrust for the current user under ~/.local
set -eu
cd "$(dirname "$0")"
cargo build --release
install -Dm755 target/release/obsidianrust "$HOME/.local/bin/obsidianrust"
install -Dm644 assets/obsidianrust.svg "$HOME/.local/share/icons/hicolor/scalable/apps/obsidianrust.svg"
install -Dm644 assets/obsidianrust.desktop "$HOME/.local/share/applications/obsidianrust.desktop"
echo "Installed to ~/.local/bin/obsidianrust"
