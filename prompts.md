# PicCraft Prompt Log

Program-related user prompts are recorded here in reverse chronological order. Entries are concise paraphrases, not transcripts.

## 2027-01-02T14:10:00-05:00 - A button for each part of a search

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: A search such as `type:raw is:virtual` should show two buttons above the thumbnails, one for each part, instead of one for the whole search.

## 2027-01-02T13:50:00-05:00 - Plan the camera and lens filter for Beta 15

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Write the issue for finding photos by camera, lens and exposure settings, and plan it for Beta 15. Issue #50 (`type:raw`) is posted.

## 2027-01-02T13:45:00-05:00 - Search for RAW files, and an idea for camera filters

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Build and document `type:raw`, which finds every RAW file, instead of making a DNG findable by the name of its NEF. Also asked whether search could offer lists of cameras, lenses and ISO ranges, as other open-source photo editors do.

## 2027-01-02T13:30:00-05:00 - Searching for NEF misses converted photos

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Asked for comments on a workflow problem: a search for NEF finds the RAW files from a Nikon camera, but no longer finds a photo once it is converted to DNG.

## 2027-01-02T13:10:00-05:00 - Move Sharpen to Detail

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Move Sharpen from the effects to the Detail sliders in the Edit panel, for Beta 14. Issues #48 and #49 are posted.

## 2027-01-02T09:58:00-05:00 - Explain the noise settings

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Explain in the slider's hover text, in Help and on the website how Denoise RAW and Noise Reduction work together. Also asked why there is no Sharpen slider.

## 2027-01-02T09:45:00-05:00 - Build the message about a RAW's edits

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: When an edited RAW is left, a small message says that the edits are kept in PicCraft and the file isn't changed, and offers to export it. It can be turned off, which is remembered in the settings file.

## 2027-01-01T14:18:00-05:00 - Flicker while editing a RAW, and no word about saving

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Stop the screen from flickering and the thumbnail strip from going blank during Denoise RAW and after picking a neutral color. Also asked whether PicCraft should say, when leaving an edited DNG, that the edits are kept but the file isn't changed, and suggest exporting it.

## 2027-01-01T14:09:00-05:00 - No batch conversion to DNG

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Converting several NEFs or a whole folder at once isn't needed at this time. Issues #40 to #45 are posted, for Beta 14's remaining changes and Beta 15's RAW work.

## 2027-01-01T13:46:00-05:00 - A NEF and its DNG are separate photos

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: The JPEG stays paired with its NEF, and the converted DNG is a photo of its own, so that either can be deleted alone. After each conversion, PicCraft asks what to do with the NEF and remembers the choice, unless the settings say to do it without asking.

## 2027-01-01T13:24:00-05:00 - The editor jumped to another photo after converting

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: After converting a NEF found by searching for "NEF", the editor showed the first search result instead of the new DNG. Fix this, and consider letting the search include the DNG.

## 2027-01-01T13:08:00-05:00 - Build the conversion to DNG

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: With Adobe's DNG Converter installed, editing a High Efficiency NEF should convert it to DNG instead of still asking for the converter.

## 2027-01-01T13:05:00-05:00 - PicCraft converts High Efficiency NEFs itself

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: The window shouldn't make converting by hand look like the normal way. It only asks people to install Adobe's DNG Converter, and PicCraft then converts the files to DNG itself.

## 2027-01-01T12:52:00-05:00 - Security policy

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Add a security policy in the form that is usual for repositories. It says that there is no telemetry, and when and how PicCraft checks for updates.

## 2027-01-01T12:47:00-05:00 - What happens to the NEFs after converting to DNG

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Keeping both a NEF and its DNG wastes space, so offer to move the NEFs to the `.PicCraft` folder. If a NEF stays in place, it and its DNG show as one photo and the DNG is edited. Stars, tags, captions and the like go along to the DNG. The advice window gets something like **Remind Me Later** instead of a way to turn it off.

## 2027-01-01T12:30:00-05:00 - Recommend Adobe's DNG Converter for High Efficiency NEFs

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: When PicCraft finds Nikon NEFs it can't read, show a window that recommends downloading Adobe's DNG Converter. After that, work out together how to convert them right away through the converter's command line.

## 2027-01-01T11:06:00-05:00 - Try a decoder for High Efficiency NEFs

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Try the `ticoraw` library on High Efficiency NEFs, outside PicCraft. If it is used, its licence and patent notice must be covered everywhere PicCraft lists its licences.

## 2027-01-01T10:45:00-05:00 - Ways to read or convert High Efficiency NEFs

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Before building anything, compare the ways to handle RAW files PicCraft can't read: converting them to DNG, Adobe's DNG Converter and its command line, other libraries, and what LightCraft and PhotoCraft do.

## 2027-01-01T10:33:00-05:00 - When a RAW's sensor data can't be read

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: People expect to edit the full RAW. Work out what they should do when PicCraft can only use the camera's JPEG, as with a High Efficiency NEF, and how the Edit panel can make that clear.

## 2027-01-01T09:48:00-05:00 - Build the RAW editing changes for Beta 14

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Build #37, which says whether the Edit panel uses the RAW data or the camera's JPEG, and #38, which keeps edits to RAW files without putting pictures in the originals folder.

## 2027-01-01T09:45:00-05:00 - Answers on RAW editing and Save As

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Build high-precision RAW editing before Save As, offer TIFF and DNG and remember the last choice, keep existing `.edited.jpg` files until the new drawing has been checked against them, and use **Keep My Edits** and **Show the Original** after Save As. The editor must also show clearly whether it is using a RAW's sensor data or an embedded JPEG.

## 2027-01-01T09:33:00-05:00 - RAW quality, and the plan for Betas 14 and 15

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Find out whether PicCraft edits real RAW data and where precision is lost, compare compressed TIFF with rendered DNG, and explain when `.edited.jpg` files are made. Update the plan for review: RAW editing without picture files and Paste Edits in Beta 14, and Save As, also for virtual versions, in Beta 15. Nothing is built yet, and no existing file is deleted or migrated.

## 2027-01-01T09:08:00-05:00 - The design for editing RAW files

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Check the revised design against the code and the earlier decisions, write the issue wording, and ask about what is still open, before building anything. An edited RAW stays one photo, drawn from edit steps that are kept as they are made, with no pictures in `.PicCraft`. Versions are made only when asked for, and Save As makes a high-quality file beside the RAW, as TIFF or rendered DNG.

## 2027-01-01T04:30:00-05:00 - Where edits to RAW files go

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: The `.PicCraft` folder must hold only originals, never edits. Make a note to discuss it in the morning, and think through alternatives. The owner's idea: editing a RAW makes a version at once, and saving it later asks for a format, perhaps DNG or TIFF.

## 2027-01-01T03:55:00-05:00 - Copy edits from one photo to others

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Build #32, Copy Edits and Paste Edits. On photos that already have edits, replace only the ticked panels, keep the rest, and say first how many photos have edits.

## 2027-01-01T03:35:00-05:00 - Hold the spacebar to move around a photo

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Go on with the next item for Beta 14, which is #33: hold the spacebar to move around a photo while an Edit tool is in use.

## 2027-01-01T02:30:00-05:00 - Build importing from a memory card

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Build #36 for memory cards and drives only. Folders are `YYYY/YYYY-MM/YYYY-MM-DD words` by default, with other styles to choose from, and the last choices are kept in the settings file.

## 2027-01-01T02:21:00-05:00 - Camera import, and what goes in Beta 14

Environment: XPS-8950 | Agent: Claude Code | Model: claude-opus-5-6

Goal: Write an issue for importing photos from a camera, to be built next. Beta 14 also gets #33, #32, #25 and #15; #26 and #27 move to Beta 15. Stopping a scan (#35) works.

## 2026-12-31T17:31:00-05:00 - Library empty after stopping a scan

Environment: XPS-8950 | Agent: Claude Code

Goal: After stopping a scan, PicCraft showed zero pictures. The photos it already knew should stay listed.

## 2026-12-31T17:25:00-05:00 - Stop a folder scan

Environment: XPS-8950 | Agent: Claude Code

Goal: Add a way to stop the scan of a watched folder and take the folder off the list. A cloud drive added by mistake was still being counted after an hour, and restarting PicCraft only began again. 

## 2026-12-31T10:42:00-05:00 - Statement of independence in the README

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Clean up README's statement of independence to match the website's footer.

## 2026-12-31T10:09:00-05:00 - Beta 13 Mac installer

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Build the signed and notarized Mac installer for Beta 13.

## 2026-12-31T10:01:09-05:00 - Beta 13 release notes, screenshots and website

Environment: XPS-8950 | Agent: Claude Code

Goal: Prepare the release notes, annotated screenshots and website page for Beta 13.

## 2026-12-31T09:52:43-05:00 - Beta 12 video on the website

Environment: XPS-8950 | Agent: Claude Code

Goal: Add the YouTube video about Beta 12 to the website's Revisions page.

## 2026-12-31T09:40:00-05:00 - Windows setup file for Beta 13

Environment: XPS-8950 | Agent: Claude Code

Goal: The tests on the Mac went well, so prepare the Windows setup file for Beta 13.

## 2026-12-31T09:21:06-05:00 - Close all sections of the Edit panel

Environment: XPS-8950 | Agent: Claude Code

Goal: Like the double chevrons above the folder list, add a double-up one to the Edit panel that closes all its sections at once.

## 2026-12-31T09:15:49-05:00 - Memory test, and moving around with the spacebar

Environment: XPS-8950 | Agent: Claude Code

Goal: Check PicCraft's memory on Windows while RAW photos are denoised and saved. Add a task for moving around a photo while holding the spacebar, if that is common practice; not to be built yet.

## 2026-12-31T08:57:12-05:00 - Copy edits from one photo to another

Environment: XPS-8950 | Agent: Claude Code

Goal: Restoring Picasa's original works well. Plan a way to copy a photo's edits to another photo, with a small window that has one checkbox for each panel that was used. Draft the issue and add it to the task list; not to be built yet.

## 2026-12-31T08:45:06-05:00 - Restore Picasa's original beside the photo

Environment: XPS-8950 | Agent: Claude Code

Goal: Instead of editing Picasa's original in place, restore it as an ordinary photo in the picture folder, with a name such as photo_original. Agreed: copy it and leave Picasa's own file where it is.

## 2026-12-31T08:39:54-05:00 - Save as New Version from Picasa's original

Environment: XPS-8950 | Agent: Claude Code

Goal: Editing Picasa's original is much easier now, but Save as New Version is off while it is open. Make it work.

## 2026-12-31T08:25:34-05:00 - Editing Picasa's original, and a third straightening line

Environment: XPS-8950 | Agent: Claude Code

Goal: Make it easier to edit Picasa's original, because Show Picasa's Original looks as if it lets you edit and doesn't. Check that logic. Also let Straighten with Lines use a third line.

## 2026-12-30T23:35:40-05:00 - Show Picasa's Original, and originals that move along

Environment: XPS-8950 | Agent: Claude Code

Goal: Restoring from Picasa's originals works. Name Picasa on the Show Original button when that is the picture it shows, and take Picasa's originals along when a photo is moved, renamed or deleted.

## 2026-12-30T23:18:11-05:00 - Show Original with Picasa's originals

Environment: XPS-8950 | Agent: Claude Code

Goal: The Picasa edit had not been saved; once saved, PicCraft noticed it at once. In the Edit panel, Show Original should show the untouched photo that Picasa kept.

## 2026-12-30T23:06:46-05:00 - A Picasa edit doesn't show in PicCraft

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out why a photo made black and white and saved in Picasa still shows in color in PicCraft, also after Refresh Thumbnails and Rescan Folder, and fix it. Asked after a review of what is left for Beta 13.

## 2026-12-30T22:36:38-05:00 - Switch to craft-metadata, except for tags

Environment: XPS-8950 | Agent: Claude Code

Goal: Stop testing and decide. Record that `craft-metadata` reads the camera, date, rotation and people while PicCraft keeps reading tags, and make the switch. Find out whether ArtCraft knows about the tags its library misses, and possibly open an issue there.

## 2026-12-30T22:15:57-05:00 - PC photo comparison

Environment: XPS-8950 | Agent: Claude Code

Goal: Compare PicCraft's own photo readers with `craft-metadata` on the PC. The first full run showed no output and was stopped; the shorter run finished, and its counts were handed over to judge and record.

## 2026-12-30T17:28:20-05:00 - Issues for libraries and disconnected drives

Environment: XPS-8950 | Agent: Claude Code

Goal: Draft the two GitHub issues. Albums show all their photos and mark those from closed libraries. When a drive returns, PicCraft asks which stars, flag or caption to keep if both sides changed them.

## 2026-12-30T17:14:45-05:00 - How several libraries work, and disconnected drives

Environment: XPS-8950 | Agent: Claude Code

Goal: A library is a list of watched folders, and several can be open at once. Folders can be in more than one, albums are shared, and renaming a tag changes it everywhere. Work out how albums show photos from closed libraries. Let people tag and rate photos on external drives that aren't connected.

## 2026-12-30T17:08:26-05:00 - Several libraries with shared tags

Environment: XPS-8950 | Agent: Claude Code

Goal: For Beta 14, let people have and open several libraries instead of one. Unlike Lightroom catalogs, they share a common set of tags. Find out whether this was already documented.

## 2026-12-30T16:47:00-05:00 - Settings window planned

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Draft the issue for one Settings window that gathers the settings now spread over the menus, planned for Beta 14.

## 2026-12-30T16:33:00-05:00 - Edit panel after saving, and a Settings window

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Keep the Edit panel on screen while PicCraft picks up changed files, and consider whether one Settings window would organize the settings better.

## 2026-12-30T12:49:00-05:00 - Show Original after saving

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Fix Show Original, which could show the edited photo instead of the original right after saving.

## 2026-12-30T08:31:00-05:00 - Open With on Linux

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Make it easier to add a program under Open With Options on Linux, where it is hard to tell which file to choose.

## 2026-12-30T07:49:00-05:00 - Memory while editing

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Find out why PicCraft uses so much memory while a photo is being edited, and free what can be freed.

## 2026-12-29T22:56:00-05:00 - Color profiles

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Use the shared `craft-cms` library, now approved, to show photos that carry a color profile in their real colors.

## 2026-12-29T22:44:00-05:00 - HEIC photos

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Add the shared `craft-heif` library, now approved, so that PicCraft can show HEIC photos from iPhones.

## 2026-12-29T21:58:00-05:00 - Toolbar, color tutorial and shared libraries

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Fix the toolbar buttons that overlap in a narrow window, make the tutorial on correcting colors, review which ArtCraft libraries PicCraft can use, and add a web page about them.

## 2026-12-29T21:38:30-05:00 - Shorter website footer

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Take Craft Anything out of the footer's statement of independence.

## 2026-12-29T21:34:30-05:00 - Tutorial on correcting colors

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Draft an issue for a tutorial, in the program and on the website, that shows how to correct a photo's colors by clicking something white or neutral gray.

## 2026-12-29T21:33:00-05:00 - Issues before code

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Write the GitHub issue for a feature before building it, starting with pasting pictures.

## 2026-12-29T21:31:00-05:00 - Paste a picture into a folder

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Let the user right-click a folder and paste a picture as a new file named with the ISO date and time, with PicCraft choosing between PNG and JPEG.

## 2026-12-29T21:15:00-05:00 - Three Beta 13 fixes

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Fix the wrong photo that can appear after a delete during a search, then the header buttons that cover the title, then the Sample Gallery reset that removes a kept original.

## 2026-12-29T21:01:09-05:00 - Replace chrono with jiff

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Explain why `jiff` was chosen, then replace the `chrono` date library with it. The first eleven Beta 13 issues are posted.

## 2026-12-29T20:46:14-05:00 - Document every change with a GitHub issue

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: From now on, record each bug fix and improvement as a GitHub issue. Set up a way to track them in the project's documentation, with the wording written for the owner to post.

## 2026-12-29T20:46:14-05:00 - Beta 13: first round, and the ArtCraft libraries

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Build the Beta 13 tasks in the recommended order: the withdrawn font library, the Sample Gallery reset, the Showcase focal length and the `craft-libs` update. Picasa's originals wait for the PC, and will go along when a photo is moved, renamed or deleted. Add a task to use the ArtCraft shared libraries as much as possible and present them on the website.

## 2026-12-29T14:35:36-05:00 - Sample Gallery reset: task for Beta 13

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Add a Beta 13 task to fix Reset Sample Gallery, which leaves behind virtual versions made of the sample photos.

## 2026-12-29T10:52:02-05:00 - Showcase focal length: decision

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Show the full-frame focal length on the Showcase frame as plain "28mm", without a setting.

## 2026-12-29T10:50:49-05:00 - Full-frame focal length on the Showcase frame

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Consider, for Beta 13, always showing the full-frame equivalent focal length on the Showcase frame, such as 28 mm instead of 18.3 mm for a Ricoh GR IV.

## 2026-12-29T10:49:52-05:00 - Picasa's originals: decision

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Read the originals Picasa kept, but always save PicCraft's own in `.PicCraft`.

## 2026-12-29T10:45:57-05:00 - Use Picasa's originals folder

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Consider, for Beta 13, whether PicCraft should recognize and use the hidden folder where Picasa kept original photos, for people switching from Picasa, and use its own `.PicCraft` folder when there isn't one.

## 2026-12-29T10:37:07-05:00 - Library check: tasks for Beta 13

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Review the weekly library check (issue 4) for anything of concern, and add what it needs to the tasks for Beta 13.

## 2026-12-29T09:52:11-05:00 - Windows installer for Beta 12

Environment: XPS-8950 | Agent: Claude Code

Goal: Build the release version of the Beta 12 Windows installer, for release today.

## 2026-12-29T09:43:12-05:00 - Build the Mac installer and set the release date

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Build and sign the Beta 12 Mac installer. Set the release date to December 29, 2026. Don't commit yet.

## 2026-12-29T09:34:24-05:00 - More collage settings, later

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Add a task for a future version: more settings for the collage, such as the gap around the outside.

## 2026-12-29T09:34:24-05:00 - Prepare the Beta 12 release

Environment: m4-mini | Agent: Claude Code | Model: claude-opus-5-6

Goal: Beta 12 is tested on the Mac and the PC. Start preparing its release notes and release versions, and first check that the whole website is up to date.

## 2026-12-28T14:11:58-05:00 - Wrap up Beta 12 and the website

Environment: XPS-8950 | Agent: Claude Code

Goal: Finish this version. Bring the whole website up to date, including the list of revisions, the Beta 12 page and the feature pages.

## 2026-12-28T13:02:27-05:00 - Progress at startup

Environment: XPS-8950 | Agent: Claude Code

Goal: Show progress in the status bar while PicCraft checks the folders after starting, and shorten the pauses during that time.

## 2026-12-28T11:52:25-05:00 - Rotated photo looks squished

Environment: XPS-8950 | Agent: Claude Code

Goal: Rotating a photo in the Photo Viewer squishes it, because its width and height are not swapped. Fix it.

## 2026-12-28T11:49:52-05:00 - Fit-all thumbnail size

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out why double-clicking the thumbnail size slider, with the panels hidden, leaves some thumbnails off the screen.

## 2026-12-28T11:02:51-05:00 - Community links, one control fewer, and window freezes

Environment: XPS-8950 | Agent: Claude Code

Goal: Link the PicCraft subreddit and YouTube playlist from the website. Remove the Noise & Texture section from the Edit panel, since Detail already has both sliders. Find out why the program keeps locking up briefly, most noticeably when changing folders.

## 2026-12-28T10:51:38-05:00 - Color Noise Reduction does nothing visible

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out why Color Noise Reduction makes no visible difference on a photo with a lot of color noise, and fix it.

## 2026-12-28T09:50:15-05:00 - Shadows, a maximized photo and more search terms

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the Shadows slider affect only shadows. Let the sidebars and thumbnails be hidden to give the photo viewer the most room, as in Lightroom, and let the left sidebar collapse on its own like the right one. Add `rating:` and `is:virtual` to the search.

## 2026-12-27T10:36:09-05:00 - Deleted photos keep their thumbnails

Environment: XPS-8950 | Agent: Claude Code

Goal: Fix photos deleted while comparing keeping their thumbnails, which the owner calls entirely unacceptable. PicCraft also stopped responding for about 3 seconds after each delete.

## 2026-12-27T10:24:05-05:00 - Virtual versions of a photo

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep several edited versions of one photo without saving more picture files, and mark the virtual ones among the thumbnails. Include it in Beta 12. Each version gets its own stars, flags, tags and so on.

## 2026-12-27T10:22:35-05:00 - More margin for two lines on a Showcase frame

Environment: XPS-8950 | Agent: Claude Code

Goal: Widen the margin of a Showcase frame a little when a second line of text is added, because the words sat almost on the bottom edge.

## 2026-12-27T10:17:56-05:00 - Check a reminder about teaching advanced search

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out whether choosing fields in Search Options already fills the search box with the matching advanced syntax, while several fields keep matching with OR. It doesn't, so it was added to the task list.

## 2026-12-27T10:13:22-05:00 - Add a toy camera effect

Environment: XPS-8950 | Agent: Claude Code

Goal: Add an effect like Picasa's Holga-ish, if it raises no copyright or trademark problem. The look is used under a plain name, Toy Camera.

## 2026-12-27T10:10:26-05:00 - Linux file windows, and unreadable diagnostics buttons

Environment: XPS-8950 | Agent: Claude Code

Goal: Make file and folder windows open in front of PicCraft on Linux instead of behind it. Make the two white buttons in Performance Diagnostics readable.

## 2026-12-27T09:54:26-05:00 - Reread DNGs once, and plan video

Environment: XPS-8950 | Agent: Claude Code

Goal: Have Beta 12 reread, once and in the background, the DNGs that Beta 11 read incompletely. Add video playback to the roadmap, with tags for videos kept only in PicCraft's JSON files.

## 2026-12-27T09:47:07-05:00 - Add a decisions record

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep a record of the project's lasting decisions in `DECISIONS.md`, filled in from earlier conversations and project records. Leave Beta 11 as released, and deliver the outstanding fixes in Beta 12.

## 2026-12-27T09:37:56-05:00 - Record Linux feedback and a support email task

Environment: XPS-8950 | Agent: Claude Code

Goal: Add the feedback from an Ubuntu Studio user to the task list: file windows opening behind PicCraft, choosing a program for Open With, a withdrawn font library, and Linux install page changes. Also add a task to show peter@piccraft.dev as the support contact.

## 2026-12-26T12:57:12-05:00 - Name only the file on screen, and record the rescan notes

Environment: XPS-8950 | Agent: Claude Code

Goal: Record the Rescan Folder and Refresh Thumbnails discussion in the task list without building it. For a RAW/JPEG pair, open the JPEG first, and make the Photo Viewer's title and the Inspector name and describe only the file on screen, following the J / RAW switch.

## 2026-12-26T12:50:48-05:00 - Note the Beta 11 fix, and discuss rescanning

Environment: XPS-8950 | Agent: Claude Code

Goal: Record in the task list that the DNG details fix must go into the Beta 11 branch before its release, and discuss whether Rescan Folder, rather than Refresh Thumbnails, should reread what is inside the files. No automatic rereading.

## 2026-12-26T12:28:10-05:00 - Camera settings missing for a Pixel DNG

Environment: XPS-8950 | Agent: Claude Code

Goal: Fix the frame saying that a DNG doesn't say how it was taken, although the Inspector shows its camera details.

## 2026-12-26T12:05:58-05:00 - Review and consolidate the task lists

Environment: XPS-8950 | Agent: Claude Code

Goal: Review and update the task list, and consolidate it into finished and outstanding sections.

## 2026-12-26T08:48:04-05:00 - Panels open at the size of their contents

Environment: XPS-8950 | Agent: Claude Code

Goal: Make a panel that is opened size itself to its contents.

## 2026-12-26T08:45:04-05:00 - Caption and alt text in their own panel

Environment: XPS-8950 | Agent: Claude Code

Goal: Move the caption and alt text out of Photo Info into an Inspector section of their own.

## 2026-12-26T08:42:46-05:00 - Highlight a smart album's stars in the menu

Environment: XPS-8950 | Agent: Claude Code

Goal: When a smart album about ratings is open, highlight its rating in the Ratings & Flags menu, not only in the chip and button.

## 2026-12-26T08:17:57-05:00 - Flags in smart album rules

Environment: XPS-8950 | Agent: Claude Code

Goal: Let smart album rules use Picked and Rejected flags, and combine stars with tags and other conditions.

## 2026-12-26T08:04:01-05:00 - Feedback on saving edits, and smart album rules

Environment: XPS-8950 | Agent: Claude Code

Goal: Fix the partly hidden "Also save an edited JPEG" checkbox, and grey it out when there is nothing to save. Drop Remove Lines, and let a double-click on the Straighten slider undo the straightening. Stress in the documentation that editing a RAW doesn't change the RAW file, and that an edited copy has to be exported or saved as a JPEG. Show an open smart album's conditions as chips, and highlight Ratings & Flags when it depends on them.

## 2026-12-26T00:42:32-05:00 - RAW saving approved, and a task to rethink RAW

Environment: XPS-8950 | Agent: Claude Code

Goal: Go ahead with the proposal for saving edits to RAW files. Offer "Also save an edited JPEG" only for RAWs, because a JPEG is saved in place with its original in the hidden folder. Add a task to reconsider how RAW files are treated, perhaps converting NEFs to DNG, to be talked through first.

## 2026-12-26T00:39:42-05:00 - Edits inside a DNG

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out whether edits can be saved in a DNG file and undone later.

## 2026-12-26T00:38:35-05:00 - How saving should work

Environment: XPS-8950 | Agent: Claude Code

Goal: Show a RAW's edits in its thumbnail, and perhaps save an edited JPEG beside it. Add a Save button and a File menu command, ask before leaving unsaved edits, keep the edits in the folder's JSON file, add a history panel of up to 100 steps, and take the original along when a photo is moved, renamed or deleted.

## 2026-12-26T00:33:28-05:00 - Save edited photos

Environment: XPS-8950 | Agent: Claude Code

Goal: On a new branch, save edits to the photo and make its thumbnail again. Keep the original in a hidden `.PicCraft` folder, as Picasa did, and the edits in the JSON file, so a saved photo can be edited again from its original and its edits replayed.

## 2026-12-26T00:23:00-05:00 - Showcase details for a NEF

Environment: XPS-8950 | Agent: Claude Code

Goal: Fix the Showcase frame not showing the camera settings of a NEF.

## 2026-12-26T00:15:00-05:00 - Showcase frame and print sizes

Environment: XPS-8950 | Agent: Claude Code

Goal: Add a frame like those seen in photography videos: a thin white line around the photo, a dark gray background lighter in the middle, and the aperture, focal length, shutter speed and ISO below with pipes between them. Offer common print sizes (3 x 5, 3.5 x 5, 4 x 6, 5 x 7, 8 x 10, 8 x 12), so exported copies have the right shape for a picture frame.

## 2026-12-25T23:56:00-05:00 - Zoom keeps the panned position

Environment: XPS-8950 | Agent: Claude Code

Goal: Fix zooming after panning to the right side of a photo, which slid back to the center instead of staying on that side.

## 2026-12-25T09:26:00-05:00 - Gentler Light sliders, clipping indicator, Noise & Texture

Environment: XPS-8950 | Agent: Claude Code

Goal: Make Highlights and Exposure less touchy. Fix the Alt clipping view, which missed highlights blown out by Whites when Highlights was lowered. Add a control, perhaps in its own section, whose amount is the sum of Noise Reduction and Texture, so that 100% makes the two add up to 100.

## 2026-12-25T08:55:00-05:00 - Denoise RAW and a gentler Exposure

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the Exposure slider less touchy, and add LightCraft's denoise code to PicCraft as a new library.

## 2026-12-25T08:27:00-05:00 - RAW starting point, Straighten angle and Warm

Environment: XPS-8950 | Agent: Claude Code

Goal: Let a RAW being edited start from the camera's own look without changing RAW Settings, and add or list starting profiles. Show the angle of a drawn line on the Straighten slider. Have Warm, and similar effects, move the Color sliders. Add AI noise reduction like LightCraft's if possible. Make clear what the Color Noise slider does.

## 2026-12-25T08:04:00-05:00 - AI Denoise in LightCraft

Environment: XPS-8950 | Agent: Claude Code

Goal: Consider LightCraft's AI Denoise as well when choosing how PicCraft reduces noise.

## 2026-12-25T08:02:00-05:00 - Noise reduction and simpler Compare icons

Environment: XPS-8950 | Agent: Claude Code

Goal: Drop the third Compare icon, so that clicking the one in use turns it off. Add noise reduction, after checking how LightCraft and PhotoCraft do it and whether an ArtCraft shared library covers it.

## 2026-12-25T07:42:00-05:00 - Edit panel, seventh round

Environment: XPS-8950 | Agent: Claude Code

Goal: When a JPEG and RAW are paired, ask which one to edit. Make the Highlights slider less touchy. Let a frame color be picked from the photo, perhaps from the existing color picker. In the color picker, have the F button's hint also say what a click changes it to.

## 2026-12-25T06:59:00-05:00 - Edit panel, sixth round

Environment: XPS-8950 | Agent: Claude Code

Goal: Show clipping while Alt is held at the Light sliders, as Lightroom does. Make the Fit and 1:1 buttons do what they say. Keep the edits when the photo is rotated. Let the ends of straightening lines be moved, double-clicks reset sliders, and frames be saved and loaded. Say "or white" on the neutral gray picker. Close the map section and mark its title when a photo has no GPS data. While cropping, allow dragging either the crop or the photo.

## 2026-12-25T06:26:00-05:00 - Edit panel sections and new sliders

Environment: XPS-8950 | Agent: Claude Code

Goal: Add Vibrance, Clarity and Tint, and arrange the sliders like LightCraft's: Light (Exposure of 5 stops each way, Contrast, Highlights, Shadows, Whites, Blacks), Color (Temperature, Tint, Vibrance, Saturation), and Texture, Clarity and Dehaze. Put each group, and the basic fixes with Crop, in collapsible panels like those on the right. Turn the Compare choices into small icons above the picture. Asked whether Temperature is in Kelvin.

## 2026-12-25T06:18:00-05:00 - Export in the Edit panel

Environment: XPS-8950 | Agent: Claude Code

