# OpenCargoManager: product and build plan

*Working name. A desktop app that shows what Rust is using on your disk, what is safe to remove, and what removing it will cost.*

---

## 1. Product

### 1.1 Problem
Rust build output and caches grow quietly across many projects. Deleting `target` folders by hand is blunt: you don't know what is large, what is stale, what is in use or how long it takes to rebuild.

### 1.2 Users
- Developers with many Rust or Tauri projects
- People on small SSDs
- People who work offline or on slow connections and can't casually re-download crates

### 1.3 Principles
1. **Explain before deleting.** Every item shows why it exists and what removing it costs.
2. **Nothing is deleted without a preview.** The preview lists exact paths and sizes.
3. **Uncertain means keep.** If detection isn't sure, the item is never pre-selected.
4. **Local only.** No telemetry and no account.
5. **Stay responsive.** Results stream in while the scan runs, and every long job can be cancelled.

### 1.4 Non-goals for version 1
Editing `Cargo.toml`, running builds, managing non-Rust caches, cloud sync.

---

## 2. Features

### 2.1 Version 1 (must have)
| Feature | Detail |
|---|---|
| Scan roots | Add folders or drives, set exclusions, rescan |
| Project discovery | Workspaces, Tauri apps, custom `target-dir`, orphaned targets |
| Size breakdown | By project, profile (debug, release) and target platform |
| Global cache view | `registry/index`, `registry/cache`, `registry/src`, `git/db`, `git/checkouts` |
| Safety rating | Safe, Slow rebuild, Needs internet, Keep |
| Preview and clean | Exact paths, total size, confirm, per-item result |
| In-use detection | Skip anything a running build is using |
| Artifact rescue | Find `.exe`, `.msi`, `.dmg`, `.AppImage` and copy them out first |
| History | What was removed, when, and how much was freed |

### 2.2 Version 1.x
- **Free a target amount:** "Free 30 GB" picks the best candidates and lets you edit the list.
- **Partial cleaning:** incremental data only, or artifacts from old toolchains.
- **Rules:** for example "debug output untouched for 30 days".
- **Toolchains:** list and remove `rustup` toolchains and targets.
- **Disk warnings and scheduled scans.** Scheduled jobs report only, unless the user turns on auto-clean for Safe items.

### 2.3 Version 2
- `sccache` and shared target folder setup, with an undo
- Outdated, vulnerable (RustSec) and duplicated dependencies
- Command line tool built on the same core

---

## 3. Safety design

### 3.1 Safety ratings
| Item | Rating | Why |
|---|---|---|
| `target/**/incremental` | Safe | Recreated on the next build |
| `target/debug` | Slow rebuild | Full recompile needed |
| `target/release` | Slow rebuild | May hold installers you want |
| `registry/src` | Safe | Unpacked again from `registry/cache` |
| `registry/cache`, `registry/index` | Needs internet | Downloaded again |
| `git/checkouts` | Safe | Recreated from `git/db` |
| `git/db` | Needs internet | Cloned again, and the remote may be gone |
| `.cargo/bin`, `config.toml`, `credentials.toml` | Keep | Tools, settings and tokens. Never deletable in the app |

### 3.2 Deletion rules
1. A folder counts as build output only if it has Cargo evidence: `.rustc_info.json`, a Cargo `CACHEDIR.TAG`, or a `target` name plus a matching manifest or `.fingerprint` folder.
2. Never follow symlinks or junctions.
3. Never delete a drive root, a home folder, a scan root or a folder containing `Cargo.toml`.
4. Re-check the evidence and resolve the real path immediately before deleting.
5. Check Cargo's lock files (`.cargo-lock`) and running processes. Skip busy items.
6. A shared target folder is listed once, with every project that uses it.
7. Log each result. One failure doesn't stop the batch.

### 3.3 Undo
Moving tens of gigabytes to the Recycle Bin frees nothing, so deletion is permanent by default and the dialog says so. Offer the Recycle Bin as a setting.

---

## 4. Architecture

### 4.1 Stack
| Layer | Choice |
|---|---|
| Shell | Tauri 2 |
| Core | Rust library with no UI dependencies |
| UI | Svelte 5, TypeScript, Vite |
| Storage | SQLite through `rusqlite` |
| Types across the bridge | `tauri-specta` (check its Tauri 2 compatibility when pinning) |

### 4.2 Layout
```text
cargo-keeper/
  crates/
    core/          discovery, sizing, rating, planning, deleting
    cli/           thin wrapper for testing and scripts
  app/
    src/           Svelte UI
    src-tauri/     commands and events only
  fixtures/        fake projects for tests
```

### 4.3 Useful crates
`cargo_metadata`, `jwalk`, `globset`, `serde`, `thiserror`, `fs4`, `sysinfo`, `trash`, `rusqlite`, `clap`, `tracing`

`cargo_metadata` needs Cargo installed and can fail on broken manifests, so fall back to parsing the files directly.

### 4.4 Data model
```rust
enum ItemKind { Incremental, Profile, TargetTriple, RegistryIndex,
                RegistryCache, RegistrySrc, GitDb, GitCheckout, Toolchain }

enum Safety { Safe, SlowRebuild, NeedsInternet, Keep }

struct Item {
    id: u64,
    project_id: Option<u64>,
    kind: ItemKind,
    path: PathBuf,
    bytes: u64,
    last_modified: SystemTime,
    safety: Safety,
    in_use: bool,
}

struct CleanPlan { item_ids: Vec<u64>, total_bytes: u64, created_at: SystemTime }
```

### 4.5 Database
```text
scan_roots(id, path, enabled)
exclusions(id, pattern)
projects(id, root_path, name, is_tauri, is_workspace, last_seen)
items(id, project_id, kind, path, bytes, modified, safety)
cleanups(id, started_at, freed_bytes)
cleanup_entries(cleanup_id, path, bytes, status, message)
```

