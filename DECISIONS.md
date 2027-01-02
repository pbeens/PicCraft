# PicCraft Decisions

The lasting decisions behind PicCraft, and why they were made. Read this before changing how something important works.

- **What belongs here:** choices that shape the program, its files, its releases or how the project is run, and that someone could otherwise undo by accident.
- **What doesn't:** finished work ([CHANGELOG.md](CHANGELOG.md)), open questions ([tasks.md](tasks.md), "Decisions for the owner"), file formats in detail ([app/STORAGE_DESIGN.md](app/STORAGE_DESIGN.md)) and design rules for the website ([DESIGN.md](DESIGN.md)).
- **Changing one:** add the new decision with its date, and mark the old one as replaced instead of deleting it.
- **Dates** are when it was decided. Entries before 2026-12-27 were gathered on that day from the prompt log, task lists, changelog and earlier conversations. Where no reason was written down, the entry says so.

## Photos and safety

- **Adding tags, stars, flags and captions never changes a photo file (2026-12-09).** They go in PicCraft's own files. *Why:* people must be able to try PicCraft without risk.
- **This describes PicCraft today, not a promise forever (2026-12-12, 2026-12-18).** Don't call PicCraft "not an editor", or say that it will never change photos. *Why:* editing and writing into files were always planned.
- **A photo can have virtual versions, each with its own stars, flag, tags and captions (2026-12-27).** A version is only an entry in `.piccraft.json`, drawn from the photo's untouched original. *Why:* several looks of a photo shouldn't need more picture files.
- **Deleting a virtual version always asks, whatever Confirm Before Delete says (2026-12-27).** *Why:* it has no file, so it can't be restored from the bin.
- **Saving edits changes a JPEG or PNG in place, and keeps the original (2026-12-26).** The untouched original goes in a hidden `.PicCraft` folder beside the photo, and every later save starts from it. *Why:* it is how Picasa worked, edits can be changed or undone later, and quality isn't lost from save to save.
- **PicCraft will read the originals Picasa kept, but always save its own in `.PicCraft` (2026-12-29; built for Beta 13).** This holds even when Picasa's `.picasaoriginals` folder is there. *Why:* people who switch can get back to their untouched photos, and PicCraft can't overwrite Picasa's only copy or confuse Picasa for people who still use it. When a photo is moved, renamed or deleted in PicCraft, its Picasa original goes along. For a move or rename, Picasa's note about it in that folder's `.picasa.ini` goes too, because it says how the original is turned. PicCraft changes nothing else in Picasa's folders. To edit Picasa's original, it is restored as a photo of its own: a copy beside the edited photo, such as `photo_original.jpg` (2026-12-31). It is copied, not moved, so that Picasa can still undo its edit. *Why:* an ordinary photo can be saved, tagged and given versions without special rules.
- **The `.PicCraft` folder holds untouched originals only, never edits (2027-01-01).** *Replaces:* the finished pictures of RAW and HEIC files that Betas 12 and 13 keep there, described in the two entries after the next. *Why:* it is meant to be what Picasa's originals folder was.
- **An edited RAW stays one photo, drawn from its edit steps (2027-01-01).** The steps are kept in `.piccraft.json` as they are made, and no picture file or second thumbnail is added. The same goes for every file PicCraft doesn't write to (DNG, HEIC, TIFF, GIF, BMP, WebP, TGA and Snagit) and for virtual versions, which are still made only when asked for. *Why:* it avoids extra thumbnails, files and disk use. *Considered:* making a version of every RAW that is edited. Since 2027-01-02, a small message says so when an edited RAW is left. It doesn't have to be closed, and can be turned off.
- **For Nikon High Efficiency NEFs, PicCraft uses Adobe's DNG Converter (2027-01-01).** People install it once, and PicCraft runs it for them. They aren't asked to convert files by hand. *Why:* the DNG can be edited from its sensor data, and a decoder inside PicCraft has to wait until its patents are settled.
- **A NEF and the DNG made from it are separate photos (2027-01-01).** The JPEG stays paired with the NEF, and deleting one of the files never deletes the other. This replaces the idea of showing the NEF and DNG as one photo. *Why:* the NEF and JPEG are what the camera made together, and people may want to delete the NEF on its own once they have the DNG.
- **PicCraft asks what to do with each converted NEF, unless told otherwise in its settings (2027-01-01).** The last choice is remembered and selected. *Why:* the files take a lot of space, but whether to keep the camera's own file is up to the person.
- **High Efficiency NEFs are converted one at a time, when they are edited (2027-01-01).** There is no command to convert several, or a folder. *Why:* the owner sees no need for it at this time.
- **Save As makes a new, independent file beside the original, also from a virtual version (2027-01-01; planned for Beta 15).** It has a name of its own, isn't part of a RAW/JPEG pair, and is apart from Export. Files that PicCraft doesn't write to have no ordinary Save. It offers TIFF and DNG, and remembers the last choice. *Why:* Save must not suggest that the original is written to, and Export is for sharing.
- **RAW editing becomes high-precision before Save As is built (2027-01-01; planned for Beta 15).** *Why:* a 16-bit file made from an 8-bit picture only looks like a better one.
- **The Edit panel always says whether it is using a RAW's sensor data or the camera's JPEG (2027-01-01).** *Why:* nobody should think they are getting RAW quality when they aren't.
- **Existing `.edited.jpg` pictures are kept until the new drawing has been checked against them (2027-01-01).** *Why:* no edit may be lost in the change. *Checked 2027-01-01:* the five that were found look the same, and two are identical. They stay until the owner decides.
- **A RAW/JPEG pair always shows the JPEG, even when the RAW has edits (2027-01-01).** *Why:* browsing and deleting pairs must stay simple.
- **RAW files are never written to (2026-12-26).** Edits to a RAW are kept in `.piccraft.json`, with a finished picture in `.PicCraft`. An edited JPEG beside the RAW is optional, and offered only for RAWs (*both replaced 2027-01-01, see above*). The text must say clearly that the RAW itself isn't edited. *Why:* a RAW can't be saved with edits the way a JPEG can, and rebuilding the picture each time would be slow. *May change:* see "Reconsider how PicCraft treats RAW files" in `tasks.md`.
- **HEIC files are never written to (2026-12-29).** Their edits are kept like a RAW's, and their exports are JPEGs, also at full size. *Why:* the library only reads them, and not every program can open one.
- **A photo is edited and saved in its own colors, and only the screen gets sRGB (2026-12-29).** Saved and exported files keep the photo's color profile. Collages and copied pictures are sRGB, and so are edited black and white photos. *Why:* converting before editing would throw away colors that a wide-color screen or a printer can show.
- **Deleting both files of a pair always asks first (2026-12-24),** whatever the **Confirm Before Delete** setting is.
- **Deleted photos go to the Recycle Bin or Trash,** never straight to permanent deletion. *Reason and date not recorded.*
- **Snagit `.snagx` files are view-only (2026-12-13).** Only the marked-up picture inside is shown, never the original capture. *Why:* the original can show things that were blurred out on purpose.
- **Photos with signed Content Credentials (C2PA) are left unchanged when details are written to files (2026-12-21).** Their details belong in a sidecar. *Why:* writing into the file would break its signature. If such a photo is edited, its signed original is kept.

