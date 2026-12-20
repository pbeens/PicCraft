# PicCraft — Extracted Mechanics & Design Reference (`MECHANICS.md`)

This sheet documents the verified constants, formulas, and rules extracted directly from `C:\Program Files (x86)\Google\Picasa3\Picasa3.exe` (x86 PE, ImageBase `0x00400000`) via PE string cross-referencing and x86 disassembly (`dumpbin /DISASM`), alongside Picasa 3's shipped UI/config files (`runtime/constants.ui`, `runtime/filters.txt`, `runtime/options.fen`, `runtime/properties.xml`).

> **Tooling note**: The `craft-anything` MCP server (`core_target_open`, `native_strings_find`, `native_function_pseudocode`) was not attached in this session; all function addresses and formulas below were obtained by directly disassembling `Picasa3.exe` locally with MSVC `dumpbin`. Values not found in the inspected code are explicitly marked **estimated**.

---

## 1. Folder Tree & Sidebar

| Constant / Rule | Value | Source (Function / File) |
|---|---|---|
| Row height (`alist_height`) | `22` px (compiled fallback `0x16 = 22`) | Function `0x00762540` (`0x007625CD: push 16h`), `runtime/constants.ui:5` |
| Tree indentation (`alist_indent`) | `17` px (`constants.ui`; compiled fallback `0x10 = 16`) | Function `0x00763201` (`0x007632AD: push 10h`), `runtime/constants.ui:8` |
| Windows font size (`alist_fontsize_win`) | `14` px | `runtime/constants.ui:7` |
| Sidebar background (`alist_bgcolor`) | `#F3F3F3` | `runtime/constants.ui:9` |
| Hover highlight (`alist_hicolor_win`) | `#83A7BD` | `runtime/constants.ui:11` |
| Soft hover background (`alist_hicolor2_win`) | `#E5E2DA` | `runtime/constants.ui:12` |
| Selected row background (`alist_selcolor_win`) | `#25648B` | `runtime/constants.ui:13` |
| Category header background (`alist_catcolor`) | `#EDEAE4` | `runtime/constants.ui:20` |
| Divider / dot color (`alist_dotcolor`) | `#BEBEBE` | `runtime/constants.ui:22` |
| Supported folder view modes | `Tree View`, `Flat Folder View`, `Simplified Tree View` | String table `0x00c8cd50`–`0x00c8cee9` (`ID_VIEW_ALL`, `ID_VIEW_FOLDERS`, `ID_VIEW_WATCHED`) |
| Sidebar default width | `250` px | **estimated** |

---

## 2. Library Thumbnail Grid & Scale Slider

| Constant / Formula | Value | Source (Function / File) |
|---|---|---|
| Outer gutter (`alayout_gutter`) | `24` px | Function `0x0072EA30` (`0x00CADA74`), `runtime/constants.ui:48` |
| Horizontal thumbnail gutter (`alayout_thumbGutterX`) | `12` px | Function `0x0072EA30` (`0x00CADA84`), `runtime/constants.ui:49` |
| Vertical thumbnail gutter (`alayout_thumbGutterY`) | `22` px | Function `0x0072EA30` (`0x00CADA9C`), `runtime/constants.ui:50` |
| Folder header bar fill (`alabel_fldrcol`) | `#E2E2E2` | `runtime/constants.ui:29` |
| Folder title size & color | `20` px, `#634B45` | `runtime/constants.ui:52-53` |
| Selected thumbnail outer border (`thumbsel_color1`) | `#009EFF` | Function `0x007224F0` (`0x00CAD7AC`), `runtime/constants.ui:62` |
| Selected thumbnail inner border (`thumbsel_color2`) | `#FFFFFF` | Function `0x007224F0`, `runtime/constants.ui:63` |
| Thumbnail slider forward curve (`s` in `[0.0, 1.0]`) | `thumb_scale = floor(2^(2*s) * 256)` (`256`..`1024`, 4:1 ratio) | Function `0x005D1E20` (`0x005D1E3F`–`0x005D1E68`, `pow(2.0, 2*s) * 256.0`) |
| Thumbnail slider inverse curve | `s = ln(thumb_scale / 256.0) / (2.0 * ln(2.0))` | Function `0x005D1CD0` (`0x005D1D62`–`0x005D1DB3`, `0x00CF3D40 = 1/256`) |
| Small-thumbnail half-scale rule | `small_scale = thumb_scale >> 1` | Function `0x005D1E20` (`0x005D1EFA: shr eax, 1`) and `0x007681C0` (`0x007681EF`) |
| Preference key | `Preferences / Thumbscale` | Function `0x00576490` (`0x005764A1`) and `0x00576570` (`0x005765FE`) |
| Base thumbnail pixel width at `s = 0.0` | `72` px (giving `72`..`288` px over 4:1 range) | **estimated** |

