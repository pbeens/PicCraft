#!/usr/bin/env python3
"""
Generate the third-party licence notices that ship with the PicCraft installers.

Usage (from anywhere in the repository):
    python3 scripts/third_party_notices.py            write THIRD-PARTY-NOTICES.txt
    python3 scripts/third_party_notices.py --check    fail if that file is out of date
    python3 scripts/third_party_notices.py --fetch    also download missing licence files

Both write and --check also copy the Rust standard library's notices from the
installed toolchain to app/target/notices/, where the installers pick them up.

Covers every Rust crate linked on any shipped target, and the fonts bundled in
egui. Licence files come from each crate's published source. For crates that
publish none, they are kept in scripts/third-party-licenses/<crate>-<version>/.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "app" / "Cargo.toml"
OUTPUT = ROOT / "THIRD-PARTY-NOTICES.txt"
EXTRA = ROOT / "scripts" / "third-party-licenses"
STD_NOTICES = ROOT / "app" / "target" / "notices" / "RUST-STANDARD-LIBRARY-COPYRIGHT.html"
TARGETS = ["aarch64-apple-darwin", "x86_64-apple-darwin", "x86_64-pc-windows-msvc"]
FONT_CRATE = "epaint_default_fonts"
LICENCE_NAME = re.compile(r"(?i)^(licen[sc]e|copying|copyright|notice|unlicense)")
UPSTREAM_NAMES = [
    "LICENSE", "LICENSE.md", "LICENSE.txt", "LICENSE-MIT", "LICENSE-MIT.md", "LICENSE.MIT",
    "LICENSE-APACHE", "LICENSE-APACHE.md", "LICENSE.APACHE", "LICENSE-ZLIB", "LICENSE-ZLIB.md",
    "LICENSE-BOOST", "COPYING",
]


def shipped_crates():
    """
    Every crate reachable through normal (not build or dev) dependencies on any target.
    """
    crates = {}
    for target in TARGETS:
        data = json.loads(subprocess.check_output(
            ["cargo", "metadata", "--locked", "--format-version", "1",
             "--filter-platform", target, "--manifest-path", str(MANIFEST)]))
        nodes = {node["id"]: node for node in data["resolve"]["nodes"]}
        packages = {package["id"]: package for package in data["packages"]}
        root = data["resolve"]["root"]
        pending, seen = [root], set()
        while pending:
            current = pending.pop()
            if current in seen:
                continue
            seen.add(current)
            for dep in nodes[current]["deps"]:
                if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                    pending.append(dep["pkg"])
        for package_id in seen - {root}:
            crates[package_id] = packages[package_id]
    return sorted(crates.values(), key=lambda c: (c["name"], c["version"], c["id"]))


def licence_files(crate):
    """
    (label, path) pairs for the licence files that belong to one crate.
    """
    source = Path(crate["manifest_path"]).parent
    if crate["name"] == FONT_CRATE:
        found = sorted((source / "fonts").glob("*.txt"), key=lambda p: p.name)
    else:
        found = sorted(
            (p for p in source.rglob("*")
             if p.is_file() and LICENCE_NAME.match(p.name) and p.suffix != ".rs"),
            key=lambda p: p.relative_to(source).as_posix())
    files = [(p.relative_to(source).as_posix(), p) for p in found]

    # A crate with nothing at its top level does not carry its own licence.
    if not any("/" not in label for label, _ in files) and crate["name"] != FONT_CRATE:
        extra = EXTRA / f"{crate['name']}-{crate['version']}"
        files += [(p.name, p) for p in sorted(extra.glob("*"), key=lambda p: p.name)]
    return files


def download(url):
    request = urllib.request.Request(url, headers={"User-Agent": "licence-fetch"})
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.read()
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return None
        raise


def fetch(crate):
    """
    Download a crate's licence files from GitHub, at the commit it was published from.
    """
    repository = re.match(r"https?://github\.com/([^/]+/[^/#]+?)(?:\.git)?(?:/|$)",
                          crate["repository"] or "")
    if not repository:
        return
    info = Path(crate["manifest_path"]).parent / ".cargo_vcs_info.json"
    vcs = json.loads(info.read_text(encoding="utf-8")) if info.is_file() else {}
    refs = [ref for ref in (vcs.get("git", {}).get("sha1"), "HEAD") if ref]
    folders = [f for f in (vcs.get("path_in_vcs", ""),) if f] + [""]
    for ref in refs:
        for folder in folders:
            found = {}
            for name in UPSTREAM_NAMES:
                base = f"https://raw.githubusercontent.com/{repository[1]}/{ref}/"
                path = f"{folder}/{name}" if folder else name
                body = download(base + path)
                # A git symlink is served as the path it points to.
                if body and len(body) < 200 and body.strip().startswith(b".."):
                    link = os.path.normpath(os.path.join(folder, body.decode().strip()))
                    body = download(base + Path(link).as_posix())
                if body:
                    found[name] = body
            if found:
                target = EXTRA / f"{crate['name']}-{crate['version']}"
                target.mkdir(parents=True, exist_ok=True)
                for name, body in found.items():
                    (target / name).write_bytes(body)
                print(f"fetched {crate['name']} {crate['version']}: {', '.join(found)}")
                return


def normalise(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    return "\n".join(line.rstrip() for line in text.splitlines()).strip("\n")


def render(crates):
    rule = "=" * 78
    lines = [
        "THIRD-PARTY NOTICES FOR PICCRAFT",
        "",
        "PicCraft is MIT licensed (see LICENSE). Its installers also contain the",
        "third-party software and fonts listed below, under their own licences.",
        "Notices for the Rust standard library are in",
        f"{STD_NOTICES.name}, installed beside this file.",
        "",
        "Generated by scripts/third_party_notices.py. Do not edit by hand.",
        "",
        rule, "FONTS", rule, "",
        f"Built into PicCraft through the {FONT_CRATE} crate. Their licence",
        "texts are under LICENCE TEXTS below.",
        "",
        "  Hack (Hack-Regular.ttf)",
        "  Noto Emoji (NotoEmoji-Regular.ttf), SIL Open Font License 1.1",
        "  Ubuntu Light (Ubuntu-Light.ttf), Ubuntu Font Licence 1.0",
        "  emoji-icon-font (emoji-icon-font.ttf), MIT License",
        "",
        rule, "RUST CRATES", rule, "",
        "Name, version, declared licence, and where to get the source.",
        "",
    ]
    texts, missing = {}, []
    for crate in crates:
        label = f"{crate['name']} {crate['version']}"
        lines.append(f"{label} | {crate['license']}")
        # A git dependency's crates.io page, if any, belongs to some other build of it.
        source = crate.get("source") or ""
        if source.startswith("git+"):
            lines.append(f"    {source[4:]}")
        else:
            lines.append(f"    https://crates.io/crates/{crate['name']}/{crate['version']}")
        files = licence_files(crate)
        if not files:
            missing.append(crate)
        for name, path in files:
            texts.setdefault(normalise(path), []).append(f"{label} ({name})")

    lines += ["", rule, "LICENCE TEXTS", rule]
    for text, users in texts.items():
        lines += ["", "-" * 78, "Applies to:"] + [f"  {user}" for user in users] + ["", text]

    lines += ["", rule, "STANDARD LICENCE TEXTS", rule, "",
              "For components whose own files only name or link to a licence."]
    for path in sorted((EXTRA / "standard").glob("*.txt"), key=lambda p: p.name):
        lines += ["", "-" * 78, path.stem, "", normalise(path)]
    return "\n".join(lines) + "\n", missing


def copy_std_notices():
    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip()
    source = Path(sysroot) / "share" / "doc" / "rust" / "COPYRIGHT-library.html"
    if not source.is_file():
        sys.exit(f"error: {source} not found; update the Rust toolchain")
    STD_NOTICES.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, STD_NOTICES)


def main():
    parser = argparse.ArgumentParser(description="Generate THIRD-PARTY-NOTICES.txt")
    parser.add_argument("--check", action="store_true", help="fail if the notices are stale")
    parser.add_argument("--fetch", action="store_true", help="download missing licence files")
    args = parser.parse_args()

    crates = shipped_crates()
    if args.fetch:
        for crate in crates:
            if not licence_files(crate):
                fetch(crate)

    text, missing = render(crates)
    if missing:
        names = "\n".join(
            f"  {c['name']}-{c['version']}  {c['license']}  {c['repository']}" for c in missing)
        sys.exit("error: no licence text for these crates. Run with --fetch, or add the files "
                 f"to {EXTRA.relative_to(ROOT).as_posix()}/<name>-<version>/:\n{names}")

    if args.check:
        current = OUTPUT.read_text(encoding="utf-8") if OUTPUT.is_file() else ""
        if current != text:
            sys.exit(f"error: {OUTPUT.name} is out of date. "
                     "Run scripts/third_party_notices.py and commit the result.")
    else:
        with OUTPUT.open("w", encoding="utf-8", newline="\n") as file:
            file.write(text)
    copy_std_notices()
    print(f"{OUTPUT.name} {'is up to date' if args.check else 'written'}: {len(crates)} crates")


if __name__ == "__main__":
    main()
