//! The first screen of each tutorial: the same points as the tips under the animation, with
//! room to explain them more fully.

pub(super) type Intro = (&'static str, &'static [(&'static str, &'static str)]);

pub(super) const WATCH: Intro = (
    "PicCraft does not import or move your photos. You tell it which folders to watch, and it shows what is in them, including their subfolders.",
    &[
        ("Add folders", "Click + Watch Folders in the toolbar, or + Add Folders under the folder list, and choose one or more folders. Your photos stay where they are."),
        ("The first time", "PicCraft reads the folder and makes small preview pictures, called thumbnails. A bar at the top shows progress, which can take a while for a large folder. You can keep working, or pause it. When it finishes, the bar counts down from 10 seconds and hides. Dismiss closes it at once."),
        ("Later updates", "When only a little has changed, the bar stays away. A small pulsing dot at the bottom shows that PicCraft is updating. A large batch of new photos brings the bar back."),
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
