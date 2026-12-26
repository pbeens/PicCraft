# PicCraft Project Tasks

This is PicCraft's main task list: releases, decisions, planned features, documentation and testing. Coding tasks, speed work and the numbered feature roadmap (P1 to P3) are in [app/tasks.md](app/tasks.md). Each open task is in one list only.

Both lists have two parts, **Outstanding** and **Finished**. Move a task to **Finished** when it is built. If the owner still has to try it, also list it under **To test**.

Last reviewed: 2026-12-26.

---

# Outstanding

## 1. Release Beta 11

- [ ] **Publish Beta 11 (owner):** build and notarize the Mac DMG; try the Windows installer over Beta 10; set the release date in `website/_variables.yml`, `CHANGELOG.md` and `RELEASE_NOTES.md`, then run `quarto render`; create the GitHub Release `v0.11.0`; merge to `main`. The website's download links work only once the release exists.

## 2. Finish and release Beta 12

- [ ] **Library header overlap (found 2026-12-26).** In a narrow window with the Inspector open and several photos selected, **Include subfolders** and **Group by folder** cover the folder or album title.
- [ ] **Memory while editing.** PicCraft was seen using about 2 GB with the Edit panel in use (2026-12-25). Find out how much of it is the full-size view and Denoise RAW, and free what can be freed.
- [ ] **Publish Beta 12**, after the tests below:
  - Annotate the pictures in `releases/0.12.0-beta.12/screenshots/`, write the release notes, and update the website. Leave the website alone until Beta 11 is out.
  - Website pages to cover: the Edit panel and saving, frames, Photo Tray, collage, web page, map, flags in smart album rules (`features/albums.qmd`), and new pictures where the caption boxes still show under Photo Info.
  - Update `PICASA_PARITY.md` and `website/picasa.qmd`, and recalculate the percentages. The Photo Tray, collage, web page, map and editing are still listed as missing. Edits can now be saved, so count them fully where they match.
  - **Stress that editing a RAW doesn't edit the RAW file (owner, 2026-12-26).** Only PicCraft's thumbnail and its own full-size picture show the edits. For a copy, people need **Also save an edited JPEG** or **Export Edited Photo**. Say so in the release notes, on the website's RAW and editing pages, and in any editing tutorial. The README, changelog and the Save button's hint already do.

- [ ] **Refresh what was already read from DNGs with their details at the end (found 2026-12-26).** The Inspector and frames are right at once. Keywords, stars, captions, saved camera details and **Camera** thumbnails read before the fix stay as they were until the file changes. Decide how to reread them without a full-library scan, such as folder by folder as they are opened.

### To test: Beta 12 (owner)

Everything here is built and passes the automated tests.

- [ ] **Saving edits:** delete an edited photo to the real Recycle Bin, time a full-size save, and try copies of your own photos.
- [ ] **Edit panel:** the latest changes to Exposure, Highlights, Noise & Texture, frames and print sizes, and starting a RAW from Camera Look or Plain RAW.
- [ ] **Denoise RAW** on real noisy photos. It has been tested only on made-up noise.
- [ ] **Photo Tray, collage, web page and map.**
- [ ] **Review RAW/JPEG Pairs** with only some pairs selected.
- [ ] **Smart album rules with flags,** and the highlight in **Ratings & Flags**.
- [ ] **Caption & Alt Text section,** and sections that open at the height of their contents.
- [ ] **All of Beta 12 on the Mac.**

## 3. Decisions for the owner

