# PicCraft 0.13.0 (Beta 13)

**Release date:** December 31, 2026 (planned)
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel); Linux builds from source
**Status:** Not published yet. Both installers are ready.

> **Build status**
>
> - **Windows:** built locally with `PICCRAFT_RELEASE=1 cargo build --release --locked` and Inno Setup 6. The installer is unsigned; see the SHA-256 checksum beside it.
> - **Windows installer:** 11.77 MiB (`12,340,117` bytes), SHA-256 `3f7bcd38227b472f217219e1f3fb8d22d2e723b2738997fef1539e124d3d0d10`.
> - **macOS:** built with `scripts/package-macos.sh` (universal Apple Silicon + Intel), signed with Developer ID Application, notarized by Apple, and stapled.
> - **macOS DMG:** 32.65 MiB (`34,231,916` bytes), SHA-256 `25f70e7f0671b2716074f63157d906c2ae89568e77d65fce2ee7340fbf3648fd`.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft Beta 13 (0.13.0)`
- **Tag:** `v0.13.0`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.13.0
- **Assets to upload:** `PicCraft-0.13.0-setup.exe` (Windows) and `PicCraft-0.13.0-macos.dmg` (macOS)

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft Beta 13 (version 0.13.0) opens your iPhone's HEIC photos, and gives back the originals that Picasa kept. PicCraft is a free, independent photo organizer, editor and viewer for Windows and Mac, inspired by Picasa.

**[See what's new, with pictures](https://piccraft.dev/revisions/beta-13.html)** · **[How editing works](https://piccraft.dev/features/edit.html)** · **[Give feedback](https://github.com/pbeens/PicCraft/issues)**

This is a beta, so keep your normal backups.

### New

- **HEIC photos from iPhones.** Tag, rate, caption, edit and export them. PicCraft never changes the HEIC file, and exports are JPEGs.
- **Picasa's originals.** For a photo you edited and saved in Picasa, **Show Picasa's Original** shows the untouched photo. **Restore Picasa's Original** puts a copy of it beside the edited one. When you move, rename or delete the photo, Picasa's original goes along.
- **Paste Picture.** Copy a picture in another program, then right-click a folder to save it there.
- **Straighten with a third line,** for photos that lean and slope at the same time.
- **Close all sections of the Edit panel** with the double-up arrow beside **Done**.
- **A tutorial on correcting colors,** under **Help → Tutorials**.

### Improved

- **Real colors.** Photos from iPhones, and from cameras set to Adobe RGB, no longer look dull. On a Mac with a wide-color screen, colors are no longer too strong.
- **Editing needs less memory,** most of all on a Mac.
- Compressed Samsung RAW files (SRW) open.
- The Showcase frame shows the full-frame focal length, when the camera recorded it.
- PicCraft recognizes the camera in more photos.
- On Linux, a program's name is enough to add it to **Open With**.

### Fixed

- **Show Original** shows the original right after you save.
- The Edit panel no longer disappears for a moment after you save.
- Buttons no longer cover each other, or the folder's title, in a narrow window. The About window fits on small screens.
- Deleting a photo from search results no longer shows a wrong photo for a moment.
- **Reset Sample Gallery** removes the versions you made of the samples, and keeps the original of a sample you edited and moved.

### Good to know

- HIF files from Canon and Sony cameras aren't supported.
- Edits you made in Picasa but never saved there don't show in PicCraft.
- Windows will warn you the first time, because PicCraft isn't yet signed with Microsoft. [Here's what to do](https://piccraft.dev/install.html#windows).

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test

- Look at a folder of iPhone photos. Are they the right way up, and do the colors match another photo program?
- Edit a HEIC photo, and export it.
- In a copy of a folder you used with Picasa, open a photo you edited there. Show its original, restore it, then move and rename the photo.
- Paste a photo from a web page, a screenshot, and a file copied in File Explorer or Finder.
- Straighten a photo of a building or a room with three lines.
- Make the window narrow. Do any buttons cover something?

## Known limitations

- Edits made in Picasa but never saved there are not shown.
- On Windows and Linux, PicCraft doesn't use the monitor's own color profile.
- Denoise RAW used up to 2.7 GB of memory on Windows. PicCraft went back to 1.3 to 1.4 GB afterwards.
- Denoise RAW doesn't work with Fujifilm X-Trans files.
- Red-eye and retouch are basic, and photos are edited one at a time.
- Edited RAW and HEIC photos are exported as JPEGs only.
- The Windows installer is unsigned.

## Verification

- `python scripts/third_party_notices.py --check` reports 325 crates and an up-to-date notice file.
- `PicCraft-0.13.0.iss` compiles with Inno Setup 6.
- The Rust test suite on Windows: 532 tests pass and 27 are skipped (2026-12-31).
- The Rust test suite on macOS: 533 tests pass and 28 are skipped (2026-12-31).
- The Mac installer's signature, Apple's notarization, its checksum, both processor types and the three licence files are confirmed.
- The owner's tests of Beta 13 on the Mac went well (2026-12-31), before the About window was changed.
- On Windows, the owner tested Picasa's originals, the third line, HEIC, Paste Picture and memory (2026-12-31).
- **Not checked yet:** installing the Windows setup file over Beta 12, installing and opening PicCraft from the Mac installer, and Linux.

## Tester email draft

Subject: PicCraft Beta 13 is ready, with iPhone photos and Picasa's originals

Hi [name],

PicCraft Beta 13 is ready:

https://github.com/pbeens/PicCraft/releases/tag/v0.13.0

It opens the HEIC photos that iPhones save. If you edited photos in Picasa, it can also show you the untouched originals and give them back as photos of their own.

I'd most like to know:

- Whether your iPhone photos look right, including their colors.
- Whether PicCraft finds the originals of photos you edited and saved in Picasa.
- Whether pasting a picture into a folder works the way you expect.

It's still a beta, so keep your backups. If something goes wrong, tell me what you did, what you expected and what happened. A screenshot helps.

Thanks,
[sender]
