# Kraal

Shows folders as framed, translucent panels ("fences") on the Windows desktop.
The spec is in [docs/kraal-spec.md](docs/kraal-spec.md).

**Status: milestone 3.** Several fences, all views, and a saved layout. The tray menu, settings and "Start with Windows" come in milestone 4.

## Build and run

You need stable Rust (`x86_64-pc-windows-msvc`) and the Visual Studio C++ Build Tools.

```powershell
cargo run
```

The first run asks for a name, then creates that folder under `D:\GoogleDrive\Desktop Portals` and shows it in a fence. If the folder exists, it is used as it is.
Fences sit behind other windows. Press Win+D to see them.

## Using fences

- **Right-click the title bar** for the view, sorting, rename, lock, new fence, remove and exit.
- **Add fences for all folders** in that menu adds a fence for each folder in the default folder that has none yet.
- Drag the title bar to move a fence. Drag an edge or corner to resize it.
- Fences snap to a grid, which shows while you drag. Hold Alt to place one freely, or press Esc to cancel.
- Renaming changes only the title. Removing a fence keeps its folder and files.
- Removing the last fence closes Kraal. The next run asks for a new one.

## Saved layout

The layout is in `%APPDATA%\Kraal\layout.json`, with the previous version in `layout.json.bak`.
Changes are saved within about a second. If the file is damaged, Kraal uses the backup and keeps the damaged file. If neither can be read, Kraal says so and does not start.

## Options

Pass these after `--`, for example `cargo run -- --grid 20`.

| Option | Values | Default |
| --- | --- | --- |
| `--opacity` | 20 to 100 | 85 |
| `--grid` | 5 to 200 logical pixels | 40 |
| `--default-folder` | where new fences get their folders | `D:\GoogleDrive\Desktop Portals` |
| `--data-folder` | where the layout is saved | `%APPDATA%\Kraal` |

To try things without touching your real folders or layout:

```powershell
cargo run -- --data-folder "$env:TEMP\kraal-data" --default-folder "$env:TEMP\kraal-portals"
```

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
| `src/menu.rs` | The title bar menu |
| `src/rename_box.rs` | The text box for renaming |
| `src/prompt.rs` | Questions and messages |
| `src/grid_overlay.rs` | The grid shown while dragging |
| `src/display.rs` | Size, work area and DPI of the primary display |
| `src/snapping.rs` | Move, resize and grid arithmetic |
| `src/layout_storage.rs` | The layout file |
| `src/folders.rs` | Folder names and creation |
| `src/options.rs` | Command-line options |
| `src/tray.rs` | Placeholder until milestone 4 |
