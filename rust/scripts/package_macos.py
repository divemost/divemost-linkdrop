#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Package a native macOS build; no Developer ID credentials needed."""
import argparse
import pathlib
import plistlib
import shutil
import subprocess
import tempfile
import tomllib

ROOT = pathlib.Path(__file__).resolve().parents[2]

def run(*args):
    subprocess.run([str(x) for x in args], check=True)

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=pathlib.Path)
    parser.add_argument("output", type=pathlib.Path)
    parser.add_argument("--arch", required=True, choices=["arm64", "x86_64"])
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    actual_arch = subprocess.check_output(["lipo", "-archs", str(binary)], text=True).strip()
    if actual_arch != args.arch:
        raise SystemExit(f"Expected {args.arch}, got {actual_arch}")
    manifest = ROOT / "rust/linkdrop-desktop/Cargo.toml"
    version = tomllib.loads(manifest.read_text())["package"]["version"]
    core_version = version.split("-", 1)[0]
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    app = output / "Linkdrop.app"
    # Never overwrite an existing bundle.
    if app.exists():
        raise SystemExit(f"Bundle already exists: {app}")
    contents = app / "Contents"
    resources = contents / "Resources"
    executable = contents / "MacOS" / "Linkdrop"
    executable.parent.mkdir(parents=True)
    resources.mkdir()
    shutil.copy2(binary, executable)
    executable.chmod(0o755)
    with tempfile.TemporaryDirectory(prefix="linkdrop-icon-") as tmp:
        iconset = pathlib.Path(tmp) / "Linkdrop.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            for scale, suffix in ((1, ""), (2, "@2x")):
                pixels = size * scale
                run("sips", "-z", pixels, pixels, ROOT / "Linkdrop.png",
                    "--out", iconset / f"icon_{size}x{size}{suffix}.png")
        run("iconutil", "-c", "icns", iconset, "-o", resources / "Linkdrop.icns")
    info = {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "Linkdrop",
        "CFBundleExecutable": "Linkdrop",
        "CFBundleIconFile": "Linkdrop.icns",
        "CFBundleIdentifier": "net.divemost.linkdrop",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "Linkdrop",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": core_version,
        "CFBundleVersion": (ROOT / "rust/BUILD_NUMBER").read_text().strip(),
        "CFBundleGetInfoString": f"Linkdrop {version}",
        "LinkdropVersion": version,
        "LSMinimumSystemVersion": "13.0",
        "NSHighResolutionCapable": True,
    }
    with (contents / "Info.plist").open("wb") as file:
        plistlib.dump(info, file)
    run("plutil", "-lint", contents / "Info.plist")
    for filename in ("LICENSE", "THIRD-PARTY-NOTICES.md"):
        shutil.copy2(ROOT / filename, resources / filename)
    shutil.copy2(ROOT / "rust/README.md", resources / "README.md")
    # Ad-hoc signing is development signing, not Gatekeeper distribution trust.
    run("codesign", "--force", "--sign", "-", app)
    run("codesign", "--verify", "--strict", "--verbose=2", app)
    archive = output / f"Linkdrop-{version}-macOS-{args.arch}.zip"
    run("ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", app, archive)
    print(f"Packaged {archive}")

if __name__ == "__main__":
    main()
