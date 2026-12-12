# PicCraft 0.1.0-beta.3

**Release date:** 2026-12-12  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Beta

> **Build status:** both installers are built.
>
> - **macOS:** `PicCraft-0.1.0-beta.3-macos.dmg`, 17.1 MB, SHA-256 `a7d23989e7e0bfc2c8ae3eae96280150e21a6f07300b806d5aeb2ab18f4db303`.
> - **Windows:** `PicCraft-0.1.0-beta.3-setup.exe`, 7.2 MB (7,550,645 bytes), SHA-256 `cea6c80c31b7bdf71571b85aa123f53dd6ddef81c8c8bea5b24c4e2b4774f71d`. Built on 2026-12-12 from `PicCraft-0.1.0-beta.3.iss` with Inno Setup 6 after `cargo build --release` (141 tests passing).
>
> Installers are not committed to Git; upload them to the GitHub Release by hand.

## GitHub Release form values

- **Repository:** `pbeens/PicCraft`
- **Release title:** `PicCraft 0.1.0-beta.3`
- **Tag:** `v0.1.0-beta.3`
- **Target:** `main`
- **Release page:** https://github.com/pbeens/PicCraft/releases/tag/v0.1.0-beta.3
- **Mark as pre-release:** No (the earlier betas were not marked either; Check for Updates works with or without it)
- **Assets to upload:** `PicCraft-0.1.0-beta.3-setup.exe` (Windows) and `PicCraft-0.1.0-beta.3-macos.dmg` (macOS)
- **Windows download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.3/PicCraft-0.1.0-beta.3-setup.exe
- **macOS download URL after upload:** https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.3/PicCraft-0.1.0-beta.3-macos.dmg
- **macOS signing:** ad-hoc, not notarized. First launch needs right-click → **Open** (see the 0.1.0-beta.2 notes for the full steps).
- **README:** the download links, version number, and status line already point to 0.1.0-beta.3, so publish the release before pushing the README.

The Windows setup installs per user to `%LocalAppData%\Programs\PicCraft` without administrator rights, and upgrades an existing 0.1.0-beta.2 installation in place. Because the installer is not code-signed, Windows SmartScreen may show **Windows protected your PC**; choose **More info → Run anyway** only for the file downloaded from the release page. PicCraft does not modify your original photos; its cache, indexes, and managed metadata live in per-user application-data locations.

## GitHub Release description

Copy everything between the **START** and **STOP** lines below (not the lines themselves) into the GitHub Release description field.

**⬇️ START COPYING BELOW THIS LINE ⬇️**

PicCraft 0.1.0-beta.3 is the third public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS. It adds update notifications, power search prefixes, a way to hide or trash photos from the grid, caption search, remembered rotation, an automatic limit on the preview cache, and a better Failed Files window.

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlight: PicCraft now tells you when a new version is out

When PicCraft starts, it quietly asks GitHub whether a newer release exists. If one does, a green **Update available** button appears at the right end of the menu bar; click it for step-by-step install instructions and a button that opens the download page. You can also choose **Help → Check for Updates...** at any time.

The check asks GitHub for the public list of PicCraft releases and sends nothing about you, your computer, or your photos. It stays silent when you are up to date or offline, and PicCraft never downloads or installs anything by itself. To turn the launch check off, untick **Help → Check for updates when PicCraft starts**.

### What's new

#### Search

- **Power search prefixes.** Limit a word to one field with `file:`, `folder:`, `path:`, `tag:`, `people:`, `caption:`, `type:` or `date:`, for example `tag:waterfall type:jpg caption:"golden gate"`. Terms combine with AND, and plain words still use your normal search options. The Search Options pop-up lists the prefixes beside the checkboxes, and prefixes work even when every box is unticked. **Select All** and **Select None** are at the top of that pop-up.
- **Search captions.** The search box now also matches captions (new **Captions** checkbox in the search options, on by default).
- **Better drag and drop during a search.** Dragging a photo no longer expands the whole folder tree; the folder you are in and its subfolders stay available as drop targets, including empty subfolders made in Finder or File Explorer.

#### Organize and clean up

- **Exclude from PicCraft.** Right-click one or more photos and choose **Exclude from PicCraft** to hide them. The files stay exactly where they are. Bring them back with **Restore** under **Folder Manager → Excluded Folders and Photos**.
- **Move to Trash / Recycle Bin.** Right-click photos and choose **Move to Trash...** (**Move to Recycle Bin...** on Windows). PicCraft asks first, then sends the files to the system bin, where you can restore them. Press **Delete** (Windows) or **Cmd+Backspace** (Mac) in the grid or the viewer for the same thing. It is not a permanent delete, runs in the background with a progress message, and makes no Trash sound on a Mac. Tags and ratings stay in the folder's `.piccraft.json`, so they return if you put a file back.
- **Folders named `temp` or `tmp` are scanned.** They used to be skipped automatically. **Folder Manager** now lists what PicCraft skips automatically (`.temp`, `.tmp`, app bundles, cache folders and similar).
- **Rotation is remembered.** Rot L and Rot R in the Photo Viewer now save the rotation for that photo in the folder's `.piccraft.json`, and the grid, viewer, and filmstrip all show it. Your original file is not changed, so other programs still show the photo as it was.

