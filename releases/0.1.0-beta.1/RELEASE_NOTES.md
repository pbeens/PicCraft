# PicCraft 0.1.0-beta.1

**Release date:** 2026-12-11  
**Platform:** Windows x64  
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
- **Asset to upload:** `piccraft-0.1.0-beta.1-win64.exe`
- **Asset download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.1/piccraft-0.1.0-beta.1-win64.exe
- **Asset SHA-256:** `bc1da19cfa34b6a80105bdaf07dac2cef847eac5f4def672610d26b25469d722`

The asset URL is predictable from the repository, tag, and filename, but it will return an error until the executable has been uploaded to that GitHub release.

## GitHub Release description

Copy the following into the GitHub Release description field:

PicCraft 0.1.0-beta.1 is the first public beta of an independent, Picasa-inspired photo organizer and viewer for Windows.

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
- Click a failed/unreadable file to select it in PicCraft and reveal it in File Explorer.

### Important limitations

- PicCraft-managed tags are stored in `.piccraft.json` sidecar files; they are not written into image EXIF/IPTC/XMP data.
- Photo editing, captions, ratings, virtual albums, timeline/GPS views, slideshow/export workflows, and advanced face analysis are not complete.
- Proprietary Picasa database and cache formats are not imported.
- Large-library performance is still being profiled and improved.

### Feedback

Please reply to the tester email with feedback, questions, or recommendations, or report issues through GitHub Issues:

https://github.com/pbeens/PicCraft/issues

## Download

- **Optimized executable:** [piccraft-0.1.0-beta.1-win64.exe](https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.1/piccraft-0.1.0-beta.1-win64.exe)
- **SHA-256:** `bc1da19cfa34b6a80105bdaf07dac2cef847eac5f4def672610d26b25469d722`
- **Installer:** A per-user setup definition is included as `PicCraft-0.1.0-beta.1.iss`. A compiled setup installer requires Inno Setup, which is not installed in the development environment used to create this package.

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

## What to test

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
- The current release is tested primarily on Windows.

Keep your original photo library and normal backups. Do not treat PicCraft's cache as a backup.