- [ ] **Reconsider how PicCraft treats RAW files (owner, 2026-12-26; talk it through with the owner before building anything).** One idea is to convert RAWs such as NEF to DNG. A DNG can hold its edits inside the file as XMP and leave the sensor data alone, so they stay reversible. To settle: whether to convert at all, and whether to keep the camera's own file; what a conversion loses, such as maker notes and other programs' support; whether to write XMP into DNGs, which changes the file; and that other programs would not understand PicCraft's own settings unless they are translated to Adobe's.
- [ ] **Decide: should "Sort by Date" use the date a photo was taken? (found 2026-12-14; for the owner to think about; not new in beta 6)**
  - **What happens now:** sorting by Date uses the date on the *file* (when it was last modified), newest first. The date the camera recorded inside the photo isn't used. The Inspector shows that one as Date Taken.
  - **When it matters:** the two dates usually match for photos copied straight from a camera. They can differ after a photo is edited in another program, downloaded, sent by email or a messaging app, or scanned. Example: a 2015 photo cropped in another program today sorts as today's photo. Numbering photos with Rename by date follows the same order.
  - **Search is affected too:** `date:` looks at the file's date, plus the date taken only for photos already opened in the Inspector since PicCraft started. So `date:2015` can miss that photo, then find it after you click on it.
  - **Why it works this way:** the file's date comes free with the folder scan. Since Beta 7 the date taken is also saved in `library-index.json`, but only the **Dates** panel uses it.
  - **Options:** (1) leave it, and rename the choice to "File date" so it's clear; (2) make Date mean the date taken, falling back to the file's date when a photo has none; (3) offer both, "Date taken" and "File date".
  - **Suggestion:** option 3, with Date taken as the main one. It fixes search as well, and the planned timeline needs it anyway.
  - **What options 2 and 3 involve:** use the saved dates for sorting and for `date:` search, with the same rules as the **Dates** panel. The format doesn't change. The order could still shift while the one-time date scan runs.
  - **To decide:** which option; what to do with photos that have no date taken, such as scans and screenshots (use the file's date, or group them at the end); and whether "Last edited" folder sorting stays on the file's date (suggested: yes).
  - **Afterwards:** update `website/features/subfolders.qmd` and `rename.qmd`, which describe the current behaviour. In the code: the two `SortField::Date` comparisons (`app.rs`, `search_engine.rs`) and `date_taken_for_photo` in `image_loader.rs`.
- [ ] Evaluate named Libraries as optional views over one shared index. Keep tags global, support All Libraries search and open a result in its home library. Measure large-library performance before considering separate storage.
- [ ] **Map source, if PicCraft gets many users.** The map squares come from OpenStreetMap's public server, which gives no guarantee of service.
- [ ] **Extra photo details:** say whether altitude, exposure compensation or the date's time zone are wanted in the Inspector.
- [ ] **Choose how to distribute PicCraft on Windows (raised 2026-12-20).** Read Microsoft's comparison: <https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/choose-distribution-path>. Decide this together with signing, above. The choices that fit PicCraft, from that page:
  - **Microsoft Store, as an MSIX package** (Microsoft's recommendation): Microsoft signs it at no cost and the Store delivers updates. Needs a developer account and Store certification.
  - **Microsoft Store, with our own setup program:** we must sign the setup program and the app with a trusted certificate, host the download, and handle updates ourselves.
  - **Our own download, signed:** Azure Artifact Signing is about $10 a month; a traditional certificate is about $150 to $300 a year. SmartScreen may still warn until the certificate builds a reputation.
  - **To check for MSIX:** whether the settings and cache folders, **Open with**, the Tools menu option for it, and **Check for Updates** work in a packaged app, and how people move from the current setup program without losing their settings.
- [ ] **Learn how to sign the Windows installer (raised 2026-12-17).** Only the Mac DMG is signed and notarized so far; the Windows setup is not code-signed, so SmartScreen warns on first run. Research options (a code-signing certificate, or a signing service), cost and the Inno Setup steps; then update the install pages, README and release notes, which now say Windows is unsigned.

## 4. Editing

- [ ] **RAW starting profiles (owner, 2026-12-25).** Like Lightroom's Adobe Color: a starting contrast curve and color for RAWs made from sensor data, with a few to choose from, such as Standard, Vivid, Portrait, Neutral and Black & White. Look first at the profiles in `craft-develop`. Then improve Auto Enhance, so that it also sets brightness and midtones. Unlike Camera Look, a profile works at the RAW's full size.
- [ ] **Noise & Texture: an Auto button (idea).** Set the balance from the noise measured in the photo.
- [ ] **Better red-eye and retouch.** Both are still basic.
- [ ] **Edit RAW files from their sensor data (later).** Exposure and Temperature work on the finished 8-bit picture now, so they can't bring back highlights the RAW still holds, and Temperature is relative rather than in Kelvin.
- [ ] **Denoise RAW with a trained model (later).** LightCraft can also run a neural network (RawNIND, CC BY 4.0) that is downloaded separately. It needs much larger libraries, so it needs the owner's approval. Denoise RAW could also be faster on a graphics card.
- [ ] **Choose the file format when exporting an edited RAW (owner, 2026-12-24; later).** It is always JPEG now.
- [ ] **Apply a frame or saved effects to several photos at once (idea).**
- [ ] **Signed photos (C2PA):** a signed photo keeps a valid signature in its saved original. Decide whether the edited copy drops the old signed record or is signed again.
- [ ] **Write rotation into the file (later):** today a rotation made in the viewer (Rot L / Rot R) is saved only in the folder's `.piccraft.json` (`rotation`, quarter turns clockwise) and applied on top of the photo's own EXIF/Picasa orientation when drawing thumbnails, previews, and the viewer; originals and the cached thumbnail files are untouched. When PicCraft starts writing files, set the standard EXIF Orientation tag (and the matching XMP `tiff:Orientation`) so other programs agree, fold the saved rotation into it, then clear the JSON value, and regenerate the cached thumbnail and preview rotated instead of rotating at draw time. Decide first whether lossless JPEG rotation or tag-only is acceptable.

## 5. RAW files

- [ ] **Test more RAW types with real files.** Only NEF, NRW and DNG have been tried in PicCraft. Check camera details and dates from CR3 and RAF in particular.
- [ ] **Remove Kodak KDC and DCR** from `RAW_EXTENSIONS`: `craft-raw` can't read them, so they are never listed.
- [ ] **RAW types that could be added after testing samples:** Leica RWL, older Panasonic/Leica RAW, Sony SR2 and SRF. Sigma X3F, Phase One IIQ and GoPro GPR can't be read.
- [ ] **HEIC photos.** `craft-heif`, in the same repository as `craft-raw`, is the candidate. The owner had 461 HEIC files when this was checked. A new library needs approval.
- [ ] **Lightroom and Camera Raw settings in RAW files (`crs:`):** read them, and apply them where PicCraft can. Until then, say clearly that they aren't applied, and never discard or overwrite them.
- [ ] **Keep the place in the grid when RAWs are added or paired:** the top-left thumbnail on screen stays put. If the selected photo is pushed off the screen, move its row to the top. Check what happens today with mixed folders and different thumbnail sizes.
- [ ] **Review RAW/JPEG Pairs, possible extras:** an exposure slider on the RAW side, and remembering the pairs chosen to keep.

## 6. Tags, captions and sidecar files

The owner's plan (2026-12-12): write tags, keywords, captions and ratings into photo files only once comfortable with it. `.piccraft.json` is always written and stays the master record; writing XMP is an optional extra (2026-12-21). Reading `.xmp` files is done. Editing, planned as the second step, was built first.

- [ ] **Write keywords, stars and captions to `.xmp` files or into photos and exported copies.**
  - Write only shareable fields: keywords (`dc:subject`), rating (`xmp:Rating`; -1 means rejected) and caption (`dc:description`). Merge into an existing XMP and never overwrite other programs' data, including Lightroom's `crs:` edit settings.
  - `craft-metadata` has `merge_xmp`. First look at `craft-atomic` commit `a8bf760d` (per-file lock from the check through the rename).
  - Alt text goes in `Iptc4xmpCore:AltTextAccessibility`; read it too from photos that have it.
  - Keep a RAW's and its JPEG's metadata apart, because they can differ: for example, a film recipe keyword on the JPEG only.
  - Never write into a `.snagx`. An `.xmp` beside it is the only way other programs could see its tags.
  - To decide: whether PicCraft's edits stay in its own format only, or are also translated for Lightroom.
- [ ] **Write corrected tags into files (part of the task above; requested 2026-12-13):** when PicCraft saves tags into a photo, it must automatically write the cleaned-up tags, not the faulty originals.
  - Use the same clean-up as reading (`normalize_tag_text`): no invisible control characters, no extra spaces, and no tag repeated with different capitals.
  - Replace the faulty keyword everywhere the photo stores it (XMP `dc:subject`, IPTC keywords, Windows `XPKeywords`). Otherwise the old version comes back on the next read, here or in another program.
  - Test with a photo whose keywords end in a NUL, such as `B&W\0`: after saving, every location holds `B&W` once and the picture data is unchanged.
  - To decide: correct a photo only when it is being saved anyway (suggested), or also offer to correct all affected photos at once.
- **Lightroom Classic test (2026-12-21, Zf, GR IV and Pixel RAW+JPEG):** keywords go inside JPEGs (XMP and IPTC) and into `photo.xmp` for NEF. A Pixel Ultra HDR JPEG (gain map, Extended XMP) got a `photo.xmp` with `SidecarForExtension=JPG` and was left unchanged. The likely reason is that it carries signed Content Credentials (C2PA), which the other JPEGs lack; writing into such a file would break the signature, so PicCraft should use a sidecar for it too. Files have an `xmpDM:pick` field. In a second round, tags and ratings reached the files without **Save Metadata**, but a Pick flag did not until **Save Metadata** was used, which wrote `xmpDM:pick=1` and `xmpDM:good=true` to the flagged JPEG only. Reject not yet tested. Update DNG Preview put black and white into the DNG's 1024 px preview; a 720 px one stayed in colour. Pixel names its pair `RAW-01.jpg` and `RAW-02.ORIGINAL.dng`, so names don't match. Writing into JPEGs must keep gain maps intact.
- [ ] **Date and location from `.xmp` files.** Only keywords, stars, flags and captions are read now.
- [ ] **Captions, known gap:** a file changed by another program gets its caption taken again even if only something else changed, which can replace a caption edited in PicCraft.
- [ ] **Check the shown subfolders (proposed 2026-12-21):** today only the folder's own photos are reread when it is opened. Proposed: photos on screen first, then the rest of what is shown in the background, stopping when another folder is chosen. The owner has over 18,000 photos under one top folder.
- [ ] **One-time pass for upgraders (proposed 2026-12-21; the owner is undecided and prefers checking folders as they are opened):** read sidecar keywords, stars, flags and captions for photos not yet checked, through the existing background pass with its banner and Pause. Measured on 1,500 random photos of 248,718 in `D:\Pictures`: 47 ms a photo on a first read (about 3 hours for the library), 2 ms once cached by the system. Before building: save `file-metadata.json` only now and then (today it is rewritten each time the check queue empties; about 25 MB for the whole library), show one combined question for many differing captions, and see whether the file can be read once instead of three times.
- [ ] **Back up the `.piccraft.json` files.**
- [ ] **Idea: synchronize folder files between two copies of a folder (raised 2026-12-14; not decided).** A utility that merges the `.piccraft.json` files of matching folders, for people who edit on two computers or keep a backup copy.
  - Main obstacle: entries have no dates, so when two copies differ there is no way to tell a tag removed on one from a tag added on the other, or which rating is newer. Consider recording a changed date per photo, and removed tags, well before building this, since old edits can't be dated later. This is a storage format change, so it needs the owner's approval and must stay optional and readable by older versions.
  - Without dates, a first version could still combine tags from both sides, fill in what one side lacks, and ask when ratings, captions, alt text or rotation differ.
  - Show what would change before saving, keep a copy of both files, and never touch the photos. Match photos by file name, and check size or content so different photos with the same name are not mixed up.
  - To decide: inside PicCraft or a separate tool; folders only, or whole folder trees; and how to handle photos renamed or moved on one side.
- [ ] **Add a location to photos that have none (suggested by a user, 2026-12-24; no target version):** for photos without GPS in their EXIF.
  - **By name (the user's idea):** type a place, such as "Niagara Falls, Ontario", and choose from the matches.
  - **On a map (owner's addition):** open a map, search or zoom, and click the exact spot. Typing a place could move the map there first.
  - Should work on several selected photos at once, and be easy to change or remove.
  - **To decide:** where to save it (a new `.piccraft.json` field needs approval; writing GPS into photos waits for file writing); which place search and map to use, their usage limits and cost, and how to tell people what is sent online; whether a place name alone, with no exact position, is allowed; and how a location added by hand is marked apart from the camera's.
  - Related: the address lookup below, the map view (Picasa's Places) and geotagging from GPX track logs.
- [ ] **Look up a photo's address from its GPS position (owner, 2026-12-21; no target version):** on request, for example a right-click command, and save the result with the photo. OpenStreetMap's Nominatim can do this free, but its usage policy allows about one request a second and no bulk lookups, so it suits one photo or a small selection. The position leaves the computer only when asked for. Save to `.piccraft.json` (a new field; needs approval) and, when writing is on, the XMP location fields (`Iptc4xmpCore:Location`, `photoshop:City`, `State`, `Country`). Check the current policy and alternatives before building.

## 7. Library, search and albums

- [ ] **Smart albums: remove copies that no longer match.** The setting was saved but did nothing, so its checkbox is hidden. When photos stop matching, remove PicCraft's own copies only after a clear confirmation, one by one or as a group. Leave other files in the folder alone.
- [ ] **`rating:` and `flag:` in the search box (idea).** They work only in smart album rules.
- [ ] **Search by camera details:** prefixes such as `camera:`, `lens:`, `iso:` and `has:gps`, and possibly sidebar filters. The details are already saved. Agree on the prefixes with the owner.
- [ ] **Delete Tag from Library** has no confirmation or undo (found 2026-12-14).
- [ ] **Paste photos (owner, 2026-12-21):** there is Copy Photo but no Paste. To decide: pasting a copied file into a folder, with its tags and `.xmp`, and whether to also paste a picture from the clipboard as a new file.
- [ ] **Idea: keep a log of photo moves,** so a move that seems to have vanished can be traced (2026-12-19).
- [ ] **Inspector: say where a photo's date came from** (file name, inside the photo, folder name or the file's date).
- [ ] **Include subfolders checkbox missing after an export (reported 2026-12-15, not reproduced).** The owner saw the new `exports` subfolder in the sidebar but no checkbox for showing subfolders. In the code the checkbox shows whenever a folder is selected (`include_subfolders` is `None` only with no folder selected, such as All Photos or an album); need the exact view where it was missing.

## 8. Export

- [ ] **Export: save TIFF, JPEG and RAW photos as JPEG, always (asked 2026-12-18; done for RAW only).** The owner exported a TIFF expecting a smaller JPEG and got another TIFF.
  - **Wanted:** TIFF, JPEG and RAW export as JPEG at every size, including 100%. PNG exports as PNG, and GIF as GIF. The RAW part is done.
  - **Cause (from the code):** at 100% with no rotation, `export_one` in `app/src/export.rs` copies the original file byte for byte (`untouched`), so a TIFF stays a TIFF. Limit that shortcut to formats that keep their type (JPEG, PNG, GIF), so JPEGs still lose nothing.
  - **Also differs from what's wanted:** a TIFF with transparency is saved as PNG at any size, and a resized or rotated GIF becomes a JPEG, or a PNG if it has transparency.
  - **To decide:** the background colour for a transparent TIFF saved as JPEG; whether a resized animated GIF stays animated; and what WebP, BMP and TGA become at 100% (today they are copied as they are; at other sizes they become JPEG, or PNG with transparency).
  - Add tests for each format at 100% and at a smaller size, and update the format note in `website/features/export.qmd`, which already says everything except PNG, Snagit and see-through pictures is saved as JPEG.

## 9. Website, tutorials and screenshots

- [ ] **Website support page: "Why is my photo in Failed Files?"** Explain the common causes in plain language:
  - **Zero-byte (empty) files:** the name is still there but the file holds no picture data, for example after disk corruption or an interrupted copy. PicCraft lists these as "Empty file (0 bytes)" (from 0.1.0-beta.5), and Retry won't help; the fix is to restore the file from a backup. Suggest checking for a size of 0 bytes in File Explorer or Finder.
  - **Images too large to process:** the usual case is big TIFF scans. PicCraft skips images that unpack to more than an eighth of the computer's memory (512 MB to 4 GB), or over 1,000 megapixels. Make clear that this is not the file size: a compressed TIFF can unpack to far more than it takes on disk, and 16-bit images reach the limit at fewer megapixels. Mention the **Ignore images that are too large to process** checkbox.
  - Say that PicCraft never changes or deletes the files in this list.
- [ ] **Beta 10 video:** add https://youtu.be/N-ubp3ZzgnU at the top of `website/revisions/beta-10.qmd`, and a **Watch the video** link to its entry in `website/revisions/index.qmd`. Consider a link from `website/install.qmd` too.
- [ ] **Keep real paths out of `--screenshot` runs** (real albums are kept out since 2026-12-24): the folder tree shows the temporary folder's full path, including the user name.
- [ ] **Missing pictures on older release pages:** Beta 7 (dates, compare, export folder), zoom in Compare for Beta 8, and Beta 10's export with **Remove location**.
- [ ] **Picture of the camera details:** `PICCRAFT_SHOT=photo-details` needs made-up EXIF in the demo copy of `Alpine_Sunrise.png`, because the Sample Gallery has no camera details. Use a drive letter mapped to the demo folder, so no user path shows.
- [ ] **Owner to review the tutorials** (Help → Tutorials, and on the website): the eight from Beta 8, and the three from Beta 9.
- [ ] **More tutorials (ideas):** a **How do I?** menu; captions and alt text for many photos; search and filters; subfolders and grouping; albums on their own; editing.
- [ ] **Built-in tutorial using the Sample Gallery:** a guided tour (for example Help → Tutorial) that walks a new user through tagging with +All, rating and the Ratings & Flags filter, searching, rotating and resetting, using the Sample Gallery's known contents.
- [ ] **Downloadable supplemental sample gallery:** an optional set of real, free-licence photos (with a credits file) downloaded from the PicCraft repository on request, for features that drawn pictures can't show, such as face recognition, people, camera EXIF data, moving files and the Trash. Keep the built-in gallery small so the installer stays small.

## 10. Windows, Mac and Linux

- [ ] **Beta 10 features to confirm (owner).** They shipped in Beta 10, but no test result was recorded. Use copies of photos in a test folder.
  - [ ] **Differing values pop-up:** change a photo's caption, stars or flag in PicCraft, change the same one differently in Lightroom (save the metadata), then reopen the folder. Try **Keep PicCraft's**, **Use the file's**, **Decide later** (asks again next time) and **Always** (no more asking; reset under Tools > When Files Differ).
  - [ ] **One-sided changes:** a change made only in the other program is taken without asking; one made only in PicCraft stays.
  - [ ] **Interface Size:** choose an offered size and a custom one; restart and check the size and window are kept; Ctrl plus, minus and 0 change the interface, plain plus and minus zoom the photo in the viewer.
  - [ ] **Cache backup:** untick **Include thumbnails** and watch the size change; back up; open the dialog again and check the folder is remembered.
  - [ ] **Clean Up .piccraft.json Files**: greyed out while a scan runs; progress bar; delete a test photo, run it, and check only that entry is offered; afterwards the previous `.piccraft.json` is in the Recycle Bin; folders whose photo names exist elsewhere start unticked.
  - [ ] **Export with Remove location:** the copy has no GPS; stars and keywords inside the original are still there; the original is unchanged.
- [ ] **Beta 10 on the Mac:** move, rename and delete with `.xmp` files; cleanup; interface size; camera details and the map link.
- [ ] **Sample Gallery by hand on Mac and Windows:** delete, move, rename, reset, Sample Gallery Only, and upgrading from an old version.
- [ ] **Windows:** real `.snagx` files, Copy Photo with a rotated photo, and that uninstalling removes PicCraft from **Open with**.
- [ ] Test on Linux: Open With from the menu entry, and whether Copy Photo stays on the clipboard after copying (suspected problem, not reproduced).
- [ ] Collect macOS tester feedback (Finder actions, folder-permission prompts, external drives, HiDPI/Retina rendering). Decision: keep the in-window menu bar on macOS rather than a native menu bar, so the Buy Me a Coffee button can stay in it.
- [ ] **Installer questions:** which processors to support, and whether a machine-wide `Program Files` option is needed.
- [ ] **ArtCraft Launcher inclusion (raised 2026-12-19):** ask the ArtCraft team what a community app needs. Likely gaps: MSI and Linux packages. Possible next libraries: `craft-image-codecs` (export first), then HEIC.

---

# Finished

Newest first. Full details of each release are in [CHANGELOG.md](CHANGELOG.md) and `releases/`. Where an entry says "awaiting the owner's test", see **To test** above.

## Beta 12 (in progress)

- [x] **Camera details of Pixel DNGs (reported by the owner, 2026-12-26; fixed the same day, awaiting the owner's test).** `app/src/tiff_head.rs` finds them wherever the file keeps them, without reading the picture.
- [x] **Sections open at the height of their contents (owner, 2026-12-26; built the same day, awaiting the owner's test).** Inspector and left sidebar, as far as there is room.
- [x] **Ratings & Flags highlights the stars and flag of an open smart album (owner, 2026-12-26; built the same day, awaiting the owner's test).**
- [x] **Caption & Alt Text as its own Inspector section (owner, 2026-12-26; built the same day, awaiting the owner's test).** For the Beta 12 website, retake pictures that show the boxes under Photo Info.
- [x] **Flags in smart album rules (owner, 2026-12-26; built the same day, awaiting the owner's test).** Rules can use `flag:` and combine it with `rating:` and the search words. For the Beta 12 website, add this to `website/features/albums.qmd`.
- [x] **First feedback on saving (owner, 2026-12-26; built the same day, awaiting the owner's test).** The JPEG checkbox is no longer cut off, and is greyed out with Save. **Remove Lines** is gone; double-clicking the Straighten slider undoes lines too. An open smart album shows its rule.
- [x] **Save edits (owner, 2026-12-26; built the same day, awaiting the owner's test).** JPEG and PNG photos are saved in place, with the original in a hidden `.PicCraft` folder. RAWs are never written to: their edits are in `.piccraft.json`, with a finished full-size picture in `.PicCraft` and an optional `_edited.jpg` beside the RAW. History keeps 100 steps. Format: `app/STORAGE_DESIGN.md`, 5.4.
- [x] **Non-destructive frames and framed export (2026-12-24 to 2026-12-26):** built as part of the Edit panel, saved with the other edits, shown in thumbnails and included in exports.
- [x] **Showcase frame and print sizes (owner, 2026-12-25; awaiting the owner's test).**
- [x] **Edit panel, eleventh round (owner, 2026-12-25; awaiting the owner's test).** Exposure and Highlights much gentler near the middle, with Exposure now 3 stops each way. Highlights is worked out before tones are cut off at white, so it recovers detail and Alt shows what Whites still blows out. A Noise & Texture section keeps Noise Reduction and Texture adding up to one amount, after the owner's Lightroom technique.
- [x] **Edit panel, tenth round: Denoise RAW and a gentler Exposure (owner, 2026-12-25; awaiting the owner's test).** LightCraft's AI Denoise, with its built-in method, from its `lightcraft-denoise-core` crate (approved by the owner; pinned to LightCraft commit `cc975114`). Tested only on made-up noise so far. The crate brings a second, newer copy of three small `craft-libs` crates; that ends if PicCraft and LightCraft are on the same `craft-libs` commit. The weekly library check doesn't watch LightCraft yet.
- [x] **Edit panel, ninth round (owner, 2026-12-25; awaiting the owner's test).** A RAW can start from the camera's look or the plain sensor data, without changing RAW Settings. The Straighten slider shows the angle of a drawn line. Warm moves the Temperature slider. Color Noise is now called Color Noise Reduction.
- [x] **Edit panel, eighth round: noise reduction (owner, 2026-12-25; awaiting the owner's test).** Noise Reduction and Color Noise under Detail, from the shared `craft-develop` library that PicCraft already used, with a view at actual size. Two Compare icons instead of three; clicking the one in use turns it off.
- [x] **Edit panel, seventh round (owner, 2026-12-25; awaiting the owner's test).** Edit asks for the JPEG or the RAW of a pair, a gentler Highlights slider, frame colors picked from the photo, and a clearer hint on the color picker's U8/F button. Esc in an open color picker closes only the picker, in the Edit panel and the collage.
- [x] **Edit panel, sixth round (owner, 2026-12-25; awaiting the owner's test).** Clipping shown with Alt, edits kept when the photo is turned, line ends that can be dragged, double-click to reset a slider, saved frames (kept in `effects.json` beside the saved effects), dragging the photo under the crop, separate Fit and 1:1 buttons, and a map section that closes and says so when there is no GPS position.
- [x] **Edit panel, fifth round (owner, 2026-12-25; awaiting the owner's test).** Collapsible sections like the Inspector's; Light (Exposure in stops, Contrast, Highlights, Shadows, Whites, Blacks), Color (Temperature, Tint, Vibrance, Saturation, neutral gray picker) and Detail (Texture, Clarity, Dehaze), after LightCraft's layout; Compare as icons above the photo; Export in every menu includes the edits. Exposure took the place of Brightness and Shadows that of Fill Light; saved effects that used them are converted when read.
- [x] **Edit panel, fourth round (owner, 2026-12-24; awaiting the owner's test).** Effects on tabs with a dot for those in use, eleven more effects, `E` from the library, inner and outer frame, straightening with one or two drawn lines, and export of edited copies (JPEG for RAW files, 64-megapixel limit).
- [x] **Edit panel, third round (owner's feedback, 2026-12-24; awaiting the owner's test).** Highlights both ways, a spot to pick for Soft Focus, two lines of text on the Instant frame, a second border, saved effects, and Brightness, Contrast and Dehaze sliders.
- [x] **Edit panel, second round (owner's feedback, 2026-12-24; built the same day, awaiting the owner's test).** Shadows both ways from a middle point, a live histogram, before/after with a draggable vertical or horizontal line and a quick switch (inspired by Topaz Photo), and controls of its own for each effect, with a reset for each. Still a demonstration.
- [x] **Edit panel, as a demonstration (owner, 2026-12-24; built the same day, awaiting the owner's test).** Crop, straighten, red-eye, retouch, auto fixes, light and color, eight effects and three frames, in a Picasa-style panel on the left of the Photo Viewer. The owner asked for demonstration pieces that aren't saved, so nothing is written, exported or copied, and the panel says so.
- [x] **How the photo editor opens and looks (raised 2026-12-20; settled by the Edit panel):** on the left of the Photo Viewer, opened with **Edit** or `E`, with controls of its own for each effect.
- [x] **Map in the Inspector (owner, 2026-12-24; awaiting the owner's test).** Greyed out without a GPS position, with an enlarged view. Off until the user turns it on, because the squares come from OpenStreetMap's public server. Its [tile policy](https://operations.osmfoundation.org/policies/tiles/) asks for the app's name, caching and visible credit, and gives no guarantee of service, so reconsider the source if PicCraft gets many users.
- [x] **Picture collage and web page (owner, 2026-12-24; awaiting the owner's test).** Both work from the Photo Tray, an album or the selected photos, through **Create**.
- [x] **Photo Tray, Picasa's "hold" section (owner, 2026-12-24; first version built the same day, awaiting the owner's test).** A place in the bottom-left corner to hold photos from several folders, then use them together. The owner chose to build it for Beta 12.
  - **What Picasa offered for held photos, from the owner's list:** upload to Google Photos, email, print, export, add to album.
  - **First version:** Hold, Clear, Add to Album and Export. Email and print can join later, as their own tasks. Uploading to an online service is out of scope, because PicCraft stays local.
  - When it ships, update `PICASA_PARITY.md` and `website/picasa.qmd`, which list it as Missing (P2).
- [x] **Review only the selected RAW/JPEG pairs (owner, 2026-12-24; built the same day, awaiting the owner's test).** One clicked photo doesn't count as a selection in the Folder menu, because opening or clicking a photo would otherwise shrink the review to it. When photos are selected, **Review RAW/JPEG Pairs** goes through only the pairs among them, whether or not **Pair RAW/JPEG** is ticked. With nothing selected, it reviews the whole folder and its subfolders, as now.

## Beta 11 (built, not yet published)

- [x] **Show RAW files (planned 2026-12-21):** thumbnails, viewer, camera details and JPEG export, from the camera's preview or the sensor data. RAW files are never written to.
  - The owner's library on 2026-12-21: 36,950 DNG, 26,904 NEF, 906 ARW, 501 CR2 and 70 NRW. DNG previews were mostly about 1024 px, too soft for full screen, so sensor rendering is the default.
  - Nikon High Efficiency NEFs can't be developed; their camera preview is used.
- [x] **RAW Settings and sharp previews (owner, 2026-12-23),** chosen for each RAW format.
- [x] **Pair RAW/JPEG:** pairs show as one photo, and tags, stars, flags, moving, renaming and deleting reach both files. It replaced the planned **Include RAWs** tick box.
- [x] **Fast repeat startup:** the saved photo listing loads at once and folders are checked in the background (`library-inventory.json`). This also settles the AlbumCraft idea of a warm-start catalogue.
- [x] **RAW files stay opt-in, folder by folder (owner, 2026-12-24).** Keep the right-click **Scan for RAW** command as the way to add RAWs, so initial scans stay quick and people add RAWs when they want them. Ordinary scans must not pick up RAWs in other folders.
- [x] **Scan for RAW button (owner, 2026-12-24):** takes the place of the Pair RAW/JPEG checkbox when the open folder has RAWs that haven't been added. Both show when only some have been added, such as one scanned subfolder. The checkbox alone means there is nothing left to add, and it is greyed out when there are no RAWs.
- [x] **Folder-scoped RAW scan:** **Scan for RAW** should enumerate and update only the folder selected in the context menu, preserve all other library entries, and show one scan progress bar. It must not start a full-library rescan or display thumbnail progress alongside scan progress.
- [x] **Stop Including RAW (owner, 2026-12-24):** the folder menu undoes **Scan for RAW** without deleting anything or rescanning. It is greyed out where a folder above was the one chosen.
- [x] **Review RAW/JPEG Pairs (owner, 2026-12-24; built for Beta 11, awaiting the owner's test):** `app/src/ui/raw_review.rs`. Marks belong to one review and never touch the Reject flag. Deletes name exact RAW files and don't go through `trash_targets`, which would add the JPEG. A RAW stays if its JPEG is missing or empty.
- [x] Choose embedded camera previews or sensor rendering independently for each discovered RAW format.
- [x] Add optional RAW/JPEG grouping and a Nikon-specific camera preview choice while preserving folder-scoped RAW enrollment and incremental photo updates.
- [x] Keep individual saves and deletions local and use consistent progress for blocking operations.
- [x] **Stress that adding RAW files takes time, like a Lightroom import (owner, 2026-12-24).** Said on the website's home, features, RAW, folders, large libraries and Beta 11 pages, in the README, release notes and tutorial, and in the app's menus and scan window. Keep it in future text about RAW.
- [x] **Document opt-in RAW scanning when Beta 11 and the website are published.** The approved behaviour is written up for users in `releases/0.11.0-beta.11/RELEASE_NOTES.md`. Not done until all of these say how to add RAWs, why they aren't included automatically, that the folder is remembered, and how to stop including them:
  - [x] GitHub Release description (written in `RELEASE_NOTES.md`; paste it when publishing).
  - [x] `website/revisions/beta-11.qmd`, with annotated Sample Gallery screenshots of the right-click menu and the **Scan for RAW** button, and the summary in `website/revisions/index.qmd`.
  - [x] A RAW page in `website/features/`, linked from the features front page, `folders.qmd` and `large-libraries.qmd`.
  - [x] **RAW compatibility list (owner, 2026-12-24; required for the Beta 11 website).** Put it on the RAW page, or its own page linked from there, and link it from the features front page and `beta-11.qmd`. By brand: file types, and what doesn't develop. Recheck against `RAW_EXTENSIONS` in `app/src/scanner.rs` and the README of the pinned `craft-raw` before posting. As of 2026-12-24:
    - **Works:** DNG; Canon CR2, CR3, CRW; Nikon NEF, NRW; Sony ARW; Fujifilm RAF; Panasonic RW2; Olympus/OM System ORF; Pentax PEF; Samsung SRW; Hasselblad 3FR, FFF; Minolta MRW; Epson ERF; Mamiya MEF.
    - **Limits to state:** Nikon High Efficiency and High Efficiency★ show the camera's picture; Samsung SRW only when uncompressed; no GoPro-compressed DNG; no FinePix RAF from before 2010 without a raw IFD; some compressed ORF, early compressed ARW and rare CR3 and RW2 variants. A listed type doesn't guarantee every camera.
    - **Tested with real files so far:** NEF, NRW and DNG only. Say so, or test samples of the others first.
    - **Doesn't work:** Kodak KDC and DCR are in `RAW_EXTENSIONS`, but `craft-raw` can't read them, so they are never listed. Remove them or leave them out of the list. Sigma X3F, Phase One IIQ and GoPro GPR can't be read.
    - **Could be added after testing samples:** Leica RWL, older Panasonic/Leica RAW, Sony SR2 and SRF. `craft-raw` reads them; PicCraft doesn't look for them.
  - [x] `website/index.qmd`: RAW is still listed as a future feature.
  - [x] `PICASA_PARITY.md` and `website/picasa.qmd`: RAW is still listed as missing; recalculate the percentages.
  - [x] Root `README.md`.
- [x] **Smart Albums (early Beta 11 delivery).** Saved rule-based albums and optional export folders are implemented. In owner testing, one Smart Album made it easy to target photos for availability on both a Mac and a PC, with separate test locations on each computer. This is a strong Beta 11 video and social story: Smart Albums arrived sooner than expected and simplified cross-computer photo testing.

## Beta 10 (published 2026-12-23)

<<<<<<< HEAD
- [x] **Release Beta 10,** with both installers on GitHub.
- [x] **Notice outside changes cheaply:** only files whose size or date changed are read again, when a photo or folder is viewed and when PicCraft's window comes back.
- [x] **Read stars, Pick, Reject, keywords and captions from `.xmp` files,** and ask when both sides changed.
- [x] **Remove location from exported copies.**
- [x] **Weekly library check** runs on GitHub. First scheduled run: 2026-12-21, successful.
- [x] **Fixed the failing test `tidies_dots_out_of_a_path`** on Windows.
- [x] Fixed clearing a search to activate the selected result's folder, and fixed stale search snapshots after immediate tag edits.
- [x] Added user-configurable Open with applications for launching selected photos in external editors/viewers.
- [x] Decided 2026-12-20: from Beta 10, each beta is version `0.N.0` (Beta 10 = `0.10.0`, Beta 11 = `0.11.0`); fixes go up in the last number; `1.0.0` is the first finished release. Publicly still "Beta 10". See `releases/README.md`.
- [x] **Explicit alt-text search (2026-12-22):** `alt:` searches normalized sidecar text without changing ordinary search behavior; `has:alt` and `missing:alt` derive presence directly from the existing `alt_text` content. External `.piccraft.json` additions, edits and removals refresh the in-memory search snapshot. Native benchmarks based on `D:\Pictures\2023` met the one-million-photo latency target with `Option<Box<str>>`; no persistent index or status field was added.
`craft-metadata` (from `storytold/craft-libs`, same commit as `craft-atomic`; MIT or Apache-2.0) reads EXIF, IPTC and XMP from JPEG, PNG, WebP, TIFF and some raw files, and can write EXIF and XMP and merge into other programs' XMP. It adds five small crates (`craft-metadata`, `craft-tiff`, `quick-xml` 0.41, `brotli-decompressor`, `alloc-stdlib`/`alloc-no-stdlib`) and no UI code. Works the same on Windows and Mac: develop on either, and run `cargo test` on both.
**Trial (2026-12-20, 1,500 random photos from the owner's PC library, counts only):** it found what PicCraft's own reader finds (camera, date, orientation agree on nearly every photo) plus lens on 555, shutter/ISO on about 1,360, **GPS on 408 (27%)**, a star rating on 155 and a title or caption on 136. Differences: it found fewer keywords in 37 photos, because it lets XMP keywords replace IPTC ones and doesn't read Windows `XPKeywords`, so keep PicCraft's own keyword merging. It doesn't read Picasa's `.picasa.ini` or `contacts.xml`; keep those readers. About 0.3 ms a photo (PicCraft's reader: 0.08 ms); reading the file costs more than either.
- [x] **1. Camera details in the Inspector** (2026-12-20, PC): Lens, Exposure (`1/250 s · f/4 · ISO 400`), Focal Length (with the full-frame equivalent) and Flash rows under Camera. New `app/src/photo_details.rs`, called by the existing background header read in `image_loader.rs` when a photo is selected (first 2 MiB of the file). Held in memory only (`details_cache`), like Camera; nothing is saved. Tests in `photo_details.rs`.
- [x] **2. GPS position in the Inspector** (2026-12-20, PC): a **GPS** row (`43.65320° N, 79.38320° W`); clicking it opens OpenStreetMap in the browser (the position is sent only on that click). From 2026-12-21, **Tools → Show GPS Locations On** chooses OpenStreetMap (the default, opened on its Shortbread vector layer, `layers=S`, because the standard layer's labels are small) or Google Maps (`maps/search/?api=1&query=lat,lon`), saved as `map_service` in the settings. Positions of exactly 0, 0 or out of range are ignored. The existing **Location** row is still the folder.
- [x] **3. Save the details in the cache index** (owner asked 2026-12-20; built that day on the PC). Each photo's thumbnail entry in `library-index.json` has `details` (make, model, lens, exposure time, f-number, ISO, focal length and its full-frame equivalent, flash, latitude, longitude, the file's title and caption; numbers kept as numbers, empty fields left out) and `details_scanned`. New thumbnails read them as they are made. Older entries are filled by the one-time pass that already read dates and people (`backfill_people_for_photo`), with the existing banner, Pause and Resume; its wording now covers camera details, locations and captions. The cache index version was **not** bumped: the missing `details_scanned` flag is what starts the pass, and older betas ignore the new fields (if one saves the index, the details are read again later).
  - **Measured on the PC (2026-12-20, photos not read before):** opening a photo and reading its start took about 15 ms with 64 KB and 19 ms with 256 KB in folder order (24 ms in random order), so about 50 to 65 minutes for 208,849 photos. The time goes on opening each file on that drive, not on the amount read or on `craft-metadata` (0.3 ms). No thumbnails are made, so it is far quicker than first-time caching. Measure the Mac library too.
- [x] **4a. Captions from the files** (built 2026-12-20). Decided by the owner: a caption in the file replaces PicCraft's, and files are checked again whenever a photo or its folder is opened, because people may also use Lightroom or other programs (and XMP may come later). How it works:
  - The file's caption is used, else its title. Text a camera writes by itself is skipped (`OLYMPUS DIGITAL CAMERA`, `SONY DSC`, the camera's own name, `DSC_0042` and similar; list in `photo_details.rs`).
  - It is stored as the photo's PicCraft caption in the folder's `.piccraft.json`, which is written once per folder per batch (`TagStore::set_file_captions_batch`).
  - It is taken the first time a photo is read, and afterwards only when the file's caption differs from what was read last time, so a caption edited in PicCraft stays until the file's caption changes. A file caption that is removed does not clear PicCraft's.
  - Opening a folder sends all its photos (not subfolders) to a background thread that reads the start of each file again (`ImageCache::check_photo_files`); selecting a photo does the same for it, once per session.
- [x] **4b. Conflicts (built 2026-12-21, awaiting the owner's test)** (owner, 2026-12-20): once the first pass is done, when PicCraft and the file both have a caption and they differ, ask, for example with arrows to choose which way to copy it. Same for titles if PicCraft gets a title field.
=======
- [x] **Review only the selected RAW/JPEG pairs (owner, 2026-12-24; built the same day, awaiting the owner's test).** One clicked photo doesn't count as a selection in the Folder menu, because opening or clicking a photo would otherwise shrink the review to it. When photos are selected, **Review RAW/JPEG Pairs** goes through only the pairs among them, whether or not **Pair RAW/JPEG** is ticked. With nothing selected, it reviews the whole folder and its subfolders, as now.

## Beta 12 planning — Photo Tray

- [x] **Photo Tray, Picasa's "hold" section (owner, 2026-12-24; first version built the same day, awaiting the owner's test).** A place in the bottom-left corner to hold photos from several folders, then use them together. The owner chose to build it for Beta 12.
  - **What Picasa offered for held photos, from the owner's list:** upload to Google Photos, email, print, export, add to album.
  - **First version:** Hold, Clear, Add to Album and Export. Email and print can join later, as their own tasks. Uploading to an online service is out of scope, because PicCraft stays local.
  - When it ships, update `PICASA_PARITY.md` and `website/picasa.qmd`, which list it as Missing (P2).
  - The build item is number 17, **Photo Tray / Selection Basket**, in `app/tasks.md`.

## Beta 12 planning — Edit panel demonstration

- [x] **Edit panel, as a demonstration (owner, 2026-12-24; built the same day, awaiting the owner's test).** Crop, straighten, red-eye, retouch, auto fixes, light and color, eight effects and three frames, in a Picasa-style panel on the left of the Photo Viewer. The owner asked for demonstration pieces that aren't saved, so nothing is written, exported or copied, and the panel says so.
- [x] **Edit panel, second round (owner's feedback, 2026-12-24; built the same day, awaiting the owner's test).** Shadows both ways from a middle point, a live histogram, before/after with a draggable vertical or horizontal line and a quick switch (inspired by Topaz Photo), and controls of its own for each effect, with a reset for each. Still a demonstration.
- [x] **Edit panel, third round (owner's feedback, 2026-12-24; awaiting the owner's test).** Highlights both ways, a spot to pick for Soft Focus, two lines of text on the Instant frame, a second border, saved effects, and Brightness, Contrast and Dehaze sliders.
- [x] **Edit panel, fourth round (owner, 2026-12-24; awaiting the owner's test).** Effects on tabs with a dot for those in use, eleven more effects, `E` from the library, inner and outer frame, straightening with one or two drawn lines, and export of edited copies (JPEG for RAW files, 64-megapixel limit).
- [ ] **Choose the file format when exporting an edited RAW (owner, 2026-12-24; later).** It is always JPEG now.
- [x] **Edit panel, fifth round (owner, 2026-12-25; awaiting the owner's test).** Collapsible sections like the Inspector's; Light (Exposure in stops, Contrast, Highlights, Shadows, Whites, Blacks), Color (Temperature, Tint, Vibrance, Saturation, neutral gray picker) and Detail (Texture, Clarity, Dehaze), after LightCraft's layout; Compare as icons above the photo; Export in every menu includes the edits. Exposure took the place of Brightness and Shadows that of Fill Light; saved effects that used them are converted when read.
- [x] **Edit panel, sixth round (owner, 2026-12-25; awaiting the owner's test).** Clipping shown with Alt, edits kept when the photo is turned, line ends that can be dragged, double-click to reset a slider, saved frames (kept in `effects.json` beside the saved effects), dragging the photo under the crop, separate Fit and 1:1 buttons, and a map section that closes and says so when there is no GPS position.
- [x] **Edit panel, seventh round (owner, 2026-12-25; awaiting the owner's test).** Edit asks for the JPEG or the RAW of a pair, a gentler Highlights slider, frame colors picked from the photo, and a clearer hint on the color picker's U8/F button. Esc in an open color picker closes only the picker, in the Edit panel and the collage.
- [x] **Edit panel, eighth round: noise reduction (owner, 2026-12-25; awaiting the owner's test).** Noise Reduction and Color Noise under Detail, from the shared `craft-develop` library that PicCraft already used, with a view at actual size. Two Compare icons instead of three; clicking the one in use turns it off.
- [x] **Edit panel, ninth round (owner, 2026-12-25; awaiting the owner's test).** A RAW can start from the camera's look or the plain sensor data, without changing RAW Settings. The Straighten slider shows the angle of a drawn line. Warm moves the Temperature slider. Color Noise is now called Color Noise Reduction.
- [ ] **RAW starting profiles (owner, 2026-12-25).** Like Lightroom's Adobe Color: a starting contrast curve and color for RAWs made from sensor data, with a few to choose from, such as Standard, Vivid, Portrait, Neutral and Black & White. Look first at the profiles in `craft-develop`. Then improve Auto Enhance, so that it also sets brightness and midtones. Unlike Camera Look, a profile works at the RAW's full size.
- [x] **Edit panel, tenth round: Denoise RAW and a gentler Exposure (owner, 2026-12-25; awaiting the owner's test).** LightCraft's AI Denoise, with its built-in method, from its `lightcraft-denoise-core` crate (approved by the owner; pinned to LightCraft commit `cc975114`). Tested only on made-up noise so far. The crate brings a second, newer copy of three small `craft-libs` crates; that ends if PicCraft and LightCraft are on the same `craft-libs` commit. The weekly library check doesn't watch LightCraft yet.
- [x] **Edit panel, eleventh round (owner, 2026-12-25; awaiting the owner's test).** Exposure and Highlights much gentler near the middle, with Exposure now 3 stops each way. Highlights is worked out before tones are cut off at white, so it recovers detail and Alt shows what Whites still blows out. A Noise & Texture section keeps Noise Reduction and Texture adding up to one amount, after the owner's Lightroom technique.
- [ ] **Memory while editing.** PicCraft was seen using about 2 GB with the Edit panel in use (2026-12-25). Find out how much of it is the full-size view and Denoise RAW, and free what can be freed.
- [ ] **Noise & Texture: an Auto button (idea).** Set the balance from the noise measured in the photo.
- [ ] **Denoise RAW with a trained model (later).** LightCraft can also run a neural network (RawNIND, CC BY 4.0) that is downloaded separately. It needs much larger libraries, so it needs the owner's approval. Denoise RAW could also be faster on a graphics card.
- [ ] **Edit RAW files from their sensor data (later).** Exposure and Temperature work on the finished 8-bit picture now, so they can't bring back highlights the RAW still holds, and Temperature is relative rather than in Kelvin.
- [x] **Save edits (owner, 2026-12-26; built the same day, awaiting the owner's test).** JPEG and PNG photos are saved in place, with the original in a hidden `.PicCraft` folder. RAWs are never written to: their edits are in `.piccraft.json`, with a finished full-size picture in `.PicCraft` and an optional `_edited.jpg` beside the RAW. History keeps 100 steps. Format: `app/STORAGE_DESIGN.md`, 5.4.
  - Still to check: deleting an edited photo with the real Recycle Bin, how long a full-size save takes, and the Mac.
- [x] **First feedback on saving (owner, 2026-12-26; built the same day, awaiting the owner's test).** The JPEG checkbox is no longer cut off, and is greyed out with Save. **Remove Lines** is gone; double-clicking the Straighten slider undoes lines too. An open smart album shows its rule.
- [x] **Flags in smart album rules (owner, 2026-12-26; built the same day, awaiting the owner's test).** Rules can use `flag:` and combine it with `rating:` and the search words. For the Beta 12 website, add this to `website/features/albums.qmd`.
- [x] **Caption & Alt Text as its own Inspector section (owner, 2026-12-26; built the same day, awaiting the owner's test).** For the Beta 12 website, retake pictures that show the boxes under Photo Info.
- [ ] **Library header overlap (found 2026-12-26).** In a narrow window with the Inspector open and several photos selected, **Include subfolders** and **Group by folder** cover the folder or album title.
- [ ] **`rating:` and `flag:` in the search box (idea).** They work only in smart album rules.
- [ ] **Better red-eye and retouch.** Both are still basic.
- [ ] **Reconsider how PicCraft treats RAW files (owner, 2026-12-26; talk it through with the owner before building anything).** One idea is to convert RAWs such as NEF to DNG. A DNG can hold its edits inside the file as XMP and leave the sensor data alone, so they stay reversible. To settle: whether to convert at all, and whether to keep the camera's own file; what a conversion loses, such as maker notes and other programs' support; whether to write XMP into DNGs, which changes the file; and that other programs would not understand PicCraft's own settings unless they are translated to Adobe's.
- [ ] **Before publishing Beta 12:** annotate the pictures in `releases/0.12.0-beta.12/screenshots/`, and update the website and `PICASA_PARITY.md` (the version number is already 0.12.0). Edits can now be saved, so count them fully in the Picasa comparison where they match. Leave the website alone until Beta 11 is out.
  - **Stress that editing a RAW doesn't edit the RAW file (owner, 2026-12-26).** Only PicCraft's thumbnail and its own full-size picture show the edits. For a copy, people need **Also save an edited JPEG** or **Export Edited Photo**. Say so in the release notes, on the website's RAW and editing pages, and in any editing tutorial. The README, changelog and the Save button's hint already do.

## Beta 12 planning — Map, collage and web page

- [x] **Map in the Inspector (owner, 2026-12-24; awaiting the owner's test).** Greyed out without a GPS position, with an enlarged view. Off until the user turns it on, because the squares come from OpenStreetMap's public server. Its [tile policy](https://operations.osmfoundation.org/policies/tiles/) asks for the app's name, caching and visible credit, and gives no guarantee of service, so reconsider the source if PicCraft gets many users.
- [x] **Picture collage and web page (owner, 2026-12-24; awaiting the owner's test).** Both work from the Photo Tray, an album or the selected photos, through **Create**.

## Beta 12 planning — Non-destructive frames and framed export

- [ ] **Add a first non-destructive frame edit.** Let the user open a photo in the future editing view, choose a frame, and keep the original file untouched. Store the frame parameters with PicCraft's edit metadata so the pending edit survives closing and reopening the app, while leaving the storage format open for design and owner approval. The design should remain compatible with a future XMP sidecar for formats where that is appropriate, but must not require writing into the source image.
  - Show the frame in the photo viewer and regenerate the derived thumbnail/preview when the frame changes, without replacing the original source or confusing the cache with a new source file.
  - Apply the frame automatically when exporting. A framed export must be newly encoded at the requested size/format; an export that is only copying the original cannot be used when a frame is active. Preserve the original's metadata as far as the chosen output format allows.
  - Provide undo/revert/clear for the pending frame and define how frame application composes with rotation and later edits. Decide the initial frame controls (style, colour, width, inset and transparency), whether the frame is visible in the viewer by default, and whether a frame can be applied in batch.
  - Add tests for persistence without source-file changes, thumbnail/preview invalidation, export output, rotation/resize ordering, and clearing the edit. This is planned for Beta 12 after the Beta 11 work; do not render the website until Beta 11 is complete.

## Product positioning and public documentation

- [x] **Picasa comparison and percent-capability scoreboard (2026-12-17):** `PICASA_PARITY.md` in the repo root, and the public page `website/picasa.qmd` (navbar **Picasa**). Tracks 142 in-scope Picasa 3.9 desktop features against the current PicCraft beta (partial counts as half). Headline: about **48%** feature breadth, **80%** of everyday organizing must-haves, about **45%** ready to replace Picasa for a typical user (organizing plus people, light edits, slideshow) and about **68%** for an organizer-only user. Includes PicCraft-only features and a roadmap of what would move the numbers. Recalculate both files when a compared feature ships.

- [x] **Document PicCraft's differentiators and limitations**: Updated the root README to identify PicCraft as active-development alpha software, describe the transparent Library Preparation banner, search-aware folder-tree visibility, browsing-first large-library cache, read-only Picasa people import, and non-destructive organization workflows, and state current limitations including performance work, regenerable cache behavior, unsupported proprietary Picasa databases, incomplete editing/album/video/export features, and Windows-focused verification (superseded: macOS build now ships; see CHANGELOG).
- [x] **One-page Quarto website (2026-12-13):** source in `website/`, rendered to `docs/`, covering beta 5 with screenshots, features, install steps and plans. Keep its claims aligned with the README and `CHANGELOG.md` at each release (checklist in `website/README.md`).
- [x] GitHub Pages is on (`main`, `/docs`): https://piccraft.dev/ (moved from `peter.beens.ca/PicCraft/` via `website/CNAME`)
- [x] Add the website address to the GitHub repository page. Done by the owner (2026-12-14).
- [ ] **Keep real paths out of `--screenshot` runs** (real albums are kept out since 2026-12-24): the folder tree shows the temporary folder's full path, including the user name.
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
- [ ] **Delete Tag from Library** has no confirmation or undo (found 2026-12-14). The Check for Updates wording found at the same time was fixed for beta 9.
- [x] **Photo Viewer toolbar overlap (fixed in beta 9: the buttons move to a second row; found 2026-12-14, not new in beta 6):** with the Inspector open in a window about 1280 wide, the zoom controls cover the photo count and file name. Shorten the name, or move the controls, when there isn't room.
- [ ] **Website support page: "Why is my photo in Failed Files?"** Explain the common causes in plain language:
  - **Zero-byte (empty) files:** the name is still there but the file holds no picture data, for example after disk corruption or an interrupted copy. PicCraft lists these as "Empty file (0 bytes)" (from 0.1.0-beta.5), and Retry won't help; the fix is to restore the file from a backup. Suggest checking for a size of 0 bytes in File Explorer or Finder.
  - **Images too large to process:** the usual case is big TIFF scans. PicCraft skips images that unpack to more than an eighth of the computer's memory (512 MB to 4 GB), or over 1,000 megapixels. Make clear that this is not the file size: a compressed TIFF can unpack to far more than it takes on disk, and 16-bit images reach the limit at fewer megapixels. Mention the **Ignore images that are too large to process** checkbox.
  - Say that PicCraft never changes or deletes the files in this list.

## Reading DNG and other RAW files (planned 2026-12-21; built in Beta 11, see the checklist above)

- [ ] **Show RAW files in Beta 11, using the preview inside each one.** `craft-raw` (same `craft-libs` commit as `craft-metadata`; a new dependency, so it needs approval) reads DNG, NEF/NRW, CR2, CR3, CRW, ARW, RW2, RAF, ORF, PEF, SRW, Hasselblad, MRW, ERF, MEF and Kodak DCS. It does not turn sensor data into a picture; that is `craft-develop`, a much larger step whose colours and look would differ from Lightroom's.
  - **Measured on the owner's PC** (read-only, six files of each type): DNG previews mostly about 1024 px (one 672, one 1280, one full size), so many DNGs would look soft full screen; ARW 1616 px; CR2 1600 px; NRW full size; NEF 1620 px to full size, including High Efficiency NEF, whose sensor data the library cannot decode. Under `D:\Pictures` and the test folder: 36,950 DNG, 26,904 NEF, 906 ARW, 501 CR2, 70 NRW (and 461 HEIC).
  - **Work:** add the file types; thumbnails and viewer from the preview, turned upright and in the right colour space; camera details and date (check CR3 and RAF); export as JPEG; never write into a RAW; tests.
  - **Decided (owner, 2026-12-24):** RAW files are not scanned by default; people add them per folder with **Scan for RAW**. **To decide:** what to do about soft previews. (Pairs are covered below.)
  - HEIC is not covered by `craft-raw`; `craft-heif` in the same repository is the candidate (not decided for Beta 11).
  - **Pairs (owner, 2026-12-21):** one setting, treat RAW and JPEG together or separately, in the **Tools** menu and as a very visible **Include RAWs** tick box in every thumbnail view, so it can be switched quickly.
    - Decided: the label stays **Include RAWs** (not "Include paired RAWs"). Unticked hides only a RAW that has a JPEG partner; a RAW on its own always shows.
    - Hovering over the tick box explains it. Draft text: "Also show RAW files that have a matching JPEG. A RAW without a JPEG is always shown."
    - To decide: how partners are matched (Pixel names them `...RAW-01.jpg` and `...RAW-02.ORIGINAL.dng`), and what tagging, moving and deleting do to the hidden RAW. Their tags, ratings and captions stay separate.
  - **Thumbnails (owner, 2026-12-21):** RAW and JPEG each get their own, since they can look very different. The RAW's is made from the preview inside it (no development). That preview is whatever the camera or the last program wrote: a Ricoh DNG in the test folder shows a black-and-white preview, apparently from Lightroom's **Update DNG Preview**, beside a colour JPEG. Check that PicCraft notices when a preview is rewritten.
  - **Issues to deal with:**
    - **Soft DNG previews:** at about 1024 px most will look soft full screen. Developing the raw data would be sharp, but would not match Lightroom's colours and look, and is far more work.
    - **Nikon High Efficiency NEF:** the sensor data can't be decoded; the full-size preview still works.
    - **Pairs:** a RAW and its JPEG would otherwise appear twice (see the setting below).
    - **First run:** about 65,000 more photos; roughly two hours of background thumbnail making (estimated from read times), and a larger cache and index. The library can read only the preview's part of a file, which may shorten this.
    - **Not yet checked:** only DNG, NEF, NRW, CR2 and ARW were tried, six files of each; other formats, and camera details from CR3 and RAF, are untested.

## Metadata interoperability

- [ ] **Roadmap for changing files (decided 2026-12-12):** PicCraft stays fully non-destructive until the owner is comfortable with how the beta behaves. Then, in order: (1) write tags, keywords and ratings into the photo files themselves (the XMP and rotation items below are part of this step); (2) photo editing, always saving the untouched original in a hidden folder beside the photo before the first change, similar to Picasa's `.picasaoriginals`. Do not describe PicCraft as "not an editor" in public docs; say it does not change files *at this stage*. The README section "Your photos are not changed" states this plan. Update 2026-12-13: writing into files may wait for version 0.2.

- [ ] **How the photo editor opens and looks (raised by the owner 2026-12-20; design before step 2 above).** Editing should feel as close to Picasa as we can make it, including its layout.
  - **Picasa:** double-clicking a photo opens it in the edit view. There is no separate editor: the editing tabs (Basic Fixes, Tuning, effects) are in a panel on the left, beside the large photo, with a way back to the library.
  - **PicCraft today:** double-clicking opens the Photo Viewer, with the Filmstrip below the photo, the folder sidebar on the left and the Inspector on the right.
  - **Suggested:** put the editing panel inside the Photo Viewer, on the left, where the folder sidebar is now. Double-clicking keeps working as it does, and an **Edit** button shows or hides the panel.
  - **More options for each edit than Picasa (owner, 2026-12-20):** every editing tool should offer more control than Picasa's did, without becoming as complex as the Nik software.
  - **Suggested:** each tool opens as simple as Picasa's, with one click or one or two sliders. A **More options** section, closed to begin with, holds a few extra controls. For example, black and white could add colour filters, contrast and grain; vignette could add size, softness and position. Agree on the list for each tool before building it.
  - **To decide:** whether the panel is open by default, as in Picasa, or only after **Edit**; whether the folder sidebar can stay beside it; whether the Filmstrip stays below or moves above the photo; and a keyboard shortcut. Check a running Picasa 3.9 for the exact layout first.

- [ ] **Include Raw in the thumbnail viewer when RAW reading is available:** show a visible **Include Raw** button so users can add RAW files to the thumbnail view without hunting through a menu. When the set of thumbnails changes, preserve the viewport by anchoring to the top-left thumbnail currently visible and redraw from that anchor, including its ROIs. If the selected image is pushed off-screen by the change, use the row containing the selected image as the fallback anchor and move that row to the top of the visible area. Design and test this carefully with mixed JPEG/RAW folders and changing thumbnail sizes so the view does not jump unexpectedly.

- [ ] **Write corrected tags into files (part of step 1 above; requested 2026-12-13):** when PicCraft saves tags into a photo, it must automatically write the cleaned-up tags, not the faulty originals.
  - Use the same clean-up as reading (`normalize_tag_text`): no invisible control characters, no extra spaces, and no tag repeated with different capitals.
  - Replace the faulty keyword everywhere the photo stores it (XMP `dc:subject`, IPTC keywords, Windows `XPKeywords`). Otherwise the old version comes back on the next read, here or in another program.
  - Test with a photo whose keywords end in a NUL, such as `B&W\0`: after saving, every location holds `B&W` once and the picture data is unchanged.
  - To decide: correct a photo only when it is being saved anyway (suggested), or also offer to correct all affected photos at once.

- [ ] **Hidden PicCraft originals folders, for non-destructive editing (owner, 2026-12-21; later, not now):** before an edit first changes a photo, keep the untouched original in a hidden PicCraft folder beside it. The XMP design must stay compatible: the `.xmp` belongs to the visible photo, and moving, renaming and deleting must treat the photo, its sidecars and its original as one set. A signed photo (C2PA) keeps a valid signature in that original; decide whether the edited copy drops the old signed record or is signed again.

- **RAW and JPEG of one shot can differ (owner, 2026-12-21):** for example, a film recipe keyword on the JPEG only. The XMP design must keep their metadata apart.

- **Lightroom Classic test (2026-12-21, Zf, GR IV and Pixel RAW+JPEG):** keywords go inside JPEGs (XMP and IPTC) and into `photo.xmp` for NEF. A Pixel Ultra HDR JPEG (gain map, Extended XMP) got a `photo.xmp` with `SidecarForExtension=JPG` and was left unchanged. The likely reason is that it carries signed Content Credentials (C2PA), which the other JPEGs lack; writing into such a file would break the signature, so PicCraft should use a sidecar for it too. Files have an `xmpDM:pick` field. In a second round, tags and ratings reached the files without **Save Metadata**, but a Pick flag did not until **Save Metadata** was used, which wrote `xmpDM:pick=1` and `xmpDM:good=true` to the flagged JPEG only. Reject not yet tested. Update DNG Preview put black and white into the DNG's 1024 px preview; a 720 px one stayed in colour. Pixel names its pair `RAW-01.jpg` and `RAW-02.ORIGINAL.dng`, so names don't match. Writing into JPEGs must keep gain maps intact.

- [ ] **Notice outside changes cheaply (owner, 2026-12-21; proposed, awaiting approval):** reread only files whose size or date changed, on the folder watch (including `.xmp`, without a full rescan for edits), when a photo is viewed, when a folder is opened and when PicCraft's window regains focus. No timed polling. Also clear keywords when a file's last one is removed.

### Before Beta 10 is locked down (as of 2026-12-21)

In order. All work so far is on the `Beta10` branch; `main` is unchanged.

1. [ ] **Owner tests** on Windows (checklist below). First close PicCraft and rebuild (`cargo build --release` in `app`): the last build failed because PicCraft was running, so the program on hand lacks the final cleanup safety fix. Use copies of photos in a test folder.
   - [ ] **Differing values pop-up:** change a photo's caption, stars or flag in PicCraft, change the same one differently in Lightroom (save the metadata), then reopen the folder. Try **Keep PicCraft's**, **Use the file's**, **Decide later** (asks again next time) and **Always** (no more asking; reset under Tools > When Files Differ).
   - [ ] **One-sided changes:** a change made only in the other program is taken without asking; one made only in PicCraft stays.
   - [ ] **Interface Size:** choose an offered size and a custom one; restart and check the size and window are kept; Ctrl plus, minus and 0 change the interface, plain plus and minus zoom the photo in the viewer.
   - [ ] **Cache backup:** untick **Include thumbnails** and watch the size change; back up; open the dialog again and check the folder is remembered.
   - [ ] **Clean Up .piccraft.json Files** (after the rebuild): greyed out while a scan runs; progress bar; delete a test photo, run it, and check only that entry is offered; afterwards the previous `.piccraft.json` is in the Recycle Bin; folders whose photo names exist elsewhere start unticked.
   - [ ] **Export with Remove location:** the copy has no GPS; stars and keywords inside the original are still there; the original is unchanged.
   - Already confirmed (2026-12-21): outside star, keyword and Pick changes appear; move, rename and delete take the `.xmp` along.
2. [ ] **Check the subfolders shown under an opened folder** (proposed, awaiting the owner): photos on screen first, the rest in the background; save `file-metadata.json` less often.
3. [ ] Fix the one failing test, `tidies_dots_out_of_a_path` (it expects Mac-style paths; from Beta 9).
4. [ ] **Mac test run:** move, rename, delete with `.xmp` files; cleanup; interface size.
5. [ ] **Release:** screenshots, website revisions page, render the site, installers (see `releases/README.md`).

Two alt-text entries lost with the backup copies deleted by the first cleanup version have no photo left; their text is probably still in the alt-text tool's results file. Nothing to do unless the owner wants them.

Also open: the weekly library check has never been run on GitHub (it is scheduled only once on `main`).

Planned for Beta 11: showing DNG and other RAW files (see Reading DNG and other RAW files).

Left for Beta 11: writing stars, keywords and captions into files and exports; date and location from `.xmp`; pasting photos; a backup of the `.piccraft.json` files; reading each file once; merging the two metadata readers.

- [ ] **Built 2026-12-21, awaiting the owner's test:** rereading only changed files, reading sidecars, and reading stars, Pick and Reject (`app/src/file_meta.rs`). Added the same day: sidecar captions, a pop-up for captions, stars and flags changed on both sides (with **Always**, changed under Tools > When Files Differ), and sidecars moving with moved or renamed photos (a shared one, including an unmarked one beside a RAW, is copied) and going to the Recycle Bin with deleted ones (unless another photo uses it). Still to do: a one-time pass over the whole library (below), checking the subfolders shown under an opened folder (below), and writing.
>>>>>>> 24a7d5312118ee8ccecab4a2faa539b506e62176
- [x] **Sidecars follow their photo:** the owner confirmed on Windows that move, rename and delete take the `.xmp` along (2026-12-21). Still to test on the Mac.
- [x] **Entries left in `.piccraft.json` after deleting (decided 2026-12-21):** they are kept, so a restored photo gets them back, and **Tools > Clean Up .piccraft.json Files** removes them when wanted. Built, awaiting the owner's test.
- [x] **Cache backup without thumbnails (owner, 2026-12-21):** an **Include thumbnails and previews** tick box. Built, awaiting the owner's test.
- First real run of the details scan (2026-12-20, owner's PC): started 20:15, finished about 21:19, so about 64 minutes for about 201,000 photos (about 52 a second). Details were found in 93% of them. `library-index.json` grew from 109.6 MB to 148.8 MB, about twice the estimate.
- [x] The details scan left 14,152 index entries unread (2026-12-21). 180 are photos that no longer exist, and 6 are old copies of entries that were read. About 12,000 are in folders PicCraft no longer lists (an excluded subfolder, or `.picasaoriginals` and other hidden folders).
  - **Fixed:** the other 1,857 were Snagit captures (`.snagx`). The details reader skips them on purpose, but they were never marked as read, so every start counted them again. `read_stored` now returns empty details for them. Confirmed on the owner's PC 2026-12-21: 1,857 stored, 0 unread. Found with the new `freeze.log` lines: the pass now logs photos listed, photos to read, time taken, photos still unread, and why each photo ended (`stored`, `could not read`, and so on), counts only.
- **Weekly library check (built 2026-12-21):** `scripts/check_libraries.py`, run by `.github/workflows/library-check.yml`. GitHub runs it on a schedule only once it is on `main`.

## Beta 9 (published 2026-12-20)

- [x] **Release Beta 9,** with both installers on GitHub.
- [x] Test Open With on Windows with the Beta 9 setup program, installed over Beta 8 (2026-12-20). The owner confirmed it opens photos with PicCraft open and closed, and that an unticked **Show PicCraft in "Open with"** stays unticked when the setup program is run again. Still to check: uninstalling removes PicCraft from **Open with**.
- [x] Open With on Windows: the owner's first try (2026-12-20, soon after PicCraft started) did not open the photo; a later try did. Cause not found. Four opens through the registered entry worked, including with PicCraft minimized. Two sent through the Windows handler list (`IAssocHandler::Invoke`) did not show the photo, but the owner was using PicCraft then and the second test script ended at once, so they prove nothing either way. The owner has since confirmed it works from the right-click menu with PicCraft open and closed. It also works during the startup scan (2026-12-20). Reopen if it happens again.
- [x] **Photo Viewer toolbar overlap (fixed in beta 9: the buttons move to a second row; found 2026-12-14, not new in beta 6):** with the Inspector open in a window about 1280 wide, the zoom controls cover the photo count and file name. Shorten the name, or move the controls, when there isn't room.
- [x] **Setting: folder names to ignore (asked 2026-12-19; done 2026-12-20).** It opens from Tools and from Folder Manager, and the built-in names can be unticked. Let the owner list folder names, such as `_thumbnails`, that PicCraft skips wherever they appear in the watched folders.
  - **Today:** one folder at a time can be left out with **Exclude from Watch List** (`WatchedFolder::excluded`), and a fixed list of names is always skipped (`EXCLUDED_DIR_NAMES` in `app/src/scanner.rs`). Neither lets the owner add a name.
  - **Decided (2026-12-19):** one list for the whole application, not one per watched folder, and wildcards are allowed, such as `*_thumbs`. The window also shows the names PicCraft already skips, so it's clear why a folder is missing.
  - **Expected:** match the whole folder name, ignoring upper and lower case, with `*` standing for any characters, and skip everything inside it. Apply it to both the scan and the live folder watcher, remove photos already in the library when a name is added, and bring them back when it is removed. Nothing on disk changes.
  - **Storage:** a new optional list in `watchedfolders.json`, left out when empty, so existing settings still load.
  - **To decide:** where the application-wide setting goes (the Tools menu is suggested); whether any more names are listed to begin with; and whether the built-in names can be turned off.
- [x] **`originals` folders stay ignored by default (decided 2026-12-20, reversing the decision below).** In the owner's library 164 of them held 2,412 photos, nearly all copies of photos one folder up, made by older Picasa versions. `.picasaoriginals` is ignored too. Anyone can untick either in Ignored Folders.
- [x] **Stop skipping `originals` folders, and skip `.picasaoriginals` (decided 2026-12-19; done, then partly reversed, 2026-12-20).** In `EXCLUDED_DIR_NAMES` (`app/src/scanner.rs`), remove `originals` and add `.picasaoriginals`. This can be done before the ignored folder names setting below.
  - **Why:** the list was copied from Picasa's (`runtime/filters.txt`), so real photos in a folder called "Originals" are missing without a word. `.picasaoriginals` is where Picasa kept the untouched copies of edited photos, which would show up as duplicates.
  - Check both the scan and the live folder watcher, and that photos already in the library from a `.picasaoriginals` folder go away. Add tests for both names, update the skipped folders row in `app/MECHANICS.md`, and tell people in the changelog that photos in "Originals" folders will now appear.

## Beta 8 (published 2026-12-17)

- [x] **Beta 8: Compare limit follows the screen, and drag to select (asked 2026-12-17; done).** `compare::max_photos(screen)` (laptop about 4, 1080p 6, 1440p 10, big 4K up to 12) and `grid_layout` (one row, wrapping into rows only when that makes the photos bigger). Drag-select is `drag_select` in `ui/library_view.rs`. Compare window width now fits its photos.
- [x] **Beta 8: the version number in the title bar, and an update notice there too (asked 2026-12-16; decided: clicking the notice opens the release page on GitHub).** The title bar shows PicCraft's version number. When a newer release is available, the title bar says so as well (see `updates.rs` and **Help → Check for Updates**). Done 2026-12-17: the version shows left of the coffee button in the top row, and the green **Update available** button opens the release page (Help → Check for Updates still opens the instructions window).
- [x] **Beta 8: a Compare button when 2 to 5 photos are selected (asked 2026-12-16; decided).** The button goes in the title bar, so Compare Photos is one click away instead of only in the File menu and the right-click menu. The Compare window now holds two to five photos, always in one row (done 2026-12-16; beta 7 allowed six, in three rows of up to three). The **Compare N Photos** button is in the folder header above the thumbnails, beside Refresh and Open Viewer (done 2026-12-17). Still to do: the website pages, which still say "two to six" until beta 8 is released (`features/viewer.qmd`). The beta 7 video, its Short and the beta 7 post also say six.
- [x] **Beta 8: three more tutorials (asked 2026-12-16; done 2026-12-17).** Beta 7 has four: add folders, rate, pick and reject. Added: **Tags, albums and folders** (`ui/tutorial_organize.rs`), **Add captions and alt text** (`ui/tutorial_captions.rs`) and **Find photos by date, and compare them** (`ui/tutorial_compare.rs`), sharing `ui/tutorial_library.rs`. Their website pages and videos are generated by `export_tutorials_for_the_website`. Still to look at: the narration for the beta 8 video, and the animations on a Windows machine.
- [x] **Beta 8: an empty folder in the Sample Gallery (asked 2026-12-16; done 2026-12-17).** The empty folder is **Drop photos here**, to move photos into and to show the sidebar's **Targets** checkbox. **Reset Sample Gallery** brings it back empty. The old **Unsorted** folder is now **To Organize**.
- [x] **Beta 8: zoom in Compare (asked via the Windows branch, 2026-12-17; done, owner verified it zooms well and quickly).** `ui/compare.rs`: every photo at one `shared_scale`; scroll, `+`/`-`, double-click and drag zoom and pan all photos together; `0`/Fit/Esc; draws the original file once zoomed. The Compare feature text on `features/viewer.qmd` and the beta 8 page already describe it.
- [x] **Compare zoom on the website's feature lists and the Picasa pages (asked 2026-12-17; done).** `features/index.qmd`, the home page, `README.md`, `PICASA_PARITY.md` and `website/picasa.qmd` mention it; no percentage changes. Zoom is shown in the beta 9 **Choose the keepers in Compare** tutorial. Still open, lower priority: an annotated zoom screenshot for the beta 8 page (retake once screenshot capture works again).
- [x] **Beta 8: list view (asked 2026-12-17; done).** **List** button in the header and View → Show as List/Thumbnails. Headings Name, Date, Size, Stars sort, and a second click reverses; they change the same `sort_field`/`sort_reverse` as the Sort box, A-Z button and menu. Not saved between sessions (ask the owner before adding a config setting). Also done: draggable column widths (not saved), Tags heading sorts A-Z then most used within the view (new `SortField::TagsAlpha`/`TagsPopular`), and clicking a tag filters. Left for later: marquee drag-select, folder headings and a Tags/Folder column picker in the list.
- [x] **Beta 8: Copy Photo (asked 2026-12-17; done).** Right-click menus (thumbnails, Photo Viewer) and File → Copy Photo put the picture on the clipboard (`export::copy_image_to_clipboard`, `arboard` crate). Mac checked by the owner, including a rotated photo; Windows not yet checked.
- [x] **Beta 8: exact-star and unrated filters (asked 2026-12-17; done).** `MarksFilter.exactly`; menu choices in Ratings & Flags. The menu itself is not yet checked by the owner.
- [x] **Beta 8: revisions page, website, release notes, version bump (done 2026-12-17).** Release-time: build the installers, add file sizes and SHA-256s, adjust the date, push `main` only when both installers are ready. Both installers are built: macOS DMG on the Mac, Windows setup on the PC (2026-12-17, 8.0 MB, 264 tests passing); size and SHA-256 in `releases/0.1.0-beta.8/RELEASE_NOTES.md`. Released on GitHub 2026-12-17 with both installers.
- [x] **Beta 8: export into the same folder as the photo (asked 2026-12-16; done 2026-12-17).** **Export folder** has a **Same folder as the photo** choice (`ExportFolders.beside`). Names keep the size at the end, and a repeat is numbered `(1)`, `(2)` as before, so nothing is replaced. To do: add it to the beta 8 export screenshot when beta 8's pictures are taken.
- [x] **Picasa comparison and percent-capability scoreboard (2026-12-17):** `PICASA_PARITY.md` in the repo root, and the public page `website/picasa.qmd` (navbar **Picasa**). Tracks 142 in-scope Picasa 3.9 desktop features against the current PicCraft beta (partial counts as half). Headline: about **48%** feature breadth, **80%** of everyday organizing must-haves, about **45%** ready to replace Picasa for a typical user (organizing plus people, light edits, slideshow) and about **68%** for an organizer-only user. Includes PicCraft-only features and a roadmap of what would move the numbers. Recalculate both files when a compared feature ships.

## Beta 7 (published 2026-12-16)

- [x] **Release Beta 7,** with both installers on GitHub.
- [x] **Date range:** the **Dates** panel, filtering, and the one-time scan of dates inside photos.
  - Date used, first found wins: a date in the file name; the date inside the photo; a date in the folder name; the file's modified date.
- [x] **First tutorials,** in the app and on the website.
- [x] **Beta 7: link to the website from the About box** (**Help → About PicCraft**): https://piccraft.dev/. Added 2026-12-14, with a **Licences** button beside it.
- [x] **Animated tutorials and their text on the website** (beta 7): `website/tutorials/`, made by `app/src/ui/tutorial_export.rs`.
- [x] Enroll in the Apple Developer Program, sign with a Developer ID, notarize and staple the macOS DMG so Gatekeeper opens it without the manual "Open Anyway" step; `notarytool` is automated in `scripts/package-macos.sh` (done for beta 7). The "Open Anyway" steps stay in the README and on the website's install page as a fallback for an unsigned DMG.

## Betas 1 to 6 (all published)

- [x] **Betas 1 to 6 are on GitHub,** each with a Windows installer and a Mac DMG.
- [x] **View-only Snagit `.snagx` support (0.1.0-beta.6):** show `.snagx` captures in thumbnails and the viewer, with tags, ratings, flags and captions working as for other photos; never change the file. A `.snagx` is a zip archive: display `thumbnail.png` (despite its name, the full-size picture with annotations). **Never display the other PNG inside**: it is the original capture, without markup, so blurred content is readable there. Needs the `zip` crate. If `thumbnail.png` is missing, report the file under Failed Files rather than fall back. Test with a purpose-made sample containing nothing private. Out of scope: the older `.snag` format, `.snagproj`, editing annotations, and searching the captured text (`metadata.json` `OcrText` may include blurred text). Built 2026-12-13; tested by the owner on the Mac. Still to test on Windows.
- [x] **Expanded built-in Sample Gallery (0.1.0-beta.4):** 37 code-drawn pictures in nested folders with preset tags, ratings, picks, rejects, captions and dates, plus **Reset Sample Gallery**. Demo videos for social media use only the Sample Gallery, so no private folders appear on screen.
- [x] **Sample Gallery as real files (0.1.0-beta.5):** samples live in `~/PicCraft Sample Gallery` and behave like any watched folder; **Tools → Sample Gallery** has Sample Gallery Only, Show and Reset.
- [x] **Albums sidebar resize (beta 5):** the Albums list now keeps its dragged height even when the albums don't fill it, so Watch List no longer moves up. Confirmed by the owner.
- [x] Create a root `releases/` area for tester-facing release pages, download links, change summaries, focused test scenarios, known limitations, checksums, and reusable email copy.
- [x] Document the initial Windows distribution policy: setup installer, not portable; default per-user location `%LocalAppData%\\Programs\\PicCraft`; installer must keep cache and library data outside the executable directory.
- [x] Publish a macOS universal DMG alongside the Windows build for `0.1.0-beta.1` (`scripts/package-macos.sh`, ad-hoc signed, not notarized).
- [x] macOS DMG for `0.1.0-beta.3` built (`releases/0.1.0-beta.3/`), README download links and version updated.
- [x] Build the Windows setup installer for `0.1.0-beta.3` on the PC from `releases/0.1.0-beta.3/PicCraft-0.1.0-beta.3.iss` (built 2026-12-12; checksum in the release notes). Upload both installers to the GitHub Release `v0.1.0-beta.3`.
- [x] Build the Windows setup installer for `0.1.0-beta.4` (`releases/0.1.0-beta.4/`, built 2026-12-12 with no compiler warnings; checksum in the release notes).
- [x] `0.1.0-beta.4` published: the `v0.1.0-beta.4` tag is on GitHub.
- [x] `0.1.0-beta.5` published: the `v0.1.0-beta.5` tag is on GitHub.
- [x] `0.1.0-beta.6` locked on 2026-12-14: release notes, website pages and the Windows installer are done (`releases/0.1.0-beta.6/`). Only fixes for release-blocking problems go in now.
- [x] `0.1.0-beta.6`: macOS DMG built on the Mac (2026-12-14); size and checksum are in the release notes.
- [x] Build the Windows setup installer for `0.1.0-beta.2` (`PicCraft-0.1.0-beta.2-setup.exe`; release notes and tester email updated).

## Website and documentation

- [x] **Document PicCraft's differentiators and limitations**: Updated the root README to identify PicCraft as active-development alpha software, describe the transparent Library Preparation banner, search-aware folder-tree visibility, browsing-first large-library cache, read-only Picasa people import, and non-destructive organization workflows, and state current limitations including performance work, regenerable cache behavior, unsupported proprietary Picasa databases, incomplete editing/album/video/export features, and Windows-focused verification (superseded: macOS build now ships; see CHANGELOG).
- [x] **One-page Quarto website (2026-12-13):** source in `website/`, rendered to `docs/`, covering beta 5 with screenshots, features, install steps and plans. Keep its claims aligned with the README and `CHANGELOG.md` at each release (checklist in `website/README.md`).
- [x] GitHub Pages is on (`main`, `/docs`): https://piccraft.dev/ (moved from `peter.beens.ca/PicCraft/` via `website/CNAME`)
- [x] Add the website address to the GitHub repository page. Done by the owner (2026-12-14).
- [x] **Website: Revisions page and a page for each release (2026-12-14):** `website/revisions/`, covering betas 1 to 6, with annotated screenshots for beta 6. Every later release needs the same; the steps are in `website/README.md` and the rule is in `AGENTS.md`.
- [x] **Website: a page for each main feature (2026-12-14):** all 16 features on `website/features/index.qmd` have their own pages, and the home page's feature list is shortened to match. Live once `beta-7-mac` reaches `main`. The pages for search, people, the viewer and large libraries were checked against the code, not tried by hand in the app.
- [x] **Website: feature the one-file-per-folder design (2026-12-14):** on the home page, under "Your photos stay as they are". Keep it accurate: renaming or moving a photo *outside* PicCraft leaves its notes behind, and other programs don't read this file.
- [x] **Website: Install page (2026-12-14):** `website/install.qmd` covers Windows and Mac installing, updating (from PicCraft or the releases page) and removing.

## AlbumCraft review (2026-12-10)

Reviewed [kbarni/AlbumCraft](https://github.com/kbarni/AlbumCraft/tree/main) at commit `6c868fe` (MIT OR Apache-2.0) as a source of ideas, not as a dependency.

- [x] Do not copy AlbumCraft source as part of this review. Evaluate shared `craft-libs` crates through PicCraft's existing `app/CRAFT_LIBS_AUDIT.md`; AlbumCraft itself already consumes several of those libraries.
- [x] Keep PicCraft's UI and versioned-JSON storage boundaries. No `egui` migration or cache replacement follows from this review alone.
- [x] **Ideas since built PicCraft's own way:** a warm-start photo listing, a structured metadata reader (`craft-metadata`), edits kept as recipes, date filters, albums, GPS, slideshow and collages. The ideas still open are in `app/tasks.md`.