## PicCraft's own files

- **Versioned JSON for everything PicCraft saves (2026-12-09).** This replaced a plan for Picasa-style `.ini` files. *Why:* it suits nested data such as edits and albums, and the version number lets the format change safely.
- **Changes to a saved format need the owner's approval.**
- **Settings stay in `watchedfolders.json` (2026-12-09).** The file isn't renamed or moved. *Why:* no benefit is worth a migration.
- **One `.piccraft.json` per folder (2026-12-09).** It is called a "folder sidecar file", because a sidecar usually means one file per photo.
- **`.piccraft.json` is always written and is the master record (2026-12-21).** Writing XMP will be an optional extra, not a replacement.
- **A damaged `.piccraft.json` is kept, not overwritten (2026-12-13).** *Why:* the tags in it might be recovered.
- **Moving or renaming a photo always takes its PicCraft data along (2026-12-13),** and its `.xmp` file too (2026-12-21). There is no option to leave them behind. If two photos share an `.xmp`, moving one makes a copy, and deleting one keeps the file.
- **Tags for videos will be kept only in `.piccraft.json` (2026-12-27).** Videos aren't supported yet; see item 18 in `app/tasks.md`.
- **Entries stay in `.piccraft.json` after a photo is deleted (2026-12-21).** *Why:* a photo restored from the Trash gets its tags back. **Clean Up .piccraft.json Files** removes old entries on request.

