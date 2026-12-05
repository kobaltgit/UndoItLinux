![UndoItLinux Banner](./banner.svg)

<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="UndoItLinux Logo" />
  <h1 align="center">UndoItLinux</h1>
  <strong>Локальная машина времени и непрерывное версионирование файлов для Linux (Fedora / KDE Plasma / Wayland) на Rust и Tauri v2.</strong><br/>
  <em>Local Time Machine & continuous file versioning for Linux built with Rust & Tauri v2.</em>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Platform-Linux%20(AppImage%20%7C%20RPM)-FCC624?logo=linux&logoColor=black" alt="Linux" />
  <img src="https://img.shields.io/badge/Desktop-KDE%20Plasma%20%7C%20Wayland-1D99F3?logo=kde" alt="KDE Plasma" />
  <img src="https://img.shields.io/badge/Rust-2021%20Edition-DEA584?logo=rust" alt="Rust 2021" />
  <img src="https://img.shields.io/badge/Tauri-v2.0-FFC131?logo=tauri" alt="Tauri v2" />
  <img src="https://img.shields.io/badge/Frontend-Svelte%205%20(Runes)-FF3E00?logo=svelte" alt="Svelte 5" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-blue.svg" alt="MIT License" /></a>
</p>

<p align="center">
  <a href="#-о-проекте">🇷🇺 Русский</a> • <a href="#-about-the-project">🇬🇧 English</a> • <a href="#-сборка-под-linux--build">🛠️ Сборка</a>
</p>

---

## 🇷🇺 О проекте

**UndoItLinux** — нативная Linux-версия локальной «машины времени» [Undoit](https://github.com/kobaltgit/undoit) из экосистемы **Kobalt Tools**. При каждом сохранении файла в отслеживаемых папках утилита автоматически создаёт компактный снимок (Zstandard + BLAKE3 CAS), позволяя в любой момент посмотреть визуальный или текстовый diff и откатить файл.

### 🎯 Возможности и особенности Linux-версии

- 🚀 **Ядро на Rust + умный `inotify`:** пропускает игнорируемые каталоги (`node_modules`, `.git`, `target`, `.venv`, и др.) *до* регистрации `inotify`-watch'ей, защищая от исчерпания лимита `max_user_watches`.
- 🌿 **Автоматический `.gitignore`:** динамически применяет `.gitignore` на всех уровнях иерархии проекта с тумблером и предпросмотром активных правил в настройках.
- 🌳 **Информативное дерево и список файлов:**
  - 4-уровневая тепловая подсветка по количеству версий (`1`, `2–4`, `5–15`, `16+`) и полоска активности.
  - Индикатор свежести (`<=30 мин` / `<=24 ч`), размер последней версии и родительский путь в плоском списке.
  - Прозрачные свёрнутые папки (`изм. / всего` + тепловой акцент).
  - Фильтр `>1` (только изменённые), сортировка (`A–Z`, `Версии`, `Новые`), группировка списка по дате/активности и контекстное меню ПКМ для мгновенного добавления файла/расширения/папки в исключения.
- 🖼️ **Визуальный и текстовый Diff:** шторка «До / После» и Zoom для изображений, постраничный diff для `.pdf`/`.ai`, построчный diff для `.docx` и исходного кода.
- 🐬 **Интеграция с Linux / KDE Plasma:**
  - Контекстное меню **Dolphin** (`~/.local/share/kio/servicemenus/undoit-linux.desktop`) с поддержкой `APPIMAGE`.
  - Подсветка файлов в файловом менеджере через D-Bus `org.freedesktop.FileManager1.ShowItems` (и фолбэк `xdg-open`).
  - XDG-пути (`~/.local/share/undoit-linux/`), single-instance IPC через `$XDG_RUNTIME_DIR` и автоматический фикс WebKitGTK DMA-BUF под Wayland.
- 📦 **AppImage без песочницы:** свободный доступ к любым локальным проектам и папкам пользователя.

---

## 🇬🇧 About the Project

**UndoItLinux** is the native Linux edition of [Undoit](https://github.com/kobaltgit/undoit) from **Kobalt Tools**, built with **Rust**, **Tauri v2**, and **Svelte 5**. Every time a file is saved in a watched folder, it stores a deduplicated snapshot using **BLAKE3 CAS + Zstandard** locally on your machine.

### Core Linux Enhancements
- **Smart `inotify` Watcher:** Pre-filters ignored directories (`node_modules`, `.git`, `target`, etc.) before registering `inotify` watches.
- **Hierarchical `.gitignore` Engine:** Automatically respects nested `.gitignore` files with a toggle, live rule preview, and one-click DB purge.
- **High-Signal Tree & Flat List UX:** 4-tier version heatmap, recency dots, relative activity bars, collapsed folder stats, date/activity grouping, and right-click context menu exclusions.
- **KDE Plasma / Wayland Ready:** Dolphin Service Menu integration (`APPIMAGE`-aware), D-Bus `FileManager1.ShowItems`, XDG directories, and Wayland WebKitGTK rendering fix.

---

## 🛠️ Сборка под Linux / Build

### Системные зависимости (Fedora)
```bash
sudo dnf install -y nodejs npm webkit2gtk4.1-devel libsoup3-devel gtk3-devel libayatana-appindicator-gtk3-devel librsvg2-devel openssl-devel fuse-libs
```

### Команды разработки и сборки AppImage
```bash
# 1. Установка зависимостей фронтенда
npm install

# 2. Запуск в режиме разработки
npm run tauri dev

# 3. Сборка AppImage (на Fedora рекомендуется NO_STRIP=true)
NO_STRIP=true APPIMAGE_EXTRACT_AND_RUN=1 npm run tauri build -- --bundles appimage
```

---

## 📄 Лицензия / License

Распространяется под лицензией **MIT**. Подробнее в файле [LICENSE](LICENSE).
