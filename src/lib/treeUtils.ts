export interface TrackedFile {
  id: number;
  original_path: string;
  filename: string;
  folder_id: number | null;
  is_active: boolean;
  updated_at: string;
  version_count: number;
  latest_size: number;
}

export interface WatchedFolder {
  id: number;
  path: string;
  created_at: string;
}

export type TreeSortMode = "name" | "versions" | "recent";
export type HeatTier = 0 | 1 | 2 | 3;
export type RecencyLevel = "none" | "recent" | "today";

export interface TreeNode {
  id: string; // Unique id (e.g. folder full path or file id)
  name: string;
  path: string;
  type: "folder" | "file";
  file?: TrackedFile;
  children: TreeNode[];
  fileCount: number;
  versionCount: number;
  modifiedCount: number;
  maxChildVersions: number;
  latestUpdatedAt: string;
  depth: number;
  isWatchedRoot?: boolean;
}

export function getVersionHeatTier(count: number): HeatTier {
  if (count <= 1) return 0;
  if (count <= 4) return 1;
  if (count <= 15) return 2;
  return 3;
}

export function getRecencyLevel(isoDate: string): RecencyLevel {
  if (!isoDate) return "none";
  const ts = Date.parse(isoDate);
  if (Number.isNaN(ts)) return "none";
  const ageMs = Date.now() - ts;
  if (ageMs <= 30 * 60 * 1000) return "recent";
  if (ageMs <= 24 * 60 * 60 * 1000) return "today";
  return "none";
}

export function normalizePath(p: string): string {
  return p.replace(/\\/g, "/").replace(/\/+$/, "");
}

export function getBaseName(p: string): string {
  const norm = normalizePath(p);
  const idx = norm.lastIndexOf("/");
  return idx !== -1 ? norm.slice(idx + 1) : norm;
}

/**
 * Builds a hierarchical tree from tracked files and watched folders.
 */
export function buildFileTree(
  files: TrackedFile[],
  watchedFolders: WatchedFolder[],
  otherFilesLabel = "Другие файлы"
): TreeNode[] {
  const roots: TreeNode[] = [];
  const filesAssigned = new Set<number>();

  // Normalize watched folder paths (case-sensitive on Linux)
  const normFolders = watchedFolders.map((f) => ({
    ...f,
    normPath: normalizePath(f.path),
  }));

  // Sort watched folders by path length descending (so more specific nested folders match first if any)
  normFolders.sort((a, b) => b.normPath.length - a.normPath.length);

  // 1. Build tree for each watched folder
  for (const folder of normFolders) {
    const rootNode: TreeNode = {
      id: `folder:${folder.normPath}`,
      name: getBaseName(folder.normPath) || folder.normPath,
      path: folder.normPath,
      type: "folder",
      children: [],
      fileCount: 0,
      versionCount: 0,
      modifiedCount: 0,
      maxChildVersions: 0,
      latestUpdatedAt: "",
      depth: 0,
      isWatchedRoot: true,
    };

    // Find all files belonging to this watched folder
    for (const file of files) {
      if (filesAssigned.has(file.id)) continue;
      const normFilePath = normalizePath(file.original_path);

      if (
        normFilePath === folder.normPath ||
        normFilePath.startsWith(folder.normPath + "/")
      ) {
        filesAssigned.add(file.id);
        const relPath = normFilePath.slice(folder.normPath.length).replace(/^\/+/, "");
        addFileToSubtree(rootNode, file, relPath, folder.normPath, 1);
      }
    }

    calculateCountsAndSort(rootNode);
    roots.push(rootNode);
  }

  // 2. Any leftover files that don't belong to current watched folders
  const unassignedFiles = files.filter((f) => !filesAssigned.has(f.id));
  if (unassignedFiles.length > 0) {
    const otherRoot: TreeNode = {
      id: "folder:__other__",
      name: otherFilesLabel,
      path: "__other__",
      type: "folder",
      children: [],
      fileCount: 0,
      versionCount: 0,
      modifiedCount: 0,
      maxChildVersions: 0,
      latestUpdatedAt: "",
      depth: 0,
      isWatchedRoot: true,
    };

    for (const file of unassignedFiles) {
      const normFilePath = normalizePath(file.original_path);
      // Group by directory of the file
      const dirIdx = normFilePath.lastIndexOf("/");
      const dirPath = dirIdx !== -1 ? normFilePath.slice(0, dirIdx) : "";
      const dirName = dirPath ? getBaseName(dirPath) : "";

      if (dirName) {
        let dirNode = otherRoot.children.find(
          (c) => c.type === "folder" && c.path === dirPath
        );
        if (!dirNode) {
          dirNode = {
            id: `folder:${dirPath}`,
            name: dirName,
            path: dirPath,
            type: "folder",
            children: [],
            fileCount: 0,
            versionCount: 0,
            modifiedCount: 0,
            maxChildVersions: 0,
            latestUpdatedAt: "",
            depth: 1,
          };
          otherRoot.children.push(dirNode);
        }
        dirNode.children.push({
          id: `file:${file.id}`,
          name: file.filename,
          path: normFilePath,
          type: "file",
          file,
          children: [],
          fileCount: 1,
          versionCount: file.version_count,
          modifiedCount: file.version_count > 1 ? 1 : 0,
          maxChildVersions: file.version_count,
          latestUpdatedAt: file.updated_at,
          depth: 2,
        });
      } else {
        otherRoot.children.push({
          id: `file:${file.id}`,
          name: file.filename,
          path: normFilePath,
          type: "file",
          file,
          children: [],
          fileCount: 1,
          versionCount: file.version_count,
          modifiedCount: file.version_count > 1 ? 1 : 0,
          maxChildVersions: file.version_count,
          latestUpdatedAt: file.updated_at,
          depth: 1,
        });
      }
    }

    calculateCountsAndSort(otherRoot);
    roots.push(otherRoot);
  }

  return roots;
}

