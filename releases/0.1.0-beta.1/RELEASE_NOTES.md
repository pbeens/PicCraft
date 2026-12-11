# PicCraft 0.1.0-beta.1

**Release date:** 2026-12-11  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** First public beta candidate

## GitHub Release form values

Use these values when creating the GitHub release:

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.1 — First Public Beta`
- **Tag:** `v0.1.0-beta.1`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.1
- **Mark as pre-release:** Yes
- **Set as latest release:** No
- **Discussion/category:** Leave unchanged unless GitHub requests a selection.
- **Assets to upload:** `PicCraft-0.1.0-beta.1-setup.exe` (Windows) and `PicCraft-0.1.0-beta.1-macos.dmg` (macOS)
- **Windows asset download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.1/PicCraft-0.1.0-beta.1-setup.exe
- **Windows asset SHA-256:** `60f47e53fcd918e220fcd3c5bfba87ea7aac108cc374dd34cbc873a7f95745fc`
- **macOS asset download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.1/PicCraft-0.1.0-beta.1-macos.dmg
- **macOS asset SHA-256:** `f6ded6a025e794e05497ee9ce3d8ccf6d7166d641b478882dfa7a0eb07512a25`

The asset URLs are predictable from the repository, tag, and filenames, but they will return an error until the files have been uploaded to that GitHub release.

## GitHub Release description

Copy the following into the GitHub Release description field:

PicCraft 0.1.0-beta.1 is the first public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS.

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlights

- Browse watched folders in Tree, Flat, and Simplified views.
- Generate prioritized thumbnails and viewer previews through a persistent cache.
- Search filenames, folders, paths, tags, keywords, people, file types, and dates.
- Show matching folders, all folders, or the selected folder and its descendants during search.
- Add, remove, rename, and filter PicCraft-managed tags without modifying original image files.
- Import supported Picasa people names and face metadata read-only.
- View photos with zoom, pan, previous/next navigation, a resizable filmstrip, and navigation arrows.
- Create folders and subfolders, drag photos between folders, and undo the last move.
- Pause/resume background preparation and optionally finish preparation before browsing.
- Use cache statistics, verification, backup, orphan cleanup, rebuild, and failed-file diagnostics.
- Click a failed/unreadable file to select it in PicCraft and reveal it in File Explorer (Windows) or Finder (macOS).
- Get platform-specific recovery guidance for failed files, including Windows Photos, macOS Preview, and the system image viewer on Linux.
- Native macOS build: universal app for Apple Silicon and Intel Macs, with Finder integration (Reveal in Finder, Get Info) and Mac-style shortcut hints (Cmd/Option).

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.1-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. This beta is **not yet notarized by Apple**, so macOS will block the first launch. Right-click (or Control-click) PicCraft in Applications and choose **Open**, then click **Open** again. On macOS 15 (Sequoia) or later, if no Open option appears, try to open PicCraft once, then go to **System Settings → Privacy & Security** and click **Open Anyway** next to the PicCraft message.
3. If macOS says the app is "damaged", run `xattr -dr com.apple.quarantine /Applications/PicCraft.app` in Terminal and open it again.
4. macOS may ask permission the first time PicCraft reads a folder such as Pictures, Desktop, or an external drive. Allow it so PicCraft can see your photos.

PicCraft stores its configuration in `~/Library/Application Support/com.PicCraft.PicCraft` and its thumbnail cache in `~/Library/Caches/com.PicCraft.PicCraft`. Delete the app to uninstall it; delete those folders to remove its data. Your photos are never touched.

### Important limitations

- PicCraft-managed tags are stored in `.piccraft.json` sidecar files; they are not written into image EXIF/IPTC/XMP data.
- Photo editing, captions, ratings, virtual albums, timeline/GPS views, slideshow/export workflows, and advanced face analysis are not complete.
- Proprietary Picasa database and cache formats are not imported.
- Large-library performance is still being profiled and improved.

### Feedback

Please reply to the tester email with feedback, questions, or recommendations, or report issues through GitHub Issues:

https://github.com/pbeens/PicCraft/issues

## Download

- **Windows installer:** [PicCraft-0.1.0-beta.1-setup.exe](https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.1/PicCraft-0.1.0-beta.1-setup.exe)
- **Windows SHA-256:** `60f47e53fcd918e220fcd3c5bfba87ea7aac108cc374dd34cbc873a7f95745fc`
- **macOS disk image (universal, Apple Silicon + Intel):** [PicCraft-0.1.0-beta.1-macos.dmg](https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.1/PicCraft-0.1.0-beta.1-macos.dmg)
- **macOS SHA-256:** `f6ded6a025e794e05497ee9ce3d8ccf6d7166d641b478882dfa7a0eb07512a25`
- **Installer definition:** `PicCraft-0.1.0-beta.1.iss`

The intended setup location is `%LocalAppData%\Programs\PicCraft`. PicCraft stores its cache, indexes, and managed metadata in the user's application-data locations, not beside the executable or original photos.

## What this beta includes

- Browse watched photo folders in Tree, Flat, and Simplified views.
- Generate prioritized thumbnails and viewer previews through a persistent cache.
- Search filenames, folders, paths, tags, keywords, people, file types, and dates.
- Choose whether search shows matching folders, all folders, or the selected folder's descendants.
- Add, remove, rename, and filter PicCraft-managed tags without modifying original image files.
- Import supported Picasa people names and face metadata read-only.
- View photos with zoom, pan, previous/next navigation, a resizable filmstrip, and navigation arrows.
- Create folders and subfolders, drag photos between folders, and undo the last move.
- Pause/resume background preparation and optionally finish preparation before browsing.
- Use cache statistics, verification, backup, orphan cleanup, rebuild, and failed-file diagnostics.
- Keep unchanged failed/unreadable files from being repeatedly retried, with a clickable diagnostics list and Retry All.
- Click a failed/unreadable file to select it in PicCraft, reveal it in the operating-system file manager, and highlight it where supported.
- Get recovery guidance in the diagnostics window for opening a failed file in the system image viewer and saving a replacement copy without modifying the original automatically.
- Run natively on macOS 11 or later as a universal (Apple Silicon and Intel) app, installed from a drag-to-Applications disk image.

## What to test

Mac testers: also confirm the first-launch steps above, right-click a folder and a photo to try Open in Finder, Reveal in Finder, and Get Info, and check that Cmd+Z undoes a photo move.

Please focus on:

1. Add a representative photo folder and let the preparation banner run. Try pausing and resuming it.
2. Search for a person or tag and switch among the folder-visibility options.
3. Open photos, resize the filmstrip, use the left/right arrows, and inspect the Photo Properties panel.
4. Add and remove tags on one photo and several photos. Confirm the original image file is not modified.
5. Create a subfolder, drag a photo into it, and test Undo Last Move.
6. Open Cache Maintenance and test statistics, verification, and the failed/unreadable-file list.

When reporting a problem, include the steps to reproduce it, expected behavior, actual behavior, approximate library size, and screenshots or diagnostic information when possible.

## Known limitations

- This is the first public beta, not production-ready software.
- Photo edits, captions, ratings, virtual albums, timeline/GPS views, slideshow/export workflows, and advanced face analysis are not complete.
- PicCraft-managed tags are stored in `.piccraft.json` sidecar files; they are not written into image EXIF/IPTC/XMP data.
- Proprietary Picasa database and cache formats are not imported. Supported `.picasa.ini`, `contacts.xml`, and embedded metadata are read-only inputs.
- Large-library performance is still being profiled and improved.
- The Windows build was tested most extensively. The macOS build has been verified to launch, render, and pass the automated test suite, but has had far less hands-on testing; please report anything that looks or behaves wrongly on a Mac.
- The macOS app is ad-hoc signed but not notarized (see "Installing on macOS"), so Gatekeeper requires a one-time manual approval.
- The Windows executable is the original beta.1 build and predates the Mac-style shortcut-hint changes; the next release will rebuild it.

Keep your original photo library and normal backups. Do not treat PicCraft's cache as a backup.
