# PicCraft 0.1.0-beta.4 (draft, in development)

**Status:** work in progress. This file tracks what is going into beta 4 so the final notes can be written quickly. The full history is in `CHANGELOG.md`.

**Platform plan:** the macOS build is developed on the Mac. Windows-only items (XMP sidecar support, a more forgiving GIF reader) wait until work moves back to the Windows PC.

## Headline

- **Virtual albums.** Group photos from any folder without moving them. New **Albums** sidebar section; add photos by right-click or drag-and-drop; remove them from an album without touching the files; rename and delete albums. Right-click **Add to Album** (newest albums first, scrollable), a one-click **ADD TO ALBUMS** Inspector section for pinned albums, and a resizable sidebar Albums list. Saved in a new `albums.json` file. Smart albums (saved searches) come later.

## Changes so far

### Fixed

- The status bar no longer keeps showing the last selected photo's details when nothing is selected (after deleting photos, pressing Esc, or deselecting the last photo). Pressing Delete with nothing selected no longer acts on a leftover photo.

## Carried over from beta 3 (not yet tested on Windows)

- Move to Recycle Bin and Check for Updates were written on the Mac; verify them on the PC.
