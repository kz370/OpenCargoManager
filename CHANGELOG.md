# Changelog

All notable changes to OpenCargoManager are documented in this file.
Release notes for each version also live under `release-notes/v<version>.md`.

## [0.1.0] — 2026-12-27

### Added
- Smart project, workspace, Tauri (including nested workspace), shared target, orphan, and global Cargo cache discovery with auto-watch.
- Honest safety ratings (`Safe`, `Slow rebuild`, `Needs internet`, `Keep`) with in-use lock and running-executable protection.
- Grouped removal preview dialog with relative paths, warnings, progress bar, and permanent or Recycle Bin deletion.
- Artifact rescue with default destination (`<dataDir>/Rescued/<project>/<timestamp>/` or `<project>/rescue-artifacts`), profile/target preservation, and overwrite protection.
- Opt-in auto clean and per-project size limits with "never clean" pins, 30-minute idle floor, and dry-run preview.
- Incremental in-place rescans preserving IDs, selection, filters, sort order, and scroll position.
- Reduce debug size helper (`Balanced` / `Smallest` presets) with exact diff preview, backup, and restore.
- Frameless desktop UI (`ocm.exe`) with system tray, Start with Windows / Start minimized, Light/Dark/System themes + sidebar toggle, fixed page headers, grouped color-coded badges, grouped buttons, and themed window-clamped tooltips.
- Right-click menu with multi-select, `Clean ▸`, `Open with editor ▸`, and `Commands ▸` (`Run Tauri dev`, `Cargo Tauri dev`, build, test, clippy, rebuild, clean).
- Standalone CLI (`ocmc.exe`) and built-in loopback HTTP MCP server with Bearer token.
- Windows x64 Inno Setup admin installer (`OpenCargoManager-0.1.0-setup.exe`), portable archive (`OpenCargoManager-0.1.0-portable-win-x64.zip`), distinct icons for app/CLI/installer, and `SHA256SUMS.txt`.
