# PicCraft 0.1.0-beta.2

**Release date:** 2026-12-11  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Beta

> **Build status:** the Windows setup installer is built (`PicCraft-0.1.0-beta.2-setup.exe`). The macOS DMG still has to be built on a Mac with `scripts/package-macos.sh`. Installers are not committed to Git; upload them to the GitHub Release by hand.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.2`
- **Tag:** `v0.1.0-beta.2`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.2
- **Mark as pre-release:** Yes
- **Assets to upload:** `PicCraft-0.1.0-beta.2-setup.exe` (Windows) and `PicCraft-0.1.0-beta.2-macos.dmg` (macOS)
- **Windows download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.2/PicCraft-0.1.0-beta.2-setup.exe
- **macOS download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.2/PicCraft-0.1.0-beta.2-macos.dmg
- **macOS signing:** ad-hoc, not notarized. First launch needs right-click → **Open** (see the 0.1.0-beta.1 notes for the full steps).

The Windows setup installs per user to `%LocalAppData%\Programs\PicCraft` without administrator rights, and upgrades an existing 0.1.0-beta.1 installation in place. It is built from `PicCraft-0.1.0-beta.2.iss` with Inno Setup 6. Because the installer is not code-signed, Windows SmartScreen may show **Windows protected your PC**; choose **More info → Run anyway** only for the file downloaded from the release page. PicCraft does not modify your original photos; its cache, indexes, and managed metadata live in per-user application-data locations.

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft 0.1.0-beta.2 is the second public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS. It adds star ratings, Picked/Rejected flags, captions, folder sorting and exclusion, and many speed and reliability fixes.

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlight: tag many photos in seconds with +All

Ctrl-click (Cmd-click on a Mac) or Shift-click several photos, then look at the Inspector. Tags that only some of the selected photos have show a count like `Family (2/5)` with a **+All** button. One click applies that tag to every selected photo, and the Recommended Tags beside it work the same way. It is the fastest way to tag a whole set of similar photos. Tags are stored beside your photos and never written into the image files.

### What's new

#### Ratings, flags, captions, and filtering

- **Star ratings and Picked/Rejected flags.** The Photo Viewer has a bottom bar with clickable 1–5 stars and Pick / Reject / Unflag buttons that show their shortcuts (`1`–`5`, `0`, `P`, `X`, `U`). An **Auto-advance** checkbox moves to the next photo after each mark. Marks show as badges on grid thumbnails.
- **Rate and flag from the grid.** Select one or many thumbnails and press `1`–`5`, `0`, `P`, `X`, or `U`, or right-click and choose **Rate / Flag**.
- **Marks filter and sort by rating.** A **Marks** menu filters by minimum rating and by flag (Picked, Rejected, Unflagged, Hide rejected). Sort has a **Rating** option, highest first.
- **Captions.** Type a caption in the Inspector under Photo Info; the Photo Viewer shows it over the bottom of the image. Grid thumbnails still show filenames.
- **Camera in Photo Info.** Shows the camera make and model from EXIF.
- Marks and captions are stored in the folder's `.piccraft.json` sidecar. Original photos are never modified, and older sidecar files load unchanged.

#### Folders and moves

- **Exclude from Watch List.** Right-click a subfolder of a watched folder to skip it and everything under it. Manage exclusions under **Folder Manager → Excluded Folders**, where **Restore** brings them back. Nothing is deleted.
- **Sort folders.** Folder → Sort Folders By: name, size on disk, number of images, or last edited, with a Reverse option. Remembered between sessions.
- **Move photos without confirmation** (Tools menu). Dragging photos onto a watched folder moves them immediately, with their tags, ratings, flags, and captions. Name conflicts are renamed, never overwritten. Undo still works.
- Deeply nested folders tighten their indentation so names stay visible.
- On macOS, watched folders in different places (for example your home folder and an external drive) each appear as their own top-level folder.
- The Folder Manager watch list resizes with the window.
- Right-click → Show in Finder/File Explorer and Copy File Path apply to every selected photo.
- Clicking a failed file's path expands, highlights, and scrolls to its folder in the sidebar.

#### Viewer and thumbnails

- **Fit-all thumbnails.** Double-click the Thumbnails slider to size the grid so every photo in the view fits without scrolling. **Ctrl/Cmd+D** deselects all.
- **Fit** no longer enlarges small photos beyond 200%, and the zoom slider no longer shrinks small photos before growing them.
- Viewer zoom shortcuts changed so `0`–`5` can rate: **F** fits to window, **Z** shows 1:1 (also Ctrl/Cmd+0 and Ctrl/Cmd+1).
- **Transparent PNGs** no longer turn black in thumbnails and previews.

#### Reliability, speed, and cache

- **Fewer random rescans.** PicCraft ignores changes that cannot affect the library (`.DS_Store`, `Thumbs.db`, `._*` files, its own sidecars, temp files, and excluded folders).
- **The green "preparation complete" banner hides itself** after 10 seconds if not dismissed.
- **Quieter preparation banner.** After the first scan at launch, the banner only returns when you add a folder or when 100+ files are queued for caching. Any other rescan, including the file watcher's, shows just a small pulsing dot in the status bar.
- **App bundles skipped.** Scans no longer look inside `.app` folders (thousands of program icons). A Folder Manager checkbox turns scanning inside apps back on.
- **Faster scans.** `.venv`, `venv`, `site-packages`, `node_modules`, `.git`, and `tmp`/`.tmp`/`.temp` folders are skipped automatically, and scanning is quicker when folders are excluded.
- The banner buttons are now **Cache Statistics** and **Failed Files (N)**, which opens the failed/unreadable list directly.
- **Prune Cache** (Tools → Cache Maintenance): remove cached thumbnails and previews for photos no longer in your library, and optionally old viewer previews. It shows counts and sizes first and always asks.
- Build and cache folders marked with `CACHEDIR.TAG` (such as Rust `target` folders) are skipped, so compiling inside a watched folder no longer triggers rescans.
- After a cache backup finishes, PicCraft opens its folder with the backup file selected.
- Fixed endless rescans in busy watched folders (such as a whole home folder) and made new scans cancel the one still running, so the "Scanning folders" banner stops reappearing.
- Fixed a crash that could happen when a scan finished with fewer photos than were showing, for example after excluding a big folder mid-scan.

#### About and support

- The About box shows the version and a plain-language summary of what is included, and has a **Buy me a coffee** button. The same button sits at the right end of the menu bar. PicCraft is free; support is optional.

### Installing on Windows

1. Download and run `PicCraft-0.1.0-beta.2-setup.exe`. It installs for your user account only (`%LocalAppData%\Programs\PicCraft`), so no administrator password is needed. An existing 0.1.0-beta.1 installation is upgraded in place, and your tags, cache, and settings are kept.
2. The installer is not yet code-signed, so Windows SmartScreen may show **Windows protected your PC**. Select **More info**, check that the file is `PicCraft-0.1.0-beta.2-setup.exe` downloaded from this page, then select **Run anyway**.

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.2-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. This beta is **not yet notarized by Apple**, so macOS will block the first launch. Right-click (or Control-click) PicCraft in Applications and choose **Open**, then click **Open** again. On macOS 15 (Sequoia) or later, if no Open option appears, try to open PicCraft once, then go to **System Settings → Privacy & Security** and click **Open Anyway** next to the PicCraft message.
3. If macOS says the app is "damaged", run `xattr -dr com.apple.quarantine /Applications/PicCraft.app` in Terminal and open it again.

### Known limitations

- Scanning a whole drive or home folder can still take many minutes. Folder counts are only final when the "Library preparation" banner finishes. Exclude folders such as `~/Library` to speed it up.
- Folder and tag counts in the sidebar do not yet reflect the Marks filter, and the Marks filter is not remembered between sessions.
- Captions are not searched and are not shown under grid thumbnails.
- Picasa `.picasa.ini` entries are not moved along with photos.
- There is no Check for Updates yet; download new versions from the GitHub Releases page.
- Cached thumbnails of transparent PNGs keep their old look until refreshed (right-click a folder → Refresh Thumbnails).
- The macOS build is not notarized. Date-range filtering and a slideshow are not available yet. The in-window menu bar is used on macOS (no native Mac menu bar).

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for the tester email, not for GitHub)

- Select several photos with Ctrl/Cmd-click, find a tag that only some of them have, and click **+All** to tag them all.
- Rate, pick, and reject photos in the viewer and from the grid with the keyboard and the mouse; try Auto-advance, the Marks filter, and sort by Rating. Select several thumbnails and rate them at once.
- Add, edit, and clear captions, then restart PicCraft and confirm they persist.
- Exclude a subfolder of a watched folder, restart, and restore it from Folder Manager.
- Try each Folder → Sort Folders By option in Tree, Simplified, and Flat views, with and without Reverse.
- Double-click the Thumbnails slider in a folder of about 10–40 photos and in a very large folder. Press Ctrl/Cmd+A then Ctrl/Cmd+D.
- Expand a folder tree many levels deep and check the names stay readable.
- On a Mac, watch both your home folder and an external drive and confirm both show at the top of the folder list.
- Drag photos to another watched folder with confirmation turned off, then Undo.
- Open a transparent PNG and a very small photo, and drag the zoom slider.
- Dismiss the preparation banner, then add a few photos to a watched folder: the banner should stay hidden and a pulsing dot should show briefly in the status bar.
- Let a preparation run finish and leave the green complete banner alone: it should disappear after about 10 seconds.
- Watch a folder that contains `.app` programs: their internal icons should not appear. Turn on Folder Manager → Scan inside application bundles and confirm a rescan picks them up.
- Open Tools → Cache Maintenance → Prune Cache and check the numbers look right before removing anything.
- Click a path in Failed Files and check its folder highlights in the sidebar. Run a cache backup and check its folder opens.
- Open About PicCraft and the **Buy me a coffee** buttons.

When reporting a problem, include the steps, what you expected, what happened, and the approximate library size.
