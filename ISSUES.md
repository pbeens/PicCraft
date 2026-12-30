# PicCraft Issues

From Beta 13 on, every bug fix and improvement has its own [GitHub issue](https://github.com/pbeens/PicCraft/issues). This file holds the wording of issues that haven't been posted yet.

## How it works

1. **Draft.** When a task is added or built, the agent writes its issue below: one issue for each change.
2. **Post.** The owner posts it. `python3 scripts/open_issues.py` lists the drafts, and `python3 scripts/open_issues.py 2 5` or `--all` opens them on GitHub with everything filled in. Or copy the title and text by hand.
3. **Number.** The issue's number goes after the task in [tasks.md](tasks.md) or [app/tasks.md](app/tasks.md), and after its line in [CHANGELOG.md](CHANGELOG.md), such as `(#12)`. The draft is then removed from here.
4. **Close.** The commit message says `Fixes #12`. GitHub closes the issue when that commit reaches `main`, which is when the beta is released. For an issue that was posted before it was built, the agent also writes a short comment that says what changed.

**Writing one:** say what a person using PicCraft sees, then what should happen. No personal names, folders, albums or photos, because issues are public. Use the label `bug`, `enhancement` or `documentation`. Small library updates can share one issue.

## Drafts

Issues 5 to 15 were posted on 2026-12-29.

### After deleting a photo from search results, a wrong photo can appear for a moment

Label: bug

```markdown
**What happens**

In a large library, search for something and delete one of the photos found. If the computer is busy, a photo that doesn't match the search can appear among the results for a moment. No other photo is deleted.

**What should happen**

The deleted photo disappears, and the rest of the results stay as they were.

**Found in:** Beta 12 (0.12.0), by an automated test
```

## Layout of a draft

The script needs this layout:

    ### The issue's title

    Label: bug

    ```markdown
    The issue's text
    ```
