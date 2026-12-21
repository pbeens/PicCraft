#!/usr/bin/env python3
"""
Writes a weekly report about the libraries PicCraft uses.

It reads app/Cargo.toml and app/Cargo.lock, so the lists never need updating by hand, and
reports:
  - commits to craft-libs since the commit PicCraft is pinned to
  - releases of the other direct dependencies in the past week
  - security advisories for every package built into the Windows and Mac programs, including
    indirect ones (from osv.dev, which includes RustSec)

Run it from anywhere: python scripts/check_libraries.py
Needs Python 3.11 or later and Cargo; no extra Python packages.
"""

import argparse
import datetime as dt
import json
import os
import subprocess
import sys
import tomllib
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRAFT_REPO = "storytold/craft-libs"
# craft-libs crates PicCraft doesn't name in Cargo.toml but wants to hear about.
CRAFT_INDIRECT = ["tiff"]
CRAFT_WATCHED = ["raw", "crs"]
DAYS = 7
MAX_COMMITS_LISTED = 30
# The programs PicCraft ships. Advisories for packages only other systems use are left out.
SHIPPED_TARGETS = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin", "x86_64-apple-darwin"]


def fetch(url, data=None):
    """
    Returns the body of a web address as text.
    """
    headers = {"User-Agent": "library-check"}
    token = os.environ.get("GITHUB_TOKEN")
    if token and url.startswith("https://api.github.com/"):
        headers["Authorization"] = f"Bearer {token}"
    if data is not None:
        data = json.dumps(data).encode()
        headers["Content-Type"] = "application/json"
    request = urllib.request.Request(url, data=data, headers=headers)
    with urllib.request.urlopen(request, timeout=60) as response:
        return response.read().decode("utf-8")


def fetch_json(url, data=None):
    """
    Returns a web address's JSON.
    """
    return json.loads(fetch(url, data))


def parse_time(text):
    """
    Reads a time such as 2026-03-10T16:29:18Z.
    """
    return dt.datetime.fromisoformat(text.replace("Z", "+00:00"))


def quoted(text):
    """
    Wraps other people's text in backticks, so an @name or #number in it can't notify anyone
    or link to PicCraft's own issues.
    """
    return "`" + " ".join(text.split()).replace("`", "'")[:160] + "`"


def direct_dependencies(manifest):
    """
    Returns {name: settings} for every dependency Cargo.toml names, for all platforms.
    """
    tables = [manifest] + list(manifest.get("target", {}).values())
    found = {}
    for table in tables:
        for section in ("dependencies", "build-dependencies"):
            found.update(table.get(section, {}))
    return found


def locked_version(lock, name):
    """
    Returns the version of a direct dependency that PicCraft builds with.
    """
    versions = [p["version"] for p in lock["package"] if p["name"] == name]
    if len(versions) == 1:
        return versions[0]
    # With several versions, the piccraft entry names the one it uses as "name version".
    for package in lock["package"]:
        if package["name"] == "piccraft":
            for dependency in package.get("dependencies", []):
                parts = dependency.split()
                if parts[0] == name and len(parts) > 1:
                    return parts[1]
    return ", ".join(versions)


def index_url(name):
    """
    Returns the address of a crate's entry in the crates.io index.
    """
    name = name.lower()
    if len(name) <= 2:
        path = f"{len(name)}/{name}"
    elif len(name) == 3:
        path = f"3/{name[0]}/{name}"
    else:
        path = f"{name[:2]}/{name[2:4]}/{name}"
    return f"https://index.crates.io/{path}"


