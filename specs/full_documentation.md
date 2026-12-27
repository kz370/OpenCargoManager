# OpenCargoManager — Full Documentation

## 1. Product Purpose & Principles
Local-only desktop app and CLI showing what Rust build outputs and caches occupy disk space, what is safe to remove, and what removing each item costs.
- Explain before deleting; nothing deletes without a preview and explicit confirmation (or opt-in auto clean).
- Uncertain means keep: unknown folders, protected Cargo files, and symlinked/junctioned paths are never selectable.
- All deletions (manual or automatic) pass through `build_plan` and `run_plan_with_source`; the UI never submits raw paths.

## 2. File Analysis

### Core (`crates/core/src/`)
- `error.rs` — `CoreError` (`thiserror`) and `Result<T>`.
- `model.rs` — Shared serde-tagged camelCase types for projects, items, plans, history, rules, settings, and events (`ProjectFilter` carries `#[serde(default)]`).
- `safety.rs` — Reparse-point/symlink checks (including Windows junctions via `FILE_ATTRIBUTE_REPARSE_POINT`), Cargo evidence checks (`.rustc_info.json`, Cargo `CACHEDIR.TAG`, or `target` + manifest / `.fingerprint`), hard refusal checks (drive root, home dir, scan root, dir with `Cargo.toml`, protected `.cargo` files), `.cargo-lock` checks, `ProcessMonitor` (build processes **and** running executables under `target/`), and `find_running_exe_under`.
- `sizing.rs` — Non-symlink recursive parallel directory sizing (`rayon`) with cooperative cancellation, target-triple detection, artifact rescue scanning (`.exe`, `.msi`, `.dmg`, `.AppImage`), deduplicated byte calculation, and `target_marker_signature` (lightweight dir-mtime fingerprint for incremental rescans).
- `discovery.rs` — Walks scan roots skipping noise dirs and links; discovers plain crates, workspaces, Tauri apps (propagating `is_tauri` to workspace roots), custom `target-dir`, shared targets (deduplicated with every owning project), orphaned targets, and clean/unbuilt projects (`has_target = false`, `0 B`). `find_custom_target_dir` follows Cargo precedence: `CARGO_TARGET_DIR` → upward `.cargo/config(.toml)` to root → `$CARGO_HOME/config(.toml)` → `<project>/target`. Ignores Maven `target/`.
- `cache.rs` — Inspects `CARGO_HOME` (`registry/src`, `registry/cache`, `registry/index`, `git/checkouts`, `git/db`, protected `bin`/`config`/`credentials`/`env`, and unknown folders rated `Keep`).
- `toolchains.rs` — Read-only `rustup` toolchain and installed target listing with directory sizes.
- `rules.rs` — Shared pure rule engine (`evaluate_rules`) enforcing never-clean pins, in-use skip, 30-minute minimum idle floor, stale-days trigger (default 30, incremental only), low-free-disk trigger (default 20 GB, incremental only), opt-in release output, per-project size limits (default 10 GB, off until enabled; strict removal order `incremental` → older `targetTriple` → least recently built `profile`, stopping once under limit), protected-release explanations, and fresh-build warnings (`constant recompiling`).
- `db.rs` — Bundled SQLite (`rusqlite`) with lightweight `ALTER TABLE` migrations (`has_target`, `marker_sig`, `source`), `project_settings` keyed by normalized path, stable-ID upserts for projects, items, and cache items, root-scoped pruning, and `delete_item_record` preserving emptied projects as `0 B` (`has_target = 0`).
- `cleaner.rs` — Builds validated `CleanPlan` snapshots with canonical paths; executes permanent deletion (`remove_dir_safe`) or Recycle Bin moves (`trash`); `reported_freed_bytes` reports `0` in Recycle Bin mode; logs every item result without stopping the batch; copies rescuable artifacts without clobbering existing files.
- `engine.rs` — Coordinates DB, incremental/full scans, single-root scans, watcher targeted refreshes (`resolve_project_root_from_event`), rule evaluation, auto-clean execution (`run_auto_clean`), plans, rescue, and history.

### CLI (`crates/cli/src/main.rs`)
- `ocm`: `scan [--full]`, `list`, `cache`, `toolchains`, `clean [--yes]`, `auto [--dry-run]`, `rescue`, `history`; supports `--json` and custom `--db`.

### Tauri Host (`app/src-tauri/src/`)
- `main.rs` — Windows subsystem launcher delegating to `open_cargo_manager_lib::run`.
- `lib.rs` — Manages `AppState`, system tray icon/menu (`Open` / `Quit`), `CloseRequested` hide-to-tray behavior, frameless window permissions (`1240×780` default, `1120×680` minimum so nothing horizontally scrolls), `notify` watcher debounced **per project root** (4 s debounce, 10 s per-project cooldown, skips locked active builds), 15-minute auto-clean scheduler (off by default), Windows startup registry toggle (`HKCU\...\Run`), and async `spawn_blocking` IPC commands for all heavy/DB/disk operations so the UI main thread never freezes.

