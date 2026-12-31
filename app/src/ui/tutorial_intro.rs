//! The first screen of each tutorial: the same points as the tips under the animation, with
//! room to explain them more fully.

pub(super) type Intro = (&'static str, &'static [(&'static str, &'static str)]);

pub(super) const WATCH: Intro = (
    "PicCraft does not import or move your photos. You tell it which folders to watch, and it shows what is in them, including their subfolders.",
    &[
        ("Add folders", "Click + Watch Folders in the toolbar, or + Add Folders under the folder list, and choose one or more folders. Your photos stay where they are."),
        ("The first time", "PicCraft reads the folder and makes small preview pictures, called thumbnails. A bar at the top shows progress, which can take a while for a large folder. You can keep working, or pause it. When it finishes, the bar counts down from 10 seconds and hides. Dismiss closes it at once."),
        ("Later updates", "When only a little has changed, the bar stays away. A short message at the bottom shows that PicCraft is checking your folders. A large batch of new photos brings the bar back."),
        ("Scan Always", "PicCraft watches the folder, so photos you add or remove show up while it is open. This is the usual choice, and suits folders you add to often."),
        ("Scan Once", "PicCraft looks at the folder when it starts, or when you rescan, and does not watch it in between. This suits folders that rarely change, such as old scans."),
        ("Hide and Show", "Hide keeps a folder and its photos out of the folder list, the grid and search. PicCraft still keeps it up to date, so Show brings it back at once."),
        ("Remove", "Takes the folder off the Watch List. Nothing is deleted from your drive."),
        ("Rescan", "If another program has changed your files and you do not see it, right-click the folder and choose Rescan Folder. To rescan everything, click Scan under the folder list, or Rescan All Now in the Folder Manager."),
    ],
);

pub(super) const RATE: Intro = (
    "Rating helps you find your best photos again, long after you have forgotten which folder they are in. You do not have to rate every photo, and you can change a rating at any time.",
    &[
        ("No stars", "You have not looked at this photo yet, or you have not decided. Leave it that way until you have. That way you can always tell what is still waiting for you."),
        ("X (Reject)", "A photo you have decided to get rid of, such as a blurry one, a badly exposed one or an accidental shot of the floor. On your first pass, reject only the clear misses. Nothing is deleted yet. Later, choose Ratings & Flags > Rejected, look through them once more, and delete them all at once."),
        ("1 star", "Worth keeping, but only just. Perhaps it is the only picture of a person or a moment, even though it is not a good one. If you would be happy to delete it, press X instead."),
        ("2 stars", "A fine photo, but nothing special, such as a near-copy of a better shot or a simple record of the day."),
        ("3 stars", "A good photo. These are the ones to look at again when you want something to share, print or edit."),
        ("4 stars", "A very good photo, one you would be happy to show other people."),
        ("5 stars", "The best of the best. Be strict and give very few, so that your favourites are always easy to find."),
        ("P (Pick)", "A short list of photos you want to work on next, such as ones to edit, print or send to someone. A Pick is separate from the stars, so you can remove it when the job is done and the stars stay."),
        ("A quick way", "Turn on Auto-advance, so the next photo appears as soon as you press a key. Go through once and press X on the clear misses. Then go through again and give stars to the rest. If you are unsure about one, leave it and move on."),
        ("Your scale", "There is no official meaning for each star. The ones above are a common way to start. Decide what yours mean, and then use them the same way every time."),
    ],
);

pub(super) const REJECT: Intro = (
    "Rejecting is a safe way to sort out the photos you do not want. You flag them first, look at them together, and only then delete them. The animation shows each step.",
    &[
        ("X (Reject)", "Press X to flag the photo you are looking at, or the photos you have selected. It gets a red X. The file stays where it is, and nothing is deleted until you choose Delete."),
        ("Changed your mind?", "Select the photo and press U to remove the flag. Or press P, which turns the Reject into a Pick."),
        ("Check first", "Choose Ratings & Flags > Rejected to see only the rejects. Look through them before you delete, in case a good one slipped in."),
        ("Still safe", "PicCraft asks before it deletes, unless you have turned off Confirm Before Delete in the Tools menu. Deleted photos go to the Trash or Recycle Bin, so you can restore them if you need to."),
        ("Hide, don't delete", "If you would rather keep everything, choose Ratings & Flags > Hide rejected. The rejects stay on your drive but are out of the way."),
        ("When to reject", "Good reasons are blur, very poor exposure, eyes shut, or a near-copy of a better shot. If you are not sure, leave the photo alone."),
    ],
);

