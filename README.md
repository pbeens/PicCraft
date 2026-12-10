# PicCraft

PicCraft is a cross-platform Rust photo organizer and viewer inspired by Google Picasa and the broader ArtCraft family of open-source creative tools.

It is an independent project. PicCraft is not affiliated with, endorsed by, or associated with Google, Picasa, ArtCraft, or Craft Anything.

## Project goals

- Provide a fast, familiar desktop photo-library experience.
- Support Windows, macOS, and Linux from the architectural start.
- Use current, portable technology and versioned JSON persistence rather than legacy INI storage.
- Browse large libraries through persistent thumbnails and medium-resolution viewer previews.
- Reserve original-resolution loading for explicit inspection, editing, and export.
- Eventually provide a public project website and downloads.

## Current status

The desktop application is under active development. The current build includes folder watching, hierarchical/flat/simplified folder views, library browsing, photo viewing, persistent thumbnail and preview caching, cache prioritization for the selected folder, and cross-platform path handling.

The first development phase is being carried out with Craft Anything and its selected Antigravity agent. Development may continue with other agents or environments, including Codex, Claude Code, or Antigravity.

## Build and run

From the repository root:

```powershell
cargo run --manifest-path app/Cargo.toml
```

Run the test suite with:

```powershell
cargo test --manifest-path app/Cargo.toml
```

The application also supports a headless screenshot check:

```powershell
cargo run --manifest-path app/Cargo.toml -- --screenshot path/to/output.png
```

## Repository map

```text
AGENTS.md       Agent instructions and project conventions
DESIGN.md       Website design standard for the future public site
CHANGELOG.md    User-visible and architectural history
prompts.md      Reverse-chronological program prompt log
app/            Rust desktop application
  src/          Application source
  tasks.md      PicCraft roadmap and cross-project notes
  app/tasks.md  Craft Anything application implementation tracking
```

## Future website

The future public website will use Quarto and be hosted on GitHub Pages. It will follow the root [`DESIGN.md`](DESIGN.md) standard. Website creation and generated output are intentionally deferred until the desktop application is ready for that phase.

## License

PicCraft is licensed under the [MIT License](LICENSE). The project is independent and does not include or depend on Google or Picasa source code or branding.
