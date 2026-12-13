# PicCraft 0.1.0-beta.5

**Release date:** 2026-12-13  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Beta

> **Build status:** macOS built; Windows still to build. Publish only when both are attached.
>
> - **Windows:** not built yet. On the PC, pull, run `cargo test` and `cargo build --release` in `app/`, then compile `PicCraft-0.1.0-beta.5.iss` with Inno Setup 6 and record the size and SHA-256 here.
> - **macOS:** `PicCraft-0.1.0-beta.5-macos.dmg`, 16.6 MB (17,455,757 bytes), SHA-256 `46d18fa5269c7ff186f27c3dfbbe20b5fc50b744d9d33c01ddd158b94a551ad9`. Universal (Apple Silicon and Intel), ad-hoc signed. Built on 2026-12-12 with `scripts/package-macos.sh` (158 tests passing on the Mac).
>
> Installers are not committed to Git; upload them to the GitHub Release by hand.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.5`
- **Tag:** `v0.1.0-beta.5`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.5
- **Mark as pre-release:** No (as for earlier betas; Check for Updates works either way)
- **Draft first:** save the release as a draft, upload both installers, then publish. The update check ignores drafts, so beta 4 users are only told about beta 5 once both downloads are there.
- **Assets to upload:** `PicCraft-0.1.0-beta.5-setup.exe` (Windows) and `PicCraft-0.1.0-beta.5-macos.dmg` (macOS)
- **README:** the version number and both download links already point to 0.1.0-beta.5, so they only work once the release is published. Publish soon after pushing.

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft 0.1.0-beta.5 is the fifth public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS. The built-in Sample Gallery now behaves like your own photos, it's much clearer when a view is filtered, and the sidebar and Inspector have some small improvements.

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlight: a Sample Gallery you can really use

The sample pictures are now real files, in a **PicCraft Sample Gallery** folder in your home folder. Try anything on them: move, rename, delete to the Trash or Recycle Bin, exclude, tag, rate and caption, using the same menus as for your own photos. Your changes are now kept until you reset.

**Tools → Sample Gallery** has three choices:

- **Sample Gallery Only** hides your own folders, photos, albums and tag suggestions, which is handy for showing PicCraft to someone. Nothing is removed. Folder Manager and Failed Files still list your folders.
- **Show Sample Gallery** turns the gallery on or off.
- **Reset Sample Gallery** brings back deleted, moved and excluded samples with their original tags, ratings, picks, captions and rotation. Files you added yourself are left alone.

If you had the Sample Gallery turned off, it stays off and no folder is created.

### Highlight: see when a view is filtered

While search text, the Marks filter or a tag filter is narrowing what you see, an amber **FILTERED** pill beside the folder or album name says which, and the count reads, for example, "6 of 37 photos". Click the pill to clear them all.

### Also new

- **Sort your tags** by **Popular** (most used first) or **A-Z**, using the two buttons on the sidebar's Tags bar. PicCraft remembers your choice.
- **Click Location in the Inspector** to show the photo in Finder or File Explorer.
- The button above the thumbnails that opens the side panel is now called **Inspector** (it was **Tags**), matching the Photo Viewer.
- Fixed: making the sidebar's **Albums** section taller no longer pulls the Watch List up.

### Installing on Windows

1. Download and run `PicCraft-0.1.0-beta.5-setup.exe`. It installs for your user account only (`%LocalAppData%\Programs\PicCraft`), so no administrator password is needed. An existing earlier beta is upgraded in place, and your tags, albums, cache, and settings are kept.
2. The installer is not yet code-signed, so Windows SmartScreen may show **Windows protected your PC**. Select **More info**, check that the file is `PicCraft-0.1.0-beta.5-setup.exe` downloaded from this page, then select **Run anyway**.

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.5-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. This beta is **not yet notarized by Apple**, so macOS blocks it the first time. Open PicCraft; when macOS says **"PicCraft.app" Not Opened**, click **Done** (not **Move to Trash**).
3. Open **System Settings → Privacy & Security**, scroll down to **Security**, and click **Open Anyway** next to the PicCraft message. Confirm with **Open Anyway**, then enter your password or use Touch ID. On macOS 14 (Sonoma) or earlier, you can instead right-click (or Control-click) PicCraft in Applications, choose **Open**, then click **Open** again.

**Or, if you're comfortable with Terminal**, paste this, press Return, then open PicCraft as usual. It also fixes a message saying the app is "damaged".

```
xattr -dr com.apple.quarantine /Applications/PicCraft.app
```

Only do either of these for a copy downloaded from this page. You may need to do it again after installing a new version.

### Known limitations

- Hiding works on whole watched folders. To hide one subfolder of a watched folder, use **Exclude from Watch List** for now, which also stops it being scanned.
- Albums are manual only, and **New Album...** in the sidebar makes an empty album. To start an album with the selected photos, right-click them and choose **Add to Album → New Album...**.
- On high-resolution Mac screens, the largest thumbnail sizes can look slightly soft.
- Scanning a whole drive or home folder can still take many minutes. Folder counts are only final when the "Library preparation" banner finishes.
- Folder and tag counts in the sidebar do not yet reflect the Marks filter, and the Marks filter is not remembered between sessions.
- A saved rotation affects PicCraft only; other programs will not show it. Picasa `.picasa.ini` entries are not moved along with photos.
- A few old GIF files that other programs open may be reported as failed. Very large images (over about 120 megapixels) are skipped by design.
- The macOS build is not notarized. Date-range filtering and a slideshow are not available yet.

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for testers, not for GitHub)

Start from an installed beta 4, so the first section tests the update itself.

### 1. Updating from beta 4

- [ ] With beta 4 installed and beta 5 published (not a draft), start beta 4: the green **Update available** button appears and opens the beta 5 release page.
- [ ] Windows: run the setup; it upgrades in place. Mac: open the DMG and replace PicCraft in Applications.
- [ ] **Help → About** shows 0.1.0-beta.5. Watched folders, albums, tags and settings are all still there.
- [ ] A **PicCraft Sample Gallery** folder appears in your home folder (only if the Sample Gallery was on).

### 2. Sample Gallery

- [ ] Delete a few samples to the Trash or Recycle Bin, move one to another folder and rename one. Then **Tools → Sample Gallery → Reset Sample Gallery**: all 37 are back where they started, with no extra copies.
- [ ] Change tags, ratings and captions, restart PicCraft, and confirm they're kept. Reset puts them back.
- [ ] Add a photo of your own to the gallery folder, reset, and confirm it's still there.
- [ ] Turn **Sample Gallery Only** on: none of your own folders, albums or tags show. Restart: it stays on. Turn it off: everything returns.
- [ ] Untick **Show Sample Gallery**, then tick it again.

### 3. Filtered indicator

- [ ] Search, then set a Marks filter, then click a tag: the pill names each one. Click it: all clear.

### 4. Sidebar and Inspector

- [ ] Click **Popular** and **A-Z** on the Tags bar: the order changes, the section doesn't minimize, and the choice survives a restart.
- [ ] Drag Albums taller than its contents: the Watch List stays put.
- [ ] Click **Location** in the Inspector: Finder or File Explorer opens with the photo selected.

When reporting a problem, include the steps, what you expected, what happened, and the approximate library size.
