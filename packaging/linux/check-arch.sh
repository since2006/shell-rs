#!/usr/bin/env bash
# Fail unless <binary> is built for <arch>, x86_64 or aarch64.
#
#   packaging/linux/check-arch.sh <binary> <arch>
#
# A package named for one architecture must hold that architecture's
# binary: the updater installs it on every machine of that name.
set -euo pipefail

binary=$1
arch=$2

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
