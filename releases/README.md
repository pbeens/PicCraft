# PicCraft release materials

This folder contains shareable material for PicCraft preview and beta releases. It is separate from source code and from `app/tasks.md`, which tracks application implementation work.

Each release should have its own Markdown file, copied from [`RELEASE_TEMPLATE.md`](RELEASE_TEMPLATE.md). Keep the release page self-contained so it can be adapted for a GitHub Release, tester message, or email.

Installer binaries (`.exe`, `.msi`, `.dmg`, `.pkg`, `.zip`, and similar) are built into the release folder but are ignored by Git. Upload them manually to the GitHub Release. Release notes, `.iss` installer definitions, and `.sha256` checksum files remain tracked.

Each release's `screenshots/` folder holds three files per picture: the clean capture (`<feature>-raw.webp`, saved losslessly), the annotations (`<feature>.json`) and the finished picture (`<feature>.webp`). To redraw one, edit the `.json` file and run `python scripts/annotate_screenshot.py <feature>.json`.

## Version numbers

From Beta 10 on, each beta is version `0.N.0`, where N is the beta number: Beta 10 is `0.10.0`, Beta 11 is `0.11.0`. A quick fix to a released beta goes up in the last number (`0.10.1`). Version `1.0.0` will be the first finished release. Publicly, releases are still called Beta 10, Beta 11 and so on.

Betas 1 to 9 were numbered `0.1.0-beta.1` to `0.1.0-beta.9`. That scheme never moved past 0.1.0, and macOS saw every one of them as version 0.1.0. The update check ranks `0.10.0` above `0.1.0-beta.9`.

The version is set in `app/Cargo.toml`. The installer names and Git tag follow it: `PicCraft-0.10.0-setup.exe`, `PicCraft-0.10.0-macos.dmg`, `v0.10.0`. The release folder adds the beta number, as releases are called: `releases/0.10.0-beta.10/` (a fix, `0.10.1`, goes in `releases/0.10.1-beta.10/`). In each new `.iss` file set `MyAppVersion`, `VersionInfoVersion` (`0.N.0.0`) and `OutputBaseFilename`.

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

The script builds both architectures, merges them with `lipo`, generates the `.icns` icon from `app/assets/icons/piccraft-icon.png`, writes `Info.plist`, signs the app, and creates the DMG in the release folder. If the keychain has a **Developer ID Application** certificate, the script also signs with it, has Apple notarize the DMG, staples the approval to it and checks the result. The DMG in the release folder is replaced only if all of that succeeds.

Set up each Mac once with the certificate and its private key, then save the notarization login (it asks for an app-specific password from account.apple.com):

```bash
xcrun notarytool store-credentials "notary" --apple-id "<Apple Account email>" --team-id "<Team ID>"
```

Without a certificate, or with `SIGN_IDENTITY=-`, the app is ad-hoc signed and not notarized, so release notes must include the first-launch "Open Anyway" instructions. To make a test build without touching the release folder, set `OUT_DIR` to another folder. `scripts/macos-entitlements.plist` lets the signed app ask Finder to show Get Info.

Builds show the time they were compiled beside the version number, except releases. Any build made to be tried before a release must show it, so leave `PICCRAFT_RELEASE` unset, and set the coming version in `app/Cargo.toml` when a beta's branch starts. The script treats a signed, notarized build as a release. A local test build made with `SIGN_IDENTITY=-` shows the time. For the Windows installer, set `PICCRAFT_RELEASE=1` when running `cargo build --release` (in PowerShell, `$env:PICCRAFT_RELEASE=1`).

Application data stays outside the app bundle (`~/Library/Application Support/com.PicCraft.PicCraft` and `~/Library/Caches/com.PicCraft.PicCraft`), so deleting the app never removes user data or photos.

## Third-party notices

Both installers carry PicCraft's `LICENSE`, [`THIRD-PARTY-NOTICES.txt`](../THIRD-PARTY-NOTICES.txt) (Rust crates and fonts) and `RUST-STANDARD-LIBRARY-COPYRIGHT.html` (from the toolchain doing the build). Windows installs them beside `piccraft.exe`; macOS keeps them in `PicCraft.app/Contents/Resources`.

Regenerate the notices whenever `app/Cargo.lock` changes (including a version bump of PicCraft's dependencies), then commit the result:

```bash
python3 scripts/third_party_notices.py
```

- If it reports crates with no licence text, run it again with `--fetch`, read what it downloaded into `scripts/third-party-licenses/`, and commit that too. If the project publishes no licence file, add one by hand in the same place. Folders for versions no longer used can be deleted.
- A crate or asset that brings in something new to credit (a font, image or bundled C library) may need a change to the script. It only lists the fonts that come with egui.
- Before compiling the Windows installer, run `python scripts\third_party_notices.py --check`. It fails if the notices are out of date and copies the standard library's notices to where Inno Setup looks for them. `scripts/package-macos.sh` runs it itself.
- Each new `.iss` file is copied from the previous one. Keep the three licence lines in `[Files]`, and the `Check: OpenWithAllowed` parts and `[Code]` section, which keep PicCraft off the **Open with** list for people who turned that off.

## Release checklist

- [ ] Confirm the version and release channel.
- [ ] Update the About box (**Help → About PicCraft**): its feature list and the note about what PicCraft changes.
- [ ] Regenerate the third-party notices (`python3 scripts/third_party_notices.py`) and commit any change.
- [ ] Check that the installed app has the three licence files on both platforms.
- [ ] Build and test the Windows setup installer and the macOS DMG (`scripts/package-macos.sh`).
- [ ] Record the exact installer/DMG filenames (checksums are optional; GitHub shows one for each uploaded file).
- [ ] Test by hand on Mac, Windows and Linux; list in the release notes what was not tested.
- [ ] Add the GitHub Release/download URL.
- [ ] Summarize improvements and known limitations.
- [ ] List focused tester scenarios and what feedback to report.
- [ ] Finish the annotated screenshots in the release folder's `screenshots/` for every significant change that a picture can show.
- [ ] Add the release to the website's Revisions page and write its own page, with those screenshots (see [`website/README.md`](../website/README.md)). Link to that page from the GitHub Release description.
- [ ] Update the website's Features pages for anything that was added or works differently.
- [ ] Prepare the tester email using the release page's reusable copy.
- [ ] Keep original photos and normal backups clearly protected in the instructions.
