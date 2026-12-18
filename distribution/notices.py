# SPDX-License-Identifier: GPL-3.0-or-later
"""Build the Beta 2 third-party notices from the published Beta 1 notices.

Beta 1 built Windows x64 with MinGW (x86_64-pc-windows-gnu); Beta 2 builds it
with MSVC (x86_64-pc-windows-msvc). The Rust dependency graph is otherwise
unchanged, so this swaps that target in the crate inventory, removes what only
the MinGW build used, and adds crates only the MSVC build uses, copying their
license files from the crate sources. Fails on anything unexpected.

Usage: notices.py BETA1_ZIP MSVC_TREE METADATA_JSON CARGO_LOCK REGISTRY_SRC VERSION SOURCE_SHA OUT_ZIP
  MSVC_TREE: `cargo tree --target x86_64-pc-windows-msvc --edges normal,build --prefix none -f '{p}'`
"""
import csv
import io
import json
import re
import sys
import tomllib
import zipfile
from pathlib import Path

GNU, MSVC = "x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc"
MINGW_FILES = {
    "windows/mingw-w64-common.txt",
    "windows/gcc-mingw-w64-x86-64-posix-runtime.txt",
    "rust/licenses/GCC-exception-3.1.txt",
}
LICENSE_FILE = re.compile(r"(?i)^(licen[cs]e|copying|copyright|notice)([-_.].*)?$")
# Fixed timestamp so the archive depends only on its contents.
STAMP = (2026, 1, 1, 0, 0, 0)


def main(beta1, tree, metadata, lock, registry, version, sha, out):
    msvc = set()
    for line in Path(tree).read_text().splitlines():
        parts = line.split()
        if len(parts) >= 2 and parts[1].startswith("v"):
            msvc.add((parts[0], parts[1][1:]))
    if not msvc:
        sys.exit("Empty MSVC dependency tree")
    packages = {(p["name"], p["version"]): p for p in json.loads(Path(metadata).read_text())["packages"]}
    checksums = {(p["name"], p["version"]): p.get("checksum") for p in tomllib.loads(Path(lock).read_text())["package"]}

    src = zipfile.ZipFile(beta1)
    rows = list(csv.reader(io.StringIO(src.read("crates.csv").decode())))
    header, rows = rows[0], rows[1:]
    if header[:6] != ["Crate", "Version", "SPDX expression", "Source archive", "SHA-256", "Targets"]:
        sys.exit(f"Unexpected crates.csv header {header}")
    kept, dropped, listed = [], set(), set()
    for row in rows:
        key = (row[0], row[1])
        listed.add(key)
        targets = set(row[5].split()) - {GNU}
        if key in msvc:
            targets.add(MSVC)
        if not targets:
            dropped.add(key)
            continue
        row[5] = " ".join(sorted(targets))
        kept.append(row)
    if dropped != {("winapi-x86_64-pc-windows-gnu", "0.4.0"), ("windows_x86_64_gnu", "0.52.6")}:
        sys.exit(f"Unexpected crates removed: {sorted(dropped)}")

    added_files = {}
    for key in sorted(msvc - listed):
        name, ver = key
        if name.startswith("linkdrop"):
            continue
        package, checksum = packages.get(key), checksums.get(key)
        if not package or not checksum or not package.get("license"):
            sys.exit(f"Missing metadata, checksum or license for {name} {ver}")
        crate_dir = next(Path(registry).glob(f"*/{name}-{ver}"), None)
        files = [f for f in (crate_dir.iterdir() if crate_dir else []) if f.is_file() and LICENSE_FILE.match(f.name)]
        if not files:
            sys.exit(f"No license file found for {name} {ver}")
        for f in files:
            added_files[f"crates/{name}-{ver}/{f.name}"] = f.read_bytes()
        kept.append([name, ver, package["license"],
                     f"https://static.crates.io/crates/{name}/{name}-{ver}.crate", checksum, MSVC,
                     package.get("repository") or ""] + [""] * (len(header) - 7))
        print(f"Added {name} {ver} ({package['license']})")
    kept.sort(key=lambda r: (r[0], r[1]))

    readme = src.read("README.txt").decode()
    replacements = [
        ("Linkdrop 0.25.0-beta.1\n", f"Linkdrop {version}\n"),
        ("Windows builds use MinGW-w64 (x64) or MSVC (ARM64) and an NSIS installer.",
         "Windows builds use MSVC (x64 and ARM64) and an NSIS installer."),
    ]
    for old, new in replacements:
        if readme.count(old) != 1:
            sys.exit(f"README text not found: {old!r}")
        readme = readme.replace(old, new)
    readme, n = re.subn(r"/tree/[0-9a-f]{40}/rust", f"/tree/{sha}/rust", readme)
    if n != 1:
        sys.exit("README source link not found")

    table = io.StringIO()
    csv.writer(table, lineterminator="\n").writerows([header] + kept)
    skip = MINGW_FILES | {"README.txt", "crates.csv", "Cargo.lock"}
    skip_prefixes = tuple(f"crates/{n}-{v}/" for n, v in dropped)
    entries = {name: src.read(name) for name in src.namelist()
               if not name.endswith("/") and name not in skip and not name.startswith(skip_prefixes)}
    missing = MINGW_FILES - set(src.namelist())
    if missing:
        sys.exit(f"Expected MinGW notices not found: {sorted(missing)}")
    entries.update(added_files)
    entries["README.txt"] = readme.encode()
    entries["crates.csv"] = table.getvalue().encode()
    entries["Cargo.lock"] = Path(lock).read_bytes()
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
        for name in ["README.txt"] + sorted(set(entries) - {"README.txt"}):
            info = zipfile.ZipInfo(name, STAMP)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            z.writestr(info, entries[name])
    print(f"Wrote {out}: {len(entries)} files, {len(kept)} crates, removed {len(dropped)} MinGW-only crates")


if __name__ == "__main__":
    if len(sys.argv) != 9:
        sys.exit(__doc__)
    main(*sys.argv[1:])
