# PicCraft 0.11.0 (Beta 11): draft

**Status:** In development. Only the RAW section is written so far. Fill in the rest from `releases/RELEASE_TEMPLATE.md` before release.

The text below is for people who use PicCraft. Use it in the GitHub Release description and on the website (see the checklist in the root `tasks.md`).

## RAW files: you choose which folders

PicCraft can now show camera RAW files, such as DNG, NEF, CR3 and ARW. It doesn't look for them until you ask. RAW files are large and take longer to check than JPEGs, so leaving them out keeps the first scan of your library quick. You can add RAW files later, one folder at a time.

### Add the RAW files in a folder

If you open a folder that has RAW files PicCraft hasn't added yet, a **Scan for RAW** button appears above the thumbnails. Click it.

You can also do this for any folder without opening it:

1. In the folder list, right-click the folder.
2. Choose **Scan for RAW**. It's greyed out if the folder and its subfolders have no RAW files.

PicCraft checks that folder and its subfolders, and shows its progress. The rest of your library isn't scanned again.

### What happens afterwards

- **PicCraft remembers the folder.** You don't need to repeat this each time you start PicCraft. RAW files that haven't changed aren't read again. If the scan finds no RAW files, there is nothing to remember, and the button appears if you add some later.
- **New RAW files** added to that folder appear after PicCraft next starts, or when you right-click the folder and choose **Rescan Folder** or **Scan for RAW**.
- **Other folders** keep showing only ordinary photos until you choose **Scan for RAW** for them.
- **Your RAW files are never changed** by scanning them.

### Take RAW files out again

Right-click the folder and choose **Stop Including RAW**. The RAW files in that folder and its subfolders disappear from PicCraft, which then has fewer files to check and fewer thumbnails to make. The files stay on your computer, and their tags and ratings are kept. Choose **Scan for RAW** to bring them back.

If the command is greyed out, RAW files were added from a folder further up. Hover over the command to see which one, then right-click that folder.

### If a RAW file isn't showing

Its folder probably hasn't been scanned for RAW yet. Right-click the folder and choose **Scan for RAW**.

### RAW and JPEG versions of the same photo

Turn on **Pair RAW/JPEG** above the thumbnails, or in the **Tools** menu, to show both files as one thumbnail with a **J+RAW** badge. Tags, ratings, flags and deletion then apply to both files, and PicCraft always asks before deleting a pair. A RAW or JPEG without a partner still appears by itself.

The checkbox is greyed out when no RAW files are listed in the folder. If the folder has some that haven't been added, you'll see the **Scan for RAW** button there instead.
