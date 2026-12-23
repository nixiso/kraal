# Kraal

Shows folders as framed, translucent panels ("fences") on the Windows desktop.
The spec is in [docs/kraal-spec.md](docs/kraal-spec.md).

**Status: milestone 4.** Every version 1 feature is built. [docs/checklist.md](docs/checklist.md) shows what has been checked.

## Install

You need stable Rust (`x86_64-pc-windows-msvc`) and the Visual Studio C++ Build Tools.

```powershell
cargo install --path .
kraal
```

This builds the release version and puts it in `%USERPROFILE%\.cargo\bin`. Exit Kraal before installing again.

The first run asks for a name, then creates that folder in the default folder and shows it in a fence. If the folder exists, it is used as it is.
Fences sit behind other windows. Press Win+D to see them.

For development, use `cargo run`, which also shows a log.

## Using fences

- **Right-click the title bar** for the view, sorting, rename, lock, new fence, remove and exit.
- **Add fences for all folders** in that menu adds a fence for each folder in the default folder that has none yet.
- Drag the title bar to move a fence. Drag an edge or corner to resize it.
- Fences snap to a grid, which shows while you drag. Hold Alt to place one freely, or press Esc to cancel.
- Renaming changes only the title. Removing a fence keeps its folder and files.

## Tray menu

Click the Kraal icon in the tray to add fences, lock or hide them all, change settings, or exit.

Settings has the default folder, theme, opacity, grid spacing and **Start with Windows**. Turn that on from the installed version: Windows will start whichever copy you turned it on from.

## Saved files

`%APPDATA%\Kraal` holds `settings.json` and `layout.json`, each with its previous version in a `.bak` file.
Layout changes are saved within about a second. If a file is damaged, Kraal uses the backup and keeps the damaged file. If neither can be read, Kraal says so and does not start.

To try things without touching your real settings and layout:

```powershell
cargo run -- --data-folder "$env:TEMP\kraal-data"
```

New fences still get their folders in `D:\GoogleDrive\Desktop Portals` until you change the default folder in that copy's settings.

## Checks

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Source

| File | Purpose |
| --- | --- |
| `src/app.rs` | Start-up, message loop, saving, recovery when Explorer restarts |
| `src/fence_window.rs` | The framed, translucent window |
| `src/shell_view.rs` | The Explorer view inside it, and its dark theme |
| `src/tray.rs` | The tray icon and its menu |
| `src/menu.rs` | Popup menus, and the title bar menu |
| `src/theme.rs` | Colours |
| `src/rename_box.rs` | The text box for renaming |
| `src/prompt.rs` | Questions and messages |
| `src/grid_overlay.rs` | The grid shown while dragging |
| `src/display.rs` | Size, work area and DPI of the primary display |
| `src/snapping.rs` | Move, resize and grid arithmetic |
| `src/json_file.rs` | Safe loading and saving |
| `src/layout_storage.rs` | What the layout file holds |
| `src/settings.rs` | What the settings file holds |
| `src/autostart.rs` | Start with Windows |
| `src/folders.rs` | Folder names and creation |
| `src/options.rs` | Command-line options |
