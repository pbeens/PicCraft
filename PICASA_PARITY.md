# PicCraft vs Picasa 3.9

> **Last updated:** 2026-12-29
> **PicCraft:** 0.13.0 (Beta 13)
> **Target:** Google Picasa 3.9 desktop, last Google build (3.9.141), Windows and Mac

How close PicCraft is to the Picasa desktop app that inspired it. Use the headline numbers as a capability snapshot, and the tables as a roadmap. Status and roadmap labels are defined in [Legend](#legend). Recalculate the percentages when a row changes status.

The public version of this page is [PicCraft and Picasa](https://piccraft.dev/picasa.html) (`website/picasa.qmd`). When a compared feature ships, update this file first, then the website page.

PicCraft is an independent project. It is not affiliated with Google or Picasa.

## Headline

| | Value | Kind |
|---|---|---|
| **Feature breadth** vs Picasa desktop | **≈ 69%** | measured: 93 shipped + 14 partial of 144 (partial counts as half) |
| **Must-have organizing features** | **≈ 94%** | measured: 32 shipped + 2 partial of 35 |
| **Ready to replace Picasa**, typical user | **≈ 59%** | estimated (weighted by how a family Picasa library was used) |
| **Ready to replace Picasa**, organizer-only | **≈ 70%** | estimated (browse, tag, album, search, export; no editing or new faces) |
| **Stage** | public beta | product stage; Picasa replacement is still incomplete |
| Beyond Picasa | 29 features | PicCraft has these; they do not raise the Picasa percentages |

The remaining gap is concentrated: naming new faces, video and movies, printing, and writing tags into files. Browsing, folders, tags, albums, search, editing and export copies are largely in place. A Picasa user who organized and touched up photos can do most of that work in PicCraft. A user who relied on Name Tags or movies cannot switch yet.

### Readiness by audience

| Audience | Ready | What still dominates the gap |
|---|---|---|
| Organizer-only (folders, tags, albums, search, export) | ≈ 70% | Writing tags into files |
| Typical Picasa family library (organizing **and** people and light edits) | ≈ 59% | New face naming, better red-eye and retouch |
| Full Picasa 3.9 desktop | ≈ 59% breadth 69% | People detection, video, movies, print, geotagging |

## Legend

### Status (score)

Each in-scope Picasa desktop feature is one row:

| Status | Score | Meaning |
|---|---|---|
| **Shipped** | 1 | The Picasa job can be finished in the current PicCraft beta |
| **Partial** | ½ | Part of the job works; a Picasa user would still miss the rest |
| **Missing** | 0 | Not in the current beta |
| **Beyond** | — | PicCraft has it; Picasa did not. Listed separately, excluded from the Picasa % |
| **n/a** | — | Picasa cloud services that no longer function. Excluded from every percentage |

### Roadmap column

Priority bands match `app/tasks.md`. They say when PicCraft intends to build a missing or partial row, not how important that feature was in Picasa.

| Label | Meaning |
|---|---|
| **P0** | Next essential work on browsing and viewing |
| **P1** | Core organization: export options, writing tags into files |
| **P2** | Power features: video, duplicates, timeline |
| **P3** | Later extras, after P0–P2 are solid: print, one map of all photos, on-device face tagging |
| **later** | Wanted, but not yet assigned to a band |
| **not planned** | Intentionally left out (for example Gift CD) |
| **—** | Already shipped, or no further PicCraft work is tracked for that row |

A Picasa signature feature can still be **P3**. Face detection is an example: it mattered a great deal in Picasa, and writing tags into files comes first.

## How this is scored

**Feature breadth** is `(shipped + ½ × partial) / 144`.

**Must-have organizing** is the same arithmetic on 35 everyday rows (watch folders, grid, viewer, search, tags, albums, captions, stars, move/rename, export, read Picasa people names, Windows and Mac). Face *detection* and editing tools sit on this list because they were daily Picasa habits; now that crop, straighten and auto enhance have shipped, face detection is the main reason this number isn't 100%.

**Ready to replace Picasa** is a judgement, weighted by how people used Picasa, not a second count of the same rows. Breadth asks “does a button exist?”. Ready asks “can a Picasa user switch for real work in this area?”. Editing at 85% breadth is closer to 70% ready, because red-eye, retouch and editing many photos lag behind; People at 30% breadth is closer to 25% ready, because reading old names is not the same as naming new faces.

Weights for the typical-user number:

| Area | Ready | Weight | Contribution |
|---|---|---|---|
| Library and folders | 78% | 18% | 14.0 |
| Viewing | 70% | 12% | 8.4 |
| Search and filters | 70% | 10% | 7.0 |
| Tags, albums, captions, stars | 70% | 10% | 7.0 |
| People and faces | 25% | 14% | 3.5 |
| Editing | 70% | 16% | 11.2 |
| Export, print, local share | 42% | 8% | 3.4 |
| Creative projects | 30% | 5% | 1.5 |
| File formats | 55% | 4% | 2.2 |
| Geotagging | 30% | 3% | 0.9 |
| **Typical user** | | **100%** | **≈ 59%** |

Sources for the Picasa side: Picasa's public help, the 3.9 changelog (side-by-side compare, extra effects, Google+ upload), Wikipedia's feature summary, and PicCraft's own extraction of Picasa 3 UI metrics in `app/MECHANICS.md`. Sources for the PicCraft side: the current README, `CHANGELOG.md`, `app/tasks.md`, and the website feature pages.

## Scope

**In scope:** the offline Picasa 3.9 desktop app: library, viewer, organization, Name Tags, editing, export, print, collage, movie, slideshow, Places, camera import, RAW preview, and video files.

**Out of scope:** Picasa Web Albums, Google+, Blogger, YouTube upload, Gmail send, web sync, Creative Kit, and photo-gift shops. Those services are gone. They are listed at the end so they are not silently dropped, and they do not affect the percentages.

**PicCraft extras** (ratings 1–5, Pick/Reject, alt text, recommended tags, Sample Gallery, and so on) are a separate section. They are the case for PicCraft on its own terms. They do not make PicCraft “more than 100% of Picasa.”

---

## A. Library and folders

**Breadth: 16 shipped + 2 partial of 23 → 74%.** Ready ≈ 78%. The daily path (watch, tree, move, hide, counts, Photo Tray) is in place. Import works from cards and from cameras that show up as a drive. Whole-disk auto-scan is the main gap a new Picasa migrant still hits.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Watch folders / Folder Manager | yes | yes | Shipped | — |
| Scan Always / Scan Once | yes | yes | Shipped | — |
| Exclude a subfolder from the watch list | yes | yes | Shipped | — |
| Hide folders | yes | yes, and they keep caching | Shipped | — |
| Password for hidden folders | yes | — | Missing | later |
| Tree / Flat / Simplified folder views | yes | yes | Shipped | — |
| Folder photo counts | yes | yes, including match/total while filtered | Shipped | — |
| Create folders and subfolders | yes | yes | Shipped | — |
| Rename folders | yes | yes | Shipped | — |
| Delete folders | yes | yes, to the Recycle Bin or Trash, after showing what is inside | Shipped | — |
| Move photos on disk | yes | yes, with conflict handling | Shipped | — |
| Drag photos onto folders | yes | yes | Shipped | — |
| Undo last move | yes | yes | Shipped | — |
| Copy photos (leave the original) | yes | move only | Missing | later |
| Auto-scan the whole disk on first run | yes | you add folders yourself | Missing | later (opt-in only) |
| Folder captions | yes | — | Missing | later |
| Photo Tray / holding basket | yes | yes: hold, export, add to album, collage | Shipped | — |
| Import from camera or SD card | yes | cards, and cameras that show up as a drive; not phones or other cameras connected by cable | Partial | later |
| Hide or exclude individual photos | yes | Exclude from PicCraft | Shipped | — |
| Sidebar collections: Folders, Albums, People, Projects, Other Stuff | yes | Folders, Albums, Tags, Watch List | Partial | People collection with detection |
| Recently used folders / albums | yes | last folder is restored | Missing | later |
| Collapse / expand all subfolders | yes | yes | Shipped | — |
| Delete to Recycle Bin / Trash | yes | yes, with confirm and system bin | Shipped | — |

## B. Thumbnail grid and viewing

**Breadth: 15 shipped + 1 partial of 16 → 97%.** Ready ≈ 78%. The viewer is a Picasa-class browsing surface, now with a fullscreen slideshow and a sortable list view.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Thumbnail grid | yes | yes, virtualized | Shipped | — |
| Thumbnail size slider | yes (about 72–288 px) | yes (72–576 px, same curve) | Shipped | — |
| Filename under thumbnails | yes | yes | Shipped | — |
| Sort by name, date, size | yes | yes, plus rating | Shipped | date-taken sort still open |
| Multi-select (click, Shift, Ctrl/Cmd, Select All) | yes | yes | Shipped | — |
| Photo Viewer, previous / next | yes | yes | Shipped | — |
| Fit, 1:1, zoom, pan | yes | yes, including the Picasa zoom curve | Shipped | — |
| Bottom filmstrip | yes | yes, resizable | Shipped | — |
| Fullscreen slideshow (interval, loop, keys) | yes | yes: 3/5/8/10 s, loop, Space, arrows, Esc; no transitions or music | Shipped | — |
| Properties / Inspector | yes | yes, dockable | Shipped | — |
| Auto orientation (EXIF / Picasa rotate) | yes | yes, including `.picasa.ini` rotate | Shipped | — |
| 90° rotate saved for other programs | lossless JPEG / tag | written into the file when an edit is saved; otherwise in `.piccraft.json` | Partial | write EXIF when file-writing starts |
| Compare two photos, or two edits (AB / AA in 3.9) | yes | 2–12 photos side by side (by screen size), zoomed and panned together; before/after in the Edit panel | Shipped | — |
| List view | yes | rows with picture, name, tags, date, size and stars; click a heading to sort, again to reverse | Shipped | — |
| Arrow-key movement across the thumbnail grid | yes | yes: arrows, Shift to extend, Home, End, Page Up/Down, Enter | Shipped | — |
| View original / open in another app / reveal in Explorer or Finder | yes | yes | Shipped | — |

## C. Search and filters

**Breadth: 9 shipped + 1 partial of 15 → 63%.** Ready ≈ 70%. Text search is stronger than Picasa's. Filters that depend on video, faces, GPS, or color are missing.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Search box | yes | yes, async on large libraries | Shipped | — |
| Filename | yes | yes | Shipped | — |
| Folder / path | yes | yes | Shipped | — |
| Tags / keywords | yes | yes, token-aware | Shipped | — |
| Captions | yes | yes | Shipped | — |
| People names | yes | yes (`people:` prefix) | Shipped | — |
| File type | yes | yes | Shipped | — |
| Date range | toolbar time slider | Dates panel (year / month / day) | Shipped | — |
| Starred / rating filter | starred only | 1–5 stars and Pick/Reject | Shipped | — |
| Timeline slider in the toolbar | yes | Dates panel is a different control | Partial | — |
| Movies only | yes | no video library | Missing | P2 video |
| Faces only | yes | — | Missing | with face detection |
| Geotagged only | yes | — | Missing | with Places |
| Search by color | yes | — | Missing | later |
| Duplicate finder | limited | — | Missing | P2 |

## D. Tags, albums, captions, stars

**Breadth: 8 shipped of 12 → 67%.** Ready ≈ 70%. Albums, smart albums, tags, captions, and stars work. Writing that data into the photo files is still ahead.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Virtual albums | yes | yes (`albums.json`) | Shipped | — |
| Add / remove / drag onto albums | yes | yes | Shipped | — |
| Tags / keywords | yes | yes, in `.piccraft.json` | Shipped | — |
| Tag many photos at once | yes | yes, including **+All** | Shipped | — |
| Tag list in the sidebar, click to filter | yes | yes | Shipped | — |
| Captions | yes | yes, plus viewer overlay | Shipped | — |
| Star photos | one star | 1–5 stars | Shipped | — |
| Write tags into the JPEG / XMP | optional | sidecar only | Missing | step 1 of file-writing (`tasks.md`) |
| Write captions into the file | yes | sidecar only | Missing | with file-writing |
| Smart albums / saved searches | yes | yes, from a rule such as `rating:5` or `tag:family` (Beta 11) | Shipped | copies removed when photos stop matching, still open |
| Custom order inside an album | yes | album membership only | Missing | later |
| Export captions to a text file | yes | — | Missing | later |

## E. People and faces

**Breadth: 3 shipped of 10 → 30%.** Ready ≈ 25%. PicCraft *reads* the names Picasa already wrote. It does not find or name new faces. For a Picasa library that is already tagged, search-by-person works. For new photos, you add a ordinary tag.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Read names from `.picasa.ini` / `contacts.xml` | yes | yes, read-only | Shipped | — |
| Read names from XMP face regions | yes | yes, read-only | Shipped | — |
| Search and filter by a person's name | yes | yes, names appear with tags | Shipped | — |
| People collection of named albums | yes | names live in the tag list | Missing | with local face tagging |
| Detect faces on new photos | yes | — | Missing | P3, on-device only |
| Group unnamed similar faces | yes | — | Missing | P3 |
| Draw boxes on faces in the viewer | yes | coordinates are discarded | Missing | P3 |
| Name a face / confirm suggestions | yes | — | Missing | P3 |
| Merge or split people | yes | — | Missing | P3 |
| Store new name tags in the JPEG | optional | — | Missing | with file-writing |

Proprietary Picasa `.pmp` databases are not imported. Names that exist only there stay invisible until they also exist in `.picasa.ini`, `contacts.xml`, or embedded XMP.

## F. Editing

**Breadth: 14 shipped + 6 partial of 20 → 85%.** Ready ≈ 70%. The Edit panel covers Basic Fixes, tuning, effects and frames, and saved originals can always be restored. Red-eye and retouch are basic. Edits are made on one photo, and can then be pasted onto many.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Crop (presets and free) | yes | fixed shapes or free | Shipped | — |
| Straighten | yes | slider, or draw up to three lines | Shipped | — |
| Red-eye | yes | yes, but basic | Partial | better tool |
| Retouch | yes | yes, but basic | Partial | better tool |
| Auto Contrast | yes | yes | Shipped | — |
| Auto Color | yes | yes | Shipped | — |
| I'm Feeling Lucky / Auto Enhance | yes | Auto Enhance | Shipped | — |
| Fill Light | yes | the Shadows slider | Shipped | — |
| Highlights / Shadows | yes | yes, plus Whites, Blacks and a clipping view | Shipped | — |
| Color temperature | yes | yes, plus Tint | Shipped | — |
| Neutral color picker | yes | yes | Shipped | — |
| Saturation | yes | yes, plus Vibrance | Shipped | — |
| Text overlay on the photo | yes | text in a frame only | Partial | later |
| Core effects (Sharpen, Sepia, B&W, Soft Focus, Glow, …) | yes | yes | Shipped | — |
| Extra 3.9 effects (Lomo, HDR-ish, Vignette, …) | yes | many: Vignette, Infrared, Cross Process, Toy Camera, Pencil Sketch and others | Partial | later |
| Non-destructive edits with a hidden originals folder | `.picasaoriginals` | `.PicCraft` folder; edits stay adjustable | Shipped | — |
| Undo saved edits | yes | History and Revert to Original | Shipped | — |
| Apply the same edit to many photos | yes | Copy Edits and Paste Edits, by panel | Shipped | — |
| Compare two edits of one photo (AA) | yes in 3.9 | before and after; two versions are separate thumbnails | Partial | later |
| Rotation written into the file | yes | when an edit is saved | Partial | with file-writing |

## G. Export, print, and local sharing

**Breadth: 4 shipped + 2 partial of 14 → 36%.** Ready ≈ 42%. Resized copies and web pages work. Print, email, watermark, and JPEG-quality control do not.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Export resized JPEG/PNG copies | yes | yes, 640–3840 px, a typed size, or 100% | Shipped | — |
| Choose longest-side size | yes | yes | Shipped | — |
| JPEG quality slider | yes | quality 95 when re-encoding | Missing | P1 export options |
| Text watermark | yes | — | Missing | P1 |
| Export a whole folder or album | yes | export the selection (Select All works) | Partial | P1 |
| Export as an HTML page | yes | yes, a folder with a page and copies | Shipped | — |
| Choose any destination folder | yes | from the Photo Tray; otherwise an `exports` folder beside the photos | Partial | later |
| Print layouts (4×6, 5×7, …) | yes | — | Missing | P3 |
| Contact sheets | yes | — | Missing | P3 |
| Email selected photos | yes | — | Missing | later |
| Set as desktop wallpaper | yes | — | Missing | later |
| Gift CD | yes | — | Missing | not planned |
| Backup tool | yes | cache backup only | Missing | later |
| Reveal copies / open with the default app | yes | yes | Shipped | — |

## H. Creative projects

**Breadth: 2 of 6 → 33%.** Ready ≈ 30%. Slideshow and collage shipped; the movie maker is missing.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Fullscreen slideshow | yes | yes | Shipped | — |
| Photo collage (grid, pile, contact sheet, …) | yes | rows, grid, one large, scattered; up to 100 photos | Shipped | — |
| Movie Maker | yes | — | Missing | later |
| Screensaver | yes | — | Missing | later |
| Wallpaper from a collage | yes | — | Missing | later |
| Projects collection in the library | yes | export folders appear as normal folders | Missing | with collage / movie |

## I. File formats

**Breadth: 8 shipped of 10 → 80%.** Ready ≈ 65%, because Picasa users with cameras still expect holiday video.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| JPEG | yes | yes | Shipped | — |
| PNG | yes | yes | Shipped | — |
| BMP | yes | yes | Shipped | — |
| GIF (still) | yes | yes | Shipped | more-forgiving GIF reader still open |
| TIFF | yes | yes, with size limits | Shipped | — |
| TGA | yes | yes | Shipped | — |
| WebP | yes | yes | Shipped | — |
| Photoshop PSD | yes | — | Missing | later |
| Camera RAW (CR2, NEF, ARW, DNG, …) | yes, of that era | yes, added folder by folder; adding them takes time (Beta 11) | Shipped | — |
| Video files with thumbnails and playback | MPG, AVI, MOV, WMV, … | — | Missing | P2 |

## J. Geotagging

**Breadth: 1 shipped + 1 partial of 4 → 38%.** Ready ≈ 30%. A map shows where one photo was taken; there is no map of all photos.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Places panel / map | yes (Google Maps in 3.5+) | a map for one photo at a time, in the Inspector | Partial | one map of all photos: P3 |
| Write GPS into EXIF | yes | — | Missing | with file-writing |
| Filter geotagged photos | yes | — | Missing | with Places |
| Show existing GPS in Photo Info | yes | yes, with a link to a map (Beta 10) | Shipped | — |

## K. Photo information

**Breadth: 6 shipped of 6 → 100%.**

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Filename, path, size, dimensions, modified date | yes | yes | Shipped | — |
| Date taken | yes | yes, and used by the Dates panel | Shipped | Inspector should say where the date came from |
| Camera make and model | yes | yes | Shipped | — |
| Lens, exposure, ISO, focal length | yes | yes (with full-frame equivalent and flash, Beta 10) | Shipped | — |
| GPS coordinates | yes | yes, clickable link to OpenStreetMap or Google Maps (Beta 10) | Shipped | — |
| Histogram in the edit view | yes | yes | Shipped | — |

## L. Platform and reliability

**Breadth: 7 shipped + 1 partial of 8 → 94%.** PicCraft is a current 64-bit app with a regenerable cache; Picasa 3.9 is a retired 32-bit binary. Linux is build-from-source in PicCraft.

| Feature | Picasa | PicCraft | Status | Roadmap |
|---|---|---|---|---|
| Windows desktop app | yes | yes, per-user installer | Shipped | code signing still open |
| macOS desktop app | yes, last builds aging | yes, signed and notarized universal DMG | Shipped | — |
| Runs on current 64-bit OS | 32-bit, unmaintained | native 64-bit | Shipped | — |
| Large-library browsing | yes, with a local database | yes, browsing-first disk cache | Shipped | — |
| Persistent thumbnail cache | yes | yes, sharded, regenerable | Shipped | — |
| Unreadable-file handling | limited | Failed Files with reasons, retry; very large pictures shown | Shipped | — |
| Linux | old/unofficial | build from source, no installer | Partial | installer later |
| Check for updates | yes | yes, GitHub Releases | Shipped | — |

---

## Must-have organizing checklist (35)

These are the jobs a Picasa user does every week. **32 shipped + 2 partial → 94%.**

| # | Feature | Status |
|---|---|---|
| 1 | Watch folders | Shipped |
| 2 | Folder tree | Shipped |
| 3 | Thumbnail grid and size slider | Shipped |
| 4 | Photo Viewer with zoom and pan | Shipped |
| 5 | Filmstrip | Shipped |
| 6 | Search (name, tags, people) | Shipped |
| 7 | Tags | Shipped |
| 8 | Albums | Shipped |
| 9 | Captions | Shipped |
| 10 | Star / favorite | Shipped |
| 11 | Move photos on disk | Shipped |
| 12 | Rename photos | Shipped |
| 13 | Create folders | Shipped |
| 14 | Rotate | Partial |
| 15 | Export resized copies | Shipped |
| 16 | Read existing Picasa people names | Shipped |
| 17 | Detect and name new faces | Missing |
| 18 | Fullscreen slideshow | Shipped |
| 19 | Crop | Shipped |
| 20 | Straighten | Shipped |
| 21 | Red-eye | Partial |
| 22 | Auto enhance | Shipped |
| 23 | Undo (moves, renames and edits) | Shipped |
| 24 | Multi-select | Shipped |
| 25 | Date taken in Photo Info | Shipped |
| 26 | Sort by date | Shipped |
| 27 | Hide folders | Shipped |
| 28 | Windows app | Shipped |
| 29 | Mac app | Shipped |
| 30 | JPEG and PNG | Shipped |
| 31 | Delete to Trash / Recycle Bin | Shipped |
| 32 | EXIF orientation | Shipped |
| 33 | Inspector | Shipped |
| 34 | Tag many photos at once | Shipped |
| 35 | Non-destructive organization storage | Shipped |

---

## What would move the needle

Approximate effect on **typical-user readiness** if the area reached a solid shipped state. These are planning figures, not promises.

| Work | Area | Typical-user % if that area were ~80% ready | Notes |
|---|---|---|---|
| P1 write tags/ratings into files | Tags | +2 | Interop with other programs |
| P2/P3 on-device People | People | +8 to +10 | Picasa's signature feature |
| P2 video | Formats | about +1 | Holiday-video users; RAW shipped in Beta 11 |
| P3 print | Export | about +1 | Nice-to-have for replacement claims |
| P3 Places: one map of all photos | Geotag | about +1 | Map users only |

A plausible path:

1. Write metadata → typical user just over 60%.
2. Local face tagging → typical user around 70%, which is “most Picasa organizing and people work.”
3. Video, Places and print → approach 80%+ full desktop replacement.

People is now the largest part of the remaining typical-user gap.

---

## Features PicCraft has that Picasa did not

These do not change the Picasa percentages. They are why someone might prefer PicCraft even before new faces can be named.

| Feature | Why it matters |
|---|---|
| 1–5 star ratings | Picasa had a single star |
| Pick and Reject flags, with Auto-advance | Lightroom-style culling in the viewer |
| Alt text | Accessibility descriptions stored with the photo |
| Recommended tags from your own tagging | Local co-occurrence, no cloud |
| **+All** on tags that only some of a selection have | Fast tagging of many photos |
| Power search prefixes (`tag:`, `people:`, `caption:`, `date:`, …) | Field-limited search |
| Search-aware folder tree (matching / all / selected subtree) | Find without losing the tree |
| Include subfolders / Group by folder | Picasa always mixed a folder with its children |
| Dates panel (year → month → day) | Richer than Picasa's time slider |
| Compare 2–12 photos at one scale, zoom and pan them together, rate, flag or delete | Picasa compared two, or two edits |
| RAW/JPEG pairs shown as one photo, with a side-by-side review | Clear out RAWs without losing a JPEG |
| Open one photo from Finder, File Explorer or the command line, with an offer to watch its folder | Open With, without importing anything |
| Originals kept by Picasa (Beta 13) | Shown in the Edit panel, restored as a separate photo, and moved along with their photos |
| HEIC photos from iPhones (Beta 13) | Shown, edited and exported without changing them |
| Snagit `.snagx` viewing (annotated picture only) | Screenshots with markup stay blurred |
| Sample Gallery of real files, with Reset | Practise without personal photos on screen |
| Animated in-app tutorials | Help → Tutorials |
| Library Preparation banner with rate, ETA, Pause | Picasa hid this work |
| Cache Maintenance (verify, orphans, rebuild, preview limit) | Operable cache |
| Failed Files with reasons and Retry | Empty files and huge TIFFs are explained |
| Performance Diagnostics | `--diagnostics` and Tools overlay |
| Hidden watched folders that still warm thumbnails | Show later is instant |
| Versioned JSON (`.piccraft.json`, `albums.json`, `library-index.json`) | Readable, portable, backup-friendly |
| Current 64-bit Windows and signed macOS builds | Picasa 3.9 is retired 32-bit software |
| Linux build from source | Picasa Linux never stayed current |
| Check for updates against GitHub Releases | Quiet launch check, opt-out |
| Thumbnails up to 576 px | Large monitors |
| Virtual versions of a photo | Several looks without another picture file |
| Denoise RAW | Cleans up sensor data before the colors are made |
| MIT licensed, open source | Picasa was proprietary |

---

## Picasa cloud features (out of scope)

Excluded from every percentage. They are here so a Picasa 3.9 changelog is not mistaken for a PicCraft target.

| Picasa feature | Why it is out of scope |
|---|---|
| Picasa Web Albums upload and sync | Service shut down |
| Google+ upload and social name tags | Service shut down |
| Blogger | Dead integration |
| YouTube movie upload | Dead integration |
| Gmail send | Dead integration |
| Creative Kit (online decorations) | Dead integration |
| Photo-gift / shop buttons | Dead integration |
| “Uploaded” library filter | Depended on Web Albums |

PicCraft stays local. Sharing later means export, print, and files you copy yourself.

---

## Count summary

| Area | Rows | Shipped | Partial | Missing | Breadth |
|---|---|---|---|---|---|
| A Library and folders | 23 | 16 | 2 | 5 | 74% |
| B Viewing | 16 | 15 | 1 | 0 | 97% |
| C Search and filters | 15 | 9 | 1 | 5 | 63% |
| D Tags, albums, captions, stars | 12 | 8 | 0 | 4 | 67% |
| E People and faces | 10 | 3 | 0 | 7 | 30% |
| F Editing | 20 | 14 | 6 | 0 | 85% |
| G Export, print, share | 14 | 4 | 2 | 8 | 36% |
| H Creative projects | 6 | 2 | 0 | 4 | 33% |
| I File formats | 10 | 8 | 0 | 2 | 80% |
| J Geotagging | 4 | 1 | 1 | 2 | 38% |
| K Photo information | 6 | 6 | 0 | 0 | 100% |
| L Platform and reliability | 8 | 7 | 1 | 0 | 94% |
| **In-scope total** | **144** | **93** | **14** | **37** | **69%** |
| Must-have organizing | 35 | 32 | 2 | 1 | 94% |
| Beyond Picasa | 29 | — | — | — | not in the % |
| Cloud n/a | 8 | — | — | — | not in the % |

Arithmetic: `(93 + 14 × 0.5) / 144 = 100 / 144 = 69.4%`, reported as **69%**.

---

## How to update this file

When a feature ships or a status changes:

1. Change the row's **Status** and **Roadmap**.
2. Update that area's shipped / partial / missing counts and breadth.
3. Recalculate the headline table and the count summary.
4. Re-judge **Ready** for that area if depth changed (a thin first version of crop is still Partial).
5. Add a line to the revision history below.
6. Keep `tasks.md` and `app/tasks.md` as the working task lists; this file is the Picasa-shaped scoreboard.

Do not raise a row to Shipped unless a Picasa user can finish that job in the running app. Tests or a website page alone are not enough.

---

## Revision history

| Date | Change |
|---|---|
| 2027-01-01 | Beta 14 in development: applying the same edits to many photos shipped. Editing 85%; breadth stays 69% (69.4%). Readiness estimates unchanged. |
| 2027-01-01 | Beta 14 in development: importing from a memory card is partial, because cameras and phones that don't show up as a drive aren't covered. Library and folders 74%; breadth stays 69%. Readiness estimates unchanged. |
| 2026-12-29 | Beta 13 in development: HEIC photos are a PicCraft extra. No status or percentage changes. |
| 2026-12-28 | Beta 12: editing, the Photo Tray, collage and the histogram shipped; a map for one photo is partial. Added a row for Picasa's HTML page export, which PicCraft now has, so there are 144 rows. Red-eye and retouch count as partial because they are still basic. Breadth 69%, must-have 94%, typical user about 59%. |
| 2026-12-24 | Beta 11: camera RAW and smart albums shipped. File formats 80%, Tags and albums 67%, breadth 54% (54.2%). RAW/JPEG pairing with a side-by-side review is a PicCraft extra. Must-have score and typical-user estimates unchanged; File formats readiness raised to about 65%. |
| 2026-12-20 | Delete a folder shipped (unreleased beta 9), a new Library and folders row: Library and folders 67%, breadth 51% (50.7%). Very large pictures are now shown. Must-have and readiness estimates unchanged. |
| 2026-12-19 | Beta 9 in development: rating in Compare, opening a photo from the file manager and new tutorials are PicCraft extras. No status or percentage changes. |
| 2026-12-17 | List view shipped (unreleased beta 8): Viewing 94%, breadth stays 50% (50.4%). |
| 2026-12-17 | Grid keyboard navigation shipped (unreleased beta 8): Viewing 88%, breadth 50%. Choosing where the cache lives is a PicCraft extra and does not change the scores. |
| 2026-12-17 | Fullscreen slideshow shipped (unreleased beta 8): Viewing 84%, Creative projects 17%, breadth 49%, must-have 83%. Readiness estimates left as they were. |
| 2026-12-17 | Added the Legend for status values and P0–P3 roadmap labels. |
| 2026-12-17 | First version. 142 in-scope Picasa desktop features against PicCraft 0.1.0-beta.7 (with unreleased beta 8 Compare). Breadth ≈ 48%, must-have organizing ≈ 80%, typical-user readiness ≈ 45%. |