---

## 3. Photo Viewer Zoom & Properties

| Constant / Formula | Value | Source (Function / File) |
|---|---|---|
| Zoom slider domain (`[view + 0x3A0]`) | `s` in `[0.0, 1.0]` | Functions `0x005D2020`, `0x005D1520`, `0x005C5ED0` |
| Zoom slider UI states | `s == 0.0` -> `Fit` (`editpanel/fit`); `s == 0.5` -> `1:1` (`editpanel/1to1`); else `editpanel/inbetweenzoom` | Function `0x005D1C70` (`0x005D1C70`–`0x005D1CBF`, `0x00C7DAFC = 0.5f`) |
| Zoom curve for `0.0 < s < 0.5` | `scale_rel_to_fit = 1.0 + (inv_fit - 1.0) * (2^(2*s) - 1.0)` | Function `0x00A601BC` (`0x00A601CF`–`0x00A601F9`) |
| Zoom curve for `0.5 <= s <= 1.0` | `zoom = 2^((s - 0.5) * 4.0)` (`1.0x` at `0.5` up to **`4.0x` / `400%`** at `1.0`) | Function `0x00A601BC` (`0x00A601FB`–`0x00A60225`, `0x00C72150 = 0.5`, `0x00CF3D30 = 4.0`) |
| Zoom percentage readout | `sprintf("Zoomed to %3.0f%%", zoom * 100.0)` | Function `0x00A615C0` (`0x00A61605`–`0x00A61647`, `0x00CF3A08 = 100.0`) |
| Zoom overlay fade duration | `0.3` s | Function `0x005D1520` (`0x005D1681`, `0x005D16D1`, `0x00C7DCC8 = 0.3f`) |
| Properties fields | Filename, Location, File Size, Dimensions, Modified Date | `runtime/properties.xml:2-10`, `runtime/imageproperties.fen:2-13` |
| Viewer canvas background | `#303236` | **estimated** |
| Filmstrip height | `84` px | **estimated** |

---

## 4. Watch List, Folder Manager & Directory Scanner

| Constant / Rule | Value | Source (Function / File) |
|---|---|---|
| Watched folders save format | `"watchedfolders.txt"`, opened `"w"`, one path per line (`"%s\n"`) | Function `0x004F5960` (`0x004F5977`–`0x004F59DA`) |
| Watched folders load buffer | `"watchedfolders.txt"`, opened `"r"`, `512`-byte (`0x200`) line reads | Function `0x004F5A30` (`0x004F5A80`–`0x004F5B18`) |
| Scan list prefix rules | `"scanlist.txt"`: `"%s\n"` (pending), `"-%s\n"` (excluded), `"+%s\n"` (included / scan once) | Function `0x004F61C0` (`0x004F6264`, `0x004F62A4`, `0x004F62E4`) |
| Folder Manager states | `foldermgr/watch` (Scan Always), `foldermgr/scan_once` (Scan Once), `foldermgr/remove` (Remove) | Function `0x007C60D0` (`0x007C61F0`, `0x007C628C`, `0x007C6319`) |
| Filter file parser sections | `DirectoryFilters` (1), `DirectoryIncludes` (2), `FileFilters` (3), `FileIncludes` (4) | Function `0x004FBB90` (`0x004FBFF1`–`0x004FC13F`) |
| Default excluded directories | `windows`, `winnt`, `temp`, `Program Files`, `Originals` | `runtime/filters.txt:1-7`; PicCraft scans `temp`, also skips `.picasaoriginals`, and lets the user change the list (`BUILT_IN_IGNORED` in `scanner.rs`) (loaded by `0x004E4FC6` / `0x004FBB90`) |
| Supported raster image formats | `jpg`, `jpeg`, `png`, `bmp`, `gif`, `webp`, `tif`, `tiff`, `tga` | `runtime/options.fen:85-95` |
| Snagit captures (view only, not from Picasa) | `snagx`: only the annotated `thumbnail.png` inside is read | `app/src/snagit.rs` |
| Filesystem watch debounce | `500` ms | **estimated** |
