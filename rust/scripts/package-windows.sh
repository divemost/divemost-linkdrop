#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Package the Rust Windows x64 binary with NSIS 3 on Linux.
set -euo pipefail
binary=$(realpath "${1:?Usage: package-windows.sh path/to/Linkdrop.exe output-directory}")
mkdir -p "${2:?Missing output directory}"
out=$(realpath "$2")
cd "$(dirname "$0")/.."
version=$(awk -F '"' '/^version = /{print $2; exit}' linkdrop-desktop/Cargo.toml)
[[ $version =~ ^([0-9]+\.[0-9]+\.[0-9]+)(-[a-z]+\.([0-9]+))?$ ]]
numeric="${BASH_REMATCH[1]}.${BASH_REMATCH[3]:-0}"
file -b "$binary" | grep -q 'PE32+ executable.*(GUI).*x86-64' || {
    echo 'Expected a Windows x64 GUI executable.' >&2
    exit 1
}
install -m 755 "$binary" "$out/Linkdrop.exe"
cp README.md "$out/README.txt"
cp ../LICENSE ../THIRD-PARTY-NOTICES.md Cargo.lock "$out/"
setup="Linkdrop-$version-Rust-Windows-x64-Setup.exe"
makensis -V2 -WX "-DVERSION=$version" "-DFILEVERSION=$numeric" "-DSTAGE=$out" \
    "-DOUTFILE=$out/$setup" installer/Linkdrop.nsi
(cd "$out" && sha256sum Linkdrop.exe "$setup" > SHA256SUMS.txt)
