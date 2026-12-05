<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getVersion } from "@tauri-apps/api/app";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { enable as enableAutostart, disable as disableAutostart, isEnabled as isAutostartEnabled } from "@tauri-apps/plugin-autostart";
  import {
    isVisualDocument,
    isPdfOrAi,
    isDocx,
    renderPdfToDataUrl
  } from "$lib/pdfRenderer";
  import { t, locale, setLocale, type Locale } from "$lib/i18n";
  import {
    buildFileTree,
    filterTree,
    getAllFolderIds,
    getActiveFolderIds,
    getMaxVersionsInTree,
    getVersionHeatTier,
    getRecencyLevel,
    normalizePath,
    type TreeNode,
    type TreeSortMode
  } from "$lib/treeUtils";

  interface TrackedFile {
    id: number;
    original_path: string;
    filename: string;
    folder_id: number | null;
    is_active: boolean;
    updated_at: string;
    version_count: number;
    latest_size: number;
  }

  interface FileVersion {
    id: number;
    file_id: number;
    timestamp: string;
    hash: string;
    file_size: number;
    compressed_size: number;
  }

  interface DiffLine {
    tag: "insert" | "delete" | "equal";
    old_line_num: number | null;
    new_line_num: number | null;
    text: string;
  }

  interface DiffResult {
    lines: DiffLine[];
    additions: number;
    deletions: number;
    is_binary: boolean;
  }

  interface StorageStats {
    total_versions: number;
    total_files: number;
    total_original_bytes: number;
    total_compressed_bytes: number;
    saved_ratio: number;
  }

  interface WatchedFolder {
    id: number;
    path: string;
    created_at: string;
  }

  interface UpdateCheckResult {
    has_update: boolean;
    current_version: string;
    latest_version: string;
    release_url: string;
    appimage_url: string | null;
    rpm_url: string | null;
    deb_url: string | null;
    portable_url: string | null;
    is_running_appimage: boolean;
    release_notes: string;
    published_at: string;
  }

  interface AppSettings {
    retention_days: number;
    max_versions_per_file: number;
    max_storage_mb: number;
    ignore_patterns: string[];
    respect_gitignore: boolean;
    auto_check_updates: boolean;
    last_update_check_time?: number;
    theme: string;
    autostart: boolean;
    minimize_to_tray: boolean;
    language: string;
  }

  let files = $state<TrackedFile[]>([]);
  let fileViewMode = $state<"tree" | "flat">("tree");
  let onlyModifiedFiles = $state<boolean>(false);
  let treeSortMode = $state<TreeSortMode>("name");
  let flatGroupingEnabled = $state<boolean>(true);
  let expandedFolders = $state<Set<string>>(new Set());
  let selectedFile = $state<TrackedFile | null>(null);
  let versions = $state<FileVersion[]>([]);
  let selectedVersionIndex = $state<number>(0);
  let diff = $state<DiffResult | null>(null);
  let textContent = $state<string>("");
  let activeTab = $state<"diff" | "content">("diff");
  let compareMode = $state<"current" | "previous">("current");
  let searchQuery = $state<string>("");
  let stats = $state<StorageStats | null>(null);
  let showSettings = $state<boolean>(false);
  let settingsTab = $state<"folders" | "retention" | "ignores" | "system" | "about">("folders");
  let appVersion = $state<string>("1.0.0");
  let updateResult = $state<UpdateCheckResult | null>(null);
  let isCheckingUpdates = $state<boolean>(false);
  let isDownloadingUpdate = $state<boolean>(false);
  let updateError = $state<string | null>(null);
  let watchedFolders = $state<WatchedFolder[]>([]);
  let newFolderPath = $state<string>("");
  let newIgnorePattern = $state<string>("");
  let isPaused = $state<boolean>(false);
  let toastMessage = $state<string | null>(null);
  let isRestoring = $state<boolean>(false);
  let isPruning = $state<boolean>(false);
  let explorerContextMenu = $state<boolean>(false);
  let treeContextMenu = $state<{ x: number; y: number; node: TreeNode } | null>(null);
  let activeGitignoreGroups = $state<{ source: string; rules: string[] }[]>([]);

  // Image & Binary visualizer state
  let versionImageDataUrl = $state<string | null>(null);
  let compareImageDataUrl = $state<string | null>(null);
  let imageDiffMode = $state<"slider" | "side-by-side">("slider");
  let sliderPos = $state<number>(50);
  let imageZoom = $state<number>(1);
  let isImageLoading = $state<boolean>(false);
  let pdfPage = $state<number>(1);
  let pdfTotalPages = $state<number>(1);

  function isImage(filename: string | undefined): boolean {
    return isVisualDocument(filename);
  }

  let settings = $state<AppSettings>({
    retention_days: 30,
    max_versions_per_file: 50,
    max_storage_mb: 2048,
    ignore_patterns: ["*.tmp", "*.log", "node_modules", "target", ".venv", ".git", "build", "dist"],
    respect_gitignore: true,
    auto_check_updates: true,
    theme: "dark",
    autostart: false,
    minimize_to_tray: true,
    language: "ru",
  });

  async function handleCheckUpdates(force = true) {
    if (isCheckingUpdates) return;
    isCheckingUpdates = true;
    updateError = null;
    try {
      updateResult = await invoke<UpdateCheckResult>("check_for_updates", { force });
    } catch (e) {
      updateError = `${e}`;
    } finally {
      isCheckingUpdates = false;
    }
  }

  async function handleDownloadUpdate(url: string, kind: string) {
    if (isDownloadingUpdate) return;
    isDownloadingUpdate = true;
    try {
      const res = await invoke<string>("download_and_apply_update", { url, kind });
      showToast(
        kind === "appimage-self"
          ? res
          : ($locale === "ru" ? `Скачано в ${res}` : `Downloaded to ${res}`)
      );
    } catch (e) {
      showToast(`${e}`);
    } finally {
      isDownloadingUpdate = false;
    }
  }

  async function toggleAutoCheckUpdates() {
    settings.auto_check_updates = !settings.auto_check_updates;
    await invoke("save_settings", { settings });
  }

  async function openExternalLink(url: string) {
    try {
      await invoke("open_external_url", { url });
    } catch {
      try {
        await openUrl(url);
      } catch (e) {
        showToast(`${e}`);
      }
    }
  }

  function openTreeContextMenu(e: MouseEvent, node: TreeNode) {
    e.preventDefault();
    e.stopPropagation();
    const menuWidth = 230;
    const menuHeight = 190;
    const x = Math.min(e.clientX, window.innerWidth - menuWidth - 8);
    const y = Math.min(e.clientY, window.innerHeight - menuHeight - 8);
    treeContextMenu = { x: Math.max(8, x), y: Math.max(8, y), node };
  }

  function closeTreeContextMenu() {
    treeContextMenu = null;
  }

  async function excludePatternFromTree(pattern: string) {
    closeTreeContextMenu();
    try {
      const removed = await invoke<number>("add_ignore_pattern", {
        pattern,
        purgeExisting: true,
      });
      settings = await invoke<AppSettings>("get_settings");
      if (selectedFile && (selectedFile.original_path === pattern || selectedFile.original_path.startsWith(pattern + "/"))) {
        selectedFile = null;
      }
      await loadFiles();
      await loadStats();
      showToast(
        $locale === "ru"
          ? `Добавлено в исключения: ${pattern}${removed > 0 ? ` (убрано файлов: ${removed})` : ""}`
          : `Excluded: ${pattern}${removed > 0 ? ` (removed files: ${removed})` : ""}`
      );
    } catch (e) {
      showToast(`Ошибка: ${e}`);
    }
  }

  async function importGitignoreFromTree(folderPath: string) {
    closeTreeContextMenu();
    try {
      const res = await invoke<{ added: number; removed_files: number }>("import_gitignore_patterns", {
        folderPath,
        purgeExisting: true,
      });
      settings = await invoke<AppSettings>("get_settings");
      await loadFiles();
      await loadStats();
      showToast(
        $locale === "ru"
          ? `Из .gitignore добавлено правил: ${res.added}, убрано файлов: ${res.removed_files}`
          : `Imported ${res.added} rules from .gitignore, removed ${res.removed_files} files`
      );
    } catch (e) {
      showToast(`${e}`);
    }
  }

  async function purgeIgnoredFiles() {
    try {
      const removed = await invoke<number>("purge_ignored_files");
      await loadFiles();
      await loadStats();
      showToast(
        $locale === "ru"
          ? `Очищено файлов по исключениям: ${removed}`
          : `Purged ${removed} ignored files`
      );
    } catch (e) {
      showToast(`Ошибка: ${e}`);
    }
  }

  async function loadActiveGitignoreRules() {
    if (!settings.respect_gitignore) {
      activeGitignoreGroups = [];
      return;
    }
    try {
      activeGitignoreGroups = await invoke<{ source: string; rules: string[] }[]>("get_active_gitignore_rules");
    } catch {
      activeGitignoreGroups = [];
    }
  }

  async function toggleRespectGitignore() {
    settings.respect_gitignore = !settings.respect_gitignore;
    await invoke("save_settings", { settings });
    await loadActiveGitignoreRules();
    showToast(
      $locale === "ru"
        ? settings.respect_gitignore
          ? "Учёт .gitignore включён"
          : "Учёт .gitignore выключен"
        : settings.respect_gitignore
          ? ".gitignore auto-exclusion enabled"
          : ".gitignore auto-exclusion disabled"
    );
  }

  async function toggleExplorerContextMenu() {
    try {
      explorerContextMenu = await invoke<boolean>("set_explorer_context_menu", { enabled: explorerContextMenu });
      showToast(explorerContextMenu ? $t("contextMenuAdded") : $t("contextMenuRemoved"));
    } catch (e) {
      alert($t("contextMenuError") + ": " + e);
    }
  }

  function openFlatFileContextMenu(e: MouseEvent, file: TrackedFile) {
    openTreeContextMenu(e, {
      id: `file:${file.id}`,
      name: file.filename,
      path: normalizePath(file.original_path),
      type: "file",
      file,
      children: [],
      fileCount: 1,
      versionCount: file.version_count,
      modifiedCount: file.version_count > 1 ? 1 : 0,
      maxChildVersions: file.version_count,
      latestUpdatedAt: file.updated_at,
      depth: 0,
    });
  }

  function getShortParentDir(fullPath: string): string {
    const norm = normalizePath(fullPath);
    for (const wf of watchedFolders) {
      const wfNorm = normalizePath(wf.path);
      if (norm.startsWith(wfNorm + "/")) {
        const rel = norm.slice(wfNorm.length + 1);
        const idx = rel.lastIndexOf("/");
        return idx > 0 ? rel.slice(0, idx) : "";
      }
    }
    const idx = norm.lastIndexOf("/");
    if (idx <= 0) return "";
    const parent = norm.slice(0, idx);
    const pIdx = parent.lastIndexOf("/");
    return pIdx !== -1 ? parent.slice(pIdx + 1) : parent;
  }

  let filteredFiles = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    const list = files.filter((f) => {
      if (onlyModifiedFiles && f.version_count <= 1) return false;
      if (!q) return true;
      return (
        f.filename.toLowerCase().includes(q) ||
        f.original_path.toLowerCase().includes(q)
      );
    });

    const sorted = [...list];
    sorted.sort((a, b) => {
      if (treeSortMode === "versions") {
        if (b.version_count !== a.version_count) return b.version_count - a.version_count;
      } else if (treeSortMode === "recent") {
        const aMs = Date.parse(a.updated_at || "") || 0;
        const bMs = Date.parse(b.updated_at || "") || 0;
        if (bMs !== aMs) return bMs - aMs;
      }
      return a.filename.localeCompare(b.filename, undefined, { sensitivity: "base", numeric: true });
    });
    return sorted;
  });

  let maxVersionsInFlat = $derived(
    filteredFiles.reduce((m, f) => (f.version_count > m ? f.version_count : m), 1)
  );

  let groupedFlatFiles = $derived.by(() => {
    if (!flatGroupingEnabled) {
      return [{ id: "all", label: "", files: filteredFiles }];
    }

    if (treeSortMode === "versions") {
      const buckets: Record<string, { label: string; files: TrackedFile[] }> = {
        hot: { label: $locale === "ru" ? "🔥 Частые (16+)" : "🔥 Hot (16+)", files: [] },
        active: { label: $locale === "ru" ? "⚡ Активные (5–15)" : "⚡ Active (5–15)", files: [] },
        edited: { label: $locale === "ru" ? "🔹 С правками (2–4)" : "🔹 Modified (2–4)", files: [] },
        base: { label: $locale === "ru" ? "📄 Без правок (1)" : "📄 Unchanged (1)", files: [] },
      };
      for (const f of filteredFiles) {
        const tier = getVersionHeatTier(f.version_count);
        if (tier === 3) buckets.hot.files.push(f);
        else if (tier === 2) buckets.active.files.push(f);
        else if (tier === 1) buckets.edited.files.push(f);
        else buckets.base.files.push(f);
      }
      return Object.entries(buckets)
        .filter(([, b]) => b.files.length > 0)
        .map(([id, b]) => ({ id, label: b.label, files: b.files }));
    }

    const now = new Date();
    const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const startOfYesterday = startOfToday - 24 * 60 * 60 * 1000;
    const startOfWeek = startOfToday - 6 * 24 * 60 * 60 * 1000;

    const buckets: Record<string, { label: string; files: TrackedFile[] }> = {
      today: { label: $locale === "ru" ? "🕒 Сегодня" : "🕒 Today", files: [] },
      yesterday: { label: $locale === "ru" ? "📅 Вчера" : "📅 Yesterday", files: [] },
      week: { label: $locale === "ru" ? "📆 На этой неделе" : "📆 This week", files: [] },
      older: { label: $locale === "ru" ? "🗂 Ранее" : "🗂 Earlier", files: [] },
    };

    for (const f of filteredFiles) {
      const ts = Date.parse(f.updated_at || "") || 0;
      if (ts >= startOfToday) buckets.today.files.push(f);
      else if (ts >= startOfYesterday) buckets.yesterday.files.push(f);
      else if (ts >= startOfWeek) buckets.week.files.push(f);
      else buckets.older.files.push(f);
    }

    return Object.entries(buckets)
      .filter(([, b]) => b.files.length > 0)
      .map(([id, b]) => ({ id, label: b.label, files: b.files }));
  });

  let rawFileTree = $derived(
    buildFileTree(files, watchedFolders, $t("otherFiles"))
  );

  let treeFilterResult = $derived(
    filterTree(rawFileTree, searchQuery, onlyModifiedFiles, treeSortMode)
  );

  let displayTree = $derived(treeFilterResult.nodes);
  let maxVersionsInTree = $derived(getMaxVersionsInTree(displayTree));

  let effectiveExpandedFolders = $derived(
    searchQuery.trim()
      ? new Set([...expandedFolders, ...treeFilterResult.autoExpandIds])
      : expandedFolders
  );

  function toggleFolder(folderId: string) {
    const next = new Set(expandedFolders);
    if (next.has(folderId)) {
      next.delete(folderId);
    } else {
      next.add(folderId);
    }
    expandedFolders = next;
    try {
      localStorage.setItem("undoit_expanded_folders", JSON.stringify(Array.from(next)));
    } catch {}
  }

  function expandAllFolders() {
    const allIds = getAllFolderIds(displayTree);
    expandedFolders = new Set(allIds);
    try {
      localStorage.setItem("undoit_expanded_folders", JSON.stringify(allIds));
    } catch {}
  }

  function expandActiveFolders() {
    const activeIds = getActiveFolderIds(displayTree);
    expandedFolders = new Set(activeIds);
    try {
      localStorage.setItem("undoit_expanded_folders", JSON.stringify(activeIds));
    } catch {}
  }

  function cycleTreeSortMode() {
    if (treeSortMode === "name") treeSortMode = "versions";
    else if (treeSortMode === "versions") treeSortMode = "recent";
    else treeSortMode = "name";
  }

  function collapseAllFolders() {
    expandedFolders = new Set();
    try {
      localStorage.setItem("undoit_expanded_folders", "[]");
    } catch {}
  }

  function setFileViewMode(mode: "tree" | "flat") {
    fileViewMode = mode;
    try {
      localStorage.setItem("undoit_file_view_mode", mode);
    } catch {}
  }

  function expandAncestorsForFile(file: TrackedFile) {
    const normFilePath = normalizePath(file.original_path).toLowerCase();
    const toAdd: string[] = [];
    function scan(nodes: TreeNode[]) {
      for (const n of nodes) {
        if (n.type === "folder") {
          if (n.id === "folder:__other__" || normFilePath.startsWith(n.path.toLowerCase() + "/")) {
            toAdd.push(n.id);
            scan(n.children);
          }
        }
      }
    }
    scan(rawFileTree);
    if (toAdd.length > 0) {
      const next = new Set([...expandedFolders, ...toAdd]);
      expandedFolders = next;
      try {
        localStorage.setItem("undoit_expanded_folders", JSON.stringify(Array.from(next)));
      } catch {}
    }
  }

  let currentVersion = $derived(
    versions.length > 0 && selectedVersionIndex >= 0 && selectedVersionIndex < versions.length
      ? versions[selectedVersionIndex]
      : null
  );

  function showToast(msg: string) {
    toastMessage = msg;
    setTimeout(() => {
      if (toastMessage === msg) toastMessage = null;
    }, 3500);
  }

  function formatBytes(bytes: number): string {
    if (!bytes || bytes === 0) return "0 B";
    const k = 1024;
    const sizes = ["B", "KB", "MB", "GB", "TB"];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + " " + sizes[i];
  }

  function formatRelativeDate(isoStr: string): string {
    try {
      const date = new Date(isoStr);
      const now = new Date();
      const diffMs = now.getTime() - date.getTime();
      const diffSec = Math.floor(diffMs / 1000);
      const diffMin = Math.floor(diffSec / 60);
      const diffHours = Math.floor(diffMin / 60);
      const diffDays = Math.floor(diffHours / 24);

      if (diffSec < 60) return $t("timeAgoJustNow");
      if (diffMin < 60) return `${diffMin} ${$t("timeAgoMinutes")}`;
      if (diffHours < 24) return `${diffHours} ${$t("timeAgoHours")}`;
      if (diffDays === 1) return $t("timeAgoYesterday");
      if (diffDays < 7) return `${diffDays} ${$t("timeAgoDays")}`;
      return date.toLocaleDateString($locale === "ru" ? "ru-RU" : "en-US", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
    } catch {
      return isoStr;
    }
  }

  async function loadFiles() {
    try {
      files = await invoke<TrackedFile[]>("get_tracked_files");
    } catch (e) {
      console.error(e);
    }
  }

  async function loadStats() {
    try {
      stats = await invoke<StorageStats>("get_storage_stats");
    } catch (e) {
      console.error(e);
    }
  }

  async function loadWatchedFolders() {
    try {
      watchedFolders = await invoke<WatchedFolder[]>("get_watched_folders");
    } catch (e) {
      console.error(e);
    }
  }

  async function loadSettings() {
    try {
      settings = await invoke<AppSettings>("get_settings");
      if (settings.language === "ru" || settings.language === "en") {
        setLocale(settings.language as Locale);
      }
      // Check system autostart state
      try {
        const autostartActive = await isAutostartEnabled();
        settings.autostart = autostartActive;
      } catch (e) {
        console.warn("Autostart check failed:", e);
      }
      applyTheme(settings.theme);
    } catch (e) {
      console.error(e);
    }
  }

  async function handleLanguageChange() {
    if (settings.language === "ru" || settings.language === "en") {
      setLocale(settings.language as Locale);
    }
    await saveAppSettings();
    try {
      await invoke("set_language", { lang: settings.language });
    } catch (e) {
      console.warn("Tray language sync failed:", e);
    }
  }

  async function saveAppSettings() {
    try {
      await invoke("save_settings", { settings });
      // Handle autostart plugin
      try {
        if (settings.autostart) {
          await enableAutostart();
        } else {
          await disableAutostart();
        }
      } catch (e) {
        console.warn("Autostart update failed:", e);
      }
      applyTheme(settings.theme);
      showToast($t("settingsSaved"));
    } catch (e) {
      alert($t("settingsSaveError") + ": " + e);
    }
  }

  function applyTheme(themeName: string) {
    if (themeName === "light") {
      document.documentElement.setAttribute("data-theme", "light");
    } else {
      document.documentElement.removeAttribute("data-theme");
    }
  }

  async function selectFile(file: TrackedFile) {
    selectedFile = file;
    expandAncestorsForFile(file);
    selectedVersionIndex = 0;
    pdfPage = 1;
    pdfTotalPages = 1;
    try {
      versions = await invoke<FileVersion[]>("get_versions", { fileId: file.id });
      if (versions.length > 0) {
        await loadVersionPreview(0);
      }
    } catch (e) {
      console.error(e);
    }
  }

  async function changePdfPage(newPage: number) {
    if (newPage < 1 || newPage > pdfTotalPages) return;
    pdfPage = newPage;
    await loadVersionPreview(selectedVersionIndex);
  }

  async function openInExternalApp() {
    if (!currentVersion || !selectedFile) return;
    try {
      const isLatest = selectedVersionIndex === 0;
      const res: any = await invoke("open_version_in_external_app", {
        versionId: currentVersion.id,
        openCurrentIfLatest: isLatest
      });
      if (res && res.is_working_file) {
        showToast($locale === "ru"
          ? `Открыт рабочий файл: ${selectedFile.filename} (изменения отслеживаются)`
          : `Opened working file: ${selectedFile.filename} (changes are tracked)`);
      } else {
        alert($locale === "ru"
          ? `⚠️ Внимание: открыт архивный снимок только для чтения.\n\nПравки в этом файле не изменят рабочий документ на диске.\nЧтобы редактировать и продолжить работу с этой версией, используйте кнопку «⟲ Восстановить».`
          : `⚠️ Note: historical snapshot opened as read-only.\n\nEdits will not overwrite your working document on disk.\nTo continue working with this version, click "⟲ Restore".`);
      }
    } catch (e) {
      alert(($locale === "ru" ? "Ошибка открытия во внешнем приложении: " : "Error opening in external app: ") + e);
    }
  }

  async function loadVersionPreview(index: number) {
    selectedVersionIndex = index;
    const version = versions[index];
    if (!version || !selectedFile) return;

    if (isVisualDocument(selectedFile.filename)) {
      isImageLoading = true;
      try {
        if (isPdfOrAi(selectedFile.filename)) {
          // Render PDF or AI document with pdfjs-dist / XMP fallback
          const rawBytes = await invoke<number[]>("get_version_raw_bytes", {
            hash: version.hash,
          });
          const renderRes = await renderPdfToDataUrl(new Uint8Array(rawBytes), pdfPage, 1.5);
          versionImageDataUrl = renderRes.dataUrl;
          pdfTotalPages = renderRes.totalPages;

          if (activeTab === "diff") {
            if (compareMode === "current") {
              const curBytes = await invoke<number[] | null>("get_current_file_raw_bytes", {
                path: selectedFile.original_path,
              });
              if (curBytes) {
                const compRes = await renderPdfToDataUrl(new Uint8Array(curBytes), pdfPage, 1.5);
                compareImageDataUrl = compRes.dataUrl;
              } else {
                compareImageDataUrl = null;
              }
            } else {
              if (index + 1 < versions.length) {
                const prevVer = versions[index + 1];
                const prevBytes = await invoke<number[]>("get_version_raw_bytes", {
                  hash: prevVer.hash,
                });
                const compRes = await renderPdfToDataUrl(new Uint8Array(prevBytes), pdfPage, 1.5);
                compareImageDataUrl = compRes.dataUrl;
              } else {
                compareImageDataUrl = null;
              }
            }
          }
        } else {
          // Standard image file (PNG, JPG, SVG, WebP, etc.)
          versionImageDataUrl = await invoke<string>("get_version_data_url", {
            hash: version.hash,
            originalPath: selectedFile.original_path
          });

          if (activeTab === "diff") {
            if (compareMode === "current") {
              compareImageDataUrl = await invoke<string | null>("get_current_file_data_url", {
                path: selectedFile.original_path
              });
            } else {
              compareImageDataUrl = await invoke<string | null>("get_prev_version_data_url", {
                fileId: selectedFile.id,
                currentVersionId: version.id,
                originalPath: selectedFile.original_path
              });
            }
          }
        }
      } catch (e) {
        console.error("Ошибка загрузки визуального документа:", e);
      } finally {
        isImageLoading = false;
      }
    } else {
      versionImageDataUrl = null;
      compareImageDataUrl = null;
      try {
        if (activeTab === "diff") {
          diff = await invoke<DiffResult>("get_version_diff", {
            versionId: version.id,
            compareWithCurrent: compareMode === "current"
          });
        } else {
          textContent = await invoke<string>("get_version_text", { hash: version.hash });
        }
      } catch (e) {
        console.error(e);
      }
    }
  }

  async function restoreSelectedVersion() {
    if (!currentVersion || !selectedFile) return;
    const confirmMsg = $locale === "ru"
      ? `Восстановить файл "${selectedFile.filename}" до состояния от ${formatRelativeDate(currentVersion.timestamp)}?\n\nТекущий файл перед заменой будет автоматически сохранен в историю.`
      : `Restore file "${selectedFile.filename}" to state from ${formatRelativeDate(currentVersion.timestamp)}?\n\nThe current file will be backed up automatically before replacement.`;
    if (!confirm(confirmMsg)) {
      return;
    }

    isRestoring = true;
    try {
      await invoke("restore_version", { versionId: currentVersion.id });
      showToast($t("restoreSuccess"));
      await loadFiles();
      await loadStats();
      if (selectedFile) await selectFile(selectedFile);
    } catch (e: any) {
      const errStr = String(e);
      if (errStr.includes("FILE_LOCKED")) {
        alert($locale === "ru"
          ? `⚠️ Не удалось восстановить файл:\n"${selectedFile.filename}"\n\nФайл открыт и заблокирован другой программой (например, Word, Excel или текстовым редактором).\n\nПожалуйста, закройте документ в редакторе и нажмите «Восстановить» снова.`
          : `⚠️ Could not restore file:\n"${selectedFile.filename}"\n\nThe file is currently open and locked by another application (e.g. Word, Excel, or a text editor).\n\nPlease close the document in your editor and try restoring again.`);
      } else {
        alert($t("restoreError") + ": " + e);
      }
    } finally {
      isRestoring = false;
    }
  }

  async function saveVersionAs() {
    if (!currentVersion || !selectedFile) return;

    try {
      const selectedPath = await save({
        defaultPath: selectedFile.filename,
        title: $locale === "ru"
          ? `Сохранить снимок "${selectedFile.filename}" как...`
          : `Save snapshot "${selectedFile.filename}" as...`
      });

      if (selectedPath) {
        await invoke("save_version_as", {
          versionId: currentVersion.id,
          targetPath: selectedPath
        });
        showToast($locale === "ru" ? "Снимок успешно сохранен в файл" : "Snapshot saved to file successfully");
      }
    } catch (e: any) {
      const errStr = String(e);
      if (errStr.includes("FILE_LOCKED")) {
        alert($locale === "ru"
          ? `⚠️ Не удалось сохранить файл:\nФайл заблокирован другой программой. Пожалуйста, закройте его в редакторе или укажите другое имя.`
          : `⚠️ Failed to save file:\nThe file is locked by another program. Please close it or specify a different filename.`);
      } else {
        alert(($locale === "ru" ? "Ошибка сохранения: " : "Save error: ") + e);
      }
    }
  }

  async function openInExplorer() {
    if (!selectedFile) return;
    try {
      await invoke("open_in_explorer", { path: selectedFile.original_path });
    } catch (e) {
      alert(($locale === "ru" ? "Не удалось открыть в проводнике: " : "Failed to open in Explorer: ") + e);
    }
  }

  async function deleteCurrentFileFromTracking() {
    if (!selectedFile) return;
    const confirmMsg = $locale === "ru"
      ? `Удалить файл "${selectedFile.filename}" и все его ${selectedFile.version_count} сохраненных версий из истории Undoit?`
      : `Remove file "${selectedFile.filename}" and all its ${selectedFile.version_count} saved versions from Undoit history?`;
    if (!confirm(confirmMsg)) {
      return;
    }

    try {
      await invoke("delete_tracked_file", { fileId: selectedFile.id });
      selectedFile = null;
      versions = [];
      diff = null;
      textContent = "";
      await loadFiles();
      await loadStats();
      showToast($locale === "ru" ? "Файл удален из истории" : "File removed from history");
    } catch (e) {
      alert(($locale === "ru" ? "Ошибка удаления: " : "Delete error: ") + e);
    }
  }

  async function togglePause() {
    try {
      isPaused = await invoke<boolean>("toggle_pause_monitoring");
      showToast(isPaused ? $t("monitoringPaused") : $t("monitoringActive"));
    } catch (e) {
      console.error(e);
    }
  }

  async function browseFolder() {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: $locale === "ru" ? "Выберите папку для отслеживания Undoit" : "Select folder to watch with Undoit"
      });

      if (selected && typeof selected === "string") {
        newFolderPath = selected;
        await addFolder();
      }
    } catch (e) {
      console.error(e);
    }
  }

  async function addFolder() {
    if (!newFolderPath.trim()) return;
    try {
      await invoke("add_watched_folder", { path: newFolderPath.trim() });
      newFolderPath = "";
      await loadWatchedFolders();
      await loadFiles();
      await loadStats();
      showToast($t("folderAdded"));
    } catch (e) {
      alert(($locale === "ru" ? "Ошибка добавления папки: " : "Failed to add folder: ") + e);
    }
  }

  async function removeFolder(id: number, path: string) {
    const confirmMsg = $locale === "ru"
      ? `Удалить папку "${path}" из отслеживаемых и стереть её историю файлов из Undoit?`
      : `Remove folder "${path}" from watching and erase its files and history from Undoit?`;
    if (!confirm(confirmMsg)) return;
    try {
      await invoke("remove_watched_folder", { id, path });
      if (selectedFile) {
        const normSelected = normalizePath(selectedFile.original_path).toLowerCase();
        const normFolder = normalizePath(path).toLowerCase();
        if (normSelected.startsWith(normFolder + "/") || normSelected === normFolder) {
          selectedFile = null;
          versions = [];
          diff = null;
          textContent = "";
        }
      }
      await loadWatchedFolders();
      await loadFiles();
      await loadStats();
      showToast($t("folderRemoved"));
    } catch (e) {
      alert(($locale === "ru" ? "Ошибка удаления папки: " : "Error removing folder: ") + e);
    }
  }

  function addIgnorePattern() {
    const pat = newIgnorePattern.trim();
    if (!pat) return;
    if (!settings.ignore_patterns.includes(pat)) {
      settings.ignore_patterns = [...settings.ignore_patterns, pat];
      saveAppSettings();
    }
    newIgnorePattern = "";
  }

  function removeIgnorePattern(pattern: string) {
    settings.ignore_patterns = settings.ignore_patterns.filter(p => p !== pattern);
    saveAppSettings();
  }

  async function runStoragePrune() {
    isPruning = true;
    try {
      const res: any = await invoke("prune_storage");
      await loadStats();
      await loadFiles();
      showToast($locale === "ru"
        ? `Очистка завершена: удалено ${res.deleted_versions} снимков и ${res.deleted_objects} файлов`
        : `Cleanup completed: deleted ${res.deleted_versions} snapshots and ${res.deleted_objects} blobs`);
    } catch (e) {
      alert(($locale === "ru" ? "Ошибка очистки: " : "Cleanup error: ") + e);
    } finally {
      isPruning = false;
    }
  }

  function handleKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && showSettings) {
      showSettings = false;
    }
  }

  onMount(() => {
    try {
      const savedExpanded = localStorage.getItem("undoit_expanded_folders");
      if (savedExpanded) {
        expandedFolders = new Set(JSON.parse(savedExpanded));
      }
      const savedMode = localStorage.getItem("undoit_file_view_mode");
      if (savedMode === "tree" || savedMode === "flat") {
        fileViewMode = savedMode;
      }
    } catch {}

    loadSettings();
    loadFiles();
    loadStats();
    loadWatchedFolders();
    getVersion().then((v) => { appVersion = v; }).catch(() => {});

    const unlistenUpdate = listen<UpdateCheckResult>("update-available", (event) => {
      updateResult = event.payload;
    });

    // Check pause status
    invoke<boolean>("get_monitoring_status").then(active => {
      isPaused = !active;
    }).catch(() => {});

    // Check explorer context menu status
    invoke<boolean>("get_explorer_context_menu_status").then(enabled => {
      explorerContextMenu = enabled;
    }).catch(() => {});

    // Listen for real-time background file change events from Rust!
    const unlisten1 = listen("version-saved", (event: any) => {
      loadStats();
      loadFiles();
      if (selectedFile && selectedFile.id === event.payload.file_id) {
        selectFile(selectedFile);
      }
    });

    const unlisten2 = listen("tray-open-settings", () => {
      showSettings = true;
      settingsTab = "system";
    });

    const unlisten3 = listen("tray-open-add-folder", () => {
      showSettings = true;
      settingsTab = "folders";
      browseFolder();
    });

    const unlisten4 = listen<boolean>("monitoring-status-changed", (event) => {
      isPaused = Boolean(event.payload);
      showToast(isPaused ? $t("monitoringPaused") : $t("monitoringActive"));
    });

    const unlisten5 = listen("storage-pruned", () => {
      loadStats();
      loadFiles();
      showToast($t("pruneSuccess"));
    });

    const unlisten6 = listen("open-file-path", async (event: any) => {
      const targetPath: string = event.payload;
      if (!targetPath) return;
      await loadFiles();
      const norm = targetPath.toLowerCase().replace(/\\/g, "/");
      const found = files.find(f => f.original_path.toLowerCase().replace(/\\/g, "/") === norm);
      if (found) {
        await selectFile(found);
      } else {
        searchQuery = targetPath.split(/[/\\]/).pop() || "";
      }
    });

    window.addEventListener("keydown", handleKeydown);

    return () => {
      window.removeEventListener("keydown", handleKeydown);
      unlisten1.then(u => u());
      unlisten2.then(u => u());
      unlisten3.then(u => u());
      unlisten4.then(u => u());
      unlisten5.then(u => u());
      unlisten6.then(u => u());
    };
  });