### 4.6 Commands and events
| Command | Purpose |
|---|---|
| `start_scan(roots)` / `cancel_scan()` | Run or stop a scan |
| `list_projects(filter, sort)` | Fill the table |
| `build_plan(item_ids)` | Validate and preview |
| `run_plan(plan_id)` | Delete only what was previewed |
| `rescue_artifacts(project_id, dest)` | Copy outputs out |

Events: `scan:progress`, `scan:item`, `scan:done`, `clean:item`, `clean:done`.

The UI never sends a raw path to be deleted. It sends item IDs from a plan the core created.

---

## 5. UI design

### 5.1 Direction
A calm, precise workshop instrument. The one memorable element is the **disk strip**: a full-width bar showing what takes up space. Everything else stays quiet.

### 5.2 Color (no purple)
| Token | Light | Dark | Use |
|---|---|---|---|
| `--bg` | `#EDF1F0` | `#0F1C1F` | Window |
| `--surface` | `#FFFFFF` | `#17282C` | Panels, table |
| `--line` | `#CBD6D4` | `#2B4046` | Dividers |
| `--text` | `#14272B` | `#E4EDEB` | Main text |
| `--muted` | `#526A6E` | `#93ABAD` | Secondary text |
| `--accent` | `#0B6B66` | `#4FC1B5` | Primary actions, focus |
| `--on-accent` | `#FFFFFF` | `#0F1C1F` | Text on accent |
| `--warn` | `#8A5A00` | `#E2B04A` | Slow rebuild |
| `--net` | `#1F5F99` | `#74B4E8` | Needs internet |
| `--danger` | `#A8322A` | `#F08078` | Delete |

Safe uses `--accent`, and Keep uses `--muted`. Ratings always show an icon and a word, never color alone.

Disk strip segments: build output `#C08A2B`, registry `#2E8C85`, git `#6E8B4E`, toolchains `#4A7BA6`.

### 5.3 Type and spacing
- **Interface:** IBM Plex Sans (bundled)
- **Paths:** IBM Plex Mono
- **Sizes:** 12, 14, 16, 20, 32 px
- **Spacing:** multiples of 4 px
- **Corners:** 4 px on controls, 8 px on dialogs
- Right-align sizes and use tabular figures

### 5.4 Main screen
```text
+---------+-------------------------------------------------------+
| Overview|  84.2 GB used by Rust              [Scan] [Free space]|
| Projects|  [#########build#########|##registry##|git|toolchain] |
| Cache   +------------------------------------+------------------+
| Tools   |  Search...        Filter  Sort     | my-app           |
| History |  [ ] Project   Size  Used   Safety | 12.4 GB          |
| Settings|  [x] my-app  12.4 GB  3 mo   Slow  | debug    9.1 GB  |
|         |  [ ] tools    2.1 GB  today  In use| release  3.3 GB  |
|         +------------------------------------+ Rescue 2 files   |
|         |  1 selected, 12.4 GB     [Preview] |                  |
+---------+------------------------------------+------------------+
```

### 5.5 Screens
| Screen | Contents |
|---|---|
| First run | Pick folders, explain that scanning changes nothing |
| Overview | Total, disk strip, biggest and stalest projects |
| Projects | Table with a detail panel |
| Cache | Cache folders with ratings and plain explanations |
| Tools | Toolchains and targets |
| Preview dialog | Paths, sizes, warnings, button reading "Delete 12.4 GB" |
| History | Past cleanups and failures |
| Settings | Roots, exclusions, theme, deletion method |

### 5.6 States and access
- Empty: "No Rust projects in these folders. Add another folder."
- Scanning: rows appear as found, with a Cancel button.
- Error: name the path, the reason and the next step.
- Full keyboard use: arrows move, Space selects, Enter opens, Ctrl+F searches.
- Visible focus, WCAG AA contrast, reduced motion respected.
- Below 1000 px wide, the detail panel becomes a drawer and the sidebar shows icons.

---

## 6. Milestones

| # | Milestone | Done when |
|---|---|---|
| 0 | Setup | Workspace builds, CI runs tests on Windows, Linux and macOS |
| 1 | Discovery | CLI finds every fixture case and nothing else |
| 2 | Sizing and rating | Totals are checked against the OS, and scans can be cancelled |
| 3 | Safe deletion | All safety tests pass |
| 4 | UI, read only | Scan, table, detail panel and both themes work |
| 5 | UI cleaning | Preview, delete, rescue and history work |
| 6 | Cache screen | Every folder rated, protected files can't be selected |
| 7 | Release | Installers built and tested on a clean machine |

---

## 7. Testing
- **Fixtures:** plain crate, workspace, Tauri app, custom target folder, shared target, orphan, Maven `target`, junction pointing outside, very long paths, non-English names.
- **Safety tests:** assert that files outside the plan still exist after every deletion test.
- **Races:** change or lock a folder between preview and delete.
- **Performance:** measure a tree with 100+ projects and set budgets from the result.

## 8. Release
- MSI or NSIS installer for Windows first, then `.dmg` and AppImage
- Code signing, to reduce Windows SmartScreen warnings
- GitHub Releases, with signed updates through the Tauri updater

## 9. Risks
| Risk | Response |
|---|---|
| Deleting the wrong folder | Rules in 3.2, preview, tests |
| Cargo changes its cache layout | Treat unknown folders as Keep |
| Slow scans | Parallel walking, cached sizes, exclusions |
| Sizes differ from real space freed | Label as estimates, account for hard links |

## 10. Open decisions
- Final name
- Svelte, or another UI framework you know better
- Windows only for the first release, or all three systems
- Free and open source, or paid