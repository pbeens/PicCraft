# PicCraft 0.1.0-beta.9

**Release date:** not set (put it here, in `CHANGELOG.md` and on the website)  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel); Linux builds from source  
**Status:** Draft

> **Build status**
>
> - **Windows:** not built. Compile `PicCraft-0.1.0-beta.9.iss` with Inno Setup 6, with `PICCRAFT_RELEASE=1` set for the `cargo build --release` before it. The script is new in one respect (it registers PicCraft under **Open with**) and has never been compiled.
> - **macOS:** not built. Use `scripts/package-macos.sh`.
>
> Building needs Rust 1.95 or newer, and Git: one library, `craft-atomic`, is fetched from GitHub on the first build.
>
> Installers are not committed to Git; upload them to the GitHub Release by hand.

## Before publishing

1. Build both installers and record their sizes and SHA-256 sums above.
2. Test on each platform and record it in [`TESTING.md`](../../TESTING.md). Not yet confirmed: **Open with** and uninstalling on Windows; **Open With** and **Copy Photo** on Linux (copied pictures may not stay on the clipboard; suspected, not reproduced).
3. Decide whether the export fix (TIFF saved as JPEG at 100%, see `tasks.md`) goes in. If it does, update this page, `CHANGELOG.md`, the revisions page and `website/features/export.qmd`.
4. Set the date and remove "not yet released" from `website/revisions/`, update `website/_variables.yml`, the home page's **New in...** and the README download links, add screenshots, then run `quarto render`.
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

**[See what's new](https://peter.beens.ca/PicCraft/revisions/beta-9.html)** · **[Watch the tutorials](https://peter.beens.ca/PicCraft/tutorials/)**

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlights

- **Open a photo from your files.** Choose **Open With → PicCraft** in Finder or File Explorer, or give the path on the command line. If the folder is new to PicCraft, it offers to add it. PicCraft never makes itself the default app.
- **Rate and flag in Compare.** Press `C` to compare the selected photos, then use `1` to `5`, `0`, `P`, `X` and `U`.
- **Keyboard shortcuts** are listed under **Help → Keyboard Shortcuts...**.
- **Export at a custom size**, typed in pixels.
- **Eleven tutorials** under Help → Tutorials, three of them new.
- **One copy of PicCraft at a time**, so two can't overwrite each other's settings.

### Fixes

- While the list is sorted by tags, each row's tags are in the same order.
- The Photo Viewer's top buttons no longer overlap in a narrow window.
- On Linux, **Check for Updates** gives the steps for building from source.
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
- Very large images (over about 120 megapixels) are skipped by design.

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for testers, not for GitHub)

The full step-by-step plan is [`website/testing/beta-9.qmd`](../../website/testing/beta-9.qmd), with results collected on [issue #1](https://github.com/pbeens/PicCraft/issues/1). The release checks, starting from an installed beta 8:

- [ ] Update to beta 9: folders, albums, tags and settings are still there, and no build time shows beside the version number.
- [ ] With PicCraft closed, then open, use **Open With** on a photo in a watched folder and in a new one. Try each offered folder and **Not now**.
- [ ] Start PicCraft a second time: the open window comes forward.
- [ ] Select photos, press `C`, rate and flag them, and close with `C`.
- [ ] Export at a custom size.
- [ ] Sort the list by tags and check the order within rows.
- [ ] Narrow the Photo Viewer with the Inspector open and check nothing overlaps.
- [ ] Watch the three new tutorials.
- [ ] Click photos and check the Inspector shows their dimensions.
- [ ] Change settings, tags and an album, restart, and check they were saved.
- [ ] Windows: uninstall and check PicCraft is gone from **Open with**.
