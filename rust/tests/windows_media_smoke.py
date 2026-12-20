#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Run the real media pipeline on Windows or Unix against a Unicode loopback fixture."""
import functools
import http.server
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
from urllib.parse import quote

def tool(name):
    result = shutil.which(name)
    if not result:
        raise RuntimeError(f"Missing test dependency: {name}")
    return str(Path(result).absolute())

with tempfile.TemporaryDirectory(prefix="linkdrop-windows-") as directory:
    root = Path(directory)
    source = root / "source"
    source.mkdir()
    target = root / "Téléchargements 日本語"
    target.mkdir()
    name = "Café — 日本語.mp4"
    ffmpeg = tool("ffmpeg")
    ytdlp = tool("yt-dlp")
    subprocess.run(
        [ffmpeg, "-hide_banner", "-loglevel", "error", "-y",
         "-f", "lavfi", "-i", "testsrc2=size=160x96:rate=12",
         "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=44100",
         "-t", "2", "-threads", "1", "-c:v", "libx264",
         "-pix_fmt", "yuv420p", "-c:a", "aac", str(source / name)],
        check=True,
    )
    # Two video-only representations and separate audio force a real merge.
    subprocess.run(
        [ffmpeg, "-hide_banner", "-loglevel", "error", "-y", "-i", str(source / name),
         "-map", "0:v", "-map", "0:v", "-map", "0:a", "-c:v", "libx264",
         "-threads", "1", "-preset", "ultrafast", "-s:v:0", "640x360",
         "-s:v:1", "854x480", "-b:v:0", "400k", "-b:v:1", "800k", "-c:a", "copy",
         "-f", "dash", str(source / "quality.mpd")], check=True,
    )
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(source))
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as server:
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        env = os.environ.copy()
        env.update(LINKDROP_TEST_URL=f"http://127.0.0.1:{server.server_address[1]}/{quote(name)}",
                   LINKDROP_TEST_DASH=f"http://127.0.0.1:{server.server_address[1]}/quality.mpd",
                   LINKDROP_TEST_OUTPUT=str(target),
                   LINKDROP_TEST_FFMPEG=ffmpeg, LINKDROP_TEST_YTDLP=ytdlp)
        try:
            subprocess.run(
                ["cargo", "+1.100.1", "test", "--locked", "--manifest-path", "rust/Cargo.toml",
                 "-p", "linkdrop-core", "--test", "windows_media", "--", "--ignored", "--nocapture"],
                env=env, check=True, timeout=180,
            )
            def stream_value(path, stream, field):
                return int(subprocess.check_output(
                    [tool("ffprobe"), "-v", "error", "-select_streams", stream,
                     "-show_entries", f"stream={field}", "-of", "csv=p=0", str(path)],
                    text=True,
                ))

            mp3, = target.glob("*.mp3")
            if stream_value(mp3, "a:0", "bit_rate") != 192000:
                raise RuntimeError("Unexpected MP3 bitrate")
            heights = sorted(stream_value(path, "v:0", "height") for path in target.glob("*.mp4"))
            if heights != [96, 360]:
                raise RuntimeError(f"Unexpected MP4 heights: {heights}")
            print("Verified 192 kbps MP3 and 360p DASH merge")
        finally:
            server.shutdown()
            thread.join()
