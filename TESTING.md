# PicCraft testing by platform

Which features have been tried **by hand** on each platform, and in which version. `cargo test` checks the code, but not menus, windows, installers or how the operating system treats them.

Testers follow the step-by-step plan in [`website/testing/`](website/testing/) and report results on [issue #1](https://github.com/pbeens/PicCraft/issues/1).

## How to use this file

- After trying a feature, put the beta number and result in its cell: `9 ✅` works, `9 ❌` fails (add a note below the table), `9 ⚠️` works with a problem.
- An empty cell means nobody has recorded a test. `n/a` means the platform doesn't have the feature.
- When a feature is added, give it a row. When it changes, clear its cells.
- Before a release, test the rows marked **Core** and the release's new rows on every platform. List what was skipped in the release notes.

The first entries come from the owner's reports in `tasks.md`, `prompts.md` and the release notes, so they are sparse.

## Install and start

| Check | Core | Mac | Windows | Linux |
| --- | --- | --- | --- | --- |
| Builds from source | yes | | 8 ✅ | 8 ✅ (1) |
| Install from the released package | yes | | | n/a |
| Update over an older version, keeping data | yes | | | |
| Uninstall | | | | |
| Check for Updates shows the right steps | | | | |

## Folders and library

| Check | Core | Mac | Windows | Linux |
| --- | --- | --- | --- | --- |
| Add, watch, hide and remove folders | yes | | | |
| New photos appear on their own | yes | | | |
| Exclude and restore a subfolder | | | | |
| Subfolders and grouping | | | | |
| Albums | yes | | | |
| Search, including `tag:` and `date:` | yes | | | |
| Date range | | | | |
| Ratings & Flags filter, exact stars, unrated | | | | |
| List view: columns, sorting, tag order | | | | |
| Sample Gallery: show, only, reset | | | | |
| Large library: scan, pause, resume | | | | |

## Organizing

| Check | Core | Mac | Windows | Linux |
| --- | --- | --- | --- | --- |
| Tags, suggestions, rename and delete a tag | yes | 9 ✅ | | |
| Stars, Pick, Reject, Auto-advance | yes | | | |
| Captions and alt text | yes | | | |
| People from Picasa | | | | |
| Rename one photo and many | yes | | | |
| Move photos to a folder, and undo | yes | | | |
| Delete to Trash or Recycle Bin | yes | | | |

## Viewing and sharing

| Check | Core | Mac | Windows | Linux |
| --- | --- | --- | --- | --- |
| Photo Viewer: zoom, pan, rotate | yes | | | |
| Compare: zoom | | 8 ✅ | | |
| Compare: `C`, rate and flag | | | | |
| Keyboard Shortcuts window | | | | |
| Slideshow | | | | |
| Snagit `.snagx` captures | | 6 ✅ | | |
| Copy Photo, including a rotated one | | 8 ✅ | | |
| Export at a listed size | yes | 9 ✅ | | |
| Export at a custom size | | | | |
| Tutorials play | | | | |

## Working with the operating system

| Check | Core | Mac | Windows | Linux |
| --- | --- | --- | --- | --- |
| Open a photo from the command line | yes | | | |
| Open With from the file manager | yes | 9 ✅ | | |
| Offer to add an opened photo's folder | | | | |
| A second launch uses the running copy | | | | |
| Show in file manager | | | | |
| Get Info / Properties | | | | n/a |
| Open in Terminal | | | | |
| Open with Default App | | | | |

## Notes

1. One user built Beta 8 on Fedora 45.
