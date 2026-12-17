<!-- Draft started 2026-12-16. Fill in the build status block, download links and changes as beta 8 takes shape; see ../../tasks.md for the beta 8 list and ../0.1.0-beta.7/RELEASE_NOTES.md for a finished example. The Mac DMG is signed and notarized (scripts/package-macos.sh); mention that only if something changes. -->

# PicCraft 0.1.0-beta.8 — Beta

**Release date:** December 17, 2026 (adjust if it ships later)  
**Platforms:** Windows 64-bit; macOS 11 or later, Apple Silicon and Intel  
**Status:** Beta

## Download

- **Windows setup installer:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.8/PicCraft-0.1.0-beta.8-setup.exe
- **Installer filename:** `PicCraft-0.1.0-beta.8-setup.exe`
- **macOS disk image:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.8/PicCraft-0.1.0-beta.8-macos.dmg
- **Disk image filename:** `PicCraft-0.1.0-beta.8-macos.dmg`
- **macOS signing:** Developer ID + notarized (since beta 7). Check the DMG with `spctl --assess --type open --context context:primary-signature -v` before uploading. Only if a build is ad-hoc signed, say so and include the "Open Anyway" first-launch steps.

This release uses a setup installer rather than a portable build. The default per-user installation location is:

```text
%LocalAppData%\Programs\PicCraft
```

The installer should not modify the original photo files. PicCraft's cache, indexes, and managed metadata are stored separately in the user's application-data locations.

## What changed

[See what's new, with pictures](https://peter.beens.ca/PicCraft/revisions/beta-8.html)

New to PicCraft? The [PicCraft website](https://peter.beens.ca/PicCraft/) has [screenshots](https://peter.beens.ca/PicCraft/#screenshots), a [tour of the features](https://peter.beens.ca/PicCraft/features/) and [install help with pictures](https://peter.beens.ca/PicCraft/install.html).

- Fullscreen slideshow (View → Slideshow), with the time per photo and Loop.
- Compare takes as many photos as your screen holds, up to twelve, with the details on the photos' corners.
- List view: rows with name, tags, date, size and stars; click a heading to sort, again to reverse; Tags sorts A-Z then most used; drag headings to resize; click a tag to filter.
- Drag a box over thumbnails to select them, and move through them with the keyboard.
- Copy Photo, from the right-click menus and the File menu, puts the picture on the clipboard.
- Choose where the cache lives, and move an existing cache.
- Export into the same folder as the photo, and filter by exactly one star or by unrated.
- A Compare button above the thumbnails, a Sample Gallery Only box to untick, and To Organize and Drop photos here folders in the Sample Gallery.
- Four more tutorials, eight in all, and the version number in the title bar.
- Fix: deleting a folder's last photo no longer makes the folder vanish.
- New library: arboard, for the clipboard.

## What to test

Please focus on these scenarios:

- Play a slideshow, and end it with Esc.
- Switch to List, click each column heading to sort, click again to reverse, and check the Sort box and A-Z button follow.
- Select 8 to 12 photos and compare them on your screen size.
- Right-click a photo, choose Copy Photo, and paste it into another program.
- Move the cache to another drive.
- Try the new Ratings & Flags choices: one star only, and unrated.
- Watch the tutorials, and use PicCraft on Windows.

When reporting a problem, include the steps to reproduce it, what you expected, what happened, and the approximate library size. Screenshots and diagnostic output are especially useful for performance issues.

## Known limitations

- PicCraft does not edit photos or play videos yet.
- The Windows installer is not code-signed, so SmartScreen may warn the first time.
- Scanning a whole drive can take many minutes.

This is preview software. Keep the original photo library and normal backups. Do not treat the PicCraft cache as a backup.
