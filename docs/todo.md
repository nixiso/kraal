# To do

Written 23 December 2026. Milestones 1 to 4 are built, committed (`49dc01e`) and pushed. The release version is installed with `cargo install --path .` and working.

## Next session

Requested by the owner:

- [x] **Bold titles.** Built 24 December 2026.
- [x] **Theme definitions and customization.** Built 24 December 2026. Let people define their own themes, not just pick Dark grey, Black or Light. A friend will be trying Kraal and may want a different look.
  - Decided: one JSON file for each theme, reached from the tray menu. A theme covers colours, title font and outline. Opacity stays a separate setting.

## Before sending it to a friend

Suggested by Claude, not yet agreed:

- [ ] **Default folder.** It is set to `D:\GoogleDrive\Desktop Portals` in `src/settings.rs`. On a PC without that drive, the first "New fence" fails with "not available". Choose a default that exists everywhere, or ask on the first run.
- [ ] **How to send it.** A plain `kraal.exe` or an installer. Check whether it needs the Visual C++ runtime on a PC without developer tools. Windows may also warn about an unsigned program.

## Checks still open for version 1

Details are in [checklist.md](checklist.md).

- [ ] Start with Windows: turn it on, then sign out and in
- [ ] Restart Windows Explorer: the tray icon and every fence return
- [ ] Change the default folder in Settings
- [ ] Alt+Tab lists no fences
- [ ] Ctrl+C, Ctrl+V and Ctrl+Z on a throwaway file
- [ ] Change the display resolution and back
- [ ] Normal desktop icons are unaffected
- [ ] The tray icon looks right
