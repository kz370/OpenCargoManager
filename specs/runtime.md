# OpenCargoManager — Specs Runtime Status

Files to Process: 47
Files Processed: 47

## Log
- 2026-12-27: Initialized `specs/` baseline covering Phases 1–4, incremental update-in-place rescanning, frameless UI, system tray, `notify` watcher, Inno Setup installer, release scripts, root GitHub Pages site, and tag/manual workflows (47/47 files cataloged).
- 2026-12-27: Fixed UI freezes by moving heavy/DB Tauri commands to `async` `spawn_blocking`, adding 4 s debounce + 10 s cooldown + lock-skip to watcher, enabling SQLite `busy_timeout = 5000` / `synchronous = NORMAL`, batching `scan:item` via `requestAnimationFrame`, debouncing `watch:updated`, throttling `scan:progress`, and removing heavy CSS blur / `background-attachment: fixed` (47/47 files processed).
- 2026-12-27: Set window size to `1240×780` (min `1120×680`) and fixed-layout `ProjectsView` table (`overflow-x: hidden`) to prevent horizontal scrolling (47/47 files processed).
- 2026-12-27: Disabled default WebView context menu globally (outside text inputs), added custom right-click project menu (Open, Select, Pin, Hide, Exclude, Refresh, Copy path), persisted `hidden`/`excluded` in `project_settings`, added `refresh_project` IPC command, and added 5 tabs (`All`, `In use`, `Clean`, `Hidden`, `Excluded`) on Projects page (47/47 files processed).
- 2026-12-27: Added Open project folder, Open in terminal, Open with editor (auto-detected + customizable + hideable in Settings), Quick clean incremental (via PreviewDialog), Rescue artifacts, and Copy project path to the right-click menu; resolves Tauri `src-tauri/` projects up to the true app root folder (47/47 files processed).
- 2026-12-27: Added Windows Explorer-style multi-select to `ProjectsView` (checkboxes with Select All header, Shift+click range, Ctrl+click toggle) and a dedicated multi-project right-click menu (Quick clean incremental, Select outputs, Pin/Unpin, Hide/Unhide, Exclude/Restore, Refresh, Clear) excluding single-project actions (47/47 files processed).
- 2026-12-27: Persisted active nav tab (`ocm-active-tab`) and active Projects sub-tab (`ocm-projects-tab`) in `localStorage` so refreshing/reloading always stays on the same page (47/47 files processed).
