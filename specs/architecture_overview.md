# OpenCargoManager — Architecture Overview

## Layers

1. **Core Library (`crates/core`, crate `ocm-core`)**
   - Zero UI dependencies. Owns discovery, sizing, marker-timestamp caching, safety checks, global Cargo cache inspection, `rustup` toolchain listing, rule evaluation (auto clean & per-project size limits), SQLite persistence (`rusqlite`), plan building, verified deletion, and artifact rescue.
2. **CLI Wrapper (`crates/cli`, binary `ocm`)**
   - Thin `clap` interface sharing the exact same `ocm-core::Engine` for scripting, JSON output, dry-run previews, and scheduled `ocm auto` runs.
3. **Desktop Shell (`app/src-tauri`, binary `open-cargo-manager`)**
   - Tauri 2 host exposing typed IPC commands and streaming events (`scan:progress`, `scan:item`, `scan:done`, `clean:item`, `clean:done`, `watch:updated`, `cache:updated`, `auto:done`), system tray integration, frameless window controls, `notify` recursive folder watcher with per-project debouncing, and a 15-minute background auto-clean scheduler (off by default).
4. **Frontend UI (`app/src/`, Svelte 5 + TypeScript + Vite)**
   - Local-only frosted-glass workshop UI with Inter + JetBrains Mono bundled offline, custom frameless title bar, toggle switches, responsive detail drawer below 1000 px, light/dark themes, and zero raw-path deletion.
5. **Website & Packaging (`index.html`, `website/`, `installer/`, `scripts/`)**
   - Root `index.html` GitHub Pages site (`website/` assets + reusable `more-projects/` widget), Inno Setup 6/7 installer (`installer/open-cargo-manager.iss`), and Windows build/release scripts (`scripts/build-installer.bat`, `scripts/upload-release.bat`).

## Key Data Flow

- **Scan (incremental by default):** `UI / CLI` -> `Engine::run_scan_with_mode` -> `discovery` (honoring `CARGO_TARGET_DIR`, upward `.cargo/config(.toml)`, and `$CARGO_HOME/config(.toml)`) -> `sizing::target_marker_signature` (reuses saved sizes when unchanged) -> `db` stable-ID upsert -> streams `scan:item` events without wiping existing rows.
- **Deletion:** `UI / CLI` sends item IDs only -> `build_plan` validates rules and records canonical paths -> `run_plan_with_source` re-checks evidence, canonical path, reparse points, `.cargo-lock`, running build processes, and running executables inside `target/` -> executes permanent delete or Recycle Bin move -> logs to `cleanups` / `cleanup_entries` tagged `manual` or `automatic`.
- **Auto Watch:** `notify` watcher ignores `.git`, `node_modules`, `deps`, `incremental`, `.fingerprint`, and `build` -> resolves changed path to owning project root via `resolve_project_root_from_event` -> debounces 1.8 s **per project root** -> refreshes only that project -> emits `scan:item` + `watch:updated`.
