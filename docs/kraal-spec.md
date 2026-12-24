# Kraal: build spec

## 0. Instructions for the coding agent

- Project root: `D:\Code\Products\Kraal`. This file lives in `docs\`.
- Scaffold the project, then build **milestone 1 only**. Stop and report results before milestone 2.
- Build from this spec alone. Do not decompile, inspect or copy Stardock Fences or any other product's code, artwork or name.
- Test only against a temporary folder you create. Never create, move or delete files in `D:\GoogleDrive` during development or testing.
- Check current crate versions and APIs before using them.
- The owner is new to Rust. Prefer plain, readable code, and comment every `unsafe` block with why it is sound.
- If an approach below does not work, say so with evidence and propose an alternative. Do not silently swap technology.

## 1. Product

Kraal is a small Windows app. It shows folders as framed, translucent panels ("fences") on the primary desktop, snapped to a grid.

**In version 1:** fences, folder links, Explorer views, dark theme, snap to grid, saved layouts, tray menu.

**Not in version 1:** automatic sorting rules, quick hide, desktop pages, cloud sync of settings, secondary monitors, hiding desktop icons.

## 2. Requirements

### Fences
- Outline, title bar and background, black and grey by default.
- Uniform translucency, including text and icons. Default opacity 85%, adjustable.
- Primary display only. Behind normal application windows. Still visible after Win+D.
- No taskbar button and no Alt+Tab entry.
- Create, rename, move, resize, lock and remove.
- Double-clicking the title bar rolls the fence up to just its title, and opens it again. Remembered after a restart.
- Renaming changes the title only, not the folder.
- Removing a fence never deletes its folder or files.
- Normal desktop icons are left as they are.

### Folder links
- Each fence shows one folder.
- A new fence creates a folder under `Documents\Kraal` by default. If that folder exists, link to it.
- A fence can instead link to any existing folder.
- Google Drive is in mirror mode, so files are local.
- If a folder is unavailable, show a message and keep the fence's settings.

### Views and file actions
- Extra large, large, medium and small icons, list, details, tiles.
- Details view: name, date modified, type, size. Columns sortable and resizable.
- Each fence remembers view, sort order and column widths.
- Open, drag and drop, rename, shortcuts and the right-click menu behave as in File Explorer.
- Delete sends to the Recycle Bin.
- Double-clicking a folder, or a shortcut to one, opens it in the user's current default file manager (File Explorer unless another is registered). The fence does not navigate.
- External changes appear without a manual refresh.

### Snap to grid
- Position and size snap while moving and resizing.
- Default spacing 40 logical pixels, adjustable, scaled by the display's DPI.
- Faint grid shown only while moving or resizing.
- Holding Alt suspends snapping.
- Fences stay inside the primary display's work area.

### Settings and persistence
- Tray menu: new fence, lock all, show or hide all, settings, exit.
- Settings submenu: default folder, theme (built in, or the user's own from a JSON file), opacity, grid spacing, start with Windows. No separate settings window in version 1.
- Fence title-bar right-click: view, sort, rename, lock, open folder, remove.
- Store settings and layouts as readable JSON in `%APPDATA%\Kraal`, with a schema version. Write atomically. Keep a backup, and never overwrite an unreadable file with defaults.
- Keep a separate position and size for each fence per primary display resolution. The fences themselves are shared, so adding or removing one applies everywhere.
- Single instance. Start with Windows is off by default.

## 3. Technology

**Rust** (stable, `x86_64-pc-windows-msvc`) with the Microsoft `windows` crate, using Win32 and COM directly. No GUI framework and no web view.

Why: the hard parts are native shell APIs, which this reaches directly. C# would give an easier settings UI, but version 1 has no settings window.

Suggested crates: `windows`, `serde`, `serde_json`, `tray-icon`, `tracing`. (Milestone 4 calls the Windows tray API directly instead of using `tray-icon`, because the app already has the window and menus it needs.)

### Approach
- UI thread is a single-threaded apartment. Call `OleInitialize` so drag and drop works.
- Each fence is a top-level popup window with `WS_EX_TOOLWINDOW` and `WS_EX_LAYERED`, using `SetLayeredWindowAttributes` for opacity.
- Host `IExplorerBrowser` in the client area below the title bar.
- Views: `IFolderView2` (`SetViewModeAndIconSize`, sort columns) and `IColumnManager` for widths.
- Folder double-click: handle `IExplorerBrowserEvents::OnNavigationPending`, allow the fence's own folder, reject other targets and open them with the default file manager.
- Snapping: adjust the rectangle in `WM_MOVING` and `WM_SIZING`.
- Application manifest: per-monitor V2 DPI awareness, Common Controls v6, supported Windows versions.

### Known risks to prove in milestone 1
1. The Explorer view renders and takes input correctly inside a layered window.
2. **Dark theme.** The hosted view may stay light. Try `IVisualProperties` colours first, then `SetWindowTheme`. Report before relying on undocumented `uxtheme` ordinals. **Decided after milestone 1:** use the classic list control (`IFolderViewOptions`, `FVO_VISTALAYOUT`), because the modern one ignores these calls.
3. **Staying on the desktop.** Win+D behaviour has no documented API. Compare options, such as owning the window from the desktop window, and handle Explorer restarting (`TaskbarCreated`). Keyboard focus must still work for renaming.

## 4. Scaffold

- `git init`, `.gitignore`, `README.md` with build and run steps.
- `AGENTS.md` containing the rules in section 0.
- Cargo binary project `kraal`, with modules for app, fence window, shell view, snapping, layout storage and tray.
- `rustfmt` and `clippy` clean.
- Unit tests for snapping and layout load and save, kept free of Win32 calls.
- Check prerequisites (Rust toolchain, Visual Studio C++ Build Tools) and ask before installing anything.

## 5. Milestones

| # | Build | Done when |
| --- | --- | --- |
| 1 | One fence showing a temporary test folder | Explorer view works at 85% opacity, dark theme result known, survives Win+D and an Explorer restart |
| 2 | Move, resize, snap, grid overlay | Edges land on the grid at 100% and 150% scaling; Alt suspends snapping |
| 3 | Multiple fences, folder links, views, saved layout | Restart restores every fence, view, sort and column width |
| 4 | Theme, tray menu, settings, start with Windows | All of section 2 passes a manual checklist in `docs\` |
