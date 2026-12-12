# PicCraft 0.1.0-beta.4

**Release date:** 2026-12-12  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Beta

> **Build status:** both installers are built. Ready to publish.
>
> - **Windows:** `PicCraft-0.1.0-beta.4-setup.exe`, 7.3 MB (7,608,144 bytes), SHA-256 `b439bb6304a87afbd5a4483e17326921e8e7f1321c741ff98b6cde94edd48026`. Built on 2026-12-12 from `PicCraft-0.1.0-beta.4.iss` with Inno Setup 6 after `cargo build --release` (154 tests passing, no compiler warnings).
> - **macOS:** `PicCraft-0.1.0-beta.4-macos.dmg`, 16.5 MB (17,321,674 bytes), SHA-256 `81db69e09a51baa5a692fc68066d2f1d405da407662d25a57707b384cba8fbb9`. Universal (Apple Silicon and Intel), ad-hoc signed. Built on 2026-12-12 with `scripts/package-macos.sh` (154 tests passing on the Mac).
>
> Installers are not committed to Git; upload them to the GitHub Release by hand.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.4`
- **Tag:** `v0.1.0-beta.4`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.4
- **Mark as pre-release:** No (the earlier betas were not marked either; Check for Updates works with or without it)
- **Draft first:** save the release as a draft, upload both installers, then publish. The update check ignores drafts, so beta 3 users are only told about beta 4 once both downloads are there.
- **Assets to upload:** `PicCraft-0.1.0-beta.4-setup.exe` (Windows) and `PicCraft-0.1.0-beta.4-macos.dmg` (macOS)
- **Windows download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.4/PicCraft-0.1.0-beta.4-setup.exe
- **macOS download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.4/PicCraft-0.1.0-beta.4-macos.dmg
- **macOS signing:** ad-hoc, not notarized. The first launch is blocked; see **Installing on macOS** below for how to allow it.
- **README:** the version number and both download links point to 0.1.0-beta.4, so they only work once the release is published. Publish soon after pushing.

The Windows setup installs per user to `%LocalAppData%\Programs\PicCraft` without administrator rights, and upgrades an existing 0.1.0-beta.3 installation in place. Because the installer is not code-signed, Windows SmartScreen may show **Windows protected your PC**; choose **More info → Run anyway** only for the file downloaded from the release page. PicCraft does not modify your original photos; its cache, indexes, and managed metadata live in per-user application-data locations.

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft 0.1.0-beta.4 is the fourth public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS. It adds albums, hidden watched folders, much larger thumbnails, and easier management of long watch lists.

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlight: albums

Group photos from any folder into albums without moving or copying a single file. Albums have their own section in the left sidebar, below Tags.

- **Add photos** by right-clicking them and choosing **Add to Album**, or by dragging them onto an album in the sidebar. The menu lists your most recently used albums first, and **New Album...** makes a new one on the spot.
- **Pin your favourite albums** to the Inspector's new **ADD TO ALBUMS** section for one-click adding: right-click an album in the sidebar and choose **Show in Add to Albums panel**.
- **Remove photos** from an album with right-click → **Remove from This Album**. The files are never touched.
- Search, sorting, the Marks filter and tag filters all work inside an album. Albums follow photos you move in PicCraft.

### Highlight: hidden watched folders

Hide a watched folder you don't need day to day. PicCraft keeps scanning it and preparing its thumbnails in the background, but it no longer appears in the folder list, the grid, search or tag counts. Show it again at any time and it's ready instantly, with no rescan.

- Hide or show folders in **Folder Manager**, or right-click a watched folder in the left panel and open the new **Watch List** submenu.
- Add a folder hidden from the start with the **Hidden** checkbox next to **Scan Always / Scan Once**, so its thumbnails are prepared before you ever look at it.
- The sidebar **Watch List** still lists hidden folders, in grey with a "hidden" label.

### Highlight: a Sample Gallery to practise on

The built-in Sample Gallery grows from 8 to 37 pictures, all drawn by PicCraft itself, in folders such as **Travel**, **Garden** and **Celebrations**. They already have tags, star ratings, picks, rejects, captions and dates, so you can try searching, filtering, sorting and tagging before adding a single folder of your own. Change anything you like, then choose **Tools → Reset Sample Gallery** (or right-click the Sample Gallery folder) to put it back the way it shipped. Nothing you do to the sample photos is saved to disk.

### What's new

#### Watched folders

- **Change many folders at once.** In Folder Manager, click a folder to select it, Ctrl-click (Cmd-click on a Mac) or Shift-click to select more, or tick the row checkboxes. A bar then offers **Scan Always**, **Scan Once**, **Hide**, **Show** and **Remove** for all of them.
- **Watch List menu in the folder tree.** Right-click a watched folder and open **Watch List** to switch between **Scan Always** and **Scan Once** (the current one is checked), tick or untick **Hide**, or **Remove from Watch List...**.
- **Adding a folder you already watch tells you what happened.** PicCraft never adds a duplicate. It applies the options you chose, such as showing a hidden folder again or switching it to Scan Once, and the status bar says so.
- **Filter long watch lists.** Type part of a folder name, such as `1975`, in the filter box above the sidebar Watch List or the Folder Manager list.
- **Folder Manager fits on the screen.** With many watched folders, the window used to grow taller than the screen. It now stays on screen and the folder list scrolls.

#### Thumbnails

- **Bigger thumbnails.** The thumbnail slider now goes up to 576 px (it stopped at 288 px), for large monitors. Big thumbnails are drawn from the sharper viewer preview instead of being stretched.
- **Ctrl+scroll to resize.** Hold Ctrl (Cmd on a Mac) and scroll over the thumbnails to make them larger or smaller. On a Mac, a trackpad pinch works too.
- Double-clicking the slider fits every shown photo on screen, now using the full new range. Hover over the slider for a reminder.

#### Fixes

- Closing PicCraft while it is scanning a large library no longer leaves the window frozen.
- The status bar no longer keeps showing the last selected photo's details when nothing is selected, and pressing Delete with nothing selected no longer acts on a leftover photo.

### Installing on Windows

1. Download and run `PicCraft-0.1.0-beta.4-setup.exe`. It installs for your user account only (`%LocalAppData%\Programs\PicCraft`), so no administrator password is needed. An existing earlier beta is upgraded in place, and your tags, albums, cache, and settings are kept.
2. The installer is not yet code-signed, so Windows SmartScreen may show **Windows protected your PC**. Select **More info**, check that the file is `PicCraft-0.1.0-beta.4-setup.exe` downloaded from this page, then select **Run anyway**.

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.4-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. This beta is **not yet notarized by Apple**, so macOS blocks it the first time. Open PicCraft; when macOS says **"PicCraft.app" Not Opened**, click **Done** (not **Move to Trash**).
3. Open **System Settings → Privacy & Security**, scroll down to **Security**, and click **Open Anyway** next to the PicCraft message. Confirm with **Open Anyway**, then enter your password or use Touch ID. On macOS 14 (Sonoma) or earlier, you can instead right-click (or Control-click) PicCraft in Applications, choose **Open**, then click **Open** again.

**Or, if you're comfortable with Terminal**, paste this, press Return, then open PicCraft as usual. It also fixes a message saying the app is "damaged".

```
xattr -dr com.apple.quarantine /Applications/PicCraft.app
```

Only do either of these for a copy downloaded from this page. You may need to do it again after installing a new version.

### Known limitations

- Hiding works on whole watched folders. To hide one subfolder of a watched folder, use **Exclude from Watch List** for now, which also stops it being scanned.
- Albums are manual only; smart albums (saved searches) are planned.
- On high-resolution Mac screens, the largest thumbnail sizes can look slightly soft.
- Scanning a whole drive or home folder can still take many minutes. Folder counts are only final when the "Library preparation" banner finishes.
- Folder and tag counts in the sidebar do not yet reflect the Marks filter, and the Marks filter is not remembered between sessions.
- A saved rotation affects PicCraft only; other programs will not show it. Picasa `.picasa.ini` entries are not moved along with photos.
- A few old GIF files that other programs open may be reported as failed. Very large images (over about 120 megapixels) are skipped by design.
- The macOS build is not notarized. Date-range filtering and a slideshow are not available yet.

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for testers, not for GitHub)

Tick these off on each computer. Start from an installed beta 3, so the first section tests the update itself.

### 1. Updating from beta 3

- [ ] With beta 3 installed and beta 4 published (not a draft), start beta 3. Within a few seconds a green **Update available** button appears at the right end of the menu bar.
- [ ] Click it: the instructions are clear, and the button opens the beta 4 release page, with the right download for this computer.
- [ ] **Help → Check for Updates...** says the same thing.
- [ ] Windows: run `PicCraft-0.1.0-beta.4-setup.exe`. It upgrades beta 3 in place, without asking for an administrator password. Mac: open the DMG and replace PicCraft in Applications.
- [ ] Start beta 4: **Help → About** shows 0.1.0-beta.4, and the green button is gone.
- [ ] Everything from beta 3 is still there: watched folders, tags, ratings, captions, rotations, excluded photos and settings. Thumbnails appear without being rebuilt.

### 2. Sample Gallery

- [ ] The Sample Gallery has subfolders: Landscapes, Architecture, Color Studies, Travel (Lighthouse Trip, City Nights), Garden, Celebrations (Canada Day 2024) and Unsorted, 37 photos in all.
- [ ] Travel → Lighthouse Trip: click the first photo, Shift-click the last. The Inspector shows **Lighthouse (1/6)**. Click **+All**: all six now have the tag.
- [ ] Travel → City Nights: open `City_Night_02` (sideways) and press **Rot R** or **Rot L** to stand it upright. The grid shows it upright too.
- [ ] Search `date:2024-07-01` (the four fireworks), `type:png` (the original eight), `caption:finale` (one photo) and `tag:flowers`.
- [ ] Marks filter: 5 stars shows the best photos; Rejected shows `Lighthouse_05` and `White_Daisies`. Sort by rating works.
- [ ] Garden: the tall photos show as tall tiles, and the viewer shows them upright.
- [ ] Change a few tags, ratings and captions, then **Tools → Reset Sample Gallery**. Everything returns to how it started, including the rotation. Try it from the Sample Gallery folder's right-click menu too.
- [ ] Restart PicCraft: sample changes are gone (they're kept in memory only), and real photos are unaffected.

### 3. Albums

- [ ] Make two albums. Add photos by right-click → **Add to Album** and by dragging onto an album in the sidebar.
- [ ] Pin an album to the Inspector's **ADD TO ALBUMS** section and add a photo with one click.
- [ ] Remove a photo from an album, rename an album, delete one. Restart PicCraft and confirm albums are kept.

### 4. Hidden watched folders

- [ ] Hide one folder, then several at once. They disappear from the tree, the grid, **All Photos** counts, search results and tag counts, but stay in the sidebar Watch List in grey. The preparation banner still finishes their thumbnails.
- [ ] Show them again: photos, tags and ratings reappear at once, with no rescan.
- [ ] Right-click a watched folder → **Watch List**: the current mode is checked, and **Hide** works from here.
- [ ] Add a new folder with **Hidden** ticked: it isn't shown, but its thumbnails are prepared.
- [ ] Add a folder that's already watched and hidden, with **Hidden** unticked: it reappears, and the status bar says it was already in the Watch List and is shown again. Add several at once, some new and some already watched, and read the message.
- [ ] Hide a folder that contains another separately watched folder; the inner one stays visible. Restart PicCraft and confirm hidden folders stay hidden.

### 5. Folder Manager

- [ ] Select folders with click, Ctrl/Cmd-click, Shift-click and the checkboxes. Use the bulk Scan Always, Scan Once, Hide, Show and Remove buttons.
- [ ] Type in the filter box (for example a year). **Select Shown** selects only the folders shown.
- [ ] With a long watch list, the window fits on screen and the list scrolls.

### 6. Thumbnails

- [ ] Drag the slider to the far right: thumbnails reach 576 px. Large tiles sharpen shortly after appearing.
- [ ] Hold Ctrl (Cmd on a Mac) and scroll over the grid: thumbnails resize and the slider moves. On a Mac, pinch too.
- [ ] Double-click the slider in a folder of about 12 photos: they fill the window. Hover over the slider for the tip.

### 7. Closing PicCraft

- [ ] Close PicCraft with the window's close button while it's scanning, for example right after adding a large folder. It closes within a second or two instead of freezing.
- [ ] Afterwards, `shutdown.log` in PicCraft's settings folder lists how long each step took. On Windows that's `%APPDATA%\PicCraft\PicCraft\config`; on a Mac, `~/Library/Application Support/com.PicCraft.PicCraft`.
- [ ] Start PicCraft again: the window position, selected folder and thumbnail size are remembered.

### 8. Carried over from beta 3

- [ ] Windows: right-click photos → **Move to Recycle Bin...**, confirm, and restore them from the Recycle Bin. Try a few hundred at once: progress shows and nothing freezes.
- [ ] The status bar clears when nothing is selected, and Delete with nothing selected does nothing.

When reporting a problem, include the steps, what you expected, what happened, and the approximate library size.
