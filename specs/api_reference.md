# OpenCargoManager — API Reference

## Tauri IPC Commands (`app/src-tauri/src/lib.rs`)

### Settings & Environment
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `get_settings` | — | `AppSettings` | Theme, delete mode, tray, auto watch, startup, auto-clean config, Cargo/Rustup homes |
| `get_last_scan_at` | — | `number \| null` | Unix timestamp (seconds) of last completed scan |
| `set_theme` | `{ theme: string }` | `void` | `"system" \| "light" \| "dark"` |
| `set_delete_mode` | `{ mode: DeleteMode }` | `void` | `"permanent" \| "recycleBin"` |
| `set_first_run_complete` | `{ complete: boolean }` | `void` | Marks onboarding finished |
| `set_close_to_tray` | `{ enabled: boolean }` | `void` | Hides window to tray on close instead of exiting |
| `set_auto_watch` | `{ enabled: boolean }` | `void` | Starts or stops `notify` folder watcher immediately |
| `set_start_with_windows` | `{ enabled: boolean }` | `void` | Updates `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` on Windows (appends `--minimized` when `startMinimized` is enabled) |
| `set_start_minimized` | `{ enabled: boolean }` | `void` | Persists `start_minimized` and syncs the Windows startup entry if enabled |
| `set_data_dir` | `{ path: string }` | `AppSettings` | Sets user-facing data folder (default `<home>/OpenCargoManager`); drives default rescue base `<dataDir>/Rescued` |
| `set_rescue_settings` | `{ mode: string, baseDir: string }` | `AppSettings` | Sets rescue mode (`"base"` \| `"inProject"`) and optional base folder override |
| `get_default_rescue_dest` | `{ projectId: number }` | `string` | Computes default rescue path (`<base>/<slug>/<YYYY-MM-DD_HHmm>` or `<project>/rescue-artifacts`) |
| `get_rescue_folder_info` | — | `[string, number]` | Returns active rescue base path and total size in bytes |
| `preview_debug_profile` | `{ projectId?: number \| null, preset: DebugProfilePreset }` | `DebugProfilePreview` | Comment-preserving diff preview for workspace root `Cargo.toml` or global `CARGO_HOME/config.toml` |
| `apply_debug_profile` | `{ projectId?: number \| null, preset: DebugProfilePreset }` | `DebugProfileApplyResult` | Backs up original 3 keys in `profile_backups` and writes via `toml_edit` |
| `preview_restore_debug_profile` | `{ projectId?: number \| null }` | `DebugProfilePreview` | Computes selective restore diff and warns if managed keys were edited since apply |
| `restore_debug_profile` | `{ projectId?: number \| null }` | `DebugProfileApplyResult` | Restores only the 3 managed keys (removes created empty `config.toml`) |
| `has_debug_profile_backup` | `{ projectId?: number \| null }` | `boolean` | True when an undo backup exists for the resolved TOML file |
| `get_mcp_status` | — | `McpStatus` | Loopback MCP HTTP server state, URL, port, token, and bind error |
| `set_mcp_config` | `{ enabled: boolean, port: number }` | `McpStatus` | Starts/stops local `127.0.0.1` MCP server (port `1024..=65535`) |
| `regenerate_mcp_token` | — | `McpStatus` | Generates a fresh 256-bit Bearer token and restarts MCP server if running |
| `set_auto_clean_config` | `{ config: AutoCleanConfig }` | `void` | Enforces `idle_minutes >= 30` floor |
| `quit_app` | — | `void` | Exits the process cleanly |

### Scan Roots & Exclusions
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `list_scan_roots` | — | `ScanRoot[]` | Ordered by path |
| `add_scan_root` | `{ path: string }` | `ScanRoot` | Syncs live watcher |
| `remove_scan_root` | `{ id: number }` | `void` | Removes projects under root and syncs watcher |
| `set_scan_root_enabled` | `{ id: number, enabled: boolean }` | `void` | Syncs watcher |
| `list_exclusions` | — | `Exclusion[]` | Glob patterns skipped during discovery |
| `add_exclusion` | `{ pattern: string }` | `Exclusion` | Validated by `globset` on scan |
| `remove_exclusion` | `{ id: number }` | `void` | Removes pattern |