def check_craft(dependencies, since, failures):
    """
    Lists craft-libs commits newer than the pinned one. Returns (lines, new this week).
    """
    craft = {n: s for n, s in dependencies.items() if n.startswith("craft-")}
    revisions = sorted({s.get("rev", "") for s in craft.values() if isinstance(s, dict)})
    if len(revisions) != 1 or not revisions[0]:
        failures.append("craft-libs: Cargo.toml should pin every craft crate to one `rev`.")
        return [], 0
    pinned = revisions[0]
    api = f"https://api.github.com/repos/{CRAFT_REPO}"
    try:
        pinned_date = fetch_json(f"{api}/commits/{pinned}")["commit"]["committer"]["date"]
    except Exception as error:
        failures.append(f"craft-libs: could not read the pinned commit ({error}).")
        return [], 0

    lines = [
        f"PicCraft is pinned to [`{pinned[:8]}`](https://github.com/{CRAFT_REPO}/commit/{pinned})"
        f" of {pinned_date[:10]}. [Everything since]"
        f"(https://github.com/{CRAFT_REPO}/compare/{pinned}...main).",
        "",
    ]
    used = [n.removeprefix("craft-") for n in craft] + CRAFT_INDIRECT
    new_this_week = 0
    for crate in used + CRAFT_WATCHED:
        label = f"craft-{crate}" + (" (for later)" if crate in CRAFT_WATCHED else "")
        try:
            commits = fetch_json(
                f"{api}/commits?path=crates/{crate}&since={pinned_date}&per_page=100"
            )
        except Exception as error:
            failures.append(f"{label}: could not list commits ({error}).")
            continue
        commits = [c for c in commits if c["sha"] != pinned]
        if not commits:
            lines.append(f"- **{label}:** nothing newer.")
            continue
        count = "100 or more" if len(commits) == 100 else str(len(commits))
        lines.append(f"- **{label}:** {count} newer.")
        for commit in commits[:MAX_COMMITS_LISTED]:
            date = commit["commit"]["committer"]["date"]
            new = parse_time(date) >= since
            if new and crate not in CRAFT_WATCHED:
                new_this_week += 1
            title = (commit["commit"]["message"].splitlines() or [""])[0]
            lines.append(
                f"  - {'**New** ' if new else ''}{date[:10]} "
                f"[{commit['sha'][:8]}]({commit['html_url']}) {quoted(title)}"
            )
        if len(commits) > MAX_COMMITS_LISTED:
            lines.append(f"  - and {len(commits) - MAX_COMMITS_LISTED} older ones.")
    return lines, new_this_week


def check_releases(dependencies, lock, since, failures):
    """
    Lists releases from the past week. Returns (lines, release count, withdrawn versions).
    """
    lines, withdrawn, count, checked = [], [], 0, 0
    for name, settings in sorted(dependencies.items()):
        if isinstance(settings, dict) and ("git" in settings or "path" in settings):
            continue
        using = locked_version(lock, name)
        try:
            releases = [json.loads(line) for line in fetch(index_url(name)).splitlines()]
        except Exception as error:
            failures.append(f"{name}: could not read its releases ({error}).")
            continue
        checked += 1
        for release in releases:
            version = release["vers"]
            link = f"https://crates.io/crates/{name}/{version}"
            if release.get("yanked"):
                if version == using:
                    withdrawn.append(f"- [{name} {version}]({link}), which PicCraft uses.")
                continue
            if "pubtime" in release and parse_time(release["pubtime"]) >= since:
                needs = release.get("rust_version")
                needs = f", needs Rust {needs}" if needs else ""
                lines.append(
                    f"- [{name} {version}]({link}), {release['pubtime'][:10]}"
                    f" (PicCraft uses {using}{needs})"
                )
                count += 1
    if not lines:
        lines = [f"No releases in the past {DAYS} days ({checked} libraries checked)."]
    return lines, count, withdrawn


def shipped_packages(failures):
    """
    Returns the (name, version) pairs built into the shipped programs, or None if Cargo can't say.
    """
    command = ["cargo", "tree", "--locked", "--prefix", "none", "--format", "{p}"]
    command += ["--edges", "normal,build"]
    for target in SHIPPED_TARGETS:
        command += ["--target", target]
    try:
        output = subprocess.run(
            command, cwd=ROOT / "app", capture_output=True, text=True, check=True
        ).stdout
    except (OSError, subprocess.CalledProcessError) as error:
        failures.append(
            f"Which packages are shipped: Cargo failed ({error}), so advisories cover all of them."
        )
        return None
    lines = (line.split() for line in output.splitlines())
    return {(parts[0], parts[1].removeprefix("v")) for parts in lines if len(parts) > 1}


