# Changelog

All notable changes to **UndoItLinux** are documented in this file.

---

## [1.0.5] — 2026-12-06

### 🇷🇺 Исправления
- **Открытие внешних ссылок в AppImage / KDE Plasma:** команда `open_external_url` теперь очищает все переменные окружения AppImage/GTK/Qt (`GTK_PATH`, `GTK_EXE_PREFIX`, `GTK_IM_MODULE_FILE`, `GSETTINGS_SCHEMA_DIR`, `GDK_PIXBUF_MODULEDIR`, `QT_PLUGIN_PATH`, `QML2_IMPORT_PATH`, `APPDIR`, `APPIMAGE`, а также пути `/tmp/.mount_*` из `PATH` и `XDG_DATA_DIRS`), проверяет код возврата запуска и использует цепочку `gio open` → `xdg-open` → `kde-open` → `kioclient exec`.

### 🇬🇧 Fixes
- **External Links in AppImage / KDE Plasma:** `open_external_url` now strips all AppImage/GTK/Qt environment overrides (including `/tmp/.mount_*` entries from `PATH` and `XDG_DATA_DIRS`), verifies launcher exit status, and falls back across `gio open` → `xdg-open` → `kde-open` → `kioclient exec`.

---

## [1.0.4] — 2026-12-05

### 🇷🇺 Исправления интеграции с Linux
- **Контекстное меню Dolphin (KDE Plasma 6 / KIO 6):** файлу `~/.local/share/kio/servicemenus/undoit-linux.desktop` теперь автоматически выставляются права `0o755` (`+x`), устраняя ошибку «У вас нет доступа для запуска этого файла».
- **Ссылки во вкладке «О программе»:** добавлена команда `open_external_url`, запускающая `xdg-open` с очисткой переменных окружения AppImage (`LD_LIBRARY_PATH`, `LD_PRELOAD`, `GIO_MODULE_DIR`, `GDK_PIXBUF_MODULE_FILE`), чтобы внешние ссылки надёжно открывались в системном браузере.

### 🇬🇧 Linux Integration Fixes
- **Dolphin Service Menu (KDE Plasma 6 / KIO 6):** `~/.local/share/kio/servicemenus/undoit-linux.desktop` is now created with `0o755` (`+x`) permissions to prevent permission errors when launching from Dolphin.
- **About Tab External Links:** Added `open_external_url` Tauri command that invokes `xdg-open` with AppImage library environment variables cleared (`LD_LIBRARY_PATH`, `LD_PRELOAD`, `GIO_MODULE_DIR`, `GDK_PIXBUF_MODULE_FILE`) so links open reliably in the host browser.

---

## [1.0.3] — 2026-12-05

### 🇷🇺 Исправления CI/CD
- Исправлена публикация `.AppImage` и `.deb` из вложенных каталогов артефактов в шаге `publish-release` (теперь в релизе публикуются все 4 файла: `.AppImage`, `.rpm`, `.deb`, `.tar.gz`).

### 🇬🇧 CI/CD Fixes
- Fixed `publish-release` asset flattening so `.AppImage` and `.deb` are attached alongside `.rpm` and `.tar.gz`.

---

## [1.0.2] — 2026-12-05

### 🇷🇺 Исправления сборки и релизов
- **Обновлён CI/CD релизов (`.github/workflows/release.yml`):**
  - **AppImage, `.deb` и Portable** теперь собираются на `ubuntu-24.04` (современный WebKitGTK 2.46+ / GCC 13 без конфликта ABI на новых дистрибутивах).
  - **Нативный `.rpm`** теперь собирается в официальном контейнере `fedora:latest` с системным `webkit2gtk4.1`.

### 🇬🇧 Build & Release Fixes
- **Upgraded Release CI (`.github/workflows/release.yml`):** Moved AppImage, `.deb`, and Portable builds to `ubuntu-24.04` and added a dedicated `fedora:latest` container job for native `.rpm` packages.

---

## [1.0.1] — 2026-12-05

### 🇷🇺 Новое и улучшения
- **Вкладка «О программе» и автообновления:**
  - Добавлена вкладка **ℹ️ О программе** в настройках с динамической версией приложения (`getVersion()`), ссылками на репозиторий, Issues, релизы и лицензию MIT.
  - Реализована проверка новых релизов на GitHub (`kobaltgit/UndoItLinux`) с фоновой проверкой при старте и раз в неделю (`notify-send`).
  - Добавлено скачивание `.rpm`, `.deb`, Portable (`.tar.gz`) и **самообновление с перезапуском** для запущенного `.AppImage`.
- **Улучшения плоского списка и дерева файлов:**
  - Единая панель фильтров (`>1`, сортировка `A–Z` / `Версии` / `Новые`) для обоих режимов отображения.
  - Группировка плоского списка по дате (*Сегодня / Вчера / На этой неделе / Ранее*) и по активности (*Частые / Активные / С правками / Без правок*).
  - 4-уровневая тепловая подсветка, полоска активности, индикатор свежести, размер файла и родительский путь в списке, контекстное меню ПКМ.
- **Автоматический `.gitignore` и исключения:**
  - Иерархическая поддержка `.gitignore` на всех уровнях дерева с тумблером, динамическим предпросмотром правил и очисткой БД.
  - Исключение файлов, расширений (`*.ext`) и папок прямо из контекстного меню ПКМ.
- **Исправления Linux / KDE Plasma:**
  - Исправлен контраст выпадающих списков `<select>` в WebKitGTK на тёмной теме.
  - Обновлены локализованные подписи автозапуска и контекстного меню Dolphin.

### 🇬🇧 New & Improved
- **About Tab & Auto-Updater:** Added **ℹ️ About** tab with dynamic app version, GitHub/Issues/Releases/License links, GitHub release checker, and one-click self-update for AppImage (plus `.rpm`, `.deb`, and `.tar.gz` downloads).
- **Tree & Flat List UX:** Unified `>1` filter and sorting (`A–Z` / `Versions` / `Recent`), date/activity grouping in flat mode, 4-tier version heatmap, recency dots, and right-click exclusion menu.
- **Hierarchical `.gitignore` Engine:** Automatic nested `.gitignore` matching with toggle, live rules preview, and DB purge.
- **WebKitGTK Fixes:** Fixed dark-theme `<select>` contrast and Linux/Dolphin localization labels.

---

## [1.0.0] — 2026-12-05

### 🇷🇺 Первый релиз UndoItLinux
- Нативный порт **Undoit** (Rust + Tauri v2 + Svelte 5) под Linux (Fedora / KDE Plasma / Wayland).
- Умный `inotify`-мониторинг с предварительной фильтрацией игнорируемых каталогов (`node_modules`, `.git`, `target` и др.).
- Интеграция с KDE Dolphin (Service Menu с поддержкой `APPIMAGE` и D-Bus `FileManager1.ShowItems`).
- Фикс рендеринга WebKitGTK под Wayland (`WEBKIT_DISABLE_DMABUF_RENDERER=1`).
- Автосборка `.AppImage`, `.rpm`, `.deb` и портативного `.tar.gz` через GitHub Actions.
