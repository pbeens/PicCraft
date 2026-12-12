# PicCraft

PicCraft is a cross-platform Rust photo organizer and viewer for Windows and macOS (Linux builds from source) inspired by Google Picasa and the broader ArtCraft family of open-source creative tools.

## Download PicCraft (free)

PicCraft is a free beta for Windows and Mac. Current version: **0.1.0-beta.3**.

<!-- Release checklist: update both version numbers in these two links when publishing a new release. -->
- **Windows:** [Download the installer (PicCraft-0.1.0-beta.3-setup.exe, about 6 MB)](https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.3/PicCraft-0.1.0-beta.3-setup.exe)
- **Mac:** [Download the disk image (PicCraft-0.1.0-beta.3-macos.dmg, about 14 MB)](https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.3/PicCraft-0.1.0-beta.3-macos.dmg)

**Windows:** open the downloaded file to install. Windows may show a blue "Windows protected your PC" screen because the beta is not yet code-signed. That is expected: click **More info**, then **Run anyway** ([step-by-step pictures](#windows-smartscreen-warning)).

**Mac:** open the downloaded file and drag PicCraft into Applications. The first time you open it, macOS may say it cannot verify the app. Right-click PicCraft and choose **Open**, or go to System Settings > Privacy & Security and click **Open Anyway**.

PicCraft never changes your original photos. Older versions and release notes are on the [Releases page](https://github.com/pbeens/PicCraft/releases).

It is an independent project. PicCraft is not affiliated with, endorsed by, or associated with Google, Picasa, ArtCraft, or Craft Anything.

![PicCraft library view with the Inspector and non-destructive photo tags](shots/0.1.0-beta.2_screenshot.png)

*PicCraft library view showing the photo grid, Inspector panel, and sidecar-backed tags.*

## Project status and scope

PicCraft is an active-development beta, not a production-ready photo-management system. The current beta (0.1.0-beta.3) is intended for evaluation of the browsing, caching, search, folder-management, and metadata-import workflows. Users should keep their original photo library and backups because behavior, persistence formats, and performance policies may still change before a stable release.

### What makes PicCraft distinctive

- **Tag many photos in seconds with "+All":** Ctrl-click (Cmd-click on macOS) or Shift-click several photos, and the Inspector shows every tag in the selection. Tags that only some of the photos have appear with a count such as `Family (2/5)` and a **+All** button; one click applies that tag to every selected photo. Combined with the Recommended Tags beside it, similar photos can be tagged in a few clicks instead of one by one. Tags are stored non-destructively, so original files are never modified.
- **Transparent library preparation:** a prominent preparation banner reports scanning, thumbnail caching, metadata backfill, queued and in-flight work, rate, ETA, and pause/resume state instead of hiding background work.
- **Search-aware folder navigation:** the folder tree can show only folders containing matches, the complete folder tree, or the selected folder and its descendants. Empty folders and valid drag targets remain available during search.
- **Large-library, browsing-first design:** thumbnails and viewer previews are generated through a persistent, prioritized cache so visible photos receive priority while background preparation yields to interaction.
- **Read-only Picasa people import:** PicCraft can import supported Picasa/XMP people metadata without modifying original photos or Picasa files.
- **Non-destructive organization:** PicCraft-managed tags and metadata are stored separately from original files, with explicit folder operations, conflict handling, cache maintenance, and move recovery.

### Current limitations

- The application is still beta software and large-library responsiveness is actively being profiled and improved.
- The cache is regenerable and should not be treated as the only copy of library metadata; use the cache backup command and maintain normal photo backups.
- Proprietary Picasa database/cache formats are not imported. Picasa `.picasa.ini`, `contacts.xml`, and supported embedded metadata are handled instead.
- Photo editing, virtual albums, timeline/GPS views, video support, slideshow/export workflows, and advanced face analysis are incomplete or planned. Star ratings, Picked/Rejected flags, and searchable captions are available.
- PicCraft runs on Windows and macOS. Windows has had the most hands-on testing; the macOS build is new and has had far less. Linux builds from source but is not yet packaged or verified.

### Windows SmartScreen warning

Because early beta executables are not yet signed with a commercial Windows code-signing certificate, Windows Defender SmartScreen may display **“Windows protected your PC”** when the PicCraft setup installer is run. This warning means Windows cannot yet verify the publisher; it does not by itself indicate that PicCraft contains malware.

Only proceed when the executable came from the official [PicCraft GitHub repository](https://github.com/pbeens/PicCraft) or a release link supplied by the project. In the SmartScreen dialog, select **More info**, verify that the application is the PicCraft setup file from the expected release (for example, `PicCraft-0.1.0-beta.3-setup.exe`), and then select **Run anyway**. Select **Don’t run** if the file came from an unexpected source or its name does not match the release information.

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
- Eventually provide a public project website and downloads.

## Current implementation

The current build includes folder watching, hierarchical/flat/simplified folder views, library browsing, photo viewing, persistent thumbnail and preview caching, cache prioritization for the selected folder, search options and folder-tree visibility modes, Picasa people metadata import, cache maintenance, and cross-platform path handling. See [`CHANGELOG.md`](CHANGELOG.md) and [`app/tasks.md`](app/tasks.md) for implementation history and the active roadmap.

## Feature list

The following is the current feature inventory. Items described as planned or incomplete are intentionally listed separately in [Current limitations](#current-limitations).

### Library and folder management

- Add one or many watched folders through a native folder picker or path entry.
- Choose continuous filesystem watching or one-time scanning for watched folders.
- Remove folders from PicCraft without deleting anything from disk.
- Right-click a subfolder and choose **Exclude from Watch List** to skip it (for example, a folder of corrupted pictures) while keeping the rest of its watched parent; restore it later in Folder Manager.
- Browse folders in hierarchical Tree, Flat Folder, or Simplified Tree views.
- Group watched folders under shared parent paths without duplicating the hierarchy.
- Expand and collapse folders, with persisted selection and expansion state.
- Display folder photo counts, matching-versus-total counts, empty-folder labels, and newly created-folder indicators.
- Create and rename folders and subfolders from the application.
- Drag photos into folders or subfolders, including undo and conflict handling.
- Collapse or expand all subfolders at once, refresh the library, and refresh thumbnails without deleting original photos.
- Sort library results by name, date, size, or rating in either direction, and undo the most recent photo move.
- Skip the insides of macOS `.app` bundles when scanning (a Folder Manager checkbox can scan inside them).
- Sort the sidebar folders by name, size, number of images, or last edited (Folder → Sort Folders By).
- Double-click the thumbnail size slider to size thumbnails so every photo in the view fits without scrolling. Ctrl/Cmd+A selects all and Ctrl/Cmd+D deselects. Delete (Windows) or Cmd+Backspace (Mac) moves the selected photos, or the photo open in the viewer, to the Trash / Recycle Bin after a confirmation.
- Rate and flag one or many photos straight from the thumbnail grid with the keyboard (`1`–`5`, `0`, `P`, `X`, `U`) or the right-click **Rate / Flag** menu.
- Add a caption to any photo from the Inspector; the Photo Viewer displays it. Captions are stored in the folder sidecar, not in the image file.
- Optionally move dragged photos without a confirmation prompt (Tools menu); tags, ratings, flags, and captions move with them.
- Open folders in the operating system file manager or terminal, copy paths, rescan, refresh targeted thumbnails, and view native folder properties.
- Right-click photos to **Exclude from PicCraft** (hidden, files untouched, restorable in Folder Manager) or **Move to Trash / Recycle Bin** (asks first and is recoverable).

### Albums (coming in 0.1.0-beta.4)

- Group photos from any folder into named albums without moving or copying files. Add photos by right-clicking and choosing **Add to Album**, or drag them onto an album in the sidebar. Albums are saved in `albums.json` in PicCraft's settings folder.

### Search and filtering

![The Search Options pop-up with field checkboxes and the power search prefixes](shots/search_box.png)

*The Search Options pop-up: choose which fields plain words search, or type a prefix such as `tag:` or `caption:` to search one field.*

- Power users can limit a term to one field with `file:`, `folder:`, `path:`, `tag:`, `people:`, `caption:`, `type:` or `date:` (for example `tag:waterfall type:jpg caption:"golden gate"`). Terms combine with AND.
- Search by file name, folder name, full folder path, tags and keywords, people/person tags, file type or extension, and date metadata.
- Use case-insensitive token-aware matching for people, tags, and keywords, so `Andy` does not match `Randy`.
- Use normal filename and folder-name substring matching or opt into exact matching.
- Filter results by selecting folders, tags, or people.
- Filter by minimum star rating and by flag (Picked, Rejected, Unflagged, or hide rejected) from the **Marks** menu in the toolbar, and sort by rating.
- Show only folders containing search matches, show the complete folder tree, or show the selected folder and its descendants.
- Keep empty folders, selected folders, newly created folders, and valid drag-and-drop targets available while searching.
- Search asynchronously on large libraries so filtering does not block the interface.
- Clear search cleanly and return to the complete library view.
- Search photo captions (new **Captions** option in the search options).

### Library preparation and caching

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
- Toggle the built-in sample gallery for evaluation and demonstrations.
- Keep the viewer-preview cache under a size limit (1 GB by default; **Tools → Cache Maintenance → Preview Cache Limit**). The least recently viewed previews are removed automatically while the app is idle; thumbnails are never deleted.

### Photo browsing and viewing

- Browse photos in a responsive thumbnail grid with filename captions and selection highlighting.
- Sort by name, date, size, or rating in ascending or descending order.
- Select multiple photos with Ctrl-click (Cmd-click on macOS), Shift-click, and Ctrl/Cmd+A.
- Open a full-canvas Photo Viewer with Previous and Next navigation.
- Use Fit, 100%, zoom in, zoom out, mouse-wheel zoom, and click-drag panning.
- Apply automatic orientation from supported EXIF, XMP, PNG, WebP, and TIFF metadata without modifying originals.
- Rate photos 1–5 stars and mark them Picked or Rejected from a bottom bar in the Photo Viewer, by clicking or with the keyboard (1–5 rate, 0 clear, P pick, X reject, U unflag). An Auto-advance checkbox moves to the next photo after each mark. Ratings and flags are saved in the `.piccraft.json` sidecar and shown as badges on thumbnails; original files are never modified.
- Photo Info shows the camera make and model when the photo has EXIF camera data.
- Use Fit (F) and 1:1 (Z) keys in the viewer, in addition to the toolbar buttons.
- Use a virtualized bottom filmstrip with resizable thumbnail height and left/right navigation controls.
- Show a progressive cached preview and explicitly inspect the original-resolution file when needed.
- Choose the viewer-preview long-edge resolution from the available presets: 1600, 2048, or 3072 pixels.
- Open files with the default operating-system application, reveal them in the file manager, copy their paths, or view native file properties.
- Rot L / Rot R rotations are remembered per photo in the folder's `.piccraft.json` and shown in the grid, viewer, and filmstrip; originals are never changed.

### Tags, metadata, and people

- Maintain PicCraft-managed tags non-destructively in versioned JSON sidecars.
- Add, remove, rename, and apply tags to one or many photos. With several photos selected, tags only some of them have show a count and a one-click **+All** button to apply the tag to the whole selection.
- Browse tags in the sidebar and filter the library by tag.
- Use persistent tag vocabulary, preferred capitalization, usage counts, autocomplete, and weighted tag recommendations.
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
- Write managed data separately from original photos and preserve unknown sidecar fields during migrations.
- Use crash-safe and debounced persistence for configuration and cache indexes.
- Provide a headless `--screenshot` check for automated visual verification.
- Include unit and regression tests for search boundaries, folder visibility, caching, pause/resume, metadata import, persistence, and large-library behavior.
- Record performance timings and diagnostic information for startup, searching, scanning, caching, and viewer loading.
- **Failed Files** under the Tools menu with per-file Retry, a live-updating list, and an option to ignore images too large to process.
- **Check for Updates** (Help menu) plus a quiet check at launch that shows a green **Update available** button; it can be switched off and sends nothing about you or your photos.

## Preview releases

PicCraft preview builds are published as installers rather than portable packages. Release-specific download links, improvements, tester scenarios, known limitations, and email drafts are maintained in [`releases/`](releases/).

- **Windows:** per-user setup under `%LocalAppData%\Programs\PicCraft`, with the option to choose another location.
- **macOS (11 or later, Apple Silicon and Intel):** a universal `PicCraft-<version>-macos.dmg` disk image; drag PicCraft to Applications. Builds are not yet Apple-notarized, so the first launch needs right-click → **Open** (or **Open Anyway** in System Settings → Privacy & Security). See the release notes for details.

The first development phase is being carried out with Craft Anything and its selected Antigravity agent. Development may continue with other agents or environments, including Codex, Claude Code, or Antigravity.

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

### Packaging the macOS disk image

On a Mac with the `aarch64-apple-darwin` and `x86_64-apple-darwin` Rust targets installed (`rustup target add aarch64-apple-darwin x86_64-apple-darwin`), run:

```bash
scripts/package-macos.sh
```

This builds a universal `PicCraft.app`, signs it (ad-hoc, or with a Developer ID if `SIGN_IDENTITY` is set), and writes `releases/<version>/PicCraft-<version>-macos.dmg` plus a SHA-256 file. See [`releases/README.md`](releases/README.md).

## Repository map

```text
AGENTS.md       Agent instructions and project conventions
DESIGN.md       Website design standard for the future public site
CHANGELOG.md    User-visible and architectural history
prompts.md      Reverse-chronological program prompt log
releases/       Release notes, tester copy, Windows installer definition, macOS DMG
scripts/        Packaging utilities (package-macos.sh)
app/            Rust desktop application
  src/          Application source
  tasks.md      PicCraft roadmap and cross-project notes
  app/tasks.md  Craft Anything application implementation tracking
```

## Future website

The future public website will use Quarto and be hosted on GitHub Pages. It will follow the root [`DESIGN.md`](DESIGN.md) standard. Website creation and generated output are intentionally deferred until the desktop application is ready for that phase.

## License

PicCraft is licensed under the [MIT License](LICENSE). The project is independent and does not include or depend on Google or Picasa source code or branding.
