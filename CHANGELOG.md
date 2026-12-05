# Changelog

All notable changes to **UndoItLinux** are documented in this file.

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
