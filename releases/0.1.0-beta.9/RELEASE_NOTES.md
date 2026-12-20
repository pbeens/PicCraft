# PicCraft 0.1.0-beta.9

**Release date:** 2026-12-20  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel); Linux builds from source  
**Status:** Ready to publish once the Windows installer is rebuilt from `main`

> **Build status**
>
> - **Windows:** test build made 2026-12-20: `PicCraft-0.1.0-beta.9-setup.exe`, 8.1 MB (8,095,258 bytes), SHA-256 `e043a7c97f1adbf6d062f0fe9e7f23ad4e9084bc4773d3d98e270d9e5dd94dc6`. Built from uncommitted code, so build it again for the release if anything in `app/` changes. Third-party notices up to date (253 crates). 298 tests pass; `tidies_dots_out_of_a_path` fails on Windows because it expects Unix paths. Not code-signed.
> - **macOS:** `PicCraft-0.1.0-beta.9-macos.dmg`, 19.4 MB (19,416,171 bytes), SHA-256 `997b1c6550d980af76c2830d5b0521285f5034a3dc19780d0a5329cb9fdc1ff9`. Built on 2026-12-20 from `main` with `scripts/package-macos.sh` (universal, signed with a Developer ID, notarized by Apple and stapled; `spctl` reports "Notarized Developer ID"; 298 tests passing).
>
> Building needs Rust 1.95 or newer, and Git: one library, `craft-atomic`, is fetched from GitHub on the first build.
>
> Installers are not committed to Git; upload them to the GitHub Release by hand.

## Before publishing

