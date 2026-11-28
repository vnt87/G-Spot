# G-Spot — GPUI edition

An alternative frontend for G-Spot: a single native Rust app built on [GPUI](https://github.com/zed-industries/zed) (Zed's GPU UI framework) instead of Tauri + React. It is **not** a replacement. The Tauri app in the repository root is unchanged and remains the main version; this one lives beside it in `gpui-app/` and ships as a separate executable.

Both editions read and write the **same library and settings**, so a shelf set up in one shows up in the other. Avoid running both at once. One exception: the GPUI edition keeps its audio preferences in `state.json` under an `audio` key, which the Tauri app drops when it saves, so audio settings can reset to defaults after you use the Tauri app.

| | Tauri edition | GPUI edition |
| --- | --- | --- |
| Source | `src/`, `src-tauri/` | `gpui-app/` |
| Executable | `%LOCALAPPDATA%\G-Spot\g-spot.exe` | `%LOCALAPPDATA%\G-Spot-GPUI\g-spot-gpui.exe` |
| Desktop shortcut | your existing one | `G-Spot (GPUI)` |
| Debug data | `data/library.json`, `data/state.json`, `data/artwork/` | the same files |
| Release data | `%APPDATA%\com.dmote.launcher\` | the same folder |
| Gamepad | browser Gamepad API (WebView2) | XInput |

## What it covers

Everything the shelf does: link and launch `.exe` / `.lnk` / `steam://` games with minimize-and-restore, Steam / Epic / GOG autoscan and the `<drive>:\Games` review, cover art (Steam CDN and SteamGridDB, with a thumbnail picker), rearranging, uninstall and remove-from-shelf (including Epic recovery), the Night / Physical / Famicom themes, English and Vietnamese, background music and navigation sounds, controller-label schemes and the controller-info dialog, and the same keyboard and gamepad map.

## Differences you may notice

- **Themes.** Physical and Famicom use the same palettes and a molded bezel, with gradient highlights and shading approximating the CSS wood and plastic. They are close but not pixel-identical.
- **Side cards.** The Tauri app angles neighbouring cards with a CSS 3D transform. GPUI has no 3D or rotation transforms for elements, so the GPUI edition shrinks and dims cards the further they are from the focus to suggest depth. It is not a real angle.
- **Backdrop blur.** GPUI has no per-element blur, so each cover is blurred and slightly desaturated once on the CPU when it is first shown.
- **Source marks.** Steam, Epic, GOG and executable marks render as single-colour glyphs, tinted per source.
- **Controllers.** XInput only (Xbox-compatible pads). PlayStation and Switch pads need a wrapper such as Steam Input or DS4Windows. Button labels still follow the label-scheme setting. Battery is a coarse level, or "wired".
- **Controller diagram.** A simplified row of face buttons.
- **No browser preview.** There is no WebView, so there is nothing to open in a browser.
- **Audio** is embedded in the executable (about 4.5 MB).

## Build and install

Requirements: a recent stable Rust toolchain and the MSVC build tools / Windows SDK. The first build compiles GPUI and takes several minutes.

```powershell
cargo run --manifest-path gpui-app/Cargo.toml        # debug; uses the repo's data/ folder
cargo test --manifest-path gpui-app/Cargo.toml
npm run gpui:build                                   # or: powershell -File scripts/build-gpui.ps1
```

`scripts/build-gpui.ps1` builds a release executable, copies it to `%LOCALAPPDATA%\G-Spot-GPUI\g-spot-gpui.exe` (never touching the Tauri executable), and creates or refreshes a **G-Spot (GPUI)** shortcut on the desktop. Use `-NoBuild` to deploy an existing build or `-NoShortcut` to skip the shortcut. Close the GPUI edition before redeploying so Windows can replace the file.

A debug run shares `data/library.json` with the Tauri dev build, and autoscan will add detected games to it. Restore the file with git if you do not want those changes committed.

## Project notes

See [AGENTS.md](AGENTS.md) for the module map, invariants, input map and verification steps.
