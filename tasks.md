# PicCraft Project Tasks

This is the PicCraft-level roadmap. The separate `app/tasks.md` file is retained for Craft Anything implementation tracking inside the application area.

## Product positioning and public documentation

- [x] **Picasa comparison and percent-capability scoreboard (2026-12-17):** `PICASA_PARITY.md` in the repo root. Tracks 142 in-scope Picasa 3.9 desktop features against the current PicCraft beta (partial counts as half). Headline: about **48%** feature breadth, **80%** of everyday organizing must-haves, about **45%** ready to replace Picasa for a typical user (organizing plus people, light edits, slideshow) and about **68%** for an organizer-only user. Includes PicCraft-only features and a roadmap of what would move the numbers. Recalculate that file when a compared feature ships.

- [x] **Document PicCraft's differentiators and limitations**: Updated the root README to identify PicCraft as active-development alpha software, describe the transparent Library Preparation banner, search-aware folder-tree visibility, browsing-first large-library cache, read-only Picasa people import, and non-destructive organization workflows, and state current limitations including performance work, regenerable cache behavior, unsupported proprietary Picasa databases, incomplete editing/album/video/export features, and Windows-focused verification (superseded: macOS build now ships; see CHANGELOG).
- [x] **One-page Quarto website (2026-12-13):** source in `website/`, rendered to `docs/`, covering beta 5 with screenshots, features, install steps and plans. Keep its claims aligned with the README and `CHANGELOG.md` at each release (checklist in `website/README.md`).
- [x] GitHub Pages is on (`main`, `/docs`): https://peter.beens.ca/PicCraft/
- [x] Add the website address to the GitHub repository page. Done by the owner (2026-12-14).
- [ ] **Keep real albums out of `--screenshot` runs:** they load the real `albums.json`, so album names appear in captures, and the folder tree shows the temporary folder's full path, including the user name.
- [x] **Website: Revisions page and a page for each release (2026-12-14):** `website/revisions/`, covering betas 1 to 6, with annotated screenshots for beta 6. Every later release needs the same; the steps are in `website/README.md` and the rule is in `AGENTS.md`.
- [x] **Website: a page for each main feature (2026-12-14):** all 16 features on `website/features/index.qmd` have their own pages, and the home page's feature list is shortened to match. Live once `beta-7-mac` reaches `main`. The pages for search, people, the viewer and large libraries were checked against the code, not tried by hand in the app.
- [x] **Website: feature the one-file-per-folder design (2026-12-14):** on the home page, under "Your photos stay as they are". Keep it accurate: renaming or moving a photo *outside* PicCraft leaves its notes behind, and other programs don't read this file.
- [x] **Website: Install page (2026-12-14):** `website/install.qmd` covers Windows and Mac installing, updating (from PicCraft or the releases page) and removing.
- [ ] **Decide: should "Sort by Date" use the date a photo was taken? (found 2026-12-14; for the owner to think about; not new in beta 6)**
  - **What happens now:** sorting by Date uses the date on the *file* (when it was last modified), newest first. The date the camera recorded inside the photo isn't used. The Inspector shows that one as Date Taken.
  - **When it matters:** the two dates usually match for photos copied straight from a camera. They can differ after a photo is edited in another program, downloaded, sent by email or a messaging app, or scanned. Example: a 2015 photo cropped in another program today sorts as today's photo. Numbering photos with Rename by date follows the same order.
  - **Search is affected too:** `date:` looks at the file's date, plus the date taken only for photos already opened in the Inspector since PicCraft started. So `date:2015` can miss that photo, then find it after you click on it.
  - **Why it works this way:** the file's date comes free with the folder scan. The date taken is inside each photo, so PicCraft reads it only for the photo you select and doesn't save it.
  - **Options:** (1) leave it, and rename the choice to "File date" so it's clear; (2) make Date mean the date taken, falling back to the file's date when a photo has none; (3) offer both, "Date taken" and "File date".
  - **Suggestion:** option 3, with Date taken as the main one. It fixes search as well, and the planned date filters and timeline need it anyway.
  - **What options 2 and 3 involve:** read the date taken for every photo in the background and save it in `library-index.json`, which is a change to a saved file's format and needs the owner's OK. A large library would need one pass to fill in the dates, and the order could shift while that runs.
  - **To decide:** which option; what to do with photos that have no date taken, such as scans and screenshots (use the file's date, or group them at the end); and whether "Last edited" folder sorting stays on the file's date (suggested: yes).
  - **Afterwards:** update `website/features/subfolders.qmd` and `rename.qmd`, which describe the current behaviour. In the code: the two `SortField::Date` comparisons (`app.rs`, `search_engine.rs`) and `date_taken_for_photo` in `image_loader.rs`.
- [ ] **Small app wording and safety points (found 2026-12-14 while writing the feature pages):** the Check for Updates window says "Only runs when you ask", but PicCraft also checks when it starts unless that is turned off; and **Delete Tag from Library** has no confirmation or undo.
- [ ] **Photo Viewer toolbar overlap (found 2026-12-14, not new in beta 6):** with the Inspector open in a window about 1280 wide, the zoom controls cover the photo count and file name. Shorten the name, or move the controls, when there isn't room.
- [ ] **Website support page: "Why is my photo in Failed Files?"** Explain the common causes in plain language:
  - **Zero-byte (empty) files:** the name is still there but the file holds no picture data, for example after disk corruption or an interrupted copy. PicCraft lists these as "Empty file (0 bytes)" (from 0.1.0-beta.5), and Retry won't help; the fix is to restore the file from a backup. Suggest checking for a size of 0 bytes in File Explorer or Finder.
  - **Images too large to process:** the usual case is big TIFF scans. PicCraft skips images over about 120 megapixels, 32,768 pixels on a side, or 512 MB of memory once decoded. Make clear that 512 MB is not the file size: a compressed TIFF well under 512 MB on disk can still be too large, and 16-bit images reach the limit at fewer megapixels. Mention the **Ignore images that are too large to process** checkbox.
  - Say that PicCraft never changes or deletes the files in this list.

## Metadata interoperability

- [ ] **Roadmap for changing files (decided 2026-12-12):** PicCraft stays fully non-destructive until the owner is comfortable with how the beta behaves. Then, in order: (1) write tags, keywords and ratings into the photo files themselves (the XMP and rotation items below are part of this step); (2) photo editing, always saving the untouched original in a hidden folder beside the photo before the first change, similar to Picasa's `.picasaoriginals`. Do not describe PicCraft as "not an editor" in public docs; say it does not change files *at this stage*. The README section "Your photos are not changed" states this plan. Update 2026-12-13: writing into files may wait for version 0.2.

- [ ] **Write corrected tags into files (part of step 1 above; requested 2026-12-13):** when PicCraft saves tags into a photo, it must automatically write the cleaned-up tags, not the faulty originals.
  - Use the same clean-up as reading (`normalize_tag_text`): no invisible control characters, no extra spaces, and no tag repeated with different capitals.
  - Replace the faulty keyword everywhere the photo stores it (XMP `dc:subject`, IPTC keywords, Windows `XPKeywords`). Otherwise the old version comes back on the next read, here or in another program.
  - Test with a photo whose keywords end in a NUL, such as `B&W\0`: after saving, every location holds `B&W` once and the picture data is unchanged.
  - To decide: correct a photo only when it is being saved anyway (suggested), or also offer to correct all affected photos at once.

- [ ] **XMP sidecar interoperability (on hold since 2026-12-13, at the owner's request):** write a per-photo `.xmp` file alongside the existing `.piccraft.json` (which stays the master record) holding only shareable fields: keywords (`dc:subject`), rating (`xmp:Rating`), caption (`dc:description`). Plan: (1) read-only import when a folder opens, triggered by XMP date newer than last sync and confirmed by a stored content hash; (2) write XMP when a tag, rating, or caption changes, moving the `.xmp` with the photo; (3) merge into an existing XMP and never overwrite other apps' data (including Lightroom/Camera Raw `crs:` edit settings, which are preserved untouched); (4) merge keywords on conflict and ask only when rating/caption differ. Pick/Reject flags have no standard XMP field. Needs sample XMP files from the PC to confirm what Lightroom writes (face regions especially). **Reminder for when editing is built:** decide whether PicCraft edits stay in the JSON `edits` field only or are also mapped to XMP edit fields for Lightroom interoperability. JPEG XL support and conversion are deferred.

- [ ] **Develop the XMP sidecar support on the Windows PC (on hold; no target version):** the XMP plan above needs real sample `.xmp` files (especially Lightroom/Camera Raw output with face regions and `crs:` settings), which live on the PC. Do the design and build there, not in 0.1.0-beta.3.
- [ ] **More forgiving GIF reading (do on the Windows PC, target 0.1.0-beta.6; not done in beta 4 or 5):** a few old but valid GIFs (for example 20x20 single-frame images in old web material) are rejected with "Unexpected End of File" by the GIF reader even though other programs open them. The sample files were deleted on the Mac, so reproduce it on the PC with real files first (keep copies of any GIF PicCraft rejects that another program opens), then try a fallback decoder used only when the current one fails, so nothing that decodes today changes.
- [x] **View-only Snagit `.snagx` support (0.1.0-beta.6):** show `.snagx` captures in thumbnails and the viewer, with tags, ratings, flags and captions working as for other photos; never change the file. A `.snagx` is a zip archive: display `thumbnail.png` (despite its name, the full-size picture with annotations). **Never display the other PNG inside**: it is the original capture, without markup, so blurred content is readable there. Needs the `zip` crate. If `thumbnail.png` is missing, report the file under Failed Files rather than fall back. Test with a purpose-made sample containing nothing private. Out of scope: the older `.snag` format, `.snagproj`, editing annotations, and searching the captured text (`metadata.json` `OcrText` may include blurred text). Built 2026-12-13; tested by the owner on the Mac. Still to test on Windows.
- [ ] **Windows PC: test real `.snagx` files in 0.1.0-beta.6.** The `zip` crate added for Snagit needs Rust 1.89 or later; both computers have it (the PC is on 1.99.1), and the merged version builds and passes its tests there.
- [ ] **Idea: synchronize folder files between two copies of a folder (raised 2026-12-14; not decided).** A utility that merges the `.piccraft.json` files of matching folders, for people who edit on two computers or keep a backup copy.
  - Main obstacle: entries have no dates, so when two copies differ there is no way to tell a tag removed on one from a tag added on the other, or which rating is newer. Consider recording a changed date per photo, and removed tags, well before building this, since old edits can't be dated later. This is a storage format change, so it needs the owner's approval and must stay optional and readable by older versions.
  - Without dates, a first version could still combine tags from both sides, fill in what one side lacks, and ask when ratings, captions, alt text or rotation differ.
  - Show what would change before saving, keep a copy of both files, and never touch the photos. Match photos by file name, and check size or content so different photos with the same name are not mixed up.
  - To decide: inside PicCraft or a separate tool; folders only, or whole folder trees; and how to handle photos renamed or moved on one side.
- [ ] **Remember for XMP and file writing: Snagit captures can't hold their own tags.** PicCraft never writes into a `.snagx`, so its tags, ratings, flags and captions stay in the folder's `.piccraft.json`. When files get metadata written into them (possibly 0.2), `.snagx` must be left out; a per-image `.xmp` beside the capture is the only other way other programs could see them.
- [ ] **Write rotation into the file (later, when saving edits exists):** today a rotation made in the viewer (Rot L / Rot R) is saved only in the folder's `.piccraft.json` (`rotation`, quarter turns clockwise) and applied on top of the photo's own EXIF/Picasa orientation when drawing thumbnails, previews, and the viewer; originals and the cached thumbnail files are untouched. When PicCraft starts writing files, set the standard EXIF Orientation tag (and the matching XMP `tiff:Orientation`) so other programs agree, fold the saved rotation into it, then clear the JSON value, and regenerate the cached thumbnail and preview rotated instead of rotating at draw time. Decide first whether lossless JPEG rotation or tag-only is acceptable.

## Sample Gallery and learning

- [x] **Expanded built-in Sample Gallery (0.1.0-beta.4):** 37 code-drawn pictures in nested folders with preset tags, ratings, picks, rejects, captions and dates, plus **Reset Sample Gallery**. Demo videos for social media use only the Sample Gallery, so no private folders appear on screen.
- [x] **Sample Gallery as real files (0.1.0-beta.5):** samples live in `~/PicCraft Sample Gallery` and behave like any watched folder; **Tools → Sample Gallery** has Sample Gallery Only, Show and Reset.
- [ ] Test the real-file Sample Gallery by hand on Mac and Windows: delete, move, rename, reset, Sample Gallery Only, and upgrading from beta 4.
- [x] **Albums sidebar resize (beta 5):** the Albums list now keeps its dragged height even when the albums don't fill it, so Watch List no longer moves up. Confirmed by the owner.
- [ ] **Built-in tutorials under Help → How do I?** (prototype built 2026-12-15: Help → Tutorials → "Rate photos and use Auto advance", in `app/src/ui/tutorial.rs`; waiting on the owner's review before adding more or renaming the menu; it has a "Why rate your photos?" tips section. Reject and Pick tutorials added too. Next ideas: Compare Photos, Dates, tagging) (asked 2026-12-15): a **How do I?** submenu in Help with a list of tasks (tag many photos, compare two photos and delete the worse one, export, use the date range, and so on). Each could play a short animation that works on the Sample Gallery, for example the Compare folder's half-resolution and crooked-horizon pairs. Decide first: animations drawn in the app versus linking to the website tutorials and videos.
- [ ] **More tutorials under "Organizing your photos":** tagging; adding photos to albums; making subfolders and moving photos into them; captions and alt text; Compare Photos (choosing between near-copies). Later groups: **Finding your photos** (search, filters, dates) and **Sharing your photos** (export).
- [x] **Animated tutorials and their text on the website** (beta 7): `website/tutorials/`, made by `app/src/ui/tutorial_export.rs`.
- [ ] **Release 0.1.0-beta.7 (dated 2026-12-16):** Windows installer built on the PC (2026-12-16, size and checksum in the release notes); still to do: test on the Mac, push `main`, create the GitHub Release (see `releases/0.1.0-beta.7/RELEASE_NOTES.md`).
- [ ] **Annotated screenshots for the beta 7 revisions page** (dates, compare, export folder), and new versions of pictures that show old wording.
- [ ] **Retake the menu screenshot** (`website/assets/images/features/marks-menu.webp`): it still shows the old **Marks** button, as may the filter-counts picture.
- [ ] **Built-in tutorial using the Sample Gallery:** a guided tour (for example Help → Tutorial) that walks a new user through tagging with +All, rating and the Ratings & Flags filter, searching, rotating and resetting, using the Sample Gallery's known contents.
- [ ] **Downloadable supplemental sample gallery:** an optional set of real, free-licence photos (with a credits file) downloaded from the PicCraft repository on request, for features that drawn pictures can't show, such as face recognition, people, camera EXIF data, moving files and the Trash. Keep the built-in gallery small so the installer stays small.

## Preview release program

- [x] **Beta 7: link to the website from the About box** (**Help → About PicCraft**): https://peter.beens.ca/PicCraft/. Added 2026-12-14, with a **Licences** button beside it.
- [ ] **Beta 7: date range (designed 2026-12-14; panel approved 2026-12-15; scan built 2026-12-15, needs a real-library test).**
  - **Date used for each photo, first found wins:** ISO date in the file name (`2024-07-12`, `20240712`, or `1975-06` for a whole month; it must be a real date, so `IMG_2041` doesn't count); the date inside the photo; ISO date in the folder name; the file's modified date.
  - **Built:** the **Dates** panel and filtering; reading the date inside the photo (EXIF Date Taken, else XMP created date) into `library-index.json` as `taken` / `taken_scanned`; the one-time scan, run by the existing background metadata pass, with real progress, Pause/Resume and a finished notice; dates recorded as new thumbnails are made.
  - **Known difference from the design:** the date inside the photo is the existing Date Taken reading (EXIF Original, then Digitized, then the EXIF `DateTime` tag, then XMP), not XMP ahead of Digitized. They agree on nearly every photo.
  - **Still to do:**
    - Test on a real library (a large one, and an old cache from beta 6): the banner, Pause/Resume, and the panel's counts changing as dates arrive.
    - Photos with no cached thumbnail yet are dated by name, folder or modified date until their thumbnail is made; the panel says dates are still being read until then.
    - The Inspector should say where a photo's date came from.
    - Sort by Date and `date:` search should use the same date (settles the "Sort by Date" question above).
    - Photos added after startup are dated when their thumbnail is made; only the startup pass scans old entries.
- [ ] **Beta 7: website and release pages (drafted 2026-12-15, on this branch; merge to `main` at release).** Written but without screenshots: `website/features/dates.qmd`, `website/revisions/beta-7.qmd` and its row in `revisions/index.qmd`, the new export text in `features/export.qmd`, and the note in `features/filters.qmd`. Draft release notes: `releases/0.1.0-beta.7/RELEASE_NOTES.md`. Before release: take and annotate screenshots (date range panel, scan banner, export menu with **Export folder**, the `exports` folder, filtered folder tree) in `releases/0.1.0-beta.7/screenshots/` and add them to the pages; make a real Features card picture for **Date range** (it borrows the Filters one for now); replace the beta 6 picture on the Export page; set the release date, `_variables.yml`, the home page's **New in...**, file sizes, installers and checksums; copy the first-launch steps into the release notes.
- [ ] **Include subfolders checkbox missing after an export (reported 2026-12-15, not reproduced).** The owner saw the new `exports` subfolder in the sidebar but no checkbox for showing subfolders. In the code the checkbox shows whenever a folder is selected (`include_subfolders` is `None` only with no folder selected, such as All Photos or an album); need the exact view where it was missing.
- [ ] **Beta 7: start adding tutorials.** Step-by-step how-tos, beginning on the website; topics and where the app links to them are still to be decided.
- [x] **Beta 8: the version number in the title bar, and an update notice there too (asked 2026-12-16; decided: clicking the notice opens the release page on GitHub).** The title bar shows PicCraft's version number. When a newer release is available, the title bar says so as well (see `updates.rs` and **Help → Check for Updates**). Done 2026-12-17: the version shows left of the coffee button in the top row, and the green **Update available** button opens the release page (Help → Check for Updates still opens the instructions window).
- [x] **Beta 8: a Compare button when 2 to 5 photos are selected (asked 2026-12-16; decided).** The button goes in the title bar, so Compare Photos is one click away instead of only in the File menu and the right-click menu. The Compare window now holds two to five photos, always in one row (done 2026-12-16; beta 7 allowed six, in three rows of up to three). The **Compare N Photos** button is in the folder header above the thumbnails, beside Refresh and Open Viewer (done 2026-12-17). Still to do: the website pages, which still say "two to six" until beta 8 is released (`features/viewer.qmd`). The beta 7 video, its Short and the beta 7 post also say six.
- [ ] **Beta 8: three more tutorials (asked 2026-12-16; decided).** Beta 7 has four: add folders, rate, pick and reject (`website/tutorials/`). Add: (1) tagging, albums, subfolders and moving photos, (2) captions and alt text, (3) Compare photos and the Dates panel.
- [x] **Beta 8: an empty folder in the Sample Gallery (asked 2026-12-16; done 2026-12-17).** The empty folder is **Drop photos here**, to move photos into and to show the sidebar's **Targets** checkbox. **Reset Sample Gallery** brings it back empty. The old **Unsorted** folder is now **To Organize**.
- [ ] **Beta 8: export into the same folder as the photo (asked 2026-12-16; decided: number copies like Rename).** Beta 7 always saves copies in a subfolder (`exports`, or another name). Add a choice to save them beside the original instead. The size stays at the end of the name (`Beach_1200 px.jpg`, `Beach_full size.jpg`, so a 100% copy never matches the original's name), and nothing is ever written over. If that name is already taken, the copy is numbered the way Rename numbers photos (`001`, `002`) instead of the `(1)` used today. To decide: whether the first copy stays unnumbered and the second is `002`.

- [x] Create a root `releases/` area for tester-facing release pages, download links, change summaries, focused test scenarios, known limitations, checksums, and reusable email copy.
- [x] Document the initial Windows distribution policy: setup installer, not portable; default per-user location `%LocalAppData%\\Programs\\PicCraft`; installer must keep cache and library data outside the executable directory.
- [x] Publish a macOS universal DMG alongside the Windows build for `0.1.0-beta.1` (`scripts/package-macos.sh`, ad-hoc signed, not notarized).
- [x] Enroll in the Apple Developer Program, sign with a Developer ID, notarize and staple the macOS DMG so Gatekeeper opens it without the manual "Open Anyway" step; `notarytool` is automated in `scripts/package-macos.sh` (done for beta 7). The "Open Anyway" steps stay in the README and on the website's install page as a fallback for an unsigned DMG.
- [ ] Test on Windows before releasing beta 3: Move to Recycle Bin (batched PowerShell, background progress), Check for Updates, and the Search Options pop-up layout.
- [x] macOS DMG for `0.1.0-beta.3` built (`releases/0.1.0-beta.3/`), README download links and version updated.
- [x] Build the Windows setup installer for `0.1.0-beta.3` on the PC from `releases/0.1.0-beta.3/PicCraft-0.1.0-beta.3.iss` (built 2026-12-12; checksum in the release notes). Upload both installers to the GitHub Release `v0.1.0-beta.3`.
- [x] Build the Windows setup installer for `0.1.0-beta.4` (`releases/0.1.0-beta.4/`, built 2026-12-12 with no compiler warnings; checksum in the release notes).
- [x] `0.1.0-beta.4` published: the `v0.1.0-beta.4` tag is on GitHub.
- [x] `0.1.0-beta.5` published: the `v0.1.0-beta.5` tag is on GitHub.
- [x] `0.1.0-beta.6` locked on 2026-12-14: release notes, website pages and the Windows installer are done (`releases/0.1.0-beta.6/`). Only fixes for release-blocking problems go in now.
- [x] `0.1.0-beta.6`: macOS DMG built on the Mac (2026-12-14); size and checksum are in the release notes.
- [ ] `0.1.0-beta.6`: publish the GitHub Release `v0.1.0-beta.6` with both installers (the live website already links to them).
- [x] Build the Windows setup installer for `0.1.0-beta.2` (`PicCraft-0.1.0-beta.2-setup.exe`; release notes and tester email updated).
- [ ] Build the `0.1.0-beta.2` macOS DMG on a Mac, then create the GitHub pre-release `v0.1.0-beta.2` and upload both installers.
- [ ] Collect macOS tester feedback (Finder actions, folder-permission prompts, external drives, HiDPI/Retina rendering). Decision: keep the in-window menu bar on macOS rather than a native menu bar, so the Buy Me a Coffee button can stay in it.
- [ ] Choose the first preview version and publish its setup installer through a GitHub Release.
- [ ] Confirm installer signing, upgrade/uninstall behavior, architecture targets, and whether a machine-wide `Program Files` option is needed.

## Future cache codec investigation

- [ ] **Benchmark compact cache formats**: Compare the current JPEG cache with JPEG XL, WebP, and AVIF using representative PicCraft thumbnail and viewer-preview workloads. Measure encode time, decode time, total cache-generation time, browsing latency, CPU use, disk size, startup scanning, and backup/maintenance behavior before choosing a format.
- [ ] If the results justify a change, consider JPEG for small thumbnails and a more compact codec such as JPEG XL for larger previews. Keep the choice behind a versioned cache-codec setting, preserve read-only access to existing caches, and never modify original photos automatically.

## AlbumCraft comparative review — 2026-12-10

Reviewed [kbarni/AlbumCraft](https://github.com/kbarni/AlbumCraft/tree/main) source at commit `6c868fe` (MIT OR Apache-2.0). AlbumCraft is a useful reference implementation, not a drop-in dependency: it uses a newer `egui/eframe` stack, Rust edition 2024, a larger workspace, and integrations PicCraft does not yet need.

### Highest-value ideas to adapt

- [ ] **Warm-start catalogue cache:** study `crates/albumcraft-core/src/catalogue.rs` for restoring folders and unchanged file metadata immediately, then rescanning in the background. Compare it with PicCraft's existing `library-index.json` before adding another index.
- [ ] **Structured metadata service:** study AlbumCraft's `filemeta`, `exifinfo`, `xmp`, `xmp_sync`, `geo`, and `taken` modules for Date Taken, GPS, camera/lens data, ICC discovery, and robust XMP sidecars. Preserve PicCraft's read-only embedded-metadata policy until explicit export/sync is approved.
- [ ] **Pure non-destructive edit engine:** use the `albumcraft-edit` crate boundary as a model for edit recipes that are independent of UI, filesystem, and platform code, and can drive both previews and exports.
- [ ] **Shared UI/automation command boundary:** study `commands.rs`, `mcp.rs`, and authenticated localhost `control.rs` when PicCraft's opt-in AI-friendly mode becomes actionable. UI and automation should call the same domain services, with confirmation for destructive actions.
- [ ] **Bounded background jobs:** apply the progress, cancellation, and crash-safe persistence patterns used for AlbumCraft export, analysis, and editing to future PicCraft jobs.

### Roadmap candidates, not immediate imports

- [ ] **P1:** date-range filters and virtual albums (captions, ratings, and picked/rejected flags are done).
- [ ] **P2:** Date Taken timeline, GPS/location view, metadata-carrying export, slideshow, contact sheets/collages, and video thumbnails/playback.
- [ ] **Later:** non-destructive presets/effects, OCR/tag proposals, face analysis, and smart search. Keep models optional and outside the core browsing path.
- [ ] **Separate provider:** Immich synchronization is compelling but should wait until local albums, metadata, edits, and conflict-safe job persistence are stable.

### Compatibility decisions

- [x] Do not copy AlbumCraft source as part of this review. Evaluate shared `craft-libs` crates through PicCraft's existing `app/CRAFT_LIBS_AUDIT.md`; AlbumCraft itself already consumes several of those libraries.
- [x] Keep PicCraft's UI and versioned-JSON storage boundaries. No `egui` migration or cache replacement follows from this review alone.
- [ ] Compare AlbumCraft catalogue invalidation rules with `app/src/model.rs`, `scanner.rs`, `disk_cache.rs`, and `embedded_keywords.rs`; decide whether a catalogue layer reduces startup work without duplicating `library-index.json`.

## Immediate next step

- [ ] Finish the catalogue/metadata comparison and turn only the smallest justified improvement into an implementation task in `app/tasks.md`.
