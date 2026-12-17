#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Native Linux GUI smoke test on an isolated X11 display.

Uses real yt-dlp, FFmpeg and Deno. The only media is two locally generated
MP4 files served over loopback. No accounts, cookies or external media sites.
Screenshots are evidence for manual visual review, not pixel-golden assertions.
"""
import contextlib
import functools
import http.server
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time

binary = Path(sys.argv[1]).resolve()
evidence = Path(sys.argv[2]).resolve()
evidence.mkdir(parents=True, exist_ok=True)

def cmd(*args, **kwargs):
    return subprocess.check_output([str(a) for a in args], text=True, **kwargs).strip()

def wait_for(description, check, seconds=45):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        try:
            result = check()
            if result:
                print(f"PASS: {description}", flush=True)
                return result
        except (OSError, ValueError, subprocess.CalledProcessError):
            pass
        time.sleep(0.25)
    raise RuntimeError(f"Timed out: {description}")

def x(*args):
    return cmd("xdotool", *args, stderr=subprocess.DEVNULL)

def window_id(proc):
    if proc.poll() is not None:
        raise RuntimeError(f"Linkdrop exited with code {proc.returncode}")
    result = x("search", "--onlyvisible", "--pid", proc.pid, "--name", "^Linkdrop ")
    return result.splitlines()[-1] if result else None

def activate(win):
    x("windowactivate", "--sync", win)
    time.sleep(0.2)

def geometry(win):
    fields = dict(line.split("=", 1) for line in x("getwindowgeometry", "--shell", win).splitlines() if "=" in line)
    return int(fields["WIDTH"]), int(fields["HEIGHT"])

def click(win, px, py):
    activate(win)
    x("mousemove", "--window", win, px, py, "click", "1")
    time.sleep(0.2)

def capture(win, name):
    time.sleep(0.7)
    cmd("import", "-window", win, evidence / (name + ".png"))
    print(f"Captured {name}.png", flush=True)

def launch(env, name):
    log = (evidence / (name + ".log")).open("wb")
    try:
        proc = subprocess.Popen([str(binary)], env=env, stdout=log, stderr=subprocess.STDOUT)
    finally:
        log.close()
    return proc

def close(proc, win):
    activate(win)
    x("key", "alt+F4")
    proc.wait(timeout=12)
    if proc.returncode != 0:
        raise RuntimeError(f"Linkdrop returned {proc.returncode} during normal close")
    print("PASS: clean GUI shutdown", flush=True)

def inspect_media(folder):
    results = sorted(folder.glob("*.mp4"))
    if len(results) != 2 or any(folder.glob("*.part")):
        return None
    for result in results:
        streams = json.loads(cmd("ffprobe", "-v", "error", "-show_entries",
                                 "stream=codec_type", "-of", "json", result))["streams"]
        if not {"video", "audio"}.issubset({stream["codec_type"] for stream in streams}):
            return None
    return results

with tempfile.TemporaryDirectory(prefix="linkdrop-linux-test-") as directory:
    root = Path(directory)
    home, config, downloads, media = (root / n for n in ("home", "config", "downloads", "media"))
    for d in (home, config, downloads, media, root / "data", root / "cache", root / "runtime"):
        d.mkdir()
    (root / "runtime").chmod(0o700)
    # An explicit XDG download location avoids runner-specific user-dir defaults.
    (config / "user-dirs.dirs").write_text(f'XDG_DOWNLOAD_DIR="{downloads}"\n')
    env = os.environ.copy()
    env.update(HOME=str(home), XDG_CONFIG_HOME=str(config), XDG_DATA_HOME=str(root / "data"),
               XDG_CACHE_HOME=str(root / "cache"), XDG_RUNTIME_DIR=str(root / "runtime"),
               XDG_SESSION_TYPE="x11", ICED_BACKEND="tiny-skia", RUST_BACKTRACE="1")
    env.pop("WAYLAND_DISPLAY", None)
    # Fresh configuration: no approval records or preconfigured tools.
    # Detect actual installed executables using the same path as normal users.
    selected = [shutil.which(name) for name in ("yt-dlp", "ffmpeg", "ffprobe", "deno")]
    if not all(selected):
        raise RuntimeError("Required CI fixture tools unavailable")
    # Generate the media independently of Linkdrop, with both audio and video.
    cmd("ffmpeg", "-hide_banner", "-loglevel", "error", "-y",
        "-f", "lavfi", "-i", "testsrc2=size=160x96:rate=12",
        "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100",
        "-t", "2", "-threads", "1", "-c:v", "libx264", "-pix_fmt", "yuv420p",
        "-c:a", "aac", "-movflags", "+faststart", media / "first.mp4")
    shutil.copyfile(media / "first.mp4", media / "second.mp4")
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(media))
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    proc = None
    win = None
    try:
        proc = launch(env, "first-launch")
        win = wait_for("native X11 window mapped", lambda: window_id(proc))
        def setup_file():
            for path in config.rglob("settings.json"):
                if json.loads(path.read_text()).get("setup_complete"):
                    return path
            return None
        settings = wait_for("real dependencies verified; first-run completion persisted", setup_file, 90)
        if list(root.rglob("executable-approvals")):
            raise RuntimeError("Automatic discovery must not create approval records")
        capture(win, "01-main-first-launch")
        width, height = geometry(win)
        if width < 700 or height < 480:
            raise RuntimeError(f"Unexpected desktop size: {width} x {height}")
        # The approved compact main layout places the URL field beneath the
        # title/subtitle at roughly 150 logical pixels from the top (96 DPI).
        # Use the actual GUI and submit via Enter, not an internal test hook.
        click(win, 170, 150)
        port = server.server_address[1]
        links = f"http://127.0.0.1:{port}/first.mp4,http://127.0.0.1:{port}/second.mp4"
        x("type", "--clearmodifiers", "--delay", "1", "--", links)
        x("key", "Return")
        files = wait_for("two real GUI-initiated downloads contain video and audio",
                         lambda: inspect_media(downloads), 90)
        print("Verified output: " + ", ".join(p.name for p in files), flush=True)
        capture(win, "02-download-complete")
        click(win, 95, 366)
        capture(win, "09-normal-details")
        click(win, 95, 285)
        # Maximize the actual window and inspect both disclosure states.
        # The compact content is centered inside the larger viewport.
        activate(win)
        cmd("wmctrl", "-ir", hex(int(win)), "-b", "add,maximized_vert,maximized_horz")
        wait_for("maximized window", lambda: geometry(win)[0] > width)
        wide, tall = geometry(win)
        capture(win, "06-maximized-collapsed")
        cap = min(1120, 880 + max(0, wide - 1920) * 0.2)
        left = int((wide - min(wide, cap)) / 2)
        click(win, left + 95, 366)
        capture(win, "07-maximized-details")
        click(win, left + 95, 366)
        capture(win, "08-maximized-recollapsed")
        # Return to normal size before continuing the existing settings test.
        cmd("wmctrl", "-ir", hex(int(win)), "-b", "remove,maximized_vert,maximized_horz")
        wait_for("restored window", lambda: geometry(win)[0] == width)
        main = win
        click(main, width - 43, 45)
        win = wait_for("separate settings window", lambda: x("search", "--onlyvisible", "--pid", proc.pid, "--name", "Settings$").splitlines()[-1])
        activate(win)
        capture(win, "03-settings")
        if geometry(win) != (860, 832):
            raise RuntimeError(f"Unexpected Settings size: {geometry(win)}")
        x("mousemove", "--window", win, 260, 340, "click", "--repeat", 8, "5")
        capture(win, "10-advanced")
        click(win, 230, 29)
        capture(win, "11-dependencies")
        click(win, 360, 29)
        capture(win, "12-about")
        click(win, geometry(win)[0] - 25, 30)
        win = main
        close(proc, win)
        proc = None
        win = None
        # Force the dark theme through the saved settings for a repeatable
        # second capture. Scroll over the appearance picker before saving.
        data = json.loads(settings.read_text())
        data["theme"] = "Dark"
        # Empty test files are sufficient for discovery. Never open a real browser profile.
        for browser in (".mozilla/firefox", ".librewolf"):
            profile = home / browser / "abc12345.default"
            profile.mkdir(parents=True)
            (profile / "cookies.sqlite").touch()
            (profile.parent / "profiles.ini").write_text(
                "[Profile0]\nName=Personal\nIsRelative=1\nPath=abc12345.default\n")
        data["sign_in"] = "Use my browser"
        data["credential_path"] = str(profile)  # LibreWolf, not the first result
        settings.write_text(json.dumps(data))
        proc = launch(env, "restart-dark")
        win = wait_for("native window after restart", lambda: window_id(proc))
        time.sleep(3)
        if not json.loads(settings.read_text()).get("setup_complete"):
            raise RuntimeError("First-run setup marker was not preserved")
        capture(win, "04-dark-restart")
        width, _ = geometry(win)
        main = win
        click(main, width - 43, 45)
        win = wait_for("separate settings window", lambda: x("search", "--onlyvisible", "--pid", proc.pid, "--name", "Settings$").splitlines()[-1])
        activate(win)
        capture(win, "05-dark-settings")
        x("mousemove", "--window", win, 560, 126, "click", "--repeat", 3, "5")
        capture(win, "13-dark-cookies")
        click(win, 230, 29)
        capture(win, "14-dark-dependencies")
        click(win, 360, 29)
        capture(win, "15-dark-about")
        width, height = geometry(win)
        click(win, width - 80, height - 34)
        wait_for("settings closed after Save", lambda: not x("search", "--onlyvisible", "--pid", proc.pid, "--name", "Linkdrop").count("\n"))
        if json.loads(settings.read_text())["theme"] != "Dark":
            raise RuntimeError("Scrolling over Appearance changed the theme")
        win = main
        close(proc, win)
        proc = None
        print("Linux GUI smoke checks completed.", flush=True)
    except Exception:
        if win and proc and proc.poll() is None:
            with contextlib.suppress(Exception):
                capture(win, "failure")
        raise
    finally:
        if proc and proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        server.shutdown()
        server.server_close()
