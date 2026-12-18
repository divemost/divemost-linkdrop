#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Exercise the compiled desktop app and capture real X11 windows on a headless host.
set -euo pipefail
out=$(realpath -m "${1:-linkdrop-screenshots}")
mkdir -p "$out"
cd "$(dirname "$0")/.."
cargo build --locked -p linkdrop-desktop
target=$(cargo metadata --locked --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')
xvfb-run -a -s '-screen 0 1920x1080x24 -dpi 96' dbus-run-session -- bash -ec '
    openbox > "$2/window-manager.log" 2>&1 &
    sleep 1
    python3 -u tests/linux_gui_smoke.py "$1" "$2"
' linkdrop "$target/debug/Linkdrop" "$out"