</script>

<div class="app-layout">
  <!-- Toast notification -->
  {#if toastMessage}
    <div class="toast">{toastMessage}</div>
  {/if}

  <!-- SIDEBAR: File explorer -->
  <aside class="sidebar">
    <div class="sidebar-header">
      <div class="logo">
        <svg class="logo-shield" viewBox="0 0 32 32">
          <!-- Outer U-shield outline matching original Undoit icon -->
          <path
            d="M6 5 v12 a10 10 0 0 0 20 0 v-12"
            fill="none"
            stroke="currentColor"
            stroke-width="3"
            stroke-linecap="round"
            stroke-linejoin="round"
          />
          <clipPath id="shield-clip-sidebar">
            <path d="M7.5 5 v12 a8.5 8.5 0 0 0 17 0 v-12 z" />
          </clipPath>
          <rect
            x="7.5"
            y={27 - (22 * (stats ? Math.min(1, Math.max(0.1, stats.total_compressed_bytes / (settings.max_storage_mb * 1024 * 1024 || 1073741824))) : 0.15))}
            width="17"
            height="22"
            fill={isPaused ? '#808080' : ((stats?.total_compressed_bytes || 0) / (settings.max_storage_mb * 1024 * 1024 || 1073741824) <= 0.25 ? '#28a745' : ((stats?.total_compressed_bytes || 0) / (settings.max_storage_mb * 1024 * 1024 || 1073741824) <= 0.50 ? '#ffc107' : '#dc3545'))}
            clip-path="url(#shield-clip-sidebar)"
          />
        </svg>
        <div class="logo-text">
          <span class="logo-title">Undoit</span>
          <span class="logo-badge">v2.1.1</span>
        </div>
      </div>
      <div class="status-indicator" class:paused={isPaused} title={isPaused ? $t("monitoringPaused") : $t("monitoringActive")}>
        <span class="status-dot"></span>
        <span class="status-label">{isPaused ? $t("pause") : ($locale === 'ru' ? "Активен" : "Active")}</span>
      </div>
    </div>

    <!-- Search box -->
    <div class="search-container">
      <input
        type="text"
        placeholder={$t("searchPlaceholder")}
        bind:value={searchQuery}
        class="search-input"
      />
    </div>

    <!-- View mode toggle & tree actions -->
    <div class="view-toggle-bar">
      <div class="view-mode-tabs">
        <button
          class="view-mode-btn"
          class:active={fileViewMode === "tree"}
          onclick={() => setFileViewMode("tree")}
          title={$t("treeView")}
        >
          <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2">
            <path d="M4 4h6v6H4zM14 14h6v6h-6zM7 10v4a2 2 0 0 0 2 2h5" />
          </svg>
          <span>{$t("treeView")}</span>
        </button>
        <button
          class="view-mode-btn"
          class:active={fileViewMode === "flat"}
          onclick={() => setFileViewMode("flat")}
          title={$t("listView")}
        >
          <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2">
            <line x1="8" y1="6" x2="21" y2="6" />
            <line x1="8" y1="12" x2="21" y2="12" />
            <line x1="8" y1="18" x2="21" y2="18" />
            <line x1="3" y1="6" x2="3.01" y2="6" />
            <line x1="3" y1="12" x2="3.01" y2="12" />
            <line x1="3" y1="18" x2="3.01" y2="18" />
          </svg>
          <span>{$t("listView")}</span>
        </button>
      </div>

      <div class="tree-quick-actions">
        <button
          class="tree-action-btn tree-filter-pill"
          class:active={onlyModifiedFiles}
          onclick={() => (onlyModifiedFiles = !onlyModifiedFiles)}
          title={$locale === "ru" ? "Только файлы с историей (>1 версии)" : "Only modified files (>1 version)"}
        >
          >1
        </button>
        <button
          class="tree-action-btn tree-filter-pill"
          onclick={cycleTreeSortMode}
          title={$locale === "ru" ? "Сортировка" : "Sort order"}
        >
          {#if treeSortMode === "name"}
            A-Z
          {:else if treeSortMode === "versions"}
            {$locale === "ru" ? "Версии" : "Vers"}
          {:else}
            {$locale === "ru" ? "Новые" : "New"}
          {/if}
        </button>

        {#if fileViewMode === "tree"}
          <button
            class="tree-action-btn"
            onclick={expandActiveFolders}
            title={$locale === "ru" ? "Раскрыть только изменённые папки" : "Expand modified folders"}
          >
            <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M12 2v4M12 18v4M4.93 4.93l2.83 2.83M16.24 16.24l2.83 2.83M2 12h4M18 12h4M4.93 19.07l2.83-2.83M16.24 7.76l2.83-2.83"/>
            </svg>
          </button>
          <button class="tree-action-btn" onclick={expandAllFolders} title={$t("expandAll")}>
            <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2">
              <polyline points="7 13 12 18 17 13" />
              <polyline points="7 6 12 11 17 6" />
            </svg>
          </button>
          <button class="tree-action-btn" onclick={collapseAllFolders} title={$t("collapseAll")}>
            <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2">
              <polyline points="7 11 12 6 17 11" />
              <polyline points="7 18 12 13 17 18" />
            </svg>
          </button>
        {:else}
          <button
            class="tree-action-btn tree-filter-pill"
            class:active={flatGroupingEnabled}
            onclick={() => (flatGroupingEnabled = !flatGroupingEnabled)}
            title={$locale === "ru" ? "Группировка списка по дате / активности" : "Group list by date / activity"}
          >
            {$locale === "ru" ? "Группы" : "Groups"}
          </button>
        {/if}
      </div>
    </div>

    <!-- Recursive Svelte 5 snippet for rendering tree nodes -->
    {#snippet renderTreeNode(node: TreeNode)}
      {#if node.type === "folder"}
        {@const isExpanded = effectiveExpandedFolders.has(node.id)}
        {@const folderHeat = getVersionHeatTier(node.maxChildVersions)}
        {@const folderRecency = getRecencyLevel(node.latestUpdatedAt)}
        <div class="tree-folder-group" style="--depth: {node.depth}">
          <button
            class="tree-folder-header"
            class:is-root={node.isWatchedRoot}
            data-heat={folderHeat}
            onclick={() => toggleFolder(node.id)}
            oncontextmenu={(e) => openTreeContextMenu(e, node)}
            title={node.path}
          >
            <span class="folder-chevron" class:expanded={isExpanded}>
              <svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.5">
                <polyline points="9 18 15 12 9 6" />
              </svg>
            </span>
            <span class="folder-icon" class:is-expanded={isExpanded}>
              {#if isExpanded}
                <svg viewBox="0 0 24 24" width="15" height="15" fill="currentColor">
                  <path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z" opacity="0.4"/>
                  <path d="M20 18H4V8h16v10z"/>
                </svg>
              {:else}
                <svg viewBox="0 0 24 24" width="15" height="15" fill="currentColor">
                  <path d="M10 4H4c-1.1 0-1.99.9-1.99 2L2 18c0 1.1.9 2 2 2h16c1.1 0 2-.9 2-2V8c0-1.1-.9-2-2-2h-8l-2-2z"/>
                </svg>
              {/if}
            </span>
            {#if folderRecency !== "none"}
              <span class="recency-dot {folderRecency}" title={formatRelativeDate(node.latestUpdatedAt)}></span>
            {/if}
            <span class="folder-name" title={node.path}>{node.name}</span>
            <span
              class="folder-counts"
              class:has-modified={node.modifiedCount > 0}
              data-heat={folderHeat}
              title="{node.modifiedCount} {$locale === 'ru' ? 'изм.' : 'mod.'} / {node.fileCount} {$locale === 'ru' ? 'файлов' : 'files'}, {node.versionCount} {$t('fileVersions')}"
            >
              {node.modifiedCount > 0 ? `${node.modifiedCount}/${node.fileCount}` : node.fileCount}
            </span>
          </button>

          {#if isExpanded}
            <div class="tree-folder-children">
              {#each node.children as child (child.id)}
                {@render renderTreeNode(child)}
              {/each}
            </div>
          {/if}
        </div>
      {:else if node.file}
        {@const fileHeat = getVersionHeatTier(node.file.version_count)}
        {@const fileRecency = getRecencyLevel(node.file.updated_at)}
        {@const heatPct = Math.min(100, Math.round((node.file.version_count / maxVersionsInTree) * 100))}
        <button
          class="file-item tree-file-item"
          class:active={selectedFile?.id === node.file.id}
          data-heat={fileHeat}
          style="--depth: {node.depth}"
          onclick={() => selectFile(node.file!)}
          oncontextmenu={(e) => openTreeContextMenu(e, node)}
          title={node.file.original_path}
        >
          <div class="file-icon" class:is-img={isImage(node.file.filename)}>
            {#if isImage(node.file.filename)}
              <svg viewBox="0 0 24 24" width="14" height="14" stroke="currentColor" fill="none" stroke-width="2">
                <rect x="3" y="3" width="18" height="18" rx="2" ry="2" />
                <circle cx="8.5" cy="8.5" r="1.5" />
                <polyline points="21 15 16 10 5 21" />
              </svg>
            {:else}
              <svg viewBox="0 0 24 24" width="14" height="14" stroke="currentColor" fill="none" stroke-width="2">
                <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
                <polyline points="14 2 14 8 20 8" />
              </svg>
            {/if}
          </div>
          {#if fileRecency !== "none"}
            <span class="recency-dot {fileRecency}" title={formatRelativeDate(node.file.updated_at)}></span>
          {/if}
          <div class="file-info">
            <span class="file-name">{node.file.filename}</span>
            <span class="file-time">{formatRelativeDate(node.file.updated_at)} · {formatBytes(node.file.latest_size)}</span>
          </div>
          <div class="version-badge" data-heat={fileHeat} title={$t("fileVersions")}>
            {node.file.version_count}
          </div>
          {#if fileHeat > 0}
            <div class="heat-bar" data-heat={fileHeat} style="width: {heatPct}%"></div>
          {/if}
        </button>
      {/if}
    {/snippet}

    <!-- Files list / Tree View -->
    <div class="files-list">
      {#if fileViewMode === "tree"}
        {#if displayTree.length === 0}
          <div class="empty-files">
            <p>{$t("noFilesFound")}</p>
            <small>{$locale === 'ru' ? 'Добавьте папку в Настройках ⚙' : 'Add a folder in Settings ⚙'}</small>
          </div>
        {:else}
          <div class="tree-container">
            {#each displayTree as rootNode (rootNode.id)}
              {@render renderTreeNode(rootNode)}
            {/each}
          </div>
        {/if}
      {:else}
        {#if filteredFiles.length === 0}
          <div class="empty-files">
            <p>{$t("noFilesFound")}</p>
            <small>{$locale === 'ru' ? 'Добавьте папку в Настройках ⚙' : 'Add a folder in Settings ⚙'}</small>
          </div>
        {:else}
          {#each groupedFlatFiles as group (group.id)}
            {#if group.label}
              <div class="flat-group-header">
                <span>{group.label}</span>
                <span class="flat-group-count">{group.files.length}</span>
              </div>
            {/if}
            {#each group.files as file (file.id)}
              {@const fileHeat = getVersionHeatTier(file.version_count)}
              {@const fileRecency = getRecencyLevel(file.updated_at)}
              {@const heatPct = Math.min(100, Math.round((file.version_count / maxVersionsInFlat) * 100))}
              {@const parentDir = getShortParentDir(file.original_path)}
              <button
                class="file-item"
                class:active={selectedFile?.id === file.id}
                data-heat={fileHeat}
                onclick={() => selectFile(file)}
                oncontextmenu={(e) => openFlatFileContextMenu(e, file)}
                title={file.original_path}
              >
                <div class="file-icon" class:is-img={isImage(file.filename)}>
                  {#if isImage(file.filename)}
                    <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" fill="none" stroke-width="2">
                      <rect x="3" y="3" width="18" height="18" rx="2" ry="2" />
                      <circle cx="8.5" cy="8.5" r="1.5" />
                      <polyline points="21 15 16 10 5 21" />
                    </svg>
                  {:else}
                    <svg viewBox="0 0 24 24" width="16" height="16" stroke="currentColor" fill="none" stroke-width="2">
                      <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
                      <polyline points="14 2 14 8 20 8" />
                    </svg>
                  {/if}
                </div>
                {#if fileRecency !== "none"}
                  <span class="recency-dot {fileRecency}" title={formatRelativeDate(file.updated_at)}></span>
                {/if}
                <div class="file-info">
                  <span class="file-name">{file.filename}</span>
                  <span class="file-time">
                    {formatRelativeDate(file.updated_at)} · {formatBytes(file.latest_size)}{parentDir ? ` · ${parentDir}` : ""}
                  </span>
                </div>
                <div class="version-badge" data-heat={fileHeat} title={$t("fileVersions")}>
                  {file.version_count}
                </div>
                {#if fileHeat > 0}
                  <div class="heat-bar" data-heat={fileHeat} style="width: {heatPct}%"></div>
                {/if}
              </button>
            {/each}
          {/each}
        {/if}
      {/if}
    </div>

    <!-- Sidebar footer -->
    <div class="sidebar-footer">
      <button class="footer-btn" onclick={togglePause} title={isPaused ? $t("resume") : $t("pause")}>
        {isPaused ? `▶ ${$t("resume")}` : `⏸ ${$t("pause")}`}
      </button>
      <button class="footer-btn settings-btn" onclick={() => showSettings = true} title={$t("settings")}>
        ⚙ {$t("settings")}
      </button>
    </div>
  </aside>

  <!-- MAIN AREA -->
  <main class="main-content">
    {#if !selectedFile}
      <!-- Empty state dashboard -->
      <div class="empty-dashboard">
        <div class="empty-hero">
          <svg class="hero-shield" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
            <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
            <path d="M9 10a3 3 0 0 0 6 0V7" />
          </svg>
          <h2>{$locale === 'ru' ? 'Ваша локальная машина времени активна' : 'Your local time machine is active'}</h2>
          <p>{$t("appSubtitle")}</p>
          <div class="hero-actions">
            <button class="btn-primary" onclick={() => { showSettings = true; settingsTab = 'folders'; }}>
              + {$t("addFolder")}
            </button>
          </div>
        </div>

        {#if stats}
          <div class="stats-grid">
            <div class="stat-card">
              <div class="stat-value">{stats.total_files}</div>
              <div class="stat-label">{$t("trackedFilesCount")}</div>
            </div>
            <div class="stat-card">
              <div class="stat-value">{stats.total_versions}</div>
              <div class="stat-label">{$t("totalVersionsCount")}</div>
            </div>
            <div class="stat-card highlight">
              <div class="stat-value">{stats.saved_ratio.toFixed(0)}%</div>
              <div class="stat-label">{$t("statsSavings")} (Zstd)</div>
            </div>
            <div class="stat-card">
              <div class="stat-value">{formatBytes(stats.total_compressed_bytes)}</div>
              <div class="stat-label">{$locale === 'ru' ? 'Занято в хранилище' : 'Storage used'}</div>
            </div>
          </div>
        {/if}
      </div>
    {:else}
      <!-- FILE WORKSPACE -->
      <div class="workspace">
        <!-- Workspace header -->
        <header class="workspace-header">
          <div class="header-details">
            <h1 class="file-title">{selectedFile.filename}</h1>
            <p class="file-path" title={selectedFile.original_path}>{selectedFile.original_path}</p>
          </div>
          <div class="header-actions">
            <button class="btn-ghost" onclick={openInExplorer} title={$locale === 'ru' ? "Показать файл в проводнике Windows" : "Show file in Windows Explorer"}>
              📁 {$locale === 'ru' ? 'В проводнике' : 'In Explorer'}
            </button>
            <button class="btn-ghost" onclick={openInExternalApp} disabled={!currentVersion} title={$t("openExternalTooltip")}>
              👁 {$t("openExternal")}
            </button>
            <button class="btn-ghost" onclick={saveVersionAs} disabled={!currentVersion} title={$locale === 'ru' ? "Экспортировать эту версию в новый файл" : "Export this snapshot to a new file"}>
              💾 {$locale === 'ru' ? 'Экспорт' : 'Export'}
            </button>
            <button class="btn-ghost danger" onclick={deleteCurrentFileFromTracking} title={$locale === 'ru' ? "Удалить файл и все версии из истории" : "Remove file and all versions from history"}>
              🗑 {$locale === 'ru' ? 'Удалить' : 'Delete'}
            </button>
            <button
              class="btn-primary"
              onclick={restoreSelectedVersion}
              disabled={isRestoring || !currentVersion}
            >
              {#if isRestoring}
                {$locale === 'ru' ? 'Восстановление...' : 'Restoring...'}
              {:else}
                ⟲ {$t("restore")}
              {/if}
            </button>
          </div>
        </header>

        <!-- TIMELINE SCRUBBER -->
        <section class="timeline-bar">
          <div class="timeline-meta">
            <span class="timeline-heading">
              {$locale === 'ru' ? `Снимок #${versions.length - selectedVersionIndex} из ${versions.length}` : `Snapshot #${versions.length - selectedVersionIndex} of ${versions.length}`}
            </span>
            {#if currentVersion}
              <span class="timeline-date">
                {new Date(currentVersion.timestamp).toLocaleString($locale === 'ru' ? "ru-RU" : "en-US")}
                <small>({formatRelativeDate(currentVersion.timestamp)})</small>
              </span>
              <span class="timeline-size">
                {formatBytes(currentVersion.file_size)}
                <span class="zstd-tag">Zstd: {formatBytes(currentVersion.compressed_size)}</span>
              </span>
            {/if}
          </div>

          <!-- Horizontal Time Scrubber Slider -->
          <div class="scrubber-track">
            <input
              type="range"
              min="0"
              max={Math.max(0, versions.length - 1)}
              bind:value={selectedVersionIndex}
              oninput={() => loadVersionPreview(selectedVersionIndex)}
              class="scrubber-slider"
            />
            <div class="scrubber-ticks">
              <span>{$locale === 'ru' ? '← Новейшая' : '← Newest'}</span>
              <span>{$locale === 'ru' ? 'Самая ранняя →' : 'Oldest →'}</span>
            </div>
          </div>
        </section>

        <!-- PREVIEW & DIFF TABS -->
        <div class="tab-controls">
          <div class="tabs-group">
            <button
              class="tab-btn"
              class:active={activeTab === "diff"}
              onclick={() => { activeTab = "diff"; loadVersionPreview(selectedVersionIndex); }}
            >
              {#if isVisualDocument(selectedFile.filename)}
                🖼 {$locale === 'ru' ? 'Визуальное сравнение' : 'Visual Diff'}
              {:else if isDocx(selectedFile.filename)}
                📝 {$locale === 'ru' ? 'Изменения в Word (Diff)' : 'Word Changes (Diff)'}
              {:else}
                Diff ({$locale === 'ru' ? 'Изменения' : 'Changes'})
              {/if}
            </button>
            <button
              class="tab-btn"
              class:active={activeTab === "content"}
              onclick={() => { activeTab = "content"; loadVersionPreview(selectedVersionIndex); }}
            >
              {#if isVisualDocument(selectedFile.filename)}
                👁 {$locale === 'ru' ? 'Просмотр снимка' : 'Snapshot Preview'}
              {:else if isDocx(selectedFile.filename)}
                📄 {$locale === 'ru' ? 'Текст документа' : 'Document Text'}
              {:else}
                {$locale === 'ru' ? 'Полный текст версии' : 'Full Snapshot Text'}
              {/if}
            </button>
          </div>

          {#if activeTab === "diff"}
            <div class="diff-controls-right">
              {#if isVisualDocument(selectedFile.filename)}
                {#if isPdfOrAi(selectedFile.filename) && pdfTotalPages > 1}
                  <div class="pdf-page-controls">
                    <button class="compare-btn" disabled={pdfPage <= 1} onclick={() => changePdfPage(pdfPage - 1)} title={$locale === 'ru' ? "Предыдущая страница" : "Previous page"}>◀</button>
                    <span class="zoom-level">{$t("page")} {pdfPage} / {pdfTotalPages}</span>
                    <button class="compare-btn" disabled={pdfPage >= pdfTotalPages} onclick={() => changePdfPage(pdfPage + 1)} title={$locale === 'ru' ? "Следующая страница" : "Next page"}>▶</button>
                  </div>
                {/if}

                <div class="image-mode-switch">
                  <button
                    class="compare-btn"
                    class:active={imageDiffMode === "slider"}
                    onclick={() => imageDiffMode = "slider"}
                    title={$locale === 'ru' ? "Интерактивная шторка сравнения" : "Interactive comparison split slider"}
                  >
                    ↔ {$locale === 'ru' ? 'Шторка' : 'Split Slider'}
                  </button>
                  <button
                    class="compare-btn"
                    class:active={imageDiffMode === "side-by-side"}
                    onclick={() => imageDiffMode = "side-by-side"}
                    title={$locale === 'ru' ? "Сравнение рядом" : "Side by side comparison"}
                  >
                    ◫ {$locale === 'ru' ? 'Рядом' : 'Side by Side'}
                  </button>
                </div>
              {/if}

              <div class="compare-switch">
                <span class="compare-label">{$locale === 'ru' ? 'Сравнить с:' : 'Compare with:'}</span>
                <button
                  class="compare-btn"
                  class:active={compareMode === "current"}
                  onclick={() => { compareMode = "current"; loadVersionPreview(selectedVersionIndex); }}
                >
                  {$t("diffWithCurrent")}
                </button>
                <button
                  class="compare-btn"
                  class:active={compareMode === "previous"}
                  onclick={() => { compareMode = "previous"; loadVersionPreview(selectedVersionIndex); }}
                >
                  {$t("diffWithPrevious")}
                </button>
              </div>
            </div>
          {:else if isVisualDocument(selectedFile.filename)}
            <div class="zoom-controls">
              {#if isPdfOrAi(selectedFile.filename) && pdfTotalPages > 1}
                <div class="pdf-page-controls">
                  <button class="compare-btn" disabled={pdfPage <= 1} onclick={() => changePdfPage(pdfPage - 1)} title="Предыдущая страница">◀</button>
                  <span class="zoom-level">Стр. {pdfPage} / {pdfTotalPages}</span>
                  <button class="compare-btn" disabled={pdfPage >= pdfTotalPages} onclick={() => changePdfPage(pdfPage + 1)} title="Следующая страница">▶</button>
                </div>
              {/if}
              <button class="compare-btn" onclick={() => imageZoom = Math.max(0.25, parseFloat((imageZoom - 0.25).toFixed(2)))} title="Уменьшить">-</button>
              <span class="zoom-level">{Math.round(imageZoom * 100)}%</span>
              <button class="compare-btn" onclick={() => imageZoom = Math.min(3, parseFloat((imageZoom + 0.25).toFixed(2)))} title="Увеличить">+</button>
              <button class="compare-btn" onclick={() => imageZoom = 1} title="Масштаб 1:1">100%</button>
            </div>
          {/if}
        </div>

        <!-- VIEWER -->
        <div class="viewer-container">
          {#if isImage(selectedFile.filename)}
            <!-- IMAGE HANDLING -->
            {#if isImageLoading}
              <div class="image-loading-state">
                <div class="spinner"></div>
                <p>{$locale === 'ru' ? 'Загрузка изображения...' : 'Loading image...'}</p>
              </div>
            {:else if activeTab === "diff"}
              <!-- IMAGE DIFF TAB -->
              {#if !compareImageDataUrl}
                <div class="image-notice-box">
                  <span class="notice-icon">ℹ️</span>
                  <div>
                    <strong>{$locale === 'ru' ? 'Нет версии для сравнения' : 'No version to compare'}</strong>
                    <p>
                      {compareMode === "current"
                        ? ($locale === 'ru' ? "Текущий файл на диске отсутствует или недоступен." : "Current file on disk is missing or inaccessible.")
                        : ($locale === 'ru' ? "Это самая ранняя сохраненная версия файла (предыдущих версий нет)." : "This is the earliest saved version of the file (no previous versions).")}
                    </p>
                  </div>
                </div>
                {#if versionImageDataUrl}
                  <div class="single-image-box">
                    <img src={versionImageDataUrl} alt={selectedFile.filename} class="preview-img" />
                  </div>
                {/if}
              {:else if imageDiffMode === "slider"}
                <!-- SPLIT SLIDER COMPARISON -->
                <div class="split-slider-wrapper">
                  <div class="split-slider-container">
                    <!-- Base image (Compare target: current file or previous version) -->
                    <img
                      src={compareImageDataUrl}
                      alt={$locale === 'ru' ? 'Эталон' : 'Target'}
                      class="split-img base"
                    />

                    <!-- Top image (Selected version) clipped by slider position -->
                    <div
                      class="split-overlay"
                      style="clip-path: polygon(0 0, {sliderPos}% 0, {sliderPos}% 100%, 0 100%);"
                    >
                      <img
                        src={versionImageDataUrl}
                        alt={$locale === 'ru' ? 'Выбранная версия' : 'Selected version'}
                        class="split-img overlay"
                      />
                    </div>

                    <!-- Divider handle line -->
                    <div class="split-divider" style="left: {sliderPos}%;">
                      <div class="split-handle">↔</div>
                    </div>

                    <!-- Floating tags -->
                    <div class="split-tag left">
                      ◀ {$locale === 'ru' ? `Снимок #${versions.length - selectedVersionIndex}` : `Snapshot #${versions.length - selectedVersionIndex}`} ({formatBytes(currentVersion?.file_size || 0)})
                    </div>
                    <div class="split-tag right">
                      {compareMode === "current" ? ($locale === 'ru' ? "Текущий на диске" : "Current on disk") : ($locale === 'ru' ? "Предыдущая версия" : "Previous version")} ▶
                    </div>

                    <!-- Interactive range slider over entire image -->
                    <input
                      type="range"
                      min="0"
                      max="100"
                      bind:value={sliderPos}
                      class="split-input-range"
                      aria-label={$t("splitMode")}
                    />
                  </div>

                  <!-- Preset buttons bar -->
                  <div class="slider-presets-bar">
                    <span class="slider-val-badge">{sliderPos}%</span>
                    <button class="preset-btn" class:active={sliderPos === 0} onclick={() => sliderPos = 0}>
                      0% ({$locale === 'ru' ? 'Эталон' : 'Target'})
                    </button>
                    <button class="preset-btn" class:active={sliderPos === 25} onclick={() => sliderPos = 25}>
                      25%
                    </button>
                    <button class="preset-btn" class:active={sliderPos === 50} onclick={() => sliderPos = 50}>
                      50% ({$locale === 'ru' ? 'Пополам' : 'Half'})
                    </button>
                    <button class="preset-btn" class:active={sliderPos === 75} onclick={() => sliderPos = 75}>
                      75%
                    </button>
                    <button class="preset-btn" class:active={sliderPos === 100} onclick={() => sliderPos = 100}>
                      100% ({$locale === 'ru' ? 'Снимок' : 'Snapshot'})
                    </button>
                  </div>
                </div>
              {:else}
                <!-- SIDE-BY-SIDE COMPARISON -->
                <div class="side-by-side-grid">
                  <div class="side-card">
                    <div class="side-card-header">
                      <span class="side-card-title">
                        {compareMode === "current" ? ($locale === 'ru' ? "Текущий файл на диске" : "Current file on disk") : ($locale === 'ru' ? "Предыдущая версия" : "Previous version")}
                      </span>
                    </div>
                    <div class="side-image-box">
                      <img src={compareImageDataUrl} alt={$locale === 'ru' ? 'Эталон' : 'Target'} class="side-img" />
                    </div>
                  </div>

                  <div class="side-card">
                    <div class="side-card-header">
                      <span class="side-card-title">
                        {$locale === 'ru' ? `Снимок #${versions.length - selectedVersionIndex}` : `Snapshot #${versions.length - selectedVersionIndex}`} ({formatBytes(currentVersion?.file_size || 0)})
                      </span>
                      <span class="zstd-tag">Zstd: {formatBytes(currentVersion?.compressed_size || 0)}</span>
                    </div>
                    <div class="side-image-box">
                      <img src={versionImageDataUrl} alt={$locale === 'ru' ? 'Выбранная версия' : 'Selected version'} class="side-img" />
                    </div>
                  </div>
                </div>
              {/if}
            {:else}
              <!-- IMAGE SINGLE VIEW TAB -->
              <div class="image-single-view">
                <div class="image-viewport">
                  {#if versionImageDataUrl}
                    <img
                      src={versionImageDataUrl}
                      alt={selectedFile.filename}
                      class="zoomable-img"
                      style="transform: scale({imageZoom});"
                    />
                  {/if}
                </div>
                {#if currentVersion}
                  <div class="image-info-bar">
                    <span>{$locale === 'ru' ? 'Формат:' : 'Format:'} <strong>{selectedFile.filename.split('.').pop()?.toUpperCase()}</strong></span>
                    <span>{$t("fileSize")}: <strong>{formatBytes(currentVersion.file_size)}</strong></span>
                    <span>{$locale === 'ru' ? 'В архиве:' : 'Compressed:'} <strong>{formatBytes(currentVersion.compressed_size)}</strong></span>
                    <span class="pill-green">
                      {$locale === 'ru' ? 'Сжатие:' : 'Saved:'} <strong>{(((currentVersion.file_size - currentVersion.compressed_size) / Math.max(1, currentVersion.file_size)) * 100).toFixed(1)}%</strong>
                    </span>
                  </div>
                {/if}
              </div>
            {/if}
          {:else if (diff && diff.is_binary) || (textContent && textContent.startsWith("[Бинарный"))}
            <!-- NON-IMAGE BINARY CARD -->
            <div class="binary-card">
              <div class="binary-icon">📦</div>
              <h3 class="binary-title">{$locale === 'ru' ? 'Бинарный файл' : 'Binary file'} ({selectedFile.filename.split('.').pop()?.toUpperCase() || 'BIN'})</h3>
              <p class="binary-desc">{$t("binaryFileDiffNotice")}</p>
              
              <div class="binary-meta-table">
                <div class="binary-row">
                  <span class="meta-label">{$locale === 'ru' ? 'Размер версии:' : 'Version size:'}</span>
                  <span class="meta-val">{formatBytes(currentVersion?.file_size || 0)}</span>
                </div>
                <div class="binary-row">
                  <span class="meta-label">{$locale === 'ru' ? 'Размер в хранилище (Zstd):' : 'Storage size (Zstd):'}</span>
                  <span class="meta-val">{formatBytes(currentVersion?.compressed_size || 0)}</span>
                </div>
                <div class="binary-row">
                  <span class="meta-label">{$locale === 'ru' ? 'Хэш содержимого (BLAKE3):' : 'Content hash (BLAKE3):'}</span>
                  <code class="meta-hash">{currentVersion?.hash}</code>
                </div>
                <div class="binary-row">
                  <span class="meta-label">{$locale === 'ru' ? 'Время создания:' : 'Creation time:'}</span>
                  <span class="meta-val">{currentVersion ? new Date(currentVersion.timestamp).toLocaleString($locale === 'ru' ? "ru-RU" : "en-US") : ""}</span>
                </div>
              </div>

              <div class="binary-actions">
                <button
                  class="btn-primary"
                  onclick={restoreSelectedVersion}
                  disabled={isRestoring || !currentVersion}
                >
                  ⟲ {$t("restore")}
                </button>
                <button class="btn-secondary" onclick={openInExternalApp} disabled={!currentVersion}>
                  👁 {$t("openExternal")}
                </button>
                <button class="btn-secondary" onclick={saveVersionAs} disabled={!currentVersion}>
                  💾 {$locale === 'ru' ? 'Экспортировать как...' : 'Export as...'}
                </button>
              </div>
            </div>
          {:else}
            <!-- NORMAL TEXT VIEWER / DIFF -->
            {#if activeTab === "diff"}
              {#if diff}
                <div class="diff-header-summary">
                  <span class="add-badge">+{diff.additions} {$locale === 'ru' ? 'строк' : 'lines'}</span>
                  <span class="del-badge">-{diff.deletions} {$locale === 'ru' ? 'строк' : 'lines'}</span>
                  {#if isDocx(selectedFile.filename)}
                    <div class="docx-info-banner">
                      <span class="docx-badge">DOCX</span>
                      <span>{$locale === 'ru' ? 'Документ Word: сравнение текста параграфов' : 'Word Document: comparing paragraph text'}</span>
                    </div>
                  {/if}
                </div>
                <div class="diff-viewer">
                  {#each diff.lines as line}
                    <div class="diff-row {line.tag}">
                      <div class="line-num old">{line.old_line_num ?? ""}</div>
                      <div class="line-num new">{line.new_line_num ?? ""}</div>
                      <div class="line-sign">{line.tag === "insert" ? "+" : line.tag === "delete" ? "-" : " "}</div>
                      <pre class="line-code">{line.text}</pre>
                    </div>
                  {/each}
                </div>
              {/if}
            {:else}
              <div class="content-viewer">
                {#if isDocx(selectedFile.filename)}
                  <div class="docx-info-banner-content">
                    <span class="docx-badge">DOCX</span>
                    <span>{$locale === 'ru' ? 'Извлеченный текст документа Word' : 'Extracted Word document text'}</span>
                  </div>
                {/if}
                <pre class="code-block">{textContent}</pre>
              </div>
            {/if}
          {/if}
        </div>
      </div>
    {/if}
  </main>

  {#if treeContextMenu}
    {@const ctxNode = treeContextMenu.node}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div class="tree-context-backdrop" onclick={closeTreeContextMenu} oncontextmenu={(e) => { e.preventDefault(); closeTreeContextMenu(); }}>
      <div
        class="tree-context-menu"
        style="left: {treeContextMenu.x}px; top: {treeContextMenu.y}px;"
        onclick={(e) => e.stopPropagation()}
      >
        {#if ctxNode.type === "file" && ctxNode.file}
          {@const fileObj = ctxNode.file}
          {@const dotIdx = fileObj.filename.lastIndexOf(".")}
          {@const ext = dotIdx > 0 ? fileObj.filename.slice(dotIdx + 1) : ""}
          <button
            class="context-menu-item"
            onclick={() => { closeTreeContextMenu(); invoke("open_in_explorer", { path: fileObj.original_path }); }}
          >
            📂 {$locale === "ru" ? "Показать в папке" : "Show in folder"}
          </button>
          <button
            class="context-menu-item"
            onclick={() => excludePatternFromTree(fileObj.original_path)}
          >
            🚫 {$locale === "ru" ? "Исключить этот файл" : "Exclude this file"}
          </button>
          {#if ext}
            <button
              class="context-menu-item"
              onclick={() => excludePatternFromTree(`*.${ext}`)}
            >
              🚫 {$locale === "ru" ? `Исключить все *.${ext}` : `Exclude all *.${ext}`}
            </button>
          {/if}
          <div class="context-menu-sep"></div>
          <button
            class="context-menu-item danger"
            onclick={() => { closeTreeContextMenu(); selectedFile = fileObj; deleteCurrentFileFromTracking(); }}
          >
            🗑 {$locale === "ru" ? "Удалить из истории" : "Remove from history"}
          </button>
        {:else if ctxNode.path !== "__other__"}
          <button
            class="context-menu-item"
            onclick={() => { closeTreeContextMenu(); invoke("open_in_explorer", { path: ctxNode.path }); }}
          >
            📂 {$locale === "ru" ? "Открыть папку" : "Open folder"}
          </button>
          <button
            class="context-menu-item"
            onclick={() => excludePatternFromTree(ctxNode.path)}
          >
            🚫 {$locale === "ru" ? "Исключить эту папку" : "Exclude this folder"}
          </button>
          <button
            class="context-menu-item"
            onclick={() => excludePatternFromTree(ctxNode.name)}
          >
            🚫 {$locale === "ru" ? `Исключить все «${ctxNode.name}»` : `Exclude all "${ctxNode.name}"`}
          </button>
          <button
            class="context-menu-item"
            onclick={() => importGitignoreFromTree(ctxNode.path)}
          >
            📥 {$locale === "ru" ? "Импортировать .gitignore" : "Import .gitignore"}
          </button>
        {/if}
      </div>
    </div>
  {/if}
</div>

<!-- SETTINGS MODAL -->
{#if showSettings}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={() => showSettings = false}
  >
    <!-- Modal Card -->
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="modal-card"
      role="dialog"
      aria-modal="true"
      aria-labelledby="settings-heading"
      tabindex="-1"
      onclick={e => e.stopPropagation()}
    >
      <div class="modal-header">
        <h2 id="settings-heading">{$t("settingsHeading")}</h2>
        <button class="close-btn" onclick={() => showSettings = false} aria-label={$locale === 'ru' ? 'Закрыть' : 'Close'}>✕</button>
      </div>

      <!-- Settings Tabs Navigation -->
      <div class="modal-nav">
        <button
          class="modal-nav-btn"
          class:active={settingsTab === 'folders'}
          onclick={() => settingsTab = 'folders'}
        >
          📁 {$t("foldersTab")} ({watchedFolders.length})
        </button>
        <button
          class="modal-nav-btn"
          class:active={settingsTab === 'retention'}
          onclick={() => settingsTab = 'retention'}
        >
          ⏳ {$t("retentionTab")}
        </button>
        <button
          class="modal-nav-btn"
          class:active={settingsTab === 'ignores'}
          onclick={() => { settingsTab = 'ignores'; loadActiveGitignoreRules(); }}
        >
          🚫 {$t("ignoresTab")} ({settings.ignore_patterns.length})
        </button>
        <button
          class="modal-nav-btn"
          class:active={settingsTab === 'system'}
          onclick={() => settingsTab = 'system'}
        >
          ⚙️ {$t("systemTab")}
        </button>
        <button
          class="modal-nav-btn"
          class:active={settingsTab === 'about'}
          onclick={() => { settingsTab = 'about'; if (!updateResult && !isCheckingUpdates) handleCheckUpdates(false); }}
        >
          ℹ️ {$locale === 'ru' ? 'О программе' : 'About'}
          {#if updateResult?.has_update}
            <span class="pulse-dot" style="margin-left: 4px;"></span>
          {/if}
        </button>
      </div>

      <div class="modal-body">
        {#if settingsTab === 'folders'}
          <section class="settings-section">
            <h3>{$t("watchedFoldersHeading")}</h3>
            <p class="section-desc">{$t("watchedFoldersDesc")}</p>

            <div class="add-folder-row">
              <input
                type="text"
                placeholder={$t("folderPathPlaceholder")}
                bind:value={newFolderPath}
                class="settings-input"
              />
              <button class="btn-secondary" onclick={browseFolder}>{$t("browse")}</button>
              <button class="btn-primary" onclick={addFolder}>{$t("addFolder")}</button>
            </div>

            <div class="folders-list">
              {#if watchedFolders.length === 0}
                <div class="empty-hint">{$t("noFoldersHint")}</div>
              {:else}
                {#each watchedFolders as folder}
                  <div class="folder-row">
                    <span class="folder-path" title={folder.path}>📁 {folder.path}</span>
                    <button class="remove-btn" onclick={() => removeFolder(folder.id, folder.path)} title={$t("removeFromWatching")}>🗑</button>
                  </div>
                {/each}
              {/if}
            </div>
          </section>

        {:else if settingsTab === 'retention'}
          <section class="settings-section">
            <h3>{$t("retentionHeading")}</h3>
            <p class="section-desc">{$t("retentionDesc")}</p>

            <div class="form-grid">
              <label class="form-field">
                <span class="field-label">{$t("retentionDaysLabel")}</span>
                <input
                  type="number"
                  min="0"
                  bind:value={settings.retention_days}
                  onchange={saveAppSettings}
                  class="settings-input number-input"
                />
                <small class="field-hint">{$t("retentionDaysHint")}</small>
              </label>

              <label class="form-field">
                <span class="field-label">{$t("maxVersionsLabel")}</span>
                <input
                  type="number"
                  min="0"
                  bind:value={settings.max_versions_per_file}
                  onchange={saveAppSettings}
                  class="settings-input number-input"
                />
                <small class="field-hint">{$t("maxVersionsHint")}</small>
              </label>
            </div>

            <div class="prune-box">
              <div class="prune-info">
                <h4>{$t("manualPruneHeading")}</h4>
                <p>{$t("manualPruneDesc")}</p>
              </div>
              <button class="btn-secondary" onclick={runStoragePrune} disabled={isPruning}>
                {isPruning ? $t("cleaning") : $t("cleanOldVersions")}
              </button>
            </div>
          </section>

        {:else if settingsTab === 'ignores'}
          <section class="settings-section">
            <h3>{$t("ignoreHeading")}</h3>
            <p class="section-desc">{$t("ignoreDesc")}</p>

            <div class="toggle-row" style="margin-bottom: 12px;">
              <div class="toggle-info">
                <strong>{$locale === "ru" ? "Автоматически учитывать .gitignore" : "Respect .gitignore automatically"}</strong>
                <p>{$locale === "ru" ? "Игнорировать файлы и папки из .gitignore на всех уровнях проекта" : "Automatically ignore files and directories matched by .gitignore"}</p>
              </div>
              <button
                class="toggle-switch"
                class:active={settings.respect_gitignore}
                onclick={toggleRespectGitignore}
                aria-label="Toggle .gitignore"
              >
                <span class="toggle-knob"></span>
              </button>
            </div>

            <div class="add-folder-row">
              <input
                type="text"
                placeholder={$t("ignorePatternPlaceholder")}
                bind:value={newIgnorePattern}
                class="settings-input"
              />
              <button class="btn-primary" onclick={addIgnorePattern}>{$t("addRule")}</button>
              <button class="btn-secondary" onclick={purgeIgnoredFiles} title={$locale === "ru" ? "Удалить из истории уже попавшие туда файлы по текущим исключениям и .gitignore" : "Remove tracked files matching current exclusions and .gitignore"}>
                🧹 {$locale === "ru" ? "Очистить БД" : "Purge DB"}
              </button>
            </div>

            <div class="tags-container">
              {#each settings.ignore_patterns as pattern}
                <span class="tag-pill">
                  {pattern}
                  <button class="tag-remove" onclick={() => removeIgnorePattern(pattern)} title={$locale === 'ru' ? 'Удалить' : 'Remove'}>✕</button>
                </span>
              {/each}
            </div>

            {#if settings.respect_gitignore && activeGitignoreGroups.length > 0}
              <div class="gitignore-preview-block">
                <div class="gitignore-preview-title">
                  {$locale === "ru" ? "Из .gitignore (динамически)" : "From .gitignore (dynamic)"}
                </div>
                {#each activeGitignoreGroups as group}
                  <div class="gitignore-group">
                    <div class="gitignore-source" title={group.source}>{group.source}</div>
                    <div class="tags-container">
                      {#each group.rules as rule}
                        <span class="tag-pill gitignore-pill">{rule}</span>
                      {/each}
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </section>

        {:else if settingsTab === 'system'}
          <section class="settings-section">
            <h3>{$t("systemHeading")}</h3>

            <div class="toggle-row">
              <div class="toggle-info">
                <strong>{$t("languageTitle")}</strong>
                <p>{$t("languageDesc")}</p>
              </div>
              <select
                bind:value={settings.language}
                onchange={handleLanguageChange}
                class="settings-select"
              >
                <option value="ru">Русский (RU)</option>
                <option value="en">English (EN)</option>
              </select>
            </div>

            <div class="toggle-row">
              <div class="toggle-info">
                <strong>{$t("autostartTitle")}</strong>
                <p>{$t("autostartDesc")}</p>
              </div>
              <input
                type="checkbox"
                bind:checked={settings.autostart}
                onchange={saveAppSettings}
                class="custom-toggle"
              />
            </div>

            <div class="toggle-row">
              <div class="toggle-info">
                <strong>{$t("explorerMenuTitle")}</strong>
                <p>{$t("explorerMenuDesc")}</p>
              </div>
              <input
                type="checkbox"
                bind:checked={explorerContextMenu}
                onchange={toggleExplorerContextMenu}
                class="custom-toggle"
              />
            </div>

            <div class="toggle-row">
              <div class="toggle-info">
                <strong>{$t("themeTitle")}</strong>
                <p>{$t("themeDesc")}</p>
              </div>
              <select
                bind:value={settings.theme}
                onchange={saveAppSettings}
                class="settings-select"
              >
                <option value="dark">{$t("themeDark")}</option>
                <option value="light">{$t("themeLight")}</option>
              </select>
            </div>
          </section>
        {:else if settingsTab === 'about'}
          <section class="settings-section">
            <div class="about-card">
              <div class="about-header">
                <div class="about-logo">U</div>
                <div class="about-title-block">
                  <div class="about-name-row">
                    <span class="about-name">UndoItLinux</span>
                    <span class="about-version-pill">v{appVersion}</span>
                  </div>
                  <span class="about-tagline">
                    {$locale === 'ru'
                      ? 'Локальная машина времени и версионирование файлов для Linux'
                      : 'Local Time Machine & continuous file versioning for Linux'}
                  </span>
                </div>
              </div>

              <div class="updater-block">
                <div class="updater-status-row">
                  <div class="updater-status-info">
                    {#if isCheckingUpdates}
                      <div class="status-indicator checking">
                        <span>⏳ {$locale === 'ru' ? 'Проверка обновлений...' : 'Checking for updates...'}</span>
                      </div>
                    {:else if updateResult?.has_update}
                      <div class="status-indicator available">
                        <span class="pulse-dot"></span>
                        <span>
                          {$locale === 'ru' ? 'Доступно обновление' : 'Update available'}:
                          <strong>{updateResult.latest_version}</strong>
                        </span>
                      </div>
                    {:else if updateResult && !updateResult.has_update}
                      <div class="status-indicator latest">
                        <span>✓ {$locale === 'ru' ? 'Установлена актуальная версия' : 'You are up to date'}</span>
                      </div>
                    {:else if updateError && updateError !== 'Cooldown' && updateError !== 'Автопроверка отключена'}
                      <div class="status-indicator error">
                        <span>{$locale === 'ru' ? 'Не удалось проверить обновления' : 'Failed to check updates'}</span>
                      </div>
                    {:else}
                      <div class="status-indicator idle">
                        <span>{$locale === 'ru' ? `Текущая версия: v${appVersion}` : `Current version: v${appVersion}`}</span>
                      </div>
                    {/if}
                  </div>

                  <button
                    class="btn-secondary"
                    onclick={() => handleCheckUpdates(true)}
                    disabled={isCheckingUpdates || isDownloadingUpdate}
                  >
                    {isCheckingUpdates
                      ? ($locale === 'ru' ? 'Проверка...' : 'Checking...')
                      : ($locale === 'ru' ? 'Проверить обновления' : 'Check for updates')}
                  </button>
                </div>

                {#if updateResult?.has_update}
                  <div class="update-downloads-card">
                    <div class="downloads-actions">
                      {#if updateResult.appimage_url}
                        <button
                          class="btn-primary"
                          disabled={isDownloadingUpdate}
                          onclick={() => handleDownloadUpdate(
                            updateResult!.appimage_url!,
                            updateResult!.is_running_appimage ? 'appimage-self' : 'download'
                          )}
                        >
                          {#if isDownloadingUpdate}
                            ⏳ {$locale === 'ru' ? 'Загрузка...' : 'Downloading...'}
                          {:else if updateResult.is_running_appimage}
                            🚀 {$locale === 'ru' ? 'Обновить и перезапустить (AppImage)' : 'Update & Restart (AppImage)'}
                          {:else}
                            ⬇ {$locale === 'ru' ? 'Скачать AppImage' : 'Download AppImage'}
                          {/if}
                        </button>
                      {/if}
                      {#if updateResult.rpm_url}
                        <button
                          class="btn-secondary"
                          disabled={isDownloadingUpdate}
                          onclick={() => handleDownloadUpdate(updateResult!.rpm_url!, 'download')}
                        >
                          📦 .rpm
                        </button>
                      {/if}
                      {#if updateResult.deb_url}
                        <button
                          class="btn-secondary"
                          disabled={isDownloadingUpdate}
                          onclick={() => handleDownloadUpdate(updateResult!.deb_url!, 'download')}
                        >
                          📦 .deb
                        </button>
                      {/if}
                      {#if updateResult.portable_url}
                        <button
                          class="btn-secondary"
                          disabled={isDownloadingUpdate}
                          onclick={() => handleDownloadUpdate(updateResult!.portable_url!, 'download')}
                        >
                          🗜 Portable (.tar.gz)
                        </button>
                      {/if}
                      {#if updateResult.release_url}
                        <button
                          class="btn-secondary"
                          onclick={() => openExternalLink(updateResult!.release_url)}
                        >
                          {$locale === 'ru' ? 'Примечания к релизу →' : 'Release notes →'}
                        </button>
                      {/if}
                    </div>
                  </div>
                {/if}

                <div class="toggle-row" style="margin-top: 8px; padding-top: 8px; border-top: 1px solid var(--border-color);">
                  <div class="toggle-info">
                    <strong>{$locale === 'ru' ? 'Автоматическая проверка обновлений' : 'Auto-check for updates'}</strong>
                    <p>{$locale === 'ru' ? 'Проверять новые релизы на GitHub при запуске и раз в неделю' : 'Check GitHub releases on startup and weekly'}</p>
                  </div>
                  <button
                    class="toggle-switch"
                    class:active={settings.auto_check_updates}
                    onclick={toggleAutoCheckUpdates}
                    aria-label="Toggle auto updates"
                  >
                    <span class="toggle-knob"></span>
                  </button>
                </div>
              </div>

              <div class="about-links-grid">
                <button class="about-link-item" onclick={() => openExternalLink('https://github.com/kobaltgit/UndoItLinux')}>
                  <span>🔗 {$locale === 'ru' ? 'Репозиторий GitHub' : 'GitHub Repository'}</span>
                </button>
                <button class="about-link-item" onclick={() => openExternalLink('https://github.com/kobaltgit/UndoItLinux/issues')}>
                  <span>🐞 {$locale === 'ru' ? 'Сообщить об ошибке (Issues)' : 'Report an Issue'}</span>
                </button>
                <button class="about-link-item" onclick={() => openExternalLink('https://github.com/kobaltgit/UndoItLinux/releases')}>
                  <span>🚀 {$locale === 'ru' ? 'Все релизы' : 'All Releases'}</span>
                </button>
                <button class="about-link-item" onclick={() => openExternalLink('https://github.com/kobaltgit/UndoItLinux/blob/main/LICENSE')}>
                  <span>📄 {$locale === 'ru' ? 'Лицензия MIT' : 'MIT License'}</span>
                </button>
              </div>
            </div>
          </section>
        {/if}

        {#if stats}
          <section class="settings-section stats-summary">
            <h3>{$t("storageStatsHeading")}</h3>
            <div class="stats-pills">
              <span>{$t("statsVersions")}: <strong>{stats.total_versions}</strong></span>
              <span>{$t("statsOriginal")}: <strong>{formatBytes(stats.total_original_bytes)}</strong></span>
              <span>{$t("statsCompressed")}: <strong>{formatBytes(stats.total_compressed_bytes)}</strong></span>
              <span class="pill-green">{$t("statsSavings")}: <strong>{stats.saved_ratio.toFixed(1)}%</strong></span>
            </div>
          </section>
        {/if}
      </div>

      <div class="modal-footer">
        <button class="btn-primary" onclick={() => showSettings = false}>{$locale === 'ru' ? 'Закрыть' : 'Close'}</button>
      </div>
    </div>
  </div>
{/if}

<style>
  :global(:root) {
    --bg-main: #0b0f19;
    --bg-panel: #111827;
    --bg-subtle: #1f2937;
    --bg-hover: #283548;
    --border-color: #1f293d;
    --text-main: #f3f4f6;
    --text-muted: #9ca3af;
    --accent: #3b82f6;
    --accent-glow: rgba(59, 130, 246, 0.4);
    --diff-add-bg: rgba(34, 197, 94, 0.12);
    --diff-add-text: #4ade80;
    --diff-del-bg: rgba(239, 68, 68, 0.12);
    --diff-del-text: #f87171;
  }

  :global([data-theme="light"]) {
    --bg-main: #f8fafc;
    --bg-panel: #ffffff;
    --bg-subtle: #f1f5f9;
    --bg-hover: #e2e8f0;
    --border-color: #cbd5e1;
    --text-main: #0f172a;
    --text-muted: #64748b;
    --accent: #2563eb;
    --accent-glow: rgba(37, 99, 235, 0.3);
    --diff-add-bg: rgba(34, 197, 94, 0.15);
    --diff-add-text: #166534;
    --diff-del-bg: rgba(239, 68, 68, 0.15);
    --diff-del-text: #991b1b;
  }

  .app-layout {
    display: flex;
    width: 100vw;
    height: 100vh;
    background: var(--bg-main);
    color: var(--text-main);
    user-select: none;
  }

  /* TOAST */
  .toast {
    position: fixed;
    bottom: 24px;
    right: 24px;
    background: #1f2937;
    color: #f3f4f6;
    border: 1px solid var(--accent);
    padding: 12px 20px;
    border-radius: 8px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
    z-index: 1000;
    font-size: 13px;
    font-weight: 500;
    animation: toast-in 0.2s ease-out;
  }

  @keyframes toast-in {
    from { opacity: 0; transform: translateY(10px); }
    to { opacity: 1; transform: translateY(0); }
  }

  /* SIDEBAR */
  .sidebar {
    width: 320px;
    min-width: 280px;
    background: var(--bg-panel);
    border-right: 1px solid var(--border-color);
    display: flex;
    flex-direction: column;
  }

  .sidebar-header {
    padding: 16px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    border-bottom: 1px solid var(--border-color);
  }

  .logo {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .logo-shield {
    width: 28px;
    height: 28px;
    color: var(--accent);
    filter: drop-shadow(0 0 8px var(--accent-glow));
  }

  .logo-text {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }

  .logo-title {
    font-size: 18px;
    font-weight: 700;
    letter-spacing: -0.5px;
  }

  .logo-badge {
    font-size: 11px;
    background: var(--bg-subtle);
    padding: 2px 6px;
    border-radius: 6px;
    color: var(--text-muted);
    font-weight: 600;
  }

  .status-indicator {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: #22c55e;
  }

  .status-indicator.paused {
    color: #f59e0b;
  }

  .status-dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: currentColor;
    box-shadow: 0 0 8px currentColor;
  }

  .search-container {
    padding: 12px 16px;
    border-bottom: 1px solid var(--border-color);
  }

  .search-input {
    width: 100%;
    padding: 8px 12px;
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    color: var(--text-main);
    font-size: 13px;
    outline: none;
    transition: border-color 0.2s;
  }

  .search-input:focus {
    border-color: var(--accent);
  }

  /* VIEW TOGGLE BAR */
  .view-toggle-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border-color);
    background: var(--bg-panel);
    gap: 8px;
  }

  .view-mode-tabs {
    display: inline-flex;
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    border-radius: 6px;
    padding: 2px;
    gap: 2px;
  }

  .view-mode-btn {
    border: none;
    background: transparent;
    color: var(--text-muted);
    border-radius: 4px;
    padding: 4px 8px;
    font-size: 11px;
    font-weight: 500;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    transition: all 0.15s ease;
  }

  .view-mode-btn:hover {
    color: var(--text-main);
  }

  .view-mode-btn.active {
    background: var(--bg-subtle);
    color: var(--text-main);
    font-weight: 600;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.15);
  }

  .tree-quick-actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .tree-action-btn {
    width: 24px;
    height: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    border-radius: 5px;
    color: var(--text-muted);
    cursor: pointer;
    transition: all 0.15s ease;
    padding: 0;
  }

  .tree-action-btn:hover {
    color: var(--text-main);
    background: var(--bg-hover);
    border-color: var(--accent);
  }

  /* TREE VIEW STYLES */
  .tree-container {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tree-folder-group {
    position: relative;
  }

  .tree-folder-header {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px 6px calc(6px + var(--depth, 0) * 14px);
    background: transparent;
    border: none;
    border-radius: 6px;
    color: var(--text-main);
    cursor: pointer;
    text-align: left;
    transition: background 0.15s;
    font-family: inherit;
  }

  .tree-folder-header:hover {
    background: var(--bg-hover);
  }

  .tree-folder-header.is-root {
    font-weight: 600;
    color: var(--text-main);
  }

  .folder-chevron {
    width: 14px;
    height: 14px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-muted);
    transition: transform 0.15s ease;
    flex-shrink: 0;
  }

  .folder-chevron.expanded {
    transform: rotate(90deg);
  }

  .folder-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    color: #eab308;
    flex-shrink: 0;
  }

  .folder-icon.is-expanded {
    color: #f59e0b;
  }

  .folder-name {
    flex: 1;
    min-width: 0;
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .folder-counts {
    font-size: 10px;
    background: var(--bg-main);
    color: var(--text-muted);
    padding: 1px 6px;
    border-radius: 8px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .tree-folder-children {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .tree-folder-children::before {
    content: "";
    position: absolute;
    left: calc(12px + var(--depth, 0) * 14px);
    top: 2px;
    bottom: 4px;
    width: 1px;
    background: var(--border-color);
    opacity: 0.4;
    pointer-events: none;
  }

  .file-item.tree-file-item {
    padding: 5px 8px 5px calc(6px + var(--depth, 0) * 14px + 14px);
    gap: 8px;
    margin-bottom: 1px;
    border-radius: 6px;
  }

  .file-item.tree-file-item .file-name {
    font-size: 12px;
  }

  .file-item.tree-file-item .file-time {
    font-size: 10px;
  }

  .files-list {
    flex: 1;
    overflow-y: auto;
    padding: 8px;
  }

  .empty-files {
    padding: 30px 16px;
    text-align: center;
    color: var(--text-muted);
    font-size: 13px;
  }

  .file-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border: none;
    background: transparent;
    border-radius: 8px;
    color: var(--text-main);
    cursor: pointer;
    text-align: left;
    transition: background 0.15s;
    margin-bottom: 4px;
  }

  .file-item:hover {
    background: var(--bg-hover);
  }

  .file-item.active {
    background: var(--bg-subtle);
    border: 1px solid var(--border-color);
  }

  .file-icon {
    color: var(--accent);
    display: flex;
    align-items: center;
  }

  .file-info {
    flex: 1;
    min-width: 0;
  }

  .file-name {
    display: block;
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .file-time {
    display: block;
    font-size: 11px;
    color: var(--text-muted);
  }

  .version-badge {
    background: var(--bg-main);
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 10px;
    color: var(--text-muted);
    font-weight: 600;
    flex-shrink: 0;
  }

  .tree-filter-pill {
    font-size: 10px;
    font-weight: 600;
    padding: 2px 6px !important;
    width: auto !important;
  }

  .tree-filter-pill.active {
    background: rgba(56, 189, 248, 0.18);
    color: #38bdf8;
    border-color: rgba(56, 189, 248, 0.45);
  }

  .recency-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    flex-shrink: 0;
  }

  .recency-dot.recent {
    background: #10b981;
    box-shadow: 0 0 6px rgba(16, 185, 129, 0.8);
  }

  .recency-dot.today {
    background: rgba(16, 185, 129, 0.45);
  }

  .file-item,
  .tree-file-item,
  .tree-folder-header {
    position: relative;
    overflow: hidden;
  }

  .file-item[data-heat="0"] .file-name {
    opacity: 0.72;
  }
  .file-item[data-heat="0"] .version-badge {
    opacity: 0.55;
  }

  .file-item[data-heat="1"],
  .tree-folder-header[data-heat="1"] {
    box-shadow: inset 2.5px 0 0 #38bdf8;
  }
  .file-item[data-heat="2"] {
    box-shadow: inset 2.5px 0 0 #f59e0b;
    background: rgba(245, 158, 11, 0.06);
  }
  .tree-folder-header[data-heat="2"] {
    box-shadow: inset 2.5px 0 0 #f59e0b;
  }
  .file-item[data-heat="3"] {
    box-shadow: inset 3px 0 0 #f97316;
    background: rgba(249, 115, 22, 0.1);
  }
  .tree-folder-header[data-heat="3"] {
    box-shadow: inset 3px 0 0 #f97316;
  }

  .flat-group-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 6px 8px 4px;
    margin-top: 6px;
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
    letter-spacing: 0.02em;
  }

  .flat-group-header:first-child {
    margin-top: 0;
  }

  .flat-group-count {
    font-size: 10px;
    opacity: 0.7;
  }

  .version-badge[data-heat="1"],
  .folder-counts.has-modified[data-heat="1"] {
    background: rgba(56, 189, 248, 0.15);
    color: #38bdf8;
  }
  .version-badge[data-heat="2"],
  .folder-counts.has-modified[data-heat="2"] {
    background: rgba(245, 158, 11, 0.18);
    color: #f59e0b;
  }
  .version-badge[data-heat="3"],
  .folder-counts.has-modified[data-heat="3"] {
    background: rgba(249, 115, 22, 0.22);
    color: #fb923c;
  }

  .heat-bar {
    position: absolute;
    left: 0;
    bottom: 0;
    height: 2px;
    border-radius: 1px;
    pointer-events: none;
    opacity: 0.7;
  }
  .heat-bar[data-heat="1"] {
    background: #38bdf8;
  }
  .heat-bar[data-heat="2"] {
    background: #f59e0b;
  }
  .heat-bar[data-heat="3"] {
    background: #f97316;
  }

  .tree-context-backdrop {
    position: fixed;
    inset: 0;
    z-index: 9999;
  }

  .tree-context-menu {
    position: fixed;
    min-width: 220px;
    background: var(--bg-panel);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    padding: 5px;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.45);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .context-menu-item {
    width: 100%;
    text-align: left;
    background: transparent;
    border: none;
    color: var(--text-main);
    font-size: 12px;
    font-family: inherit;
    padding: 7px 10px;
    border-radius: 6px;
    cursor: pointer;
    display: flex;
    align-items: center;
    gap: 8px;
    transition: background 0.12s;
  }

  .context-menu-item:hover {
    background: var(--bg-hover);
  }

  .context-menu-item.danger {
    color: #f87171;
  }

  .context-menu-item.danger:hover {
    background: rgba(248, 113, 113, 0.12);
  }

  .context-menu-sep {
    height: 1px;
    background: var(--border-color);
    margin: 3px 6px;
  }

  .toggle-switch {
    position: relative;
    width: 42px;
    height: 24px;
    border-radius: 999px;
    border: 1px solid var(--border-color);
    background: var(--bg-main);
    padding: 0;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 0.2s ease, border-color 0.2s ease;
  }

  .toggle-switch.active {
    background: var(--accent, #38bdf8);
    border-color: var(--accent, #38bdf8);
  }

  .toggle-knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: #ffffff;
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
    transition: transform 0.2s ease;
  }

  .toggle-switch.active .toggle-knob {
    transform: translateX(18px);
  }

  .gitignore-preview-block {
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid var(--border-color);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .gitignore-preview-title {
    font-size: 12px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .gitignore-group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .gitignore-source {
    font-size: 11px;
    color: var(--text-muted);
    font-family: monospace;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .tag-pill.gitignore-pill {
    opacity: 0.78;
    border-style: dashed;
  }

  .sidebar-footer {
    padding: 12px 16px;
    border-top: 1px solid var(--border-color);
    display: flex;
    gap: 8px;
  }

  .footer-btn {
    flex: 1;
    padding: 8px;
    background: var(--bg-subtle);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    color: var(--text-main);
    font-size: 12px;
    cursor: pointer;
    transition: background 0.2s;
  }

  .footer-btn:hover {
    background: var(--bg-hover);
  }

  /* MAIN CONTENT */
  .main-content {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .empty-dashboard {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 40px;
    text-align: center;
  }

  .hero-shield {
    width: 64px;
    height: 64px;
    color: var(--accent);
    margin-bottom: 20px;
    filter: drop-shadow(0 0 16px var(--accent-glow));
  }

  .empty-hero h2 {
    font-size: 22px;
    font-weight: 600;
    margin-bottom: 8px;
  }

  .empty-hero p {
    color: var(--text-muted);
    font-size: 14px;
    max-width: 540px;
    margin-bottom: 24px;
    line-height: 1.5;
  }

  .hero-actions {
    margin-bottom: 40px;
  }

  .stats-grid {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 16px;
    width: 100%;
    max-width: 760px;
  }

  .stat-card {
    background: var(--bg-panel);
    border: 1px solid var(--border-color);
    padding: 20px;
    border-radius: 12px;
    text-align: center;
  }

  .stat-card.highlight .stat-value {
    color: #22c55e;
  }

  .stat-value {
    font-size: 26px;
    font-weight: 700;
    margin-bottom: 4px;
  }

  .stat-label {
    font-size: 12px;
    color: var(--text-muted);
  }

  /* WORKSPACE */
  .workspace {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .workspace-header {
    padding: 16px 24px;
    border-bottom: 1px solid var(--border-color);
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--bg-panel);
  }

  .file-title {
    font-size: 18px;
    font-weight: 600;
    margin-bottom: 2px;
  }

  .file-path {
    font-size: 12px;
    color: var(--text-muted);
    max-width: 500px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .header-actions {
    display: flex;
    gap: 8px;
  }

  .btn-primary {
    background: var(--accent);
    color: #fff;
    border: none;
    padding: 8px 16px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    box-shadow: 0 0 12px var(--accent-glow);
    transition: opacity 0.2s;
  }

  .btn-primary:hover:not(:disabled) {
    opacity: 0.9;
  }

  .btn-primary:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .btn-secondary {
    background: var(--bg-subtle);
    color: var(--text-main);
    border: 1px solid var(--border-color);
    padding: 8px 14px;
    border-radius: 8px;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }

  .btn-secondary:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .btn-ghost {
    background: transparent;
    color: var(--text-muted);
    border: 1px solid var(--border-color);
    padding: 6px 12px;
    border-radius: 8px;
    font-size: 12px;
    cursor: pointer;
  }

  .btn-ghost:hover:not(:disabled) {
    color: var(--text-main);
    background: var(--bg-subtle);
  }

  .btn-ghost.danger:hover {
    color: #f87171;
    border-color: #ef4444;
  }

  /* TIMELINE */
  .timeline-bar {
    padding: 14px 24px;
    background: var(--bg-main);
    border-bottom: 1px solid var(--border-color);
  }

  .timeline-meta {
    display: flex;
    gap: 16px;
    font-size: 13px;
    margin-bottom: 10px;
    align-items: center;
  }

  .timeline-heading {
    font-weight: 600;
  }

  .timeline-date {
    color: var(--text-muted);
  }

  .timeline-size {
    margin-left: auto;
    font-size: 12px;
    color: var(--text-muted);
  }

  .zstd-tag {
    background: rgba(59, 130, 246, 0.15);
    color: var(--accent);
    padding: 2px 6px;
    border-radius: 4px;
    margin-left: 6px;
    font-weight: 500;
  }

  .scrubber-track {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .scrubber-slider {
    width: 100%;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .scrubber-ticks {
    display: flex;
    justify-content: space-between;
    font-size: 11px;
    color: var(--text-muted);
  }

  /* TAB CONTROLS */
  .tab-controls {
    padding: 8px 24px;
    border-bottom: 1px solid var(--border-color);
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--bg-panel);
  }

  .tabs-group {
    display: flex;
    gap: 4px;
  }

  .tab-btn {
    background: transparent;
    border: none;
    padding: 6px 12px;
    border-radius: 6px;
    color: var(--text-muted);
    font-size: 13px;
    cursor: pointer;
  }

  .tab-btn.active {
    background: var(--bg-subtle);
    color: var(--text-main);
    font-weight: 600;
  }

  .compare-switch {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
  }

  .compare-label {
    color: var(--text-muted);
  }

  .compare-btn {
    background: transparent;
    border: 1px solid var(--border-color);
    padding: 4px 10px;
    border-radius: 6px;
    color: var(--text-muted);
    font-size: 12px;
    cursor: pointer;
  }

  .compare-btn.active {
    background: var(--bg-subtle);
    border-color: var(--accent);
    color: var(--accent);
    font-weight: 600;
  }

  /* VIEWER */
  .viewer-container {
    flex: 1;
    overflow-y: auto;
    background: var(--bg-main);
    display: flex;
    flex-direction: column;
  }

  .diff-header-summary {
    padding: 8px 24px;
    font-size: 12px;
    border-bottom: 1px solid var(--border-color);
    display: flex;
    gap: 12px;
  }

  .add-badge {
    color: #22c55e;
    font-weight: 600;
  }

  .del-badge {
    color: #ef4444;
    font-weight: 600;
  }

  .diff-viewer {
    font-family: 'Consolas', 'Fira Code', monospace;
    font-size: 12px;
    line-height: 20px;
  }

  .diff-row {
    display: flex;
    width: 100%;
  }

  .diff-row.insert {
    background: var(--diff-add-bg);
    color: var(--diff-add-text);
  }

  .diff-row.delete {
    background: var(--diff-del-bg);
    color: var(--diff-del-text);
  }

  .line-num {
    width: 48px;
    padding: 0 8px;
    text-align: right;
    color: var(--text-muted);
    user-select: none;
    opacity: 0.6;
    border-right: 1px solid var(--border-color);
  }

  .line-sign {
    width: 24px;
    text-align: center;
    user-select: none;
    font-weight: bold;
  }

  .line-code {
    flex: 1;
    margin: 0;
    padding: 0 8px;
    white-space: pre-wrap;
    word-break: break-all;
    user-select: text;
  }

  .content-viewer {
    padding: 16px 24px;
  }

  .code-block {
    font-family: 'Consolas', 'Fira Code', monospace;
    font-size: 13px;
    line-height: 1.6;
    margin: 0;
    white-space: pre-wrap;
    user-select: text;
  }

  /* IMAGE & BINARY VISUALIZER */
  .diff-controls-right {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .image-mode-switch {
    display: flex;
    gap: 4px;
    background: var(--bg-subtle);
    padding: 2px;
    border-radius: 6px;
    border: 1px solid var(--border-color);
  }

  .zoom-controls {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .zoom-level {
    font-size: 12px;
    color: var(--text-muted);
    min-width: 42px;
    text-align: center;
    font-weight: 500;
  }

  .image-loading-state {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    height: 300px;
    gap: 16px;
    color: var(--text-muted);
    font-size: 14px;
  }

  .spinner {
    width: 32px;
    height: 32px;
    border: 3px solid var(--border-color);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to { transform: rotate(360deg); }
  }

  .image-notice-box {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    margin: 16px 24px;
    padding: 14px 18px;
    background: var(--bg-panel);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    font-size: 13px;
  }

  .image-notice-box p {
    margin: 4px 0 0 0;
    color: var(--text-muted);
    font-size: 12px;
  }

  .notice-icon {
    font-size: 18px;
  }

  .single-image-box {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    overflow: auto;
  }

  .preview-img {
    max-width: 90%;
    max-height: 70vh;
    object-fit: contain;
    border-radius: 8px;
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.5);
    border: 1px solid var(--border-color);
  }

  /* SPLIT SLIDER */
  .split-slider-wrapper {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 20px;
    gap: 16px;
    overflow: hidden;
  }

  .split-slider-container {
    position: relative;
    max-width: 95%;
    max-height: 65vh;
    border-radius: 10px;
    overflow: hidden;
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.6);
    border: 1px solid var(--border-color);
    background-color: #0d121f;
    background-image: 
      linear-gradient(45deg, #172033 25%, transparent 25%),
      linear-gradient(-45deg, #172033 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #172033 75%),
      linear-gradient(-45deg, transparent 75%, #172033 75%);
    background-size: 20px 20px;
    background-position: 0 0, 0 10px, 10px -10px, -10px 0px;
    display: flex;
    align-items: center;
    justify-content: center;
    user-select: none;
  }

  .split-img {
    display: block;
    max-width: 100%;
    max-height: 65vh;
    object-fit: contain;
  }

  .split-overlay {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: none;
  }

  .split-overlay .split-img {
    width: 100%;
    height: 100%;
  }

  .split-divider {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: #fff;
    box-shadow: 0 0 12px rgba(59, 130, 246, 0.8), 0 0 4px #fff;
    pointer-events: none;
    z-index: 10;
    transform: translateX(-50%);
  }

  .split-handle {
    position: absolute;
    top: 50%;
    left: 50%;
    transform: translate(-50%, -50%);
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: #1e293b;
    border: 2px solid #fff;
    display: flex;
    align-items: center;
    justify-content: center;
    color: #fff;
    font-size: 13px;
    font-weight: 700;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.6);
  }

  .split-tag {
    position: absolute;
    top: 12px;
    padding: 4px 10px;
    border-radius: 6px;
    font-size: 11px;
    font-weight: 600;
    backdrop-filter: blur(8px);
    border: 1px solid rgba(255, 255, 255, 0.15);
    z-index: 12;
    pointer-events: none;
  }

  .split-tag.left {
    left: 12px;
    background: rgba(30, 41, 59, 0.85);
    color: #38bdf8;
  }

  .split-tag.right {
    right: 12px;
    background: rgba(30, 41, 59, 0.85);
    color: #a78bfa;
  }

  .split-input-range {
    position: absolute;
    top: 0;
    left: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: ew-resize;
    z-index: 20;
    margin: 0;
  }

  .slider-presets-bar {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .slider-val-badge {
    font-size: 12px;
    font-weight: 700;
    color: var(--accent);
    min-width: 40px;
  }

  .preset-btn {
    background: var(--bg-panel);
    border: 1px solid var(--border-color);
    color: var(--text-muted);
    font-size: 11px;
    padding: 4px 10px;
    border-radius: 6px;
    cursor: pointer;
    transition: all 0.15s;
  }

  .preset-btn:hover {
    color: var(--text-main);
    background: var(--bg-subtle);
  }

  .preset-btn.active {
    background: var(--accent);
    color: #fff;
    border-color: var(--accent);
    font-weight: 600;
  }

  /* SIDE BY SIDE */
  .side-by-side-grid {
    flex: 1;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    padding: 20px;
    overflow: auto;
  }

  .side-card {
    background: var(--bg-panel);
    border: 1px solid var(--border-color);
    border-radius: 10px;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .side-card-header {
    padding: 10px 16px;
    border-bottom: 1px solid var(--border-color);
    display: flex;
    justify-content: space-between;
    align-items: center;
    font-size: 13px;
    background: var(--bg-subtle);
  }

  .side-card-title {
    font-weight: 600;
  }

  .side-image-box {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 16px;
    min-height: 280px;
    background-color: #0d121f;
    background-image: 
      linear-gradient(45deg, #172033 25%, transparent 25%),
      linear-gradient(-45deg, #172033 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #172033 75%),
      linear-gradient(-45deg, transparent 75%, #172033 75%);
    background-size: 16px 16px;
    background-position: 0 0, 0 8px, 8px -8px, -8px 0px;
  }

  .side-img {
    max-width: 100%;
    max-height: 55vh;
    object-fit: contain;
    border-radius: 6px;
  }

  /* IMAGE SINGLE VIEW */
  .image-single-view {
    flex: 1;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .image-viewport {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    overflow: auto;
    background-color: #0d121f;
    background-image: 
      linear-gradient(45deg, #172033 25%, transparent 25%),
      linear-gradient(-45deg, #172033 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, #172033 75%),
      linear-gradient(-45deg, transparent 75%, #172033 75%);
    background-size: 20px 20px;
    background-position: 0 0, 0 10px, 10px -10px, -10px 0px;
  }

  .zoomable-img {
    max-width: 90%;
    max-height: 70vh;
    object-fit: contain;
    border-radius: 8px;
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.6);
    border: 1px solid var(--border-color);
    transition: transform 0.15s ease-out;
    transform-origin: center center;
  }

  .image-info-bar {
    padding: 10px 24px;
    background: var(--bg-panel);
    border-top: 1px solid var(--border-color);
    display: flex;
    gap: 20px;
    font-size: 12px;
    color: var(--text-muted);
  }

  .image-info-bar strong {
    color: var(--text-main);
  }

  /* BINARY CARD */
  .binary-card {
    max-width: 540px;
    margin: 48px auto;
    background: var(--bg-panel);
    border: 1px solid var(--border-color);
    border-radius: 16px;
    padding: 36px;
    text-align: center;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.4);
  }

  .binary-icon {
    font-size: 48px;
    margin-bottom: 12px;
  }

  .binary-title {
    font-size: 18px;
    font-weight: 700;
    margin-bottom: 8px;
  }

  .binary-desc {
    font-size: 13px;
    color: var(--text-muted);
    line-height: 1.5;
    margin-bottom: 24px;
  }

  .binary-meta-table {
    background: var(--bg-subtle);
    border: 1px solid var(--border-color);
    border-radius: 10px;
    padding: 12px 16px;
    margin-bottom: 24px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: left;
    font-size: 12px;
  }

  .binary-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
  }

  .meta-label {
    color: var(--text-muted);
  }

  .meta-val {
    font-weight: 600;
    color: var(--text-main);
  }

  .meta-hash {
    font-family: 'Consolas', monospace;
    font-size: 11px;
    color: var(--accent);
    max-width: 240px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .binary-actions {
    display: flex;
    justify-content: center;
    gap: 12px;
  }

  /* MODAL */
  .modal-backdrop {
    position: fixed;
    top: 0;
    left: 0;
    width: 100vw;
    height: 100vh;
    background: rgba(0, 0, 0, 0.7);
    backdrop-filter: blur(4px);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 900;
  }

  .modal-card {
    background: var(--bg-panel);
    border: 1px solid var(--border-color);
    width: 650px;
    max-width: 90vw;
    max-height: 85vh;
    border-radius: 12px;
    box-shadow: 0 20px 40px rgba(0, 0, 0, 0.5);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .modal-header {
    padding: 16px 24px;
    border-bottom: 1px solid var(--border-color);
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .modal-header h2 {
    font-size: 18px;
    margin: 0;
  }

  .close-btn {
    background: transparent;
    border: none;
    color: var(--text-muted);
    font-size: 16px;
    cursor: pointer;
  }

  .modal-nav {
    display: flex;
    background: var(--bg-main);
    border-bottom: 1px solid var(--border-color);
    padding: 0 16px;
  }

  .modal-nav-btn {
    background: transparent;
    border: none;
    border-bottom: 2px solid transparent;
    padding: 10px 14px;
    color: var(--text-muted);
    font-size: 13px;
    cursor: pointer;
  }

  .modal-nav-btn.active {
    color: var(--accent);
    border-bottom-color: var(--accent);
    font-weight: 600;
  }

  .modal-body {
    padding: 20px 24px;
    overflow-y: auto;
    flex: 1;
  }

  .settings-section {
    margin-bottom: 24px;
  }

  .settings-section h3 {
    font-size: 15px;
    margin-bottom: 4px;
  }

  .section-desc {
    font-size: 13px;
    color: var(--text-muted);
    margin-bottom: 16px;
    line-height: 1.4;
  }

  .add-folder-row {
    display: flex;
    gap: 8px;
    margin-bottom: 14px;
  }

  .settings-input {
    flex: 1;
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    padding: 8px 12px;
    border-radius: 8px;
    color: var(--text-main);
    font-size: 13px;
    outline: none;
  }

  .settings-input:focus {
    border-color: var(--accent);
  }

  .number-input {
    max-width: 140px;
  }

  .form-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
    margin-bottom: 20px;
  }

  .form-field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-size: 13px;
    font-weight: 500;
  }

  .field-hint {
    font-size: 11px;
    color: var(--text-muted);
  }

  .folders-list {
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    max-height: 180px;
    overflow-y: auto;
  }

  .empty-hint {
    padding: 24px;
    text-align: center;
    color: var(--text-muted);
    font-size: 13px;
  }

  .folder-row {
    padding: 10px 14px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    border-bottom: 1px solid var(--border-color);
    font-size: 13px;
  }

  .folder-row:last-child {
    border-bottom: none;
  }

  .folder-path {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    margin-right: 10px;
  }

  .remove-btn {
    background: transparent;
    border: none;
    cursor: pointer;
    font-size: 14px;
    opacity: 0.7;
    transition: opacity 0.2s;
  }

  .remove-btn:hover {
    opacity: 1;
  }

  .tags-container {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    background: var(--bg-main);
    padding: 12px;
    border-radius: 8px;
    border: 1px solid var(--border-color);
  }

  .tag-pill {
    background: var(--bg-subtle);
    border: 1px solid var(--border-color);
    padding: 4px 10px;
    border-radius: 6px;
    font-size: 12px;
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .tag-remove {
    background: transparent;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    font-size: 11px;
  }

  .toggle-row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 14px 0;
    border-bottom: 1px solid var(--border-color);
  }

  .toggle-info strong {
    font-size: 13px;
    display: block;
    margin-bottom: 2px;
  }

  .toggle-info p {
    font-size: 12px;
    color: var(--text-muted);
    margin: 0;
  }

  .custom-toggle {
    width: 20px;
    height: 20px;
    accent-color: var(--accent);
    cursor: pointer;
  }

  .settings-select {
    appearance: none;
    -webkit-appearance: none;
    background-color: var(--bg-main);
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='12' viewBox='0 0 24 24' fill='none' stroke='%2394a3b8' stroke-width='2.5' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpolyline points='6 9 12 15 18 9'%3E%3C/polyline%3E%3C/svg%3E");
    background-repeat: no-repeat;
    background-position: right 10px center;
    border: 1px solid var(--border-color);
    color: var(--text-main);
    padding: 6px 32px 6px 12px;
    border-radius: 8px;
    font-size: 13px;
    cursor: pointer;
  }

  .settings-select option {
    background-color: var(--bg-panel, #0f172a);
    color: var(--text-main, #e2e8f0);
  }

  .about-card {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .about-header {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .about-logo {
    width: 48px;
    height: 48px;
    border-radius: 12px;
    background: linear-gradient(135deg, #38bdf8, #3b82f6);
    color: #fff;
    font-weight: 800;
    font-size: 24px;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .about-title-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .about-name-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .about-name {
    font-size: 16px;
    font-weight: 700;
    color: var(--text-main);
  }

  .about-version-pill {
    font-size: 11px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: 999px;
    background: rgba(56, 189, 248, 0.16);
    color: #38bdf8;
    border: 1px solid rgba(56, 189, 248, 0.35);
  }

  .about-tagline {
    font-size: 12px;
    color: var(--text-muted);
  }

  .updater-block {
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    border-radius: 10px;
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .updater-status-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .status-indicator {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .status-indicator.latest {
    color: #10b981;
  }

  .status-indicator.available {
    color: #38bdf8;
  }

  .status-indicator.error {
    color: #f87171;
  }

  .status-indicator.idle,
  .status-indicator.checking {
    color: var(--text-muted);
  }

  .pulse-dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: #10b981;
    box-shadow: 0 0 8px rgba(16, 185, 129, 0.8);
  }

  .update-downloads-card {
    padding-top: 6px;
  }

  .downloads-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .about-links-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 8px;
  }

  .about-link-item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 12px;
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    border-radius: 8px;
    color: var(--text-main);
    font-size: 12px;
    font-family: inherit;
    cursor: pointer;
    transition: background 0.15s, border-color 0.15s;
  }

  .about-link-item:hover {
    background: var(--bg-hover);
    border-color: rgba(56, 189, 248, 0.45);
  }

  .prune-box {
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    padding: 16px;
    border-radius: 8px;
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .prune-info h4 {
    margin: 0 0 4px 0;
    font-size: 13px;
  }

  .prune-info p {
    margin: 0;
    font-size: 12px;
    color: var(--text-muted);
  }

  .stats-summary {
    background: var(--bg-main);
    border: 1px solid var(--border-color);
    padding: 14px 16px;
    border-radius: 8px;
  }

  .stats-pills {
    display: flex;
    gap: 16px;
    font-size: 12px;
    flex-wrap: wrap;
  }

  .pill-green {
    color: #22c55e;
  }

  .modal-footer {
    padding: 16px 24px;
    border-top: 1px solid var(--border-color);
    display: flex;
    justify-content: flex-end;
  }

  /* PDF & AI PAGE CONTROLS */
  .pdf-page-controls {
    display: flex;
    align-items: center;
    gap: 6px;
    background: var(--bg-subtle);
    border: 1px solid var(--border-color);
    padding: 2px 8px;
    border-radius: 6px;
  }

  /* DOCX INFO BANNER */
  .docx-info-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-left: auto;
    font-size: 12px;
    color: var(--text-muted);
  }

  .docx-info-banner-content {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 10px 16px;
    background: var(--bg-subtle);
    border-bottom: 1px solid var(--border-color);
    font-size: 12px;
    color: var(--text-muted);
  }

  .docx-badge {
    background: #2563eb;
    color: #ffffff;
    font-size: 10px;
    font-weight: 700;
    padding: 2px 6px;
    border-radius: 4px;
    letter-spacing: 0.5px;
  }
</style>
