# Tester email draft

**Subject:** Would you be willing to test PicCraft, a Picasa-inspired photo manager?

Hi [Name],

I hope you'd be willing to test a photo manager I've been creating. It's an independent, Picasa-inspired application called PicCraft, intended to provide a familiar way to browse and organize a photo library.

PicCraft is free and open source, and my intention is for it to always remain free and open source.

It is not complete yet, but it already loads and browses images, creates thumbnails, supports searching, and lets you tag, rate, flag, and caption photos. PicCraft's tags, ratings, flags, and captions are stored in a small sidecar JSON file rather than written into the image itself, so the original photos are not modified.

One feature I'm especially pleased with: Ctrl-click (Cmd-click on a Mac) several photos and, in the panel on the right, click **+All** beside a tag to apply it to all of them at once. It's a very fast way to tag a lot of similar photos. Please give it a try.

New in this version:

- star ratings and Picked/Rejected flags, from the viewer or straight from the thumbnail grid, with a Marks filter and sort by rating;
- captions, and the camera make and model in Photo Info;
- right-click to exclude a subfolder from the watch list, and a choice of folder sort orders;
- optional moves without confirmation, faster scans, and a quieter preparation banner.

Some of the features already available include:

- watched folders with Tree, Flat, and Simplified folder views;
- thumbnail and viewer-preview caching with a visible preparation banner;
- search by filename, folder, tags, keywords, people, file type, and date;
- search-aware folder visibility, including an option to show all folders;
- read-only import of supported Picasa people names and face metadata;
- non-destructive tagging, tag search, autocomplete, and tag recommendations;
- a photo viewer with zoom, pan, previous/next navigation, a resizable filmstrip, and navigation arrows;
- folder creation, drag-and-drop photo moves, and undo for the last move;
- cache maintenance, diagnostics, backup, and failed-file reporting.

You can download the beta here:

- Windows: https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.2/PicCraft-0.1.0-beta.2-setup.exe
- Mac (Apple Silicon and Intel, macOS 11 or later): https://github.com/pbeens/PicCraft/releases/download/v0.1.0-beta.2/PicCraft-0.1.0-beta.2-macos.dmg

On a Mac, open the disk image and drag PicCraft into Applications. The beta isn't notarized by Apple yet, so the first time you open it, right-click PicCraft and choose Open (on recent macOS versions you may instead need to click Open Anyway in System Settings > Privacy & Security). The release page has step-by-step instructions.

On Windows, run the setup file. It installs PicCraft for your user account only, so no administrator password is needed. If you already have the earlier beta, the new version replaces it, and your tags, cache, and settings are kept. Because the installer is not yet signed with a commercial Windows code-signing certificate, Windows Defender SmartScreen may display **Windows protected your PC**. This is an expected publisher-verification warning for this unsigned beta, not a PicCraft error. Please make sure you downloaded the installer from the link above. In the warning dialog, select **More info**, confirm that the application is the PicCraft installer you downloaded, and then select **Run anyway**. Select **Don't run** if the file came from another source or the filename does not match `PicCraft-0.1.0-beta.2-setup.exe`.

This is an early beta, so please keep your original photos and normal backups. If you find a problem, it would be helpful if you could tell me what you did, what you expected, what happened instead, and include a screenshot if possible.

You can reply directly to this email with feedback, questions, or recommendations. You can also report problems or suggest improvements through the GitHub Issues page:

https://github.com/pbeens/PicCraft/issues

Thank you for considering it!

[Your name]
