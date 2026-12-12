# PicCraft 0.1.0-beta.2 (DRAFT)

> **Draft.** The version number, date, installers, and checksums are placeholders until the release is built. This page mirrors `[Unreleased]` in `CHANGELOG.md`, which is not finalized. Update both together. Features still in progress (Check for Updates, a Failed Files entry under Tools) are listed under "Planned for this release" and must be moved or removed before publishing.

**Release date:** [YYYY-MM-DD]  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Beta

## Download

- **Windows setup installer:** [download URL]
- **Installer filename:** `piccraft-0.1.0-beta.2-win64.exe`
- **SHA-256:** `[checksum]`
- **macOS disk image:** [download URL]
- **Disk image filename:** `PicCraft-0.1.0-beta.2-macos.dmg`
- **SHA-256:** `[checksum]`
- **macOS signing:** ad-hoc, not notarized. First launch needs right-click → **Open** (see the 0.1.0-beta.1 notes for the full steps).

The installer does not modify your original photos. PicCraft's cache, indexes, and metadata are stored separately in per-user application-data locations.

## What's new

### Culling and organizing

- **Star ratings and Picked/Rejected flags.** The Photo Viewer has a bottom bar with clickable 1–5 stars and Pick / Reject / Unflag buttons that show their shortcuts (`1`–`5`, `0`, `P`, `X`, `U`). An **Auto-advance** checkbox moves to the next photo after each mark. Marks show as badges on grid thumbnails.
- **Rate and flag from the grid.** Select one or many thumbnails and press `1`–`5`, `0`, `P`, `X`, or `U`, or right-click and choose **Rate / Flag**.
- **Fit-all thumbnails.** Double-click the Thumbnails slider to size the grid so every photo in the view fits without scrolling. **Ctrl/Cmd+D** deselects all.
- **Marks filter and sort by rating.** A **Marks** menu in the toolbar filters by minimum rating and by flag (Picked, Rejected, Unflagged, Hide rejected). Sort now has a **Rating** option, highest first.
- **Captions.** Type a caption in the Inspector under Photo Info. The Photo Viewer shows it over the bottom of the image. Grid thumbnails still show filenames.
- **Camera in Photo Info.** Shows the camera make and model from EXIF.
- All marks and captions are stored in the folder's `.piccraft.json` sidecar. Original photos are never modified, and older sidecar files load unchanged.

### Watch list and moves

- **Exclude from Watch List.** Right-click a subfolder of a watched folder to skip it and everything under it. Manage them under **Folder Manager → Excluded Folders**, where **Restore** brings them back. Nothing is deleted.
- **Move photos without confirmation** (Tools menu). Dragging photos onto a watched folder moves them immediately, with their tags, ratings, flags, and captions. Name conflicts are renamed, never overwritten. Undo still works.
- Right-click → Show in Finder/File Explorer and Copy File Path now apply to every selected photo.
- Fixed a crash that could happen when a scan finished with fewer photos than were showing, for example after excluding a big folder mid-scan.
- On macOS, watched folders in different places (for example your home folder and an external drive) each appear as their own top-level folder instead of being grouped under a hidden "/" entry.
- Deeply nested folders in the sidebar tighten their indentation so names stay visible.
- The Folder Manager watch list now resizes with the window.

### Viewer and thumbnails

- **Fit** no longer enlarges small photos beyond 200%, and the zoom slider no longer shrinks small photos before growing them. The label shows the real percentage.
- Viewer zoom shortcuts changed so `0`–`5` can rate: **F** fits to window, **Z** shows 1:1 (also Ctrl/Cmd+0 and Ctrl/Cmd+1).
- **Transparent PNGs** no longer turn black in thumbnails and previews.

### Reliability and cache

- **Fewer random rescans.** PicCraft ignores changes that cannot affect the library, such as `.DS_Store`, `Thumbs.db`, `._*` files, its own sidecars, temp files, and excluded folders. The Library Preparation banner no longer reappears on its own.
- Clicking a failed file's path now also expands, highlights, and scrolls to its folder in the sidebar.
- The banner buttons are now **Cache Statistics** and **Failed Files (N)**, which opens the failed/unreadable list directly.
- Faster scanning of very large libraries when folders are excluded.

## Planned for this release

- **Check for Updates** (Help menu), manual only. It needs the HTTP library and GitHub-contact approvals first.
- A **Failed Files** entry under the Tools menu.

## What to test

- Select several thumbnails and rate or flag them at once (keyboard and right-click). Click a path in Failed Files and check the folder highlights in the sidebar.
- On a Mac, watch both your home folder and an external drive and confirm both show at the top of the folder list.
- Expand a folder tree many levels deep and check the names stay readable.
- Double-click the Thumbnails slider in folders of about 10–40 photos and in a very large folder. Press Ctrl/Cmd+A then Ctrl/Cmd+D.
- Rate, pick, and reject photos in the viewer with the keyboard and the mouse. Try Auto-advance on and off, then filter with Marks and sort by Rating.
- Add, edit, and clear captions, then restart PicCraft and confirm they persist.
- Exclude a subfolder of a watched folder, restart, and restore it from Folder Manager.
- Drag photos to another watched folder with confirmation turned off, then Undo.
- Open a transparent PNG and a very small photo, and drag the zoom slider.
- Leave PicCraft open on a large or external library and see whether the preparation banner reappears by itself.

When reporting a problem, include the steps, what you expected, what happened, and the approximate library size.

## Known limitations

- Folder and tag counts in the sidebar do not yet reflect the Marks filter.
- Captions are not searched and are not shown under grid thumbnails.
- The Marks filter is not remembered between sessions.
- Picasa `.picasa.ini` entries are not moved along with photos.
- Cached thumbnails of transparent PNGs keep their old look until refreshed (right-click a folder → Refresh Thumbnails).
- The macOS build is not notarized. Date-range filtering, slideshow, and a native macOS menu bar are not available yet.

This is preview software. Keep your original photos and normal backups. Do not treat the PicCraft cache as a backup.
