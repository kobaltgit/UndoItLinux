# UndoItLinux Constitution

## Core Principles

1. **100% Local & Private:** Zero telemetry, zero cloud sync, zero external network calls at runtime. All metadata (SQLite) and deduplicated snapshots (BLAKE3 CAS + Zstandard) reside strictly under `$XDG_DATA_HOME/undoit-linux` (default `~/.local/share/undoit-linux`).
2. **Linux-Native & XDG-Compliant:** Follow XDG Base Directory specifications (`ProjectDirs`), case-sensitive filesystem semantics, Unix file-permission preservation (`st_mode`), and Wayland/KDE Plasma desktop standards (`xdg-open`, D-Bus `org.freedesktop.FileManager1.ShowItems`, Dolphin Service Menus).
3. **`inotify` Watch Safety:** Never blindly register recursive watches on ignored directories (`node_modules`, `.git`, `target`, `.venv`, `.cache`). Filter directories before registering `inotify` watches and handle `ENOSPC` gracefully.
4. **AppImage-First Portability:** Resolve executable paths via `APPIMAGE` env var before `current_exe()` so autostart and Dolphin Service Menus remain valid across mounts.
5. **High-Signal File Tree UX:** Make file history immediately scannable via version-count heatmaps, relative activity bars, transparent collapsed folders, recency indicators, and quick filters/sorting.
