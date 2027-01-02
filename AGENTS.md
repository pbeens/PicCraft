# PicCraft Agent Guide

## Purpose

PicCraft is a cross-platform Rust photo organizer and viewer inspired by Picasa. The project is being developed incrementally with Craft Anything and other agents.

## Scope and deliverables

- Application source, tests, and Rust manifest: `app/`
- PicCraft-level roadmap and cross-project notes: `tasks.md`
- Wording for GitHub issues that aren't posted yet: `ISSUES.md`
- Craft Anything application implementation tracking: `app/tasks.md`
- Architecture and storage notes: `app/*.md`
- Website source (Quarto): `website/`; rendered site for GitHub Pages: `docs/`
- Website design standard: `DESIGN.md`
- Lasting decisions and their reasons: `DECISIONS.md`
- Security policy, with every connection PicCraft makes: `SECURITY.md`. Update it in the same change as anything that adds or changes one.
- Prompt traceability: `prompts.md`
- User-visible and architectural history: `CHANGELOG.md`
- Picasa feature comparison and percent-capability scoreboard: `PICASA_PARITY.md`

## Agent rules

- Read this file before working, then read the relevant roadmap: `tasks.md` for PicCraft-level work and `app/tasks.md` for Craft Anything application work.
- Preserve existing user changes, including uncommitted and untracked files.
- Keep this file concise and durable; do not turn it into a session log or changelog.
- Store PicCraft-level changing work and open questions in `tasks.md`; store Craft Anything application implementation work in `app/tasks.md`.
- Record every program-related user prompt in the root `prompts.md` using its reverse-chronological format. Do not record unrelated administrative or meta prompts.
- Prefer small, reviewable changes with tests or other proportional verification.
- Ask before major structural changes, dependency migrations, or changes to persistence formats.
- Keep generated build artifacts and machine-local files out of source documentation.
- The website is a Quarto site. Edit `website/` and run `quarto render` there; never edit `docs/` by hand, because each render replaces it. See `website/README.md`.

## Organization conventions

- Use `app/src/` for Rust source and `app/tests/` only if a separate integration-test directory becomes necessary.
- `.github/workflows/library-check.yml` runs `scripts/check_libraries.py` every Monday and posts news about the libraries PicCraft uses as a GitHub issue. It reads the libraries from `app/Cargo.toml` and `app/Cargo.lock`, so no list needs updating.
- Keep reusable utilities in `scripts/` only when a concrete shared utility is needed; do not create that folder speculatively.
- **Keep the website's revisions pages current; the owner considers them essential.** `website/revisions/index.qmd` lists every release, newest first, with a short summary of additions and fixes. Each release has its own page (`beta-N.qmd`) with the full changes and annotated screenshots from development. A release is not ready until both are done. See `website/README.md`.
- When a visible feature is finished, save a clean double-size screenshot of it in the release folder's `screenshots/` for the website's release page. Use only the Sample Gallery, with no personal albums, folders or paths showing. Annotate it with `scripts/annotate_screenshot.py` (arrows, callouts, boxes and zoomed-in insets); do this for every significant change that a picture can show. Beta 6's folder is the model.
- Version numbers: from Beta 10, beta N is version `0.N.0` (fixes `0.N.1`; `1.0.0` is the first finished release), set in `app/Cargo.toml`; its release folder is `releases/0.N.0-beta.N/`. Set it when the beta's branch starts. Test builds always show their build time, so set `PICCRAFT_RELEASE=1` only for releases and website screenshots. Call releases "Beta N" in public text. See `releases/README.md`.
- Put reusable agent workflows in `skills/` only when a recurring workflow justifies one.
- Keep documentation beside the project area it describes, with root-level navigation documents linking to it.
- Use versioned, portable JSON for PicCraft-generated application data, caches, indexes, albums, and per-folder metadata unless an explicit decision changes this rule.

## Documentation updates

- Read `DECISIONS.md` before changing how something important works. When the owner makes a lasting choice, add it there with its date and reason. If it replaces an older one, mark that one as replaced.
- Update `tasks.md` for PicCraft-level priorities and decisions; update `app/tasks.md` for Craft Anything implementation priorities and open questions. Both have an **Outstanding** and a **Finished** part: keep each open task in one list only, and move it to **Finished** when it is built. Tasks the owner still has to try are also listed under **To test** in `tasks.md`.
- **Every bug fix and improvement gets its own GitHub issue.** **The issue comes first:** before writing any code, write its issue in `ISSUES.md` and give the owner the wording, also when they ask for something in the middle of other work. Once it is posted, put its number, such as `(#12)`, after the task and its changelog line, and remove the draft. Commit messages say `Fixes #12`. Only the owner posts issues, unless they ask you to.
- Update `CHANGELOG.md` for user-visible behavior and durable architectural decisions.
- Update `PICASA_PARITY.md` when a Picasa-comparable feature ships or its status changes, and recalculate the headline percentages. Keep `website/picasa.qmd` in line with that file.
- Update `prompts.md` for each program-related user request.
- When adding a document or changing the project structure, update the nearest relevant index or guide in the same change.

> [!NOTE]
> This project was initialized using the agentic master prompt provided by [AgenticProjectInitializer](https://github.com/pbeens/AgenticProjectInitializer/blob/main/master-prompt.md).
