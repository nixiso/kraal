# Kraal

Shows folders as framed, translucent panels ("fences") on the Windows desktop.
The spec is in [docs/kraal-spec.md](docs/kraal-spec.md).

**Status: milestone 1.** One fence, showing a temporary test folder. It cannot be moved or resized yet, and nothing is saved.

## Build and run

You need stable Rust (`x86_64-pc-windows-msvc`) and the Visual Studio C++ Build Tools.

```powershell
cargo run
```

The fence appears at the top right of the primary display, behind other windows. Press Win+D to see it.
It shows `%TEMP%\Kraal test folder`, which is created on first run.

To exit, click the fence and press Alt+F4, or press Ctrl+C in the terminal.

## Options for milestone 1

Pass these after `--`, for example `cargo run -- --view details`.

| Option | Values | Default |
| --- | --- | --- |
| `--folder` | a path | the test folder |
| `--view` | `icons`, `details` | `icons` |
| `--opacity` | 20 to 100 | 85 |
| `--list` | `classic`, `modern` | `classic` |
| `--dark` | `none`, `colours`, `theme`, `both` | `both` |
| `--anchor` | `owned`, `bottom` | `owned` |

`--list`, `--dark` and `--anchor` exist to compare approaches. The modern list ignores the documented dark settings.
With `--anchor bottom`, the fence can end up in front of other windows after Win+D is undone.

## Checks

```powershell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Source

| File | Purpose |
| --- | --- |
| `src/app.rs` | Start-up, message loop, recovery when Explorer restarts |
| `src/fence_window.rs` | The framed, translucent window |
| `src/shell_view.rs` | The Explorer view inside it, and its dark theme |
| `src/options.rs` | Command-line options |
| `src/test_folder.rs` | Creates the test folder |
| `src/snapping.rs` | Grid arithmetic, tested but not used until milestone 2 |
| `src/layout_storage.rs` | Layout files, tested but not used until milestone 3 |
| `src/tray.rs` | Placeholder until milestone 4 |
