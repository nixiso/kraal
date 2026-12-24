# Version 1 checklist

Every requirement in section 2 of the [spec](kraal-spec.md).

**Checked** means: "auto" for a scripted test against the running app, "owner" for a check by the owner, and blank for not checked yet.

## Fences

| Requirement | How to check | Checked |
| --- | --- | --- |
| Outline, title bar and background, black and grey | Look at a fence with the Dark grey or Black theme | auto |
| Whole fence is translucent, 85% by default, adjustable | Tray > Settings > Opacity | auto |
| Primary display only | Drag a fence towards the second display: it stops at the edge | auto (one display) |
| Behind normal windows | Click a fence: it does not come in front of an open app | auto |
| Still visible after Win+D | Press Win+D | owner |
| Back after Explorer restarts | Task Manager > Windows Explorer > Restart. The tray icon and all fences return | owner (one fence, before the tray icon) |
| No taskbar button or Alt+Tab entry | Press Alt+Tab | |
| Create, rename, move, resize, lock, remove | Title bar menu and dragging | auto |
| Roll up to the title, and open again | Double-click the title bar, also near the bottom of the screen and over other fences | auto |
| Renaming keeps the folder name | Rename, then choose Open folder | auto |
| Removing keeps the folder and files | Remove, then look in File Explorer | auto |
| Desktop icons unchanged | Compare the desktop with Kraal open and closed | |

## Folder links

| Requirement | How to check | Checked |
| --- | --- | --- |
| New fence creates a folder in the default folder | Tray > New fence | auto |
| An existing folder is linked | Type its name in New fence | auto |
| Any other folder can be linked | Tray > New fence from existing folder | auto |
| Missing folder shows a message and keeps its settings | Rename the folder in File Explorer, wait 5 seconds, rename it back | auto |

## Views and file actions

| Requirement | How to check | Checked |
| --- | --- | --- |
| Seven views | Title bar menu > View | auto |
| Details columns: name, date modified, type, size; sortable and resizable | Click and drag the column headings | auto |
| View, sort and widths are remembered | Exit and start again | auto |
| Open, rename, delete to the Recycle Bin | Use a throwaway file | auto |
| Drag and drop | Between two fences, and to and from the desktop | owner |
| Shortcut keys: Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z, Ctrl+A | Use a throwaway file | |
| Right-click menu as in File Explorer | Right-click a file, then the empty space | auto (it opens) |
| A folder opens in the default file manager; the fence stays put | Double-click a folder, then a shortcut to one | auto |
| Outside changes appear by themselves | Add a file in File Explorer | auto |

## Snap to grid

| Requirement | How to check | Checked |
| --- | --- | --- |
| Position and size snap | Drag the title bar and the edges | auto |
| Spacing is adjustable and follows the scaling | Tray > Settings > Grid spacing; switch the display to 150% | auto, owner |
| Grid shows only while dragging | Drag a fence | auto |
| Alt suspends snapping | Hold Alt while dragging | auto |
| Stays inside the work area | Drag towards each edge | auto |

## Settings and persistence

| Requirement | How to check | Checked |
| --- | --- | --- |
| Tray menu: new fence, lock all, show or hide all, settings, exit | Click the tray icon, with each mouse button | auto |
| Settings: default folder, theme, opacity, grid spacing | Change each one, then exit and start again | auto (not the default folder) |
| Own themes: create, edit with live updates, mistakes are explained | Tray > Settings > Theme > New theme from this one | auto |
| Start with Windows, off by default | Turn it on, then sign out and in | auto (the registry entry only) |
| Title bar menu: view, sort, rename, lock, open folder, remove | Right-click a title bar | auto |
| Readable JSON with a version, written atomically, with a backup | Look in `%APPDATA%\Kraal` | auto |
| Damaged files are never overwritten | Unit tests, and a damaged file at start | auto |
| A position for each display resolution | Change the resolution and back | |
| Single instance | Start Kraal twice | auto |
