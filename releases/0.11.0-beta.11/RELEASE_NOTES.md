# PicCraft 0.11.0 (Beta 11)

**Release date:** December 25, 2026
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel); Linux builds from source
**Status:** Beta release candidate

> **Build status**
>
> - **Windows:** built locally with `PICCRAFT_RELEASE=1 cargo build --release --locked` and Inno Setup 6. The installer is unsigned; see the SHA-256 checksum beside it.
> - **Windows installer:** 9.19 MiB (`9,637,998` bytes), SHA-256 `0fcffb1100c8f3d2a6f5b18c4f2b17368df5a7e05497b15b4af2df8c2cbdc1c4`.
> - **macOS:** built with `scripts/package-macos.sh` (universal Apple Silicon + Intel), signed with Developer ID Application, notarized by Apple, and stapled.
> - **macOS DMG:** 24.57 MiB (`25,763,087` bytes), SHA-256 `f2f9b1ecb9e7b2903f793aa6225f4dd3f3ba562d6ceac0657618487f57dc5554`.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft Beta 11 (0.11.0)`
- **Tag:** `v0.11.0`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.11.0
- **Assets to upload:** `PicCraft-0.11.0-setup.exe` (Windows) and `PicCraft-0.11.0-macos.dmg` (macOS)

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft Beta 11 (version 0.11.0) shows your camera's RAW files. PicCraft is a free, independent photo organizer and viewer for Windows and Mac, inspired by Picasa.

**[See what's new, with pictures](https://piccraft.dev/revisions/beta-11.html)** · **[Which RAW files work](https://piccraft.dev/features/raw.html#compatibility)** · **[Watch the tutorials](https://piccraft.dev/tutorials/)** · **[Give feedback](https://github.com/pbeens/PicCraft/issues)**

> **Adding RAW files takes time, like importing into Lightroom.** PicCraft has to read every RAW file and make its preview. A folder with thousands can take a long time, and you can't use PicCraft until the scan ends. That's normal. Start with one shoot, not your whole library. You wait once, because PicCraft remembers the result.

This is a beta, so keep your original photos and your normal backups.

### New

- **RAW files.** Right-click a folder and choose **Scan for RAW**. RAW files are left out until you ask, so your ordinary photos still appear quickly. PicCraft remembers the folder. **Stop Including RAW** takes them out again without deleting them.
- **Pair RAW/JPEG.** Tick this above the thumbnails to see each RAW and its JPEG as one photo. Tags, stars, flags, renaming, moving and deleting apply to both files, and PicCraft always asks before it deletes a pair.
- **Switch between the JPEG and the RAW** of a pair in the Photo Viewer. Click the small **J / RAW** switch beside the name, or press `J`.
- **Review RAW/JPEG Pairs.** Right-click a folder to go through its pairs side by side, and delete the RAWs you don't need. The JPEGs always stay.
- **RAW Settings.** For each RAW type, choose the picture PicCraft develops or the one your camera saved.
- **Export RAW files** as JPEGs, at any size.
- **Smart albums.** Click **New Smart...** under **Albums** and type a rule, such as `rating:5` or `tag:family`. The album fills itself.
- **Two new tutorials** about RAW files, under **Help → Tutorials**.

### Improved

- PicCraft lists your photos right away when it starts, and checks for changes in the background.
- **Rescan Folder**, exporting and deleting no longer check your whole library.
- Search, ratings and flags, tags and dates each have their own button above the thumbnails. Click one to remove just that filter. Two tags together show the photos that have both.
- The filmstrip in the Photo Viewer shows each photo's stars and flag.

### Fixed

- The photo no longer jumps in size when the full-size picture loads in the Photo Viewer.
- Zooming with the mouse wheel in the Photo Viewer is smooth, with no flicker around 100%.
- A photo you delete just after PicCraft starts no longer comes back as "Can't open this file".

### Good to know

- A RAW scan can't be paused.
- So far, only NEF, NRW and DNG have been tested with real photos. Please tell us how your camera's files work.
- Nikon High Efficiency NEFs show the full-size picture the camera saved, because PicCraft can't develop them.
- Some NEFs look too dark when PicCraft develops them. If yours do, choose **Camera** for NEF in **Tools → RAW Settings...**.
- Windows will warn you the first time, because PicCraft isn't yet signed with Microsoft. [Here's what to do](https://piccraft.dev/install.html#windows).

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test

- Scan one folder with RAW files. Is it clear that it takes time, and is the time left about right?
- RAW files from cameras other than Nikon, and DNGs from phones.
- With **Pair RAW/JPEG** on: tag, rate, rename, move, undo and delete a pair of copies, and check both files on the drive.
- With a pair open in the Photo Viewer, zoom in and press `J` a few times.
- **Review RAW/JPEG Pairs** on copies of your photos: mark, delete, and restore from the Recycle Bin or Trash.
- Export a RAW at 1600 px and at 100%.
- Start PicCraft a second time with a large library.

## Known limitations

- RAW scans block the window and can't be paused.
- With a very large library, a full scan, excluding photos or hiding a folder can freeze the window briefly.
- RAW files moved to a folder that hasn't been scanned for RAW aren't listed after PicCraft restarts, until **Scan for RAW** is used there.
- Smart album copies are made when the album is saved or synced, not automatically, and aren't removed when a photo stops matching.
- Kodak KDC and DCR, Sigma X3F, Phase One IIQ and GoPro GPR can't be read.
- The Windows installer is unsigned.

## Verification

- The Rust test suite: 373 passed, 0 failed, 14 ignored.
- `PICCRAFT_RELEASE=1 cargo build --release --locked` completed without warnings.
- `python scripts/third_party_notices.py --check` reports 298 crates and an up-to-date notice file.
- RAW export was checked with real files from a Nikon Z6 II, Zf (High Efficiency) and D7000, and a Ricoh GR IV.
- Universal macOS DMG built, signed, notarized (`status: Accepted`), stapled, and verified (`spctl`: `source=Notarized Developer ID`) via `scripts/package-macos.sh`; all 372 Rust tests pass on macOS (0 failed, 14 ignored).
- **Not checked:** installing over Beta 10, and deleting a real RAW/JPEG pair (automated tests cover the deletion logic, but no real files were deleted).

## Tester email draft

Subject: PicCraft Beta 11 is ready, with RAW files

Hi [name],

PicCraft Beta 11 can show your camera's RAW files:

https://github.com/pbeens/PicCraft/releases/tag/v0.11.0

Please start with one folder. Adding RAW files is like importing into Lightroom: it takes time, and you can't use PicCraft until it finishes. To begin, right-click a folder and choose Scan for RAW.

I'd most like to know:

- Which camera you use, and whether its RAW files look right.
- Whether it was clear that you'd have to wait.
- How Pair RAW/JPEG works for you.

It's still a beta, so keep your backups, and try deleting on copies first. If something goes wrong, tell me what you did, what you expected and what happened. A screenshot helps.

Thanks,
[sender]
