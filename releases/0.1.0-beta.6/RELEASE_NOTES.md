# PicCraft 0.1.0-beta.6

**Release date:** not set  
**Platforms:** Windows x64 and macOS 11+ (universal: Apple Silicon and Intel)  
**Status:** Draft, in development

This is an early draft. Before publishing, add the installer sizes and checksums, the GitHub form values, the install instructions and the tester checklist (see the [beta 5 notes](../0.1.0-beta.5/RELEASE_NOTES.md)).

## GitHub Release description (draft)

PicCraft 0.1.0-beta.6 is the sixth public beta of an independent, Picasa-inspired photo organizer and viewer for Windows and macOS.

This release is intended for beta testing and feedback. It is not production-ready software. Keep your original photo library and normal backups, and do not treat PicCraft's cache as a backup.

### Highlight: see your Snagit captures

`.snagx` files now show in thumbnails and the viewer, with their arrows, text and blurring, and you can tag, rate, caption and sort them like other photos. PicCraft only views them: it can't edit annotations, search the text inside a capture, or open the older `.snag` format. If a capture is in a **Scan Once** folder, scan that folder again to see it.

### Changes

- **Export resized copies.** Right-click one or more photos, choose **Export** and pick a size from 640 to 3840 px. Copies are saved beside the originals with the size in the name, or in a subfolder for each size if you turn that on in the Tools menu. Tags, ratings, captions and other details go with the copy. Originals are never changed. Location details saved by your camera or phone stay in the copy, so keep that in mind before sharing.
- **Include subfolders, or not.** Untick **Include subfolders** above the thumbnails to see only the photos directly in a folder. It's also in the View menu, and PicCraft remembers your choice.
- **Group by folder.** When subfolders are included, tick **Group by folder** to see each folder's photos under its own heading, sorted within that folder. Untick it to sort everything together, for example to see a whole year's photos by date across all its folders.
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

### Known limitations

- Scanning a whole drive or home folder can still take many minutes. Folder counts are only final when the "Library preparation" banner finishes.
- A saved rotation affects PicCraft only; other programs will not show it. Picasa `.picasa.ini` entries are not moved along with photos.
- A few old GIF files that other programs open may be reported as failed. Very large images (over about 120 megapixels) are skipped by design.
- The macOS build is not notarized. Date-range filtering is not available yet.

### Feedback

Please report problems or suggestions through GitHub Issues. Include the steps, what you expected, what happened, and the approximate library size:

https://github.com/pbeens/PicCraft/issues
