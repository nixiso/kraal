# Rules for coding agents

The full spec is [docs/kraal-spec.md](docs/kraal-spec.md). These rules come from its section 0.

- Project root: `D:\Code\Products\Kraal`.
- Build one milestone at a time. Stop and report results before starting the next.
- Build from the spec alone. Do not decompile, inspect or copy Stardock Fences or any other product's code, artwork or name.
- Test only against a temporary folder you create. Never create, move or delete files in `D:\GoogleDrive` during development or testing.
- Check current crate versions and APIs before using them.
- The owner is new to Rust. Prefer plain, readable code, and comment every `unsafe` block with why it is sound.
- If an approach in the spec does not work, say so with evidence and propose an alternative. Do not silently swap technology.
- Ask before installing anything.
- Report before relying on undocumented `uxtheme` ordinals.

Before reporting, run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`.
