# PicCraft Project Tasks

This is the PicCraft-level roadmap. The separate `app/tasks.md` file is retained for Craft Anything implementation tracking inside the application area.

## AlbumCraft comparative review — 2026-12-10

Reviewed [kbarni/AlbumCraft](https://github.com/kbarni/AlbumCraft/tree/main) source at commit `6c868fe` (MIT OR Apache-2.0). AlbumCraft is a useful reference implementation, not a drop-in dependency: it uses a newer `egui/eframe` stack, Rust edition 2024, a larger workspace, and integrations PicCraft does not yet need.

### Highest-value ideas to adapt

- [ ] **Warm-start catalogue cache:** study `crates/albumcraft-core/src/catalogue.rs` for restoring folders and unchanged file metadata immediately, then rescanning in the background. Compare it with PicCraft's existing `library-index.json` before adding another index.
- [ ] **Structured metadata service:** study AlbumCraft's `filemeta`, `exifinfo`, `xmp`, `xmp_sync`, `geo`, and `taken` modules for Date Taken, GPS, camera/lens data, ICC discovery, and robust XMP sidecars. Preserve PicCraft's read-only embedded-metadata policy until explicit export/sync is approved.
- [ ] **Pure non-destructive edit engine:** use the `albumcraft-edit` crate boundary as a model for edit recipes that are independent of UI, filesystem, and platform code, and can drive both previews and exports.
- [ ] **Shared UI/automation command boundary:** study `commands.rs`, `mcp.rs`, and authenticated localhost `control.rs` when PicCraft's opt-in AI-friendly mode becomes actionable. UI and automation should call the same domain services, with confirmation for destructive actions.
- [ ] **Bounded background jobs:** apply the progress, cancellation, and crash-safe persistence patterns used for AlbumCraft export, analysis, and editing to future PicCraft jobs.

### Roadmap candidates, not immediate imports

- [ ] **P1:** captions, ratings, picked/rejected flags, date-range filters, and virtual albums.
- [ ] **P2:** Date Taken timeline, GPS/location view, metadata-carrying export, slideshow, contact sheets/collages, and video thumbnails/playback.
- [ ] **Later:** non-destructive presets/effects, OCR/tag proposals, face analysis, and smart search. Keep models optional and outside the core browsing path.
- [ ] **Separate provider:** Immich synchronization is compelling but should wait until local albums, metadata, edits, and conflict-safe job persistence are stable.

### Compatibility decisions

- [x] Do not copy AlbumCraft source as part of this review. Evaluate shared `craft-libs` crates through PicCraft's existing `app/CRAFT_LIBS_AUDIT.md`; AlbumCraft itself already consumes several of those libraries.
- [x] Keep PicCraft's UI and versioned-JSON storage boundaries. No `egui` migration or cache replacement follows from this review alone.
- [ ] Compare AlbumCraft catalogue invalidation rules with `app/src/model.rs`, `scanner.rs`, `disk_cache.rs`, and `embedded_keywords.rs`; decide whether a catalogue layer reduces startup work without duplicating `library-index.json`.

## Immediate next step

- [ ] Finish the catalogue/metadata comparison and turn only the smallest justified improvement into an implementation task in `app/tasks.md`.