1. ~~Build the macOS disk image.~~ Done 2026-12-20. Still to do: rebuild the Windows installer from `main` (the test build came from uncommitted code) and record its size and SHA-256 above.
2. Test on each platform. Not yet confirmed: uninstalling on Windows removes PicCraft from **Open with**; **Open With** and **Copy Photo** on Linux (copied pictures may not stay on the clipboard; suspected, not reproduced).
3. ~~Decide on the export fix.~~ Left out; it stays under Known limitations.
4. ~~Set the date, update the website variables, home page and README links, and run `quarto render`.~~ Done 2026-12-20.
5. Push `main` only when both installers are ready, then publish the release straight away.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.9`
- **Tag:** `v0.1.0-beta.9`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.9
- **Mark as pre-release:** No (as for earlier betas)
- **Draft first:** save the release as a draft, upload both installers, then publish.
- **Assets to upload:** `PicCraft-0.1.0-beta.9-setup.exe` (Windows) and `PicCraft-0.1.0-beta.9-macos.dmg` (macOS)

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft 0.1.0-beta.9 is the ninth public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS. You can now open a photo straight from your files, rate and flag photos inside Compare, and export at any size.

**[See what's new](https://peter.beens.ca/PicCraft/revisions/beta-9.html)** · **[Watch the tutorials](https://peter.beens.ca/PicCraft/tutorials/)** · **[Give feedback](https://github.com/pbeens/PicCraft/issues/1)**

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlights

- **Open a photo from your files.** Choose **Open With → PicCraft** in Finder or File Explorer, or give the path on the command line. If the folder is new to PicCraft, it offers to add it. PicCraft never makes itself the default app. On Windows, **Tools → Show PicCraft in "Open with"** adds or removes it. On a Mac there is no such option: macOS lists PicCraft by itself once the app is in Applications.
- **Rate and flag in Compare.** Press `C` to compare the selected photos, then use `1` to `5`, `0`, `P`, `X` and `U`.
- **Compare names the subfolder.** A photo from a subfolder shows that folder's name before its file name, as in `Trip / IMG_0012.jpg`.
- **Delete a folder** from its right-click menu or the **Folder** menu. PicCraft shows what is inside and moves it to the Recycle Bin or Trash.
- **Very large pictures are shown,** such as big TIFF scans and panoramas. Photos that still can't be shown say why.
- **Keyboard shortcuts** are listed under **Help → Keyboard Shortcuts...**.
- **Export at a custom size**, typed in pixels.
- **Eleven tutorials** under Help → Tutorials, three of them new, with larger text that is easier to read. On a short screen the tutorial window scrolls.
- **Choose which folder names to ignore**, such as `_thumbnails`, under **Tools → Ignored Folders...**.
- **One copy of PicCraft at a time**, so two can't overwrite each other's settings.

### Fixes

- Photos being deleted show "Deleting..." instead of "Loading...".
- Compare no longer keeps the computer busy, or holds up thumbnails, while it is open.
- The `._` files that Macs leave beside photos on other drives are ignored, instead of showing as broken photos.
- Damaged and unsupported files are no longer queued again every time PicCraft starts, and new photos in a large library are found sooner.
- The Export menu stays open when you change the export folder, so you can choose a size next.
- Clearing a search keeps you on the folder you chose, with the sidebar open at it.
- Moving or renaming photos no longer rescans the library or makes their thumbnails again.
- Picasa's hidden `.picasaoriginals` folders, which hold copies from before editing, are now left out. `Originals` folders still are too; untick the name in **Ignored Folders** if you keep photos in them.
- While the list is sorted by tags, each row's tags are in the same order.
- The Photo Viewer's top buttons no longer overlap in a narrow window.
- On Linux, **Check for Updates** gives the steps for building from source.
- The update window no longer says PicCraft only checks when you ask.
- PicCraft keeps a log of any time it stops responding, to help find the cause.
- Selecting a photo now always shows its dimensions.
- An interrupted save no longer risks your settings, albums or tags: the old file stays in place.

### Installing on Windows

1. Download `PicCraft-0.1.0-beta.9-setup.exe` from this page and open it.
2. Windows will probably show a blue **Windows protected your PC** message, because this beta is not yet code-signed. The only button you'll see at first is **Don't run**. Click the **More info** link instead.
3. Check that the app name shown is `PicCraft-0.1.0-beta.9-setup.exe`, then click **Run anyway**, which now appears.
4. Follow the installer's steps. PicCraft installs for your user account only, so no administrator password is needed.

If you have an earlier beta, this one replaces it and keeps your tags, albums, cache and settings.

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.9-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. Open PicCraft from Applications. It is signed and notarized by Apple, so macOS only asks you to confirm that you want to open it. Click **Open**.

### Linux

There is no download. [Build it from source](https://peter.beens.ca/PicCraft/install-linux.html). Linux has had little testing.

### Known limitations

- PicCraft does not edit photos or play videos yet.
- The Windows installer is not code-signed, so SmartScreen may warn the first time.
- Exporting a TIFF at 100% without rotating it copies the TIFF, not a JPEG.
- Tags, captions and alt text are saved beside your photos, not in the photo files, so other programs don't see them yet.
- The List and Thumbnails choice and the list's column widths are not remembered after you close PicCraft.
- Extremely large images are skipped by design: those that unpack to more than an eighth of the computer's memory (at least 512 MB, at most 4 GB), or over 1,000 megapixels.
- HEIC photos can't be opened yet.

### Feedback

Please report problems or suggestions with this beta in the [Beta 9 feedback issue](https://github.com/pbeens/PicCraft/issues/1). Include the steps, what you expected, what happened, and the approximate library size.

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for testers, not for GitHub)

The release checks, starting from an installed beta 8:

- [x] (Windows) Update to beta 9: folders, albums, tags and settings are still there, and no build time shows beside the version number.
- [x] (Windows) With PicCraft closed, then open, use **Open With** on a photo in a watched folder and in a new one. Try each offered folder and **Not now**.
- [x] (Windows) Untick **Tools → Show PicCraft in "Open with"**, check PicCraft leaves the list, then tick it again. Untick it, install beta 9 again, and check it stays off.
- [ ] Mac: with PicCraft in Applications, check it is under **Open With** in Finder, and that the Tools menu has no option for it.
- [x] (Windows) Move photos to another folder, then undo: no rescan, and the thumbnails stay.
- [x] (Windows) Add a name under **Tools → Ignored Folders...**, scan, and check those folders disappear; remove it and check they return.
- [x] (Windows) Search, click a folder, clear the search: the sidebar stays on that folder.
- [x] (Windows) Start PicCraft a second time: the open window comes forward. (Both copies must be beta 9: beta 8 doesn't have this, so it opens beside beta 9.)
- [x] (Windows) Select photos, press `C`, rate and flag them, and close with `C`.
- [x] (Windows) Compare photos from different subfolders: each shows its subfolder's name before the file name.
- [x] (Windows) Delete a folder from its right-click menu and from the **Folder** menu: it goes to the Recycle Bin, and drive roots and the home folder are refused.
- [x] (Windows) Delete a photo: it shows "Deleting..." until it is gone.
- [x] (Windows) Very large TIFFs get thumbnails; photos that still can't be shown say why.
- [x] (Windows) Restart PicCraft: damaged and unsupported files are not queued again.
- [x] (Windows) Export at a custom size.
- [x] (Windows) Change the folder in the Export menu: the menu stays open.
- [x] (Windows) Sort the list by tags and check the order within rows.
- [x] (Windows) Narrow the Photo Viewer with the Inspector open and check nothing overlaps.
- [ ] Watch the three new tutorials: the text is easy to read, and on a short screen the window scrolls instead of cutting off the tips.
- [x] (Windows) Click photos and check the Inspector shows their dimensions.
- [x] (Windows) Change settings, tags and an album, restart, and check they were saved.
- [ ] Windows: uninstall and check PicCraft is gone from **Open with**.
