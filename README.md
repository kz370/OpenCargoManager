# OpenCargoManager

![Version](https://img.shields.io/badge/version-0.1.0-blue)
![License](https://img.shields.io/badge/license-MIT-green)
![Platform](https://img.shields.io/badge/platform-Windows%20x64-0A746E)

A local-only desktop app (`ocm.exe`) and CLI (`ocmc.exe`) that shows what Rust is using on your disk, what is safe to remove, and what removing it will cost.

- **Website:** https://kz370.github.io/OpenCargoManager/
- **Downloads:** https://github.com/kz370/OpenCargoManager/releases/latest (`OpenCargoManager-0.1.0-setup.exe` · `OpenCargoManager-0.1.0-portable-win-x64.zip` · `SHA256SUMS.txt`)

## Screenshots

*All screenshots use fake demo data.*

### Overview
![OpenCargoManager Overview (Dark)](website/assets/img/shot-overview-dark.webp)

### Projects
![OpenCargoManager Projects (Dark)](website/assets/img/shot-projects-dark.webp)

### Right-click menu & Commands
![OpenCargoManager Right-click menu with Commands submenu](website/assets/img/shot-context-menu-dark.webp)

### Detail panel & Auto-clean rules
| Detail panel | Auto-clean rules |
| --- | --- |
| ![Detail panel](website/assets/img/shot-projects-detail-dark.webp) | ![Auto-clean rules](website/assets/img/shot-rules-dark.webp) |

### Preview removal (Light & Dark)
| Dark | Light |
| --- | --- |
| ![Preview removal dark](website/assets/img/shot-preview-dark.webp) | ![Preview removal light](website/assets/img/shot-preview-light.webp) |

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
    core/            ocm-core: discovery, sizing, safety rules, SQLite, planning, deletion, MCP
    cli/             ocm-cli: thin CLI wrapper (ocmc.exe)
  app/
    src/             Svelte 5 + TypeScript + Vite UI
    src-tauri/       Tauri 2 commands, streaming events, system tray (ocm.exe)
  installer/         Inno Setup script (PrivilegesRequired=admin) & installer icon
  scripts/           update-version.bat, build-installer.bat, upload-release.bat
  release-notes/     Per-version release notes (v<version>.md)
  website/           GitHub Pages landing page assets & screenshots
```

## Development

### Core & CLI tests
```sh
cargo test --package ocm-core --package ocm-cli
cargo clippy --package ocm-core --package ocm-cli -- -D warnings
```

### CLI usage (`ocmc.exe`)
```sh
cargo run -p ocm-cli -- scan <path-to-projects>
cargo run -p ocm-cli -- list
cargo run -p ocm-cli -- cache
cargo run -p ocm-cli -- toolchains
cargo run -p ocm-cli -- clean <item-id>        # dry-run preview
cargo run -p ocm-cli -- clean <item-id> --yes  # execute deletion
cargo run -p ocm-cli -- rescue <project-id> <dest-dir>
cargo run -p ocm-cli -- auto --dry-run
cargo run -p ocm-cli -- mcp
cargo run -p ocm-cli -- history
```

### Desktop app (`ocm.exe`)
```sh
cd app
pnpm install
pnpm check
pnpm build
```
Then run with `cargo tauri dev`.

### Release workflow scripts
```bat
scripts\update-version.bat 0.2.0           :: bump manifests, lockfile, changelog & notes draft
scripts\build-installer.bat                :: build UI + ocm.exe (custom-protocol) + ocmc.exe + setup.exe + portable zip
scripts\upload-release.bat v0.2.0 full     :: upload setup.exe, portable zip, SHA256SUMS.txt & release notes
```