pub(super) const PICK: Intro = (
    "A Pick is a temporary flag for the photos you want to do something with. Pick them, do the job, then unpick them. Your star ratings are not changed.",
    &[
        ("P (Pick)", "Press P to add the photo you are looking at, or the photos you have selected, to your short list. It gets a green P. Choose Ratings & Flags > Picked to see the whole list together."),
        ("Export", "Select your Picks, right-click and choose Export to make copies to email, share or print. The copies go into an exports folder, and your originals stay as they are."),
        ("Tag or album", "If you will want this group again, give the photos a tag or add them to an album before you unpick them."),
        ("Finished?", "Select the photos and press U to remove the flag, so the list is empty and ready for your next job."),
        ("What is left", "Choose Ratings & Flags > Unflagged to see the photos you have not picked or rejected yet."),
        ("A job at a time", "Pick for one purpose, such as a printing order, finish it, unpick, and then start the next. That way two jobs do not get mixed together."),
    ],
);

pub(super) const ORGANIZE: Intro = (
    "There are three ways to organize photos in PicCraft, and they work together. Tags say what is in a photo, albums gather photos for a purpose, and folders are where the files live on your drive.",
    &[
        ("Tag", "Select a photo, type a word in the Add tag box in the Inspector and press Enter. PicCraft suggests tags you have used before. Tags are what you search for later, for example tag:beach."),
        ("Tag many at once", "Click one photo, then Shift-click another to select every photo between them. The Inspector shows how many have each tag, such as Beach (1/3). Click +All to give the tag to all of them."),
        ("Album", "Right-click the photos and choose Add to Album. An album gathers photos from any folder, such as everything for one trip or one printing order. Nothing moves, and a photo can be in many albums."),
        ("New subfolder", "Right-click a folder and choose New Subfolder, then type its name. It is a real folder on your drive, inside the folder you clicked. The folder you clicked stays selected."),
        ("Move", "Drag the selected photos onto a folder in the sidebar. The files really move there, and they keep their tags, ratings, captions and albums. Empty folders stay in the list so you can drag photos into them."),
        ("Which to use?", "Use tags for what is in the photo, albums for a project that cuts across folders, and folders for where the files are kept. You can use all three on the same photo."),
    ],
);

pub(super) const CAPTIONS: Intro = (
    "A caption and alt text are two different descriptions of a photo. A caption says what the photo means to you. Alt text says what is in it, for people who cannot see it.",
    &[
        ("Caption", "Select a photo and type in the Caption box in the Inspector, then click somewhere else. It is saved for you. A caption is for people looking at the photo: who, where, when, or the story behind it."),
        ("Where it shows", "In the Photo Viewer, the caption appears over the bottom of the photo."),
        ("Search captions", "The search box looks in captions as well. To look only in captions, type caption: first, such as caption:ridge."),
        ("Alt text", "Alt text is a written description of what is in the picture. A screen reader, which reads the screen aloud for people who are blind or have low vision, reads it out. Facebook, Bluesky, Mastodon and many websites have a place for it."),
        ("Pop Out", "Opens the alt text in a bigger window for longer descriptions. You can resize it, and it counts your characters, which helps when a website has a limit."),
        ("Copy", "Puts the alt text on the clipboard, so you can paste it into a website or a post."),
        ("Good alt text", "Start with what matters most. A sentence or two is usually enough. Leave out the words photo of, because the screen reader already says it is an image. Do not repeat the caption."),
        ("Where it is kept", "PicCraft saves captions and alt text in one small file in each folder, not inside your photos, so a website will not see them by itself. They go along when you move, rename or export the photo in PicCraft."),
    ],
);

