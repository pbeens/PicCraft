# PicCraft 0.1.0-beta.6

**Release date:** 2026-12-14 (change this here, in `CHANGELOG.md` and on the website if it's published on another day)  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Beta

> **Build status:** both installers are built and ready to upload.
>
> - **Windows:** `PicCraft-0.1.0-beta.6-setup.exe`, 7.4 MB (7,785,227 bytes), SHA-256 `922907242d3ce9e3a5c9dbcedc28e2c8afbdb5ec2af6b195e7af5f8820cc32df`. Built on 2026-12-14 from `PicCraft-0.1.0-beta.6.iss` with Inno Setup 6 (195 tests passing, no compiler warnings).
> - **macOS:** `PicCraft-0.1.0-beta.6-macos.dmg`, 17.2 MB (17,990,732 bytes), SHA-256 `45185c7f93b16c38b0d960971b4e63f42114cb5dd0e18417121d3ae4dec2787e`. Built on 2026-12-14 with `scripts/package-macos.sh` (universal, ad-hoc signed, not notarized; 195 tests passing).
>
> Installers are not committed to Git; upload them to the GitHub Release by hand.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.6`
- **Tag:** `v0.1.0-beta.6`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.6
- **Mark as pre-release:** No (as for earlier betas; Check for Updates works either way)
- **Draft first:** save the release as a draft, upload both installers, then publish. The update check ignores drafts, so beta 5 users are only told about beta 6 once both downloads are there.
- **Assets to upload:** `PicCraft-0.1.0-beta.6-setup.exe` (Windows) and `PicCraft-0.1.0-beta.6-macos.dmg` (macOS)
- **Website and README:** both already say 0.1.0-beta.6 and link to its downloads. `main` has been pushed and the website is served from `/docs`, so those links will not work until the release is published.

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft 0.1.0-beta.6 is the sixth public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS. You can now rename photos, export smaller copies, see your Snagit captures, and choose how photos in subfolders are shown.

**[See what's new, with pictures](https://peter.beens.ca/PicCraft/revisions/beta-6.html)**

New to PicCraft? The [PicCraft website](https://peter.beens.ca/PicCraft/) has [screenshots](https://peter.beens.ca/PicCraft/#screenshots), a [tour of the features](https://peter.beens.ca/PicCraft/features/) and [install help with pictures](https://peter.beens.ca/PicCraft/install.html).

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlight: see your Snagit captures

`.snagx` files now show in thumbnails and the viewer, with their arrows, text and blurring, and you can tag, rate, caption and sort them like other photos. PicCraft only views them: it can't edit annotations, search the text inside a capture, or open the older `.snag` format. If a capture is in a **Scan Once** folder, scan that folder again to see it.

### Changes

- **Rename photos.** Right-click a photo and choose **Rename...**, choose **File → Rename Photo...** from the main menu, or press F2 (Fn+F2 on a Mac). Select several to give them one name with numbers, such as Trip 001 and Trip 002. This renames the files on your drive; tags, ratings, captions and albums stay with them. Ctrl+Z (Cmd+Z on a Mac) undoes it.
- **Export resized copies.** Right-click one or more photos, or open the **File** menu, then choose **Export** and pick a size from 640 to 3840 px. Copies are saved beside the originals with the size in the name, or in a subfolder such as `1200 px` if you tick the checkbox at the top of the export menu. File Explorer or Finder then opens to show them. Tags, ratings, captions and other details go with the copy. Originals are never changed. Location details saved by your camera or phone stay in the copy, so keep that in mind before sharing.
- **Include subfolders, or not.** Untick **Include subfolders** above the thumbnails to see only the photos directly in a folder. It's also in the View menu, and PicCraft remembers your choice.
- **Group by folder.** When subfolders are included, tick **Group by folder** to see each folder's photos under its own heading, sorted within that folder. Untick it to sort everything together, for example to see a whole year's photos by date across all its folders.
- **Click an empty spot to unselect.** Clicking between or below the thumbnails unselects all photos.
- **Alt text.** Describe a photo for people who can't see it, in a new box below the caption in the Inspector. Click **Pop Out** for a larger window. It's saved beside your photos with your tags and captions, not in the photo files.
- **The sidebar counts follow the Marks filter.** Turn on a star or flag filter and each folder shows how many of its photos match, for example (3/6). Tag counts follow too.
- **Album counts follow searches and filters**, for example (2/8). Every album stays listed, so you can still add filtered photos to it.
- **New albums include your selection.** Select photos, then click **+ New Album...** in the sidebar, and they're added to it.
- **Moving photos always keeps their tags.** Tags, ratings, flags and captions now go with a moved photo every time; the checkbox to leave them behind is gone.
- **Search Options start fresh.** Each time PicCraft starts, search looks in the default fields, so a narrowed search from last time can't hide results.
- **Jump to a tag by typing.** Click a tag in the sidebar, then press B to go to the first tag that starts with B. Press B again for the next, or type more letters. Click a photo to go back to rating with the keyboard.
- **A wider Inspector.** Drag its left edge to make it up to half the width of the window.
- Fixed: the Add tag box stays in sight when a photo has many tags, and a line above it says how many tags are out of sight. Click it to make room for them all.
- Fixed: scrolling quickly through a big folder shows far fewer "Loading..." thumbnails, especially when you scroll back up.
- Fixed: thumbnails no longer overlap the heading with the folder's name and path.
- Fixed: a tag could be listed twice with the same name, because some programs add an invisible character to the keywords they save in photos.
- Fixed: clicking a photo now always scrolls the sidebar to its folder, even if you're already viewing that folder and it's out of sight.
- Fixed: the scroll bar no longer flashes when you point at the edge of a side panel, and the edge is easy to grab.
- Fixed: if a folder's saved tags file is damaged, PicCraft now keeps a copy of it instead of overwriting it.
- Fixed: the Marks filter updates when saved ratings finish loading after you turn it on.

### Installing on Windows

1. Download `PicCraft-0.1.0-beta.6-setup.exe` from this page and open it.
2. Windows will probably show a blue **Windows protected your PC** message, because this beta is not yet code-signed. The only button you'll see at first is **Don't run**. Click the **More info** link instead.
3. Check that the app name shown is `PicCraft-0.1.0-beta.6-setup.exe`, then click **Run anyway**, which now appears.
4. Follow the installer's steps. PicCraft installs for your user account only, so no administrator password is needed.

If you have an earlier beta, this one replaces it and keeps your tags, albums, cache and settings.

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.6-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. This beta is **not yet notarized by Apple**, so macOS blocks it the first time. Open PicCraft; when macOS says **"PicCraft.app" Not Opened**, click **Done** (not **Move to Trash**).
3. Open **System Settings → Privacy & Security**, scroll down to **Security**, and click **Open Anyway** next to the PicCraft message. Confirm with **Open Anyway**, then enter your password or use Touch ID. On macOS 14 (Sonoma) or earlier, you can instead right-click (or Control-click) PicCraft in Applications, choose **Open**, then click **Open** again.

**Or, if you're comfortable with Terminal**, paste this, press Return, then open PicCraft as usual. It also fixes a message saying the app is "damaged".

```
xattr -dr com.apple.quarantine /Applications/PicCraft.app
```

Only do either of these for a copy downloaded from this page. You may need to do it again after installing a new version.

### Known limitations

- Tags, captions and alt text you add in PicCraft go with exported copies, but they're saved beside the copy, so other programs don't see them yet.
- Hiding works on whole watched folders. To hide one subfolder of a watched folder, use **Exclude from Watch List** for now, which also stops it being scanned.
- The Marks filter is not remembered between sessions.
- Scanning a whole drive or home folder can still take many minutes. Folder counts are only final when the "Library preparation" banner finishes.
- A saved rotation affects PicCraft only; other programs will not show it. Picasa `.picasa.ini` entries are not updated when photos are moved or renamed.
- In a smaller window with the Inspector open, the Photo Viewer's zoom controls can cover the file name.
- A few old GIF files that other programs open may be reported as failed. Very large images (over about 120 megapixels) are skipped by design.
- The macOS build is not notarized. Date-range filtering is not available yet.

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for testers, not for GitHub)

Start from an installed beta 5, so the first section tests the update itself.

### 1. Updating from beta 5

- [ ] With beta 5 installed and beta 6 published (not a draft), start beta 5: the green **Update available** button appears and opens the beta 6 release page.
- [ ] Windows: run the setup; it upgrades in place. Mac: open the DMG and replace PicCraft in Applications.
- [ ] **Help → About** shows 0.1.0-beta.6. Watched folders, albums, tags and settings are all still there.

### 2. Snagit captures

- [ ] Put a few real `.snagx` files in a watched folder. They show with their annotations in the thumbnails and the viewer, and anything blurred stays blurred.
- [ ] Tag, rate and caption one, then open it in Snagit: nothing in it has changed.

### 3. Rename

- [ ] Rename one photo from the right-click menu, the **File** menu and with F2 (Fn+F2 on a Mac). Its tags, rating and albums stay with it.
- [ ] Rename several at once, then undo with Ctrl+Z (Cmd+Z on a Mac).
- [ ] Try a name that's already in use: it's refused.

### 4. Export

- [ ] Export one photo and several, with the subfolder checkbox off and on. File Explorer or Finder opens with a copy selected.
- [ ] The copies have their tags, rating and caption in PicCraft, and the originals are unchanged.

### 5. Folders, counts and selection

- [ ] Turn **Include subfolders** and **Group by folder** on and off. Restart: the choices are kept.
- [ ] Set a star filter: the folder, tag and album counts change. Clear it: they go back.
- [ ] Select several photos and click an empty spot: all are unselected. Clicking away from an open menu keeps the selection.

### 6. Alt text and tags

- [ ] Add alt text in the Inspector and in the **Pop Out** window. Restart: it's kept.
- [ ] Choose a photo with many tags: the **Add tag** box is in view, and clicking "more below" makes room for the tags.

When reporting a problem, include the steps, what you expected, what happened, and the approximate library size.
