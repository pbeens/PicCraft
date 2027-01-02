# PicCraft

PicCraft is a cross-platform Rust photo organizer, editor and viewer for Windows and macOS (Linux builds from source) inspired by Google Picasa and the broader ArtCraft family of open-source creative tools.

**Website: [piccraft.dev](https://piccraft.dev/)**, with [screenshots](https://piccraft.dev/#screenshots), [features](https://piccraft.dev/features/), [install help](https://piccraft.dev/install.html) and [what's new in each version](https://piccraft.dev/revisions/).

## Your originals are kept

**PicCraft changes a photo only when you save an edit to it or paste edits onto it, and it always keeps the original.** Before it saves, PicCraft puts the original in a hidden `.PicCraft` folder beside the photo and checks that copy, as Picasa did, so you can always go back. Keep that folder with your photos.

**Editing a RAW does not change the RAW file.** PicCraft keeps your edits as you make them, and shows the RAW with them in its thumbnails and at full size. Other programs still show the RAW as it was. If you want a copy with the edits, use **Export Edited Photo**.

Organizing photos never changes them. What you do is saved beside them in a small, readable text file instead:

- **Tags, star ratings, Picked/Rejected flags, captions, alt text and rotation** go in one file per folder, named `.piccraft.json`, which holds PicCraft's notes for every photo in that folder (much like Picasa's `.picasa.ini`). It's plain JSON, it stays with the folder when you copy or back it up, and deleting it removes PicCraft's notes, the settings of your edits and any virtual versions, but not the photos. (On a Mac, Finder hides files whose names start with a dot.)
- **Albums, your watched-folder list and settings** are kept in PicCraft's own settings folder.
- **Thumbnails and previews** are copies in a separate cache, which PicCraft can rebuild at any time.

Otherwise, PicCraft touches files on disk only when you ask it to: moving photos to another folder, creating or renaming a folder, or **Move to Trash / Recycle Bin**, which asks first and can be undone from the bin. Those change where a file is, never what's in it.

**What's planned.** Once PicCraft has proven itself in use, it will save details such as captions, tags, keywords and ratings into the photos themselves, so other programs can see them. That changes the file, and no separate copy of the original is kept just for that.

## RAW files take time

PicCraft can show your camera's RAW files, but only when you ask. **Adding them is like importing into Lightroom: it takes time.** PicCraft has to read every RAW file and make its preview, and a folder with thousands can take a long time. That's normal, and you wait once, because PicCraft remembers the result.

Right-click a folder and choose **Scan for RAW**. Start with one shoot rather than your whole library, and do big folders when you can leave the computer to it. You can't use PicCraft, or pause, until the scan ends. [More about RAW files, and which ones work](https://piccraft.dev/features/raw.html).

## Download PicCraft (free)

PicCraft is a free beta for Windows and Mac. Current version: **0.13.0**.