def check_advisories(lock, since, failures):
    """
    Lists known security advisories for the shipped packages. Returns
    (lines, serious, new notices).
    """
    packages = [p for p in lock["package"] if p.get("source", "").startswith("registry+")]
    shipped = shipped_packages(failures)
    if shipped is not None:
        packages = [p for p in packages if (p["name"], p["version"]) in shipped]
    queries = [
        {"package": {"name": p["name"], "ecosystem": "crates.io"}, "version": p["version"]}
        for p in packages
    ]
    try:
        results = fetch_json("https://api.osv.dev/v1/querybatch", {"queries": queries})["results"]
        found = {}
        for package, result in zip(packages, results):
            for vulnerability in result.get("vulns", []):
                found.setdefault(vulnerability["id"], []).append(
                    f"{package['name']} {package['version']}"
                )
        details = {i: fetch_json(f"https://api.osv.dev/v1/vulns/{i}") for i in found}
    except Exception as error:
        failures.append(f"Security advisories: could not check ({error}).")
        return ["Not checked this time."], 0, 0

    lines, serious, notices = [], 0, 0
    for advisory, detail in sorted(details.items()):
        # GitHub often repeats a RustSec advisory under its own number.
        if not advisory.startswith("RUSTSEC-") and set(detail.get("aliases", [])) & set(details):
            continue
        kind = next(
            (
                a["database_specific"]["informational"]
                for a in detail.get("affected", [])
                if (a.get("database_specific") or {}).get("informational")
            ),
            None,
        )
        new = "published" in detail and parse_time(detail["published"]) >= since
        if kind:
            notices += new
        else:
            serious += 1
        lines.append(
            f"- {'**New** ' if new else ''}[{advisory}](https://osv.dev/vulnerability/{advisory}) in "
            f"{', '.join(found[advisory])}: {quoted(detail.get('summary', 'no summary'))}"
            + (f" (notice: {kind})" if kind else "")
        )
    if not lines:
        lines = [f"None known for the {len(packages)} packages checked."]
    return lines, serious, notices


def main():
    """
    Writes the report to the screen, or to --report with its title in --title.
    """
    parser = argparse.ArgumentParser(description="Report news about PicCraft's libraries.")
    parser.add_argument("--report", type=Path, help="write the report to this file")
    parser.add_argument("--title", type=Path, help="write a one-line title to this file")
    args = parser.parse_args()

    manifest = tomllib.loads((ROOT / "app" / "Cargo.toml").read_text(encoding="utf-8"))
    lock = tomllib.loads((ROOT / "app" / "Cargo.lock").read_text(encoding="utf-8"))
    dependencies = direct_dependencies(manifest)
    now = dt.datetime.now(dt.timezone.utc)
    since = now - dt.timedelta(days=DAYS)
    failures = []

    craft, new_commits = check_craft(dependencies, since, failures)
    releases, release_count, withdrawn = check_releases(dependencies, lock, since, failures)
    advisories, serious, notices = check_advisories(lock, since, failures)

    if serious or withdrawn:
        status = "Action needed"
    elif new_commits or release_count or notices:
        status = "Worth a look"
    else:
        status = "Nothing new"
    if failures:
        status += " (check incomplete)"

    report = [f"**{status}.**", ""]
    report += ["## Security advisories", ""] + advisories + [""]
    if withdrawn:
        report += ["## Withdrawn versions", ""] + withdrawn + [""]
    report += ["## craft-libs", ""] + craft + [""]
    report += [f"## Releases in the past {DAYS} days", ""] + releases + [""]
    if failures:
        report += ["## Could not check", ""] + [f"- {f}" for f in failures] + [""]
    report += ["*Made by `scripts/check_libraries.py`.*"]
    text = "\n".join(report) + "\n"

    if args.report:
        args.report.write_text(text, encoding="utf-8")
    else:
        sys.stdout.reconfigure(encoding="utf-8")
        print(text)
    if args.title:
        title = f"Library check {now:%Y-%m-%d}: {status}"
        args.title.write_text(title, encoding="utf-8")


if __name__ == "__main__":
    main()
