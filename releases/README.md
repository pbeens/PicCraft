# PicCraft release materials

This folder contains shareable material for PicCraft preview and beta releases. It is separate from source code and from `app/tasks.md`, which tracks application implementation work.

Each release should have its own Markdown file, copied from [`RELEASE_TEMPLATE.md`](RELEASE_TEMPLATE.md). Keep the release page self-contained so it can be adapted for a GitHub Release, tester message, or email.

Installer binaries (`.exe`, `.msi`, `.dmg`, `.pkg`, `.zip`, and similar) are built into the release folder but are ignored by Git. Upload them manually to the GitHub Release. Release notes, `.iss` installer definitions, and `.sha256` checksum files remain tracked.

Each release's `screenshots/` folder holds three files per picture: the clean capture (`<feature>-raw.webp`, saved losslessly), the annotations (`<feature>.json`) and the finished picture (`<feature>.webp`). To redraw one, edit the `.json` file and run `python scripts/annotate_screenshot.py <feature>.json`.

## Windows distribution policy

PicCraft will be distributed as a setup installer, not as a portable application. The initial installer should use a per-user default location:

```text
%LocalAppData%\Programs\PicCraft
```

This avoids requiring administrator approval and keeps the application separate from the user's photos and PicCraft library data. The installer should allow the user to choose another location. A future machine-wide installation under `C:\Program Files\PicCraft` can be added if needed, but that mode normally requires administrator approval.

The installer must not place the thumbnail cache, library index, or user-created metadata beside the executable. Those belong in the documented per-user application-data locations.

## macOS distribution policy

PicCraft is distributed on macOS as a universal (Apple Silicon + Intel) `PicCraft.app` inside a drag-to-Applications disk image named `PicCraft-<version>-macos.dmg`, with a matching `.sha256` file. Build it with:

```bash
scripts/package-macos.sh
```

The script builds both architectures, merges them with `lipo`, generates the `.icns` icon from `app/assets/icons/piccraft-icon.png`, writes `Info.plist`, signs the app, and creates the DMG in the release folder. Without an Apple Developer ID the app is ad-hoc signed and not notarized, so release notes must include the first-launch "Open Anyway" instructions. To produce a Developer ID signed build, set `SIGN_IDENTITY` to the identity name before running the script; notarization (`xcrun notarytool submit … --wait`, then `xcrun stapler staple`) is a separate manual step not yet automated.

Application data stays outside the app bundle (`~/Library/Application Support/com.PicCraft.PicCraft` and `~/Library/Caches/com.PicCraft.PicCraft`), so deleting the app never removes user data or photos.

## Release checklist

- [ ] Confirm the version and release channel.
- [ ] Update the About box (**Help → About PicCraft**): its feature list and the note about what PicCraft changes.
- [ ] Build and test the Windows setup installer and the macOS DMG (`scripts/package-macos.sh`).
- [ ] Record the exact installer/DMG filenames (checksums are optional; GitHub shows one for each uploaded file).
- [ ] Add the GitHub Release/download URL.
- [ ] Summarize improvements and known limitations.
- [ ] List focused tester scenarios and what feedback to report.
- [ ] Finish the annotated screenshots in `releases/<version>/screenshots/` for every significant change that a picture can show.
- [ ] Add the release to the website's Revisions page and write its own page, with those screenshots (see [`website/README.md`](../website/README.md)). Link to that page from the GitHub Release description.
- [ ] Update the website's Features pages for anything that was added or works differently.
- [ ] Prepare the tester email using the release page's reusable copy.
- [ ] Keep original photos and normal backups clearly protected in the instructions.