#### Failed files and the cache

- **Failed Files under Tools.** **Tools → Failed Files...** opens the list directly, with a **Retry** button for each file. **Retry All** keeps the window open and the list updates as the retry finishes.
- **Ignore images that are too large to process.** PicCraft skips any image over about 120 megapixels, 32,768 pixels on a side, or 512 MB of decode memory (large TIFF scans are the usual case). They are now reported as "too large" instead of "corrupt", and a checkbox in Failed Files hides them from the list and the count.
- **Preview cache limit.** Viewer previews are kept under a size limit (1 GB by default; choose 500 MB, 1 GB, 2 GB, 5 GB, or Unlimited under **Tools → Cache Maintenance → Preview Cache Limit**). Over the limit, PicCraft removes the previews you opened longest ago, quietly, while you are not using the app. **Thumbnails are never deleted**, so scrolling the grid stays fast. A removed preview is simply rebuilt the next time you open that photo.

### Installing on Windows

1. Download and run `PicCraft-0.1.0-beta.3-setup.exe`. It installs for your user account only (`%LocalAppData%\Programs\PicCraft`), so no administrator password is needed. An existing 0.1.0-beta.2 installation is upgraded in place, and your tags, cache, and settings are kept.
2. The installer is not yet code-signed, so Windows SmartScreen may show **Windows protected your PC**. Select **More info**, check that the file is `PicCraft-0.1.0-beta.3-setup.exe` downloaded from this page, then select **Run anyway**.

### Installing on macOS

1. Open `PicCraft-0.1.0-beta.3-macos.dmg` and drag **PicCraft** onto the **Applications** shortcut.
2. This beta is **not yet notarized by Apple**, so macOS will block the first launch. Right-click (or Control-click) PicCraft in Applications and choose **Open**, then click **Open** again. On macOS 15 (Sequoia) or later, if no Open option appears, try to open PicCraft once, then go to **System Settings → Privacy & Security** and click **Open Anyway** next to the PicCraft message.
3. If macOS says the app is "damaged", run `xattr -dr com.apple.quarantine /Applications/PicCraft.app` in Terminal and open it again.

### Known limitations

- **New on Windows:** Move to Recycle Bin and the update check were written in this release and have had less testing on Windows than on the Mac. Please report any problem.
- Scanning a whole drive or home folder can still take many minutes. Folder counts are only final when the "Library preparation" banner finishes. Exclude folders such as `~/Library` to speed it up.
- Folder and tag counts in the sidebar do not yet reflect the Marks filter, and the Marks filter is not remembered between sessions.
- Captions are not shown under grid thumbnails.
- A saved rotation affects PicCraft only; it is not yet written into the photo's own orientation data, so other programs will not show it.
- Picasa `.picasa.ini` entries are not moved along with photos.
- A few old GIF files that other programs open may be reported as failed. Very large images (over about 120 megapixels) are skipped by design.
- The macOS build is not notarized. Date-range filtering and a slideshow are not available yet. The in-window menu bar is used on macOS (no native Mac menu bar).

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues

**⬆️ STOP COPYING ABOVE THIS LINE ⬆️**

## What to test (for the tester email, not for GitHub)

- Start an older version, such as 0.1.0-beta.2, and confirm the green **Update available** button appears; click it and read the instructions. Try **Help → Check for Updates...** and untick the launch check.
- Right-click photos: **Exclude from PicCraft** (then restore from Folder Manager) and **Move to Trash / Recycle Bin** (confirm the files can be restored from the bin, and that cancelling does nothing). Try both on a multi-photo selection.
- Try power search: `file:`, `folder:`, `tag:`, `caption:`, `type:jpg`, and a combination such as `tag:sunset type:jpg`. Open the Search Options pop-up and check the prefix list, **Select All**, and **Select None**.
- Trash a large batch of photos (hundreds): the status bar should show progress, nothing should freeze, no Trash sound should play on a Mac, and no "Scanning folders" rescan should follow.
- Create an empty subfolder in Finder or File Explorer under a folder with search results and confirm you can drag a photo into it. Check that a folder named `temp` now appears.
- Search for a word that appears in a caption; untick **Captions** in the search options and confirm it stops matching.
- Rotate a photo with Rot L / Rot R, go back to the grid, restart PicCraft, and confirm the rotation is still there.
- Open **Tools → Failed Files...**: use **Retry** on one file and **Retry All** (the window should stay open and update). Tick **Ignore images that are too large to process** if you have large TIFFs.
- Look at **Tools → Cache Maintenance → Preview Cache Limit**; choose 500 MB and browse many large photos in the viewer. Thumbnails should never disappear.
- Everything from beta.2 still applies: +All tagging, ratings and flags, folder sorting and exclusion, fit-all thumbnails, and the quieter preparation banner.

When reporting a problem, include the steps, what you expected, what happened, and the approximate library size.
