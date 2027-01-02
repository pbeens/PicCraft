# Security Policy

## Supported versions

PicCraft is in beta. Security fixes go into the next release, so only the [latest release](https://github.com/pbeens/PicCraft/releases) is supported.

## Report a security problem

Please don't describe it in a public issue, where others could use it before it is fixed.

Use [**Report a vulnerability**](https://github.com/pbeens/PicCraft/security/advisories/new) under the repository's **Security** tab. Only the maintainer sees your report. Please include:

- the PicCraft version and your operating system
- what happens, and the steps to repeat it
- a file that causes it, if there is one and you can share it

PicCraft is maintained by one person, so a reply can take a few days. Once the problem is fixed, the release notes will mention it, and credit you if you like.

For ordinary bugs, use [Issues](https://github.com/pbeens/PicCraft/issues).

## What PicCraft sends over the internet

**PicCraft has no telemetry, no accounts and no ads.** It never sends your photos, file names, tags or usage anywhere. Its logs stay on your computer.

It makes only two kinds of connection itself, both over HTTPS. As with any website, the server sees your IP address.

| | Check for updates | Map in the Inspector |
|---|---|---|
| **When** | Once each time PicCraft starts, and when you choose **Help → Check for Updates...** | Only after you click **Show the Map**, and then while a map is on screen. Off until then. |
| **Where** | `api.github.com` | `tile.openstreetmap.org` |
| **What is sent** | A request for the public list of PicCraft releases, and your PicCraft version | Which squares of the map to show, and your PicCraft version. This tells OpenStreetMap roughly where the photo was taken. |
| **What comes back** | Version numbers and web links. PicCraft compares them on your computer. | Pictures of the map, kept on your computer so they aren't asked for again each time |
| **Turn it off** | Untick **Help → Check for updates when PicCraft starts** | Untick **Tools → Show GPS Locations On → Map in the Inspector** |

PicCraft never downloads or installs an update by itself. If there is a newer version, it shows a link to the release page.

Some buttons and links open a page in your web browser, and only when you click them. If you open a photo's location on OpenStreetMap or Google Maps, the exact position is part of that link.

## On your computer

- Only one PicCraft runs at a time. To pass a photo to the one that is already running, it listens on a local port that other computers can't reach. Each request needs a random key.
- If Adobe's DNG Converter is installed, PicCraft runs it to convert Nikon High Efficiency files to DNG on your computer. It is Adobe's program, so Adobe's own terms apply to it.
- Download installers only from the [Releases page](https://github.com/pbeens/PicCraft/releases), which lists a SHA-256 checksum for each. The Mac version is signed and notarized by Apple. The Windows installer isn't signed yet, so Windows may show a warning.

Last reviewed for Beta 14.