Goal: Make Export easy to find in the Edit panel, and stop an ordinary export from leaving out the edits.

## 2026-12-24T23:20:00-05:00 - Frame names, export of edits, and lines for Straighten

Environment: XPS-8950 | Agent: Claude Code

Goal: Call the two borders the inner frame and the outer frame, and explain how Mat differs from Border. Close up the gap between the two lines of frame text. Allow edited photos to be exported although they can't be saved yet, with RAW files exported as JPEG and perhaps a choice of format later. Let Straighten work from drawn lines: one line turns the photo, two lines deskew it.

## 2026-12-24T23:12:00-05:00 - E for Edit

Environment: XPS-8950 | Agent: Claude Code

Goal: Use the E key to open the Edit panel.

## 2026-12-24T23:10:00-05:00 - Effect tabs, map, collage and web page

Environment: XPS-8950 | Agent: Claude Code

Goal: Sort the effects into tabs, with a dot on those in use, plain names and a look that isn't Picasa's. Add a map to the Inspector, greyed out for photos without a GPS position, that can be enlarged for a moment. Add a picture collage. Export a web page from the Photo Tray, an album or the selected photos.

## 2026-12-24T23:05:00-05:00 - Edit panel, third round

Environment: XPS-8950 | Agent: Claude Code

Goal: Start the Highlights slider in the middle; let people pick the sharp spot for Soft Focus; add two lines of text to the Instant frame with a choice of font, size and color; allow two borders, each with its own size and color; save and load effects; add Contrast and Dehaze sliders; and suggest other suitable sliders.

## 2026-12-24T22:42:00-05:00 - Beta 12 build says Beta 11

Environment: XPS-8950 | Agent: Claude Code

Goal: Correct the version number, as the Beta 12 build still calls itself Beta 11. Preliminary builds should always show the time they were made as well.

## 2026-12-24T21:57:00-05:00 - Edit panel feedback

Environment: XPS-8950 | Agent: Claude Code

Goal: Improve the Edit panel after trying it: a Shadows slider that starts in the middle and works both ways, a live histogram, before/after comparison like Topaz Photo's (vertical and horizontal split with a draggable divider, and a quick toggle), and a compact panel of suitable controls for each effect, with its own reset. Keep editing non-destructive and previewed in real time.

## 2026-12-24T20:46:00-05:00 - Build the six Beta 12 features

Environment: XPS-8950 | Agent: Claude Code

Goal: Build all six agreed features on the Beta 12 branch, with local commits: the selected-pairs review, the Photo Tray, and demonstration versions of frames, basic fixes, light and color, and effects.

## 2026-12-24T20:42:00-05:00 - Libraries needed for Beta 12

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out which additional libraries the six Beta 12 features would need.

## 2026-12-24T20:39:00-05:00 - Scope of one Beta 12 build

Environment: XPS-8950 | Agent: Claude Code

Goal: After listing the outstanding major features, ask whether the selected-pairs review, Photo Tray, frames, basic fixes, light and colour, and effects could be built in one pass, with the editing tools as demonstrations that save nothing.

## 2026-12-24T20:35:00-05:00 - Start Beta 12

Environment: XPS-8950 | Agent: Claude Code

Goal: Start a new branch for Beta 12 work, now that the Beta 11 changes are committed and pushed.

## 2026-12-24T15:19:00-05:00 - Switch between a pair's JPEG and RAW in the viewer

Environment: XPS-8950 | Agent: Claude Code

Goal: When RAW/JPEG pairs are shown as one photo, add a small J / RAW switch to the Photo Viewer's title bar, without covering the picture, to change between the JPEG and the RAW.

## 2026-12-24T15:14:00-05:00 - Thumbnails queued after a restart

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out why 740 thumbnails were queued after a restart when no folders had been added, and why the progress display stayed at 0% and then disappeared without counting down.

## 2026-12-24T15:08:00-05:00 - Photo Tray for Beta 12, and is Beta 11 ready?

Environment: XPS-8950 | Agent: Claude Code

Goal: Put the Photo Tray on the Beta 12 list, and check whether Beta 11 is ready to wrap up.

## 2026-12-24T15:07:00-05:00 - Picasa's hold section

Environment: XPS-8950 | Agent: Claude Code

Goal: Add a task for Picasa's bottom-left hold section, where held photos could be uploaded to Google Photos, emailed, printed, exported or added to an album. Either build it or explain on the website why it isn't necessary now.

## 2026-12-24T15:02:00-05:00 - Show both RAW buttons in the tutorial

Environment: XPS-8950 | Agent: Claude Code

Goal: Show the Mark for Delete and Delete RAW buttons of Review RAW/JPEG Pairs in its tutorial, which left them out.

## 2026-12-24T14:57:00-05:00 - Beta 12: review only the selected pairs

Environment: XPS-8950 | Agent: Claude Code

Goal: Add to the Beta 12 list: when photos are selected, Review RAW/JPEG Pairs should cover only those photos, whether or not Pair RAW/JPEG is on.

## 2026-12-24T14:31:00-05:00 - Show when a folder still has RAW files to add

Environment: XPS-8950 | Agent: Claude Code

Goal: Improve the logic for showing the Pair RAW/JPEG checkbox. A folder showed it as if its RAW files had been added, but Scan for RAW then found many more.

## 2026-12-24T13:59:00-05:00 - Steady zoom around 100%

Environment: XPS-8950 | Agent: Claude Code

Goal: Stop the Photo Viewer flickering between zoom levels as the zoom passes through 100%. Zooming at the extremes already works well.

## 2026-12-24T13:25:00-05:00 - Pair names in Compare, filmstrip marks and the J+RAW label

Environment: XPS-8950 | Agent: Claude Code

Goal: Show the RAW type beside a pair's name in Compare too, show ratings and flags on the filmstrip's thumbnails, and move the J+RAW label to the top of the thumbnail so it doesn't cover the picture.

## 2026-12-24T12:58:00-05:00 - Show that a pair's actions affect both files

Environment: XPS-8950 | Agent: Claude Code

Goal: In the Photo Viewer, add the RAW type to a joined photo's name, such as `/DNG` or `/NEF`, so it is clear that actions apply to both files.

## 2026-12-24T12:50:00-05:00 - Lock down Beta 11

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep the RAW features as they work now and prepare Beta 11 for release: release notes, setup file, features list, README, website and new RAW tutorials. Stress everywhere that bringing in RAW files takes time, like a Lightroom import.

## 2026-12-24T12:45:15-05:00 - RAW compatibility list for the website

Environment: XPS-8950 | Agent: Claude Code

Goal: List every RAW file format PicCraft can currently read, and add that compatibility list to the website when Beta 11 is posted.

## 2026-12-24T12:42:03-05:00 - Decide how to handle Nikon Zf RAWs

Environment: XPS-8950 | Agent: Claude Code

Goal: Find what can be done about the owner's Nikon Zf High Efficiency NEFs, which PicCraft can't develop from the sensor data.

## 2026-12-24T12:33:40-05:00 - Keep pairs together in Compare

Environment: XPS-8950 | Agent: Claude Code

Goal: With Pair RAW/JPEG on, Compare should treat each RAW and JPEG as one photo, so that many images can be deleted quickly.

## 2026-12-24T11:25:50-05:00 - Build Review RAW/JPEG Pairs

Environment: XPS-8950 | Agent: Claude Code

Goal: Build Review RAW/JPEG Pairs for Beta 11, as designed.

## 2026-12-24T11:03:11-05:00 - Settle marks and confirmation for Review RAW/JPEG Pairs

Environment: XPS-8950 | Agent: Claude Code

Goal: Arrows move between pairs. Only RAWs marked in the current review are deleted at the end, never photos rejected elsewhere. Marks need not survive closing PicCraft, and Delete RAW follows Confirm Before Delete.

## 2026-12-24T11:01:13-05:00 - Pair DNGs named with _dng

Environment: XPS-8950 | Agent: Claude Code

Goal: Match files ending in `_dng.dng` to the camera's JPEG when pairing, because the owner names DNGs that way to tell exports made from them apart.

## 2026-12-24T10:59:03-05:00 - Shape Review RAW/JPEG Pairs

Environment: XPS-8950 | Agent: Claude Code

Goal: Name the mode Review RAW/JPEG Pairs and base it on the Compare Photos window, with Delete, Mark for Delete and arrows to the next or previous pair. Decide whether Mark for Delete should use the Reject flag.

## 2026-12-24T10:55:29-05:00 - Discuss a mode for pruning unneeded RAWs

Environment: XPS-8950 | Agent: Claude Code

Goal: Discuss a mode that steps through a folder's RAW/JPEG pairs side by side, deletes RAWs that aren't needed and moves straight to the next pair, to free disk space. Settle its name and whether it belongs in the Tools or Folder menu.

## 2026-12-24T10:43:24-05:00 - Deleted photo stays in the grid

Environment: XPS-8950 | Agent: Claude Code

Goal: Find why a photo deleted with the Delete button in Compare stayed in the thumbnails as "Can't open this file", and fix it.

## 2026-12-24T10:22:59-05:00 - Grey out Scan for RAW in folders without RAWs

Environment: XPS-8950 | Agent: Claude Code

Goal: Quickly check a folder for RAW files when it gets the focus, and grey out Scan for RAW in its right-click menu when there are none.

## 2026-12-24T10:12:10-05:00 - Fix heavy RAW scans and add a scan button

Environment: XPS-8950 | Agent: Claude Code

Goal: Find why scanning a small folder without RAWs caused heavy disk activity. Show a Scan for RAW button in place of the pairing checkbox when the open folder has unscanned RAWs, and grey out the checkbox when it has none.

## 2026-12-24T09:50:19-05:00 - Plan adding locations and stop including RAW

Environment: XPS-8950 | Agent: Claude Code

Goal: Add a roadmap item for giving photos without GPS a location, by place name or by choosing a spot on a map. Add a folder command that stops including RAW files.

## 2026-12-24T09:45:40-05:00 - Keep RAW scanning opt-in and document it

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep the right-click Scan for RAW command so people add RAWs when they choose and first scans stay quick, and make sure this is well documented when Beta 11 and the website are published.

## 2026-12-24T09:18:35-05:00 - Pairs still not combining

Environment: XPS-8950 | Agent: Claude Code

Goal: Make Pair RAW/JPEG combine every RAW and JPEG pair into one thumbnail so that deleting, tagging, rating and picking apply to both files, and check whether the right build was in use.

## 2026-12-24T09:00:43-05:00 - Fix Pair RAW/JPEG not pairing files

Environment: XPS-8950 | Agent: Claude Code

Goal: Find why ticking Pair RAW/JPEG leaves matching files separate in the real app, fix it without library rescans, keep unmatched files visible and add regression tests for the whole checkbox-to-grid path.

## 2026-12-24T08:52:00-05:00 - Make the pairing checkbox visible

Environment: XPS-8950 | Agent: Codex

Goal: Make the empty Pair RAW/JPEG checkbox stand out against the grey thumbnail header.

## 2026-12-24T08:47:00-05:00 - Choose preview sources separately for each RAW format

Environment: XPS-8950 | Agent: Codex

Goal: Provide a RAW Settings window listing discovered formats, allowing Nikon NEF camera previews alongside Ricoh DNG sensor previews.

## 2026-12-24T08:40:00-05:00 - Thumbnail preparation stopped at 26%

Environment: XPS-8950 | Agent: Codex

Goal: Investigate why 515 thumbnails stayed queued after disabling embedded RAW previews and prevent a stalled preparation display.

## 2026-12-24T08:37:00-05:00 - Preserve Ricoh GR IV sensor rendering

Environment: XPS-8950 | Agent: Codex

Goal: Keep Ricoh DNGs independent of the camera JPEG recipe while viewing Nikon High Efficiency NEFs.

## 2026-12-24T08:36:00-05:00 - Nikon Zf files failing to open

Environment: XPS-8950 | Agent: Codex

Goal: Diagnose the two Nikon Zf NEFs shown as unreadable in the grid and restore browsing where possible.

## 2026-12-24T08:32:00-05:00 - Correct misleading scan estimates

Environment: XPS-8950 | Agent: Codex

Goal: Investigate a scan reporting about zero seconds remaining after 15 seconds at 192 of 382 files and keep the progress display credible during RAW checks.

## 2026-12-24T08:25:00-05:00 - Improve RAW preview quality and pair RAW/JPEG files

Environment: XPS-8950 | Agent: Codex

Goal: Compare the embedded images in Nikon NEFs and other RAWs with grid and viewer output. Preserve fast local updates and sensor rendering choices. Add reversible pairing in the toolbar and Tools with JPEG representatives, badges, shared tagging, rating, pruning, explicit Trash confirmation and regression tests.

## 2026-12-24T07:59:00-05:00 - Include external Snagit saves

Environment: XPS-8950 | Agent: Codex

Goal: Ensure saving a Snagit capture in a watched folder no longer starts library-wide preparation.

## 2026-12-24T07:58:00-05:00 - Keep export and deletion updates local

Environment: XPS-8950 | Agent: Codex

Goal: Investigate full-library scans after full-size TIFF export and deletion. Provide immediate export feedback and confirmation, unify progress in one modal, preserve state and add regression tests. Consider smaller libraries with shared tags and global search.

## 2026-12-24T01:24:00-05:00 - Stop rescanning the library when adding one folder

Environment: XPS-8950 | Agent: Codex

Goal: Prevent a one-folder scan from walking all watched roots and reporting the entire library's 223,251 files.

Prompt summary: Reported that PicCraft had started scanning the whole library again, showing 27,648 of 223,251 files.

## 2026-12-24T01:15:00-05:00 - Remove stale completed-scan wording

Environment: XPS-8950 | Agent: Codex

Goal: Ensure the standard executable presents the finalizing state instead of “Almost done” with a remaining-time suffix after all files are checked.

Prompt summary: Repeated that a 62-of-62 scan immediately showed 100% and “almost done,” then left a nonsensical remaining-time label while elapsed time continued.

## 2026-12-24T01:02:00-05:00 - Avoid needless work on unchanged folder rescans

Environment: XPS-8950 | Agent: Codex

Goal: Clarify that the scan count is files checked, scope folder rescans, and skip rewriting the full inventory when a folder has no additions or changes.

Prompt summary: Added that the 22-file scan had no photos to add, making the full progress bar and long finalization especially confusing.

## 2026-12-24T00:55:00-05:00 - Keep scan progress below 100 until finalization

Environment: XPS-8950 | Agent: Codex

Goal: Avoid showing a completed scan bar while the scan worker is still saving the library inventory.

Prompt summary: Reported that scans displayed 22 of 22 files and 100% with “almost done” and “remaining,” then left the full bar sitting onscreen.

## 2026-12-24T00:45:00-05:00 - Keep user-started scans modal

Environment: XPS-8950 | Agent: Codex

Goal: Ensure user-started library scans always show the blocking modal and scan ETA instead of the non-modal “Scanning folders” preparation bar.

Prompt summary: Reported that a library preparation scan stayed on “Scanning folders” without a countdown, then disappeared abruptly; it was not modal.

## 2026-12-24T00:35:00-05:00 - Add Smart Albums to Beta 11 release story

Environment: XPS-8950 | Agent: Codex

Goal: Record Smart Albums as an early Beta 11 delivery and include the owner's Mac/PC testing workflow in video and social planning.

Prompt summary: Smart Albums arrived sooner than anticipated and made it easy to target photos for availability at separate Mac and PC test locations; highlight that practical use in Beta 11 release video and social notes.

## 2026-12-24T00:28:00-05:00 - Raise sharpening badge above caption

Environment: XPS-8950 | Agent: Codex

Goal: Prevent the Photo Viewer sharpening message from overlapping a visible caption.

Prompt summary: Reported that the caption overlays the sharpening message and asked to move the message higher.

## 2026-12-24T00:22:00-05:00 - Separate scan completion and remaining labels

Environment: XPS-8950 | Agent: Codex

Goal: Clarify the scan modal's 100% status text by separating “Almost done” from “remaining.”

Prompt summary: Reported a short folder scan reaching 77 of 77 almost immediately and asked for a divider between “Almost done” and “remaining.”

## 2026-12-24T00:18:00-05:00 - Correct Photo Viewer 1:1 flicker

Environment: XPS-8950 | Agent: Codex

Goal: Fix the persistent Photo Viewer flash at the 100% / 1:1 transition after the zoom-readout layout adjustment did not help.

Prompt summary: Confirmed the zoom still flashes at exactly 100%.

## 2026-12-24T00:05:00-05:00 - Avoid repeated RAW startup scans

Environment: XPS-8950 | Agent: Codex

Goal: Make repeat startup perform one quiet reconciliation without reprocessing unchanged RAW files or reopening the blocking preparation banner.

Prompt summary: Startup became faster, then rescanned previously scanned RAWs and showed “Preparing Library” again; the owner expects one scan.

## 2026-12-23T23:42:00-05:00 - Fix Photo Viewer zoom threshold flicker

Environment: XPS-8950 | Agent: Codex

Goal: Investigate and fix the Photo Viewer zoom flashing at exactly 100% / 1:1.

Prompt summary: Zoom is smooth below 100%, then flashes at the 1:1 transition.

## 2026-12-23T23:38:00-05:00 - Track dark NEF development

Environment: XPS-8950 | Agent: Codex

Goal: Keep a RAW rendering issue on the Beta 11 follow-up list.

Prompt summary: Observed that Nikon NEF RAWs look very dark (DNGs look better) and suspected exposure or XMP development settings are not being applied.

Decision: Record an investigation to compare NEF metadata and XMP exposure/development settings with the sensor-development path and camera-rendered preview; leave image rendering unchanged for now.

## 2026-12-23T23:20:00-05:00 - Scope RAW scans to the selected folder

Environment: XPS-8950 | Agent: Codex

Goal: Keep a per-folder RAW scan from restarting the full library scan and avoid duplicate progress bars.

Prompt summary: Reported that scanning one folder with 129 JPEGs triggered another 223k-file scan, followed by separate thumbnail-preparation progress bars.

Decision: Make **Scan for RAW** enumerate the selected folder only, replace that subtree in the in-memory and saved inventory, and show the scan bar in place of thumbnail preparation progress while scanning.

## 2026-12-23T23:16:00-05:00 - Keep large scans responsive

Environment: XPS-8950 | Agent: Codex

Goal: Prevent a 223,623-file scan from appearing stuck during progress updates.

Prompt summary: Reported the scan stopped visibly at 120,032 files with an ETA still counting down.

Decision: Process sampling showed the app was responsive but a thread was consuming a full core. Remove repeated full folder-tree rebuilds from each 250-photo batch, rebuild once at completion, and send progress less frequently to avoid UI-thread work compounding over a large library.

## 2026-12-23T21:45:00-05:00 - Avoid repeated full-library startup scans

Environment: XPS-8950 | Agent: Codex

Goal: Make only the first full inventory scan potentially long; later launches must open promptly.

Prompt summary: Objected to a 20-minute full-library scan on every startup and authorized a versioned inventory cache with background reconciliation.

Decision: Persist the complete scan result and scan-relevant settings in a versioned JSON inventory under the configured cache. Load it at startup, keep the library usable while changes reconcile in the background, and fall back to a blocking full scan when the inventory is absent or no longer matches the scan settings.

## 2026-12-23T21:40:00-05:00 - Stabilize Compare zoom around 1:1

Environment: XPS-8950 | Agent: Codex

Goal: Make Compare zoom predictable at and beyond 100%.

Prompt summary: Reported that zoom jumps between 100% and 73%, then behaves erratically at higher magnification.

Decision: Stop combining the raw wheel signal with egui's separate pinch multiplier, and reduce wheel zoom to a small, capped linear step per frame so precision touchpad input cannot apply the same gesture twice.

## 2026-12-23T21:35:00-05:00 - Show image loading while sharper copies prepare

Environment: XPS-8950 | Agent: Codex

Goal: Give users visible feedback while Photo Viewer and Compare load full-resolution or sharper images.

Prompt summary: Asked for an on-screen loading indicator while images are still blurry in the viewer and comparer.

Decision: Add a shared animated loading badge, centered when no image is ready and placed near the image edge when a lower-resolution fallback is visible. Show it while sharper preview or full-resolution tiers are loading.

## 2026-12-23T21:30:00-05:00 - Make the top scan bar the only modal

Environment: XPS-8950 | Agent: Codex

Goal: Keep library scans visibly modal without freezing the application.

Prompt summary: Clarified that the full-width bar at the top must itself be the modal scan surface, with no duplicate preparation screen or counters, and reported that PicCraft became Not Responding.

Decision: Use a single foreground top bar with one progress count and steadied ETA; keep filesystem enumeration and RAW path collection on the scan worker, reuse collected RAW paths, and limit scan-message processing per UI frame so the modal can repaint.

## 2026-12-23T21:13:11-05:00 - Make scans blocking and show estimated time

Environment: XPS-8950 | Agent: Codex

Goal: Prevent interactions during scans and give users a useful time estimate.

Prompt summary: Requested a foreground modal that disables PicCraft operations while scanning, with a counter or ETA so users know how long to wait.

Decision: Make the scan a blocking foreground overlay, count candidate files before processing, show a determinate progress bar and a rolling remaining-time estimate, and keep the modal non-cancellable until the scan completes.

## 2026-12-23T21:00:32-05:00 - Integrate RAW discovery into the library scan

Environment: XPS-8950 | Agent: Codex

Goal: Show determinate progress while a large folder scan discovers RAW files.

Prompt summary: Reported that scans of a folder with about 500 mixed JPEG and RAW photos gave no visible activity, requested an immediate progress bar, and clarified that RAW discovery should run as part of the regular library scan rather than produce a separate report.

Decision: Have **Scan for RAW** start the normal background library scan. Scan only RAW-enabled folders for RAW formats, send per-file progress through the existing scan channel, and display it in the existing top preparation banner. Filter by RAW extension before reading file bytes.

## 2026-12-23T20:49:11-05:00 - Reduce Compare zoom sensitivity

Environment: XPS-8950 | Agent: Codex

Goal: Make gentle mouse-wheel and trackpad input zoom more gradually in Compare.

Prompt summary: Reported that a slight movement of the zoom control could zoom much too quickly while evaluating the RAW comparison.

Decision: Reduce scroll sensitivity and cap each frame's wheel/pinch zoom factor to avoid large jumps.

## 2026-12-23T20:05:45-05:00 - Inspect LightCraft's RAW workflow

Environment: XPS-8950 | Agent: Codex

Goal: Use LightCraft's implementation to inform PicCraft's RAW preview pipeline.

Prompt summary: Asked to inspect LightCraft if useful for handling RAW files.

Decision: Follow its sensor-development flow rather than treating a camera JPEG preview as sensor data: develop, apply as-shot white balance and the camera transform, then orient and scale.

## 2026-12-23T20:05:45-05:00 - Add RAW preview settings and sensor rendering

Environment: XPS-8950 | Agent: Codex

Goal: Let the owner disable embedded RAW previews and regenerate derived previews from RAW sensor data.

Prompt summary: Requested a RAW settings section with an embedded-preview option (off for this library), a way to rescan existing RAW folders, and a fix for blurry previews.

Decision: Add a persisted toggle and invalidate discovered RAW cache entries when it changes. Develop sensor data for thumbnails and previews with the Craft pipeline; use full demosaicing for Original-tier viewing. Keep RAW source files unchanged.

## 2026-12-23T14:45:53-05:00 - Plan non-destructive frames for Beta 12

Environment: XPS-8950 | Agent: Codex

Goal: Add frame editing that leaves originals untouched, updates the thumbnail/preview, and applies the frame automatically on export.

Prompt summary: Requested this as Beta 12 work because Beta 11 already has a large scope, with Picasa/Lightroom-style pending edit tracking.

Decision: Record the frame as the first Beta 12 non-destructive edit milestone. Keep the persistence format open for design and approval, require viewer/thumbnail preview updates, and make framed exports newly encoded copies. Defer website work until Beta 11 is complete.

## 2026-12-23T14:20:47-05:00 - Combine multiple tag filters

Environment: XPS-8950 | Agent: Codex

Goal: Keep an existing tag filter active when selecting an additional tag filter and show only photos matching all selected tags.

Prompt summary: Reported that selecting the High Contrast Black and White film recipe cleared the existing GR4 filter and requested a regression test.

Decision: Store multiple active tag keys, match them as an intersection, expose each as a removable chip, and add a regression test for two-tag filtering.

## 2026-12-23T14:20:47-05:00 - Copy the project logo to the repository root

Environment: XPS-8950 | Agent: Codex

Goal: Place a copy of the existing PicCraft project logo in the repository root.

Prompt summary: Asked to copy the logo and name it `project-logo` using the repository's underscore convention if appropriate.

Decision: Copied `website/assets/images/piccraft-icon.png` to `project-logo.png`; the original remains unchanged.

## 2026-12-23T14:20:47-05:00 - Preserve tag filters during folder navigation

Environment: XPS-8950 | Agent: Codex

Goal: Keep an active tag filter when the user clears a filename/date search and navigates to another folder.

Prompt summary: Reported that switching folders unexpectedly removed the active Negative Film recipe tag filter and requested a regression test.

Decision: Folder navigation now changes only the folder scope, while the active tag filter remains; added a regression test for search clear plus navigation.

## 2026-12-23T13:57:03-05:00 - Categorize Beta 11 documentation changes

Environment: XPS-8950 | Agent: Codex

Goal: Record Beta 11 changes in the website documentation under Performance fixes, UI improvements, and Bug fixes.

Prompt summary: Asked to document the smart-album performance fix, individual filter removal, and empty-folder fix by category.

Decision: Added a Beta 11 revision page and newest-first revisions-index entry marked In development.

## 2026-12-23T13:55:08-05:00 - Remove individual active filters

Environment: XPS-8950 | Agent: Codex

Goal: Allow each filter shown above the photo grid to be removed without clearing the other active filters.

Prompt summary: Requested individually removable filters when multiple filters are active.

Decision: Replaced the single composite filter button with separately clickable Search, Marks, Tag, and Dates chips while retaining clear-all behavior.

## 2026-12-23T13:42:19-05:00 - Reveal an existing empty folder after a create collision

Environment: XPS-8950 | Agent: Codex

Goal: Make an existing empty subfolder visible and usable as a move target when creating a same-named folder reports that it already exists.

Prompt summary: Reported that a subfolder was hidden despite Show All Folders being enabled and needed to move files into it.

Decision: Reveal the exact existing directory on collision, expand its ancestors, select it, and retain the normal collision error.

## 2026-12-23T13:40:44-05:00 - Cache smart album membership during imports

Environment: XPS-8950 | Agent: Codex

Goal: Remove the repeated full-library smart-album scans that made photo importing extremely slow.

Prompt summary: Asked whether the identified smart-album regression could be fixed easily.

Decision: Added generation-keyed in-memory membership caching and verified the application compiles; the existing unrelated Windows test failures remain.

## 2026-12-23T13:36:48-05:00 - Diagnose very slow photo importing

Environment: XPS-8950 | Agent: Codex

Goal: Find out why importing photos has become dramatically slower, especially since smart albums were added.

Prompt summary: Asked for an investigation after observing import throughput below two images per second.

Decision: Investigation only for this turn; identify the responsible import, smart-album, thumbnail, or metadata path before changing code.

## 2026-12-23T12:16:00-05:00 - Create a stronger Beta 10 social image

Environment: XPS-8950 | Agent: Codex

Goal: Replace the generic Beta 10 social card with a composite that shows the Inspector's GPS and camera details alongside the new Tools menu.

Prompt summary: Asked whether a composite could include the Inspector, GPS/lens data and new tool menus in one image.

Decision: Added a screenshot-only demo fixture for synthetic camera/GPS details, hid the filesystem location in that mode, captured the Inspector and Tools menu from the Sample Gallery, and assembled exact UI crops into a 1200x628 composite for the social post.

## 2026-12-23T12:06:00-05:00 - Reuse the social posting format for Beta 10

Environment: XPS-8950 | Agent: Codex

Goal: Inspect the previous Beta 9 video post and use its established per-platform copy, intent links and terminal-launch format for the Beta 10 release announcement.

Prompt summary: Asked to look at `PicCraft-notes/social/2026-12-22-beta-9-video/post.md` and create any reusable skills or scripts needed for the same posting workflow.

Decision: Reused the existing Markdown posting template and created the Beta 10 release post with short and long copy, image alt text, platform-specific links and Mac/Windows launch snippets; no new skill or script was needed.

## 2026-12-23T12:01:45-05:00 - Announce PicCraft Beta 10 on social platforms

Environment: XPS-8950 | Agent: Codex

Goal: Create tailored Beta 10 (0.10.0) announcement posts for all configured social platforms, using the Beta 10 page as the main link and attaching the social-card image where supported.

Prompt summary: Requested first-person, plain and friendly Canadian-spelling posts focused on reading keywords, ratings, Pick/Reject flags and captions from photos and `.xmp` sidecars, with the supplied limitations and links accurately represented.

Decision: Publishing could not start because the available social scheduler connectors are not installed or connected in this workspace; Upload-Post was identified as the broadest matching option.

## 2026-12-23T11:25:00-05:00 - Improve URL visibility and placement

Environment: XPS-8950 | Agent: Codex

Goal: Make the lower-right `piccraft.dev` URL easier to see and move it closer to the bottom edge.

Prompt summary: Reported that the URL had low contrast and sat too high.

Decision: Rebuilt both banner sizes from the clean artwork, adding one ivory URL on a subtle dark translucent badge with stronger contrast and a smaller bottom margin.

## 2026-12-23T11:20:00-05:00 - Add website URL to subreddit banners

Environment: XPS-8950 | Agent: Codex

Goal: Add `piccraft.dev` to the lower-right corner of the approved Reddit banner.

Prompt summary: Requested the URL in a contrasting, readable color.

Decision: Added warm ivory `piccraft.dev` with a subtle dark shadow to both the 2160x256 and 1080x128 final banner variants.

## 2026-12-23T11:15:00-05:00 - Correct banner wordmark and export exact sizes

Environment: XPS-8950 | Agent: Codex

Goal: Keep the layered scrapbook banner while correcting the slanted-looking PicCraft wordmark and unsupported dimensions.

Prompt summary: Requested an upright, non-italic-looking P and exact 2160x256 / 1080x128 banner sizes.

Decision: Reworked the wordmark as upright black Pic plus orange-red Craft, preserved the collage, and saved both exact-size variants without changing the earlier files.

