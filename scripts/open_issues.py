#!/usr/bin/env python3
"""
Opens the drafts in ISSUES.md as new GitHub issues, with the title, text and label filled in.

Nothing is posted until you press the button on GitHub. Sign in to GitHub first.

  python scripts/open_issues.py          list the drafts
  python scripts/open_issues.py 2 5      open drafts 2 and 5 in the browser
  python scripts/open_issues.py --all    open every draft

Needs Python 3.9 or later and no extra packages.
"""

import argparse
import re
import webbrowser
from pathlib import Path
from urllib.parse import urlencode

DRAFTS = Path(__file__).resolve().parent.parent / "ISSUES.md"
NEW_ISSUE = "https://github.com/pbeens/PicCraft/issues/new?"
DRAFT = re.compile(r"^### (?P<title>[^\n]+)\n+Label: (?P<label>[^\n]+)\n+```markdown\n(?P<body>.*?)\n```$", re.M | re.S)


def read_drafts(text):
    """
    Returns the title, label and body of every draft. Fails if a draft isn't laid out as expected,
    so that none is skipped silently.
    """
    drafts = [match.groupdict() for match in DRAFT.finditer(text)]
    headings = len(re.findall(r"^### ", text, re.M))
    if len(drafts) != headings:
        raise SystemExit(f"ISSUES.md has {headings} drafts, but only {len(drafts)} could be read. Check their layout.")
    return drafts


def address(draft):
    """
    Returns the GitHub page with this draft filled in.
    """
    return NEW_ISSUE + urlencode({"title": draft["title"], "labels": draft["label"], "body": draft["body"]})


def main():
    """
    Lists or opens the drafts.
    """
    parser = argparse.ArgumentParser(description="Open the drafts in ISSUES.md as new GitHub issues")
    parser.add_argument("numbers", nargs="*", type=int, help="which drafts to open, as numbered in the list")
    parser.add_argument("--all", action="store_true", help="open every draft")
    options = parser.parse_args()
    drafts = read_drafts(DRAFTS.read_text(encoding="utf-8"))
    wanted = range(1, len(drafts) + 1) if options.all else options.numbers
    if any(not 1 <= number <= len(drafts) for number in wanted):
        parser.error(f"choose from 1 to {len(drafts)}")
    if not wanted:
        for number, draft in enumerate(drafts, 1):
            print(f"{number:2}  [{draft['label']}] {draft['title']}")
    for number in wanted:
        webbrowser.open_new_tab(address(drafts[number - 1]))


if __name__ == "__main__":
    main()