pub(super) const COMPARE: Intro = (
    "Two tools for finding the right photo: Dates narrows the library to the years or days you want, and Compare puts similar photos side by side so you can decide which to keep.",
    &[
        ("Dates", "Click Dates in the toolbar to show only the photos taken in certain years, months or days. A photo's date comes from the camera when the file has one."),
        ("A year or a range", "Click a year to show that year. Shift-click another year to take in all the years between them. You can also type dates in the From and To boxes."),
        ("Clear it", "When a date range or another filter is on, an amber FILTERED label shows above the photos. Click it to clear every filter at once."),
        ("Compare", "Select two or more photos (a bigger screen has room for more), then click Compare above the photos. You can also right-click and choose Compare Photos, or use the File menu."),
        ("Same scale", "The photos sit side by side in one row. Each is drawn at its size compared with the largest, so a half-size copy looks half the size, and a crooked horizon is easy to see."),
        ("Details", "Under each photo are its size in pixels, its file size and its date, to help you decide which one to keep."),
        ("Delete", "The Delete button under a photo moves just that photo to the Trash or Recycle Bin. PicCraft asks first, unless you have turned off Confirm Before Delete in the Tools menu."),
    ],
);

pub(super) const SLIDESHOW: Intro = (
    "A slideshow plays your photos fullscreen, one after another, so you can sit back and watch them, or show them to someone else.",
    &[
        ("Which photos", "Select two or more photos to play just those. With nothing selected, it plays every photo you can see in the folder, album or search, in the order shown."),
        ("Start it", "Choose View, then Slideshow. In the Photo Viewer there is also a Slideshow button in the top bar, which plays the photos in view starting from the one you have open."),
        ("Pause and step", "Press Space to pause or play. Press Right for the next photo and Left for the one before."),
        ("Speed", "Move the mouse to show the controls bar. Choose 3, 5, 8 or 10 seconds for each photo. It starts at 5. PicCraft remembers your choice until you close it."),
        ("Loop", "With Loop on, the slideshow starts again after the last photo. Turn it off to stop at the end."),
        ("Rejected photos", "Photos you flagged Rejected are skipped, so the misses are not shown."),
        ("Leave", "Press Esc, click Exit, or double-click the photo. The controls and the hint line hide themselves when the mouse is still."),
    ],
);

pub(super) const OPEN: Intro = (
    "You do not have to start in PicCraft. Open a photo from your computer's files and it appears in the Photo Viewer, whether or not PicCraft knows its folder.",
    &[
        ("Open With", "Right-click a photo in Finder or File Explorer, choose Open With, then PicCraft. On Windows the setup program adds PicCraft to the list, or tick Tools > Show PicCraft in \"Open with\". On a Mac it is listed once the app is in Applications. On Linux it needs the app menu entry from the website's instructions."),
        ("Every time", "To open photos by double-clicking, set PicCraft as the app for that kind of file in your computer's settings. PicCraft never makes itself the default."),
        ("The offer", "If the folder is not in your Watch List, PicCraft offers to add it, or one of up to three folders above it. Once added, you can browse the photos around the one you opened."),
        ("Not now", "Choose Not now, or press Esc, to look at the photo on its own. You can still rate it, tag it and caption it, and nothing is added to the Watch List."),
        ("Already open", "Only one copy of PicCraft runs at a time. Opening another photo shows it in the window you already have."),
    ],
);

pub(super) const KEEPERS: Intro = (
    "When you have several tries at the same shot, Compare shows them side by side so you can keep the best and mark the rest, all in one place.",
    &[
        ("Open it", "Select two or more similar photos, then press C or click Compare above the photos. A bigger screen has room for more."),
        ("Zoom", "Scroll over a photo, double-click it, or press + and - to zoom. Drag to move around. Every photo moves together, so you compare the same spot."),
        ("Pick a photo", "Click a photo to select it, or move between them with the Left and Right arrows. A blue outline shows which one the keys will change."),
        ("Judge it", "Press 1 to 5 to give stars and 0 to remove them. P picks, X rejects and U removes the flag. You can also right-click a photo. F fits the whole photos again."),
        ("Close", "Press C or Esc to close. Stars and flags are saved as you go, and rejected photos are not deleted."),
    ],
);

pub(super) const SHARE: Intro = (
    "Export makes copies of your photos at a size that is easy to email or post. The originals stay exactly as they were.",
    &[
        ("Select", "Select one photo or many, then right-click and choose Export. It is also in the File menu and the Photo Viewer."),
        ("Size", "Pick the length of the longest side, from 640 to 3840 pixels, or 100% for full size. Smaller photos are not enlarged."),
        ("Custom size", "Choose Custom size and type any number of pixels. This helps when a website or a printer asks for a certain size."),
        ("Where", "Copies go into an exports folder inside the photo's folder, with the size at the end of each name. Use Export folder to choose another name, or the same folder as the photo."),
        ("Originals", "Your photos are not changed. If a name is taken, the new copy is numbered, so nothing is replaced."),
    ],
);

