# OpenCargoManager

A local-only desktop app and CLI that shows what Rust is using on your disk, what is safe to remove, and what removing it will cost.

## Principles
- **Explain before deleting.** Every item shows why it exists and what removing it costs.
- **Nothing is deleted without a preview.** Plans list exact paths, sizes, and warnings.
- **Uncertain means keep.** Unknown folders and protected Cargo files are never selectable.
- **Local only.** No telemetry, no account, no cloud sync.
- **Stay responsive.** Results stream in as the scan runs, and long scans can be cancelled.

## Layout
```text
OpenCargoManager/
  crates/
    core/          ocm-core: discovery, sizing, safety rules, SQLite, planning, deletion
    cli/           ocm-cli: thin CLI wrapper (`ocm`)
  app/
    src/           Svelte 5 + TypeScript + Vite UI
    src-tauri/     Tauri 2 commands and streaming events
  fixtures/        Test fixture documentation (generated in temp dirs during tests)
```

## Development

### Core & CLI tests
```sh
cargo test --package ocm-core --package ocm-cli
cargo clippy --package ocm-core --package ocm-cli -- -D warnings
```

### CLI usage
```sh
cargo run -p ocm-cli -- scan <path-to-projects>
cargo run -p ocm-cli -- list
cargo run -p ocm-cli -- cache
cargo run -p ocm-cli -- toolchains
cargo run -p ocm-cli -- clean <item-id>        # dry-run preview
cargo run -p ocm-cli -- clean <item-id> --yes  # execute deletion
cargo run -p ocm-cli -- rescue <project-id> <dest-dir>
cargo run -p ocm-cli -- history
```

### Desktop app
```sh
cd app
pnpm install
pnpm check
pnpm build
```
Then build/run with the Tauri CLI (`cargo tauri dev` / `cargo tauri build`).
