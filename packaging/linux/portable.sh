#!/usr/bin/env bash
# Put a built `shellrs` binary into the Linux portable package.
#
#   packaging/linux/portable.sh <binary> <version> <arch> <out-dir>
#
# The package, ShellRS-<version>-linux-<arch>-portable.tar.gz, is a ShellRS
# folder holding `shellrs` and an empty `data` folder: a `data` folder next
# to the program is what makes a copy portable (src/app/paths.rs). It is
# both what a person downloads and what a portable copy updates from
# (src/update/install_portable.rs, which takes only files and folders
# inside ShellRS). Like the AppImage it bundles nothing else: the graphics
# stack is the host's. Needs GNU tar.
set -euo pipefail

binary=$1
version=$2
arch=$3
out=$4

here=$(cd "$(dirname "$0")" && pwd)
"$here/check-arch.sh" "$binary" "$arch"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/ShellRS/data"
install -m 755 "$binary" "$work/ShellRS/shellrs"

mkdir -p "$out"
target="$out/ShellRS-$version-linux-$arch-portable.tar.gz"
tar --format=gnu --owner=0 --group=0 --numeric-owner --sort=name \
    -C "$work" -czf "$target" ShellRS

# Exactly these: without `data` the copy is not portable, and anything but
# files and folders the updater refuses.
listed=$(tar -tzf "$target" | tr '\n' ' ')
if [ "$listed" != "ShellRS/ ShellRS/data/ ShellRS/shellrs " ]; then
    echo "error: the package holds: $listed" >&2
    exit 1
fi
echo "$target"
