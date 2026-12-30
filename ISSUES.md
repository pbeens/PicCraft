# PicCraft Issues

From Beta 13 on, every bug fix and improvement has its own [GitHub issue](https://github.com/pbeens/PicCraft/issues). This file holds the wording of issues that haven't been posted yet.

## How it works

1. **Draft, before any code.** When a fix or improvement is asked for or found, the agent first writes its issue below and gives the owner the wording, and only then starts building. One issue for each change. The owner can post it while the work goes on.
2. **Post.** The owner posts it. `python3 scripts/open_issues.py` lists the drafts, and `python3 scripts/open_issues.py 2 5` or `--all` opens them on GitHub with everything filled in. Or copy the title and text by hand.
3. **Number.** The issue's number goes after the task in [tasks.md](tasks.md) or [app/tasks.md](app/tasks.md), and after its line in [CHANGELOG.md](CHANGELOG.md), such as `(#12)`. The draft is then removed from here.
4. **Close.** The commit message says `Fixes #12`. GitHub closes the issue when that commit reaches `main`, which is when the beta is released. For an issue that was posted before it was built, the agent also writes a short comment that says what changed.

**Writing one:** say what a person using PicCraft sees, then what should happen. No personal names, folders, albums or photos, because issues are public. Use the label `bug`, `enhancement` or `documentation`. Small library updates can share one issue.

## Drafts

Issues 5 to 20 were posted on 2026-12-29.

### Show HEIC photos from iPhones

Label: enhancement

```markdown
**What happens**

iPhones save photos as HEIC files. PicCraft doesn't show them, so they are missing from the library.

**What should happen**

- HEIC photos appear with your other photos, with thumbnails, the right way up.
- They open at full size, and can be tagged, rated, captioned and edited like any other photo. Exports are JPEGs, which every program can open.
- PicCraft never changes the HEIC file.

**How**

With the shared ArtCraft library `craft-heif`. In a trial it opened all 103 HEIC photos it was given, and the pictures it was compared with closely matched the ones macOS makes.
```

### Show colors correctly in photos that carry a color profile

Label: enhancement

```markdown
**What happens**

Newer iPhones and some cameras save photos in a wider range of colors, and say so in a color profile inside the file. PicCraft doesn't use the profile, so those photos look slightly duller than in other programs.

**What should happen**

Photos with a color profile look the same in PicCraft as in other photo programs, in thumbnails and at full size. Files on disk stay as they are.

**How**

With the shared ArtCraft library `craft-cms`, which is already part of PicCraft's RAW support.
```

## Layout of a draft

The script needs this layout:

    ### The issue's title

    Label: bug

    ```markdown
    The issue's text
    ```