## 2026-12-23T11:10:00-05:00 - Apply layered scrapbook style to subreddit banner

Environment: XPS-8950 | Agent: Codex

Goal: Carry the style of a layered photo-album collage into the PicCraft Reddit banner.

Prompt summary: Supplied a reference showing overlapping cream-bordered landscape prints, textured paper, sage and terracotta accents, and botanical details, and asked to incorporate that style into the banner.

Decision: Generated and saved a new full-bleed 2160x256 banner with the layered scrapbook treatment, four landscape scenes, and the PicCraft wordmark; kept the earlier refined banner unchanged.

## 2026-12-23T11:08:23-05:00 — Recreate the Reddit banner direction

Environment: XPS-8950 | Agent: Codex

Goal: Resume work on the PicCraft subreddit banner after the previous thread was closed.

Prompt summary: Pointed to `social-media\\piccraft-subreddit-banner-2160x256.png` as the available banner and asked to incorporate the preferred visual direction from the earlier draft.

Decision: Preserved the warm landscape photo collage, cream paper panel, and PicCraft wordmark; generated a refined sibling banner and cropped it to the required 2160×256 dimensions without overwriting the original.

## 2026-12-23T13:40:00-05:00 — Move wordmark off photo-frame divider

Environment: XPS-8950 | Agent: Codex

Goal: Preserve the overlapping landscape-photo collage while giving the PicCraft wordmark clean breathing room.

Prompt summary: Approved the collage direction but noted that the wordmark was nearly sitting on one of the image-divider lines.

Decision: Kept the collage and moved the smaller wordmark fully into the open paper area between the overlapping photos.

## 2026-12-23T13:25:00-05:00 — Restore photo collage to subreddit banner

Environment: XPS-8950 | Agent: Codex

Goal: Keep the banner visually rich without duplicating Reddit's community icon.

Prompt summary: Approved omitting the extra right-side icon, but requested that the earlier landscape/photo collage return instead of the plain wave background.

Decision: Generated a new full-width landscape photo collage, overlaid the properly spaced PicCraft wordmark in the open left-center area, and saved new 2160×256 and 1080×128 variants.

## 2026-12-23T13:10:00-05:00 — Refine subreddit banner wordmark placement

Environment: XPS-8950 | Agent: Codex

Goal: Make the Reddit banner work with Reddit's overlaid community icon and tighten the PicCraft wordmark.

Prompt summary: Supplied a Reddit screenshot showing the banner logo underneath the community icon and an unwanted gap between “Pic” and “Craft.”

Decision: Removed the duplicate banner logo, shifted the wordmark away from the avatar area, and corrected the typographic spacing between the black and orange wordmark segments.

## 2026-12-23T13:00:00-05:00 — Preserve banner proportions

Environment: XPS-8950 | Agent: Codex

Goal: Make the Reddit banner fill the available width without vertically distorting the PicCraft logo or wordmark.

Prompt summary: Reported that the full-bleed shallow banner looked squished in Reddit's desktop header.

Decision: Rebuilt the shallow variants with an undistorted circular logo, naturally proportioned PicCraft wordmark, and decorative full-width background rather than stretching the previous artwork.

## 2026-12-23T12:50:00-05:00 — Make Reddit banner full bleed

Environment: XPS-8950 | Agent: Codex

Goal: Remove the blank side margins visible when the Reddit community banner is displayed.

Prompt summary: Reported that the shallow banner fit the height but was too narrow because the artwork was surrounded by blank margins.

Decision: Rebuilt the 2160×256 and 1080×128 variants as full-bleed images spanning the entire canvas width.

## 2026-12-23T12:40:00-05:00 — Create a Reddit-safe PicCraft banner

Environment: XPS-8950 | Agent: Codex

Goal: Provide a subreddit banner that remains visible in Reddit's shallow desktop community-banner area.

Prompt summary: Reported that the 1920×384 banner fit the width but was cropped incorrectly in the desktop display.

Decision: Added 2160×256 and 1080×128 banner variants using Reddit's current recommended shallow-banner proportion, while retaining the original 1920×384 version.

## 2026-12-23T12:20:00-05:00 — Label smart-album editing as Save

Environment: XPS-8950 | Agent: Codex

Goal: Make the smart-album edit dialog clearly indicate that its rule and export settings are being saved.

Prompt summary: Reported that editing a smart album incorrectly displayed “Rename Album” and a “Rename” button.

Decision: Smart-album editing now displays “Edit Smart Album” with a “Save” button; ordinary album renaming retains its existing labels.

## 2026-12-23T12:10:00-05:00 — Remove smart-album pinning command

Environment: XPS-8950 | Agent: Codex

Goal: Keep smart albums out of the manual Add to Albums workflow everywhere in the UI.

Prompt summary: Pointed out that the smart-album sidebar context menu still offered “Show in Add to Albums panel” after smart albums had been removed from the add destinations.

Decision: Hide the pin/show-in-Add-to-Albums command for smart albums; retain it for ordinary albums.

## 2026-12-23T12:00:00-05:00 — Keep smart albums out of manual album additions

Environment: XPS-8950 | Agent: Codex

Goal: Prevent rule-driven smart albums from appearing as destinations in the Add to Album controls.

Prompt summary: Asked that smart albums not be offered in the Add to Album option.

Decision: Filter smart albums from the library and viewer Add to Album menus and from the pinned Add to Albums inspector panel; smart albums remain available in the sidebar and retain their automatic membership and export behavior.

## 2026-12-23T11:45:00-05:00 — Fix smart-album counts, export and editing

Environment: XPS-8950 | Agent: Codex

Goal: Make smart albums usable after first-draft testing.

Prompt summary: Reported zero smart-album counts, missing automatic exports and no edit action; requested clarification of whether the album name is appended to the selected export folder.

Decision: smart-album counts are live; creating or saving an export-enabled smart album starts a background export; **Edit Smart Album...** is available from the context menu; exports go directly into the selected folder and the album name is not appended.

## 2026-12-23T11:30:00-05:00 — Add export-folder browsing to smart albums

Environment: XPS-8950 | Agent: Codex

Goal: Make the optional smart-album export folder easier to configure.

Prompt summary: Asked for a Browse button beside the export-folder field in the New Smart Album dialog.

## 2026-12-23T11:15:00-05:00 — Show folder size before deletion

Environment: XPS-8950 | Agent: Codex

Goal: Include the total disk space being moved to the Recycle Bin or Trash in the Delete Folder confirmation.

Prompt summary: Asked to show the total size in an appropriate unit such as KB or MB alongside the existing photo, file and subfolder counts.

## 2026-12-23T11:00:00-05:00 — Implement the first smart-album draft

Environment: XPS-8950 | Agent: Codex

Goal: Begin implementing Beta 11 smart albums with saved rules and managed export folders.

Prompt summary: Approved the first smart-album draft and clarified that OneDrive and Google Drive should be treated as ordinary local folders, without service APIs.

## 2026-12-23T10:45:00-05:00 — Record synchronized smart albums

Environment: XPS-8950 | Agent: Codex

Goal: Add smart albums with automatically synchronized export folders to the Beta 11 notes.

Prompt summary: Requested that photos leaving a smart album, such as a 5-star photo changed to 4 stars, be removed from its associated export folder with per-photo or grouped confirmation and safe deletion limited to PicCraft-managed files.

## 2026-12-23T10:30:00-05:00 — Deprioritize JPEG XL for Beta 11

Environment: XPS-8950 | Agent: Codex GPT-5.6 Luna

Goal: Remove JPEG XL from the Beta 11 priority scope because Windows lacks built-in support.

Prompt summary: Asked to deprioritize JPEG XL and retain it as a later optional investigation rather than a Beta 11 export requirement.

## 2026-12-23T10:15:00-05:00 — Note JPEG XL platform recommendations

Environment: XPS-8950 | Agent: Codex

Goal: Record the recommended Windows JPEG XL extension and the unresolved macOS support question.

Prompt summary: Supplied Microsoft's JPEG XL Image Extension link and asked that it be recommended if JPEG XL is incorporated, with macOS support investigated separately.

## 2026-12-23T10:00:00-05:00 — Define Beta 11 priorities for RAW and export

Environment: XPS-8950 | Agent: Codex

Goal: Establish a clear Beta 11 checklist led by RAW reading and format-specific export.

Prompt summary: Made RAW reading the top priority, requested XMP colour/development metadata handling, RAW/JPEG pairing rules, TIFF/JPEG/RAW-to-JPEG export with PNG and GIF preserved, and asked for the current JPEG XL decision.

## 2026-12-23T09:30:00-05:00 — Center wrapped navigation on narrow screens

Environment: XPS-8950 | Agent: Codex

Goal: Keep website navigation titles vertically centered when the navbar wraps on a tablet or narrow browser window.

Prompt summary: Reported that narrow layouts top-align the navbar titles instead of vertically centering them, and asked whether this could be fixed.

## 2026-12-22T15:45:00-05:00 — Update the website hero caption

Environment: XPS-8950 | Agent: Codex

Goal: Replace the non-destructive-only website headline with an editing-ready message and explain the current Beta 10 capabilities.

Prompt summary: Approved **Organize, edit and rediscover your photos** with a subtitle describing PicCraft's current organizing, search, metadata, comparison and export features while noting that editing is coming.

## 2026-12-22T17:46:08-05:00 — Switch website domain to piccraft.dev

Environment: macOS | Agent: Antigravity

Goal: Update all PicCraft app, website, and release references from `peter.beens.ca/PicCraft` to `https://piccraft.dev/`, preserve `docs/CNAME` across Quarto renders, and provide a checklist of uploaded YouTube videos to update.

Prompt summary: Announced the new domain `piccraft.dev` and asked to update all references in the project and list all uploaded YouTube videos so their descriptions can be updated too.

## 2026-12-22T16:51:45-05:00 — Document all search shortcuts on the website and under Help

Environment: macOS | Agent: Antigravity

Goal: Make all search prefixes (including `alt:`, `has:alt`, and `missing:alt`) easy to find on the website and inside PicCraft's Help menu.

Prompt summary: Asked to document the alt-text search shortcuts and all other search shortcuts on the website and under Help, and reported Beta 10 checklist verification results.

## 2026-12-22T15:30:00-05:00 — Plan Include Raw thumbnail-view behavior

Environment: XPS-8950 | Agent: Codex

Goal: Record the future RAW-reading thumbnail-view requirement without implementing it yet.

Prompt summary: Requested a visible **Include Raw** button and precise viewport anchoring when adding RAW thumbnails, including ROI redraws and a selected-row fallback when the selected image is displaced.

## 2026-12-22T15:00:00-05:00 — Prepare Beta 10 release documentation and installer

Environment: XPS-8950 | Agent: Codex

Goal: Bring Beta 10 documentation up to date and create the Windows setup file for Mac testing of the branch.

Prompt summary: Asked to update the Beta 10 release documentation and create the setup file; noted that Inno Setup had been working in Claude Code.

## 2026-12-22T14:10:00-05:00 — Add configurable Open with applications

Environment: XPS-8950 | Agent: Codex

Goal: Let users configure external photo applications and open selected photos with them from PicCraft.

Prompt summary: Asked to add a right-click Open with menu and Tools configuration for applications such as Fiji, darktable, Photoshop, and Lightroom, passing each image's full path as an argument.

## 2026-12-22T13:35:00-05:00 — Fix search folder and tag-refresh bugs

Environment: XPS-8950 | Agent: Codex

Goal: Preserve the selected photo's folder when clearing a search and make newly tagged photos appear immediately without restarting PicCraft.

Prompt summary: Asked to investigate both reported search bugs, verify the fixes in the app, and add regression tests where practical.

## 2026-12-22T13:20:00-05:00 — Make alt text selectable in Search Options

Environment: XPS-8950 | Agent: Codex

Goal: Expose alt text as a selectable ordinary-search field while keeping it excluded from the default search scope.

Prompt summary: Reported that alt text was missing from the selectable searchable fields and clarified that choosing the default search scope must not include alt text.

## 2026-12-22T13:00:00-05:00 — Implement and benchmark native alt-text search

Environment: XPS-8950 | Agent: Codex

Goal: Implement the agreed alt-text search architecture on a separate branch and validate its performance without modifying the real photo library or Beta 10.

Prompt summary: Asked to resolve the Git directory issue, create a development branch, implement native Rust alt-text search and presence filters, preserve Strata sidecar compatibility and external change detection, and benchmark actual Rust snapshots using distributions based on `D:\Pictures\2023`.

## 2026-12-22T12:35:00-05:00 — Benchmark alt-text search feasibility

Environment: XPS-8950 | Agent: Codex

Goal: Establish real-library statistics and a synthetic performance baseline for explicit alt-text search without changing Beta 10.

Prompt summary: Approved a read-only benchmark using `D:\Pictures\2023`, with synthetic datasets at 0%, 10%, 25%, 50% and 100% alt-text coverage and sizes up to one million photographs.

## 2026-12-22T12:07:11-05:00 — Review current beta readiness

Environment: XPS-8950 | Agent: Codex

Goal: Review the latest beta and identify outstanding work that should be included in this version.

Prompt summary: Asked for a review of the project's current beta status and any outstanding items to include in the release.

## 2026-12-21T13:50:00-05:00 — Library check issue and the chrono note

Environment: XPS-8950 | Agent: Claude Code

Goal: Review the first weekly library check report and record the one item worth tracking.

Prompt summary: Shared the first library check issue from GitHub. Asked for a note about the `chrono` unmaintained notice and said they would close the issue.

## 2026-12-21T13:35:00-05:00 — Commit and push the Beta 11 notes

Environment: XPS-8950 | Agent: Claude Code

Goal: Have the outstanding work and RAW plans saved on GitHub.

Prompt summary: Asked to make sure everything discussed is documented, then commit and push.

## 2026-12-21T13:25:00-05:00 — Meaning of "Include RAWs"

Environment: XPS-8950 | Agent: Claude Code

Goal: Settle what unticking the box hides.

Prompt summary: Kept the label "Include RAWs" and asked for a hover explanation. Confirmed that only RAW files with a JPEG partner are hidden when unticked; a RAW on its own always shows.

## 2026-12-21T13:15:00-05:00 — RAW and JPEG pairs, and RAW thumbnails

Environment: XPS-8950 | Agent: Claude Code

Goal: Record how RAW files should appear once supported.

Prompt summary: Wants a setting to treat RAW and JPEG pairs together or separately, in the Tools menu and as a prominent "Include RAWs" tick box in thumbnail views. Expects RAW and JPEG to look different and each to need a thumbnail, and asked whether those come from previews stored in the RAW files.

## 2026-12-21T13:00:00-05:00 — RAW file support planned for Beta 11

Environment: XPS-8950 | Agent: Claude Code

Goal: Put DNG and RAW reading in the Beta 11 plan.

Prompt summary: Decided to add DNG and RAW support in Beta 11 and asked for it to be noted along with the issues identified.

## 2026-12-21T12:45:00-05:00 — Record outstanding work; what reading DNG and RAW would take

Environment: XPS-8950 | Agent: Claude Code

Goal: Have everything left to do and test written down, and size up raw file support.

Prompt summary: Asked to document everything outstanding, including testing, in the PicCraft repository on the Beta10 branch (not the notes repository). Asked what reading DNG files would involve and whether the library in use also reads other raw formats.

## 2026-12-21T12:30:00-05:00 — Commit, document, and list what is left for Beta 10

Environment: XPS-8950 | Agent: Claude Code

Goal: Leave Beta 10 documented and committed.

Prompt summary: Reported that the revised cleanup worked and that the backup folders were no longer listed. Asked to commit the changes, bring the documentation up to date with the status, record what remains before locking Beta 10, and say what is next.

## 2026-12-21T12:15:00-05:00 — JSON cleanup offered the wrong entries; show progress

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the cleanup safe and show how far it has got.

Prompt summary: Reported that the `.piccraft.json` cleanup appeared to offer removing entries for photos that still exist, asked for a double check, and asked for a progress bar while it reviews the folders.

## 2026-12-21T11:50:00-05:00 — Interface size setting, shortcuts, and backup folder

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the interface size a remembered preference and remember where backups go.

Prompt summary: Asked whether the backup location is remembered, including a newly made folder. Approved remembering the interface size, a View > Interface Size menu with the offered sizes plus a custom one, starting at 100%, listing the shortcuts in the Keyboard Shortcuts window and on the website, and having Ctrl keys change only the window size while plain plus and minus zoom the photo.

## 2026-12-21T11:35:00-05:00 — Interface zoom shortcuts

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the whole-window zoom discoverable and comfortable.

Prompt summary: Asked whether the help or documentation mentions that Ctrl with plus and minus zooms the interface and Ctrl+0 restores it, noting that the default size feels a little small.

## 2026-12-21T11:10:00-05:00 — Clean up .piccraft.json files, and backups without thumbnails

Environment: XPS-8950 | Agent: Claude Code

Goal: Let the owner tidy leftover data and make small backups.

Prompt summary: Decided to keep `.piccraft.json` behind on delete, and asked for a Tools cleanup that removes entries for files that no longer exist, deleting the JSON file when the last entry goes. Also asked for an "Include thumbnails" option in the cache backup, with the estimated size updating to match.

## 2026-12-21T10:45:00-05:00 — Sidecar tests, pasting photos, leftover data after deleting

Environment: XPS-8950 | Agent: Claude Code

Goal: Report test results before locking down Beta 10.

Prompt summary: Noted that photos can be copied but not pasted. Confirmed that moving, renaming and deleting a photo take its `.xmp` file along, but reported that deleting leaves the old data in `.piccraft.json`, even for the only photo in the folder.

## 2026-12-21T06:20:00-05:00 — Option to remove location from exports

Environment: XPS-8950 | Agent: Claude Code

Goal: Let people share copies without revealing where photos were taken.

Prompt summary: Asked to add, right away, an option to remove the location from exported copies, in the Tools menu settings and perhaps also in the right-click Export menu.

## 2026-12-21T05:40:00-05:00 — Treat stars and flags like captions, and handle sidecars on delete

Environment: XPS-8950 | Agent: Claude Code

Goal: One consistent way to handle differences and sidecar files.

Prompt summary: Asked whether PicCraft checks a folder when the person changes a photo or folder; wanted a copy of a sidecar shared by a RAW and a JPEG when one is moved; asked for ratings and flags to be handled like differing captions, assuming keywords always merge; confirmed that deleting a photo deletes its sidecar unless another photo uses it; and was undecided about a one-time scan, suggesting checking a folder when it is opened, while noting that a top-level folder can hold over 18,000 photos.

## 2026-12-21T05:00:00-05:00 — Keep sidecars with photos, ask about differing captions

Environment: XPS-8950 | Agent: Claude Code

Goal: Never lose a sidecar, and let the owner choose between two captions.

Prompt summary: Reported that outside star, keyword and Pick changes now show. Asked whether a manual rescan reads all embedded and sidecar information; required that moving or renaming a photo take its sidecar along, with a concern about one sidecar serving two photos; asked for a pop-up now to choose between PicCraft's caption and the outside one, perhaps with "Always"; and asked whether upgraders should get a one-time scan, and how long it would take.

## 2026-12-21T04:29:00-05:00 — Read outside metadata, explain signed photos, add address lookup

Environment: XPS-8950 | Agent: Claude Code

Goal: Show in PicCraft what other programs save, efficiently.

Prompt summary: Asked to start reading XMP from sidecars and files, to explain on the website why some JPEGs get embedded metadata and others don't, and to add a task for looking up addresses from GPS positions, perhaps from a right-click, and saving them with the photo.

## 2026-12-21T04:20:00-05:00 — Sidecars, signed photos and originals

Environment: XPS-8950 | Agent: Claude Code

Goal: Settle how PicCraft should treat sidecars and signed JPEGs.

Prompt summary: Confirmed that stars, flags and sidecars should be read and that one edit must not rescan the library. Asked which file a Pixel sidecar belongs to, whether one sidecar can cover two images, why a signed JPEG gets a sidecar, whether signed files can ever be written, how other programs handle it, and said an edited signed photo's original would move to the originals folder.

## 2026-12-21T04:06:00-05:00 — Notice changes made by other programs

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep PicCraft current with outside edits without slowing it down.

Prompt summary: Lightroom changes do not appear in PicCraft, even in the viewer. Asked for an efficient way to notice and reread changed files, for Beta 10.

## 2026-12-21T04:03:00-05:00 — Check what Lightroom saves on its own

Environment: XPS-8950 | Agent: Claude Code

Goal: Learn when Lightroom writes metadata into files.

Prompt summary: Added tags, ratings and a Pick flag in Lightroom without saving metadata, and asked whether the changes stay in Lightroom or reach the files right away.

## 2026-12-21T03:58:00-05:00 — Study the Lightroom test files

Environment: XPS-8950 | Agent: Claude Code

Goal: Learn what Lightroom writes for RAW and JPEG pairs.

Prompt summary: Provided a test folder with RAW and JPEG pairs from a Nikon camera, a Ricoh GR IV and, as found on inspection, a Pixel phone, edited differently in Lightroom.

## 2026-12-21T03:49:00-05:00 — Build a weekly library check

Environment: XPS-8950 | Agent: Claude Code

Goal: Report dependency news reliably every week.

Prompt summary: Approved building a GitHub Actions check for the libraries PicCraft uses, noting little familiarity with GitHub Actions.

## 2026-12-21T03:36:00-05:00 — Improve the weekly library check

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the scheduled dependency report complete.

Prompt summary: Shared the first report from the weekly library check, which could not read the `craft-libs` history or most dependency release notes, and asked to revise the instructions.

## 2026-12-21T03:29:00-05:00 — Weekly check of the libraries PicCraft uses

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep track of changes in PicCraft's dependencies.

Prompt summary: Confirmed the rebuild and better startup. Asked for a prompt for a weekly scheduled AI task that reports significant news and feature changes for a specific list of the libraries PicCraft uses.

## 2026-12-21T02:58:00-05:00 — DNG previews, darktable sidecars and a Lightroom test

Environment: XPS-8950 | Agent: Claude Code

Goal: Prepare for reading sidecars and collect test samples.

Prompt summary: Asked whether a DNG's embedded preview includes edits, whether to delete the darktable sidecars (left from an experiment) before importing, and whether to make a JPEG and RAW test with separate Lightroom edits to study the saved XMP.

## 2026-12-21T02:53:00-05:00 — Review a sample folder; scope JPEG writing and DNG

Environment: XPS-8950 | Agent: Claude Code

Goal: Decide what belongs in Beta 10 for XMP, writing into JPEGs and DNG.

Prompt summary: Asked for a review of a sample folder of airshow photos. Wants to write metadata into JPEG files eventually, in Beta 10 if worthwhile. Asked whether DNG support is something to add, whether a `craft-libs` library handles it, and whether it belongs in this release.

## 2026-12-21T02:49:00-05:00 — Keep RAW and JPEG metadata apart in XMP

Environment: XPS-8950 | Agent: Claude Code

Goal: Refine the XMP sidecar plan for RAW+JPEG pairs.

Prompt summary: Asked why a RAW file's sidecar would never be written. RAW and JPEG versions of a shot can develop differently, for example with a film recipe baked into the JPEG and recorded as a keyword. Asked how to tell whether `photo.xmp` or `photo.jpg.xmp` applies.

## 2026-12-21T02:38:00-05:00 — Investigate and plan XMP sidecar support

Environment: XPS-8950 | Agent: Claude Code

Goal: Plan XMP support with `craft-metadata` for Beta 10, without writing code until approved.

Prompt summary: Reopened XMP sidecar support. `.piccraft.json` stays the master record and writing XMP is optional. Asked what the library preserves or changes, how to read and write sidecars on a library of about 213,000 photos, how to resolve conflicts, how the setting should work, which samples are needed, and whether the Snagit details-scan fix worked. Hidden PicCraft originals folders are to be recorded for later.

## 2026-12-21T02:45:00-05:00 — Plan the next step: writing XMP

Environment: XPS-8950 | Agent: Claude Code

Goal: Continue the craft-metadata work in a new session, starting with XMP.

Prompt summary: Asked for a prompt to continue with the new library's capabilities, especially XMP, and in particular writing XMP files. Writing them should be an option for users who want it, probably as a supplement: PicCraft's JSON files are always written, and hidden PicCraft originals folders are intended later.

## 2026-12-21T02:20:00-05:00 — Commit Beta 10 work; name the release folder with the beta

Environment: XPS-8950 | Agent: Claude Code

Goal: Save the Beta 10 work so far and make release folders match how releases are named.

Prompt summary: Approved committing the Beta 10 work so far. Asked why the release folder doesn't end in the beta number, since releases are called Beta 10 even though the version's 10 says the same, and noted that older release folders put a period between "beta" and the number.

## 2026-12-21T02:15:00-05:00 — Check the new scan log

Environment: XPS-8950 | Agent: Claude Code

Goal: Find why some photos are never marked as read by the details scan.

Prompt summary: Reported that the banner said all details had been read without showing a count, then installed the build that logs why each photo in the scan ends, and asked for the log to be checked.

## 2026-12-21T02:05:00-05:00 — Why the details scan ran again briefly

Environment: XPS-8950 | Agent: Claude Code

Goal: Understand a second, short details scan after the new build was installed.

Prompt summary: Reported that the new version scanned for about 30 seconds and then showed "All photo details have been read" again, and asked why, and whether it was trying to re-read the bad files.

## 2026-12-21T01:45:00-05:00 — Choose the map for GPS links

Environment: XPS-8950 | Agent: Claude Code

Goal: Let people choose between Google Maps and OpenStreetMap for a photo's GPS position.

Prompt summary: Reported that the details scan finished and that no photos are known to have captions. Asked for a setting to choose Google Maps or OpenStreetMap for the Inspector's GPS link, and asked what OpenStreetMap's Shortbread layer is, since its labels are easier to read than the standard layer's small text, and whether to link to it with `layers=S`.

## 2026-12-20T20:17:00-05:00 — Scan progress has no time estimate

Environment: XPS-8950 | Agent: Claude Code

Goal: Know how far the one-time details scan has got and when it will finish.

Prompt summary: Reported that the scan had started but the banner gives no estimate of the time left, so the owner can't say how long it took and won't be there when it finishes. Asked whether its start time and progress can be seen.

## 2026-12-20T18:00:00-05:00 — Store details, import captions, check files on access

Environment: XPS-8950 | Agent: Claude Code

Goal: Have a build that reads every photo's details and captions while the owner is out.

Prompt summary: Asked for titles and captions to be checked whenever a photo or its folder is opened, so every file in an opened folder is checked and updated, since people may also use Lightroom or other programs and XMP may come later. For now PicCraft reads everything in; conflicts, perhaps a pop-up with arrows to choose the direction, come after the first pass. Wants to start the run before dinner.

## 2026-12-20T17:30:00-05:00 — Camera details and location, and storing them for search

Environment: XPS-8950 | Agent: Claude Code

Goal: Start Beta 10's craft-metadata work and plan where the data lives.

Prompt summary: Approved starting with camera details and the photo's location in the Inspector, and asked for the whole process to be documented in a clear Beta 10 section of the task list so the work can continue on the PC or the Mac. Asked whether the details are stored or read each time; whether they can be stored in PicCraft's database for searching by camera, lens and so on; and whether that needs a one-time scan of every file, noting that no thumbnails are made and that EXIF sits at the start of a file. Decided that a title or caption read from a file replaces the one stored in PicCraft, since very few photos have one stored.

## 2026-12-20T17:00:00-05:00 — craft-metadata for Beta 10

Environment: XPS-8950 | Agent: Claude Code

Goal: Decide how Beta 10 can start using the craft-metadata library.

Prompt summary: Named the craft-metadata library (EXIF, IPTC, XMP and GPS) as a Beta 10 priority, and asked first how feasible it is to adopt and then how PicCraft could use it specifically.

## 2026-12-20T16:40:00-05:00 — Version 0.10.0 for Beta 10

Environment: XPS-8950 | Agent: Claude Code

Goal: Replace the 0.1.0-beta.N numbering with one that moves forward.

Prompt summary: Questioned the point of the 0.1.0-beta.N version numbers, then decided that Beta 10 is version 0.10.0 and Beta 11 will be 0.11.0, while releases are still called Beta 10 and so on in public. Asked for a Beta 10 branch and a short note about the new numbering in both the release notes and the website's release page.

## 2026-12-20T16:20:00-05:00 — Merge Beta 9 into main and build the Windows installer

Environment: XPS-8950 | Agent: Claude Code

Goal: Have main hold all of Beta 9, with a Windows installer ready to upload.

Prompt summary: Asked to bring everything into the main branch and make sure there is a Windows setup file to upload to the GitHub Release.

## 2026-12-20T16:00:00-05:00 — Wrap up the Beta 9 documentation

Environment: XPS-8950 | Agent: Claude Code

Goal: Check the Beta 9 release documents and website before release.

Prompt summary: Asked to wrap up Beta 9 by double-checking the release documents and the website documentation, and to make sure the Beta 9 revisions page, and any other relevant place, links to the Beta 9 feedback issue on GitHub.

## 2026-12-20T15:40:00-05:00 — Tutorial text cut off on a short screen

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep every tutorial tip readable on a short screen.

Prompt summary: Reported that the text under the tutorial animations is now cut off at the bottom of the window, confirmed that a photo being deleted now shows "Deleting", and dropped one item from the test checklist.

## 2026-12-20T15:10:00-05:00 — Tutorial captions, and Deleting instead of Loading

Environment: XPS-8950 | Agent: Claude Code

Goal: Finish the readability change and make deleting clear.

Prompt summary: Asked for the text under the tutorial animations to get the same easier-to-read style, confirmed that the large TIFFs now have thumbnails, and noted that a photo being deleted shows "Loading" behind it when it should say "Deleting".

## 2026-12-20T14:50:00-05:00 — Easier-to-read tutorial text

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the tutorial introductions read like a web page.

Prompt summary: Confirmed that deleting a folder works well, and found the text in the tutorial introduction windows hard to read; asked for it to look cleaner and larger, more like text on a web page.

## 2026-12-20T14:20:00-05:00 — Delete a folder

Environment: XPS-8950 | Agent: Claude Code

Goal: Remove folders without leaving PicCraft.

Prompt summary: Asked to be able to delete a folder from its right-click menu and from the Folder menu.