pub(super) const ADD_RAW: Intro = (
    "PicCraft leaves RAW files alone until you ask for them, because reading them takes time. Think of it like an import into Lightroom: start it, let it work, and it is much quicker the next time.",
    &[
        ("Allow time", "A RAW file is large, and PicCraft has to read every one, then make its preview. A few files are quick, but a folder with thousands, or one on a slow or network drive, can take a long time. This is normal."),
        ("Start it", "Right-click a folder and choose Scan for RAW. When the folder you are looking at has RAW files that are not in PicCraft yet, there is also a Scan for RAW button above the photos. Subfolders are included."),
        ("Start small", "Try one shoot before a whole library. The bar shows how many files are done and about how long is left. You can't use PicCraft or pause until the scan ends, so start a big folder when you can leave it."),
        ("Next time", "PicCraft remembers the folder and keeps the previews it made. After that it reads only RAW files that are new or have changed."),
        ("Pair them", "Tick Pair RAW/JPEG above the photos to show a RAW and the JPEG with the same name as one photo, marked J+RAW. A RAW or JPEG on its own still shows."),
        ("Both files", "While they are paired, tags, stars, flags and deleting apply to both files. In the Photo Viewer, the J / RAW switch by the name shows one file or the other. PicCraft always asks before it deletes a pair."),
        ("Changed your mind?", "Right-click the folder and choose Stop Including RAW. The RAW files leave PicCraft but stay on your drive, and their tags and stars are kept."),
    ],
);

pub(super) const REVIEW_RAW: Intro = (
    "RAW files take up a lot of space, and you may not need one for every photo. This window shows each RAW beside its JPEG, so you can decide which RAWs to delete.",
    &[
        ("Open it", "Right-click a folder and choose Review RAW/JPEG Pairs. It is greyed out until the folder has pairs in PicCraft, so choose Scan for RAW first."),
        ("Look", "The JPEG is on the left. On the right is the RAW, developed without the camera's processing, so it often looks flatter or darker. Scroll to zoom in on both, and drag to look around."),
        ("Mark", "Press X, or click Mark for Delete, to mark the RAW and go to the next pair. Press Left or Right to change pairs without marking. Press X on a marked RAW to remove its mark."),
        ("Delete", "Click Delete Marked RAWs when you are ready. PicCraft asks first, then moves them to the Trash or Recycle Bin. The space is free once you empty it. Delete RAW removes just the one you are looking at."),
        ("The JPEG stays", "Only RAWs can be deleted in this window, and PicCraft checks that the JPEG is still there before it deletes one."),
        ("Not the Reject flag", "These marks have nothing to do with rejected photos. They belong to this window and are forgotten when you close it. PicCraft asks first if any are left."),
    ],
);

pub(super) const COLORS: Intro = (
    "Photos taken under lamps, in the shade or through a window often look too yellow or too blue. If something in the photo should be white or gray, you can put all the colors right by clicking it.",
    &[
        ("When to use it", "When the whole photo looks too yellow, blue, green or pink. It can't fix a photo lit by two different lights, such as a lamp on one side and a window on the other, because each side needs a different correction."),
        ("Where it is", "Open the photo in the Photo Viewer and click Edit, or press E. Open the Color section, then click Pick a Neutral Gray or White. PicCraft now waits for you to click in the photo."),
        ("What to click", "Something that is really white or gray: a shirt, a sheet of paper, pavement, a wall, or a gray card if you had one with you. PicCraft sets Temperature and Tint so that the spot has no color, and the rest of the photo follows."),
        ("What to avoid", "Anything with a color of its own. If you click something blue, the photo turns orange. Avoid spots so bright or so dark that they have no detail, such as a lamp or a deep shadow. PicCraft tells you when it can't use one."),
        ("Not right yet?", "Click the button again and try another spot. Each click starts again from the original colors, so mistakes don't add up. You can also move Temperature and Tint yourself, for example to keep some of the warmth of a sunset."),
        ("Saving", "Nothing changes until you click Save, and your original is kept, so you can always go back to it. RAW files are never changed."),
    ],
);
