# PicCraft Project Tasks

This is PicCraft's main task list: releases, decisions, planned features, documentation and testing. Coding tasks, speed work and the numbered feature roadmap (P1 to P3) are in [app/tasks.md](app/tasks.md). Each open task is in one list only.

Both lists have two parts, **Outstanding** and **Finished**. Move a task to **Finished** when it is built. If the owner still has to try it, also list it under **To test**.

Last reviewed: 2027-01-01.

---

# Outstanding

## 1. Left from Beta 13

Each task has a GitHub issue, whose number is after its title. How that works is in [ISSUES.md](ISSUES.md).

### Picasa

- [ ] **Edits made in Picasa but never saved.** They are only in `.picasa.ini`, so PicCraft shows those photos unedited. Cropping and straightening might be carried over; the effects would not match exactly. Not decided.

### Libraries

- **Nothing to do yet: `ttf-parser` (RUSTSEC-2026-0192) and `paste` (RUSTSEC-2024-0436).** Both are no longer maintained and come in through egui, so they wait for an egui upgrade.

## Beta 14 (planned)

Chosen by the owner on 2027-01-01.

- [ ] **Copy edits from one photo to others (owner, 2026-12-31).** (#32) **Copy Edits**, then **Paste Edits** on one or more photos. A small window has one checkbox for each panel that was used (Basic Fixes, Light, Color, Detail, Effects, Frame), and one for crop and straighten, with a few words on what was done. It copies the final settings, not the steps.
  - **Decided (2026-12-31):** crop and straighten have their own checkbox, which starts unticked, because they often suit only one photo.
  - **To decide:** what Paste Edits does with several photos that have edits of their own.
  - Red-eye and retouch are never copied. Raw-only settings (Denoise RAW, the starting look) apply only to RAW files.
  - This also covers the earlier idea of applying a frame or saved effects to several photos at once.
- [ ] **One Settings window (owner, 2026-12-30).** (#25) It touches many menus. The pages and what stays in the menus are in the issue.
  - Keep the settings file as it is. Only where the settings are shown changes.
  - Then update everything that says "Tools → ...": 16 pages in `website/`, the tutorials and the screenshots.
- [ ] **Use the ArtCraft shared libraries as much as possible, and say so (owner, 2026-12-29).** (#15) The owner believes in libraries that are well supported and fixed in one place, because one fix then helps many programs. Being included in ArtCraft's installer would be welcome, but isn't the main reason.
  - Done 2026-12-29: the review in `app/CRAFT_LIBS_AUDIT.md`, and the website's page `website/libraries.qmd`, linked from the footer.
  - Done 2026-12-30: `craft-metadata` reads the camera, date, rotation and people. PicCraft keeps its own code for tags, because it finds more (`DECISIONS.md`). No more comparisons are needed.
  - **Reported to ArtCraft:** `craft-metadata` doesn't read Windows' tags (`XPKeywords`): [craft-libs #13186](https://github.com/storytold/craft-libs/issues/13186), and it skips dates such as `2024-09-30T00:00:00Z`: [craft-libs #13187](https://github.com/storytold/craft-libs/issues/13187). Both posted 2026-12-30. When they are fixed, see if PicCraft's own code for them can go.

## Beta 15 (planned)

Moved from Beta 14 by the owner on 2027-01-01.

- [ ] **Several libraries with one shared set of tags (owner, 2026-12-30; first raised 2026-12-24).** (#26) A library is a named list of watched folders, and people choose which ones to open.
  - **Decided** (see `DECISIONS.md`): several can be open at once, such as 2025 and 2026; a folder can be in more than one; tags and albums are shared by all; renaming a tag renames it in every library.
  - Albums show all their photos, with the ones from closed libraries marked. Smart albums look only in the open libraries.
  - **To decide:** whether search can also look in closed libraries (the 2026-12-24 request mentioned searching everywhere).
  - A photo in two open libraries must be listed once.
  - The settings, saved photo list and tag renaming now assume one library: a rename reaches only folders that are loaded. Changing how settings are saved needs the owner's approval.
- [ ] **Work with photos on drives that aren't connected (owner, 2026-12-30).** (#27) Browse them by their thumbnails, and still tag, rate, flag and caption them. Useful with or without several libraries, and renaming a tag everywhere (#26) depends on it.
  - **Now (from the code, not tried with a real drive):** if a drive is missing when PicCraft checks the folders, its photos leave the library. Their thumbnails are kept. PicCraft can't save tags to a missing drive, and in many places that failure isn't shown.
  - **Needed:** keep the photos listed and marked as not connected; keep changes on this computer until the drive is back, then add them to each folder's `.piccraft.json`.
  - Add only what changed, and never replace the file on the drive: it may have been changed on another computer. Tags from both are combined. If both changed the stars, flag or caption, PicCraft asks which to keep.
  - Recognize the drive itself, because Windows can give it another letter.
  - Editing, exporting, moving, renaming and deleting need the photo, so they stay off, with the reason shown.
  - Tell a missing drive from a deleted folder, so that photos really deleted don't stay listed.
  - Keeping waiting changes needs a new file, so it needs the owner's approval.

## 2. To test

### Beta 14 (owner)

- [ ] **Hold the spacebar to move around a photo:** (#33) zoom in, choose **Retouch** or **Straighten with Lines**, then hold the spacebar and drag. The pointer is a hand, and letting go gives the tool back. Try it on the Mac too. The automated tests cover four tools, typing a space and the slide show's keys, but not the pointer's look.
- [ ] **Import from a real memory card:** (#36) only tried with a pretend card and the automated tests. Choose **File → Import Photos...** and put a card in: it should appear by itself. Import a few RAW+JPEG photos, then open the window again: they should say **In library**. Edit or rename one and look again. Also stop an import halfway, and take the card out during one (use a card whose photos you have elsewhere). Try it on the Mac and on Linux too, where finding the card works differently.
- [x] **Stopping a scan (works, 2027-01-01):** (#35) add a very large folder, such as a cloud drive, and click **Stop and Remove Folder** while it counts. Add it again, close PicCraft during the count and start it: **Stop Scanning** opens the Folder Manager, where the folder can be removed. The photos from before are still listed, not zero.

### Beta 13 (owner)

Everything here is built and passes the automated tests. The owner's tests on the Mac went well (2026-12-31).

- [ ] **The Windows setup file:** install it over Beta 12. **Help → About PicCraft** says 0.13.0 with no build time, its list scrolls in a small window, and a HEIC photo offers PicCraft under **Open with**.
- [x] **Picasa's originals (signed off by the owner, 2026-12-31):** (restoring, moving and deleting tried on Windows; renaming and undo only by the automated tests) edit a photo in the Edit panel that was edited and saved in Picasa. **Show Picasa's Original** shows the untouched photo, the right way up, with the tools off. **Restore Picasa's Original** opens a copy named `_original`; edit it, save it and make a version of it. On a copy of a folder: move a photo to another folder, rename it, undo, and delete one: its file in `.picasaoriginals` goes along each time.
- [x] **A third straightening line (works, 2026-12-31):** in **Straighten with Lines**, draw along two walls and then along the floor.
- [ ] **Paste Picture:** (works on Windows and the Mac, 2026-12-31; Linux is left) right-click a folder after copying a photo from a web page, a screenshot, a picture with transparency, and a file in Finder. Try it on Windows and Linux too. The automated tests don't use the real clipboard.
- [ ] **Buttons above the thumbnails:** make the window narrow with the Inspector open, then select several photos. The title stays readable, and the thumbnails don't move when the selection changes.
- [ ] **HEIC photos:** (opening, editing and exporting work on Windows, and the Mac tests went well, 2026-12-31) let PicCraft scan a folder of iPhone photos, on the Mac and on Windows. Check that they are the right way up, then edit one and export one. PicCraft finds them by itself the next time it checks your folders.
- [ ] **Color profiles:** open an iPhone photo in PicCraft and in Preview, side by side on the same screen. The colors match, also in the thumbnail and in the Edit panel. Then edit one, save it and check it in Preview. If you can, try a Mac with a wide-color screen, such as a MacBook's own.
- [ ] **Open With on Linux:** under **Tools → Open With Options**, type `darktable` without a name and save it, then open a photo with it. Check that **Browse...** starts in `/usr/bin`, on both X11 and Wayland. Ask the Ubuntu Studio user to try it. It has only been tested on a Mac, which starts programs the same way.
- [ ] **Memory while editing:** (fine on Windows, 2026-12-31: four RAWs with Denoise RAW and saving went up to 2.7 GB and always came back to 1.3 to 1.4 GB with the panel closed; the Mac tests went well) open a RAW in the Edit panel, use **Denoise RAW** and the actual-size view, save, then close the panel. Watch PicCraft in Activity Monitor (Task Manager on Windows). It should go back down within a few seconds.
- [ ] **Top toolbar in a narrow window:** its buttons go on two lines when they don't fit on one. Try it with **Sort**, **Dates** and **Ratings & Flags** in use.
- [ ] **Tutorial on correcting colors:** watch it under **Help → Tutorials**.
- [ ] **Photo Viewer in a small window:** **Fit** stays beside **1:1**, also with the Edit panel open.
- [ ] **Reset Sample Gallery:** make versions of a sample photo and of a photo of your own in the gallery, put them in an album and the Photo Tray, then reset. Only the sample's versions should go.
- [ ] **Showcase frame:** a GR IV photo says 28mm, and a Zf photo is as before. Open a photo saved with a frame in Beta 12, and save it again to get the new line.
- [ ] **Build on Windows,** and use PicCraft for a while. (Dates are right, 2026-12-31.) The library updates also changed small Windows parts under saving files and windows, and have only been built and tested on a Mac. Check that dates in the list view, the Inspector and the **Dates** panel are the same as in Beta 12: Windows now uses a time zone list inside PicCraft.
- [ ] **Samsung SRW files,** if anyone has some of their own. Sample files from an NX300, NX300M and NX500 work.

### Left from Beta 12

- [ ] **File and folder windows open in front on Linux.** Try **Add Folders**, **Open With** and the export folder on real Linux, on both X11 and Wayland. Ask the Ubuntu Studio user to try it too.

## 3. Decisions for the owner

- [ ] **Picasa comparison:** the estimated scores in `PICASA_PARITY.md` (typical user 59%, organizer 70%) are the agent's judgment. Check that you agree.
- [ ] **Messages that are never shown (found 2026-12-28).** The code sets `status_message` in many places, such as "Destination folder not found" and "rotated (saved)", but nothing draws it. Decide which ones should appear in the status bar, now that it can show a short note (`status_note`).
- [ ] **What Rescan Folder and Refresh Thumbnails should do (raised by the owner, 2026-12-26; under discussion).**
  - **Today, Rescan Folder** looks for files added, removed or changed, and tries unreadable files again. It skips files whose size and date are the same.
  - **Today, Refresh Thumbnails** makes the thumbnails again, and also rereads keywords, captions and camera details from every photo in the folder and its subfolders. Neither rereads stars or flags from an unchanged file.
  - **The owner's view:** Rescan Folder should be the one that picks up everything inside the files.
  - **Proposal (not decided; don't build it yet):**
    - **Rescan Folder** finds added, removed and changed files, then rereads the information inside every photo in the folder and its subfolders: keywords, captions, stars, flags, date, location and camera details. Good thumbnails are kept.
    - **Refresh Thumbnails** only makes the pictures again.
    - Each gets a one-line hover text that says which of the two it does.
  - **Why they are mixed up now:** keywords, captions and camera details are stored with the thumbnail, so remaking a thumbnail rereads them. Stars and flags are only in `file-metadata.json`, so nothing rereads them. Rescan Folder's file check also covers only the folder itself, not its subfolders.
  - **Cost (estimate):** 15 to 19 ms a photo, so about 20 seconds for 1,000 photos and 5 minutes for 18,000. It would run in the background with a progress bar.
  - **What must not change:** tags, stars, flags and captions set in PicCraft stay, and PicCraft still asks when they differ from the file's.
  - **To settle:** whether Rescan Folder always rereads everything (suggested: yes), and whether **Scan**, for the whole library, stays quick and skips unchanged files (suggested: yes).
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
- [ ] **Better red-eye and retouch.** Both are still basic.
- [ ] **Edit RAW files from their sensor data (later).** Exposure and Temperature work on the finished 8-bit picture now, so they can't bring back highlights the RAW still holds, and Temperature is relative rather than in Kelvin.
- [ ] **Denoise RAW with a trained model (later).** LightCraft can also run a neural network (RawNIND, CC BY 4.0) that is downloaded separately. It needs much larger libraries, so it needs the owner's approval. Denoise RAW could also be faster on a graphics card.
- [ ] **Choose the file format when exporting an edited RAW (owner, 2026-12-24; later).** It is always JPEG now.
- [ ] **Signed photos (C2PA):** a signed photo keeps a valid signature in its saved original. Decide whether the edited copy drops the old signed record or is signed again.
- [ ] **Write rotation into the file (later):** today a rotation made in the viewer (Rot L / Rot R) is saved only in the folder's `.piccraft.json` (`rotation`, quarter turns clockwise) and applied on top of the photo's own EXIF/Picasa orientation when drawing thumbnails, previews, and the viewer; originals and the cached thumbnail files are untouched. When PicCraft starts writing files, set the standard EXIF Orientation tag (and the matching XMP `tiff:Orientation`) so other programs agree, fold the saved rotation into it, then clear the JSON value, and regenerate the cached thumbnail and preview rotated instead of rotating at draw time. Decide first whether lossless JPEG rotation or tag-only is acceptable.
- [ ] **More collage settings (owner, 2026-12-29; for a later version).** Such as the gap around the outside, on its own. Today one Spacing slider sets both that and the gaps between photos (`gap` in `spots`, `app/src/collage.rs`). Ask the owner which other settings they want.

## 5. RAW files

- [ ] **Test more RAW types with real files.** Only NEF, NRW and DNG have been tried in PicCraft. Check camera details and dates from CR3 and RAF in particular.
- [ ] **Remove Kodak KDC and DCR** from `RAW_EXTENSIONS`: `craft-raw` can't read them, so they are never listed.
- [ ] **RAW types that could be added after testing samples:** Leica RWL, older Panasonic/Leica RAW, Sony SR2 and SRF. Sigma X3F, Phase One IIQ and GoPro GPR can't be read.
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
- [ ] **Show the advanced search for the fields ticked in Search Options (owner's reminder, 2026-12-27; release not chosen).** Ticking a field fills the search box, which stays editable, with the same search in advanced syntax, such as `caption:"golden gate"`. This teaches people to write such searches themselves.
  - **Searches must find the same photos as now.** Several ticked fields match with OR, but `field:` words match with AND, so `tag:x caption:x` would find fewer photos. The syntax has no OR yet.
  - **Suggestion, not decided:** add a form for any of several fields, such as `tag,caption:"golden gate"`. With the default fields ticked, leave plain words as they are.
  - `tag:` also finds people, but ticking only **Tags** doesn't, so that case needs an exact equivalent too.
- [ ] **Search by camera details:** prefixes such as `camera:`, `lens:`, `iso:` and `has:gps`, and possibly sidebar filters. The details are already saved. Agree on the prefixes with the owner.
- [ ] **Delete Tag from Library** has no confirmation or undo (found 2026-12-14).
- [ ] **Paste copied photo files with their tags (owner, 2026-12-21):** **Paste Picture** (Beta 13) copies picture files into a folder unchanged, but not their PicCraft tags, stars or `.xmp`. To decide: whether those should come along, and a menu command and `Ctrl+V` besides the right-click menu.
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
- [ ] **Add peter@piccraft.dev as the support email contact (owner, 2026-12-27).** Suggested places: the website's footer and install pages, the README, and PicCraft's Help menu. First send a test message to check that the address receives mail.
- [ ] **Linux install page:** ask the Ubuntu Studio user which version they have, and add it.
- [ ] **Retake `website/assets/images/tagging.webp`** (home page and README), which still shows the Beta 7 window. Fix the library header overlap in section 1 first: the new picture shows it.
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
- [ ] **Linux: choose an Open With program from a list of installed ones (2026-12-27).** Read the list that Linux keeps for its app menus (`.desktop` files), so nobody has to find a program's file.
- [ ] Collect macOS tester feedback (Finder actions, folder-permission prompts, external drives, HiDPI/Retina rendering). Decision: keep the in-window menu bar on macOS rather than a native menu bar, so the Buy Me a Coffee button can stay in it.
- [ ] **Installer questions:** which processors to support, and whether a machine-wide `Program Files` option is needed.
- [ ] **ArtCraft Launcher inclusion (raised 2026-12-19):** ask the ArtCraft team what a community app needs. Likely gaps: MSI and Linux packages. Possible next library: `craft-image-codecs` (export first).

---

# Finished

Newest first. Full details of each release are in [CHANGELOG.md](CHANGELOG.md) and `releases/`. Where an entry says "awaiting the owner's test", see **To test** above.

## Beta 14 (in progress)

- [x] **Hold the spacebar to move around a photo (owner, 2026-12-31; built 2027-01-01, awaiting the owner's test).** (#33) `take_space` in `app/src/app.rs`, and `follow_space` in `app/src/ui/photo_viewer.rs`. While the viewer is open, the spacebar no longer presses a button that has the focus; Enter still does.
- [x] **Import photos from a camera or memory card (owner, 2027-01-01; built the same day, awaiting the owner's test).** (#36) `app/src/import.rs` and `app/src/ui/import_dialog.rs`. It was number 19 in the feature roadmap. Left out, by the owner's choice: phones and cameras that don't show up as a drive. Videos are also left out.
- [x] **A folder scan can be stopped (owner, 2026-12-31; built the same day, signed off 2027-01-01).** (#35) `stop_scan` in `app/src/app.rs`. A folder just added leaves the Watch List; otherwise the Folder Manager opens. Scans of RAW files stop too.

## Beta 13 (published 2026-12-31)

- [x] **Published Beta 13 (2026-12-31).** Both installers, the release notes, the pictures and the website. For the next beta, push `main` before publishing the GitHub Release. This time the release came first, so its tag pointed at the Beta 12 code and had to be moved.
- [x] **Release notes, screenshots and website for Beta 13 (owner, 2026-12-31).** `releases/0.13.0-beta.13/`, `website/revisions/beta-13.qmd`, the Revisions list and the home page. New scenes in `app/src/screenshot_demo.rs` took the pictures. Their sample files were made from the Sample Gallery's own pictures.
- [x] **Windows setup file for Beta 13 (built 2026-12-31).** `releases/0.13.0-beta.13/PicCraft-0.13.0.iss`. It also lists PicCraft under **Open with** for `.heic` and `.heif`. The About box names Beta 13's features. The Mac installer must be built from the same code.
- [x] **The About window fits small screens (found and fixed 2026-12-31).** It was about 1,130 points high, so **Done** and **Licences** were off the screen in most laptop windows. The list of features now scrolls.
- [x] **Beta 12 video on the website (owner, 2026-12-31).** On the Revisions page and the Beta 12 page. In `docs/` since the Beta 13 website was built. It goes live with Beta 13, unless it is put on `main` earlier.
- [x] **The Edit panel stays on screen while PicCraft picks up changed files (built 2026-12-30).** (#24) In `app/src/app.rs`, reading changed files no longer counts as a long task that hides the panel. Exports and full scans still do.
- [x] **A button that closes all sections of the Edit panel (owner, 2026-12-31; built the same day).** (#34) In `app/src/ui/photo_editor.rs`.
- [x] **Straighten with a third line (built 2026-12-31).** (#28) Two lines one way and one the other way.
- [x] **Use the Earlier Original shows the original at once (built 2026-12-30).** (#30) It kept showing the changed photo.
- [x] **Use the originals Picasa kept, for people who switch (built 2026-12-30).** (#9) When Picasa saved an edit, it put the untouched photo in `.picasaoriginals` (`Originals` in older versions).
  - **Built 2026-12-30:** the Edit panel says when Picasa kept an original, **Show Picasa's Original** shows it with the tools off, and **Restore Picasa's Original** copies it beside the photo as `photo_original.jpg`, with the same tags, stars and caption, and opens it. This replaced editing it in place (#29) on 2026-12-31. (#31)
  - **Moving, renaming and deleting:** the original goes along, with the numbered files from later saves. Moving or renaming takes Picasa's note too. Nothing is ever replaced, and if something fails, Picasa's files go back to how they were. The code is in `app/src/saved_edits/picasa.rs`.
  - **Decided (2026-12-29):** read Picasa's originals, but always save PicCraft's own in `.PicCraft`, even when Picasa's folder is there. PicCraft never saves into Picasa's folder.
  - **Decided, moving (2026-12-29):** when a photo is moved, renamed or deleted in PicCraft, its Picasa original goes along.
  - **Where:** on the owner's PC, which has the real Picasa folders. Work on copies.
  - **Found in the owner's library (2026-12-30):** about 4,650 photos have an original of the same name in `.picasaoriginals` or `Originals`. That one is always the untouched photo: after a second save, Picasa calls the one in between `name.1.jpg`. Picasa's `.picasa.ini` in that folder says how it turned the original, so moving a photo must take that note and the numbered files along. An `Originals` folder counts only if that file lists the photo.
- [x] **Show Original always shows the original after saving (built 2026-12-30).** (#23) In `app/src/ui/photo_editor.rs`, the editing thread keeps only the newest request, so an edit could replace the waiting request for the original. The newer request now takes that over (`Waiting::put`). This also made editing tests fail now and then on a busy computer.
- [x] **Linux: easier to add a program to Open With (built 2026-12-30, awaiting a test on Linux).** (#13) In `app/src/platform.rs`: **Browse...** starts in `/usr/bin`, and a hint says that a program's name is enough, then whether it was found on the `PATH`. On every system, an empty name is filled in from the program, a name such as `gimp-2.10` is no longer cut short, and the status bar says when a program can't be started. Flatpak programs are usually not on the `PATH`, so their names aren't found.
- [x] **Memory while editing (built 2026-12-30, awaiting the owner's test).** (#14) Measured with a 26-megapixel RAW: opening the actual-size view, Denoise RAW and a full-size save left 2.7 to 4.0 GB in use after everything was closed, nearly all of it freed memory that macOS kept for PicCraft. Now it is about 0.5 GB, with a peak of 1.7 GB instead of 2.7 to 4.0. `app/src/large_memory.rs` gives large pieces straight back (Mac only). The actual-size view shares the denoised RAW instead of copying it, and saving works in one full-size picture instead of several. The viewer keeps two full-size photos besides those on screen, not 16. The results are identical to the byte, and sliders are as fast. To measure again, in `app`: `PICCRAFT_MEMORY_PHOTO=<a RAW> cargo test --release --locked how_much_memory -- --ignored --nocapture`.
- [x] **Photos with a color profile show their real colors (approved and built 2026-12-29, awaiting the owner's test).** (#21) `app/src/color_profile.rs` converts to sRGB for the screen with `craft-cms`. Edits, saved files and exports keep the photo's own colors and profile. Twelve test photos differ from macOS's conversion by less than 0.5 out of 255 on average, and it takes 16 ms for 12 megapixels. Thumbnails from before are checked when they are next shown, once each. Old RAW thumbnails aren't: none of the 85 RAW files on the owner's Mac has a camera picture with a profile. On the Mac the window is marked as sRGB (`mac_open.rs`). On Windows and Linux, PicCraft doesn't use the monitor's own profile.
- [x] **HEIC photos (approved and built 2026-12-29, awaiting the owner's test).** (#22) `app/src/heic.rs` teaches the `image` library the format with `craft-heif`, so thumbnails, the viewer, Compare, editing and export all use it. All 103 HEIC photos on the owner's Mac open. The Mac installer now offers PicCraft for HEIC files.
- [x] **Tutorial on correcting colors by clicking something white or gray (owner, 2026-12-29; built the same day, awaiting the owner's test).** (#17) `app/src/ui/tutorial_colors.rs`. It uses the same calculation as the Edit panel, so the colors in it are what PicCraft would really make. On the website too, linked from `website/features/edit.qmd`.
- [x] **Toolbar buttons over each other in a narrow window (found and fixed 2026-12-29, awaiting the owner's test).** (#20) The toolbar takes a second line when its two halves don't fit on one.
- [x] **Paste Picture in a folder's right-click menu (owner, 2026-12-29; built the same day, awaiting the owner's test).** (#18) `app/src/paste.rs`. A picture is saved as PNG when it has transparency, or when 2% or more of it is blocks of one exact color; otherwise as JPEG at quality 95. Tried on 9 pictures from cameras and 37 screenshots, all judged correctly. Doubtful ones become PNG, because that loses nothing. The time has hyphens because Windows doesn't allow colons in names.
- [x] **Fit no longer on a line by itself in the Photo Viewer (found and fixed 2026-12-29).** (#19) The Beta 12 test for it never used its small window, because the test helper ignored the size.
- [x] **Wrong photo for a moment after a delete during a search (found and fixed 2026-12-29).** (#16) A search result from an older list of photos is now thrown away and the search is run again (`poll_async_search_results`).
- [x] **Buttons over the folder title in a narrow window (found 2026-12-26; fixed 2026-12-29, awaiting the owner's test).** (#12) `library_view.rs` works out the width of the buttons first, and puts them below the title when both don't fit. Room for **Compare** is always kept, so selecting photos doesn't move the thumbnails.
- [x] **Reset Sample Gallery keeps the original of a moved, edited sample (found and fixed 2026-12-29).** (#10) The edited photo and its original both stay. Originals of samples edited in their own place still go, because the reset puts those back.
- [x] **`chrono` replaced by `jiff` (approved by the owner and done 2026-12-29).** (#11) `craft-libs` already used `jiff`, so there is one date library instead of two. Compared before the switch: 1.2 million times from 1900 to 2100 in each of six time zones read the same, and so did 4,600 written dates. `local_time` in `model.rs` turns a file's time into local time. Windows gets its time zone list built in, because it has none that `jiff` can read.
- [x] **Reset Sample Gallery also removes versions of the samples (found and fixed 2026-12-29).** (#5) `restore` in `app/src/sample_gallery.rs` returns the versions it removed, and `restore_sample_gallery` takes them out of albums and the Photo Tray. Versions of the user's own photos stay.
- [x] **Showcase frame: full-frame focal length (owner, 2026-12-29; built the same day).** (#6) `camera_line` in `photo_details.rs`. Tried on a GR IV JPEG and DNG (28mm) and a Zf NEF (210mm, as before). A virtual version reads the line with the same code. A photo saved with a frame gets the new line at its next save.
- [x] **`craft-libs` moved from `e90ddedd` to `fe1a50a2` (2026-12-29).** (#7) RAW pictures, exported copies and noise reduction are identical to before, byte for byte, for a Zf NEF and a GR IV DNG. Compressed Samsung SRW files now open. Removing the location on export passes its tests.
- [x] **Withdrawn font library replaced (2026-12-29).** (#8) `owned_ttf_parser` 0.25.3 builds only with `ab_glyph` 0.2.33, so both moved. `zip` is now 9.10.1. The note about the warning is gone from the Linux install page.

## Beta 12 (published 2026-12-29)

The owner tested it on the Mac and the PC on 2026-12-29, which covers the entries below marked "awaiting the owner's test", except the Linux file windows.

- [x] **Website checked against the app for the release (owner, 2026-12-29).** Added the Beta 10 and 11 video, the Linux user's feedback and what stays after uninstalling. Corrected the **Add your photo folders** tutorial, which still showed the old pulsing dot, and exporting a RAW/JPEG pair. The Edit panel pictures no longer show the Noise & Texture heading.
- [x] **Startup progress and shorter pauses (owner, 2026-12-28; awaiting the owner's test).** `show_background_check` draws the status bar part. `few_differences` compares the finished scan with the list on screen, and up to 200 differences go through `apply_watch_changes`; more than that, or tags still loading, takes the old way. Folders without photos are now looked for on the scan's own thread. After the tags load, the search index, tag counts and smart album counts are worked out in separate frames.
- [x] **Rotated photos looked squished in the Photo Viewer (reported by the owner, 2026-12-28; fixed the same day, awaiting the owner's test).** The viewer swapped width and height only for its own `rotation_steps`, which is always 0, and not for the rotation saved with the photo.
- [x] **Double-clicking the thumbnail slider could leave photos off screen (reported by the owner, 2026-12-28; fixed the same day, awaiting the owner's test).** The size sat exactly where a column just fits, and the slider's rounding pushed it over. `thumb_size_to_fit_all` now stays 0.05 px under.
- [x] **Freezes when changing folders (reported by the owner, 2026-12-28; fixed the same day, awaiting the owner's test).** `freeze.log` showed up to 13.5 seconds "while painting the window". Sampling the main thread showed nearly all of it in `UiaRaiseStructureChangedEvent`: another program was listening for accessibility events, and AccessKit raises one per changed item. `describe_window_to_screen_readers_only` in `app.rs` turns AccessKit's updates off on Windows unless `platform::screen_reader_running`. Other tools that read the window this way, such as Voice Access, no longer see its buttons. Smart album rules are now parsed once, not once per photo, and `canonical_folder_key` remembers its last answer.
- [x] **Noise & Texture section removed (owner, 2026-12-28).** Noise Reduction and Texture are both under Detail.
- [x] **Community links on the website (owner, 2026-12-28).** r/PicCraft and the YouTube playlist are in every page's footer and in a Community section on the home page. Published from `main` the same day (`cb539bc`).
- [x] **Color Noise Reduction works on blotchy JPEGs (reported by the owner, 2026-12-28; fixed the same day, awaiting the owner's test).** The library measures noise only up to 4 pixels apart, so it took wider blotches for real color, and 100 did hardly more than 25. `blotches_too` in `noise_reduction.rs` raises the color noise estimate with the slider. To try it on a photo, run the ignored test `on_a_real_photo`.
- [x] **Shadows affects only shadows (reported by the owner, 2026-12-28; built the same day, awaiting the owner's test).** It also moved middle grays, and darkening reached light tones. It now ends just past middle gray (`SHADOWS_END` in `photo_edit.rs`). Photos saved with Shadows in an earlier test build change a little the next time they are saved.
- [x] **Maximize the photo, and collapse the left sidebar (owner, 2026-12-28; built the same day, awaiting the owner's test).** For the Beta 12 website: `features/viewer.qmd`, and a picture of a maximized photo.
- [x] **`rating:`, `flag:` and `is:virtual` in the search box (owner, 2026-12-28; built the same day, awaiting the owner's test).** The search box and smart albums read them with the same code (`AlbumRule` in `search_query.rs`). For the Beta 12 website: add them to the table in `features/search.qmd`.
- [x] **Photos deleted from Compare leave the thumbnails (reported by the owner, 2026-12-27; fixed the same day, awaiting the owner's test).** Each delete blocked the window for about 3 seconds in the owner's library: rebuilding the simplified folder tree compared every folder with every watched folder, and the thumbnail index was saved before anything was drawn. A lasting thumbnail could not be reproduced. The freeze log now names this step.
- [x] **Virtual versions (owner, 2026-12-27; built the same day, awaiting the owner's test).** `app/src/versions.rs`; the format is in `app/STORAGE_DESIGN.md`, section 5.4.
- [x] **File and folder windows open in front of PicCraft (reported by an Ubuntu Studio user, 2026-12-27; built the same day, not yet tried on Linux).** `app/src/file_dialog.rs` makes PicCraft's window the owner of every file window on Linux and Windows. Macs are left as they were, because an owner there turns the window into an attached sheet. If Linux has no desktop portal, the fallback, zenity, can't be given an owner.
- [x] **Toy Camera effect (owner, 2026-12-27; built the same day, awaiting the owner's test).** The look of a cheap plastic film camera, on the Art tab. It isn't called Holga, because that is a camera brand. Edits that use it are saved by name like the others, so the file format is unchanged.
- [x] **Readable buttons in Performance Diagnostics (reported by the owner, 2026-12-27; fixed the same day).**
- [x] **DNGs read by Beta 11 are read once more (owner, 2026-12-27; built the same day, awaiting the owner's test).** Beta 11 missed what Pixel phones write at the end of a DNG, and noted the photos as read. The first start of Beta 12 marks DNGs only (`library-index.json` version 7, `file-metadata.json` version 3), and a quiet background pass reads them. Thumbnails are kept, so a DNG that lies on its side with RAW Settings on **Camera** still needs **Refresh Thumbnails**.
- [x] **The Photo Viewer and Inspector describe the file on screen (owner, 2026-12-26; built the same day, awaiting the owner's test).** A pair opens as its JPEG, and the name, format and other details follow the **J / RAW** switch.
- [x] **Camera details of Pixel DNGs (reported by the owner, 2026-12-26; fixed the same day, awaiting the owner's test).** `app/src/tiff_head.rs` finds them wherever the file keeps them, without reading the picture.
- [x] **Sections open at the height of their contents (owner, 2026-12-26; built the same day, awaiting the owner's test).** Inspector and left sidebar, as far as there is room.
- [x] **Ratings & Flags highlights the stars and flag of an open smart album (owner, 2026-12-26; built the same day, awaiting the owner's test).**
- [x] **Caption & Alt Text as its own Inspector section (owner, 2026-12-26; built the same day, awaiting the owner's test).** For the Beta 12 website, retake pictures that show the boxes under Photo Info.
- [x] **Flags in smart album rules (owner, 2026-12-26; built the same day, awaiting the owner's test).** Rules can use `flag:` and combine it with `rating:` and the search words. For the Beta 12 website, add this to `website/features/albums.qmd`.
- [x] **First feedback on saving (owner, 2026-12-26; built the same day, awaiting the owner's test).** The JPEG checkbox is no longer cut off, and is greyed out with Save. **Remove Lines** is gone; double-clicking the Straighten slider undoes lines too. An open smart album shows its rule.
- [x] **Save edits (owner, 2026-12-26; built the same day, awaiting the owner's test).** JPEG and PNG photos are saved in place, with the original in a hidden `.PicCraft` folder. RAWs are never written to: their edits are in `.piccraft.json`, with a finished full-size picture in `.PicCraft` and an optional `_edited.jpg` beside the RAW. History keeps 100 steps. Format: `app/STORAGE_DESIGN.md`, 5.4.
- [x] **Non-destructive frames and framed export (2026-12-24 to 2026-12-26):** built as part of the Edit panel, saved with the other edits, shown in thumbnails and included in exports.
- [x] **A little more margin on a Showcase frame with two lines of text (owner, 2026-12-27; built the same day, awaiting the owner's test).** One letter height more, above and below. Frames with one line are unchanged.
- [x] **Showcase frame and print sizes (owner, 2026-12-25; awaiting the owner's test).**
- [x] **Edit panel, eleventh round (owner, 2026-12-25; awaiting the owner's test).** Exposure and Highlights much gentler near the middle, with Exposure now 3 stops each way. Highlights is worked out before tones are cut off at white, so it recovers detail and Alt shows what Whites still blows out. A Noise & Texture section keeps Noise Reduction and Texture adding up to one amount, after the owner's Lightroom technique. (The owner had that section removed on 2026-12-28: both sliders are under Detail.)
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

## Beta 11 (published 2026-12-26)

- [x] **Published as `v0.11.0`** on GitHub (2026-12-26), with the Windows and Mac installers, and merged to `main`.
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