### Per-Project Rules & Auto Clean
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `list_project_settings` | — | `ProjectSettings[]` | Keyed by normalized path |
| `set_project_settings` | `{ settings: ProjectSettings }` | `ProjectSettings` | Persists `neverClean`, `hidden`, `excluded`, `sizeLimitEnabled`, `sizeLimitGb` across rescans |
| `refresh_project` | `{ path: string }` | `ProjectRecord \| null` | Refreshes one project immediately from disk |
| `list_editors` | — | `EditorEntry[]` | Auto-detected + custom editors with saved `hidden` flags |
| `save_editors` | `{ editors: EditorEntry[] }` | `EditorEntry[]` | Persists editor visibility & custom entries in SQLite |
| `open_folder` | `{ path: string }` | `void` | Opens project root in native file manager (direct spawn, no shell) |
| `open_in_terminal` | `{ path: string }` | `void` | Opens native terminal at project root (`wt.exe` / `cmd.exe` / OS terminal) |
| `open_in_editor` | `{ editorId: string, path: string }` | `void` | Launches registered editor by ID at project root (no arbitrary shell commands) |
| `evaluate_rules` | — | `RuleReport` | Dry-run only; never touches disk |
| `run_auto_clean` | `{ dryRun: boolean }` | `AutoCleanRunResult` | Routes through `build_plan` / `run_plan_with_source("automatic")` |

### Scanning, Queries & Cleaning
| Command | Arguments | Returns | Notes |
|---|---|---|---|
| `start_scan` | `{ roots?: string[] \| null, full?: boolean }` | `void` | Streams events; `full=false` skips unchanged targets |
| `scan_root` | `{ path: string, full?: boolean }` | `void` | Scans one folder and upserts in place |
| `cancel_scan` | — | `void` | Cancels cooperatively without pruning |
| `list_projects` | `{ filter?: ProjectFilter \| null }` | `ProjectRecord[]` | `#[serde(default)]` on filter |
| `list_cache_items` | — | `Item[]` | Global `CARGO_HOME` cache & protected entries |
| `list_toolchains` | — | `ToolchainInfo[]` | Via `rustup` |
| `get_breakdown` | `{ includeToolchains?: boolean }` | `DiskUsageBreakdown` | Powers disk strip |
| `build_plan` | `{ itemIds: number[] }` | `CleanPlan` | UI never sends raw paths |
| `run_plan` | `{ planId: number }` | `void` | Re-checks safety rules before deleting; streams `clean:progress` / `clean:item` / `clean:done` |
| `rescue_artifacts` | `{ projectId: number, dest: string }` | `RescueResult` | Copies `.exe`, `.msi`, `.dmg`, `.AppImage` without overwriting |
| `list_cleanup_history` | — | `CleanupHistoryRecord[]` | Includes `source` (`"manual"` \| `"automatic"`) |

## Tauri Events
- `scan:progress` (`ScanProgressEvent`)
- `scan:item` (`ProjectRecord`) — streamed during scans and watcher refreshes
- `scan:done` (`ScanDoneEvent`)
- `clean:progress` (`CleanProgressEvent`) — throttled live byte/file progress during deletion
- `clean:item` (`CleanEntryResult`)
- `clean:done` (`CleanupSummary`)
- `watch:updated` (`void`) — emitted after debounced watcher or scheduler updates
- `cache:updated` (`void`) — emitted after cache items upsert in place
- `auto:done` (`AutoCleanRunResult`) — emitted after automatic cleanup runs

## CLI Subcommands (`ocmc` / `ocmc.exe`, `crates/cli/src/main.rs`)
- `ocmc scan [roots...] [--exclude <glob>] [--full] [--json]`
- `ocmc list [--query <q>] [--json]`
- `ocmc cache [--json]`
- `ocmc toolchains [--json]`
- `ocmc clean <item_ids...> [--yes] [--json]`
- `ocmc auto [--dry-run] [--json]`
- `ocmc rescue <project_id> <dest> [--json]`
- `ocmc history [--json]`
- `ocmc mcp [--port <port>] [--token <token>] [--show-token]`

## MCP Endpoint (`POST http://127.0.0.1:<port>/mcp`, `crates/core/src/mcp.rs`)
- Auth: `Authorization: Bearer <token>` (constant-time check; `401` on missing/invalid token)
- Loopback-only `Host`/`Origin` enforcement (`403` otherwise); `GET /health` returns status without secrets
- Tools: `list_projects`, `list_cache_items`, `get_disk_breakdown`, `scan_projects`, `evaluate_rules`, `preview_clean`, `clean_items` (requires `confirm: true`), `list_toolchains`, `list_history`

Desktop app binary: `ocm.exe` (`app/src-tauri/Cargo.toml` `[[bin]] name = "ocm"`).
