# PicCraft 0.10.0 (Beta 10)

**Release date:** December 23, 2026
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel); Linux builds from source
**Status:** Beta release candidate

> **Build status**
>
> - **Windows:** built locally with `PICCRAFT_RELEASE=1 cargo build --release` and Inno Setup 6. The installer is unsigned; see the SHA-256 checksum beside it.
> - **Windows installer:** 8.05 MiB (`8,441,095` bytes), SHA-256 `e3aa1f26c896b7bacbc9db96d3aefd3d07134762bd786aeaf870ed161ae9273a`.
> - **macOS:** built with `scripts/package-macos.sh` (universal Apple Silicon + Intel), signed with Developer ID Application, notarized by Apple, and stapled.
> - **macOS DMG:** 19.50 MiB (`20,448,999` bytes), SHA-256 `b2854048c97975fcf9fefa1ae0ab22695ab9d12901791f8752bca6e5ef5d05ef`.

## Version numbers

Beta 10 is version **0.10.0**. Earlier betas were numbered 0.1.0-beta.1 to 0.1.0-beta.9. From now on the middle number is the beta number: Beta 11 will be 0.11.0, and a quick fix to Beta 10 would be 0.10.1. Version 1.0.0 will be the first finished release. Publicly the releases are still called Beta 10, Beta 11 and so on.

PicCraft's update check knows 0.10.0 is newer than 0.1.0-beta.9, so Beta 9 users are told about it as usual.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft Beta 10 (0.10.0)`
- **Tag:** `v0.10.0`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.10.0
- **Assets to upload:** `PicCraft-0.10.0-setup.exe` (Windows) and `PicCraft-0.10.0-macos.dmg` (macOS)

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft Beta 10 (version 0.10.0) is the tenth public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS.

**[See what's new](https://piccraft.dev/revisions/beta-10.html)** · **[Watch the tutorials](https://piccraft.dev/tutorials/)** · **[Give feedback](https://github.com/pbeens/PicCraft/issues)**

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlights

- Explicit alt-text search (`alt:`, quoted phrases, `has:alt`, `missing:alt`) plus **Help → Search Shortcuts...** with examples of every search prefix. Alt text remains excluded from ordinary searches unless selected in Search Options.
- Configurable **Open with** applications under **Tools → Open With Options...**, with selected photo paths passed as arguments to external editors and viewers.
- Camera details (lens, exposure, focal length, flash) and clickable GPS map links (OpenStreetMap or Google Maps under **Tools → Show GPS Locations On**) in the Inspector.
- Metadata import and change detection for keywords, ratings, Pick/Reject flags, captions and `.xmp` sidecars (which move, rename and delete with their photos), with a conflict prompt when both sides changed.
- **View → Interface Size** (remembered across restarts), **Remove location from copies** on export, **Tools → Clean Up .piccraft.json Files**, and optional thumbnails/previews in **Back Up Cache**.

### Fixes

- Clearing a search now keeps the selected photo's containing folder active and shows its contents.
- Newly tagged photos now appear in search results immediately without restarting PicCraft.
- External sidecar additions, modifications and removals refresh searchable metadata without rereading unchanged folders.

### A note on version numbers

This beta is version 0.10.0 rather than 0.1.0-beta.10. The middle number now counts the betas, so Beta 11 will be 0.11.0. Nothing else changes.

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## Verification

- `cargo build --release --locked` completed without warnings.
- `python scripts/third_party_notices.py --check` reports 261 crates and an up-to-date notice file.
- The Rust test suite had 320 passing tests, 2 known Windows-environment failures, and 11 ignored tests in the release verification run.
- Universal macOS DMG built, signed, notarized (`status: Accepted`), stapled, and verified (`spctl`: `source=Notarized Developer ID`) via `scripts/package-macos.sh`.
