# PicCraft 0.12.0 (Beta 12)

**Release date:** December 29, 2026
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel); Linux builds from source
**Status:** Published December 29, 2026.

> **Build status**
>
> - **Windows:** built locally with `PICCRAFT_RELEASE=1 cargo build --release --locked` and Inno Setup 6. The installer is unsigned; see the SHA-256 checksum beside it.
> - **Windows installer:** 9.76 MiB (`10,230,050` bytes), SHA-256 `858983c9a37a0d6aad2f04ed0535a51b7d57be3faeb7e9065810fbe5c64e794a`.
> - **macOS:** built with `scripts/package-macos.sh` (universal Apple Silicon + Intel), signed with Developer ID Application, notarized by Apple, and stapled.
> - **macOS DMG:** 26.63 MiB (`27,921,461` bytes), SHA-256 `e9728059afa2c8ce17ec64cbe249237027c11909eb8b2ce6b2c0f2366b9016c2`.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft Beta 12 (0.12.0)`
- **Tag:** `v0.12.0`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.12.0
- **Assets to upload:** `PicCraft-0.12.0-setup.exe` (Windows) and `PicCraft-0.12.0-macos.dmg` (macOS)

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft Beta 12 (version 0.12.0) can edit your photos, and keeps the originals. PicCraft is a free, independent photo organizer, editor and viewer for Windows and Mac, inspired by Picasa.

**[See what's new, with pictures](https://piccraft.dev/revisions/beta-12.html)** · **[How editing works](https://piccraft.dev/features/edit.html)** · **[Give feedback](https://github.com/pbeens/PicCraft/issues)**

> **This is the first beta that can change your photo files.** It does so only when you save an edit, and it first puts the original in a hidden `.PicCraft` folder beside the photo. Keep that folder with your photos.
>
> **RAW files are never edited.** PicCraft shows a RAW with your edits, but other programs still show it as it was. For an edited copy, tick **Also save an edited JPEG** or use **Export Edited Photo**.

This is a beta, so keep your normal backups.

### New

- **Edit photos.** Press `E`. Crop, straighten, adjust light and color, reduce noise, and add any of 20 effects and four frames. Change or undo your edits at any time, even after saving.
- **Virtual versions.** Keep several looks of one photo, without another picture file.
- **Photo Tray.** Hold photos from any folders (`H`), then export them or add them to an album.
- **Create → Collage** puts up to 100 photos in one picture. **Create → Web Page** makes a page of photos for any browser.
- **A map** in the Inspector shows where a photo was taken. It is off until you turn it on.
- **Search by stars and flags,** such as `rating:4 flag:picked`. Smart album rules can use them too, together with tags.
- **Maximize the photo.** Press `Tab` in the Photo Viewer.

### Improved

- After it starts, PicCraft shows its progress while it checks your folders.
- Zooming keeps the part of the photo you're looking at.
- **Fit** and **1:1** are separate buttons.
- For a RAW/JPEG pair, the Photo Viewer names and describes the file on screen.
- **Review RAW/JPEG Pairs** can go through only the photos you've selected.

### Fixed

- PicCraft no longer freezes for seconds after you change folders or delete a photo in a large library.
- Rotating a photo in the Photo Viewer no longer squishes it.
- Double-clicking the thumbnail slider fits every photo again.
- Camera details, dates and locations are read from Pixel phone DNGs.
- On Linux, file and folder windows open in front of PicCraft.

### Good to know

- If you move photos in another program, move the `.PicCraft` folder and `.piccraft.json` with them.
- Other programs don't see versions, or your edits to a RAW.
- Don't use Beta 11's **Clean Up .piccraft.json Files** on folders with versions. It takes them for leftovers.
- Red-eye and retouch are still basic, and you edit one photo at a time.
- Windows will warn you the first time, because PicCraft isn't yet signed with Microsoft. [Here's what to do](https://piccraft.dev/install.html#windows).

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test

- Edit and save copies of your own photos. Open them again, change an edit, go back in **History**, and choose **Revert to Original**.
- Move, rename and delete an edited photo in PicCraft, then restore it from the Recycle Bin or Trash.
- Edit a RAW with **Also save an edited JPEG** ticked. Is it clear that the RAW isn't changed?
- Make, name, export and delete versions.
- Use the Photo Tray with photos from several folders. Make a collage and a web page.
- With a large library: start PicCraft, change folders and delete photos. Note any pause of more than a second.

## Known limitations

- In a narrow window with the Inspector open and several photos selected, the **Include subfolders** and **Group by folder** boxes cover the folder's title.
- Editing can use about 2 GB of memory.
- Denoise RAW needs a common Bayer sensor pattern. It doesn't work with Fujifilm X-Trans files.
- Edited RAWs are exported as JPEGs only.
- The map comes from OpenStreetMap's public server, which doesn't guarantee its service.
- The Windows installer is unsigned.

## Verification

- `python scripts/third_party_notices.py --check` reports 312 crates and an up-to-date notice file.
- `PicCraft-0.12.0.iss` compiles with Inno Setup 6.
- The Rust test suite: 492 tests pass and 24 are skipped (2026-12-28).
- The owner tested Beta 12 on Windows and the Mac (2026-12-29).
- On the Mac, 489 tests pass and 1 fails (2026-12-29). The test uses Windows paths. `main` has the fix, so run the tests again after bringing it in.
- Universal macOS DMG built, signed, notarized (`status: Accepted`), stapled, and verified (`spctl`: `source=Notarized Developer ID`). The app inside it starts and shows the Sample Gallery.
- **Not checked yet:** installing over Beta 11, the Windows installer, and Linux.

## Tester email draft

Subject: PicCraft Beta 12 is ready, and it edits photos

Hi [name],

PicCraft Beta 12 can edit your photos:

https://github.com/pbeens/PicCraft/releases/tag/v0.12.0

Open a photo and press E. Saving changes the photo file, but PicCraft keeps the original beside it, so you can always go back. RAW files are never changed.

I'd most like to know:

- Whether editing and going back work the way you expect.
- Whether it's clear what happens to your original, and to a RAW.
- Whether PicCraft pauses anywhere, especially with a large library.

It's still a beta, so keep your backups, and try editing copies first. If something goes wrong, tell me what you did, what you expected and what happened. A screenshot helps.

Thanks,
[sender]
