# PicCraft website

The source for PicCraft's public site, built with [Quarto](https://quarto.org/) and styled to the root [`DESIGN.md`](../DESIGN.md).

Edit the files here, never the ones in `docs/`. That folder is replaced every time the site is rendered.

## Build

From this folder:

```bash
quarto preview   # live preview while editing
quarto render    # build the site and update ../docs
```

`quarto render` builds into `_site/` (ignored by Git), then `publish-to-docs.ts` gives the search results their page names and copies the result to `docs/`. (In `quarto preview`, search results are all headed "PicCraft".)

## Files

| File | Purpose |
| --- | --- |
| `index.qmd` | The home page's text |
| `tutorials/` | The Tutorials front page and a page for each tutorial. They and `assets/tutorials/` are made by the app: in `app/`, run `cargo test --release export_tutorials_for_the_website -- --ignored` (needs ffmpeg). To redo only some of the videos, set `PICCRAFT_TUTORIALS` to their page names, such as `add-raw-files,review-raw-pairs`, or to `none` to update just the pages. Run it whenever a tutorial changes, and don't edit the pages by hand |
| `install.qmd` | The Install page: installing, updating and removing on Windows and Mac. Check it when an installer, a warning or the update window changes |
| `install-linux.qmd` | Building and installing PicCraft on Linux from source, linked from the Install and home pages, not the menu. Check it when the app's libraries or minimum Rust version change |
| `libraries.qmd` | The libraries PicCraft uses, in plain words, linked from the footer. Update it when a library in `app/Cargo.toml` is added, removed or starts doing something new |
| `picasa.qmd` | PicCraft vs Picasa 3.9: scores, legend, feature tables and extras. Keep it in line with the root `PICASA_PARITY.md` |
| `revisions/index.qmd` | The Revisions page: every release, newest first, with a short summary |
| `revisions/beta-N.qmd` | One page per release: the full changes, with screenshots |
| `features/index.qmd` | The Features page: every main feature, in five groups. A feature gets a link once it has its own page |
| `features/<feature>.qmd` | One page per main feature: how to use it, pictures, and anything worth knowing |
| `assets/images/features/` | Pictures for those pages. `cards/` has the Features page's small ones: 640 x 400, cropped from clean captures |
| `assets/images/revisions/` | The finished screenshots for those pages, copied from the release folder's `screenshots/` |
| `_variables.yml` | Version, beta name and release date, used on the home page and in the download links |
| `_quarto.yml` | Site settings, navigation and footer |
| `light.scss`, `dark.scss`, `styles.css` | Theme colours and layout |
| `assets/` | Screenshots, icon, scripts (theme toggle and screenshot pop-up) and the Space Grotesk font (SIL Open Font License) |

## For each release

1. Update `_variables.yml`.
2. Write the release's revision pages, which are a required part of every release:
   - Add the release at the top of `revisions/index.qmd`: version, date, the main additions and fixes in a few short lines, and a link to its page.
   - Create `revisions/beta-N.qmd` with all the changes, using `beta-6.qmd` as the model. Show every significant change that a picture can explain.
   - Make those pictures with `scripts/annotate_screenshot.py` from the clean captures in the release folder's `screenshots/`, and copy the finished `.webp` files to `assets/images/revisions/beta-N/`. Give each one a caption and `fig-alt` text. Pages show them 720 pixels wide and enlarge them on a click, so crop each one (`"crop"` in its `.json` file) close enough that its callouts are readable at that size.
   - Write for people who use PicCraft, not developers, and keep the claims in line with the release notes.
3. Update the Features pages. They describe what PicCraft does now, while the revisions pages describe what changed. Change the page of any feature that works differently, and add new main features to `features/index.qmd`. Use `features/rename.qmd` as the model, and fold small features into the page they belong to.
4. In `index.qmd`, update **New in...**, the file sizes, the features and limitations, and **What's planned**. Keep them in line with the root `README.md` and `CHANGELOG.md`. If a Picasa-comparable feature shipped, update `picasa.qmd` to match `PICASA_PARITY.md`.
5. Replace any screenshots that are out of date. Use only the Sample Gallery, and check that no personal folders, albums or file paths are showing. (`--screenshot` runs still list your real albums.) To retake the general pictures (library, tagging, viewer, search, menus) without any of your own data, run `scripts/take_website_screenshots.sh <folder>` on a Mac. It uses a throwaway home folder with the Sample Gallery and made-up albums.
6. Run `quarto render`. The site is live and is served from `docs/` on `main`, so pushing `main` publishes it. The download buttons need the GitHub Release: push `main` only when both installers are ready, then publish the release straight away.

## Hosting

The site is live on GitHub Pages, deployed from `main` and `/docs` (the repository's **Settings → Pages**). `site-url` in `_quarto.yml` is set to `https://piccraft.dev/`, and `website/CNAME` is copied to `docs/CNAME` on every render.
