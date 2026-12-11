# PicCraft release materials

This folder contains shareable material for PicCraft preview and beta releases. It is separate from source code and from `app/tasks.md`, which tracks application implementation work.

Each release should have its own Markdown file, copied from [`RELEASE_TEMPLATE.md`](RELEASE_TEMPLATE.md). Keep the release page self-contained so it can be adapted for a GitHub Release, tester message, or email.

## Planned Windows distribution policy

PicCraft will be distributed as a setup installer, not as a portable application. The initial installer should use a per-user default location:

```text
%LocalAppData%\Programs\PicCraft
```

This avoids requiring administrator approval and keeps the application separate from the user's photos and PicCraft library data. The installer should allow the user to choose another location. A future machine-wide installation under `C:\Program Files\PicCraft` can be added if needed, but that mode normally requires administrator approval.

The installer must not place the thumbnail cache, library index, or user-created metadata beside the executable. Those belong in the documented per-user application-data locations.

## Release checklist

- [ ] Confirm the version and release channel.
- [ ] Build and test the setup installer.
- [ ] Record the exact installer filename and SHA-256 checksum.
- [ ] Add the GitHub Release/download URL.
- [ ] Summarize improvements and known limitations.
- [ ] List focused tester scenarios and what feedback to report.
- [ ] Add screenshots or short videos when they clarify a workflow.
- [ ] Prepare the tester email using the release page's reusable copy.
- [ ] Keep original photos and normal backups clearly protected in the instructions.