### UI (`app/src/`)
- `main.ts` / `app.css` — Locally bundled **Inter** & **JetBrains Mono**, frosted-glass static chrome (`glass-chrome`), type scale (`--text-xs`..`--text-xl`), spacing scale (`--space-1`..`--space-6`), radius tokens (`--radius-xs`..`--radius-pill`), unified control heights (`--control-h: 36px`, `--control-h-sm: 32px`), custom chevron padding on `.select`, shared `.page-scroll` / `.page-header` / `.section-title` / `.empty-state` / `.tag` / `.skeleton` classes, light/dark tokens (fixed dark-mode `.btn-danger` contrast), and `prefers-reduced-motion`.
- `lib/focusTrap.ts` — Svelte 5 `{@attach focusTrap}` utility that traps Tab focus inside dialogs, focuses Cancel (`[data-focus-initial]`) first, and restores focus on close.
- `lib/motion.ts` — Reduced-motion-aware transition helpers powering zoom-in/out animations on `PreviewDialog`, `RescueDialog`, `DebugProfileDialog`, and `ProjectsView` context menu.
- `lib/format.ts` — Adds `formatScanPhase` (plain-word scan status), `truncatePathMiddle`, and `relativePath` (project-relative paths for `PreviewDialog`).
- `App.svelte` — Renders first-load skeleton instead of plain loading text; shows saved results immediately with `"Last scanned X ago"`; persists `activeTab` (`ocm-active-tab`); preserves Projects search/filter/sort/scroll across tab switches; displays plain-word scan progress with truncated current folder; renders dismissible banners with 6s auto-hide for informational messages; opens `DetailPanel` only when a project is selected; handles `scan:item`, `cache:updated`, `watch:updated`, and `auto:done`.
- Components: `TitleBar` (drag + native dblclick maximize), `Sidebar`, `Icon`, `Checkbox` (real accessible checkbox with indeterminate state for row selection), `Toggle` (on/off settings only), `SafetyBadge` (incl. `Clean`), `DiskStrip`, `FirstRun`, `OverviewView` (no duplicate Scan button), `ProjectsView` (6 tabs: `All` with `Hide clean` toggle, `Not clean` with `Hide in use` toggle OFF by default and grouped by `Ready to clean` / `In use`, `In use`, `Clean`, `Hidden`, `Excluded`, persisted via `ocm-projects-tab`; multi-line wrapped folder paths, header Select All checkbox over filtered rows, `"Last built"` column, filtered-empty state with `"Clear filters"`, Explorer-style multi-select + single/multi context menus), `DetailPanel` (`420px` wide, shown only when selected; `"Reduce debug size…"` button, checkboxes for breakdown items, toggles for rules), `CacheView` (checkboxes for cache items), `RulesView` (dry-run preview), `ToolsView` (3 tabs persisted via `ocm-tools-tab`: `CLI commands` compact 2-column `ocmc.exe` table with icon-only copy buttons, `MCP server`, and `Toolchains`), `HistoryView` (`aria-expanded`, `Manual`/`Automatic` & `Moved to bin`), `SettingsView` (editors auto-detect/hide/custom add, responsive editor grid, per-root Scan, auto-watch, start with Windows, start minimized, data folder & default rescue destination with total size and `.gitignore` hint, global `"Reduce debug size (all projects)"`, close to tray), `PreviewDialog` (grouped by project with subtotals, relative paths with full path on hover, inline `"Rescue files"` button next to release artifact warnings, deletion progress bar, focus trap), `RescueDialog` (pre-filled default destination, `"Open folder"` button after copy, focus trap), `DebugProfileDialog` (comment-preserving `toml_edit` presets `Balanced`/`Smallest`, exact unified diff, selective restore backup with edited-since warning, optional cleanup via `PreviewDialog`, focus trap). Default WebView right-click menu is disabled globally outside text inputs.
- Website (`index.html`, `website/`): `website/assets/more-projects/more-projects.js` renders a compact `"More from me"` strip (32px icon, name, `tagline`, whole item linked to site/GitHub, max 4 apps + `"All projects"` fallback, stacked `>=44px` mobile targets) and populates `[data-more-projects-menu]` in the header `"My projects"` dropdown (scrollable past ~6 items) from the same `PROJECTS` array.

## 3. Business & Safety Rules
1. Cargo evidence required for build output classification.
2. Never follow symlinks or Windows junctions.
3. Never delete drive roots, home dir, scan roots, `Cargo.toml` dirs, or protected `.cargo` entries.
4. Re-check evidence and canonical path immediately before deleting.
5. Skip busy items (`.cargo-lock`, active build processes, running executables inside `target/`).
6. Deduplicate shared target folders listing every owner.
7. Log every deletion result; one failure never stops the batch.
8. Auto clean is off by default, requires ≥ 30 min idle time, cleans incremental only unless release is opted in, and routes through `build_plan`/`run_plan`.
9. Recycle Bin moves report `0 B` freed until emptied.

## 4. Test Coverage
- `crates/core/tests/safety_tests.rs` (9 tests): fixtures, Maven ignore, Windows junction escape, Unicode & long paths, protected cache items, race conditions (lock & evidence removal), artifact rescue, cancellation, running exe boundary, watcher event collapsing, Recycle Bin freed-bytes, `CARGO_TARGET_DIR` & global `CARGO_HOME` config.
- `crates/core/tests/rules_and_rescan_tests.rs` (6 tests): conservative defaults, never-clean pin & 30-min idle floor, low-disk incremental-only, size-limit ordering/stopping/protected-release/fresh-build warning, stable IDs across incremental & full scans, cancelled scan losing nothing, deleted project pruning, auto-clean safety.

## 5. CI, Packaging & Website
- `.github/workflows/build.yaml` — runs Rust tests/clippy (Windows, Linux, macOS) + frontend check/build **only on `v*` tag pushes**.
- `.github/workflows/pages.yaml` — manual `workflow_dispatch` GitHub Pages deploy for root `index.html` + `website/`.
- `installer/open-cargo-manager.iss`, `scripts/build-installer.bat`, `scripts/upload-release.bat` — Inno Setup 6/7 packaging (`OpenCargoManager.exe` + `ocm.exe`) and GitHub release publishing with SHA-256 checksums.
