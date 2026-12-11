#!/usr/bin/env python3
"""Experiment only: remove the unused GPU backend from a verified upstream crate.

Do not publish this candidate without reviewing upstream licensing, the patch,
the generated workspace lockfile and all platform validation.
"""
import hashlib
import pathlib
import re
import tarfile
import tomllib

root = pathlib.Path.cwd()
lock = tomllib.loads((root / "Cargo.lock").read_text())
package, = [p for p in lock["package"] if p["name"] == "iced_renderer"]
assert package["version"] == "0.14.0"
assert package["source"] == "registry+https://github.com/rust-lang/crates.io-index"
archives = list((pathlib.Path.home() / ".cargo/registry/cache").glob("*/iced_renderer-0.14.0.crate"))
archive, = archives
assert hashlib.sha256(archive.read_bytes()).hexdigest() == package["checksum"]
vendor = root / "vendor"
vendor.mkdir(exist_ok=True)
crate = vendor / "iced_renderer-0.14.0"
assert not crate.exists()
with tarfile.open(archive, "r:gz") as source:
    assert all(m.name == crate.name or m.name.startswith(crate.name + "/") for m in source.getmembers())
    source.extractall(vendor, filter="data")
manifest = crate / "Cargo.toml"
original = manifest.read_text()
before = tomllib.loads(original)
assert before["dependencies"]["iced_wgpu"]["optional"]
assert before["features"]["wgpu"] == ["iced_wgpu/default"]
assert before["features"]["wgpu-bare"] == ["iced_wgpu"]
code, n = re.subn(r"(?m)^\[dependencies\.iced_wgpu\]\n(?:(?!\[).*\n)*", "", original)
assert n == 1
# Preserve the public feature names so upstream manifests still resolve, but
# refuse GPU activation at compile time. Leave all software features intact.
code, n = re.subn(r'(?m)^    "iced_wgpu\?/[^"]+",\n', "", code)
assert n == 3, n
code, n = re.subn(r'(?m)^(strict-assertions|web-colors|webgl|wgpu|wgpu-bare) = \["iced_wgpu[^"]*"\]$', r'\1 = []', code)
assert n == 5, n
after = tomllib.loads(code)
assert "iced_wgpu" not in after["dependencies"]
assert not any("iced_wgpu" in dep for deps in after["features"].values() for dep in deps)
manifest.write_text(code)
lib = crate / "src/lib.rs"
lib.write_text(lib.read_text() + '\n// LinkDrop software-only candidate: fail closed if GPU support is requested.\n#[cfg(any(feature = "wgpu", feature = "wgpu-bare", feature = "webgl", feature = "web-colors"))]\ncompile_error!("LinkDrop software-only renderer does not support GPU features");\n')
# Ignore the crate's own historical lockfile; it is not the application lock.
(crate / "Cargo.lock").unlink(missing_ok=True)
workspace = root / "Cargo.toml"
original_workspace = workspace.read_text()
assert "[patch." not in original_workspace
assert 'resolver = "2"' in original_workspace
workspace.write_text(original_workspace.replace('resolver = "2"', 'resolver = "2"\nexclude = ["vendor/iced_renderer-0.14.0"]') + '\n[patch.crates-io]\niced_renderer = { path = "vendor/iced_renderer-0.14.0" }\n')
(crate / "LINKDROP-PATCH.txt").write_text("Source: crates.io iced_renderer 0.14.0\nArchive SHA-256: " + package["checksum"] + "\nOnly changes: remove the optional iced_wgpu dependency and references, reject activation of GPU features, and omit upstream standalone lockfile.\n")