function addFileToSubtree(
  parentNode: TreeNode,
  file: TrackedFile,
  relPath: string,
  parentFullPath: string,
  depth: number
) {
  const parts = relPath.split("/").filter(Boolean);

  if (parts.length === 0) {
    return;
  }

  if (parts.length === 1) {
    // Direct child file
    parentNode.children.push({
      id: `file:${file.id}`,
      name: parts[0],
      path: normalizePath(file.original_path),
      type: "file",
      file,
      children: [],
      fileCount: 1,
      versionCount: file.version_count,
      modifiedCount: file.version_count > 1 ? 1 : 0,
      maxChildVersions: file.version_count,
      latestUpdatedAt: file.updated_at,
      depth,
    });
    return;
  }

  // Nested directory (case-sensitive on Linux)
  const segment = parts[0];
  const currentSubPath = `${parentFullPath}/${segment}`;

  let subFolder = parentNode.children.find(
    (c) => c.type === "folder" && c.name === segment
  );

  if (!subFolder) {
    subFolder = {
      id: `folder:${currentSubPath}`,
      name: segment,
      path: currentSubPath,
      type: "folder",
      children: [],
      fileCount: 0,
      versionCount: 0,
      modifiedCount: 0,
      maxChildVersions: 0,
      latestUpdatedAt: "",
      depth,
    };
    parentNode.children.push(subFolder);
  }

  const remainingRelPath = parts.slice(1).join("/");
  addFileToSubtree(subFolder, file, remainingRelPath, currentSubPath, depth + 1);
}

function compareNodes(a: TreeNode, b: TreeNode, sortMode: TreeSortMode): number {
  if (a.type !== b.type) {
    return a.type === "folder" ? -1 : 1;
  }
  if (sortMode === "versions") {
    const diff = b.maxChildVersions - a.maxChildVersions;
    if (diff !== 0) return diff;
    const vDiff = b.versionCount - a.versionCount;
    if (vDiff !== 0) return vDiff;
  } else if (sortMode === "recent") {
    const aTime = Date.parse(a.latestUpdatedAt || "") || 0;
    const bTime = Date.parse(b.latestUpdatedAt || "") || 0;
    if (bTime !== aTime) return bTime - aTime;
  }
  return a.name.localeCompare(b.name, undefined, { sensitivity: "base", numeric: true });
}

