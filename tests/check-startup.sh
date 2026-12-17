#!/bin/bash
# SPDX-License-Identifier: GPL-3.0-or-later
# Run from the checkout on a headless Debian host. Never distribute this Mono build.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
export HOME="$work/home" XDG_CONFIG_HOME="$work/home/.config" XDG_DATA_HOME="$work/home/.local/share"
export UI_TEST_DIR="$work"
mkdir -p "$HOME/Downloads" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$work/tools" bin/screenshots
mcs -main:StartupTest -out:"$work/StartupTest.exe" -r:System.Drawing -r:System.Windows.Forms -r:System.Security \
    -win32icon:Linkdrop.ico -resource:Linkdrop.png,Linkdrop.logo.png \
    Linkdrop.cs ToolWindow.cs CookieFile.cs BrowserProfiles.cs Theme.cs Controls.cs LogScroll.cs OperationSupport.cs tests/StartupTest.cs

# Keep the real process/notification path, with deterministic, offline tool responses.
cat > "$work/tools/yt-dlp.exe" <<'STUB'
#!/bin/sh
case "$*" in
    *--version*)
        while [ ! -f "$UI_TEST_DIR/$SCENARIO.ready" ]; do sleep 0.05; done
        echo '2026.01.01' ;;
    *) echo started >> "$UI_TEST_DIR/$SCENARIO.runs" ;;
esac
STUB
printf '%s\n' '#!/bin/sh' 'echo "ffmpeg version 7.1"' > "$work/tools/ffmpeg.exe"
printf '%s\n' '#!/bin/sh' 'test "$SCENARIO" != missing' > "$work/tools/ffprobe.exe"
for name in winget node deno; do
    printf '%s\n' '#!/bin/sh' 'exit 1' > "$work/tools/$name.exe"
done
chmod +x "$work/tools/"*.exe
for scenario in startup cancel missing queue; do
    SCENARIO=$scenario timeout 20 xvfb-run -a -s '-screen 0 1280x900x24 -dpi 96' mono "$work/StartupTest.exe"
done
