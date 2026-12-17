# PicCraft [version] — [release channel]

**Release date:** [YYYY-MM-DD]  
**Platforms:** Windows [architecture] and/or macOS [versions, architectures]  
**Status:** [alpha / beta / preview]

## Download

- **Windows setup installer:** [download URL]
- **Installer filename:** `[filename].exe`
- **macOS disk image:** [download URL]
- **Disk image filename:** `PicCraft-[version]-macos.dmg`
- **macOS signing:** Developer ID + notarized (since beta 7). Check the DMG with `spctl --assess --type open --context context:primary-signature -v` before uploading. Only if a build is ad-hoc signed, say so and include the "Open Anyway" first-launch steps.

This release uses a setup installer rather than a portable build. The default per-user installation location is:

```text
%LocalAppData%\Programs\PicCraft
```

The installer should not modify the original photo files. PicCraft's cache, indexes, and managed metadata are stored separately in the user's application-data locations.

## What changed

[See what's new, with pictures](https://peter.beens.ca/PicCraft/revisions/beta-[N].html)

New to PicCraft? The [PicCraft website](https://peter.beens.ca/PicCraft/) has [screenshots](https://peter.beens.ca/PicCraft/#screenshots), a [tour of the features](https://peter.beens.ca/PicCraft/features/) and [install help with pictures](https://peter.beens.ca/PicCraft/install.html).

- [Improvement or feature]
- [Bug fix or performance improvement]
- [Documentation or diagnostics change]

## What to test

Please focus on these scenarios:

- [Scenario]
- [Scenario]
- [Scenario]

When reporting a problem, include the steps to reproduce it, what you expected, what happened, and the approximate library size. Screenshots and diagnostic output are especially useful for performance issues.

## Known limitations

- [Known limitation]
- [Known limitation]

This is preview software. Keep the original photo library and normal backups. Do not treat the PicCraft cache as a backup.

## Tester email draft

Subject: PicCraft [version] is ready for testing

Hi [name],

I have a new PicCraft [alpha/beta/preview] build ready for testing:

[download URL]

This release focuses on:

- [improvement]
- [improvement]

Please try these workflows:

- [test scenario]
- [test scenario]

PicCraft is still preview software, so please keep your original photos and backups. If you find a problem, send me the steps you took, what you expected, what happened, and any screenshots or diagnostic information.

Thanks,
[sender]