function calculateCountsAndSort(node: TreeNode, sortMode: TreeSortMode = "name") {
  let totalFiles = 0;
  let totalVersions = 0;
  let totalModified = 0;
  let maxVersions = 0;
  let latestTime = "";
  let latestMs = 0;

  for (const child of node.children) {
    if (child.type === "folder") {
      calculateCountsAndSort(child, sortMode);
      totalFiles += child.fileCount;
      totalVersions += child.versionCount;
      totalModified += child.modifiedCount;
      if (child.maxChildVersions > maxVersions) {
        maxVersions = child.maxChildVersions;
      }
      const cMs = Date.parse(child.latestUpdatedAt || "") || 0;
      if (cMs > latestMs) {
        latestMs = cMs;
        latestTime = child.latestUpdatedAt;
      }
    } else {
      totalFiles += 1;
      totalVersions += child.versionCount;
      if (child.versionCount > 1) {
        totalModified += 1;
      }
      if (child.versionCount > maxVersions) {
        maxVersions = child.versionCount;
      }
      const fMs = Date.parse(child.latestUpdatedAt || "") || 0;
      if (fMs > latestMs) {
        latestMs = fMs;
        latestTime = child.latestUpdatedAt;
      }
    }
  }

  node.fileCount = totalFiles;
  node.versionCount = totalVersions;
  node.modifiedCount = totalModified;
  node.maxChildVersions = maxVersions;
  node.latestUpdatedAt = latestTime;

  node.children.sort((a, b) => compareNodes(a, b, sortMode));
}

export interface FilterResult {
  nodes: TreeNode[];
  autoExpandIds: Set<string>;
}

/**
 * Filters tree by search query and optional modified-only flag, sorts nodes, and collects auto-expand IDs.
 */
export function filterTree(
  nodes: TreeNode[],
  query: string,
  onlyModified = false,
  sortMode: TreeSortMode = "name"
): FilterResult {
  const cleanQuery = query.trim().toLowerCase();
  const autoExpandIds = new Set<string>();

  function transformNode(node: TreeNode): TreeNode | null {
    if (node.type === "file") {
      if (onlyModified && node.versionCount <= 1) return null;
      if (cleanQuery) {
        const match =
          node.name.toLowerCase().includes(cleanQuery) ||
          node.path.toLowerCase().includes(cleanQuery);
        if (!match) return null;
      }
      return { ...node };
    }

    const filteredChildren: TreeNode[] = [];
    for (const child of node.children) {
      const res = transformNode(child);
      if (res) filteredChildren.push(res);
    }

    if (filteredChildren.length > 0) {
      if (cleanQuery) autoExpandIds.add(node.id);
      const next: TreeNode = {
        ...node,
        children: filteredChildren,
      };
      let fCount = 0;
      let vCount = 0;
      let mCount = 0;
      let maxV = 0;
      let latest = "";
      let latestMs = 0;
      for (const c of filteredChildren) {
        fCount += c.fileCount;
        vCount += c.versionCount;
        mCount += c.modifiedCount;
        if (c.maxChildVersions > maxV) maxV = c.maxChildVersions;
        const cMs = Date.parse(c.latestUpdatedAt || "") || 0;
        if (cMs > latestMs) {
          latestMs = cMs;
          latest = c.latestUpdatedAt;
        }
      }
      next.fileCount = fCount;
      next.versionCount = vCount;
      next.modifiedCount = mCount;
      next.maxChildVersions = maxV;
      next.latestUpdatedAt = latest;
      next.children.sort((a, b) => compareNodes(a, b, sortMode));
      return next;
    }

    return null;
  }

  const filteredNodes: TreeNode[] = [];
  for (const root of nodes) {
    const res = transformNode(root);
    if (res) filteredNodes.push(res);
  }

  return { nodes: filteredNodes, autoExpandIds };
}

export function getActiveFolderIds(nodes: TreeNode[]): string[] {
  const ids: string[] = [];
  function traverse(list: TreeNode[]) {
    for (const n of list) {
      if (n.type === "folder" && n.modifiedCount > 0) {
        ids.push(n.id);
        traverse(n.children);
      }
    }
  }
  traverse(nodes);
  return ids;
}

export function getMaxVersionsInTree(nodes: TreeNode[]): number {
  let max = 1;
  for (const n of nodes) {
    if (n.maxChildVersions > max) max = n.maxChildVersions;
  }
  return max;
}

/**
 * Returns all folder IDs in a tree
 */
export function getAllFolderIds(nodes: TreeNode[]): string[] {
  const ids: string[] = [];
  function traverse(list: TreeNode[]) {
    for (const n of list) {
      if (n.type === "folder") {
        ids.push(n.id);
        traverse(n.children);
      }
    }
  }
  traverse(nodes);
  return ids;
}