## 2026-12-20T14:12:00-05:00 — Say why a photo can't be shown, and preview large ones

Environment: XPS-8950 | Agent: Claude Code

Goal: Replace the vague "Cannot preview" message.

Prompt summary: Reported that large images still showed only "Cannot preview" and called that unacceptable: PicCraft should say the image is too large or try to preview it. Confirmed that the Open With choice survives reinstalling, that Compare shows subfolder names, and that the unreadable files are no longer queued again.

## 2026-12-20T11:30:00-05:00 — Subfolder names in Compare

Environment: XPS-8950 | Agent: Claude Code

Goal: Tell apart compared photos that come from different subfolders.

Prompt summary: Asked for Compare to show a photo's subfolder name, not its full path, before the file name when the photo is from a subfolder.

## 2026-12-20T11:25:00-05:00 — Why very large images are skipped

Environment: XPS-8950 | Agent: Claude Code

Goal: Decide whether to keep the size limit.

Prompt summary: Asked why PicCraft can't preview files it calls too large, and why large files were left out when making thumbnails.

## 2026-12-20T11:23:00-05:00 — Ignore Mac dot underscore files

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep files that aren't photos out of the library.

Prompt summary: Noticed PicCraft trying to read the dot underscore files that Macs create, and asked for all of them to be ignored.

## 2026-12-20T11:07:00-05:00 — Unreadable files were still queued

Environment: XPS-8950 | Agent: Claude Code

Goal: Find the real cause of the repeated caching at startup.

Prompt summary: Reported that PicCraft still queued about a hundred images after the first fix.

## 2026-12-20T10:13:00-05:00 — Add Windows distribution choices to the to-do list

Environment: XPS-8950 | Agent: Claude Code

Goal: Decide how people will get PicCraft on Windows.

Prompt summary: Asked for Microsoft's guide to choosing a distribution path to be added to the to-do list.

## 2026-12-20T10:13:00-05:00 — Stop retrying unreadable files at every start

Environment: XPS-8950 | Agent: Claude Code

Goal: Make later starts quick and quiet.

Prompt summary: Reported that the Beta 9 setup, second launch and Open with checks passed, but that about 100 files are queued for caching at every start, slowly at first. Asked that unreadable files be remembered and not retried unless the person rescans that folder.

## 2026-12-20T09:58:00-05:00 — More options for each editing tool

Environment: XPS-8950 | Agent: Claude Code

Goal: Set how far the future editor should go beyond Picasa.

Prompt summary: Asked for each editing option to have more features than Picasa offered, but without being as complex as the Nik software.

## 2026-12-20T09:57:00-05:00 — Plan how the photo editor opens

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep the future editor close to the Picasa experience.

Prompt summary: Noted that double-clicking in Picasa behaves differently from PicCraft, which opens the Photo Viewer with the Filmstrip. Suggested perhaps an Edit button, and asked that editing and its interface be as close to Picasa as possible.

## 2026-12-20T09:54:00-05:00 — Ignore Originals folders by default

Environment: XPS-8950 | Agent: Claude Code

Goal: Leave out old Picasa copies, and get a Beta 9 setup file to test.

Prompt summary: Reported that the Export, search, move and Compare checks passed, and decided that folders called Originals are ignored by default.

## 2026-12-20T09:49:00-05:00 — Keep the Export menu open

Environment: XPS-8950 | Agent: Claude Code

Goal: Change the export folder and pick a size in one go.

Prompt summary: Asked that changing the export destination not close the Export menu.

## 2026-12-20T09:44:00-05:00 — Explain Open With on each system

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the Windows and Mac difference clear, and finish testing on the PC.

Prompt summary: Asked for the documentation and video to explain that the Open With option is only needed on Windows, and what is left to test on the PC for Beta 9.

## 2026-12-20T09:43:00-05:00 — Open With confirmed on Windows

Environment: XPS-8950 | Agent: Claude Code

Goal: Confirm Open With and where its option appears.

Prompt summary: Confirmed that Open with works on the PC with PicCraft open and closed, and asked whether the Tools menu option also appears on a Mac.

## 2026-12-20T09:42:00-05:00 — Open With did not open a photo

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out why Open With did nothing the first time.

Prompt summary: Reported that after ticking the Tools option, choosing Open with → PicCraft did not open the file; then reported that it was working.

## 2026-12-20T09:34:00-05:00 — Keep the Open With choice when updating

Environment: XPS-8950 | Agent: Claude Code

Goal: An update must not undo the person's choice.

Prompt summary: Decided that if someone has unticked the Open With option, the setup program must respect it.

## 2026-12-20T09:32:00-05:00 — Add an Open With option

Environment: XPS-8950 | Agent: Claude Code

Goal: Let people add PicCraft to Open With from the app.

Prompt summary: Asked for an option that adds PicCraft to the Open With list, approved a Tools menu item for Windows, and asked why macOS doesn't get one.

## 2026-12-20T09:28:00-05:00 — Link the Beta 9 issue

Environment: XPS-8950 | Agent: Claude Code

Goal: Give testers one place to report.

Prompt summary: Asked for the Beta 9 GitHub issue to be linked from both the release page and the website's revisions page.

## 2026-12-20T09:27:00-05:00 — Document the search improvement

Environment: XPS-8950 | Agent: Claude Code

Goal: Record the change for users.

Prompt summary: Asked for the new behaviour after clearing a search to be documented as an improvement.

## 2026-12-20T09:26:00-05:00 — Keep the chosen folder after a search

Environment: XPS-8950 | Agent: Claude Code

Goal: Stop losing your place when a search is cleared.

Prompt summary: Asked that, after searching and clicking a folder in the sidebar, clearing the search leaves the focus on that folder.

## 2026-12-20T09:25:00-05:00 — Explain the Originals folders

Environment: XPS-8950 | Agent: Claude Code

Goal: Understand where the extra photos came from.

Prompt summary: Asked where the Originals folders came from and whether older Picasa used them to hide images.

## 2026-12-20T08:58:00-05:00 — Explain 2,000 photos being cached at startup

Environment: XPS-8950 | Agent: Claude Code

Goal: Find out why a library that was already cached had more to do.

Prompt summary: Asked why PicCraft found over 2,000 pictures to cache again when it started.

## 2026-12-20T08:55:00-05:00 — Remove TESTING.md as well

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep only the testing documents that are needed.

Prompt summary: Asked why `TESTING.md` was still there after the Beta 9 testing files were deleted.

## 2026-12-20T08:45:00-05:00 — Stop rescanning after photos are moved

Environment: XPS-8950 | Agent: Claude Code

Goal: Make moving photos quick, with any updating done in the background.

Prompt summary: Reported that moving 167 photos to a new folder made PicCraft scan as if for the first time. It should not need to scan.

## 2026-12-20T08:35:00-05:00 — Remove the Beta 9 test plan

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep only the testing documents that are needed.

Prompt summary: Decided that the Beta 9 test document is not needed and asked for it to be deleted.

## 2026-12-20T08:15:00-05:00 — Compare caching priority between platforms

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep PicCraft usable on the PC while it caches.

Prompt summary: Asked whether thumbnail caching has a different priority on each platform, because caching is meant to pause when the user does something and that seems not to work well on the PC.

## 2026-12-20T08:05:00-05:00 — Add a freeze log and an Ignored Folders window

Environment: XPS-8950 | Agent: Claude Code

Goal: Find the cause of freezes, and make the ignored folder names easy to read and change.

Prompt summary: Approved the freeze log. Reported that the list of skipped folders in Folder Manager is almost unreadable and was meant to be configurable, and suggested a button that opens a separate window. Asked whether the Watch List scrolls when it is too long for the screen.

## 2026-12-20T08:00:00-05:00 — Find out why Beta 9 stopped responding on Windows

Environment: XPS-8950 | Agent: Claude Code

Goal: Explain a freeze seen at the start of Beta 9 testing on the PC.

Prompt summary: Reported that the program was not responding and asked for the log to be checked to determine what happened.

## 2026-12-19T22:00:00-05:00 — Check the Beta 9 documentation before PC testing

Environment: m4-mini | Agent: Claude Code

Goal: Have the release documentation complete so that Windows testing can start.

Prompt summary: Asked for all Beta 9 documentation to be double-checked while wrapping up the release, ahead of testing on the PC.

## 2026-12-19T21:30:00-05:00 — Add a Beta 9 test plan page

Environment: m4-mini | Agent: Claude Code

Goal: Let testers check the Beta 9 changes on their own platform.

Prompt summary: Asked for a website page, possibly a series, with step-by-step tests of the Beta 9 changes, and a GitHub issue linking to it where testers can comment with results. Asked whether the three new tutorials had been added.

## 2026-12-19T17:30:00-05:00 — Adopt craft-atomic for safe saving

Environment: m4-mini | Agent: Claude Code

Goal: Start standardizing on the ArtCraft libraries, with a view to inclusion in their installer.

Prompt summary: Asked whether to use any of the smaller CraftLibs libraries, how other Craft apps handle file import and export, and then asked to add `craft-atomic`.

## 2026-12-19T15:55:00-05:00 — Show dimensions when a photo is selected

Environment: m4-mini | Agent: Claude Code

Goal: Fill in the Inspector's details from the image file on selection.

Prompt summary: Reported that the Inspector shows no dimensions for a PNG file and asked why, then asked that clicking a thumbnail read the image and fill in the details.

## 2026-12-19T14:55:00-05:00 — Add a task: folder names to ignore

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep folders such as `_thumbnails` out of the library; task only, no code change.

Prompt summary: Asked for a task to add a setting that lists folders for PicCraft to ignore, for example `_thumbnails`. Decided that the list is application-wide, allows wildcards and also shows the names already skipped. Asked for a second task: stop skipping `originals` folders, and skip `.picasaoriginals`.

## 2026-12-19T11:58:00-05:00 — Check the documentation and draft Beta 9 release notes

Environment: m4-mini | Agent: Claude Code

Goal: Make every document match the Beta 9 changes.

Prompt summary: Asked for a double-check that all documentation reflects the changes made, including draft release notes.

## 2026-12-19T10:40:00-05:00 — Open With everywhere, platform testing, features pages and tutorials

Environment: m4-mini | Agent: Claude Code

Goal: Close platform gaps, track testing on all three systems, and bring the website and tutorials up to date for Beta 9.

Prompt summary: Asked for the Windows and Linux Open With support, a way to confirm that every feature is tested on Mac, Windows and Linux, features pages updated with the latest changes, and new tutorials chosen and built.

## 2026-12-19T09:53:17-05:00 — Fix the update window's wording for Linux

Environment: m4-mini | Agent: Claude Code

Goal: Give Linux users correct update steps.

Prompt summary: Asked how Check for Updates works on Linux, then asked for a Linux-specific message and button and a correction to the line saying the check only runs on request.

## 2026-12-19T09:49:05-05:00 — Make the Linux page easier to find

Environment: m4-mini | Agent: Claude Code

Goal: Link to the Linux instructions prominently from the Install page.

Prompt summary: Asked for a link to the Linux installation page to be added to the Install page.

## 2026-12-19T09:44:10-05:00 — Update the Linux instructions from user feedback

Environment: m4-mini | Agent: Claude Code

Goal: Let Fedora users build PicCraft with their distro's Rust packages.

Prompt summary: Shared feedback from a user who built PicCraft on Fedora 45 using Fedora's Rust packages instead of the rustup script, asked about updating the Linux instructions, then asked for the edits and a site re-render without committing.

## 2026-12-18T19:30 — Wording for who alt text helps

Goal: Describe the readers of alt text better than "people who can't see the photo".
Prompt: Asked to change the line about alt text to refer to vision impairment, and whether it is specifically about screen readers.

Environment: m4-mini | Agent: Claude Code

## 2026-12-18T19:20:00-05:00 — Add Linux installation instructions to the website

Environment: m4-mini | Agent: Claude Code

Goal: Help someone who asked to install PicCraft on Linux.

Prompt summary: On the main branch, add a dedicated Linux installation page to the website, linked from the installation section and not added to the top menu.

## 2026-12-18T19:00 — Sort the tags within each photo

Goal: Make the list view's tag order match the Tags heading.
Prompt: Reported that with the list sorted by tags A to Z, the tags on many rows were not in alphabetical order.

Environment: m4-mini | Agent: Claude Code

## 2026-12-18T18:15 — Put the folder offer in the way

Goal: Make the offer to add an opened photo's folder hard to miss.
Prompt: Reported that opening, exporting and tagging work; asked for the offer to move from the bottom left to somewhere like the top centre, so it is dealt with before looking at the photo.

Environment: m4-mini | Agent: Claude Code

## 2026-12-18T18:00 — Show the opened photo's folder

Goal: When a photo from a watched folder is opened from Finder, target its folder in the folder list.
Prompt: Confirmed Open With works, and noted that for a photo already in a watched folder the sidebar did not move to that folder.

Environment: m4-mini | Agent: Claude Code

## 2026-12-18T17:50 — Open With failed again

Goal: Find out from the system logs why Open With does not show the photo.
Prompt: Reported that "Open with PicCraft" still did not work and asked for the logs to be checked.

Environment: m4-mini | Agent: Claude Code

## 2026-12-18T17:45 — Build time beside the version

Goal: Tell test builds apart.
Prompt: For builds that are not releases, show the compile date and time in ISO format after the version number in the top-right corner.

Environment: m4-mini | Agent: Claude Code

## 2026-12-18T17:40 — Open With still did nothing

Goal: Find out why "Open with PicCraft" neither started the app nor showed the photo.
Prompt: Reported that right-clicking a JPEG and choosing PicCraft did not launch it, and opening PicCraft by hand did not show the file.

Environment: m4-mini | Agent: Claude Code

## 2026-12-18T17:30 — Open With did nothing

Goal: Make Finder's "Open with PicCraft" show the chosen photo.
Prompt: Reported that right-clicking a JPEG and opening it with PicCraft, including the copy in Applications, left the previous photo on screen.

Environment: m4-mini | Agent: Claude Code

## 2026-12-18T17:00:00-05:00 — Opening from Finder, and the version number
Goal: Make double-click open photos on the Mac, and label new builds as Beta 9.
Prompt: With PicCraft set as the default app for PNG files, macOS said it could not open the file. New builds also still report Beta 8.
Environment: m4-mini | Agent: Claude Code

## 2026-12-18T16:00:00-05:00 — One running copy, wider folder offer, viewer buttons
Goal: Protect settings from two copies and tidy the new feature.
Prompt: Make a second launch use the copy already running, offer up to three folder levels above the photo, and fix the overlapping Photo Viewer buttons at the default window size with the Inspector open.
Environment: m4-mini | Agent: Claude Code

## 2026-12-18T15:00:00-05:00 — Open a photo from the command line
Goal: Let PicCraft start with one photo showing.
Prompt: Accept an optional photo path and open it in the Photo Viewer. Save its metadata in the folder's .piccraft.json as usual, without adding the folder to the Watch List. If the folder is not watched, offer to add it, or a parent folder, and do not browse its other photos until it is added.
Environment: m4-mini | Agent: Claude Code

## 2026-12-18T12:30:00-05:00 — Contents on the tutorials page
Goal: Make the growing tutorials page easier to move around.
Prompt: Add a table of contents at the top of the website's tutorials page, with clickable section names, like the one on the features page.
Environment: m4-mini | Agent: Claude Code

## 2026-12-18T12:00:00-05:00 — Website wording on photo files

Environment: m4-mini | Agent: Claude Code

Goal: Do not promise that PicCraft will never change photo files.

Prompt summary: Check the website and soften or clarify wording in light of plans to save details inside photos and, with editing, to keep the originals as Picasa did.

## 2026-12-18T11:00:00-05:00 — Rate and flag inside Compare (Beta 9)

Environment: m4-mini | Agent: Claude Code

Goal: Decide which photos to keep without leaving Compare.

Prompt summary: Let one photo be selected in Compare and then rated, picked, rejected or unflagged, and add a short note about the keys to the text at the top of the window.

Technical context: Click or arrow keys select; `0` now removes stars and `F` alone fits.

## 2026-12-18T10:30:00-05:00 — C for Compare and a shortcuts window (Beta 9)

Environment: m4-mini | Agent: Claude Code

Goal: Compare from the keyboard, and make the shortcuts easy to look up.

Prompt summary: Let C compare the selected photos, following Picasa where practical, and add a categorized keyboard shortcuts window reachable from the menus.

Technical context: `C` in the library; **Help → Keyboard Shortcuts...** (`ui/shortcuts.rs`).

## 2026-12-18T09:11:02-05:00 — Export at a typed-in resolution (Beta 9)

Environment: m4-mini | Agent: Claude Code

Goal: Let exports use a size that is not in the list.

Prompt summary: Start a new Beta9 branch. Add an option to the right-click Export menu for typing in a resolution, and use that resolution as the file name suffix, as the preset sizes do.

Technical context: **Custom size...** in the shared export menu opens a small window asking for the longest side in pixels.

## 2026-12-18T00:25:00-05:00 — Build the Beta 8 Windows installer

Environment: XPS-8950 | Agent: Claude Code

Goal: Produce the Windows setup file for 0.1.0-beta.8 and finish the release notes.

Prompt summary: Asked for the beta 8 Windows setup file to be created and all the release notes updated with it.

## 2026-12-18T00:10:00-05:00 — Build and notarize the Beta 8 Mac release, finish the release notes

Environment: m4-mini | Agent: Claude Code

Goal: Prepare Beta 8 for release on the Mac.

Prompt summary: Build the Beta 8 DMG here, finish all the release notes, and have the DMG signed and notarized. Then the owner will pull main on the Windows PC and build the setup installer there.

Technical context: Ran `scripts/package-macos.sh` (universal, Developer ID signed, notarized and stapled). Wrote the full Beta 8 release notes in the beta 7 layout, added `PicCraft-0.1.0-beta.8.iss`, and corrected the README's download links and version.

## 2026-12-17T23:50:00-05:00 — Bring zoom in Compare over from the Windows branch

Environment: m4-mini | Agent: Claude Code

Goal: Add zooming to the Compare window, using the new Beta 8 Windows branch as a guide.

Prompt summary: A Beta 8 Windows branch had been pushed. Review it and add its Compare zoom here, probably by writing it again and not merging. Also asked whether Compare shows the originals or the thumbnails, and said that with zoom it should be the originals.

Technical context: Compare now draws every photo at one shared scale. Scrolling, +/-, double-click and drag zoom and pan all boxes together; Fit, 0 and Esc work. Once zoomed it draws from the original file. The rest of the branch (Compare button, five-photo limit, rendered docs) is not taken because Beta8 already does that better.

## 2026-12-17T23:30:00-05:00 — New photos in a watched OneDrive folder do not appear on their own

Environment: m4-mini | Agent: Claude Code

Goal: Find and fix why a watched folder did not pick up newly added pictures automatically.

Prompt summary: Asked how automatic refresh works, then reported that a folder inside OneDrive, where another agent was adding pictures, did not update by itself, only after Refresh. Wanted file-system events to avoid rescanning the whole folder structure, and ran with tracing for diagnosis.

Follow-up: deleted test photos still showed until Refresh was clicked. The watcher thread did not wake the idle window, so changes were read only after the next input event; it now requests a repaint.

Technical context: The watcher received the events but dropped them. Exclusions from every watched folder were pooled, so the home folder's `Library` exclusion hid `Library/CloudStorage`. Exclusions are now applied per watched folder. A test covers it.

## 2026-12-17T23:00:00-05:00 — Scroll the sidebar to a tag clicked in the list

Environment: m4-mini | Agent: Claude Code

Goal: Bring the clicked tag into view in the sidebar's tag list.

Prompt summary: Clicking a tag in the list view works and selects it in the sidebar, but the tag list does not scroll to it the way the folder list does when a photo is clicked.

## 2026-12-17T22:30:00-05:00 — List view: resizable columns, clickable tags, tag sorting

Environment: m4-mini | Agent: Claude Code

Goal: Extend the list view with resizable columns, clickable tags and a sortable Tags column.

Prompt summary: Asked whether list columns can be resized by dragging, and that clicking a tag in the list filters by that tag. Then asked that the Tags heading sort alphabetically on the first click and by popularity on the next, only within the current view and without changing any other order.

## 2026-12-17T22:00:00-05:00 — List view

Environment: m4-mini | Agent: Claude Code

Goal: Add a list view of the photos as the next Picasa-parity feature.

Prompt summary: Chose List view from the proposed features, with column headings for size, stars, date and name that sort when clicked and reverse when clicked again, and with the Sort menu and direction choices at the top kept in step.

Technical context: `show_list_view` in `ui/library_view.rs`; headings call `LibraryAction::SortBy`, which updates `sort_field` and `sort_reverse`, the same state the menus use. The click and right-click code of the thumbnail grid moved into `photo_interaction`, shared by both views.

## 2026-12-17T21:30:00-05:00 — Wrong message when a ratings filter hides every photo

Environment: m4-mini | Agent: Claude Code

Goal: Fix the empty-view message shown when a filter hides all photos in the chosen folder.

Prompt summary: With a 4-stars-only filter on, choosing a folder with no 4-star photos said "No photos found in this view" and then "Add a folder to your Watch List", which is irrelevant. It should explain that the filter is hiding the photos.

## 2026-12-17T21:00:00-05:00 — Update star-search documentation for the new filters

Environment: m4-mini | Agent: Claude Code

Goal: Make the tutorials and website match the new exact-star and unrated filters.

Prompt summary: Asked that any tutorials and website pages about searching by star ratings be updated for the new options. The tutorials do not show the star filter, so only the website changed: a retaken Ratings & Flags menu picture, text on the Ratings and Filters pages, and the Sample Gallery picture count (46).

## 2026-12-17T20:00:00-05:00 — Copy a photo to the clipboard

Environment: m4-mini | Agent: Claude Code

Goal: Let people copy the picture itself from the right-click menus and the File menu.

Prompt summary: Pointed out that a photo cannot be copied with right-click, and asked for Copy in the right-click menus (thumbnails and Photo Viewer) and under File.