## Details from other programs

- **When a fix lets PicCraft read more from files, photos already read are read again once (2026-12-27).** It covers only the types affected, and runs quietly in the background. Beta 12 does this for DNGs. *Why:* people who used the earlier version would otherwise keep missing details, because unchanged files are skipped.
- **Read first, write later (2026-12-12).** Tags, stars and captions are written into photo files only once the owner is comfortable with how PicCraft works. *Note:* editing was planned as the step after this, but was built first.
- **Stars, flags, captions and keywords from other programs are read from photos and `.xmp` files (2026-12-21).** Photos are checked again when they or their folder are opened. *Why:* people also use programs such as Lightroom, and checking everything all the time would be slow.
- **PicCraft asks when a caption, star rating or flag differs from the file's (2026-12-21).** Keywords are always merged. *Replaces:* the file's caption always winning (2026-12-20).
- **A RAW and its JPEG keep their file details apart (2026-12-21).** *Why:* they can really differ, such as a film recipe keyword that belongs only to the JPEG. While they are paired in PicCraft, tagging and rating apply to both.
- **When PicCraft writes tags into files, it writes the cleaned-up ones (2026-12-13).** *Why:* faulty copies of a tag would otherwise come back.

## RAW files

- **RAW files are added only on request, one folder at a time (2026-12-24).** Ordinary scans leave them out. *Why:* reading them takes time, and first scans should stay quick.
- **Always say that adding RAWs takes time, like a Lightroom import (2026-12-24),** on the website, in the README and in the release notes.
- **Each RAW type can be developed from the sensor data or shown as the camera's own picture (2026-12-23).** Sensor data is the default. *Why:* the pictures inside many DNGs are too small to look sharp, and a Ricoh's has the film recipe baked in. Nikon High Efficiency NEFs can only use the camera's picture.
- **Pair RAW/JPEG is for display and selection only (2026-12-24).** Pairing never changes a file. A RAW or JPEG with no partner is always shown. *Replaces:* the **Include RAWs** checkbox planned on 2026-12-21.
- **Marks in Review RAW/JPEG Pairs are separate from the Reject flag (2026-12-24).** They last for one review, and only the RAWs marked there are deleted. *Why:* photos rejected elsewhere must not be deleted by surprise.
- **The Photo Viewer opens a pair as its JPEG, and describes only the file on screen (2026-12-26).** *Replaces:* showing both types beside the name in the viewer (Beta 11). The library still names both.

## Editing