<!-- Release checklist: update both version numbers in these two links when publishing a new release. -->
- **Windows:** [Download the installer (PicCraft-0.13.0-setup.exe)](https://github.com/pbeens/PicCraft/releases/download/v0.13.0/PicCraft-0.13.0-setup.exe)
- **Mac:** [Download the disk image (PicCraft-0.13.0-macos.dmg)](https://github.com/pbeens/PicCraft/releases/download/v0.13.0/PicCraft-0.13.0-macos.dmg)

Found a problem, or have an idea? [Open an issue on GitHub](https://github.com/pbeens/PicCraft/issues). Testing Beta 13? Please include the version and platform in your report.

**Windows:** open the downloaded file to install. Windows may show a blue "Windows protected your PC" screen because the beta is not yet code-signed. That is expected: click **More info**, then **Run anyway** ([step-by-step pictures](#windows-smartscreen-warning)).

**Mac:** open the downloaded file and drag PicCraft into Applications. The Mac version is signed and notarized by Apple, so macOS only asks you to confirm that you want to open an app downloaded from the internet. Click **Open**.

If macOS instead says **"PicCraft.app" Not Opened**, you have an older or unsigned copy. Download the newest one from the Releases page. If you must use that copy, click **Done** (not **Move to Trash**), open **System Settings → Privacy & Security**, scroll down to **Security**, and click **Open Anyway** next to the PicCraft message. If you're comfortable with Terminal, this command does the same job; then open PicCraft as usual:

```
xattr -dr com.apple.quarantine /Applications/PicCraft.app
```

PicCraft always keeps your original photos ([how](#your-originals-are-kept)). Older versions and release notes are on the [Releases page](https://github.com/pbeens/PicCraft/releases).

It is an independent project. PicCraft is not affiliated with, endorsed by, or associated with Google, Picasa, or ArtCraft.

![PicCraft tagging four photos in an album, with the Inspector open](website/assets/images/tagging.webp)

*Tagging several photos at once in the Sample Gallery. Tags are saved in the folder's `.piccraft.json` file. [See what's new in each version](https://piccraft.dev/revisions/).*

## Project status and scope

PicCraft is an active-development beta, not a production-ready photo-management system. The current beta (0.13.0) is intended for evaluation of the editing, browsing, caching, search, folder-management, external-application launch, and metadata-import workflows. Users should keep their original photo library and backups because behavior, persistence formats, and performance policies may still change before a stable release.

How this build compares with Picasa 3.9 is scored in [`PICASA_PARITY.md`](PICASA_PARITY.md) and on the [website](https://piccraft.dev/picasa.html): about 69% of Picasa's desktop features, about 94% of everyday jobs, and about 59% ready to replace Picasa for a typical user.

### What makes PicCraft distinctive

- **Tag many photos in seconds with "+All":** Ctrl-click (Cmd-click on macOS) or Shift-click several photos, and the Inspector shows every tag in the selection. Tags that only some of the photos have appear with a count such as `Family (2/5)` and a **+All** button; one click applies that tag to every selected photo. Combined with the Recommended Tags beside it, similar photos can be tagged in a few clicks instead of one by one. Tags are stored beside your photos, so tagging doesn't change the original files ([what's planned](#your-originals-are-kept)).
- **Transparent library preparation:** a prominent preparation banner reports scanning, thumbnail caching, metadata backfill, queued and in-flight work, rate, ETA, and pause/resume state instead of hiding background work.
- **Search-aware folder navigation:** the folder tree can show only folders containing matches, the complete folder tree, or the selected folder and its descendants. Empty folders and valid drag targets remain available during search.
- **Large-library, browsing-first design:** thumbnails and viewer previews are generated through a persistent, prioritized cache so visible photos receive priority while background preparation yields to interaction.
- **Read-only Picasa people import:** PicCraft can import supported Picasa/XMP people metadata without modifying original photos or Picasa files.
- **Non-destructive organization:** PicCraft-managed tags and metadata are stored separately from original files, with explicit folder operations, conflict handling, cache maintenance, and move recovery.
- **Configurable external applications:** add editors or viewers under **Tools → Open With Options...**, then open selected photos with them from the right-click menu.

### Current limitations

- The application is still beta software.
- **Adding RAW files is slow**, like a Lightroom import, and the window can't be used until the scan ends. Only NEF, NRW and DNG have been tested with real photos so far. Nikon High Efficiency NEFs show the camera's own picture, because PicCraft can't develop them. From Beta 14 on, it converts them to DNG when you edit them, if Adobe's free DNG Converter is installed.
- Smart album export folders are updated only when you save the album or choose **Sync Export Folder Now**, and copies aren't removed when a photo stops matching.
- Proprietary Picasa database/cache formats are not imported. Picasa `.picasa.ini`, `contacts.xml`, and supported embedded metadata are handled instead.
- Red-eye and retouch are basic, and only one photo can be edited at a time. Its edits can then be pasted onto others.
- A timeline, a map of all photos, video support, and face detection are planned.
- There is no Linux installer yet. Linux users need to build PicCraft from the source code; see [Install PicCraft on Linux](https://piccraft.dev/install-linux.html).

### Windows SmartScreen warning

Because early beta executables are not yet signed with a commercial Windows code-signing certificate, Windows Defender SmartScreen may display **“Windows protected your PC”** when the PicCraft setup installer is run. This warning means Windows cannot yet verify the publisher; it does not by itself indicate that PicCraft contains malware.

Only proceed when the executable came from the official [PicCraft GitHub repository](https://github.com/pbeens/PicCraft) or a release link supplied by the project. In the SmartScreen dialog, select **More info**, verify that the application is the PicCraft setup file from the expected release (for example, `PicCraft-0.13.0-setup.exe`), and then select **Run anyway**. Select **Don’t run** if the file came from an unexpected source or its name does not match the release information.

The project plans to revisit code signing as distribution matures. Until then, download installers only from the official GitHub Releases page, which also lists a SHA-256 checksum for each file.

The warning may appear in two stages. The first dialog offers **More info**:

<img src="shots/windows_protect.png" alt="Windows Defender SmartScreen warning for an unsigned PicCraft beta" width="360">

After selecting **More info**, confirm that the displayed application matches the PicCraft release you downloaded. The second dialog then provides the **Run anyway** option:

<img src="shots/windows_protect_2.png" alt="Windows Defender SmartScreen More info dialog for PicCraft" width="360">

## Project goals

- Provide a fast, familiar desktop photo-library experience.
- Support Windows, macOS, and Linux from the architectural start.
- Use current, portable technology and versioned JSON persistence rather than legacy INI storage.
- Browse large libraries through persistent thumbnails and medium-resolution viewer previews.
- Reserve original-resolution loading for explicit inspection, editing, and export.

## Current implementation

The current build includes folder watching, hierarchical/flat/simplified folder views, library browsing, photo viewing, persistent thumbnail and preview caching, cache prioritization for the selected folder, search options and folder-tree visibility modes, Picasa people metadata import, cache maintenance, and cross-platform path handling. See [`CHANGELOG.md`](CHANGELOG.md) and [`app/tasks.md`](app/tasks.md) for implementation history and the active roadmap.

## Feature list

The following is the current feature inventory. Items described as planned or incomplete are intentionally listed separately in [Current limitations](#current-limitations).

### Library and folder management

- Add one or many watched folders through a native folder picker or path entry.
- Copy the edits of one photo and paste them onto others, choosing which panels to paste. Originals are kept, and the paste can be undone for all of them at once.
- Import photos from a memory card, or a camera that shows up as a drive, into folders named by date. Photos already in the library are marked, copies are checked, and the card is never changed.
- Choose continuous filesystem watching or one-time scanning for watched folders.
- **Hide** a watched folder: PicCraft keeps scanning it and preparing its thumbnails in the background, but it stays out of the folder list, grid, and search until you show it again, which is then instant. Folders can be added hidden from the start.
- Select several watched folders in Folder Manager (click, Ctrl/Cmd-click, Shift-click, or the row checkboxes) to switch their scan mode, hide, show, or remove them all at once. Folder Manager fits the screen and scrolls, however many folders you watch.
- Right-click a watched folder in the left panel and use the **Watch List** submenu to choose **Scan Always**, **Scan Once**, or **Hide** (the current setting is checked). Hidden folders stay listed, greyed, in the sidebar Watch List panel.
- Adding a folder that's already watched never makes a duplicate. PicCraft applies the options you chose, such as showing a hidden folder again or switching its scan mode, and the status bar says what changed.
- Filter the Watch List (sidebar and Folder Manager) by typing part of a folder name, such as `1975`.
- Remove folders from PicCraft without deleting anything from disk.
- Right-click a subfolder and choose **Exclude from Watch List** to skip it (for example, a folder of corrupted pictures) while keeping the rest of its watched parent; restore it later in Folder Manager.
- Browse folders in hierarchical Tree, Flat Folder, or Simplified Tree views.
- Show a folder with or without the photos in its subfolders, using **Include subfolders** above the thumbnails or in the **View** menu.
- Sort the photos from a folder and its subfolders together, or keep each folder's photos under its own heading with **Group by folder**.
- Group watched folders under shared parent paths without duplicating the hierarchy.
- Expand and collapse folders, with persisted selection and expansion state.
- Display folder photo counts, matching-versus-total counts, empty-folder labels, and newly created-folder indicators.
- Create and rename folders and subfolders from the application.
- Drag photos into folders or subfolders, including undo and conflict handling.
- Collapse or expand all subfolders at once, refresh the library, and refresh thumbnails without deleting original photos.
- Sort library results by name, date, size, or rating in either direction, and undo the most recent photo move.
- Skip the insides of macOS `.app` bundles when scanning (a Folder Manager checkbox can scan inside them).
- Sort the sidebar folders by name, size, number of images, or last edited (Folder → Sort Folders By).
- Thumbnail sizes run from 72 to 576 px, so large monitors can show big, sharp thumbnails (large tiles use the viewer preview). Double-click the thumbnail size slider to size thumbnails so every photo in the view fits without scrolling, or Ctrl+scroll (Cmd+scroll on a Mac) over the thumbnails to resize them. Ctrl/Cmd+A selects all; Ctrl/Cmd+D, or a click on an empty spot, deselects. Delete (Windows) or Cmd+Backspace (Mac) moves the selected photos, or the photo open in the viewer, to the Trash / Recycle Bin after a confirmation.
- **Export resized copies** of one or many photos: right-click and choose **Export**, then a size from 640 to 3840 px, **Custom size...** to type your own, or **100% (full size)**. Copies go into an `exports` folder inside each photo's folder (you can choose another name, or keep several, in the export menu), with the size at the end of the name, and File Explorer or Finder opens to show them. Tags, ratings, captions and other details go with the copy. Originals are never changed.
- Rate and flag one or many photos straight from the thumbnail grid with the keyboard (`1`–`5`, `0`, `P`, `X`, `U`) or the right-click **Rate / Flag** menu.
- Add a caption to any photo from the Inspector; the Photo Viewer displays it. Captions are stored in the folder's `.piccraft.json` file, not in the image file.
- Optionally move dragged photos without a confirmation prompt (Tools menu); tags, ratings, flags, and captions move with them.
- Open folders in the operating system file manager or terminal, copy paths, rescan, refresh targeted thumbnails, and view native folder properties.
- Right-click photos to **Exclude from PicCraft** (hidden, files untouched, restorable in Folder Manager) or **Delete** (moves to the Trash / Recycle Bin; asks first and is recoverable). Delete is also in the File menu and the Photo Viewer's right-click menu.
- Right-click a folder, or use the **Folder** menu, to **Delete** it: PicCraft shows what is inside, always asks, and moves it to the Trash / Recycle Bin.

### RAW files

- Show RAW files from most cameras: DNG, CR2, CR3, CRW, NEF, NRW, ARW, RAF, RW2, ORF, PEF, SRW, 3FR, FFF, MRW, ERF and MEF ([compatibility list](https://piccraft.dev/features/raw.html#compatibility)).
- Add them one folder at a time with **Scan for RAW**, in the folder's right-click menu or above the thumbnails. **This takes time, like a Lightroom import**, which is why ordinary scans leave RAW files out. PicCraft remembers the folder, and later reads only RAW files that are new or changed.
- **Stop Including RAW** takes them out of PicCraft again. The files, their tags and their ratings are kept.
- **Pair RAW/JPEG** shows a RAW and its JPEG as one thumbnail marked **J+RAW**, named like `IMG_1.jpg / NEF`. The Photo Viewer opens the JPEG, and **J / RAW** switches between the two. Tags, ratings, flags, moving, renaming and deleting apply to both files, and deleting a pair always asks first. Pixel phone names and DNGs ending in `_dng` are matched too.
- **Review RAW/JPEG Pairs** shows each JPEG beside its RAW, so you can mark and delete the RAWs you don't need. JPEGs are never deleted there.
- Choose, for each RAW type, whether PicCraft develops the picture or shows the one the camera saved (**Tools → RAW Settings...**).
- Export RAW files as JPEGs at any size, with their date and camera details. RAW files are never changed.

### Editing

- Crop, straighten (with a slider, or by drawing lines on the photo), red-eye, retouch, Auto Enhance, Auto Contrast and Auto Color.
- Light, Color and Detail sliders, with a histogram, a clipping view, sharpening, noise reduction, and **Denoise RAW** for sensor data.
- 19 effects, four kinds of frame with print sizes, and saved effects to use on other photos.
- Compare before and after with a line you drag across the photo.
- **Save** keeps the original in a hidden `.PicCraft` folder. Every setting can be changed later, **History** goes back to any step, and **Revert to Original** undoes everything.
- **RAW files are never edited.** PicCraft keeps the edits and a separate picture that shows them.
- **Virtual versions:** several looks of one photo, each with its own edits, stars, flag, tags and captions, without another picture file.

### Photo Tray, collages and web pages

- **Photo Tray:** hold photos from any folders (`H`), then export them or add them to an album.
- **Create → Collage** puts up to 100 photos in one picture. **Create → Web Page** makes a folder with a page of photos for any browser or web host.

### Albums

- Group photos from any folder into named albums without moving or copying files. Add photos by right-clicking and choosing **Add to Album**, or drag them onto an album in the sidebar. Albums are saved in `albums.json` in PicCraft's settings folder.
- **Smart albums** fill themselves from a rule, such as `rating:5` or `tag:family`. Rules can use flags and combine conditions, such as `tag:family rating:4 flag:picked`. They can also save full-size copies of their photos in a folder you choose.

### Search and filtering

![The Search Options pop-up with field checkboxes and the power search prefixes](shots/search_box.png)

*The Search Options pop-up: choose which fields plain words search, or type a prefix such as `tag:` or `caption:` to search one field.*

- Power users can limit a term to one field with `file:`, `folder:`, `path:`, `tag:`, `people:`, `caption:`, `alt:`, `has:alt`, `missing:alt`, `rating:`, `flag:`, `is:virtual`, `type:` or `date:` (for example `tag:waterfall type:jpg caption:"golden gate"`). Terms combine with AND.
- Type `type:raw` to find every RAW file, whatever the camera, including NEFs that were converted to DNG.
- Search by file name, folder name, full folder path, tags and keywords, people/person tags, captions, alt text, file type or extension, and date metadata.
- Use case-insensitive token-aware matching for people, tags, and keywords, so `Andy` does not match `Randy`.
- Use normal filename and folder-name substring matching or opt into exact matching.
- Filter results by selecting folders, tags, or people. Two tags together show the photos that have both.
- Remove filters one at a time: search, ratings and flags, tags, and dates each have their own button above the thumbnails, and so does each part of a search such as `type:raw is:virtual`.
- Filter by minimum star rating and by flag (Picked, Rejected, Unflagged, or hide rejected) from the **Ratings & Flags** menu in the toolbar, and sort by rating. The sidebar's folder, album and tag counts follow the filter.
- Show only folders containing search matches, show the complete folder tree, or show the selected folder and its descendants.
- Keep empty folders, selected folders, newly created folders, and valid drag-and-drop targets available while searching.
- Search asynchronously on large libraries so filtering does not block the interface.
- Clear search cleanly and return to the complete library view.
- Search photo captions and alt text (with separate **Captions** and **Alt text** options in Search Options; alt text is off by default).

### Library preparation and caching

- List the saved library right away when PicCraft starts, and check for changes in the background.
- Show a prominent Library Preparation banner while scanning, caching, or importing metadata.
- Display queued work, images per second, estimated time remaining, and an updating progress indicator.
- Pause and resume background preparation manually; manual pause remains active until explicitly resumed.
- Optionally finish library preparation before browsing: an opt-in mode can keep the normal library view from opening until scanning, thumbnail generation, and metadata preparation finish, while still providing responsive progress, Pause/Resume, and Cancel Preparation controls.
- Configure a 2–5 second startup grace period so the interface can become responsive before low-priority background preparation begins.
- Prioritize visible thumbnails, the selected folder, and nearby photos before general background warming.
- Keep preparation work bounded and yield to user interaction.
- Store thumbnails, viewer previews, and the library index in a persistent, regenerable disk cache.
- Use separate thumbnail and preview sizes, memory limits, GPU texture eviction, and corrupt/unsupported-file handling.
- Open Cache Maintenance tools, including cache inspection, backup, and targeted refresh operations.
- View cache statistics, verify cache integrity, remove orphaned cache files safely, and explicitly rebuild the regenerable cache.
- Report cache and performance information through Performance Diagnostics.
- Practise on the built-in **Sample Gallery**: 46 original pictures drawn by PicCraft itself, in nested folders, with tags, star ratings, picks, rejects, captions and dates already set, plus untagged photos to organise and one photo stored sideways to rotate. From 0.1.0-beta.5 they are real files in a **PicCraft Sample Gallery** folder in your home folder, so you can delete, move and rename them like your own. **Tools → Sample Gallery** can show only the samples (for demonstrations), hide them, or reset them to how they started.
- Show photos from a range of dates with the **Dates** button.
- Compare photos side by side (as many as your screen has room for, up to twelve), zoom in on all of them together to look for differences, and rate, flag or delete from there. Press `C` to open it.
- Learn the basics from animated tutorials under **Help → Tutorials** ([also on the website](https://piccraft.dev/tutorials/)).
- Export copies into an `exports` folder (or a name of your own), at a chosen size, a size you type, or 100%.
- See when a view is narrowed: an amber **FILTERED** pill names the search, Ratings & Flags or tag filter and clears them all when clicked.
- List sidebar tags by popularity or A-Z, and click a photo's **Location** in the Inspector to show it in Finder / File Explorer.
- Keep the viewer-preview cache under a size limit (1 GB by default; **Tools → Cache Maintenance → Preview Cache Limit**). The least recently viewed previews are removed automatically while the app is idle; thumbnails are never deleted.

### Photo browsing and viewing

- Browse photos in a responsive thumbnail grid with filename captions and selection highlighting.
- Or show them as a list with name, tags, date, size and stars; click a column heading to sort, and again to reverse. While sorting by tags, each row lists its tags in the same order.
- Open one photo from Finder, File Explorer or a Linux file manager with **Open With**, or with `piccraft path/to/photo.jpg`, and add its folder to the Watch List if you like. Only one copy of PicCraft runs at a time.
- See every keyboard shortcut and mouse gesture under **Help → Keyboard Shortcuts...**.
- Sort by name, date, size, or rating in ascending or descending order.
- Select multiple photos with Ctrl-click (Cmd-click on macOS), Shift-click, and Ctrl/Cmd+A.
- Open a full-canvas Photo Viewer with Previous and Next navigation.
- Use Fit, 100%, zoom in, zoom out, mouse-wheel zoom, and click-drag panning.
- View, tag, edit and export HEIC photos from iPhones. The HEIC files are never changed, and exports are JPEGs.
- Show photos that carry a color profile, such as Display P3 from iPhones or Adobe RGB, in their real colors. Saved and exported copies keep the profile.
- View Snagit `.snagx` captures, with their annotations (view only). Snagit is a trademark of TechSmith Corporation; PicCraft isn't affiliated with TechSmith.
- Apply automatic orientation from supported EXIF, XMP, PNG, WebP, and TIFF metadata without modifying originals.
- Rate photos 1–5 stars and flag them Picked or Rejected from a bottom bar in the Photo Viewer, by clicking or with the keyboard (1–5 rate, 0 clear, P pick, X reject, U unflag). An Auto-advance checkbox moves to the next photo after each rating or flag. Ratings and flags are saved in the folder's `.piccraft.json` file and shown as badges on thumbnails, not in the photo files.
- Photo Info shows the camera make and model when the photo has EXIF camera data.
- See where a photo was taken on a map in the Inspector. It is off until you turn it on, because the map comes from OpenStreetMap.
- Press `Tab` to hide the sidebars and filmstrip and give the photo the whole window.
- Use Fit (F) and 1:1 (Z) keys in the viewer, in addition to the toolbar buttons.
- Use a virtualized bottom filmstrip with resizable thumbnail height, left/right navigation controls, and each photo's stars and flag.
- Show a progressive cached preview and explicitly inspect the original-resolution file when needed.
- Choose the viewer-preview long-edge resolution from the available presets: 1600, 2048, or 3072 pixels.
- Open files with the default operating-system application, reveal them in the file manager, copy their paths, or view native file properties.
- Rot L / Rot R rotations are remembered per photo in the folder's `.piccraft.json` and shown in the grid, viewer, and filmstrip. The file is turned only when you save an edit, and the original is kept.

### Tags, metadata, and people

- Add alt text of any length to a photo, in the Inspector or a larger pop-out window. It is also stored in `.piccraft.json`.
- Rename one photo, or a selection with a shared name and numbers, from the right-click menu, the **File** menu or `F2` (`Fn+F2` on a Mac). Tags, ratings, captions and albums stay with the photo, names already in use are refused, and the rename can be undone.
- Maintain PicCraft-managed tags non-destructively in a versioned `.piccraft.json` file in each folder.
- Add, remove, rename, and apply tags to one or many photos. With several photos selected, tags only some of them have show a count and a one-click **+All** button to apply the tag to the whole selection.
- Browse tags in the sidebar and filter the library by tag. After clicking a tag, type a letter or the start of a name to jump to it in the list.
- Use persistent tag vocabulary, preferred capitalization, usage counts, and autocomplete.
- **Recommended tags** in the Inspector suggest tags for the selected photos, learned only from your own tagging, on your computer. For a photo that already has tags, PicCraft suggests tags you often use together with them (for example *Landscape* for a photo tagged *Mountains*), ranked higher when they often go together in the current folder. For an untagged photo, it suggests the tags used most in that folder. Click a suggestion to add it to every selected photo, or its **x** to hide it. Hover over the **RECOMMENDED TAGS** heading for a short explanation. Suggestions start once at least two photos have tags.
- Read embedded XMP, IPTC, and EXIF keywords without changing the original files.
- Import supported Picasa people names from XMP face regions, standard person tags, and Picasa contact files.
- Search and filter imported people names alongside other tags.
- Display supported date-taken, camera make and model, and image-dimension metadata where available.
- Keep imported metadata read-only while allowing separate PicCraft-managed edits and hidden-tag choices.

### Interface and usability

- Use a desktop menu and toolbar with File, View, Folder, Tools, and Help actions.
- Resize, minimize, and restore sidebar sections for folders, tags, and the watch list.
- Resize the thumbnail grid and filmstrip with persisted viewing preferences.
- Dock or resize the Inspector/Photo Properties panel.
- Persist window position, size, maximized state, selected folder, expanded folders, view mode, sort order, and thumbnail sizing.
- Show clear empty states for empty folders, no-match folders, and folders that have not finished scanning.
- Provide tooltips for major view and navigation controls.

### Reliability, diagnostics, and development support

- Use versioned JSON for configuration, indexes, cache metadata, albums, and PicCraft-managed folder data.
- Write managed data separately from original photos and preserve unknown fields in `.piccraft.json` during migrations.
- Use crash-safe and debounced persistence for configuration and cache indexes.
- Provide a headless `--screenshot` check for automated visual verification.
- Include unit and regression tests for search boundaries, folder visibility, caching, pause/resume, metadata import, persistence, and large-library behavior.
- Record performance timings and diagnostic information for startup, searching, scanning, caching, and viewer loading.
- **Failed Files** under the Tools menu with per-file Retry, a live-updating list, the plain reason when it is known (such as an empty file), and an option to ignore images too large to process. The thumbnails show the reason too.
- **Check for Updates** (Help menu) plus a quiet check at launch that shows a green **Update available** button; it can be switched off and sends nothing about you or your photos.

## Preview releases

PicCraft preview builds are published as installers rather than portable packages. Release-specific download links, improvements, tester scenarios, known limitations, and email drafts are maintained in [`releases/`](releases/).

- **Windows:** per-user setup under `%LocalAppData%\Programs\PicCraft`, with the option to choose another location.
- **macOS (11 or later, Apple Silicon and Intel):** a universal `PicCraft-<version>-macos.dmg` disk image; drag PicCraft to Applications. The app is signed with a Developer ID and notarized by Apple, so it opens normally. An unsigned copy would need **Open Anyway** in System Settings → Privacy & Security ([steps above](#download-piccraft-free)).

PicCraft is developed with the help of AI coding agents, including Claude Code, Codex and Antigravity.

## Build and run

From the repository root:

```bash
cargo run --manifest-path app/Cargo.toml
```

For everyday use, run the optimized build. It starts and scans much faster than the default debug build, which is noticeably slow on large libraries:

```bash
cargo run --release --manifest-path app/Cargo.toml
```

To see what PicCraft is doing while it prepares the library (scan starts and finishes, which file changes trigger rescans, and banner changes), run the optimized build with tracing turned on. Messages are printed to the terminal:

```bash
PICCRAFT_TRACE=1 cargo run --release --manifest-path app/Cargo.toml
```

(On Windows PowerShell: `$env:PICCRAFT_TRACE=1; cargo run --release --manifest-path app/Cargo.toml`.)

Run the test suite with:

```bash
cargo test --manifest-path app/Cargo.toml
```

Building needs [Rust](https://rustup.rs/) 1.95 or newer, and Git.

Build an optimized executable with:

```bash
cargo build --release --manifest-path app/Cargo.toml
```

The resulting executable is `app\target\release\piccraft.exe` on Windows and `app/target/release/piccraft` on macOS and Linux.

For a faster, unoptimized development build, use:

```bash
cargo build --manifest-path app/Cargo.toml
```

The application also supports a headless screenshot check:

```bash
cargo run --manifest-path app/Cargo.toml -- --screenshot path/to/output.png
```

To open one photo, give its path: `piccraft path/to/photo.jpg`. Only one PicCraft runs at a time, so if it is already open (including an installed copy, when you are developing) the photo opens there. From an installed copy on a Mac, use `open -n -a PicCraft --args /full/path/photo.jpg`.

### Packaging the macOS disk image

On a Mac with the `aarch64-apple-darwin` and `x86_64-apple-darwin` Rust targets installed (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`), run:

```bash
scripts/package-macos.sh
```

This builds a universal `PicCraft.app`, signs it (ad-hoc, or with a Developer ID if `SIGN_IDENTITY` is set), and writes `releases/<version>-beta.<N>/PicCraft-<version>-macos.dmg` plus a SHA-256 file. See [`releases/README.md`](releases/README.md).

## Repository map

```text
AGENTS.md       Agent instructions and project conventions
DESIGN.md       Website design standard
CHANGELOG.md    User-visible and architectural history
DECISIONS.md    Lasting decisions and the reasons for them
SECURITY.md     Security policy and what PicCraft sends over the internet
PICASA_PARITY.md  Picasa 3.9 comparison and percent-capability scoreboard
prompts.md      Reverse-chronological program prompt log
releases/       Release notes, tester copy, Windows installer definition, macOS DMG
scripts/        Packaging utilities (package-macos.sh)
website/        Website source (Quarto)
docs/           Rendered website for GitHub Pages; do not edit by hand
app/            Rust desktop application
  src/          Application source
  tasks.md      PicCraft roadmap and cross-project notes
  ISSUES.md     Wording for GitHub issues that aren't posted yet
  app/tasks.md  Coding tasks, speed work and the feature roadmap
```

## Website

The one-page public website is built with Quarto from [`website/`](website/README.md) into `docs/`, ready for GitHub Pages, and follows the root [`DESIGN.md`](DESIGN.md) standard.

## Security and privacy

PicCraft has no telemetry and never sends your photos anywhere. By itself, it connects only to check for updates, and to show a map if you turn that on. [SECURITY.md](SECURITY.md) has the details, how to turn both off, and how to report a security problem.

## License

PicCraft is licensed under the [MIT License](LICENSE). The project is independent and does not include or depend on Google or Picasa source code or branding.

The Rust libraries and fonts PicCraft is built with keep their own licences, listed in [Third-party notices](THIRD-PARTY-NOTICES.txt). The installers include that file.