Technical context: Adds the `arboard` crate (image-data feature, already in the lock file's tree) for clipboard images; `export::copy_image_to_clipboard` applies the saved rotation.

## 2026-12-17T19:00:00-05:00 — Exact-star and unrated filters, and beta 8 release pages

Environment: m4-mini | Agent: Claude Code

Goal: Prepare the beta 8 release pages and add finer rating filters.

Prompt summary: Confirmed the slideshow checks, then asked for the beta 8 revisions pages, new website screenshots and feature pages, the version bump to beta 8, and signing statements (all releases are signed). Also asked that the star filter can show just 1 star (and so on), and an Unrated choice.

Technical context: `MarksFilter.exactly`; `_variables.yml` and `Cargo.toml` bumped to 0.1.0-beta.8.

## 2026-12-17T18:00:00-05:00 — Sample Gallery Only box in the header

Environment: m4-mini | Agent: Claude Code

Goal: Show when Sample Gallery Only is on, and let the user turn it off from the header.

Prompt summary: Asked for a checked "Sample Gallery Only" box in the bar above the thumbnails while that option is on, which turns it off when unticked and then disappears. Also: compare labels moved onto the photo corners to save space, and confirmed the screen-size Compare limit works.

Technical context: `LibraryViewParams::sample_gallery_only`, `LibraryAction::TurnOffSampleGalleryOnly`.

## 2026-12-17T16:00:00-05:00 — Compare limit by screen size, drag to select, Compare window width

Environment: m4-mini | Agent: Claude Code

Goal: Make the Compare limit follow the screen, add drag-to-select in the thumbnails, and fit the Compare window to its photos.

Prompt summary: Asked for a Compare photo limit worked out from the screen's resolution, with rows when needed and a sensible cap; drag-to-select across thumbnails; the Compare window to fit or centre its photos instead of leaving a gap on the right; and a task-list item to verify the website and tutorials later, since the owner had verified everything else.

Technical context: `compare::max_photos` and `grid_layout`; `drag_select` marquee; `LibraryAction::SelectPhotos`.

## 2026-12-17T14:00:00-05:00 — Slideshow tutorial, grid keyboard navigation and cache location

Environment: m4-mini | Agent: Claude Code

Goal: Add three more roadmap items.

Prompt summary: Approved building a slideshow tutorial, keyboard navigation in the thumbnail grid, and a way to choose the cache location, including moving an existing cache to the new place.

Technical context: New optional `cache_dir` setting (approved persistence change); `cache_location.rs` copies then removes; grid keys in `library_view.rs`; `tutorial_slideshow.rs`.

## 2026-12-17T13:00:00-05:00 — Fullscreen slideshow

Environment: m4-mini | Agent: Claude Code

Goal: Build the first Picasa-roadmap item, a fullscreen slideshow.

Prompt summary: Chose the fullscreen slideshow as the single roadmap item to do now and approved a 5-second default interval.

Technical context: New `ui/slideshow.rs` overlay; View menu and viewer button; interval/loop kept in memory only.

## 2026-12-17T08:35:00-05:00 — Put the Picasa comparison on the website

Environment: m4-mini | Agent: Grok

Goal: Publish the Picasa percent-capability comparison as a public website page.

Prompt summary: Asked to put the Picasa comparison document on the website, organized appropriately for a web page.

## 2026-12-17T08:20:00-05:00 — Include the P0–P3 legend in the Picasa comparison

Environment: m4-mini | Agent: Grok

Goal: Define roadmap labels in `PICASA_PARITY.md`.

Prompt summary: After asking what P3 means, asked that the legend be included in the comparison document.

## 2026-12-17T08:07:57-05:00 — Picasa comparison and percent-capability document

Environment: m4-mini | Agent: Grok

Goal: Publish a root-level Picasa vs PicCraft capability scoreboard that also works as a roadmap.

Prompt summary: Asked for a document in the repository root that compares every Picasa feature with PicCraft, includes features PicCraft has that Picasa did not, and reports percent-capability the way ArtCraft does (for example PdfCraft vs Acrobat). The document should double as a roadmap.

## 2026-12-16T20:28:00-05:00 — Sign and notarize the macOS DMG

Environment: m4-mini | Agent: Claude

Goal: Release Mac DMGs that open without the "Open Anyway" step.

Prompt summary: Now has a paid Apple Developer account; asked to be walked through creating the certificate and using it for the DMG files shared on GitHub, starting with PicCraft.

## 2026-12-16T00:25:00-05:00 — Plan a Compare button and more tutorials for beta 8

Environment: XPS-8950 | Agent: Claude Code

Goal: Record the first beta 8 tasks.

Prompt summary: Said new work is now for beta 8, and asked for tasks only: a Compare button that appears when two to five photos are selected, and at least three more tutorials.

## 2026-12-16T00:18:00-05:00 — Remove the second banner completely during the date scan

Environment: XPS-8950 | Agent: Claude Code

Goal: Show only the date scan banner while the one-time scan runs.

Prompt summary: Reported, with a screenshot, that the Library preparation banner still appeared below the date scan banner (18 thumbnails and 170,572 metadata scans queued) and should not be there at all.

## 2026-12-16T00:12:00-05:00 — Show one banner during the date scan

Environment: XPS-8950 | Agent: Claude Code

Goal: Stop two banners appearing for the one-time date scan.

Prompt summary: Found it confusing that the Library preparation banner appeared alongside the one-time date scan banner while all 187,000 photos were read. Asked that only the date scan banner show, and said the same fix will be made on the Mac.

## 2026-12-16T00:10:00-05:00 — Build the beta 7 Windows installer

Environment: XPS-8950 | Agent: Claude Code

Goal: Produce the 0.1.0-beta.7 Windows setup file.

Prompt summary: Said the beta 7 software is ready and will be tested on the Mac, and asked for the beta 7 Windows setup file.

## 2026-12-17T12:00:00-05:00 — Build the three beta 8 tutorials

Environment: m4-mini | Agent: Claude Code

Goal: Add the three tutorials chosen for beta 8.

Prompt summary: Asked for the tutorials on tags, albums, subfolders and moving photos; captions and alt text; and Compare and Dates. Asked which one Picasa roadmap item to pick next, and chose the fullscreen slideshow, to be proposed for approval rather than built.

Technical context: Three new scene modules plus a shared drawing module under `app/src/ui/`; the website pages and videos are regenerated by the ignored export test.

## 2026-12-17T11:00:00-05:00 — Export beside the original; plan the tutorials and a Picasa roadmap

Environment: m4-mini | Agent: Claude Code

Goal: Build the same-folder export option and start the three tutorials.

Prompt summary: Asked to do the export option next, with the choice in the Export folder list, and to start the three tutorials. Said a Picasa comparison document (`PICASA_PARITY.md`) should become a roadmap, but to pick just one realistic item and propose it for approval rather than build several. Commit only; no pushing.

Technical context: `ExportFolders.beside`, `FolderChange::Beside`, and an empty folder name meaning "beside the original" in `export::export_photos`.

## 2026-12-17T10:00:00-05:00 — Rename Unsorted and add an empty Sample Gallery folder

Environment: m4-mini | Agent: Claude Code

Goal: Fix a confusing Sample Gallery folder name and add a folder for practising drag and drop.

Prompt summary: Said "Unsorted" makes no sense because sorting is an option, so rename it to "To Organize", and build the empty folder (named "Drop photos here"). Also wanted the Compare button in the bar above the thumbnails, not the top row.

Technical context: `sample_gallery.rs` creates the empty folder on install and on reset.

## 2026-12-17T09:00:00-05:00 — Settle the export numbering and build the top-row items

Environment: m4-mini | Agent: Claude Code

Goal: Finish the beta 8 title-bar items.

Prompt summary: Chose the parenthesis numbering (`(1)`, `(2)`) for same-folder exports, since nobody will make over nine copies. Asked to proceed with the beta 8 list.

Technical context: Added the version label, the update button's release link and the Compare button to the top row in `app.rs`.

## 2026-12-16T13:00:00-05:00 — Settle the beta 8 list; Compare in one row

Environment: m4-mini | Agent: Claude Code

Goal: Record decisions on the beta 8 tasks and fix the Compare layout.

Prompt summary: Chose that clicking the title-bar update notice opens the release page, and asked for a Compare button for 2 to 5 photos. Said Compare must show every photo side by side, not in two rows. Picked three tutorials (tagging, albums and subfolders; captions and alt text; Compare and Dates). Questioned the "To sort" folder name. Wanted same-folder export copies numbered like Rename.

Technical context: Compare window is now one row with a limit of five (`ui/compare.rs`); decisions recorded in `tasks.md`.

## 2026-12-16T12:00:00-05:00 — Document the signed Mac version and start beta 8

Environment: m4-mini | Agent: Claude Code

Goal: Make the documentation say the Mac version is signed, and create the beta 8 release folder.

Prompt summary: Asked for a `0.1.0-beta.8` release folder now, and for all documentation to reflect that the Mac version is digitally signed. The old workarounds for an unsigned app could go, or stay as a backup in case an unsigned DMG is released by mistake.

Technical context: Kept the "Open Anyway" steps as a fallback panel in the README and website install page; updated the release template, task list, changelog and beta 7 notes.

## 2026-12-16T11:00:00-05:00 — Keep a folder after deleting its last photo

Environment: m4-mini | Agent: Claude Code

Goal: Stop emptied folders from disappearing from the sidebar.

Prompt summary: After deleting a photo from an `exports` folder, the folder vanished from the folder tree even though no search or filter was active. It should keep showing every folder.

Technical context: Removing photos rebuilt the tree from the remaining photos without re-checking the disk for empty subfolders; it now does.

## 2026-12-15T23:59:00-05:00 — Replace website screenshots that still say "Marks"

Environment: m4-mini | Agent: Claude Code

Goal: Make the website's pictures use the current "Ratings & Flags" name.

Prompt summary: Pointed out that some website screenshots, including the home page library picture, still show the old "Marks" button.

Technical context: Added a scripted screenshot mode that uses a throwaway home folder with the Sample Gallery.

## 2026-12-15T23:58:00-05:00 — Update the export screenshot

Environment: m4-mini | Agent: Claude Code

Goal: Show the single exports folder in the export documentation.

Prompt summary: Noted that the export picture in the web documentation did not reflect the new single export folder.

## 2026-12-15T23:55:00-05:00 — Make the tutorials web page easier to scan

Environment: m4-mini | Agent: Claude Code

Goal: Help visitors see which tutorials the website has.

Prompt summary: Noted that the single long tutorials page is hard to take in, and asked for a table of contents or separate pages.

## 2026-12-15T23:30:00-05:00 — Lock down beta 7

Environment: m4-mini | Agent: Claude Code

Goal: Finish beta 7 for release.

Prompt summary: Asked to merge the work into the main branch, create the release notes and macOS disk image, bring the changelog and support documentation up to date, and update the website with the changes, including the tutorial text and, if possible, the tutorial animations.

## 2026-12-15T23:15:00-05:00 — Group the tutorials menu

Environment: m4-mini | Agent: Claude Code

Goal: Organize the Tutorials menu with plain-English headings.

Prompt summary: Discussed headings for the tutorials, avoiding "culling" and "choosing", settled on an organizing heading, and asked what else belongs there: tagging, captions, alt text and albums, as well as subfolders and moving photos.

## 2026-12-15T23:00:00-05:00 — Watch folder tutorial and fuzzy bold text

Environment: m4-mini | Agent: Claude Code

Goal: Add a first tutorial about watched folders, and fix the doubled tutorial labels.

Prompt summary: Asked for a watch folder tutorial listed first, covering the preparation banner, the Scan Once, Scan Always, Hide and Show options, and manual rescanning after changes made outside the program. Reported that the bold labels look fuzzy.

## 2026-12-15T22:30:00-05:00 — Fix the Next arrow in the Reject tutorial

Environment: m4-mini | Agent: Claude Code

Goal: Make the tutorial note point at the right button.

Prompt summary: Reported that the "This one is good, so go to the next" note's arrow does not point at the Next button.

## 2026-12-15T22:15:00-05:00 — Bolder tip labels and button wording

Environment: m4-mini | Agent: Claude Code

Goal: Make the tutorial text easier to scan.

Prompt summary: Asked for the rating labels (No stars, X, 1 star and so on) to be bold, and suggested changing the button to "Show me how".

## 2026-12-15T22:00:00-05:00 — Fuller tutorial introductions

Environment: m4-mini | Agent: Claude Code

Goal: Make the tutorial text easier to read and finish the Ratings & Flags wording.

Prompt summary: Confirmed the video script is for beta 7 and that all related wording should change. Asked for clearer separation between each star level and its explanation, fuller text on the first screen while keeping the text under the animation short, and, once the tutorials are final, the same animations and text on the website.

## 2026-12-15T21:30:00-05:00 — Rename Marks and show tutorial tips first

Environment: m4-mini | Agent: Claude Code

Goal: Give the rating filter a clearer name and let people read a tutorial's tips before the animation.

Prompt summary: Asked whether "Marks" was the best toolbar label, then had it renamed to "Ratings & Flags". Asked for each tutorial to show its text first, with a way to continue to the animation, which keeps the text underneath.

## 2026-12-15T21:00:00-05:00 — Reject and Pick tutorials

Environment: m4-mini | Agent: Claude Code

Goal: Add tutorials for rejecting and picking photos in the same style as the rating one.

Prompt summary: Asked for a tutorial on rejecting photos and then finding all the rejects to delete them, and one on picking photos, explaining what to do with them (export, tag and so on) and unpicking when finished, plus anything else that goes with pick, unpick and reject.

Technical context: New `app/src/ui/tutorial_flags.rs`, sharing the viewer mock, cursor and notes with `tutorial.rs`, plus a Library mock.

## 2026-12-15T20:30:00-05:00 — Fix the tutorial tips

Environment: m4-mini | Agent: Claude Code

Goal: Fix a missing-character box and complete the star tips.

Prompt summary: Reported that the tips show a small square between "Marks" and "Rejected", and that 2 and 4 stars have no explanation.

Technical context: The arrow character is not in the app's font; replaced with ">". `Tutorial::tips` in `app/src/ui/tutorial.rs`.

## 2026-12-15T20:15:00-05:00 — Half-speed switch in the tutorial

Environment: m4-mini | Agent: Claude Code

Goal: Give slower readers more time to follow the tutorial.

Prompt summary: Thinking of an elderly friend who is a bit slow with computers, asked for a normal or half speed toggle on the tutorial.

Technical context: `TutorialPlayer::half_speed` in `app/src/ui/tutorial.rs`; kept for the open window only.

## 2026-12-15T20:00:00-05:00 — Pop-up notes and arrows in the tutorial

Environment: m4-mini | Agent: Claude Code

Goal: Explain what is happening inside the tutorial animation.

Prompt summary: Liked the tips and asked for small pop-up notes, possibly with arrows, that show what is going on during the animation.

Technical context: `callouts` and `draw_callout` in `app/src/ui/tutorial.rs`.

## 2026-12-15T19:45:00-05:00 — Rating tips in the tutorial

Environment: m4-mini | Agent: Claude Code

Goal: Add short tips about why and how to rate photos under the tutorial animation.

Prompt summary: Loved the tutorial and asked for text tips on why to rate photos, with strategies (5 as the best, 1 as a possible delete, X to reject, Pick to mark photos to work on). Said some of it suits a separate animation, and asked that accepted practice be looked up rather than relying on their wording.

Technical context: `Tutorial::tips` in `app/src/ui/tutorial.rs`. Practice differs from the user's wording on 1 star (usually "keep, lowest"; deletion goes through Reject), so the tips say so.

## 2026-12-15T19:20:00-05:00 — Countdown on the preparation bar

Environment: m4-mini | Agent: Claude Code

Goal: Show how long the finished library preparation bar will stay.

Prompt summary: Asked for a small countdown on the library preparation bar, such as "This bar will disappear in 10, 9, 8 seconds".

Technical context: The green Completed banner in `app/src/app.rs` (auto-hides after `COMPLETED_BANNER_AUTO_HIDE`, 10 s) now shows the seconds left and repaints each second.

## 2026-12-15T19:00:00-05:00 — Make the tutorial look like the real viewer

Environment: m4-mini | Agent: Claude Code

Goal: Match the tutorial's mock screen to PicCraft's actual interface.

Prompt summary: Liked the tutorial prototype and asked that its interface resemble the program's real one.

Technical context: `draw_stage` in `app/src/ui/tutorial.rs` now follows the Photo Viewer's layout (top bar, canvas, filmstrip, rating bar at the bottom) and reuses `paint_star` and the viewer's colours.

## 2026-12-15T18:40:00-05:00 — Animated tutorial prototype

Environment: m4-mini | Agent: Claude Code

Goal: See what an animated tutorial in Help could look like.

Prompt summary: Asked how hard animated tutorials are to build and for a working example under Help → Tutorials that shows how to rate photos and turn on Auto advance.

Technical context: New `app/src/ui/tutorial.rs`: a scripted scene (a pure function of time) drawn with the painter, so it needs no images or video files.

## 2026-12-15T18:15:00-05:00 — Copy button in the alt text window

Environment: m4-mini | Agent: Claude Code

Goal: Let the user copy alt text from its window.

Prompt summary: Asked for a Copy button in the alt text pop-out.

Technical context: `alt_text_window_ui` in `app/src/app.rs`.

## 2026-12-15T18:00:00-05:00 — Make the Compare window bigger

Environment: m4-mini | Agent: Claude Code

Goal: Let the user see detail in the photos in the Compare window.

Prompt summary: Asked for the Compare Photos window to be significantly bigger.

Technical context: `box_edge` in `app/src/ui/compare.rs` sizes the photo boxes from the screen size and the number of photos.

## 2026-12-15T17:30:00-05:00 — Compare Photos, confirm-before-delete setting, Compare samples

Environment: m4-mini | Agent: Claude Code

Goal: Add a Compare window for two to six photos, a setting to skip the delete confirmation, and sample photos for demonstrating both.

Prompt summary: Asked for a Compare command (right-click and File menu) opening a pop-up with each selected photo as a thumbnail drawn at its size relative to the largest, with details underneath (format, size, dates and similar) and a Delete button under each, for up to six photos. Asked for a "confirm on delete" option so that, when off, Delete, the right-click Delete and the Compare buttons delete at once. Then asked for Sample Gallery photos for the comparison video: a copy of a photo at half the resolution, and a copy of a horizon photo with a crooked horizon, so the animation can delete the crooked one. Also asked to add to the task list built-in tutorials, perhaps Help → How do I?, possibly animated using the sample library.

Technical context: New `app/src/ui/compare.rs`; `AppConfig.confirm_delete`; `SampleSpec.half_size` and a `Compare` sample folder.

## 2026-12-15T16:10:00-05:00 — Delete in the right-click and File menus

Environment: m4-mini | Agent: Claude Code

Goal: Make deleting photos easy to find without the keyboard.

Prompt summary: Saw on a friend's PC (one version behind) that Delete on the keyboard was the only way to delete. Asked for a Delete choice in the photo right-click menu using the Trash or Recycle Bin, plus a menu entry.

Technical context: Relabelled the grid item, added it to the viewer's menu (`ViewerAction::TrashPhoto`) and to the File menu.

## 2026-12-15T15:40:00-05:00 — Always show empty subfolders

Environment: m4-mini | Agent: Claude Code

Goal: Keep empty folders in the folder list so photos can be dragged into them.

Prompt summary: Reported (with a screen recording) that empty subfolders appear only while their parent is selected. Chose to scan every watched folder for empty subfolders and keep them listed, hiding them only during a search with Matching folders only.

Technical context: `refresh_selected_disk_subfolders` in `app/src/app.rs` now walks all watched folders and no longer runs on each folder click.

## 2026-12-15T12:55:00-05:00 — Rescan drops deleted subfolders

Environment: m4-mini | Agent: Claude Code

Goal: Make a rescan remove folders that no longer exist from the folder list.

Prompt summary: Asked that rescanning a folder delete any subfolders that no longer exist.

Technical context: `start_background_scan_prioritizing` in `app/src/app.rs` prunes remembered empty folders that are gone from disk and rebuilds the tree.

## 2026-12-15T12:40:00-05:00 — Keep focus on the parent when adding a subfolder

Environment: m4-mini | Agent: Claude Code

Goal: Stop the new-subfolder command from moving the selection to the new folder.

Prompt summary: Asked that after right-clicking a folder and creating a new subfolder, the selection stays on the parent folder instead of jumping to the new one.

Technical context: `FolderOpKind::NewSubfolder` in `app/src/app.rs` now selects the parent.

## 2026-12-15T12:15:00-05:00 — Check export numbering, update the website and documents

Environment: m4-mini | Agent: Claude Code

Goal: Cover the export folder in the video demo, check same-name exports, update the website and documents for beta 7.

Prompt summary: Asked for a video demo of adding a Lightroom folder so `exports` stays on the list, reported that the Include subfolders checkbox didn't appear after exporting into a new subfolder, asked that a same-name export be numbered, asked for the website changes on this branch (to merge to main later), and asked for a quick check of the documentation and release notes.

## 2026-12-15T11:30:00-05:00 — Export at 100% and one export folder

Environment: m4-mini | Agent: Claude Code

Goal: Add a 100% export and replace per-size export subfolders with one export folder.

Prompt summary: Wanted to rethink exports, with one `exports` folder and the size at the end of each file name so 100% fits too; chose a copy of the original at 100% when nothing is edited and baked-in edits later; asked for a changeable folder name with a dropdown of several names (for example a Lightroom folder); wanted the library to keep showing the export folder. Also asked for the filter fixes and the export change to be profiled in the beta 7 video, and for the Windows branch to be merged.

Technical context: `ExportFolders` in `export.rs`; `FULL_SIZE`; the beta 6 `export_to_size_subfolder` setting is removed.

## 2026-12-15T10:30:00-05:00 — Hide empty folders under a date range

Environment: m4-mini | Agent: Claude Code

Goal: Make Folder Tree Visibility apply to the date range.

Prompt summary: Also asked for the rating and flag filter to hide empty folders under Matching folders only. Before that, reported that with a date range and Matching folders only on, many folders with a count of zero still show, and asked that they be hidden. Earlier in the session: asked for From and To to highlight whichever was last clicked and fixed From changing to To, asked for the video notes to show Shift-click and for a beta 7 video folder with draft notes.

## 2026-12-15T09:40:00-05:00 — Build the real date scan

Environment: m4-mini | Agent: Claude Code

Goal: Replace the date range prototype's pretend parts with real date reading, saving and the one-time scan.

Prompt summary: Said the date picker works well and asked to continue with reading EXIF and XMP dates, saving the dates in the cache, and the one-time scan.

Technical context: `taken` / `taken_scanned` added to cache entries; the scan reuses the background metadata backfill; banner shows real progress with Pause/Resume.

## 2026-12-15T00:20:00-05:00 — Prototype the date range

Environment: m4-mini | Agent: Claude Code

Goal: Show what the date range and its one-time scan banner would look like.

Prompt summary: Asked for a prototype with a status banner that says the scan happens only once and why.

## 2026-12-14T23:55:00-05:00 — Design a date range for beta 7

Environment: m4-mini | Agent: Claude Code

Goal: Decide how to date photos, choose a range, and handle existing libraries after an update.

Prompt summary: Asked how to choose start and stop dates, to prefer ISO dates in file names before metadata inside the photo, approved saving dates in the cache index, and asked how to scan existing libraries once after updating.

## 2026-12-14T22:10:00-05:00 — Finish the website's feature pages

Environment: m4-mini | Agent: Claude Code

Goal: Give every main feature its own page on the website.

Prompt summary: Asked to write the remaining feature pages listed in the tasks, and to mark the website address on the GitHub repository page as done.

## 2026-12-14T21:48:00-05:00 — Website link and licences in the About box

Environment: m4-mini | Agent: Claude Code

Goal: Show the website and licence information from the app, and credit the Snagit trademark.

Prompt summary: Asked whether viewing Snagit captures raised copyright or library licensing concerns, to add a discreet trademark note to the README but not the website footer, and to add a website link and a licences button to the About box for beta 7.

## 2026-12-14T21:37:43-05:00 — Start 0.1.0-beta.7

Environment: m4-mini | Agent: Claude Code

Goal: Begin the next revision on the Mac.

Prompt summary: Asked to start development of the beta 7 revision.

## 2026-12-14T21:23:41-05:00 — Ship third-party licence notices

Environment: m4-mini | Agent: Claude Code

Goal: Include dependency and font licences in both installers.

Prompt summary: Asked to check whether the installers or app already carry third-party licences and, if not, to propose and add a way to generate notices for all shipped Rust dependencies and bundled assets, include them in both installers, and make this part of the release process.

## 2026-12-14T20:45:00-05:00 — Start beta 7 with a date range filter

Environment: XPS-8950 | Agent: Claude Code

Goal: Begin 0.1.0-beta.7 on a new Windows branch, starting with filtering photos by a range of dates.

Prompt summary: Asked for a new beta 7 branch for this PC and work on the date range filter first, leaving the other beta 7 items until it works. In parallel, start the beta 7 release notes and plan screenshots for the website, the announcement and a video.

## 2026-12-14T20:31:00-05:00 — Plan a full-size export choice for beta 7

Environment: XPS-8950 | Agent: Claude Code

Goal: Record a beta 7 task for exporting photos at 100%.

Prompt summary: Asked for a task to add 100% to the list of export sizes.

## 2026-12-14T16:09:16-05:00 — Promote the website and plan beta 7 help

Environment: m4-mini | Agent: Claude Code

Goal: Make the website easy to find and record beta 7 ideas.

Prompt summary: Asked to feature the website in the README, release notes and similar places, to link to it from the About box in beta 7, and to consider adding more tutorial material in beta 7.

## 2026-12-14T15:57:16-05:00 — Prepare beta 6 for release

Environment: m4-mini | Agent: Claude Code

Goal: Finish the 0.1.0-beta.6 release materials.

Prompt summary: Asked to prepare beta 6 for release by building the macOS DMG and updating the release documents.

## 2026-12-14T20:16:39-05:00 — Plan shared captions and alt text for beta 7

Environment: XPS-8950 | Agent: Claude Code

Goal: Record a beta 7 task for giving several photos the same caption or alt text.

Prompt summary: Said work is now on beta 7 and asked for a task to add a caption and alt text to multiple photos at once, since they are often the same.

## 2026-12-14T13:28:26-05:00 — Complete the update steps and record the date-sorting question

Environment: XPS-8950 | Agent: Claude Code

Goal: Cover every way to update, and leave a clear decision to make about sorting by date.

Prompt summary: Approved adding the Mac "Not Opened" picture to the Install page, asked that the update instructions cover all the different ways to update, and asked for a detailed task explaining that sorting by date uses the file's date, so it can be considered later.

## 2026-12-14T13:20:00-05:00 — Give installation its own page

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the install and update steps accurate and easy to follow.

Prompt summary: Reported that the website's Windows install steps are not entirely accurate, and suggested a separate Install page with screenshots, a link to the releases page for the latest version, and updating from either the releases page or PicCraft's menu.

## 2026-12-14T13:19:00-05:00 — Write five more feature pages

Environment: XPS-8950 | Agent: Claude Code

Goal: Explain the main features in depth, with screenshots.

Prompt summary: Asked for pages on watched and hidden folders (adding, changing how they are scanned, hiding), subfolders and grouping, albums (including one-click adding from the bottom-right panel), ratings and marks (the ways to add them, and searching by them), and captions and alt text (including Pop Out, and what alt text is and why it is used).

## 2026-12-14T12:56:00-05:00 — Build the Features page and its first three feature pages

Environment: XPS-8950 | Agent: Claude Code

Goal: Give every main feature a place on the website.

Prompt summary: Approved building the Features contents page and the pages for Rename, Export and Tags, as a sample of the style before the rest are written.

## 2026-12-14T12:53:30-05:00 — Consider a features section for the website

Environment: XPS-8950 | Agent: Claude Code

Goal: Present all of PicCraft's features, not only what is new in a release.

Prompt summary: Praised the beta 6 page's feature write-ups and asked for an opinion on a Features page with a table of contents, where each feature has its own page.

## 2026-12-14T12:51:49-05:00 — Add search to the website

Environment: XPS-8950 | Agent: Claude Code

Goal: Let visitors search the website.

Prompt summary: Asked whether the website uses Quarto, since it has no search.

## 2026-12-14T12:47:07-05:00 — Make the website's screenshots smaller

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep the website's pages compact.

Prompt summary: Asked for smaller screenshots on the website, as long as they stay legible, since a click enlarges them.

## 2026-12-14T12:45:17-05:00 — Correct the About box for beta 6

Environment: XPS-8950 | Agent: Claude Code

Goal: Ship beta 6 with an accurate About box.

Prompt summary: Asked to check that the About box is accurate, fix it if not, and then recreate the setup file.

## 2026-12-14T12:44:45-05:00 — Correct the rename shortcut for the Mac

Environment: XPS-8950 | Agent: Claude Code

Goal: Give Mac users a shortcut that works.

Prompt summary: Pointed out that the documentation gives F2 for renaming, which isn't the right key on a Mac.

Technical context: Mac keyboards use F2 for brightness, so the documents, the website and the Mac menu now say Fn+F2.

## 2026-12-14T12:44:17-05:00 — Document renaming from the main menu

Environment: XPS-8950 | Agent: Claude Code

Goal: List every way to rename a photo.

Prompt summary: Pointed out that Rename is also in the main menu, and asked for the documentation and website to say so.

## 2026-12-14T12:43:07-05:00 — Show a single rename on the beta 6 page

Environment: XPS-8950 | Agent: Claude Code

Goal: Show both ways of renaming photos.

Prompt summary: After viewing the beta 6 page, asked for it to also show what renaming just one file looks like.

## 2026-12-14T12:28:41-05:00 — Lock beta 6 and add revisions pages to the website

Environment: XPS-8950 | Agent: Claude Code

Goal: Prepare 0.1.0-beta.6 for release and show what changed in every version.

Prompt summary: Asked for a website page listing all revisions, newest first, with high-level changes and fixes, each linking to a fuller page with screenshots from development; for the support documents to record that this matters, whichever computer is used; for beta 6 to be locked with its release notes and setup file; and for annotated screenshots of every significant change that a picture can show.

## 2026-12-14T12:20:17-05:00 — Show exported photos in the file manager

Environment: XPS-8950 | Agent: Claude Code

Goal: Get straight to an exported copy.

Prompt summary: Asked that File Explorer or Finder open to the exported image when an export finishes.

## 2026-12-14T12:19:24-05:00 — Click an empty spot to unselect photos

Environment: XPS-8950 | Agent: Claude Code

Goal: Clear a selection with the mouse.

Prompt summary: Asked that clicking an empty spot in the library unselect all selected photos.

## 2026-12-14T12:12:50-05:00 — Put the export subfolder option in the export menus

Environment: XPS-8950 | Agent: Claude Code

Goal: Make it easy to export into a folder named after the size.

Prompt summary: Asked for a checkbox, in the right-click export menu and the Export Photo menu, that saves exported photos in a subfolder named after the resolution, such as "1200 px".

Technical context: the option already existed, but only in the Tools menu; the export menus now show the same `export_to_size_subfolder` setting.

## 2026-12-14T10:00:43-05:00 — Plan release pages with annotated screenshots

Environment: XPS-8950 | Agent: Claude Code

Goal: Show what is new in each release on the website, with presentation-quality pictures.

Prompt summary: Asked for a website Releases page with short summaries, each linking to a fuller page with screenshots; for screenshots to be saved as features are developed; and whether they can be dressed up with arrows and zoomed-in areas, as in Snagit.

## 2026-12-14T09:56:14-05:00 — Promote and later synchronize the folder sidecar file

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the most of keeping one data file per folder.

Prompt summary: Asked that the website highlight PicCraft's single sidecar file per folder instead of one per photo. Raised the idea of a utility to synchronize these files between folders, for editing on two computers or keeping a backup.

## 2026-12-14T09:41:14-05:00 — Rename photo files

Environment: XPS-8950 | Agent: Claude Code

Goal: Rename photos without leaving PicCraft.

Prompt summary: Asked to be able to rename files from the right-click menu and from the menu bar.

## 2026-12-14T09:36:51-05:00 — Bring the Mac's Snagit work into main

Environment: XPS-8950 | Agent: Claude Code

Goal: Have one main branch with the work from both computers.

Prompt summary: Asked to merge the branch pushed from the Mac, which adds Snagit support, into main alongside the development already done there.

## 2026-12-14T08:54:13-05:00 — Make the folder headings stand out

Environment: XPS-8950 | Agent: Claude Code

Goal: Make it easier to see where each folder starts when photos are grouped by folder.

Prompt summary: Confirmed that Group by folder works well and asked for the folder name to be more prominent: larger, bold, or both.

## 2026-12-14T08:48:09-05:00 — Group photos by folder when subfolders are included

Environment: XPS-8950 | Agent: Claude Code

Goal: Choose between one combined sort order and photos separated by folder.

Prompt summary: With Include subfolders on, asked for a convenient checkbox to switch between sorting the photos from all the folders together and keeping them separated by folder.

## 2026-12-14T00:15:59-05:00 — Open the Tags section to fit every tag

Environment: XPS-8950 | Agent: Claude Code

Goal: See all of a photo's tags with one click.

Prompt summary: Asked that clicking "n more below" open the Tags section and size it to fit all the tags.

## 2026-12-14T00:11:36-05:00 — Show when tags are out of sight

Environment: XPS-8950 | Agent: Claude Code

Goal: Make it clear that a photo has more tags than the Inspector is showing.

Prompt summary: Asked for some way to indicate hidden tags. Taken to mean tags scrolled out of sight in the Inspector's Tags section.

## 2026-12-13T23:38:00-05:00 — Keep the Add tag box in sight

Environment: XPS-8950 | Agent: Claude Code

Goal: Add a tag without scrolling, however many tags a photo has.

Prompt summary: Reported that the Add tag box disappears when there are many tags, and suggested keeping it at the bottom of that panel. Also asked whether sizing the panel automatically would be worthwhile.

## 2026-12-13T23:25:51-05:00 — Stop thumbnails reloading during fast scrolling

Environment: XPS-8950 | Agent: Claude Code

Goal: Scroll back through a big folder without seeing thumbnails load again.

Prompt summary: Asked why thumbnails that were already shown reload when scrolling quickly up and down. Approved the suggested fixes, but with 1,000 thumbnails kept in memory rather than 2,000. Also reported that the folder name and path above the thumbnails look cramped.

## 2026-12-13T23:02:19-05:00 — Choose whether a folder view includes subfolders

Environment: XPS-8950 | Agent: Claude Code

Goal: Let people see only the photos directly in a folder.

Prompt summary: Asked for the best place for a checkbox that includes or leaves out subfolders in the view, then approved adding it both above the thumbnails and in the View menu.

Technical context: on by default and remembered; new optional `this_folder_only` setting.

## 2026-12-13T16:19:58-05:00 — Copy all data with exported photos

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep tags and other details on exported copies.

Prompt summary: Reported that exporting a photo at another size did not copy its tags, and asked that all data go with the copy. Also asked where the subfolder option is.

Technical context: the copy gets its own `.piccraft.json` entry (without rotation, which is already applied) and the original's embedded XMP and IPTC blocks.

## 2026-12-13T16:11:36-05:00 — Save alt text for photos

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep a description of each photo for people who can't see it.

Prompt summary: After asking whether there is a standard for alt text in images, asked to support alt text of any length, saved only in the folder's sidecar file for now. Long text should scroll inside a small box in the side panel, with a way to pop it open for editing.

Technical context: new optional `alt_text` field per photo in `.piccraft.json`; writing the IPTC field into files is on the roadmap.

## 2026-12-13T15:49:45-05:00 — Export resized copies of photos

Environment: XPS-8950 | Agent: Claude Code

Goal: Save photos at standard sizes from inside PicCraft.

Prompt summary: Asked to export one or several photos from the right-click menu at all the standard sizes, keeping the file name and adding the resolution, for example "_1200 px". A setting should choose whether exports go into a subfolder named after the size. Naming could become more flexible later, and a menu entry was left open.

Technical context: new `app/src/export.rs`, run on a background thread; new optional `export_to_size_subfolder` setting; also added to the File menu.

## 2026-12-13T15:40:20-05:00 — Plan to write corrected tags into files

Environment: XPS-8950 | Agent: Claude Code

Goal: Make sure faulty keywords are corrected when PicCraft starts writing to photos.

Prompt summary: Asked that, once PicCraft writes tags into files, problems such as invisible characters in keywords be corrected automatically in the saved file.

## 2026-12-13T15:39:09-05:00 — Explain and fix a duplicate B&W tag

Environment: XPS-8950 | Agent: Claude Code

Goal: List each tag once.

Prompt summary: Asked why the sidebar listed two B&W tags, one with 379 photos and one with a single photo.

Technical context: one photo's embedded keywords end in a NUL character. `normalize_tag_text` now drops control characters, which also cleans keywords already saved in `library-index.json` and `tags.json` as they load.

## 2026-12-13T15:35:06-05:00 — Jump to sidebar tags by typing

Environment: XPS-8950 | Agent: Claude Code

Goal: Find tags in a long list from the keyboard.

Prompt summary: Asked that, after clicking a tag in the sidebar (for example 1959), pressing a letter such as B should move the list to the first tag starting with that letter.

Technical context: the tag list takes typing only while it was the last thing clicked, so the photo rating and flag keys still work everywhere else.

## 2026-12-13T15:22:16-05:00 — Fix sidebar folder focus and side panel resizing

Environment: XPS-8950 | Agent: Claude Code

Goal: Make clicking a photo show its folder, and make the side panels resize properly.

Prompt summary: Reported that on Windows, clicking a photo did not center or highlight its folder in the folder view; that the scroll bar flashed when the mouse was over the Inspector's resize edge; and that the Inspector could not be resized.

Technical context: egui gave the mouse to a thin scroll bar lying inside the panel's resize area, which then widened and lost it again every frame. Scroll bars now have an outer margin larger than the resize grab radius, with simulated-mouse tests.

## 2026-12-13T15:00:58-05:00 — Show website screenshots in a pop-up window

Environment: XPS-8950 | Agent: Claude Code

Goal: Let visitors enlarge a screenshot without losing the page.

Prompt summary: Asked for website screenshots to open in a pop-up window instead of taking over the whole screen.

## 2026-12-13T14:40:00-05:00 — Moves always keep metadata

Environment: m4-mini | Agent: Claude Code

Goal: Remove a needless choice from the Move dialog and review sidecar wording.

Prompt summary: Asked to remove the "Migrate PicCraft metadata" checkbox so moved photos always keep their metadata, and to see where `.piccraft.json` is mentioned in order to decide whether to call it a folder sidecar file.

## 2026-12-13T14:26:00-05:00 — Snagit follow-up notes

Environment: m4-mini | Agent: Claude Code

Goal: Record what remains for Snagit support.

Prompt summary: Reported that Snagit captures work on the Mac, asked for a task to update Rust on the Windows PC, noted that tags for Snagit files can only live in the JSON file, and asked whether that single per-folder file counts as a sidecar.

## 2026-12-13T08:02:19-05:00 — Start the PicCraft website

Environment: XPS-8950 | Agent: Claude Code

Goal: Create a one-page public site for the current beta.

Prompt summary: Asked for a one-page Quarto site in the `docs` folder about the latest beta, with screenshots, a features list and plans for upcoming versions.

Technical context: source in `website/`, rendered to `docs/`; screenshots show only the Sample Gallery.

## 2026-12-13T07:40:26-05:00 — View-only Snagit support

Environment: m4-mini | Agent: Claude Code

Goal: Show Snagit captures without changing them.

Prompt summary: Asked to go ahead with view-only Snagit support, to put XMP sidecar work on hold, and noted that writing into photo files may wait for version 0.2.

## 2026-12-13T07:31:54-05:00 — Album counts follow search and filters

Environment: m4-mini | Agent: Claude Code

Goal: Make album counts consistent with folder counts.

Prompt summary: Confirmed that the count beside each album should change with search results, while all albums stay listed.

## 2026-12-13T07:20:31-05:00 — Keep damaged sidecar files

Environment: m4-mini | Agent: Claude Code

Goal: Never destroy saved tags that could be recovered.

Prompt summary: Approved keeping a damaged `.piccraft.json` instead of overwriting it.

## 2026-12-13T07:19:55-05:00 — Keep albums listed while filtering

Environment: m4-mini | Agent: Claude Code

Goal: Keep albums available as targets for filtered photos.

Prompt summary: Stated that albums must not disappear while a filter is on, because people may want to add filtered photos to an existing album.

## 2026-12-13T07:17:15-05:00 — New Album takes the selected photos

Environment: m4-mini | Agent: Claude Code

Goal: Make the sidebar's New Album button match the right-click menu.

Prompt summary: Asked for **New Album** to include any selected photos, and reported that the rotation-after-move bug appears to be resolved.

## 2026-12-13T07:12:25-05:00 — Marks filter counts, fresh search options, beta 6 notes

Environment: m4-mini | Agent: Claude Code

Goal: Start beta 6 with two filter changes.

Prompt summary: Asked for sidebar folder and tag counts to reflect the Marks filter; for search filters to return to their defaults at every start instead of being remembered; for hidden-folder behavior to be dropped from the known limitations because it is intended; for beta 6 release notes to be started early; and for a list of other small fixes to do before larger work.

## 2026-12-13T07:00:21-05:00 — Rebuild the beta 5 macOS DMG

Environment: m4-mini | Agent: Claude Code

Goal: Ship a DMG that matches the current source.

Prompt summary: Asked for an updated beta 5 DMG, since the source code had changed since the last build, and for the related documentation to be updated.

## 2026-12-13T06:49:44-05:00 — Clarify the Windows install steps

Environment: XPS-8950 | Agent: Claude Code

Goal: Make the beta 5 install instructions match what Windows shows.

Prompt summary: Reported that installing showed "Windows protected your PC", then needed **More info** and **Run anyway**, and asked for the release notes to describe this accurately.

## 2026-12-13T06:45:54-05:00 — Check beta 5 against beta 4 and prepare the Windows release

Environment: XPS-8950 | Agent: Claude Code

Goal: Confirm nothing was lost and finish beta 5 on Windows.

Prompt summary: Asked for Failed Files to state just the reason when it is known, such as a zero-byte file; for a check that the Mac's unused-code cleanup did not remove any beta 4 capability or introduce errors, especially on Windows; and, if all is well, for the beta 5 setup file and updated documentation.

Technical context: the check also found and fixed a case where editing a photo in a folder that had not loaded yet overwrote its `.piccraft.json`.

## 2026-12-13T06:37:34-05:00 — Note failed-file causes for the website

Environment: XPS-8950 | Agent: Claude Code

Goal: Keep support notes for the future website.

Prompt summary: Asked for a note that zero-byte files are one reason photos appear in Failed Files, to go in the supporting notes and on the website later, and to confirm that the size limit affecting large TIFFs is already noted.

## 2026-12-12T21:07:50-05:00 — Lock down 0.1.0-beta.5

Environment: m4-mini | Agent: Claude Code

Goal: Finish the beta 5 release on the Mac.

Prompt summary: Asked for the release notes, all documentation updates and the macOS DMG.

## 2026-12-12T19:38:51-05:00 — Move the tag sort buttons right and clear warnings

Environment: m4-mini | Agent: Claude Code

Goal: Tidy the Tags bar and the build.

Prompt summary: Asked for the "Popular" and "A-Z" buttons to sit further right, with a gap before the count, and pointed out that the code still produced warnings.

## 2026-12-12T19:19:17-05:00 — Put the tag sort choice on the Tags bar

Environment: m4-mini | Agent: Claude Code

Goal: Stop the sort control taking up a tag's row.

Prompt summary: Asked for clickable "Popular" and "A-Z" on the Tags header bar itself, without the word "Sort", and confirmed the Albums resize and Location link work.

## 2026-12-12T18:57:10-05:00 — Quick beta 5 fixes

Environment: m4-mini | Agent: Claude Code

Goal: Clear small open tasks.

Prompt summary: Confirmed Ctrl+A and Ctrl+D work; asked for the Albums resize to stop pulling the Watch List up, for the Inspector's location path to open in Finder, and for a tag sort order choice.

## 2026-12-12T16:42:23-05:00 — Plan view-only Snagit support

Environment: m4-mini | Agent: Claude Code

Goal: Let PicCraft show Snagit captures.

Prompt summary: Asked whether PicCraft could read Snagit files, supplied samples to check, and asked for view-only support to be added to the beta 5 task list.

## 2026-12-12T13:49:39-05:00 — Name the Inspector button consistently

Environment: m4-mini | Agent: Claude Code

Goal: Use one name for the side panel.

Prompt summary: Noted the button opening the panel said "Tags" over thumbnails and "Inspector" in the Photo Viewer, and asked for "Inspector" in both.

## 2026-12-12T13:44:32-05:00 — Show when results are filtered

Environment: m4-mini | Agent: Claude Code

Goal: Make an active filter obvious without a banner.

Prompt summary: Asked for a bright indicator near the top when results are filtered, reviewed a mockup, and asked for it to be built.

Technical context: Amber pill in the library header (search, Marks and tag filters) with "N of M photos"; clicking clears all three.

## 2026-12-12T13:33:50-05:00 — Sample Gallery submenu

Environment: m4-mini | Agent: Claude Code

Goal: Make the Sample Gallery easy to control during demonstrations.

Prompt summary: Asked for a Tools > Sample Gallery entry with Sample Gallery Only, show or hide, and reset.

Technical context: Added sample_gallery_only to the settings file (optional, omitted when off).

## 2026-12-12T13:08:50-05:00 — Beta 5: Sample Gallery as real files

Environment: m4-mini | Agent: Claude Code

Goal: Let sample photos be deleted and restored like real photos.

Prompt summary: Reported that sample images could not be deleted. Asked that the Sample Gallery have the same menus and behaviour as real files, stored in the user's home folder, with a way to restore it for the next demonstration. Said work is now on beta 5.

Technical context: version 0.1.0-beta.5; files written to ~/PicCraft Sample Gallery and watched like any folder; the in-memory sample photo type was removed.

## 2026-12-12T13:05:04-05:00 — Correct the macOS first-launch instructions

Environment: m4-mini | Agent: Claude Code

Goal: Give Mac users instructions that work on current macOS.

Prompt summary: Reported that right-click → Open only offers Move to Trash or Done, asked about a Terminal command, then asked for the release notes and README to be fixed.

Technical context: macOS 15 and later need Open Anyway in Privacy & Security; xattr quarantine removal is the Terminal alternative. Beta 4 release notes and README updated; no rebuild needed.

## 2026-12-12T11:49:45-05:00 — Build the beta 4 macOS DMG

Environment: m4-mini | Agent: Claude Code

Goal: Get 0.1.0-beta.4 ready to publish.

Prompt summary: Asked for the macOS DMG to be built and the release notes updated so beta 4 can be published.

Technical context: cargo test (154 passing), then scripts/package-macos.sh; size and SHA-256 added to the release notes, README Mac link moved to beta 4.

## 2026-12-12T11:35:00-05:00 — Describe non-destructive as current, not permanent

Agent / device: Claude Code — XPS-8950

Goal: Avoid defining PicCraft as a non-editor, and record the plan for writing to files.

Prompt summary: Asked not to call PicCraft "not an editor", because editing is planned soon. The README should stress that PicCraft is non-destructive at this time. Planned order: once the program is trusted, first embed ratings, tags and keywords in the files; then edit photos, always saving the originals in a hidden folder as Picasa did.

## 2026-12-12T11:25:00-05:00 — Put the non-destructive promise up front in the README

Agent / device: Claude Code — XPS-8950

Goal: Make it obvious early in the README that PicCraft is an organizer, not an editor, and never changes photo files.

Prompt summary: Asked for the README to emphasize near the top that everything PicCraft does is non-destructive: it manages photos rather than editing them, and tagging, ratings and similar changes are stored in the `.piccraft.json` sidecar file.

## 2026-12-12T11:12:00-05:00 — Expand the Sample Gallery, fix exit hang, trim README limitations

Agent / device: Claude Code — XPS-8950

Goal: Make the built-in Sample Gallery able to demonstrate most features, fix a hang on exit, and correct the README limitations.

Prompt summary: Asked to hold beta 4 for one more change: expand the built-in Sample Gallery (studying the features, adding photos with tags, ratings and picks) so demo videos can use only the gallery. Asked for a way to reset the gallery to how it ships so people can practise, and for a future built-in tutorial and a downloadable real-photo sample gallery to be added to the task list. Reported that closing PicCraft with X while a new watch folder was being added hung the program. Asked to remove inaccurate items from the README's current limitations (profiling note, cache backup, ratings/flags/captions, macOS testing note) and say only that Linux has no installer and must be built from source.

Technical context: new sample_gallery.rs table (37 drawn photos, nested folders, presets), TagStore::reset_sample_gallery, sample rotation; exit now flushes the index once, logs timings to shutdown.log and exits promptly.

## 2026-12-12T11:05:00-05:00 — Say what happens when a watched folder is added again

Agent / device: Claude Code — XPS-8950

Goal: Make re-adding an already-watched folder visible to the user, and list it as a feature.

Prompt summary: Asked what happens when a folder that is already watched and hidden is added again (it is updated, not duplicated, using the chosen mode and Hidden setting). Asked for a status-bar message saying what changed, for it to be listed among the program's features in the README and later the website, and to rebuild beta 4.

Technical context: model::find_readded_folders and model::watch_list_add_message (unit-tested) used by add_watched_folders.

## 2026-12-12T10:50:00-05:00 — Prepare the 0.1.0-beta.4 release

Agent / device: Claude Code — XPS-8950

Goal: Check that beta 4 is ready, build the Windows installer, and write the final release notes.

Prompt summary: Asked for a last check that everything is ready for the 0.1.0-beta.4 release, then to build the setup file and create the release notes. While that ran, asked to fix the compiler warnings so people building the source don't see them.

Technical context: removed unused methods and marked test-only helpers `#[cfg(test)]` (zero warnings in release, debug and test builds); About box summary updated; Inno Setup installer and SHA-256 in `releases/0.1.0-beta.4/`; README, CHANGELOG and task lists updated; macOS DMG still to build on the Mac.

## 2026-12-12T10:00:00-05:00 — Private notes for release announcements

Agent / device: Claude Code — XPS-8950

Goal: Keep social media release notes synchronized between computers without publishing them.

Prompt summary: Asked where to keep social media notes for releases so they sync between computers without drawing attention; chose a separate private GitHub repository, created it, and asked for it to be set up with a template and beta 4 drafts.

## 2026-12-12T08:45:00-05:00 — Larger thumbnails and slider hint

Agent / device: Claude Code — XPS-8950

Goal: Let thumbnails grow large enough to fill a big monitor and explain the slider double-click.

Prompt summary: Reported that double-clicking the thumbnail slider for a 12-photo folder only filled about half of a 38-inch screen and asked whether the PC algorithm differs from the Mac; found the slider was already at its 288 px maximum. Asked to raise the maximum to 576 px, and for a hover hint on the slider about double-clicking. Also asked for Ctrl+scroll in the thumbnail view to change the thumbnail size (moving the slider), mentioned in the slider's hover text.

Technical context: metrics::THUMB_SLIDER_MAX = 1.5 on the same Picasa curve; grid tiles over 340 px use the Preview tier when at most 12 are on screen, falling back to thumbnails; slider tooltip.

## 2026-12-12T08:15:00-05:00 — Keep hidden folders in the Watch List; Watch List filter

Agent / device: Claude Code — XPS-8950

Goal: Keep hidden folders visible in the Watch List with their status, and make long Watch Lists searchable.

Prompt summary: Reported that a folder hidden from the right-click menu disappeared from the sidebar Watch List; asked for every watched folder to stay listed with its hidden status shown. Asked for a quick search to filter watched folders (for example "1975"). Asked whether the Folder Manager intro should also say that hiding a folder does not remove its thumbnails.

Technical context: sidebar Watch List lists hidden rows greyed with the Hide item checked in the Watch List submenu; model::watched_folder_matches_filter used by the sidebar and Folder Manager filters; Folder Manager intro text extended.

## 2026-12-12T07:45:00-05:00 — Hidden watched folders, multi-select, Watch List menu

Agent / device: Claude Code — XPS-8950

Goal: Let watched folders be hidden while their thumbnails are still prepared, and make the Watch List easier to manage at scale.

Prompt summary: Asked for a "Hide" option for watched folders alongside Scan Once and Scan Always: hidden folders keep getting thumbnails but do not appear in the left-hand folder list, can be added hidden from the start, and can be shown at any time. Asked to select several watched folders at once to change them together, and for a right-click Watch List submenu in the left panel with Scan Once, Scan Always, and Hide (current setting checked). Reported that Folder Manager grows taller than the screen with about 95 watched folders and needs to scroll. Asked for the README and beta 4 release notes to be updated.

Technical context: WatchedFolder::hidden (optional JSON field); model::HiddenRootFilter and partition_hidden_photos; hidden_photos warmed after the visible library; Folder Manager multi-select and pinned footer; TreeAction::SetFolderHidden.

## 2026-12-12T00:50:00-05:00 — Build the beta 3 Windows installer

Agent / device: Claude Code — XPS-8950

Goal: Build the Windows setup file for 0.1.0-beta.3 and update the release notes.

Prompt summary: Asked for the beta 3 setup installer to be built and the release notes documentation to be updated.

Technical context: cargo test (141 passing) and cargo build --release, then Inno Setup 6 compiled releases/0.1.0-beta.3/PicCraft-0.1.0-beta.3.iss; size and SHA-256 added to RELEASE_NOTES.md and a .sha256 file.

## 2026-12-12T00:40:00-05:00 — Compiler warnings cleanup and tracking

Agent / device: Claude Code — XPS-8950

Goal: Clean up the release build's compiler warnings.

Prompt summary: Asked whether the build's compile errors (actually warnings) should go in the task list, then approved fixing the two redundant `.clone()` warnings and adding a task to review the unused-code warnings.

Technical context: app.rs folder-dialog title clones removed; unused items are mostly leftovers from the removed cache-layout migration worker in disk_cache.rs.

## 2026-12-12T07:00:00-05:00 — Start beta 4: albums, stale status bar

Agent / device: Claude Code — m4-mini

Goal: Begin 0.1.0-beta.4 with virtual albums, fix the stale status bar, and start the beta 4 release notes.

Prompt summary: Chose virtual albums as the next big feature (Windows-only work waits until later). Reported that after deleting photos the status bar still showed the last selected photo and asked that it be cleared whenever nothing is selected. Asked to start the beta 4 release notes and changelog.

Technical context: version bumped to 0.1.0-beta.4; releases/0.1.0-beta.4/RELEASE_NOTES.md draft; status bar only shows a photo while it is in the selection.

## 2026-12-12T04:00:00-05:00 — Trash noise, background Trash, search pop-up layout, beta 3 release documents

Agent / device: Claude Code — m4-mini

Goal: Make large Trash moves quiet and non-blocking, finish the search pop-up layout, and prepare the beta 3 release documents.

Prompt summary: Reported that trashing thousands of photos made a Trash sound for every file, asked for the move to run in the background with progress and no sound, then reported a "Scanning folders" rescan after the deletes. Asked for the power search prefixes to appear in the same Search Options window as the checkboxes, with Select All and Select None kept. Asked for all beta 3 release documents to be built.

Technical context: platform::move_files_to_trash (batched, silent on macOS via NSFileManager), background worker with progress, watcher suppression during Trash moves; CHANGELOG, RELEASE_NOTES.md and TESTER_EMAIL.md for 0.1.0-beta.3 refreshed.

## 2026-12-12T02:30:00-05:00 — Power-user search prefixes

Agent / device: Claude Code — m4-mini

Goal: Add field-specific search prefixes without removing existing search options.

Prompt summary: Asked for extra power-user search syntax (file:, folder:, path:, tag:, people:, caption:, type:, date:) in addition to the current options. Also reported that a rotated photo moved into a subfolder and back did not keep its rotation, and that skipped TEMP folders should be visible or remembered.

Technical context: new app/src/search_query.rs; integrated into search_engine.rs and app.rs; plain temp/tmp folders are no longer skipped.

## 2026-12-12T01:30:00-05:00 — New empty subfolder missing during a search

Agent / device: Claude Code — m4-mini

Goal: Make a new subfolder appear in the sidebar so photos can be dragged into it, and move the GIF decoder work to the PC.

Prompt summary: Asked for the GIF decoder work to be a task for the Windows PC in beta 4. Reported that with "Show selected folder and descendants" on, a newly created subfolder below a folder with search results did not appear, so nothing could be dropped into it, and said that mode is meant to show descendants whether or not they match the search.

Technical context: The mode already shows every folder in the tree; the empty folder was not in the tree at all because the tree is built from photos plus only the empty folders created through PicCraft in the session. Added `find_empty_disk_subfolders` and `selected_disk_subfolders`, refreshed when a folder is selected and when a scan finishes.

## 2026-12-12T01:00:00-05:00 — Preview cache limit, drag fix, and beta 3 documentation

Agent / device: Claude Code — m4-mini

Goal: Build the automatic preview cache limit, fix the folder tree jumping during a drag, and prepare the 0.1.0-beta.3 documentation.

Prompt summary: Said thumbnails must never be deleted and only previews trimmed, that the Preview Cache Limit options should say so, and that "last viewed" times should be written while the app is idle; approved a 1 GB default with automatic trimming. Reported that dragging a photo during a search expanded every folder and lost the target folder. Asked whether the "New" badge on a new folder stays until a file is added. Asked for XMP sidecar development on the PC to be noted as a later version (0.1.0-beta.4), for a more forgiving GIF decoder only if it is an easy and loses nothing, and for all beta 3 documentation to be prepared.

Technical context: `preview_last_used` section in the cache index, in-memory touch recorded on each preview hit and committed when idle and on exit, `trim_previews` with a pure planner (`plan_preview_trim`), `preview_cache_limit_mb` config (default 1024, 0 = unlimited). Drag during a search now treats the folder tree as "selected folder and subfolders" instead of showing all folders. No GIF decoder change: the failing sample files were deleted, so the fix could not be reproduced or verified. Version bumped to 0.1.0-beta.3; added `releases/0.1.0-beta.3/`, README feature list, changelog, and task-list notes.

## 2026-12-12T00:05:00-05:00 — Put download links at the top of the README

Agent / device: Claude Code — m4-mini

Goal: Let non-technical readers find the download immediately when the README is shared directly.

Prompt summary: Asked for direct download links near the top of the README, since the README file itself (not the repository root) will be shared with non-technical people.

Technical context: Added a "Download PicCraft (free)" section right after the opening paragraph, with direct links to the beta.2 Windows installer and Mac disk image (both checked to resolve), short first-run steps for the Windows SmartScreen screen and the macOS Open Anyway step, and a release-checklist comment about updating the version in the links.

## 2026-12-11T23:30:00-05:00 — Failed Files menu, large-image option, and Check for Updates

Agent / device: Claude Code — m4-mini

Goal: Add the Failed Files menu entry, an option for images too large to process, and a manual update check; then discuss a cache size limit.

Prompt summary: Asked to include the Failed Files entry, the "ignore large TIFFs" idea (and to find out whether the limit applies only to TIFFs), and Check for Updates, then to talk more about the cache size limit. Earlier replies approved adding a small HTTP library, contacting GitHub's public release list, and the oldest-previews-first cache limit as a persistence change.

Follow-up 2: Asked for two right-click actions on photos, an exclude-from-PicCraft action and a delete-from-disk action, with terminology left to the assistant. Built "Exclude from PicCraft" (stored in the existing per-root exclusion list, so no format change) and "Move to Trash / Recycle Bin" with a confirmation, instead of a permanent delete. Also asked whether the rejected GIFs are animated; checked the real failed list: none are animated.

Follow-up: Asked for the update check to run automatically at launch and to show "Update available" with instructions in the title bar. Built a quiet startup check (on by default, Help-menu switch to turn it off), a green "Update available" button in the in-window menu bar, and per-system install steps in the update window.

Technical context: The decode limit is format-wide (120 MP, 32,768 px edge, 512 MB). Decoder memory-limit errors are now classified as too large. New `ignore_large_images` config field (additive). New `updates.rs` using `ureq` 2 (rustls), reading the release list and comparing versions; a live test is marked ignored.

## 2026-12-11T22:45:00-05:00 — Remember photo rotation

Agent / device: Claude Code — m4-mini

Goal: Make viewer rotation permanent per photo instead of temporary, and note the later EXIF step.

Prompt summary: Asked whether rotating left or right changes the real thumbnail. Learned it was only a temporary viewer rotation, and asked to save it in the JSON file so the folder remembers it, with a task for the future: when files are saved, set the EXIF orientation flag and rotate the cached thumbnail too.

Technical context: New optional `rotation` field in `PhotoSidecarEntry` (additive, omitted when 0); `ImageCache` folds a per-photo saved rotation into every texture key; Rot L / Rot R now emit `ViewerAction::RotateBy`. Roadmap item added in `tasks.md` for writing EXIF/XMP orientation later.

## 2026-12-11T22:20:00-05:00 — Start 0.1.0-beta.3: caption search, cache limit, update check

Agent / device: Claude Code — m4-mini

Goal: Pick the work for beta 3 and start with searchable captions.

Prompt summary: Approved the proposed plan: Check for Updates (with a small HTTP library and contacting GitHub), a cache size limit that removes the oldest previews first, and a conversation about XMP sidecars. Asked for caption search to go first. Noted that very large TIFFs and corrupt files show up as failed files and that large TIFFs may need graceful handling. Clarified that the releases are not marked as pre-releases.

Technical context: Added a `captions` option to `SearchOptions` (default on) and a pre-lowercased caption field in the search snapshot; `set_caption` now bumps the tag generation so the snapshot refreshes. Checked the public release list for the repository: both betas are normal releases, so the update check will read the newest entry of the release list.

## 2026-12-11T21:35:00-05:00 — Prepare the 0.1.0-beta.2 release and Windows installer

Agent / device: Claude Code — XPS-8950

Goal: Get everything ready for the 0.1.0-beta.2 beta release.

Prompt summary: Asked to update the release notes and tester email, build the Windows setup file, and handle the other release preparation steps for beta 2.

Technical context: Tests pass (123). Built `PicCraft-0.1.0-beta.2-setup.exe` with Inno Setup 6 (installer now reports `0.1.0-beta.2`) and recorded its SHA-256 in the release notes. Switched the Windows download links from the raw `win64.exe` to the setup file and added SmartScreen and upgrade guidance to the tester email. The macOS DMG must still be built on a Mac.

## 2026-12-12T00:10:00-05:00 — Cache pruning, and rescans caused by builds

Agent / device: Claude Code — m4-mini

Goal: Prune the cache of photos no longer in the library (oldest previews first), and find out why a scan started while idle.

Prompt summary: Agreed that cache entries for photos no longer in the library should be pruned and that deleting the oldest items first is better than the biggest, and asked how many images are in the cache. Later asked, after a "Scanning folders" banner appeared while idle, whether the assistant had deleted a bunch of files.

Technical context: Real numbers: library 28,447 photos; cache index 73,223 entries; 44,718 stale (about 143 MB); only 66 live previews, none older than 30 days. New Tools → Cache Maintenance → Prune Cache dialog (`build_prune_report`, `DiskCache::remove_cache_entries`) with stale-entry removal and an age-based preview prune using file creation time; no index format change, no last-used tracking yet. Idle rescan cause: building the project inside a watched folder churned `app/target`; folders with `CACHEDIR.TAG` are now skipped by scan and watcher. No user files were deleted.

## 2026-12-11T23:10:00-05:00 — Banner still appeared on a rescan; show only a dot

Agent / device: Claude Code — m4-mini

Goal: Make later rescans show only the pulsing dot, never the full banner.

Prompt summary: Reported a case where PicCraft had to scan again and the banner appeared, when the expectation was only a flashing dot after the program has started.

Technical context: Root cause: post-scan hydration set `needs_hydration`, which the banner logic read as "startup initializing", so every rescan looked like a fresh start. Now only the first hydration counts as startup (`startup_hydration_done`), and `scan_major` is true only for the first scan after launch or after adding a folder (`next_scan_major`); watcher, refresh, exclude, and move rescans are quiet.

## 2026-12-11T22:50:00-05:00 — Promote the +All multi-photo tagging feature

Agent / device: Claude Code — m4-mini

Goal: Feature the +All tagging shortcut prominently in the documentation and About box.

Prompt summary: Pointed out that Ctrl-clicking additional photos reveals a "+All" option beside tags, which makes tagging many similar photos very quick, and asked that it be promoted heavily.

Technical context: No behavior change. The feature is the existing "+All" button in the tag editor chips (shown for tags not applied to every selected photo). Added to the README (first item in "What makes PicCraft distinctive"), the About box feature list, the beta.2 release-notes highlight, the tester email, and the CHANGELOG About entry.

## 2026-12-11T22:30:00-05:00 — Option to scan inside .app bundles (off by default)

Agent / device: Claude Code — m4-mini

Goal: Stop scans from reading thousands of icons inside application bundles, with an option to turn it back on.

Prompt summary: Explained that the slow scanning was from old Affinity Photo, Designer, and Publisher apps deleted from the watched folders, which held thousands of images, and that PicCraft had been scanning inside the .app files. Asked for an option to scan inside apps or not. Also asked whether the deleted apps' photos would have disappeared at the next launch even without a manual rescan.

Technical context: Scanner and watcher skip `*.app` folders unless `scan_inside_app_bundles` is set; the setting is in Folder Manager and defaults to off. Startup always rebuilds the photo list from a fresh scan, so deleted files do not persist across launches.

## 2026-12-11T21:55:00-05:00 — Scanning takes too long with no new images

Agent / device: Claude Code — m4-mini

Goal: Find and fix why "Scanning folders" stays up or keeps returning when nothing changed.

Prompt summary: Reported that the "Scanning folders" step takes far too long even though there are no new images.

Technical context: Timed PicCraft's own scanner against the real watch list: about 5 s for the drive (11,608 photos) and 4 s for the home folder (24,316 photos) in a release build, so a single scan is not the problem. Likely causes fixed: the watcher treated extension-less paths (lock files, caches) as new folders and kept retriggering full rescans, and a new scan did not cancel the one still running. Added `PICCRAFT_TRACE=1` diagnostics to confirm in the user's session.

## 2026-12-11T21:30:00-05:00 — Investigate startup banner flicker and slow scan start

Agent / device: Claude Code — m4-mini

Goal: Find out why the Library Preparation banner flickers between "Scanning folders" and thumbnail caching at startup, and why it takes long before scanning appears to begin.

Prompt summary: At startup the "Library preparation in progress, scanning folders" banner sometimes flickers, takes a long time to go away before scanning really starts, and sometimes appears to begin creating thumbnails and then flips back to scanning. Asked whether a debug build would give more information.

Technical context: Likely cause is a second (watcher-triggered) full rescan of a very large watched tree: any folder-like create/remove/rename anywhere under a watched root counts as relevant. Not yet proven. Added opt-in tracing (`PICCRAFT_TRACE=1`) of scan starts, watcher triggers, and banner state changes instead of relying on a slower debug build.

## 2026-12-11T21:10:00-05:00 — Auto-hide the completed preparation banner

Agent / device: Claude Code — m4-mini

Goal: Let the finished (green) Library Preparation banner disappear by itself.

Prompt summary: Asked that once caching is finished and the banner has not been dismissed for about 10 seconds, it quietly disappear.

Technical context: `prep_completed_since` timestamps when the Completed banner first shows; after `COMPLETED_BANNER_AUTO_HIDE` (10 s) the banner is marked dismissed. Failed/error banners are not auto-hidden. Timed repaint ensures it hides without user input.

## 2026-12-11T20:50:00-05:00 — Plan XMP sidecar interoperability (no code yet)

Agent / device: Claude Code — m4-mini

Goal: Decide how PicCraft metadata should interoperate with other photo apps, and keep the plan on the task list.

Prompt summary: Deferred JPEG XL for now. Asked whether XMP sidecar files would be in addition to the existing JSON, proposed checking XMP file dates when a folder opens to decide whether to re-read changes, asked what Lightroom stores in XMP (edits, faces, other data), and asked whether caption changes should update the XMP file and whether to capture edit information now or remember to later.

Technical context: Agreed direction is `.xmp` alongside `.piccraft.json` (JSON stays master), two-way sync using date plus content hash, merge-only writes that preserve foreign data such as `crs:` edit settings; edit-storage decision deferred until editing exists. Recorded in `tasks.md` and `app/tasks.md`; no application code changed.

## 2026-12-11T20:15:00-05:00 — About box, Buy Me a Coffee, and prepare version 0.1.0-beta.2

Agent / device: Claude Code — m4-mini

Goal: Improve the About box, add the support link, and prepare the next version number and documentation.

Prompt summary: Asked for a Buy Me a Coffee link with its icon in the About box, linking to the user's account; no framework names (egui/eframe) in the About text, but a few more details about this version's features. Asked to treat the work as an update to the next version, number it properly, update all documentation, and make the program reflect it. Added that the menu bar is a good place for the Buy Me a Coffee button and that keeping in-window menus on macOS (no native menu bar) is acceptable.

Technical context: Version bumped to 0.1.0-beta.2 in `app/Cargo.toml`/`Cargo.lock`; the About box uses `CARGO_PKG_VERSION`; a drawn yellow coffee-cup button opens https://buymeacoffee.com/pbeens (found in the user's other site) and appears in the About box and at the right of the menu bar. CHANGELOG `[Unreleased]` released as `[0.1.0-beta.2] - 2026-12-11`; added `releases/0.1.0-beta.2/` notes, tester email, and installer definition. Native macOS menu bar decision recorded in `tasks.md`.

## 2026-12-11T23:50:00-05:00 — Folder sort options

Agent / device: Claude Code — m4-mini

Goal: Add sorting of the sidebar folder list.

Prompt summary: Asked for a folder sort option in the Folder menu: by folder name, by size, and by number of images. Asked whether anything else should be added, and then suggested "Last edited".

Technical context: `FolderSort` {Name, Size, ImageCount, LastEdited} plus reverse, applied by `sort_folder_views` after every tree rebuild and at startup; tree aggregates include subfolders. New optional config fields `folder_sort` and `folder_sort_reverse`.

## 2026-12-11T23:20:00-05:00 — Open the folder after a cache backup

Agent / device: Claude Code — m4-mini

Goal: Reveal the finished cache backup automatically.

Prompt summary: Asked that when a thumbnail cache backup completes, PicCraft automatically opens the folder containing it.

Technical context: On a successful, verified backup the app calls `platform::reveal_file_in_file_manager` on the ZIP.

## 2026-12-11T23:00:00-05:00 — Skip .tmp/.temp/tmp folders

Agent / device: Claude Code — m4-mini

Goal: Stop temp folders such as `.tmp` from staying in the library.

Prompt summary: Asked whether `.tmp` was on the skip list, then reported that a `.tmp` folder added earlier could not be removed except by excluding it, even after removing and re-adding its parent watched folder.

Technical context: The scanner only skipped `temp`; `~/.agents/.tmp` (881 photos in the cache index) was rescanned every time. Added `tmp`, `.tmp`, `.temp` to `EXCLUDED_DIR_NAMES`. The watcher still reports events there because a path component check could misfire for watched roots under such names.

## 2026-12-11T22:40:00-05:00 — Stop the preparation banner reappearing for small updates

Agent / device: Claude Code — m4-mini

Goal: Keep a dismissed Library Preparation banner dismissed unless a big job starts.

Prompt summary: Dismissed caching banners keep popping up again for tiny changes (1, 2, or 10 files). Asked that the banner return only for major work such as adding a folder, and that minor background updates be shown with something subtle such as a blinking dot.

Technical context: `is_major_prep_activity` (startup, user-started scan, or 100+ queued files) now gates un-dismissing the banner; watcher-triggered scans are tracked with `scan_from_watcher`. A pulsing status-bar dot shows quiet background work.

## 2026-12-11T22:10:00-05:00 — Skip developer/dependency folders when scanning

Agent / device: Claude Code — m4-mini

Goal: Make scans of large drives faster by skipping junk folders by default.

Prompt summary: Approved skipping junk folders by default, as proposed after a slow whole-drive scan, as the next piece of work.

Technical context: Added `.venv`, `venv`, and `site-packages` to the scanner's skipped folder names (`.git` and `node_modules` were already skipped); the file watcher now ignores events inside those folders. Folder Manager lists the full skipped set.

## 2026-12-11T22:00:00-05:00 — Keep release installers out of Git

Agent / device: Claude Code — XPS-8950

Goal: Stop committing setup files and other installer binaries; they will be uploaded manually to GitHub Releases.

Prompt summary: Asked to update `.gitignore` so setup files are not pushed to the repository.

Technical context: `.gitignore` now ignores `releases/**/*.{exe,msi,dmg,pkg,zip,AppImage,deb,rpm}` while keeping notes, `.iss`, and `.sha256` tracked. The previously committed macOS DMG was untracked with `git rm --cached` (local file kept). `releases/README.md` documents the policy.

## 2026-12-11T21:40:00-05:00 — Fix crash after excluding a folder during a scan

Agent / device: Claude Code — m4-mini

Goal: Fix the "index out of bounds" panic in the grid after a scan finished with fewer photos.

Prompt summary: Reported that PicCraft crashed after excluding the home Library folder during a scan, and pasted the panic: index 100728 out of bounds for a list of 67604.

Technical context: Finished scans replace `photos` with a smaller list, but `cached_filtered_indices` from the previous list was still used for drawing in the same frame. `drop_stale_filtered_indices` now trims indices and clears the filter cache key whenever `photos` is replaced (scan finish and photo moves).

## 2026-12-11T21:00:00-05:00 — File manager reveal for multiple selected photos

Agent / device: Claude Code — m4-mini

Goal: Make the right-click file-manager action work on all selected photos.

Prompt summary: Asked whether right-clicking with several images selected and choosing the file-manager option should show all of them rather than only the first.

Technical context: `platform::reveal_files_in_file_manager` (single `open -R` with all files on macOS; one window per folder elsewhere) and `selection_disk_paths` in the app; Copy File Path joins all paths.

## 2026-12-11T20:30:00-05:00 — Fix watched external drive disappearing from folder list

Agent / device: Claude Code — m4-mini

Goal: Keep every watched folder visible as its own top-level entry.

Prompt summary: After adding the home folder as a second watched folder, the external drive vanished from the sidebar folder list although it was still in the watch list.

Technical context: In Tree view all POSIX watched paths shared the trie root "/", so adding /Users/<me> next to /Volumes/<drive> produced a collapsed "/" node holding both. `build_folder_tree_with_extra_folders` now promotes the children of an unwatched, photo-less "/" root to top-level roots.

## 2026-12-11T20:00:00-05:00 — Keep deeply nested folder names visible

Agent / device: Claude Code — m4-mini

Goal: Stop deep folder nesting from pushing names off the sidebar edge.

Prompt summary: Noted that with many levels of subfolders the parent folders or names go out of view, and the folder list cannot scroll sideways. Asked for names to shift so they are all visible, if possible.

Technical context: `tree_indent_px` shrinks the per-level indent once nesting would leave under about 90 px for the name, so indentation is bounded by the row width.

## 2026-12-11T19:30:00-05:00 — Deselect-all shortcut and fit-all thumbnail slider

Agent / device: Claude Code — m4-mini

Goal: Add Ctrl/Cmd+D to deselect in the grid, and a double-click on the thumbnail slider that fits all photos on screen.

Prompt summary: Reported that Cmd+A works but Cmd+D should deselect everything in the thumbnail view. Confirmed grid rating and flagging works. Asked for double-clicking the thumbnail size slider to enlarge thumbnails until they fill the screen (sensible for roughly 10-40 photos), and to list it in the unreleased features.

Technical context: `thumb_size_to_fit_all` binary-searches the 72-288 px range using the grid's own layout math against the last drawn grid viewport; with too many photos it falls back to the smallest size.

## 2026-12-11T19:00:00-05:00 — Grid rating/flagging and failed-file folder highlight

Agent / device: Claude Code — m4-mini

Goal: Rate and flag photos from the thumbnail grid, and highlight the folder when a failed file is opened.

Prompt summary: Reported that clicking a failed file's path shows it in the grid but does not highlight its folder in the folder view, and asked for that if possible. Asked to be able to rate or flag one or several selected thumbnails in the grid. Confirmed captions work well.

Technical context: Library-mode shortcuts and a right-click Rate / Flag submenu call `mark_photos`; `select_diagnostic_file` expands tree ancestors and requests a one-shot scroll to the selected folder row.

## 2026-12-11T18:20:00-05:00 — Draft release notes for the next version

Agent / device: Claude Code — m4-mini

Goal: Start release notes for the next version without finalizing the changelog.

Prompt summary: Asked to begin assembling release notes for the next version, and to leave the changelog's `[Unreleased]` section open until told to finalize it.

Technical context: Draft at `releases/0.1.0-beta.2/RELEASE_NOTES.md` with placeholder version, date, URLs, and checksums. `CHANGELOG.md` and the Cargo version are unchanged.

## 2026-12-11T18:05:00-05:00 — Add photo captions

Agent / device: Claude Code — m4-mini

Goal: Implement per-photo captions as the next step after ratings and flags.

Prompt summary: Confirmed that captions should not replace filenames under grid thumbnails and approved the rest of the plan: a caption editor in the Inspector and caption display in the viewer, then pause for testing.

Technical context: Uses the existing `caption` sidecar field, so no persistence-format change. `TagStore::caption_for_photo` / `set_caption`, a caption box in Photo Info, and an overlay in the Photo Viewer.

## 2026-12-11T15:20:00-05:00 — Assess macOS compatibility without breaking Windows

Agent / device: Claude Code — m4-mini

Goal: Review the Windows-built PicCraft and determine what is needed to run it on macOS while keeping the Windows build working.

Prompt summary: Asked for a review of the existing project and an assessment of the work needed to adapt it for Macintosh, with a firm requirement not to break the PC version.

## 2026-12-11T20:50:00-05:00 — Sort by rating

Agent / device: Claude Code — m4-mini

Goal: Add sorting by star rating and clarify the Marks filter semantics.

Prompt summary: Asked whether the rating/flag filter is an OR or an AND (it is an AND with a minimum rating), then asked for sorting by rating.

## 2026-12-11T20:30:00-05:00 — Zoom slider behavior for small photos

Agent / device: Claude Code — m4-mini

Goal: Make the Photo Viewer zoom slider grow monotonically for photos smaller than the window.

Prompt summary: Asked whether the viewer's zoom slider first shrinks a small photo before enlarging it; it did, so the mapping was changed.

## 2026-12-11T20:10:00-05:00 — Fit cap, transparent PNGs, automatic moves

Agent / device: Claude Code — m4-mini

Goal: Cap Fit enlargement for small photos, fix transparent PNG thumbnails, add an automatic-move option, and queue Picasa.ini move support.

Prompt summary: Approved capping Fit at 200% and fixing transparent PNGs. Asked for a Tools option that makes photo moves automatic, with sidecar data moving along. Asked for Picasa.ini entries to travel with moved photos, deferred to the task list until sample files from the PC are available.

## 2026-12-11T19:40:00-05:00 — Banner button wiring and startup grace period question

Agent / device: Claude Code — m4-mini

Goal: Make the preparation banner lead to the failed-files list, and explain the Startup Grace Period setting.

Prompt summary: Noted that the banner's Cache Maintenance button opens Cache Statistics rather than the failed-files list and asked whether that is right; asked what the Startup Grace Period menu does.

## 2026-12-11T19:15:00-05:00 — Marks filter, camera info, startup and Fit reports

Agent / device: Claude Code — m4-mini

Goal: Add filtering by rating and flag; address slow startup, the viewer Fit sizing, and missing camera information in Photo Info; provide the optimized-build command.

Prompt summary: Asked for filtering by ratings and flags. Reported slow startup that seems to rescan everything, a Fit mode that is too tall vertically, and a missing camera field in Photo Info; confirmed tagging and auto-advance work well. Asked for the optimized-build command and to add it to the README.

Technical context: Added `MarksFilter` toolbar menu, EXIF Make/Model extraction, scanner exclusion fast path, and release-build instructions.

## 2026-12-11T18:30:00-05:00 — Implement ratings and picked/rejected flags

Agent / device: Claude Code — m4-mini

Goal: Build ratings and flags first, then captions and the update checker in separate, user-tested steps.

Prompt summary: Set the work order: ratings and flags together first, then wait for testing; then captions and testing; then the update checker and testing.

Technical context: Added `rating`/`flag` sidecar fields, a Photo Viewer bar with Auto-advance, keyboard shortcuts (zoom keys moved to F/Z), and grid badges.

## 2026-12-11T17:40:00-05:00 — Plan ratings/flags, update checking, and fix spurious rescans

Agent / device: Claude Code — m4-mini

Goal: Fix the library rescanning on its own, and plan the next features: ratings, picked/rejected flags, captions, a failed-files entry under Tools, and update checking.

Prompt summary: Approved ratings and picked/rejected flags (with a clickable shortcut bar and an auto-advance checkbox in the Photo Viewer, captions in the right-hand Inspector under Photo Info), deferred the date-range filter, slideshow, macOS menu bar, and Retina/external-drive checks, and asked for corrupted-file handling under Tools. Asked whether update checking and download are possible, and reported that the scan bar keeps reappearing on its own.

Technical context: Watcher now filters events through `scanner::is_relevant_watch_event`.

## 2026-12-11T17:00:00-05:00 — Make the Folder Manager watch list vertically resizable

Agent / device: Claude Code — m4-mini

Goal: Clarify and implement the task so the Folder Manager's watch list can be resized vertically, and identify further work.

Prompt summary: Clarified that the resizable item refers to the watch list inside Folder Manager, and asked what other work can be started.

## 2026-12-11T16:30:00-05:00 — Exclude specific folders from the Watch List

Agent / device: Claude Code — m4-mini

Goal: Let the user right-click a folder inside a watched parent and exclude it, for example because it contains corrupted pictures.

Prompt summary: Asked for a right-click action to remove or exclude specific folders from what PicCraft watches, even when a parent folder is watched.

Technical context: Added an optional `excluded` list per watched folder (backward-compatible JSON), scanner skipping, a context-menu action, and Folder Manager restore.

## 2026-12-11T15:45:00-05:00 — Ship a macOS release (DMG) and update docs

Agent / device: Claude Code — m4-mini

Goal: Make PicCraft fully usable on macOS, produce a shareable DMG for the existing 0.1.0-beta.1 release, and update all documentation to describe it as a Windows and Mac release without rebuilding the Windows version.

Prompt summary: Asked to do everything needed to match the Windows release on the Mac, deliver a DMG for public sharing, and update the release notes, README, and other documents. The Windows build is intentionally left for the next release.

Technical context: Added `scripts/package-macos.sh` (universal binary, `.icns`, `Info.plist`, ad-hoc signing, `hdiutil` DMG) and `platform::keys` for Cmd/Option shortcut hints.

## 2026-12-11T15:50:00-05:00 — Explain the Windows SmartScreen warning in the tester email

Agent / device: Codex — XPS-8950

Goal: Prepare beta testers for the expected Windows Defender SmartScreen warning when launching the unsigned PicCraft installer.

Prompt summary: Requested an email update explaining the Windows protection warning and how to proceed safely. Added source verification, the `More info` → `Run anyway` instructions, and a warning to choose `Don't run` for unexpected files.

## 2026-12-11T15:40:00-05:00 — Add failed-file recovery guidance to the beta release

Agent / device: Codex — XPS-8950

Goal: Help users recover or verify failed/unreadable photos from the diagnostics window without modifying originals automatically.

Prompt summary: Requested platform-specific guidance for Windows Photos, macOS Preview, and the Linux system image viewer, including saving a copy or deleting a confirmed unusable file. Added the guidance to the dialog and documented it in the current beta changelog and release notes.

## 2026-12-11T15:30:00-05:00 — Diagnose persistent unreadable-file count

Agent / device: Codex — XPS-8950

Goal: Determine why PicCraft still displays 11 failed/unreadable files and inspect `D:\Pictures\2005\200508 Waterloo Summer Institute\115_1561.JPG`.

Prompt summary: Verified that the JPEG exists and is recorded in PicCraft’s persistent unreadable-file registry with one attempt. The file has malformed JPEG structure (`Two Start of Frame Markers`); tolerant Windows decoding can open it, while PicCraft’s stricter decoder rejects it. The registry is skipping the unchanged file rather than retrying it, so the count correctly remains visible.

## 2026-12-11T15:20:00-05:00 — Build the Windows setup installer

Agent / device: Codex — XPS-8950

Goal: Produce a real installer for the first public beta instead of distributing the raw application executable.

Prompt summary: Approved proceeding with the existing Inno Setup definition. Compiled `PicCraft-0.1.0-beta.1-setup.exe`, recorded its SHA-256 checksum, and updated the release notes and tester email to use the installer download.

## 2026-12-11T15:10:00-05:00 — Add the SmartScreen installation screenshots to the README

Agent / device: Codex — XPS-8950

Goal: Document the two-stage Windows Defender SmartScreen warning shown when launching an unsigned PicCraft beta executable.

Prompt summary: Supplied the two installation-warning screenshots and requested that they be incorporated into the README. Added both repository-local images and referenced them in the SmartScreen guidance.

## 2026-12-11T15:00:00-05:00 — Document the Windows SmartScreen beta warning

Agent / device: Codex — XPS-8950

Goal: Explain the expected Windows Defender SmartScreen warning for unsigned beta executables and provide safe verification guidance in the README.

Prompt summary: Asked to address the “Windows protected your PC” screenshot in the README and include the screenshot. The guidance was added; the uploaded image still needs to be reattached as a repository-local file before it can be embedded.

## 2026-12-11T14:50:00-05:00 — Track thumbnail Ctrl+A and Ctrl+D shortcuts

Agent / device: Codex — XPS-8950

Goal: Ensure the next release supports reliable select-all and deselect keyboard shortcuts for thumbnail selection.

Prompt summary: Requested verification and regression coverage for `Ctrl+A` and `Ctrl+D` when selecting thumbnails, including filtered views.

## 2026-12-11T14:45:00-05:00 — Make the changelog comply with the documented standard

Agent / device: Codex — XPS-8950

Goal: Make `CHANGELOG.md` structurally follow Keep a Changelog conventions for the public beta.

Prompt summary: Asked to ensure the changelog complies after adding the Keep a Changelog and Semantic Versioning references.

## 2026-12-11T14:40:00-05:00 — Add changelog standard reference

Agent / device: Codex — XPS-8950

Goal: Identify the changelog convention used by the project and document it in the changelog header.

Prompt summary: Asked to add the Keep a Changelog and Semantic Versioning reference paragraph to `CHANGELOG.md`.

## 2026-12-11T14:35:00-05:00 — Plan next-release tag and watch-list interface changes

Agent / device: Codex — XPS-8950

Goal: Track the next-release interface refinements for tag sorting, watch-folder management, and Folder Manager sizing.

Prompt summary: Requested popularity/alphabetical tag sorting, moving the bottom-left Watch List into a dedicated popup accessible from `+ Watch Folders` or Folder Manager, and vertical resizing for the Folder Manager popup.

## 2026-12-11T14:25:00-05:00 — Add an application screenshot to the README

Agent / device: Codex — XPS-8950

Goal: Give visitors an immediate visual preview of PicCraft in the repository README.

Prompt summary: Asked to include a screenshot in the README; selected the existing tagged-library Inspector screenshot from `shots/tags_ui.png`.

## 2026-12-11T14:20:00-05:00 — Mention free and open-source status in tester email

Agent / device: Codex — XPS-8950

Goal: Tell prospective beta testers that PicCraft is free, open source, and intended to remain free.

Prompt summary: Asked to add the free and permanently free/open-source statement to the release tester email.

## 2026-12-11T14:15:00-05:00 — Complete GitHub Release form details

Agent / device: Codex — XPS-8950

Goal: Make the beta release notes sufficient to create the GitHub Release and provide the deterministic release asset download URL.

Prompt summary: Asked to fill in all release-note details needed for GitHub, including the release title, tag, settings, asset information, description, and download link.

## 2026-12-11T14:05:00-05:00 — Select failed files when opening diagnostics paths

Agent / device: Codex — XPS-8950

Goal: Make failed/unreadable-file diagnostics navigate to and highlight the selected file in PicCraft and the native file manager.

Prompt summary: Asked to add file selection/highlighting when clicking an image in the failed or unreadable files list, as part of the current beta release.

## 2026-12-11T13:50:00-05:00 — Keep completed preparation mode from reopening during tag edits

Agent / device: Codex — XPS-8950

Goal: Prevent the optional blocking preparation screen from appearing during ordinary post-preparation edits such as adding a tag.

Prompt summary: Reported that adding a tag briefly reopened the preparation popup when “Finish library preparation before browsing” was enabled; requested a software fix without changing release notes.

## 2026-12-11T13:35:00-05:00 — Prepare the first public beta release package

Agent / device: Codex — XPS-8950

Goal: Lock the first beta version, build the Windows release executable, update release documentation, and prepare tester outreach material.

Prompt summary: Asked to update the changelog, create release notes, build the executable/setup package, and draft an email inviting beta testers.

## 2026-12-11T12:45:00-05:00 — Persist failed/unreadable file diagnostics

Agent / device: Codex — XPS-8950

Goal: Prevent repeated slow attempts to decode unchanged unreadable files while providing a way to inspect and retry them.

Prompt summary: Asked to implement the proposed persistent failed-file list, including a diagnostics view and retry workflow.

## 2026-12-11T12:35:00-05:00 — Audit menus against README feature inventory

Agent / device: Codex — XPS-8950

Goal: Compare PicCraft’s menus and menu-driven commands with the README feature list and document any omitted capabilities.

Prompt summary: Asked for a run-through of all menus to identify features not yet included in the comprehensive README feature list. The audit covered File, View, Folder, Tools, Help, and menu-driven cache/performance controls.

## 2026-12-11T12:30:00-05:00 — Add preparation-before-browsing mode to README feature list

Agent / device: Codex — XPS-8950

Goal: Ensure the README accurately lists PicCraft’s option to finish library preparation before normal browsing.

Prompt summary: Asked whether the feature list includes the option to pause normal program operation while caching completes; clarified that manual background pause was listed, but the separate opt-in “Finish library preparation before browsing” mode was not explicitly documented.

## 2026-12-11T12:25:00-05:00 — Document executable build command

Agent / device: Codex — XPS-8950

Goal: Make the README explain how to build a new optimized Windows executable after source changes.

Prompt summary: Asked to add the release-build command and resulting `app\\target\\release\\piccraft.exe` path, along with the debug-build command, to the README.

## 2026-12-11T12:18:54-05:00 — Open photo location from clickable path information

Agent / device: Codex — XPS-8950

Goal: Let users navigate directly from a photo’s displayed location path to that folder in PicCraft’s folder browser.

Prompt summary: Asked to make a path such as `D:\\Pictures\\2015\\201507 CSTA Conference S6` clickable in the Path information so clicking it opens/selects the corresponding folder in the folder browser.

## 2026-12-11T12:18:01-05:00 — Remove completed thumbnail-cache migration workflow for public beta

Agent / device: Codex — XPS-8950

Goal: Remove the one-time flat-to-sharded thumbnail-cache migration utility now that the sole development cache has already been converted and PicCraft is being prepared for public beta testing.

Prompt summary: Authorized removing the migration software in Codex because Craft Anything’s daily Antigravity token allowance had been exhausted, while retaining the completed sharded cache format and verifying the application locally.

## 2026-12-11T11:38:36-05:00 — Track future cache codec benchmarking

Agent / device: Codex — XPS-8950

Goal: Evaluate whether JPEG XL or another compact image format could reduce PicCraft's cache size or improve cache performance.

Prompt summary: Asked to add a future task for investigating JPEG XL primarily as a cache format, with the decision based on measurements of size, encoding, decoding, browsing, startup, CPU, and maintenance performance rather than assumption.

## 2026-12-11T11:29:43-05:00 — Non-destructive flat-to-hash-sharded thumbnail cache migration

Agent / device: Craft Anything — XPS-8950

Goal: Migrate PicCraft's flat disk cache (`thumbs/<hash>.jpg`, `previews/<hash>.jpg`) to a 256-bucket hash-sharded layout (`thumbs/<xx>/<hash>.jpg`, `previews/<xx>/<hash>.jpg` using the first two hex characters of the unchanged cache hash) without wiping or regenerating valid thumbnails; add dual-layout lookups (sharded first, flat fallback) and sharded-only new writes; add cache layout schema versioning (`NotStarted`, `InProgress`, `Complete`, `Interrupted`) with crash-safe resumable checkpoints; run migration off the UI thread after startup and grace period while yielding to user interaction and visible thumbnails; update scanning, size accounting, targeted invalidation, Cache Maintenance statistics/verify/orphan-cleanup/backup, and add dedicated non-intrusive banner status + Cache Maintenance controls; verify with unit tests and a 20,000-file migration test.

Prompt summary: Requested an internal, non-destructive migration from PicCraft's flat thumbnail/preview cache to a hash-sharded layout (`thumbs/<first-two-hex>/<hash>.jpg` and `previews/<first-two-hex>/<hash>.jpg`, max 256 shard directories) using the exact existing cache hash; keeping migration off the UI thread and out of the critical startup path; adding schema/layout state tracking (`NotStarted`, `InProgress`, `Complete`, `Interrupted`) with resumable, crash-safe file moves and deterministic duplicate/corrupt handling; supporting dual-layout lookups during transition with all new writes using sharded paths; updating cache scanning, size accounting, targeted refresh, verification, orphan cleanup, and backup; displaying distinct non-intrusive reorganization status (`Reorganizing thumbnail cache: XX%`) plus safe Cache Maintenance controls (Start/Resume, Status, Cancel/Defer, Verify Layout, Back Up Cache); and adding unit tests plus a representative multi-ten-thousand-file cache test confirming responsive startup, zero unnecessary decoding, and clean interrupt/resume.

## 2026-12-11T10:49:18-05:00 — Separate application launch from library preparation for instant, non-blocking startup

Agent / device: Craft Anything — XPS-8950

Goal: Eliminate >5 s startup hangs and Windows "Not Responding" states by rendering the main window and UI immediately, moving cache initialization (`library-index.json` loading and `thumbs/` scan), watched-folder scanning, metadata/sidecar hydration, and background thumbnail generation completely off the UI thread, displaying a clear `"Preparing library…"` banner with an indeterminate bar until total workload is known, adding a configurable 2–5 s post-launch startup grace period before background caching begins, prioritizing visible first-screen thumbnails, adding cooperative cancellation and clean shutdown without corrupting state, instrumenting all startup timing milestones, and verifying with automated tests.

Prompt summary: Requested separating application launch from library preparation so PicCraft opens and renders its interactive UI immediately rather than taking >5 seconds or triggering Windows "Not Responding"; moving folder scanning, metadata loading, cache opening, indexing, and thumbnail generation off the UI thread; showing a clear `"Preparing library…"` state with an indeterminate progress bar until the workload is known; adding a configurable 2–5 second startup grace period after the interface becomes visible before starting low-priority background thumbnail caching while prioritizing visible first-screen thumbnails; ensuring startup never blocks window painting, minimize/maximize, folder expansion, search, thumbnail resizing, or closing; adding cooperative cancellation and clean shutdown during preparation; adding startup timing diagnostics (window creation, first usable UI frame, scan start/complete, cache init, first thumbnail displayed, background prep start); and adding automated tests verifying fast startup, grace-period gating, and clean shutdown.

## 2026-12-11T10:35:00-05:00 — Expand README feature inventory

Agent / device: Codex — XPS-8950

Goal: Provide a comprehensive, user-facing feature list in the root README.

Prompt summary: Requested a comprehensive README feature list covering PicCraft's implemented library, folder, search, caching, viewing, metadata, organization, interface, reliability, and diagnostic capabilities while keeping incomplete features identified separately.

## 2026-12-11T10:30:00-05:00 — Prepare preview release materials and installer policy

Agent / device: Codex — XPS-8950

Goal: Prepare PicCraft for sharing with beta testers through executable setup downloads and release pages.

Prompt summary: Asked to create a named release-materials area containing download instructions and URLs, improvements, tester scenarios, and email-composition information, while deciding the Windows installer’s default location and avoiding a portable distribution.

## 2026-12-11T10:27:02-05:00 — Fix Library Preparation progress bar accuracy and remove visible "in flight" count

Agent / device: Craft Anything — XPS-8950

Goal: Remove visible "in flight" counts from the Library Preparation banner UI; display queued remaining, `img/s`, ETA, and an accurate determinate progress bar computed from real completed work (`completed / (completed + remaining)`) updating per completed task (never inflating to ~95% from pre-cached photos and reaching 100% only at completion); use an indeterminate bar while scanning when totals are unknown/changing; freeze metrics on pause and continue on resume; and add automated tests.

Prompt summary: Requested removing the confusing visible "in flight" count from the Library Preparation banner while keeping queued remaining, images/sec, ETA, and a live determinate progress bar computed from actual work completed (`completed / (completed + queued + currently active)`) that updates per task, never displays a misleading ~95% or premature 100%, uses an indeterminate progress bar while scanning until the total is known, freezes on pause and resumes cleanly, and is covered by automated tests.

## 2026-12-11T10:22:12-05:00 — Document product differentiators and limitations

Agent / device: Codex — XPS-8950

Goal: Surface PicCraft's distinctive user-facing features and clearly describe its production status, capabilities, and limitations in the README and roadmap.

Prompt summary: Asked to document features such as the caching banner and search-aware folder visibility for the future website and README, and to profile the program's current status, included capabilities, and remaining limitations near the front of the README.

## 2026-12-11T10:17:17-05:00 — Consolidate caching status into top banner and fix sticky manual pause

Agent / device: Craft Anything — XPS-8950

Goal: Remove duplicate caching progress/activity indicators from the bottom status bar (keeping the bottom bar strictly for photo/file info and view controls), diagnose and fix sticky manual pause so clicking `Pause Caching` stays paused across timers, scrolling, clicks, folder/search changes, repaints, and worker completions until explicit `Resume Caching`, clearly show `Caching paused manually`, add lifecycle event tracing, and verify with multi-second regression tests.

Prompt summary: Requested removing the caching progress/activity indicator (spinner, progress bar, remaining count, img/s, ETA) from the bottom status bar so the top Library Preparation banner is authoritative, diagnosing and fixing why `Pause Caching` resumed almost immediately by strictly separating sticky manual pause from automatic interaction pause with a single authoritative shared state, displaying `Caching paused manually` with a `Resume Caching` button, adding correlated event tracing (`pause_clicked`, `manual_pause_state_changed`, `background_scheduler_stopped`, `resume_clicked`, `manual_pause_state_cleared`), adding multi-second regression tests, and updating documentation.

## 2026-12-11T10:06:46-05:00 — Add Folder Tree Visibility modes to Search Options pop-up

Agent / device: Craft Anything — XPS-8950

Goal: Extend the Search In Fields pop-up with a separate, mutually exclusive `Folder Tree Visibility` section (`Matching folders only`, `Show all folders`, `Show selected folder and descendants`) persisted across restarts with a visible mode indicator, tooltips, and Reset to Default, ensuring visibility changes never alter the search query or result set and adding tests for all three modes.

Prompt summary: Requested adding three mutually exclusive `Folder Tree Visibility` options (`Matching folders only`, `Show all folders`, and `Show selected folder and descendants`) to a separate section of the Search In Fields pop-up, keeping them decoupled from photo-matching fields, distinguishing zero-match folders from empty folders, keeping selected/new/drag targets visible, auto-expanding the selected folder's subtree in subtree mode without clearing search, persisting the selection with a visible indicator and Reset to Default, and adding tests verifying search-result invariance and all three tree modes.

## 2026-12-11T09:51:44-05:00 — Empty folders during search, top library preparation warning banner, caching safeguards, and opt-in preparation mode

Agent / device: Craft Anything — XPS-8950

Goal: Keep newly created, selected, and drag-target empty/zero-match folders visible during active search without clearing search (with `Show Folder Targets`, clear `(match/total)` counts, and distinct empty-view messages); add a prominent, calm top Library Preparation banner with Pause/Resume Caching, progress, `img/s`, ETA, and Cache Maintenance; harden interaction-priority safeguards and off-UI-thread work; add an opt-in `Tools -> Performance -> Finish library preparation before browsing` mode with safe `Cancel Preparation`; and verify with regression tests and 91k-photo benchmarks.

Prompt summary: Requested fixing search folder filtering so empty and newly created folders remain visible, auto-expanded, and selectable without clearing search (distinguishing empty folders, search-excluded folders, and unscanned folders, plus a temporary `Show Folder Targets` mode and full drag-target visibility); adding a prominent top warning banner during scanning, thumbnail caching, and metadata backfill with operation, queued/in-flight counts, percentage, `img/s`, ETA, Pause/Resume Caching, and Cache Maintenance; strengthening interaction-priority performance safeguards across resizing, folder expand/collapse, scrolling, search, selection, and Inspector; adding an opt-in `Tools -> Performance -> Finish library preparation before browsing` screen with `Cancel Preparation`; and adding tests, benchmarks, and documentation updates.

## 2026-12-11T09:39:58-05:00 — Token-aware search boundaries for people, tags, and keywords

Agent / device: Craft Anything — XPS-8950

Goal: Change person-name, tag, and keyword search matching to case-insensitive token-boundary matching (treating spaces, punctuation, underscores, and hyphens as boundaries so partial names like `Andy` do not match `Randy` and `Ann` does not match `Joanne`), preserve normal substring matching for File Name and Folder Name unless an explicit Exact Match option is enabled, and add regression tests.

Prompt summary: Asked to fix search matching so person names, tags, and keywords use case-insensitive token-aware matching (e.g., `Andy` matches `Andy` not `Randy`, `Ann` not `Joanne`, `Peter Beens` matches the complete phrase, spaces/punctuation/underscores/hyphens as token boundaries) while keeping normal substring behavior for File Name and Folder Name unless Exact Match is selected, with regression tests.

## 2026-12-11T09:32:45-05:00 — Fix Search Options responsiveness, off-UI-thread search filtering, and honest caching pause semantics

Agent / device: Craft Anything — XPS-8950

Goal: Ensure Search Options toggles immediately update scope label (never displaying "Default" when customized), results, folder counts, tag counts, and All Photos coherently with a clear Reset to Default action; move large-library search filtering off the UI thread with single-flight superseding and search-latency diagnostics; pause background caching/warming/backfill during search input and option editing; fix footer pause semantics so paused remaining counts stay stable while in-flight jobs are shown separately and update atomically on resume; and verify across 6 scenarios up to 91,000 photos.

Prompt summary: Requested hardening Search Options behavior (accurate non-Default scope label, reliable popup while caching, Reset to Default, independent and negative field tests), moving large-library search off the UI thread while pausing background caching/backfill and logging search interaction latencies + lock status, fixing paused footer counters that kept ticking down while "Caching paused for interaction" was displayed by separating queued, in-flight, completed, cache-hit, skipped, failed, and metadata-only scan counters, verifying across small/medium/91k libraries in active/paused/completed caching states, and updating documentation.

## 2026-12-11T08:49:26-05:00 — Search options pop-up, folder create/rename, drag-to-folder move, resizable filmstrip + viewer arrows, and cache maintenance

Agent / device: Craft Anything — XPS-8950

Goal: Enhance PicCraft's search, folder management, Photo Viewer navigation, and cache maintenance with: (1) a persisted Search Options pop-up with 7 independently toggled search fields and clear scope/empty-result messaging; (2) real on-disk New Folder, New Subfolder, and Rename Folder actions from folder context menus with validation and exact-path confirmation; (3) explicit, confirmed drag-and-drop on-disk photo moves with conflict policies, `.piccraft.json`/people migration, cache invalidation, and Undo Move; (4) a persisted resizable Photo Viewer filmstrip with proportional thumbnails plus left/right overlay navigation arrows; and (5) a `Tools -> Cache Maintenance` submenu (Open Cache Folder, verified ZIP Backup, Statistics, Verify, Safe Orphan Removal, confirmed Rebuild) plus a measured cache efficiency investigation before any format change.

Prompt summary: Requested a 6-part enhancement covering Search Options pop-up toggles, creating/renaming folders from the tree, confirmed transactional drag-and-drop on-disk photo moves with sidecar migration and Undo, a resizable virtualized Photo Viewer filmstrip with previous/next overlay arrows, a `Tools -> Cache Maintenance` suite with verified backups and a measured efficiency investigation on the ~1.9 GB / 91k-photo cache, comprehensive tests, and updated documentation.

## 2026-12-10T12:30:35-05:00 — Add read-only Picasa people/face-tag metadata import

Agent / device: Craft Anything — XPS-8950

Goal: Implement read-only import support for dedicated Picasa people/face metadata (XMP MWG-RS face regions, XMP Microsoft Photo `MPReg:PersonDisplayName`, `Iptc4xmpExt:PersonInImage`, and Picasa `.picasa.ini`/`Picasa.ini` `[Contacts2]` + `faces=` with global `contacts.xml` fallback) integrated into PicCraft's unified Tags system, search, tag filtering, versioned cache index (`v3 -> v4` in-place migration with off-UI-thread backfill), and diagnostics without exposing face coordinates or modifying source files.

Prompt summary: Asked to add robust read-only import support for Picasa people/face metadata across XMP face regions, `Iptc4xmpExt:PersonInImage`, and `.picasa.ini` `Contacts2` records, distinguish ordinary keywords, imported people, and sidecar tags internally while deduplicating them in PicCraft's unified Tags and search UI, preserve originals with non-destructive hiding/renaming, keep extraction off the UI thread with a backward-compatible cache/index migration, report people counts and sources in diagnostics without exposing face coordinates, add unit tests, and update documentation.

## 2026-12-10T12:27:57-05:00 — Verify Picasa people-tag import

Agent / device: Codex — XPS-8950

Goal: Determine whether PicCraft imports person/people tags embedded by Picasa.

Prompt summary: Asked whether PicCraft is pulling in the people tags embedded by Picasa.

## 2026-12-10T12:20:42-05:00 — Add Collapse All Subfolders control

Agent / device: Craft Anything — XPS-8950

Goal: Provide a convenient way to collapse (and expand) all subfolders in the folder tree, plus targeted subfolder collapse on individual folders, with persisted state.

Prompt summary: Asked for a way to collapse all subfolders in the folder tree.

## 2026-12-10T11:26:00-05:00 — Fix delayed/retroactive UI state presentation on thumbnail click and Inspector dock

Agent / device: Craft Anything — XPS-8950

Goal: Diagnose and fix the P0 event/repaint presentation delay where thumbnail clicks and Inspector dock actions failed to visibly update until a later interaction, add Event-ID correlated diagnostic logging, eliminate any UI-thread file I/O or 56k rebuild on cached thumbnail clicks, and verify across active, paused, and finished caching states.

Prompt summary: Reported from live testing (caching at ~4.8 img/s with 3,961 remaining, footer showing "Caching paused for interaction") that clicking a thumbnail or the Inspector dock control did not visibly update until a later interaction caused the earlier selection to appear retroactively, and requested event-ID correlated logging plus fixes ensuring clicks and dock controls respond within 250 ms without stale retroactive updates or blocking source/index work.

## 2026-12-10T10:50:45-05:00 — Add performance diagnostics and fix P0 UI freeze on 56k-photo library

Agent / device: Craft Anything — XPS-8950

Goal: Add an opt-in `--diagnostics` mode and debug menu overlay measuring UI frame stages, interaction latencies, cache state, and lock contention; reproduce Scenarios A–D on a 56,760-photo library to identify the true blocking stage before fixing; apply the smallest targeted fix preserving the cache format; and add regression benchmarks and a full before/after report.

Prompt summary: Reported that PicCraft remained unusable on a 56,760-thumbnail (~1.2 GB) library—clicking thumbnails took >15s, dock minimize/maximize/resize stalled, and PicCraft consumed ~1 full CPU core even after caching stopped—and requested adding bounded `Instant`-based diagnostics first, measuring Scenarios A–D, fixing the measured bottleneck with minimal targeted changes, adding regression tests, and reporting before/after measurements.

## 2026-12-10T10:41:59-05:00 — Incorporate custom PicCraft application icon

Agent / device: Craft Anything — XPS-8950

Goal: Integrate the user-provided `app/assets/icons/piccraft-icon.png` across the window/taskbar/dock icon, Windows executable icon resource, top toolbar branding, and About dialog.

Prompt summary: Provided a new application icon at `app\assets\icons\piccraft-icon.png` and asked to incorporate it into PicCraft.

## 2026-12-10 — PicCraft application icon

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Create a recognizable application icon for PicCraft and place it where the app can incorporate it.

Prompt summary: Requested an appropriate program icon, saved in a suitable folder under `app/`, with the final location reported for Craft Anything.

## 2026-12-10T10:31:21-05:00 — Adaptive interaction mode to keep UI responsive during thumbnail caching

Agent / device: Craft Anything — XPS-8950

Goal: Diagnose and fix severe UI unresponsiveness during active thumbnail caching by pausing/throttling background caching during user interactions, giving the active selection exclusive fast-lane priority with stale-request cancellation, lowering interactive GPU upload pressure, adding non-modal paused/resumed footer status, and adding instrumentation and regression tests.

Prompt summary: Reported that PicCraft became nearly unusable while thumbnail caching was active (5–6 CPU cores saturated across 8 worker threads, >15s thumbnail click delays, delayed window minimize/maximize) and requested an adaptive interaction mode that immediately pauses/throttles background caching on clicks/folder switches/viewer/window/scroll/keyboard activity, gives the active photo exclusive priority while superseding stale requests, reduces per-frame GPU upload bursts, resumes via a tunable debounced idle timer, displays non-modal "Caching paused for interaction" and "Caching resumed" status, and adds timing instrumentation and regression tests while preserving the existing cache format and persistence.

## 2026-12-10T10:19:03-05:00 — Collapsible, dockable right panel with separate minimizable Info and Tags sections

Agent / device: Craft Anything — XPS-8950

Goal: Build a persistent, collapsible right panel that docks flush to the right edge and contains separate minimizable sections for Photo Info, Tags, and Recommended Tags matching the left sidebar.

Prompt summary: Requested a collapsible right panel whose state is remembered across sessions, docked all the way to the right when collapsed, with separate individually minimizable sections for Photo Info and Tags matching the collapsible entries on the left panel.

## 2026-12-10T09:42:15-05:00 — Show Date Taken in Tags & Info and clarify Simple view

Agent / device: Craft Anything — XPS-8950

Goal: Extract and display EXIF/XMP Date Taken in the Tags & Info and Photo Properties panels, and clearly explain what the Simple folder tab does.

Prompt summary: Reported that Tags & Info was not displaying the date a photo was taken even on images with embedded capture dates, and asked again what the Simple folder view does.

## 2026-12-10T09:26:26-05:00 — Clarify Simple tab, speed up viewer preview, and fix disappearing filmstrip thumbnails

Agent / device: Craft Anything — XPS-8950

Goal: Clarify the sidebar `Simple` view mode, eliminate slow viewer preview loading, and fix filmstrip thumbnails repeatedly disappearing and reappearing in large libraries.

Prompt summary: Asked what the `Simple` tab does, reported that preparing viewer previews takes a long time, and noted that filmstrip thumbnails repeatedly appear and disappear while viewing a photo.

## 2026-12-10T09:19:50-05:00 — Log sluggish search typing task and fix remaining sideways images

Agent / device: Craft Anything — XPS-8950

Goal: Track sluggish search typing in `app/tasks.md` for later optimization and fix remaining cases where sideways photos were not automatically rotated upright.

Prompt summary: Reported that typing in the search field feels sluggish and asked to add that to the task list for now, and noted that some sideways images were still not being rotated automatically.

## 2026-12-10T09:09:08-05:00 — Filter sidebar Tags list to active search results

Agent / device: Craft Anything — XPS-8950

Goal: Update the sidebar Tags list during an active search so it displays only tags associated with the matching search results and their match counts.

Prompt summary: Requested updating the sidebar tags list alongside folder counts during a search so only tags present on the matching search results appear.

## 2026-12-10T09:07:16-05:00 — Hide zero-match folders during active search

Agent / device: Craft Anything — XPS-8950

Goal: Suppress folders with zero matching results in the sidebar during an active search so only folders containing matches are shown.

Prompt summary: Confirmed that updating sidebar folder counts during search worked well and requested hiding folders with a count of zero so only matching folders appear while searching.

## 2026-12-10T04:24:42-05:00 — Show per-folder search result counts in the sidebar

Agent / device: Craft Anything — XPS-8950

Goal: Display live search match counts beside every folder in the sidebar while keeping thumbnail results scoped to the selected folder.

Prompt summary: Liked that search results stay scoped to the selected folder and requested updating each sidebar folder's count to show the number of matching search results in that folder.

## 2026-12-10T04:16:11-05:00 — Always show search results in thumbnail view

Agent / device: Craft Anything — XPS-8950

Goal: Keep search results in the Library thumbnail grid even when searching from Photo Viewer, pressing Enter in the search box, or matching only a single photo.

Prompt summary: Requested that searching always displays search results in thumbnail view, even when there is only one matching result.

## 2026-12-10T03:55:43-05:00 — Faster startup, wrapping unified tags, and compact recommended tags

Agent / device: Craft Anything — XPS-8950

Goal: Eliminate sluggish startup on large libraries, wrap tag chips cleanly inside the panel, unify tags without separating "PicCraft Tags", and list recommended tags cleanly in priority order without repetitive explanations.

Prompt summary: Reported that opening PicCraft felt sluggish, shared a screenshot showing tag chips overflowing horizontally without wrapping, asked why tags were differentiated under "PicCraft Tags", and asked to remove the per-item "often used with" text from recommended tags and simply list them in priority order.

## 2026-12-10 — AlbumCraft review and separate PicCraft roadmap

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Review AlbumCraft for reusable features and keep PicCraft-level tasks separate from the Craft Anything application task file.

Prompt summary: Asked whether the more mature AlbumCraft source was worth reviewing, requested task notes, clarified that the PicCraft tasks file belongs at the root, and then clarified that `app/tasks.md` should remain as a separate Craft Anything roadmap. Created root `tasks.md` and retained `app/tasks.md`.

## 2026-12-10T03:41:19-05:00 — Remember last position and large-library caching/switching performance

Agent / device: Craft Anything — XPS-8950

Goal: Persist window and library position across restarts and eliminate slowdowns when caching or switching folders across tens of thousands of photos.

Prompt summary: Requested that PicCraft remember its last position and reported that after adding tens of thousands of photos, both thumbnail caching and switching folders became very slow.

## 2026-12-09T16:00:55-05:00 — Clarify tags vs. embedded keywords and add footer throughput/ETA

Agent / device: Craft Anything — XPS-8950

Goal: Clarify the UI distinction between PicCraft tags and embedded file tags, and make ongoing thumbnail generation prominent in the footer with processing speed and estimated time remaining.

Prompt summary: Asked whether embedded keywords and PicCraft tags are different since the panel showed "no tags yet" above embedded keywords, and requested a more prominent footer activity indicator during thumbnail updates showing estimated time left and images per second.

## 2026-12-09T15:46:24-05:00 — Fix folder view showing empty after tag click

Agent / device: Craft Anything — XPS-8950

Goal: Ensure clicking a folder in the sidebar always shows its photos and clicking a sidebar tag never lands on an empty grid when the tag's photos are in another folder.

Prompt summary: Reported that clicking a folder showing 12 images displayed "No photos found in this view" after previously clicking a tag; fixed folder clicks to clear stale tag filters, made tag clicks switch to All Photos when the selected folder has no matches, and added explicit Clear Tag Filter and Clear Search actions to the empty view.

## 2026-12-09T15:45:02-05:00 — Question on sidebar tag clicking during scanning

Agent / device: Craft Anything — XPS-8950

Goal: Clarify how sidebar tag filtering interacts with an active folder selection and ongoing thumbnail scanning.

Prompt summary: Asked whether clicking a tag in the left panel should display matching thumbnails immediately or if scanning newly added folders was delaying it.

## 2026-12-09T15:39:12-05:00 — Minimize buttons for sidebar sections

Agent / device: Craft Anything — XPS-8950

Goal: Allow flattening the sidebar Folders, Tags, and Watch List sections with a single click using a minimize icon.

Prompt summary: Requested a minimize icon (such as an underscore) beside the item count on the left-sidebar Folders, Tags, and Watch List headers so any list (such as Watch List) can be flattened completely without dragging it closed.

## 2026-12-09T15:34:28-05:00 — Extract embedded photo tags during thumbnail generation

Agent / device: Craft Anything — XPS-8950

Goal: Pull existing embedded XMP, IPTC, and EXIF keywords into PicCraft's tag list live as thumbnails are created without modifying original files.

Prompt summary: Observed from the tag list that PicCraft was not pulling in embedded photo tags while generating thumbnails.

## 2026-12-09T15:31:46-05:00 — Automatic EXIF rotation support

Agent / device: Craft Anything — XPS-8950

Goal: Respect EXIF orientation metadata so portrait and rotated photos display upright automatically.

Prompt summary: Reported that PicCraft was not applying EXIF rotation data to orient rotated photos upright.

## 2026-12-09T15:27:27-05:00 — Vertically resizable sidebar Tags and Watch List sections

Agent / device: Craft Anything — XPS-8950

Goal: Allow resizing the sidebar Tags and Watch List sections vertically by dragging.

Prompt summary: Reported that the sidebar Tags and Watch List sections could not be resized and requested being able to resize them up and down.

## 2026-12-09T15:22:56-05:00 — Persistent tag list and auto-completion

Agent / device: Craft Anything — XPS-8950

Goal: Persist the master list of keyword tags and provide live auto-completion as the user types tags.

Prompt summary: Requested storing a persistent list of all keyword tags so PicCraft offers auto-completion as the user begins entering tags.

## 2026-12-09T15:13:52-05:00 — Select photo when revealing in File Explorer

Agent / device: Craft Anything — XPS-8950

Goal: Ensure right-clicking an image and choosing Show in File Explorer highlights the exact photo inside File Explorer.

Prompt summary: Reported that right-clicking an image to open it in File Explorer should select the specific photo file rather than only opening the folder.

## 2026-12-09T15:07:46-05:00 — Cross-platform folder and image right-click menus

Agent / device: Craft Anything — XPS-8950

Goal: Add OS-aware right-click context menus to both folders and images with native file manager, properties, thumbnail refresh, and watch-list actions.

Prompt summary: Requested right-click context menus for folders and images using OS-appropriate file manager terminology (Windows File Explorer, macOS Finder, etc.), including opening folders or revealing images in the file manager, opening native OS file properties, refreshing thumbnails, removing folders from the watch list, and other suitable common actions.

## 2026-12-09T11:34:28-05:00 — End-to-end tagging system and tag recommendations

Agent / device: Craft Anything — XPS-8950

Goal: Implement PicCraft's user-managed tagging system, portable JSON persistence, multi-photo editing, filtering/search, and an algorithmic co-occurrence tag recommendation engine.

Prompt summary: Implement end-to-end keyword tagging stored in versioned crash-safe JSON sidecars (separate from future EXIF/IPTC/XMP metadata and never modifying original files), supporting add/edit/remove/rename, single- and multi-photo tagging, sidebar tag browsing, folder/search/tag filtering, case/whitespace normalization, schema migrations, comprehensive tests, and an extensible weighted co-occurrence tag recommendation engine that accounts for relationship strength beyond global popularity and selected-folder context.

## 2026-12-09T10:52:43-05:00 — Faster folder counts and search box focus fix

Agent / device: Craft Anything — XPS-8950

Goal: Speed up initial photo counts when adding folders and fix the toolbar search box losing focus after typing the first letter.

Prompt summary: Asked to speed up initial image counts beside newly added folder names (especially when adding multiple folders at once) and reported that typing the first letter in the top-right search box caused it to jump out of focus so additional characters could not be typed.

## 2026-12-09T10:41:36-05:00 — Fix footer ready-count mismatch

Agent / device: Craft Anything — XPS-8950

Goal: Make the footer `ready` count match the actual number of unique cached photos instead of exceeding the total photo count.

Prompt summary: Pointed out that the folder tree showed 1,812 total photos while the footer reported 2,357 ready, highlighting a math mismatch in the footer status counters.

## 2026-12-09T10:33:08-05:00 — Cached thumbnail loading performance

Agent / device: Craft Anything — XPS-8950

Goal: Make already-cached folders load thumbnails quickly even while background thumbnail generation is running.

Prompt summary: Reported that loading thumbnails in a folder whose thumbnails were already cached felt slow, asked whether concurrent thumbnail generation was causing it, and asked whether performance could be improved.

## 2026-12-09T10:33:00-05:00 — Opt-in AI-friendly interface

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Keep PicCraft’s default interface Picasa-like while making agentic tools discoverable on demand.

Prompt summary: Add an opt-in `AI-friendly` menu setting that reveals agent, skill, and automation actions while keeping those options hidden by default. Persist the preference, show its active state, and leave normal filesystem actions available in either mode.

## 2026-12-09T10:30:00-05:00 — Footer unselected state and monotonic remaining counter

Agent / device: Craft Anything — XPS-8950

Goal: Hide filenames in the footer when no photo is picked and show a steady remaining uncached photo count instead of the bouncing worker batch.

Prompt summary: Requested that the footer not display a filename when no photo is selected and that the footer track total remaining uncached photos instead of the small worker batch counter.

## 2026-12-09T10:29:00-05:00 — Folder context menu and skills

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Define a modern folder right-click menu and an extensible agentic skill system.

Prompt summary: Add cross-platform actions such as opening a folder in Explorer/Finder, refreshing thumbnails, and opening the folder in configured VS Code or Antigravity installations. Consider automatic application detection, configuration, agentic workflows, and user-created skills, while recording the design and priorities in `app/tasks.md`.

Technical context: Prefer a safe external-skill host initially, with versioned JSON manifests and support for Python, shell, or executable skills; require permissions and confirmation for destructive or file-transmitting actions, and reserve a native Rust skill API for a later extension point.

## 2026-12-09T10:27:00-05:00 — Queue counter consistency question

Agent / device: Craft Anything — XPS-8950

Goal: Understand why the footer queue counter repeatedly dropped and then rose again during caching.

Prompt summary: Asked why the footer queue counter went down and then back up again instead of counting down consistently.

## 2026-12-09T10:26:00-05:00 — README agent wording

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Clarify the agents named in the README.

Prompt summary: Replace the broader “dedicated VS Code workflow” wording with the explicit list “Codex, Claude Code, or Antigravity.”

## 2026-12-09T10:24:00-05:00 — MIT license file

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Make PicCraft’s MIT licensing decision explicit in the repository.

Prompt summary: Add the actual MIT `LICENSE` file rather than merely describing MIT as a future intention in the README, and update the README and project history accordingly.

## 2026-12-09T10:20:00-05:00 — Root README

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Complete the required root project documentation from the AgenticProjectInitializer setup.

Prompt summary: Add a root `README.md` following the initializer’s project-structure guidance, covering PicCraft’s purpose, current status, build/test commands, repository map, independent-project disclaimer, MIT licensing intent, and deferred Quarto/GitHub Pages website.

## 2026-12-09T10:19:40-05:00 — Fix selected-folder loading priority bug

Agent / device: Craft Anything — XPS-8950

Goal: Fix the live bug where selecting a folder did not immediately prioritize loading its images.

Prompt summary: Reported that the program was not prioritizing the currently selected folder when loading images.

## 2026-12-09T10:12:00-05:00 — Website design standard and future site

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Establish the design reference for PicCraft’s future public website without creating the website yet.

Prompt summary: Copy the supplied Peter Beens website `DESIGN.md` standard into the project, plan to use Quarto hosted on GitHub Pages, and defer website creation until the desktop application is ready.

Technical context: The standard defines a warm-paper, charcoal, and clay visual system, accessible light/dark themes, responsive layouts, Quarto integration, and a software/product site profile.

## 2026-12-09T10:08:22-05:00 — Selected-folder Thumbnail cache prioritization

Agent / device: Craft Anything — XPS-8950

Goal: Prioritize caching images inside the currently selected folder and its descendants ahead of unrelated library background warming.

Prompt summary: Add a `SelectedFolder` scheduling tier ordered as `Visible` -> `SelectedFolder` (exact normalized path-boundary match including descendants) -> `Nearby` -> `Background`, immediately promote/demote queued jobs on folder selection changes without disrupting in-flight work or cached files, keep queues bounded for large folders, add tests, and update `app/tasks.md`, `CHANGELOG.md`, and `prompts.md`.

## 2026-12-09T10:05:39-05:00 — Footer cache-size status

Agent / device: Craft Anything — XPS-8950

Goal: Show persistent thumbnail-cache size in the footer.

Prompt summary: Add a live, human-readable `Thumbnail cache` size to the footer, counting only PicCraft-owned cache files and related index data while keeping disk-cache size separate from in-memory/GPU usage.

## 2026-12-09T10:01:19-05:00 — Agent workflow and documentation location

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Apply the AgenticProjectInitializer conventions and place traceability files at the project root.

Prompt summary: Read the supplied master prompt, run through its setup guidance, and correct the location and format of the changelog and prompt log. The prompt log must keep the agent and device on one line.

Technical context: Existing application roadmap is `app/tasks.md`; preserve that established location unless separately authorized to move it.

## 2026-12-09T09:56:14-05:00 — ArtCraft shared-library audit

Agent / device: Craft Anything — XPS-8950

Goal: Decide which ArtCraft libraries PicCraft should adopt and when.

Prompt summary: Audit `craft-libs`, prioritize `craft-atomic`, defer `craft-browse`, `craft-cms`, `craft-crs`, and `craft-ui` until their prerequisites exist, and record the priorities and reasons in the roadmap.

## 2026-12-09 — Documentation workflow

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Begin maintaining project history and prompt traceability.

Prompt summary: Start maintaining a changelog and `prompts.md`, with the agent and device merged onto one line in prompt entries.

## 2026-12-09 — Reusable ArtCraft libraries

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Determine whether ArtCraft provides reusable core libraries for PicCraft.

Prompt summary: Investigate the ArtCraft open-source ecosystem after its shared-library revision and identify libraries that other programs can access.

## 2026-12-09 — Viewer-resolution policy

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Keep large-library browsing and viewing responsive.

Prompt summary: Assess whether the viewer should load original-resolution images and define a browsing-preview versus editing-original image pipeline, including lazy prioritized caching for large libraries.

## 2026-12-09T09:48:45-05:00 — Thumbnail cache implementation

Agent / device: Craft Anything — XPS-8950

Goal: Add persistent, efficient thumbnails and previews.

Prompt summary: Implement a disk-backed thumbnail and medium-resolution preview cache, prioritize visible images, bound concurrency and memory, invalidate stale entries, and reserve original images for explicit inspection, editing, or export.

## 2026-12-09 — Current thumbnail behavior review

Agent / device: ChatGPT/Codex — XPS-8950

Goal: Understand the existing image-loading and caching strategy.

Prompt summary: Inspect whether PicCraft saves thumbnail equivalents, determine their dimensions and format, and evaluate the efficiency of the current in-memory GPU texture approach.

## 2026-12-09T09:43:42-05:00 — Track ad-hoc requests in roadmap

Agent / device: Craft Anything — XPS-8950

Goal: Keep all follow-up feature requests recorded in the roadmap for future documentation and website notes.

Prompt summary: Requested that any user-given tasks outside the initially planned roadmap items be added to `tasks.md` so everything stays documented.

## 2026-12-09T09:39:59-05:00 — Multi-folder watch list selection

Agent / device: Craft Anything — XPS-8950

Goal: Let the user add several photo folders to the watch list in a single dialog action.

Prompt summary: Requested the ability to select multiple folders at once when adding photos to the watch list.

## 2026-12-09T09:33:01-05:00 — Shared-parent Tree View

Agent / device: Craft Anything — XPS-8950

Goal: Group separately watched sibling folders beneath their actual filesystem parent.

Prompt summary: Refactor Tree View around normalized, case-insensitive filesystem paths while preserving watched status, Flat View behavior, subtree selection, expansion state, and tests.

## 2026-12-09T09:23:06-05:00 — Persistence format review

Agent / device: Craft Anything — XPS-8950

Goal: Replace the planned INI direction with portable PicCraft-managed persistence.

Prompt summary: Review the planned `.piccraft.ini` usage, distinguish configuration from metadata and cache state, and document a versioned JSON strategy without inventing a migration for files that do not yet exist.

## 2026-12-09T09:08:20-05:00 — Initial Rust desktop app and roadmap

Agent / device: Craft Anything — XPS-8950

Goal: Start an incremental Rust photo organizer inspired by Picasa with core browsing, viewing, watch-list controls, and a prioritized roadmap.

Prompt summary: Start a Rust version of the target photo organizer focusing first on the basic interface, folder tree view, photo viewer, adding folders to the watch list, and creating a prioritized `tasks.md` for future features.