- **The Edit panel opens inside the Photo Viewer, on the left (settled 2026-12-24).** *Why:* editing should feel close to Picasa, without a separate editor.
- **More control than Picasa, but not as complex as the Nik software (2026-12-20).**
- **PicCraft uses its own names and look (2026-12-24).** No proprietary terms, and no copy of Picasa's interface.
- **The Showcase frame will show the full-frame focal length, as plain `28mm`, with no setting (2026-12-29; planned for Beta 13).** It comes from the photo; when the camera didn't write one, the real focal length is shown. *Why:* people know cameras by that number: a Ricoh GR IV is a 28mm, not an 18.3mm.
- **History keeps the last 100 steps (2026-12-26).** *Reason not recorded.*
- **Paste Edits replaces only the panels that are ticked, also on photos with edits of their own (2027-01-01).** The window first says how many of them have edits. Crop and straighten starts unticked (2026-12-31), and red-eye and retouch are never copied. *Why:* work already done on a photo isn't lost without warning, a crop often suits only one photo, and a spot fix belongs to one place in one photo.
- **Sharpen is one of the Detail sliders, not an effect (2027-01-02).** Only Detail has it. In the files it is still stored with the effects, so photos sharpened earlier stay the same. *Why:* people look for it beside noise reduction, Texture and Clarity.
- **Editing a RAW can start from the camera's look or the plain sensor data (2026-12-25),** for that photo only. *Why:* changing one photo must not change RAW Settings for the whole program.

## Library, search and speed

- **Imported photos go into `YYYY/YYYY-MM/YYYY-MM-DD words` folders unless another style is chosen (2027-01-01).** The last choices are kept in the settings file. *Why:* it is how the owner arranges photos, but others do it differently.
- **Importing works with memory cards and cameras that show up as a drive, and never deletes from them (2027-01-01).** *Why:* other cameras and phones need separate code for Windows, Mac and Linux, and a card reader does the job.
- **An import adds its new folders to those scanned for RAW files, but never the chosen folder itself (2027-01-01).** *Why:* that would bring in every older RAW below it.
- **The window opens at once, and scanning and thumbnails run in the background (2026-12-11).** *Why:* large libraries froze PicCraft for more than 5 seconds at startup.
- **One change must not rescan the whole library (2026-12-21).** Later starts use a saved list of the library (2026-12-23).
- **Thumbnails are never deleted to save space (2026-12-12).** Only the larger previews are trimmed, with a 1 GB limit by default. Thumbnails of photos no longer in the library can still be removed.
- **Smart albums can't have photos added by hand (2026-12-23).** *Why:* their rule decides what is in them.
- **Choosing more than one tag shows only photos that have them all (2026-12-23).**
- **Ignored folder names apply to the whole application, and allow wildcards (2026-12-19).**
- **Photos on a drive that isn't connected can still be tagged, rated, flagged and captioned (2026-12-30; planned for Beta 15).** The changes wait on this computer and are added to the drive's `.piccraft.json` files when it is back, without replacing them. Tags are combined; PicCraft asks if the stars, flag or caption were also changed elsewhere. *Why:* PicCraft already keeps the thumbnails, so an unplugged drive needn't stop people from organizing.
- **A library is a named list of watched folders (2026-12-30; planned for Beta 15).** Several can be open at once, and a folder can be in more than one. Tags and albums are shared by all of them, and renaming a tag renames it everywhere. An album shows all its photos, with the ones from closed libraries marked. *Why:* people can open just the photos they need, such as one year, without the separate keywords of Lightroom catalogs.
- **`originals` folders are ignored unless you choose otherwise (2026-12-20).** *Why:* in the owner's library they held almost only old Picasa copies. *Replaces:* showing them (2026-12-19).
- **Very large pictures have a size limit (2026-12),** based on the computer's memory. *Why:* unpacking them could use it all up.
- **On a Mac, pieces of memory of 40 MB and more come straight from the system (2026-12-30),** in `app/src/large_memory.rs`. *Why:* macOS's own memory manager kept 2 to 4 GB that PicCraft had already freed. The limit is just above what dragging a slider uses, which is faster to reuse.

## Exporting and privacy

- **Exports go in a folder inside the photo's own folder (2026-12-15).** *Replaces:* a separate folder for each size (Beta 6).
- **RAW, TIFF and JPEG export as JPEG, PNG as PNG and GIF as GIF (2026-12-18).** *Why:* a resized TIFF stayed too large.
- **Exported copies keep their tags and other details (2026-12-13),** and **Remove location** is a choice, off by default (2026-12-21).
- **The map is off until you turn it on (2026-12-24).** *Why:* its pictures come from OpenStreetMap's public server.
- **Nothing is looked up online from a photo's location unless you ask (2026-12-21).**

