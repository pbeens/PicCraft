# PicCraft website

The source for PicCraft's one-page public site, built with [Quarto](https://quarto.org/) and styled to the root [`DESIGN.md`](../DESIGN.md).

Edit the files here, never the ones in `docs/`. That folder is replaced every time the site is rendered.

## Build

From this folder:

```bash
quarto preview   # live preview while editing
quarto render    # build the site and update ../docs
```

`quarto render` builds into `_site/` (ignored by Git), then `publish-to-docs.ts` copies the result to `docs/`.

## Files

| File | Purpose |
| --- | --- |
| `index.qmd` | All the page's text |
| `_variables.yml` | Version, beta name and release date, used throughout the page and in the download links |
| `_quarto.yml` | Site settings, navigation and footer |
| `light.scss`, `dark.scss`, `styles.css` | Theme colours and layout |
| `assets/` | Screenshots, icon, scripts (theme toggle and screenshot pop-up) and the Space Grotesk font (SIL Open Font License) |

## For each release

1. Update `_variables.yml`.
2. In `index.qmd`, update **New in...**, the file sizes, the features and limitations, and **What's planned**. Keep them in line with the root `README.md` and `CHANGELOG.md`.
3. Replace any screenshots that are out of date. Use only the Sample Gallery, and check that no personal folders, albums or file paths are showing. (`--screenshot` runs still list your real albums.)
4. Run `quarto render`, and publish only after the GitHub Release is live, because the download buttons point to it.

## Hosting

The site is meant for GitHub Pages: in the repository's **Settings → Pages**, choose **Deploy from a branch**, then `main` and `/docs`. `site-url` in `_quarto.yml` is set to `https://peter.beens.ca/PicCraft/`, where `pbeens.github.io` redirects.
