# PicCraft 0.1.0-beta.7 — beta (draft)

**Release date:** not set  
**Platforms:** Windows x64 and macOS (Apple Silicon and Intel)  
**Status:** beta. **This is a draft: the installers, download links, checksums and date still have to be filled in, and the screenshots made.**

## Download

- **Windows setup installer:** to be added
- **macOS disk image:** to be added (`PicCraft-0.1.0-beta.7-macos.dmg`)
- **macOS signing:** ad-hoc, not notarized, so the first launch needs **Open Anyway**. Copy the first-launch steps from the beta 6 notes.

The installer should not modify the original photo files. PicCraft's cache, indexes and managed metadata are stored separately in the user's application-data locations.

## What changed

[See what's new, with pictures](https://peter.beens.ca/PicCraft/revisions/beta-7.html)

- **Date range:** the **Dates** button shows photos from a year, a month or any stretch of dates. Type them or click them, and Shift-click to take in the years between. A photo's date is the first of: a date in its file name, the date inside the photo, a date in its folder name, or the file's modified date.
  - After updating, PicCraft reads the date inside each photo once, in the background, with a banner showing progress, Pause and Resume.
- **Exports go into one folder.** Copies are saved in an `exports` folder inside the photo's own folder, with the size at the end of the name. The beta 6 "subfolder for each size" checkbox is gone. Use another name, such as `Lightroom`, from **Export folder** in the Export menu or the **Tools** menu, and keep several names to choose from.
- **Export at 100% (full size).** With nothing to apply, the copy is the original file, unchanged; with a rotation, it is saved again at its own size.
- **Fewer empty folders:** a date range or a rating and flag filter now hides folders with no matches when **Folder Tree Visibility** is **Matching folders only**.
- **Help → About PicCraft** links to the website and has a **Licences** button. The installers include the licence and third-party notices.
- **Compare Photos** (File menu or right-click, two to six photos): side by side, drawn at their size compared with the largest, with details and a Delete button under each.
- **Confirm Before Delete** in the Tools menu.
- A **Compare** folder in the Sample Gallery (a half-resolution copy and a crooked-horizon copy).
- **Delete** in the right-click menu (thumbnails and Photo Viewer) and the **File** menu. It asks first and moves the files to the Recycle Bin or Trash.
- The **Marks** menu is now called **Ratings & Flags**, which says what is in it.
- A page on the website for every main feature.

## What to test

- The one-time date scan after updating from beta 6 with a large library: the banner, Pause and Resume, and that the Dates panel fills in.
- Date ranges by typing, by clicking and by Shift-click, and clearing them.
- Matching folders only, with a date range, a rating filter and a flag filter.
- Exporting into `exports`, adding a second folder name, switching between them, exporting twice to see numbered names, and 100% with and without a rotation.

When reporting a problem, include the steps to reproduce it, what you expected, what happened, and the approximate library size.

## Known limitations

- Photos with no thumbnail yet are dated by file name, folder or modified date until their thumbnail is made.
- The Inspector doesn't yet say where a photo's date came from, and Sort by Date and `date:` search don't use the new date yet.
- The beta 6 export-subfolder setting is ignored; copies go into `exports`.

This is preview software. Keep the original photo library and normal backups. Do not treat the PicCraft cache as a backup.
