# PicCraft Issues

From Beta 13 on, every bug fix and improvement has its own [GitHub issue](https://github.com/pbeens/PicCraft/issues). This file holds the wording of issues that haven't been posted yet.

## How it works

1. **Draft, before any code.** When a fix or improvement is asked for or found, the agent first writes its issue below and gives the owner the wording, and only then starts building. One issue for each change. The owner can post it while the work goes on.
2. **Post.** The owner posts it. `python3 scripts/open_issues.py` lists the drafts, and `python3 scripts/open_issues.py 2 5` or `--all` opens them on GitHub with everything filled in. Or copy the title and text by hand.
3. **Number.** The issue's number goes after the task in [tasks.md](tasks.md) or [app/tasks.md](app/tasks.md), and after its line in [CHANGELOG.md](CHANGELOG.md), such as `(#12)`. The draft is then removed from here.
4. **Close.** The commit message says `Fixes #12`. GitHub closes the issue when that commit reaches `main`, which is when the beta is released. For an issue that was posted before it was built, the agent also writes a short comment that says what changed.

**Writing one:** say what a person using PicCraft sees, then what should happen. No personal names, folders, albums or photos, because issues are public. Use the label `bug`, `enhancement` or `documentation`. Small library updates can share one issue.

## Drafts

Issues 5 to 22 were posted on 2026-12-29, 23 to 27 on 2026-12-30, 28 to 35 on 2026-12-31, and 36 on 2027-01-01.

### The About window is too tall for most screens

Label: bug

```markdown
**Help → About PicCraft** has a long list of features and doesn't scroll. In a window less than about 1,150 points high, which is most laptops, its title and **Done** are above the top edge, and **Licences** is below the bottom edge.

**Expected:** the whole window fits, with **Done** and **Licences** always in sight. The list of features scrolls when there isn't room for all of it.
```

## Layout of a draft

The script needs this layout:

    ### The issue's title

    Label: bug

    ```markdown
    The issue's text
    ```
