#!/usr/bin/env bash
# Put a built `shellrs` binary into an AppImage.
#
#   packaging/linux/appimage.sh <binary> <version> <arch> <out-dir>
#
# <arch> is x86_64 or aarch64, the binary's architecture; it names the
# package (ShellRS-<version>-linux-<arch>.AppImage) and the runtime
# appimagetool puts in front of it.
#
# Needs appimagetool on the PATH (or APPIMAGETOOL), which uses the static
# type2 runtime: the AppImage runs without libfuse2, which Ubuntu 22.04 and
# later no longer install. The graphics stack (Vulkan, Mesa, Wayland, X) is
# the host's and is not bundled. The icon is assets/logo/shellrs.png.
set -euo pipefail

binary=$1
version=$2
arch=$3
out=$4

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
tool=${APPIMAGETOOL:-appimagetool}

# A package named for one architecture must hold that architecture's binary:
# the updater installs it on every machine of that name.
case "$arch" in
    x86_64) machine="x86-64" ;;
    aarch64) machine="ARM aarch64" ;;
    *)
        echo "error: unknown architecture $arch (x86_64 or aarch64)" >&2
        exit 1
        ;;
esac
described=$(file -b "$binary")
if [[ "$described" != *"$machine"* ]]; then
    echo "error: $binary is not an $arch binary: $described" >&2
    exit 1
fi

work=$(mktemp -d)
appdir="$work/ShellRS.AppDir"
mkdir -p "$appdir/usr/bin"
cp "$binary" "$appdir/usr/bin/shellrs"
chmod 755 "$appdir/usr/bin/shellrs"
cp "$here/shellrs.desktop" "$appdir/shellrs.desktop"
icon="$root/assets/logo/shellrs.png"
if [ ! -f "$icon" ]; then
    echo "error: $icon is missing; an AppImage needs an icon" >&2
    exit 1
fi
cp "$icon" "$appdir/shellrs.png"
# The executable itself is the entry point; the restart after an update
# starts $APPIMAGE again, so nothing here needs to survive it.
ln -s usr/bin/shellrs "$appdir/AppRun"

mkdir -p "$out"
target="$out/ShellRS-$version-linux-$arch.AppImage"
ARCH=$arch "$tool" --no-appstream "$appdir" "$target"
rm -rf "$work"
echo "$target"
