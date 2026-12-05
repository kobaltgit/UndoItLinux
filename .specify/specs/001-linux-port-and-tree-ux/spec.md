# Feature Specification: 001 — Linux Port & Informative File Tree UX

## Summary
Port `Undoit` v2.1.1 (Rust + Tauri v2 + Svelte 5) to Fedora / Linux (KDE Plasma / Wayland) as `UndoItLinux`, packageable as an `.AppImage`, and upgrade the file tree sidebar for fast visual navigation of file history.

## Functional Requirements

### FR-1: Linux Core Port (`src-tauri`)
- **FR-1.1:** Remove Windows-only `winreg` dependency from non-Windows builds.
- **FR-1.2:** Replace `open` in `commands.rs` with `xdg-open` for opening historical snapshots in external apps, and D-Bus `org.freedesktop.FileManager1.ShowItems` (with `xdg-open` parent fallback) for highlighting files in Dolphin/file managers.
- **FR-1.3:** Implement single-instance IPC in `single_instance.rs` using a Unix Domain Socket in `$XDG_RUNTIME_DIR` (or `ProjectDirs` fallback) and focus the window via Tauri `unminimize()` + `set_focus()`.
- **FR-1.4:** Implement KDE Dolphin Service Menu toggle in `explorer_integration.rs` writing/removing `~/.local/share/kio/servicemenus/undoit.desktop`, resolving the binary path via `APPIMAGE` env var first.
- **FR-1.5:** Optimize `watcher.rs` for Linux `inotify`: skip ignored directories before registering `NonRecursive` watches, and surface `ENOSPC` watch-limit warnings cleanly.
- **FR-1.6:** Preserve Unix file permissions (`mode`) in `db.rs` / `storage.rs` on snapshot and restore.
- **FR-1.7:** Configure `tauri.conf.json` for Linux bundling (`appimage`, `rpm`).

### FR-2: Informative File Tree UX (`src/`)
- **FR-2.1:** Case-sensitive path matching in `treeUtils.ts` on Linux.
- **FR-2.2:** 4-tier version heatmap (`1`, `2–4`, `5–15`, `16+`) with left accent bar, subtle row tint, colored badge, and a `2px` bottom heat-bar scaled by `version_count / maxVersionsInTree`.
- **FR-2.3:** Folder aggregation (`modifiedCount`, `maxChildVersions`, `latestUpdatedAt`) reflected on collapsed folders with left accent and `modifiedCount / fileCount` badge.
- **FR-2.4:** Recency dot for files and parent folders updated within 30 minutes (bright) or 24 hours (dim).
- **FR-2.5:** Quick tree controls: `Only modified (>1)` filter toggle, `Expand active` action, and sort mode (`A–Z`, `Versions`, `Recent`), plus `latest_size` display in file rows.
