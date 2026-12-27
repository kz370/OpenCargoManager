import type { ItemKind, Safety } from './types';

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const k = 1024;
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(k)), units.length - 1);
  const val = bytes / Math.pow(k, i);
  if (i === 0) return `${Math.round(val)} B`;
  return `${val >= 100 ? val.toFixed(0) : val.toFixed(1)} ${units[i]}`;
}

export function formatRelativeTime(unixSecs: number): string {
  if (!unixSecs) return 'Unknown';
  const now = Math.floor(Date.now() / 1000);
  const diff = Math.max(0, now - unixSecs);
  if (diff < 60) return 'just now';
  if (diff < 3600) return `${Math.floor(diff / 60)} min ago`;
  if (diff < 86400) {
    const h = Math.floor(diff / 3600);
    return h === 1 ? '1 hr ago' : `${h} hr ago`;
  }
  const days = Math.floor(diff / 86400);
  if (days === 1) return 'yesterday';
  if (days < 30) return `${days} d ago`;
  const months = Math.floor(days / 30);
  if (months < 12) return `${months} mo ago`;
  const years = Math.floor(days / 365);
  return `${years} yr ago`;
}

export function formatTimestamp(unixSecs: number): string {
  if (!unixSecs) return '—';
  return new Date(unixSecs * 1000).toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function safetyLabel(safety: Safety): string {
  switch (safety) {
    case 'safe':
      return 'Safe';
    case 'slowRebuild':
      return 'Slow rebuild';
    case 'needsInternet':
      return 'Needs internet';
    case 'keep':
      return 'Keep';
  }
}

export function kindLabel(kind: ItemKind): string {
  switch (kind) {
    case 'incremental':
      return 'Incremental';
    case 'profile':
      return 'Profile';
    case 'targetTriple':
      return 'Target triple';
    case 'registryIndex':
      return 'registry/index';
    case 'registryCache':
      return 'registry/cache';
    case 'registrySrc':
      return 'registry/src';
    case 'gitDb':
      return 'git/db';
    case 'gitCheckout':
      return 'git/checkouts';
    case 'toolchain':
      return 'Toolchain';
    case 'protected':
      return 'Protected';
    case 'unknown':
      return 'Unknown';
  }
}

export function basename(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/**
 * Returns the true project root folder to open in Explorer, terminal, or editors.
 * For Tauri projects where Cargo.toml lives in `src-tauri/`, returns the parent app folder.
 */
export function projectOpenRoot(rootPath: string, isTauri: boolean): string {
  if (!isTauri) return rootPath;
  const trimmed = rootPath.replace(/[\\/]+$/, '');
  const match = trimmed.match(/^(.*)[\\/]src-tauri$/i);
  return match && match[1] ? match[1] : rootPath;
}

/**
 * Translates raw scanner phase identifiers into plain user-facing text.
 */
export function formatScanPhase(phase: string): string {
  const key = phase.trim().toLowerCase();
  switch (key) {
    case 'discover':
    case 'discovering':
      return 'Looking for Rust projects';
    case 'refreshing':
    case 'incremental':
      return 'Checking for changed folders';
    case 'full rescan':
    case 'full':
      return 'Re-measuring every project';
    case 'adding':
      return 'Scanning new folder';
    case 'measure':
    case 'measuring':
      return 'Measuring build output sizes';
    case 'cache':
    case 'cargo_cache':
      return 'Inspecting Cargo cache';
    case 'saving':
    case 'persist':
      return 'Saving results';
    case 'idle':
      return 'Finishing up';
    default:
      return phase ? `Scanning ${phase.replace(/[_-]+/g, ' ')}` : 'Scanning folders';
  }
}

/**
 * Keeps the drive/prefix and final folder name visible when truncating a long path.
 */
export function truncatePathMiddle(path: string, maxLen = 44): string {
  if (!path || path.length <= maxLen) return path;
  const sep = path.includes('\\') ? '\\' : '/';
  const parts = path.split(/[\\/]+/).filter(Boolean);
  if (parts.length <= 2) {
    return `${path.slice(0, Math.max(8, maxLen - 18))}…${path.slice(-16)}`;
  }
  const tail = parts.slice(-2).join(sep);
  if (tail.length + 6 >= maxLen) {
    return `…${sep}${parts[parts.length - 1]}`;
  }
  const headBudget = Math.max(3, maxLen - tail.length - 3);
  return `${path.slice(0, headBudget)}…${sep}${tail}`;
}

/**
 * Expresses `fullPath` relative to `baseDir` (case-insensitive on Windows paths).
 */
export function relativePath(fullPath: string, baseDir: string | null | undefined): string {
  if (!baseDir) return fullPath;
  const normFull = fullPath.replace(/\\/g, '/').replace(/\/+$/, '');
  const normBase = baseDir.replace(/\\/g, '/').replace(/\/+$/, '');
  if (normFull.toLowerCase() === normBase.toLowerCase()) {
    return basename(fullPath);
  }
  const prefix = `${normBase}/`;
  if (normFull.toLowerCase().startsWith(prefix.toLowerCase())) {
    const sep = fullPath.includes('\\') ? '\\' : '/';
    return normFull.slice(prefix.length).replace(/\//g, sep);
  }
  return fullPath;
}
