# PicCraft 0.1.0-beta.8

**Release date:** 2026-12-17 (change this here, in `CHANGELOG.md` and on the website if it's published on another day)  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Beta

> **Build status**
>
> - **Windows:** `PicCraft-0.1.0-beta.8-setup.exe`, 8.0 MB (8,000,624 bytes), SHA-256 `39e3c6158d9ce17f528d5a40690746d92d8bbcea2ea140cd2de237f7c8d3b201`. Built on 2026-12-17 from `PicCraft-0.1.0-beta.8.iss` with Inno Setup 6 (264 tests passing, third-party notices up to date: 250 crates). Not code-signed.
> - **macOS:** `PicCraft-0.1.0-beta.8-macos.dmg`, 19.0 MB (19,023,222 bytes), SHA-256 `bc5d52b547d27de0fcd649ec7068d999389209631b74fb4b7d44344b3532c164`. Built on 2026-12-17 with `scripts/package-macos.sh` (universal, signed with a Developer ID, notarized by Apple and stapled; `spctl` reports "Notarized Developer ID"; 264 tests passing).
>
> Installers are not committed to Git; upload them to the GitHub Release by hand.

## Before publishing

1. ~~On the Windows PC: build the release executable, check the third-party notices, compile the installer and record its size and SHA-256.~~ Done 2026-12-17 (see the build status above and `PicCraft-0.1.0-beta.8-setup.exe.sha256`).
2. `main` is already pushed, so the website already says Beta 8 and its download links need the release. Publish the release straight away.
3. Create the release with the values below.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.8`
- **Tag:** `v0.1.0-beta.8`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.8
- **Mark as pre-release:** No (as for earlier betas)
- **Draft first:** save the release as a draft, upload both installers, then publish.
- **Assets to upload:** `PicCraft-0.1.0-beta.8-setup.exe` (Windows) and `PicCraft-0.1.0-beta.8-macos.dmg` (macOS)

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft 0.1.0-beta.8 is the eighth public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS. You can now play a fullscreen slideshow, see your photos as a sortable list, zoom in on several photos at once in Compare, copy a photo to the clipboard, and choose where PicCraft keeps its cache.

**[See what's new, with pictures](https://peter.beens.ca/PicCraft/revisions/beta-8.html)** · **[Watch the tutorials](https://peter.beens.ca/PicCraft/tutorials/)**

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlights

- **Slideshow.** **View → Slideshow** plays the selected (or all visible) photos fullscreen. Space pauses, the arrow keys step, Esc exits, and the controls bar sets 3, 5, 8 or 10 seconds and Loop.
- **List view.** Click **List** above the thumbnails to see rows with a picture, name, tags, date, size and stars. Click a heading to sort and again to reverse; the Sort box and A-Z button follow. The Tags heading sorts A to Z, then most used. Drag the heading edges to resize columns, and click a tag to filter by it.
- **Compare zoom.** Scroll, press `+` and `-`, or double-click to zoom, and drag to look around. Every photo zooms and moves together, drawn from the original files, so you can check the same spot in each. Compare also holds as many photos as your screen can show (up to twelve), and has its own button above the thumbnails.
- **Copy Photo** puts the picture on the clipboard, from the right-click menus and the File menu.
- **Drag to select** thumbnails with a box, and **move through them with the keyboard**.
- **Choose where the cache lives**, and move an existing cache (Tools → Cache Maintenance).
- **Filter by exactly one star, or by unrated**, in Ratings & Flags.
- **Export into the same folder as the photo.**
- **Eight tutorials** under Help → Tutorials, four of them new.
- **Live updates work in more places.** New and deleted photos now appear on their own, including in OneDrive folders and while PicCraft sits idle.

### More changes

- The version number shows at the top right, and the green **Update available** button opens that release on GitHub.
- The Sample Gallery's "Unsorted" folder is now **To Organize**, and a new empty **Drop photos here** folder is for practising drags. Use **Reset Sample Gallery** to get both.
- A **Sample Gallery Only** box shows in the header while that option is on; untick it to turn the option off.
- When a filter hides every photo in a folder, the view says so and offers **Clear Filters**.
- Fixed: a folder no longer vanishes from the sidebar when you delete its last photo.
- A new clipboard library (arboard) is included; its licence is in the third-party notices.

### Installing on Windows

1. Download `PicCraft-0.1.0-beta.8-setup.exe` from this page and open it.
2. Windows will probably show a blue **Windows protected your PC** message, because this beta is not yet code-signed. The only button you'll see at first is **Don't run**. Click the **More info** link instead.
3. Check that the app name shown is `PicCraft-0.1.0-beta.8-setup.exe`, then click **Run anyway**, which now appears.
4. Follow the installer's steps. PicCraft installs for your user account only, so no administrator password is needed.

If you have an earlier beta, this one replaces it and keeps your tags, albums, cache and settings.

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.8-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. Open PicCraft from Applications. It is signed and notarized by Apple, so macOS only asks you to confirm that you want to open an app downloaded from the internet. Click **Open**.

### Known limitations

- PicCraft does not edit photos or play videos yet.
- The Windows installer is not code-signed, so SmartScreen may warn the first time.
- The List and Thumbnails choice and the list's column widths are not remembered after you close PicCraft.
- The list does not yet support drag-selecting with a box, folder headings when photos are grouped by folder, or choosing which columns to show.
- Comparing several large photos zoomed in uses a lot of memory, because each original is loaded in full.
- Tags, captions and alt text are saved beside your photos, not in the photo files, so other programs don't see them yet.
- The Ratings & Flags filter is not remembered between sessions.
- Scanning a whole drive or home folder can still take many minutes.
- A few old GIF files may be reported as failed. Very large images (over about 120 megapixels) are skipped by design.

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for testers, not for GitHub)

Start from an installed beta 7.

- [ ] Update to beta 8: watched folders, albums, tags and settings are still there, and **Help → About** shows 0.1.0-beta.8.
- [ ] Play a slideshow and end it with Esc. Pause with Space, step with the arrows, change the time and Loop.
- [ ] Switch to List. Click each heading to sort and click again to reverse, and check the Sort box and A-Z button follow. Drag a heading edge to resize. Click a tag to filter, and check the sidebar scrolls to it.
- [ ] Compare: select as many photos as your screen allows, zoom with the wheel, `+`, `-` and double-click, drag to pan, press `0`, and close with Esc. Check the Compare button greys out when too many are selected.
- [ ] Right-click a photo, choose Copy Photo, and paste it into another program. Try a photo that PicCraft has rotated.
- [ ] Drag a box over thumbnails, and move through them with the arrow keys, Home, End and Page Up and Down.
- [ ] Move the cache to another drive, and check the old files are removed only after everything copied.
- [ ] Ratings & Flags: one star only ("Only this rating, not higher"), and Unrated.
- [ ] Export with **Same folder as the photo**.
- [ ] Put a folder inside OneDrive (or similar) on the Watch List, add and delete photos from another program, and check they appear and disappear without touching PicCraft.
- [ ] Watch all eight tutorials at normal speed on Windows. Check that nothing overlaps and the arrows point where they say.
- [ ] Delete the last photo in a folder and check the folder stays in the sidebar.
