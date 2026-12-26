#!/usr/bin/env bash
# Makes the AppImage, the plain program and their checksums out of target/release/Mystify.
# The names have to match `asset_name` in crates/mystify/src/updater.rs.
# Set APPIMAGE_RUNTIME to a runtime that is already on disk to package without a download.
set -euo pipefail

runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)
binary=$root/target/release/Mystify
out=$root/dist/linux
plain=Mystify-$version-linux-x86_64
appimage=Mystify-$version-x86_64.AppImage

# Distributions ship different versions of OpenSSL, so a download can't rely on theirs.
if readelf -d "$binary" | grep -Eq 'NEEDED.*lib(ssl|crypto)'; then
  echo "Build with --features vendored-tls first: this one needs the OpenSSL of this computer." >&2
  exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$out"

runtime=${APPIMAGE_RUNTIME:-}
if [ -z "$runtime" ]; then
  runtime=$work/runtime
  curl -fsSL --retry 3 -o "$runtime" "$runtime_url"
fi
echo "$runtime_sha256  $runtime" | sha256sum -c --quiet

app=$work/AppDir
install -Dm755 "$binary" "$app/usr/bin/Mystify"
install -Dm644 "$root/assets/linux/mystify.desktop" "$app/usr/share/applications/mystify.desktop"
install -Dm644 "$root/assets/logo-256.png" "$app/usr/share/icons/hicolor/256x256/apps/mystify.png"
install -Dm644 "$root/LICENSE" "$app/usr/share/licenses/mystify/LICENSE"
install -Dm644 "$root/crates/mystify-core/src/playplay/data/NOTICE.md" "$app/usr/share/licenses/mystify/NOTICE-playplay.md"
install -Dm644 "$root/crates/mystify-core/src/readings/data/NOTICE.md" "$app/usr/share/licenses/mystify/NOTICE-readings.md"
ln -s usr/bin/Mystify "$app/AppRun"
ln -s usr/share/applications/mystify.desktop "$app/mystify.desktop"
ln -s usr/share/icons/hicolor/256x256/apps/mystify.png "$app/mystify.png"
ln -s mystify.png "$app/.DirIcon"

# An AppImage is the runtime with a squashfs image of the folder behind it.
mksquashfs "$app" "$work/image" -root-owned -noappend -comp zstd -quiet -no-progress
cat "$runtime" "$work/image" > "$out/$appimage"
chmod 755 "$out/$appimage"
install -m755 "$binary" "$out/$plain"

(cd "$out" && sha256sum "$appimage" "$plain" > SHA256SUMS.txt)
ls -l "$out"
