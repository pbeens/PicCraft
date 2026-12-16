# PicCraft 0.1.0-beta.7

**Release date:** 2026-12-16 (change this here, in `CHANGELOG.md` and on the website if it's published on another day)  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Beta

> **Build status**
>
> - **Windows:** `PicCraft-0.1.0-beta.7-setup.exe`, 7.9 MB (7,905,991 bytes), SHA-256 `113545d7ac2ca846c5e4571c52a7da3ca693a466a04fdebab5e29a8432e0892d`. Built on 2026-12-16 from `PicCraft-0.1.0-beta.7.iss` with Inno Setup 6 (222 tests passing, no compiler warnings).
> - **macOS:** `PicCraft-0.1.0-beta.7-macos.dmg`, 18.7 MB (18,743,388 bytes), SHA-256 `31cdf7d30bf4ea64c91bbe21ddc79677a8b1609dce1ba343e49d96ea4d55095e`. Built on 2026-12-15 with `scripts/package-macos.sh` (universal, ad-hoc signed, not notarized; 222 tests passing, no compiler warnings).
>
> Installers are not committed to Git; upload them to the GitHub Release by hand.

## Before publishing

1. Build the Windows installer and record it above.
2. Push `main`. This publishes the website, whose download links need the release, so publish the release straight away.
3. Create the release with the values below.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.7`
- **Tag:** `v0.1.0-beta.7`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.7
- **Mark as pre-release:** No (as for earlier betas)
- **Draft first:** save the release as a draft, upload both installers, then publish.
- **Assets to upload:** `PicCraft-0.1.0-beta.7-setup.exe` (Windows) and `PicCraft-0.1.0-beta.7-macos.dmg` (macOS)

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft 0.1.0-beta.7 is the seventh public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS. You can now show photos from a range of dates, export into one folder, compare similar photos, and learn the basics from animated tutorials built into the app.

**[See what's new, with pictures](https://peter.beens.ca/PicCraft/revisions/beta-7.html)** · **[Watch the tutorials](https://peter.beens.ca/PicCraft/tutorials/)**

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlight: PicCraft shows you how

Open **Help → Tutorials** to watch how to add your photo folders, and how to rate, reject and pick photos. Each one explains why first, then shows the steps with a moving pointer. Pause them or play them at half speed. They don't touch your photos.

### Changes

- **Date range.** The **Dates** button shows photos from a year, a month or any stretch of dates. Type them or click them, and Shift-click to take in the years between. A photo's date is the first of: a date in its file name, the date inside the photo, a date in its folder name, or the file's modified date. After updating, PicCraft reads the date inside each photo once, in the background, with a banner showing progress, Pause and Resume.
- **Exports go into one folder.** Copies are saved in an `exports` folder inside the photo's own folder, with the size at the end of the name. The beta 6 "subfolder for each size" checkbox is gone. Use another name, such as `Lightroom`, from **Export folder** in the Export menu or the **Tools** menu.
- **Export at 100% (full size).** With nothing to apply, the copy is the original file, unchanged; with a rotation, it is saved again at its own size.
- **Compare Photos** (File menu or right-click, two to six photos): side by side, drawn at their size compared with the largest, with details and a Delete button under each.
- **Delete** is in the right-click menu (thumbnails and Photo Viewer) and the **File** menu. **Tools → Confirm Before Delete** turns the question off. Deleted photos still go to the Recycle Bin or Trash.
- **Marks is now called Ratings & Flags.**
- **Copy** button in the Alt Text window.
- The green "library preparation complete" bar counts down before it hides.
- A **Compare** folder in the Sample Gallery.
- **Help → About PicCraft** links to the website and has a **Licences** button. The installers include the licence and third-party notices.
- Fixed: a date range or a rating and flag filter now hides folders with no matches when **Folder Tree Visibility** is **Matching folders only**.
- Fixed: rescanning removes subfolders that were deleted outside PicCraft.
- Fixed: empty subfolders are listed for every watched folder, so you can drag photos into them.
- Fixed: after **New Subfolder**, the parent folder stays selected.

### Installing on Windows

1. Download `PicCraft-0.1.0-beta.7-setup.exe` from this page and open it.
2. Windows will probably show a blue **Windows protected your PC** message, because this beta is not yet code-signed. The only button you'll see at first is **Don't run**. Click the **More info** link instead.
3. Check that the app name shown is `PicCraft-0.1.0-beta.7-setup.exe`, then click **Run anyway**, which now appears.
4. Follow the installer's steps. PicCraft installs for your user account only, so no administrator password is needed.

If you have an earlier beta, this one replaces it and keeps your tags, albums, cache and settings.

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.7-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. This beta is **not yet notarized by Apple**, so macOS blocks it the first time. Open PicCraft; when macOS says **"PicCraft.app" Not Opened**, click **Done** (not **Move to Trash**).
3. Open **System Settings → Privacy & Security**, scroll down to **Security**, and click **Open Anyway** next to the PicCraft message. Confirm with **Open Anyway**, then enter your password or use Touch ID. On macOS 14 (Sonoma) or earlier, you can instead right-click (or Control-click) PicCraft in Applications, choose **Open**, then click **Open** again.

**Or, if you're comfortable with Terminal**, paste this, press Return, then open PicCraft as usual. It also fixes a message saying the app is "damaged".

```
xattr -dr com.apple.quarantine /Applications/PicCraft.app
```

Only do either of these for a copy downloaded from this page. You may need to do it again after installing a new version.

### Known limitations

- Photos with no thumbnail yet are dated by file name, folder or modified date until their thumbnail is made.
- The Inspector doesn't say where a photo's date came from, and Sort by Date and `date:` search don't use the new date yet.
- The beta 6 export-subfolder setting is ignored; copies go into `exports`.
- Tags, captions and alt text are saved beside your photos, not in the photo files, so other programs don't see them yet.
- The Ratings & Flags filter is not remembered between sessions.
- Scanning a whole drive or home folder can still take many minutes.
- A few old GIF files may be reported as failed. Very large images (over about 120 megapixels) are skipped by design.
- The macOS build is not notarized.

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for testers, not for GitHub)

Start from an installed beta 6.

- [ ] Update to beta 7: watched folders, albums, tags and settings are still there, and **Help → About** shows 0.1.0-beta.7.
- [ ] The one-time date scan with a large library: only its banner shows, never the Library preparation banner, Pause and Resume work, and the Dates panel fills in.
- [ ] Date ranges by typing, clicking and Shift-click. **Matching folders only** with a date range, a rating filter and a flag filter.
- [ ] Export into `exports`, add a second folder name, switch between them, export twice to see numbered names, and 100% with and without a rotation.
- [ ] Compare two to six photos and delete one. Delete from the right-click menu and the File menu, with Confirm Before Delete on and off.
- [ ] Watch all four tutorials at normal speed. Check that nothing overlaps and the arrows point where they say.
- [ ] Delete a subfolder outside PicCraft, then rescan. Make an empty folder, then look for it in the sidebar.