## Libraries and code

- **Use the shared ArtCraft libraries where they fit (2026-12-19).** *Why:* to standardize on them, with a view to being included in ArtCraft's installer. *Added 2026-12-29:* the main reason is that a library fixed in one place improves every program that uses it. The website will say which ones PicCraft uses.
- **All `craft-libs` parts use one fixed commit, and move together (2026-12-19).** They come from `storytold/craft-libs`, not crates.io, where the same names are published from a different repository.
- **Dates and time zones use `jiff`, not `chrono` (2026-12-29).** *Why:* `chrono` is no longer maintained, and the ArtCraft shared libraries already use `jiff`.
- **New libraries need the owner's approval.** LightCraft's noise reduction was approved on 2026-12-25, and `craft-heif`, with the `heic-rs` it needs, and `craft-cms` on 2026-12-29.
- **PicCraft keeps its own keyword reader beside `craft-metadata` (2026-12-20).** *Why:* in a test on 1,500 photos, the library found fewer keywords in 37 of them. *Confirmed 2026-12-30:* among 18,800 photos, only PicCraft found the tags in 126.
- **`craft-metadata` reads the camera, date, rotation and people (2026-12-30).** PicCraft only adds the dates some programs write in a non-standard form. *Why:* the library read these as well as PicCraft or better, and there is less code to look after. *Look at tags again* if the library learns to read `XPKeywords` and to combine all tag sources.
- **PicCraft stays on egui 0.29 for now (2026-12-09).** ArtCraft's interface library is postponed. *Why:* it needs a much newer egui, and moving is a project of its own.
- **AI-related menus are hidden unless you turn them on (2026-12-09).** *Why:* the normal interface should stay close to Picasa's.

## Releases

- **Free and open source, under the MIT licence (2026-12-09),** and intended to stay free (2026-12-11).
- **Beta N is version `0.N.0` (2026-12-20).** Fixes are `0.N.1`, and `1.0.0` is the first finished release. In public it is still "Beta N". *Why:* the old numbers never moved past 0.1.0.
- **Test builds always show when they were made, and the coming version (2026-12-24).** *Why:* to tell them apart from each other and from releases.
- **Windows gets a setup program, not a portable copy (2026-12-11).** It installs for one user by default. *Why:* no administrator approval is needed.
- **The Mac version is signed and notarized (2026-12-16).** The Windows one isn't signed yet.
- **On the Mac, menus stay inside the window (date not recorded).** *Why:* the Buy Me a Coffee button can stay there.
- **Linux is built from source for now.** There is no Linux installer yet.
- **Installers aren't kept in Git (2026-12-11).** They are uploaded to GitHub Releases by hand.
- **Both installers include the licences of everything PicCraft uses (2026-12-14).**
- **Beta 11 stays as released, without the fix for Pixel DNG details (2026-12-27).** The fix comes with Beta 12, not in a 0.11.1.

## Website and documentation

- **The website is made with Quarto and hosted on GitHub Pages (2026-12-09).** `docs/` is made from `website/` and never edited by hand.
- **The address is `piccraft.dev` (2026-12-22).** *Replaces:* `peter.beens.ca/PicCraft`.
- **Every release has its own page with annotated screenshots (2026-12-14).** A release isn't ready until that page is done.
- **Demonstrations and screenshots use only the Sample Gallery (2026-12-12).** *Why:* no private photos, folders or paths can show.
- **Work is recorded in fixed places:** requests in `prompts.md`, changes in `CHANGELOG.md`, tasks in `tasks.md` and `app/tasks.md`, and, from 2026-12-27, lasting decisions here.
- **Every bug fix and improvement has its own GitHub issue, from Beta 13 on (2026-12-29).** The agent writes the wording in [ISSUES.md](ISSUES.md), and the owner posts it. *Why:* it documents each change, and shows the ArtCraft community how the app is progressing.
