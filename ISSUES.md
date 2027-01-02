# PicCraft Issues

From Beta 13 on, every bug fix and improvement has its own [GitHub issue](https://github.com/pbeens/PicCraft/issues). This file holds the wording of issues that haven't been posted yet.

## How it works

1. **Draft, before any code.** When a fix or improvement is asked for or found, the agent first writes its issue below and gives the owner the wording, and only then starts building. One issue for each change. The owner can post it while the work goes on.
2. **Post.** The owner posts it. `python3 scripts/open_issues.py` lists the drafts, and `python3 scripts/open_issues.py 2 5` or `--all` opens them on GitHub with everything filled in. Or copy the title and text by hand.
3. **Number.** The issue's number goes after the task in [tasks.md](tasks.md) or [app/tasks.md](app/tasks.md), and after its line in [CHANGELOG.md](CHANGELOG.md), such as `(#12)`. The draft is then removed from here.
4. **Close.** The commit message says `Fixes #12`. GitHub closes the issue when that commit reaches `main`, which is when the beta is released. For an issue that was posted before it was built, the agent also writes a short comment that says what changed.

**Writing one:** say what a person using PicCraft sees, then what should happen. No personal names, folders, albums or photos, because issues are public. Use the label `bug`, `enhancement` or `documentation`. Small library updates can share one issue.

## Drafts

Issues 5 to 22 were posted on 2026-12-29, 23 to 27 on 2026-12-30, 28 to 35 on 2026-12-31, 36 to 45 on 2027-01-01, and 46 to 50 on 2027-01-02.

### Find photos by camera, lens and exposure settings

Label: enhancement

```markdown
PicCraft already saves the camera, lens, ISO and other settings of the photos it reads, and shows them in the Inspector. But there is no way to find photos by them.

**Expected:**

- A **Camera & Lens** button beside **Dates** opens a filter. It lists the cameras and lenses in the library, each with its number of photos.
- The most used are at the top, and a box narrows down a long list. More than one camera or lens can be chosen.
- ISO, aperture, shutter speed and focal length each have a range, such as ISO 3200 to 12800.
- The same can be typed in the search box, such as `camera:"Z f"`, `lens:40mm`, `iso:6400` or `iso:3200-12800`.
- Both combine with other searches and filters, such as `type:raw rating:4`. The typed form also works in smart albums.
- The filter says how many photos it can't judge, because they have no camera details or haven't been read yet.
- The filter can be removed by itself, like the others, with its own button above the thumbnails.
- It is explained in the search options, in **Help → Search Shortcuts...** and on the website.
```

## Layout of a draft

The script needs this layout:

    ### The issue's title

    Label: bug

    ```markdown
    The issue's text
    ```
