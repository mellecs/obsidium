#!/bin/sh
# Builds dist/Obsidium-<version>-x86_64.AppImage.
#
# Needs cargo-zigbuild and zig, to link against an old glibc so it runs on older systems, and
# appimagetool. APPIMAGETOOL and APPIMAGE_RUNTIME may point to downloaded copies.
set -eu
cd "$(dirname "$0")/.."
glibc=2.31
target=x86_64-unknown-linux-gnu
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
dir=target/AppDir

# Keep the paths of the building computer out of the binary.
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/obsidium"
cargo zigbuild --release --locked --target "$target.$glibc"
rm -rf "$dir"
install -Dm755 "target/$target/release/obsidium" "$dir/usr/bin/obsidium"
install -Dm644 assets/obsidium.desktop "$dir/usr/share/applications/obsidium.desktop"
install -Dm644 assets/obsidium.png "$dir/usr/share/icons/hicolor/512x512/apps/obsidium.png"
for f in LICENSE assets/fonts/*LICENSE.txt assets/Lucide-LICENSE.txt; do
    install -Dm644 "$f" "$dir/usr/share/doc/obsidium/$(basename "$f")"
done
cp assets/obsidium.desktop assets/obsidium.png "$dir/"
ln -s obsidium.png "$dir/.DirIcon"
ln -s usr/bin/obsidium "$dir/AppRun"

mkdir -p dist
out="dist/Obsidium-$version-x86_64.AppImage"
ARCH=x86_64 "${APPIMAGETOOL:-appimagetool}" --no-appstream \
    ${APPIMAGE_RUNTIME:+--runtime-file "$APPIMAGE_RUNTIME"} "$dir" "$out"
(cd dist && sha256sum "$(basename "$out")" > "$(basename "$out").sha256")
echo "$out"
