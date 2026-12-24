# Kraal

Kraal shows folders as framed, translucent panels on the Windows desktop. Each panel is called a kraal.

![Three kraals on a desktop, each showing the shortcuts in one folder](assets/screenshots/kraals.png)

- **[Using Kraal](#using-kraal)**: download it, install it and use it. No programming needed.
- **[Developing Kraal](#developing-kraal)**: build it from the source code or change it.

## Why "Kraal"?

In South Africa, a kraal is an enclosure for livestock. Farmers bring cattle, sheep and goats into the kraal to keep them safe and together. Kraal does the same for the files on your desktop. The name is a nod to South Africa's farming community and its history.

---

# Using Kraal

## Download and install

You need 64-bit Windows 11. The installer also accepts Windows 10, but Kraal has not been tested on it.

1. Open the [Releases page](https://github.com/nixiso/kraal/releases) and download **KraalSetup.exe** from the newest version.
2. Run it. It installs Kraal for your own Windows account, so it does not need administrator rights.
3. Leave **Start Kraal** ticked on the last page, or start it from the Start menu later.

**If Windows shows "Windows protected your PC":** Kraal is not digitally signed yet, so Windows does not recognise it. If you downloaded it from the page above, choose **More info > Run anyway**. Your browser may also ask whether to keep the file.

**If your antivirus says it found a threat**, do not allow the file. Please [report it](https://github.com/nixiso/kraal/issues) with the name of the threat.

## Getting started

The first time you start Kraal, it asks for a name. It creates a folder with that name in `Documents\Kraal` and shows it in a kraal. If the folder already exists, Kraal uses it as it is.

Kraals sit behind your other windows. Press Win+D to see them.

## Working with kraals

- **Right-click the title bar** for the view, sorting, rename, lock, new kraal, remove and exit.
- **Add kraals for all folders** in that menu adds a kraal for each folder in the default folder that has none yet.
- **Double-click the title bar** to roll a kraal up, so that only its title shows. Double-click again to open it.
- Drag the title bar to move a kraal. Drag an edge or corner to resize it.
- Kraals snap to a grid, which shows while you drag. Hold Alt to place one freely, or press Esc to cancel.
- Renaming changes only the title. Removing a kraal keeps its folder and files.

## Tray menu and settings

Click the Kraal icon in the tray to add kraals, lock or hide them all, change settings, or exit.

**Settings** has the default folder, theme, opacity, grid spacing and **Start with Windows**.

![The tray menu, with commands to add, lock and hide kraals, and Settings](assets/screenshots/tray-menu.png)

## Your own themes

1. In the tray menu, choose **Settings > Theme > New theme from this one** and type a name. The new theme opens in Notepad.
2. Change some values and save. The kraals follow within about two seconds.

If a value is wrong, Kraal says which line, and the kraals keep their look until it is fixed.

| Name | Meaning |
| --- | --- |
| `background`, `text`, `secondary_text` | Colours of the file list, written as `#rrggbb` |
| `outline`, `outline_width` | The frame's colour, and its width from 0 to 5 pixels |
| `title_background`, `title_text` | Colours of the title bar |
| `title_font`, `title_size` | A font name, and a size from 6 to 24 points. The title bar grows to fit. `null` uses the Windows title font. |
| `title_bold` | `true` or `false` |

Anything you leave out comes from Dark grey. Scroll bars, selections and the heading row in the details view only come in dark and light, and follow the background.

To share a theme, send its file from **Settings > Theme > Open themes folder**. The other person puts it in the same folder on their PC and chooses it in the menu.

## Where Kraal saves things

Your settings, layout and own themes are in `%APPDATA%\Kraal`. Layout changes are saved within about a second.

Kraal keeps a backup of the settings and layout. If a file is damaged, Kraal uses the backup and keeps the damaged file. If neither can be read, Kraal says so and does not start.

## Updating and uninstalling

**To update**, download the new installer and run it. It closes Kraal, replaces it, and offers to start it again. Your kraals, settings and themes stay as they are.

**To uninstall**, open Windows **Settings > Apps > Installed apps**, find Kraal and choose **Uninstall**. Your folders and files are never touched. Your settings, layout and themes also stay, in case you come back. To remove those too, delete the folder `%APPDATA%\Kraal`.

## Help and problems

**I can't see my kraals.** They sit behind your other windows. Press Win+D. If they are still missing, choose **Show all kraals** in the tray menu.

**I can't find the Kraal icon.** Windows may have hidden it. Click the small arrow next to the clock.

**What happens to my files if I remove a kraal or uninstall Kraal?** Nothing. A kraal only shows a folder, and the folder stays where it is.

**Deleting a file inside a kraal** does delete it from the folder. It goes to the Recycle Bin, as in File Explorer.

**Can I put kraals on a second screen?** Not yet. They only show on the main display.

**Something else is wrong, or you have an idea?** [Open an issue](https://github.com/nixiso/kraal/issues). Say which version of Windows and Kraal you have, what you did, and what happened. Issues are public, so check screenshots for private names first.

---

# Developing Kraal

This part is for people who want to build Kraal from the source code or change it.

## What you need

- Stable Rust (`x86_64-pc-windows-msvc`)
- The Visual Studio C++ Build Tools, with a Windows SDK

## Build and run

```powershell
git clone https://github.com/nixiso/kraal.git
cd kraal
cargo run
```

This starts a development version, which also shows a log. It uses the same settings and layout as an installed Kraal, and only one of them can run at a time.

To try things without touching your real settings and layout, give it another data folder:

```powershell
cargo run -- --data-folder "$env:TEMP\kraal-data"
```

New kraals still get their folders in `Documents\Kraal` until you change the default folder in that copy's settings.

## Install your own build

```powershell
cargo install --path .
kraal
```

This builds the release version and puts it in `%USERPROFILE%\.cargo\bin`. Exit Kraal before installing again.

Turn on **Start with Windows** from the installed version: Windows will start whichever copy you turned it on from.

## Checks

Run these before committing:

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## After changing a library

After adding or updating a library, or updating Rust, write the licence notices again. This needs PowerShell 7:

```powershell
pwsh tools/third-party-notices.ps1
```

## Build the installer

This needs [Inno Setup 6](https://jrsoftware.org/isinfo.php) and PowerShell 7:

```powershell
pwsh tools/build-installer.ps1
```

It builds the release version and writes `target\installer\KraalSetup.exe`. The version number comes from `Cargo.toml`. The installer script is [installer/kraal.iss](installer/kraal.iss).

## Making a release

GitHub builds the installer. The instructions it follows are in [.github/workflows/build.yml](.github/workflows/build.yml).

1. Change `version` in `Cargo.toml`. Use three numbers, such as `0.2.0`, with nothing after them.
2. Run the checks above. They also put the new version in `Cargo.lock`.
3. Commit both files and push. Wait for the green tick in the repository's **Actions** tab.
4. Tag that commit with the same version, and push the tag:

   ```powershell
   git tag v0.2.0
   git push origin v0.2.0
   ```

5. When the build is done, open **Releases** on GitHub. The new release is a draft that only the repository's owner and collaborators can see.
6. Edit the notes. For a test version, tick **Set as a pre-release**. Then choose **Publish release**.

If a check fails, no release is made. Never move a tag that people may have downloaded from: fix the problem and use the next version number.

## Contributing

Bug reports and ideas are welcome as [issues](https://github.com/nixiso/kraal/issues). Before you work on a larger change, please open an issue to discuss it first. Changes you send are shared under the same MIT licence as Kraal.

## Source files

The source code calls a kraal a "fence", its working name during development.

| File | Purpose |
| --- | --- |
| `src/app.rs` | Start-up, message loop, saving, recovery when Explorer restarts |
| `src/fence_window.rs` | The framed, translucent window |
| `src/shell_view.rs` | The Explorer view inside it, and its dark theme |
| `src/tray.rs` | The tray icon and its menu |
| `src/menu.rs` | Popup menus, and the title bar menu |
| `src/theme.rs` | What a theme holds, and the three that come with Kraal |
| `src/theme_files.rs` | The user's own themes |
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

---

# Licence

Kraal is free software under the [MIT licence](LICENSE). You may use, change and share it, also commercially, as long as you keep the copyright notice. It comes without any warranty.

Kraal contains other open source software. Those licences are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
