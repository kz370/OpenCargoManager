<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import type {
    AppSettings,
    AutoCleanConfig,
    CleanEntryResult,
    CleanPlan,
    CleanProgressEvent,
    CleanupHistoryRecord,
    CleanupSummary,
    DeleteMode,
    DiskUsageBreakdown,
    EditorEntry,
    Exclusion,
    Item,
    NavTab,
    ProjectRecord,
    ProjectSettings,
    ScanProgressEvent,
    ScanRoot,
    ToolchainInfo,
  } from './lib/types';
  import { api } from './lib/api';
  import { formatBytes, formatRelativeTime, formatScanPhase, truncatePathMiddle } from './lib/format';
  import Sidebar from './lib/components/Sidebar.svelte';
  import OverviewView from './lib/components/OverviewView.svelte';
  import ProjectsView from './lib/components/ProjectsView.svelte';
  import DetailPanel from './lib/components/DetailPanel.svelte';
  import CacheView from './lib/components/CacheView.svelte';
  import RulesView from './lib/components/RulesView.svelte';
  import ToolsView from './lib/components/ToolsView.svelte';
  import HistoryView from './lib/components/HistoryView.svelte';
  import SettingsView from './lib/components/SettingsView.svelte';
  import FirstRun from './lib/components/FirstRun.svelte';
  import PreviewDialog from './lib/components/PreviewDialog.svelte';
  import RescueDialog from './lib/components/RescueDialog.svelte';
  import DebugProfileDialog from './lib/components/DebugProfileDialog.svelte';
  import TitleBar from './lib/components/TitleBar.svelte';
  import TooltipHost from './lib/components/TooltipHost.svelte';
  import Icon from './lib/components/Icon.svelte';

  let loading = $state(true);
  let fatalError = $state<string | null>(null);
  let banner = $state<{ tone: 'info' | 'error'; text: string } | null>(null);
  let bannerTimer: ReturnType<typeof setTimeout> | null = null;

  function setBanner(next: { tone: 'info' | 'error'; text: string } | null) {
    if (bannerTimer) {
      clearTimeout(bannerTimer);
      bannerTimer = null;
    }
    banner = next;
    if (next && next.tone === 'info') {
      bannerTimer = setTimeout(() => {
        banner = null;
        bannerTimer = null;
      }, 6000);
    }
  }

  // Preserved Projects view UI state across tab switches
  let projectsQuery = $state('');
  let projectsSafetyFilter = $state<'all' | 'safe' | 'slowRebuild' | 'needsInternet' | 'keep'>('all');
  let projectsTypeFilter = $state<'all' | 'tauri' | 'workspace' | 'orphan'>('all');
  let projectsHideInUse = $state(false);
  let projectsHideClean = $state(false);
  let projectsSortBy = $state<'size' | 'name' | 'modified' | 'safety'>('size');
  let projectsSortDesc = $state(true);
  let projectsScrollTop = $state(0);

  const validTabs: NavTab[] = ['overview', 'projects', 'cache', 'rules', 'tools', 'history', 'settings'];
  function loadSavedTab(): NavTab {
    try {
      const saved = localStorage.getItem('ocm-active-tab') as NavTab | null;
      if (saved && validTabs.includes(saved)) return saved;
    } catch {
      // Ignore storage errors
    }
    return 'overview';
  }
  const initialTab = loadSavedTab();
  let activeTab = $state<NavTab>(initialTab);
  let visitedTabs = $state<Set<NavTab>>(new Set([initialTab]));
  let rulesVersion = $state(0);
  let rescueVersion = $state(0);
  $effect(() => {
    try {
      localStorage.setItem('ocm-active-tab', activeTab);
    } catch {
      // Ignore storage errors
    }
    if (!visitedTabs.has(activeTab)) {
      const next = new Set(visitedTabs);
      next.add(activeTab);
      visitedTabs = next;
    }
  });
  let windowWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 1160);
  const compact = $derived(windowWidth < 1000);

  let settings = $state<AppSettings>({
    theme: 'system',
    deleteMode: 'permanent',
    firstRunComplete: false,
    closeToTray: true,
    autoWatch: true,
    startWithWindows: false,
    startMinimized: false,
    dataDir: '',
    rescueMode: 'base',
    rescueBaseDir: '',
    autoClean: {
      enabled: false,
      staleDays: 30,
      minFreeGb: 20,
      includeRelease: false,
      idleMinutes: 30,
      sizeLimitEnabled: false,
      sizeLimitDefaultGb: 10,
    },
    cargoHome: '',
    rustupHome: '',
  });
  let lastScanAt = $state<number | null>(null);
  let projectSettingsList = $state<ProjectSettings[]>([]);
  let editors = $state<EditorEntry[]>([]);
  let roots = $state<ScanRoot[]>([]);
  let exclusions = $state<Exclusion[]>([]);
  let projects = $state<ProjectRecord[]>([]);
  let cacheItems = $state<Item[]>([]);
  let toolchains = $state<ToolchainInfo[]>([]);
  let history = $state<CleanupHistoryRecord[]>([]);

  // Always derive breakdown from live projects, cacheItems, and toolchains so Overview
  // and the top bar update in the exact same frame after clean, scan, cache, or watcher events.
  const breakdown = $derived.by<DiskUsageBreakdown>(() => {
    let buildOutputBytes = 0;
    let registryBytes = 0;
    let gitBytes = 0;
    let safeBytes = 0;

    for (const p of projects) {
      buildOutputBytes += p.totalBytes;
      for (const item of p.items) {
        if (item.safety === 'safe' && !item.inUse) {
          safeBytes += item.bytes;
        }
      }
    }

    for (const item of cacheItems) {
      if (
        item.kind === 'registryIndex' ||
        item.kind === 'registryCache' ||
        item.kind === 'registrySrc'
      ) {
        registryBytes += item.bytes;
      } else if (item.kind === 'gitDb' || item.kind === 'gitCheckout') {
        gitBytes += item.bytes;
      }
      if (item.safety === 'safe' && !item.inUse) {
        safeBytes += item.bytes;
      }
    }

    const toolchainBytes = toolchains.reduce((sum, t) => sum + (t.bytes ?? 0), 0);
    return {
      totalBytes: buildOutputBytes + registryBytes + gitBytes + toolchainBytes,
      buildOutputBytes,
      registryBytes,
      gitBytes,
      toolchainBytes,
      safeBytes,
    };
  });

  let scanning = $state(false);
  let scanProgress = $state<ScanProgressEvent | null>(null);
  let selectedItemIds = $state<Set<number>>(new Set());
  let activeProjectId = $state<number | null>(null);
  let detailOpen = $state(true);

  let activePlan = $state<CleanPlan | null>(null);
  let cleanRunning = $state(false);
  let cleanProgress = $state<CleanProgressEvent | null>(null);
  let cleanEntries = $state<CleanEntryResult[]>([]);
  let cleanSummary = $state<CleanupSummary | null>(null);
  let rescueProject = $state<ProjectRecord | null>(null);
  let debugProfileTarget = $state<{ projectId: number | null; title: string } | null>(null);

  let searchInputEl = $state<HTMLInputElement | null>(null);

  const activeProject = $derived(
    projects.find((p) => p.id === activeProjectId) ?? null
  );

  function normKey(path: string): string {
    return path.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();
  }

  const activeProjectSettings = $derived.by(() => {
    if (!activeProject) return null;
    const kr = normKey(activeProject.rootPath);
    const kt = normKey(activeProject.targetPath);
    return (
      projectSettingsList.find((s) => normKey(s.path) === kr || normKey(s.path) === kt) ?? null
    );
  });

  const allItemsById = $derived.by(() => {
    const map = new Map<number, Item>();
    for (const p of projects) {
      for (const item of p.items) map.set(item.id, item);
    }
    for (const item of cacheItems) map.set(item.id, item);
    return map;
  });

  // Deduplicated selection size matching core behavior (parent hides child incremental).
  const selectedStats = $derived.by(() => {
    const items: Item[] = [];
    for (const id of selectedItemIds) {
      const it = allItemsById.get(id);
      if (it && it.safety !== 'keep' && !it.inUse) items.push(it);
    }
    const sorted = [...items].sort((a, b) => a.path.length - b.path.length);
    const chosen: Item[] = [];
    let bytes = 0;
    for (const it of sorted) {
      const sep = it.path.includes('\\') ? '\\' : '/';
      const covered = chosen.some(
        (p) => it.path === p.path || it.path.startsWith(p.path.endsWith(sep) ? p.path : p.path + sep)
      );
      if (!covered) {
        chosen.push(it);
        bytes += it.bytes;
      }
    }
    return { count: items.length, bytes };
  });

  let unlisteners: UnlistenFn[] = [];
  let mediaQuery: MediaQueryList | null = null;
  let refreshTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingScanItems: ProjectRecord[] = [];
  let scanFlushFrame: number | null = null;

  function scheduleRefreshData(delayMs = 500) {
    if (refreshTimer) clearTimeout(refreshTimer);
    refreshTimer = setTimeout(() => {
      refreshTimer = null;
      void refreshData();
    }, delayMs);
  }

  function flushPendingScanItems() {
    scanFlushFrame = null;
    if (pendingScanItems.length === 0) return;
    const batch = pendingScanItems;
    pendingScanItems = [];
    const copy = [...projects];
    for (const proj of batch) {
      const idx = copy.findIndex(
        (p) =>
          (proj.id > 0 && p.id === proj.id) ||
          p.targetPath.toLowerCase() === proj.targetPath.toLowerCase()
      );
      if (idx >= 0) copy[idx] = proj;
      else copy.push(proj);
    }
    projects = copy;
  }

  function applyTheme(theme: string) {
    try {
      localStorage.setItem('ocm-theme', theme);
    } catch {
      // Ignore storage errors
    }
    let resolved = theme;
    if (theme === 'system') {
      resolved = window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    }
    document.documentElement.setAttribute('data-theme', resolved);
  }

  async function refreshData() {
    const [p, c, h, ps, ls] = await Promise.all([
      api.listProjects({
        sortBy: 'size',
        sortDesc: true,
        onlyTauri: false,
        onlyOrphan: false,
        hideInUse: false,
      }),
      api.listCacheItems(),
      api.listCleanupHistory(),
      api.listProjectSettings(),
      api.getLastScanAt(),
    ]);
    // Update projects and cache in place preserving stable selection IDs and open panel.
    projects = p;
    cacheItems = c;
    history = h;
    projectSettingsList = ps;
    lastScanAt = ls;
    if (activeProjectId !== null && !projects.some((x) => x.id === activeProjectId)) {
      activeProjectId = null;
    }
  }

  async function loadToolchainsAsync() {
    try {
      toolchains = await api.listToolchains();
    } catch {
      // rustup may not be installed
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      activeTab = 'projects';
      setTimeout(() => searchInputEl?.focus(), 0);
    }
    if (e.key === 'Escape') {
      if (debugProfileTarget) debugProfileTarget = null;
      else if (rescueProject) rescueProject = null;
      else if (activePlan && !cleanRunning) closePlanDialog();
      else if (compact && detailOpen && activeProject) detailOpen = false;
    }
  }

  function handleContextMenu(e: MouseEvent) {
    // Remove default WebView right-click menu globally (keep native copy/paste inside text inputs).
    const target = e.target as HTMLElement | null;
    if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)) {
      return;
    }
    e.preventDefault();
  }

  function handleResize() {
    windowWidth = window.innerWidth;
  }

  onMount(async () => {
    try {
      const cachedTheme = localStorage.getItem('ocm-theme');
      if (cachedTheme === 'light' || cachedTheme === 'dark' || cachedTheme === 'system') {
        applyTheme(cachedTheme);
      }
    } catch {
      // Ignore storage errors
    }
    window.addEventListener('resize', handleResize);
    window.addEventListener('keydown', handleKeydown);
    window.addEventListener('contextmenu', handleContextMenu);
    mediaQuery = window.matchMedia('(prefers-color-scheme: dark)');
    mediaQuery.addEventListener('change', () => {
      if (settings.theme === 'system') applyTheme('system');
    });

    try {
      unlisteners = await Promise.all([
        api.onScanProgress((ev) => {
          scanProgress = ev;
        }),
        api.onScanItem((proj) => {
          // Batch incoming rows into one animation frame so large scans stay buttery smooth.
          pendingScanItems.push(proj);
          if (scanFlushFrame === null) {
            scanFlushFrame = requestAnimationFrame(flushPendingScanItems);
          }
        }),
        api.onScanDone(async (ev) => {
          scanning = false;
          scanProgress = null;
          flushPendingScanItems();
          // Preserve selectedItemIds, sort, filter, scroll position, and open detail panel!
          await refreshData();
          rulesVersion += 1;
          // Drop only IDs that genuinely no longer exist after a completed scan.
          if (!ev.cancelled) {
            const validIds = new Set<number>();
            for (const p of projects) for (const it of p.items) validIds.add(it.id);
            for (const it of cacheItems) validIds.add(it.id);
            const nextSel = new Set<number>();
            for (const id of selectedItemIds) if (validIds.has(id)) nextSel.add(id);
            selectedItemIds = nextSel;
          }
          if (ev.cancelled) {
            setBanner({ tone: 'info', text: 'Scan cancelled — existing rows kept.' });
          } else if (ev.warnings.length > 0) {
            setBanner({ tone: 'info', text: ev.warnings[0] });
          } else {
            setBanner(null);
          }
        }),
        api.onCleanProgress((prog) => {
          cleanProgress = prog;
        }),
        api.onCleanItem((entry) => {
          cleanEntries = [...cleanEntries, entry];
        }),
        api.onCleanDone(async (summary) => {
          cleanRunning = false;
          cleanProgress = null;
          cleanSummary = summary;
          selectedItemIds = new Set();
          try {
            await refreshData();
            rulesVersion += 1;
          } catch (err) {
            setBanner({
              tone: 'error',
              text: `Failed to refresh view after cleanup: ${String(err)}`,
            });
          }
          scheduleRefreshData(400);
        }),
        api.onWatchUpdated(() => {
          scheduleRefreshData(600);
        }),
        api.onCacheUpdated(async () => {
          cacheItems = await api.listCacheItems();
        }),
        api.onAutoDone(async (res) => {
          await refreshData();
          if (res.summary) {
            setBanner({
              tone: 'info',
              text: `Auto clean ran: ${res.summary.deletedCount} item(s), ${formatBytes(res.summary.freedBytes)} freed.`,
            });
          }
        }),
      ]);

      const [s, r, ex, ed] = await Promise.all([
        api.getSettings(),
        api.listScanRoots(),
        api.listExclusions(),
        api.listEditors(),
      ]);
      settings = s;
      roots = r;
      exclusions = ex;
      editors = ed;
      applyTheme(s.theme);
      await refreshData();
      void loadToolchainsAsync();
    } catch (err) {
      fatalError = String(err);
    } finally {
      loading = false;
    }
  });

  onDestroy(() => {
    window.removeEventListener('resize', handleResize);
    window.removeEventListener('keydown', handleKeydown);
    window.removeEventListener('contextmenu', handleContextMenu);
    if (refreshTimer) clearTimeout(refreshTimer);
    if (bannerTimer) clearTimeout(bannerTimer);
    if (scanFlushFrame !== null) cancelAnimationFrame(scanFlushFrame);
    for (const u of unlisteners) u();
  });

  async function startScan(full = false) {
    if (scanning) return;
    setBanner(null);
    scanning = true;
    // Keep existing projects, selection, sort, filter, scroll, and open detail panel!
    scanProgress = {
      phase: full ? 'full rescan' : 'refreshing',
      scannedDirs: 0,
      foundProjects: projects.length,
      currentPath: '',
    };
    try {
      await api.startScan(undefined, full);
    } catch (err) {
      scanning = false;
      scanProgress = null;
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function cancelScan() {
    await api.cancelScan();
  }

  async function finishFirstRunAndScan() {
    await api.setFirstRunComplete(true);
    settings = { ...settings, firstRunComplete: true };
    await startScan();
  }

  async function addRoot(path: string) {
    await api.addScanRoot(path);
    roots = await api.listScanRoots();
  }

  async function addRootAndScan() {
    try {
      const picked = await api.pickFolder('Select a folder containing Rust projects');
      if (!picked) return;
      await addRoot(picked);
      await scanSingleRoot(picked);
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function scanSingleRoot(path: string) {
    if (scanning) return;
    setBanner(null);
    scanning = true;
    scanProgress = {
      phase: 'adding',
      scannedDirs: 0,
      foundProjects: 0,
      currentPath: path,
    };
    try {
      await api.scanRoot(path);
    } catch (err) {
      scanning = false;
      scanProgress = null;
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function removeRoot(id: number) {
    await api.removeScanRoot(id);
    roots = await api.listScanRoots();
    await refreshData();
  }

  async function toggleRoot(id: number, enabled: boolean) {
    await api.setScanRootEnabled(id, enabled);
    roots = await api.listScanRoots();
  }

  async function addExclusion(pattern: string) {
    await api.addExclusion(pattern);
    exclusions = await api.listExclusions();
  }

  async function removeExclusion(id: number) {
    await api.removeExclusion(id);
    exclusions = await api.listExclusions();
  }

  async function changeTheme(theme: string) {
    await api.setTheme(theme);
    settings = { ...settings, theme };
    applyTheme(theme);
  }

  async function changeDeleteMode(mode: DeleteMode) {
    await api.setDeleteMode(mode);
    settings = { ...settings, deleteMode: mode };
  }

  async function changeCloseToTray(enabled: boolean) {
    await api.setCloseToTray(enabled);
    settings = { ...settings, closeToTray: enabled };
  }

  async function changeAutoWatch(enabled: boolean) {
    await api.setAutoWatch(enabled);
    settings = { ...settings, autoWatch: enabled };
  }

  async function changeStartWithWindows(enabled: boolean) {
    try {
      await api.setStartWithWindows(enabled);
      settings = { ...settings, startWithWindows: enabled };
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function changeStartMinimized(enabled: boolean) {
    try {
      await api.setStartMinimized(enabled);
      settings = { ...settings, startMinimized: enabled };
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function saveDataDir(path: string) {
    try {
      settings = await api.setDataDir(path);
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function saveRescueSettings(mode: 'base' | 'inProject', baseDir: string) {
    try {
      settings = await api.setRescueSettings(mode, baseDir);
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function saveAutoCleanConfig(config: AutoCleanConfig) {
    await api.setAutoCleanConfig(config);
    settings = { ...settings, autoClean: config };
  }

  async function saveProjectSettings(next: ProjectSettings) {
    const saved = await api.setProjectSettings(next);
    const key = normKey(saved.path);
    const idx = projectSettingsList.findIndex((s) => normKey(s.path) === key);
    if (idx >= 0) {
      const copy = [...projectSettingsList];
      copy[idx] = saved;
      projectSettingsList = copy;
    } else {
      projectSettingsList = [...projectSettingsList, saved];
    }
  }

  async function refreshSingleProject(path: string) {
    try {
      const updated = await api.refreshProject(path);
      if (updated) {
        pendingScanItems.push(updated);
        flushPendingScanItems();
        scheduleRefreshData(250);
      }
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function saveEditorsList(next: EditorEntry[]) {
    try {
      editors = await api.saveEditors(next);
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function redetectEditors() {
    try {
      editors = await api.listEditors();
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function openFolderPath(path: string) {
    try {
      await api.openFolder(path);
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function openTerminalPath(path: string) {
    try {
      await api.openInTerminal(path);
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function runProjectCommand(
    path: string,
    commandId: Parameters<typeof api.runProjectCommand>[1]
  ) {
    try {
      const cmd = await api.runProjectCommand(path, commandId);
      setBanner({ tone: 'info', text: `Launched "${cmd}" in terminal.` });
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function openEditorPath(editorId: string, path: string) {
    try {
      await api.openInEditor(editorId, path);
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  function previewSpecificItems(ids: number[]) {
    if (ids.length === 0) return;
    selectedItemIds = new Set(ids);
    void openPreview();
  }

  async function quitApp() {
    await api.quitApp();
  }

  function toggleItem(item: Item) {
    if (item.safety === 'keep' || item.inUse) return;
    const next = new Set(selectedItemIds);
    if (next.has(item.id)) next.delete(item.id);
    else next.add(item.id);
    selectedItemIds = next;
  }

  function toggleProject(proj: ProjectRecord) {
    const deletable = proj.items.filter(
      (i) => i.safety !== 'keep' && !i.inUse && i.kind !== 'incremental'
    );
    if (deletable.length === 0) return;
    const allSelected = deletable.every((i) => selectedItemIds.has(i.id));
    const next = new Set(selectedItemIds);
    if (allSelected) {
      for (const i of proj.items) next.delete(i.id);
    } else {
      for (const i of deletable) next.add(i.id);
    }
    selectedItemIds = next;
  }

  function selectSafeItemsAndPreview() {
    const next = new Set<number>();
    for (const p of projects) {
      for (const i of p.items) {
        if (i.safety === 'safe' && !i.inUse) next.add(i.id);
      }
    }
    for (const i of cacheItems) {
      if (i.safety === 'safe' && !i.inUse) next.add(i.id);
    }
    if (next.size === 0) {
      setBanner({ tone: 'info', text: 'No Safe items available to clean.' });
      return;
    }
    selectedItemIds = next;
    void openPreview();
  }

  async function openPreview() {
    if (selectedItemIds.size === 0) return;
    setBanner(null);
    try {
      const plan = await api.buildPlan([...selectedItemIds]);
      cleanEntries = [];
      cleanSummary = null;
      cleanRunning = false;
      activePlan = plan;
    } catch (err) {
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  async function confirmPlan(planId: number) {
    cleanRunning = true;
    cleanProgress = null;
    cleanEntries = [];
    cleanSummary = null;
    try {
      await api.runPlan(planId);
    } catch (err) {
      cleanRunning = false;
      cleanProgress = null;
      setBanner({ tone: 'error', text: String(err) });
    }
  }

  function closePlanDialog() {
    const hadSummary = cleanSummary !== null;
    activePlan = null;
    cleanProgress = null;
    cleanEntries = [];
    cleanSummary = null;
    cleanRunning = false;
    if (hadSummary) {
      void refreshData();
    }
  }

  function openProject(proj: ProjectRecord) {
    activeProjectId = proj.id;
    activeTab = 'projects';
    detailOpen = true;
  }
</script>

<div class="window-frame">
  <TitleBar />
  <div class="window-body">
{#if loading}
  <div class="shell skeleton-shell" role="status" aria-label="Loading OpenCargoManager">
    <aside class="sk-sidebar glass-chrome">
      <div class="skeleton sk-nav"></div>
      <div class="skeleton sk-nav"></div>
      <div class="skeleton sk-nav"></div>
      <div class="skeleton sk-nav"></div>
      <div class="skeleton sk-nav"></div>
    </aside>
    <div class="main-col">
      <div class="topbar glass-chrome">
        <div class="skeleton sk-line" style="width: 220px;"></div>
        <div class="topbar-right">
          <div class="skeleton sk-btn"></div>
          <div class="skeleton sk-btn"></div>
        </div>
      </div>
      <div class="page-scroll">
        <div class="page-stack">
          <div class="card sk-hero">
            <div class="skeleton sk-title"></div>
            <div class="skeleton sk-bar"></div>
          </div>
          <div class="sk-grid">
            <div class="card sk-card"></div>
            <div class="card sk-card"></div>
          </div>
        </div>
      </div>
    </div>
  </div>
{:else if fatalError}
  <div class="center-screen">
    <div class="card err-card">
      <h2>Unable to start</h2>
      <p class="mono">{fatalError}</p>
    </div>
  </div>
{:else if !settings.firstRunComplete}
  <FirstRun
    {roots}
    onAddRoot={addRoot}
    onRemoveRoot={removeRoot}
    onStartScan={finishFirstRunAndScan}
  />
{:else}
  <div class="shell">
    <Sidebar
      active={activeTab}
      {compact}
      projectCount={projects.length}
      theme={settings.theme}
      onCycleTheme={(next) => void changeTheme(next)}
      onSelect={(tab) => (activeTab = tab)}
    />

    <div class="main-col">
      <header class="topbar glass-chrome">
        <div class="topbar-left">
          {#if scanning && scanProgress}
            <span class="scan-status" data-tooltip={scanProgress.currentPath || undefined}>
              <span class="pulse" aria-hidden="true"></span>
              <span class="scan-text">
                {formatScanPhase(scanProgress.phase)} · {scanProgress.foundProjects} projects
                {#if scanProgress.currentPath}
                  <span class="scan-path mono muted">{truncatePathMiddle(scanProgress.currentPath, windowWidth < 860 ? 26 : 42)}</span>
                {/if}
              </span>
            </span>
          {:else if banner}
            <div class={['banner', `banner-${banner.tone}`]} role={banner.tone === 'error' ? 'alert' : 'status'}>
              <span class="banner-text" data-tooltip={banner.text}>{banner.text}</span>
              <button
                type="button"
                class="banner-close"
                aria-label="Dismiss message"
                onclick={() => setBanner(null)}
              >
                <Icon name="x" size={12} />
              </button>
            </div>
          {:else}
            <span class="muted top-total num">
              {formatBytes(breakdown.totalBytes)} used by Rust
              {#if lastScanAt}
                <span class="last-scan">· Last scanned {formatRelativeTime(lastScanAt)}</span>
              {/if}
            </span>
          {/if}
        </div>
        <div class="topbar-right">
          <div class="btn-group">
            <span class="tt-wrap" data-tooltip={scanning ? 'Wait for the current scan to finish before adding a folder.' : 'Add folder to scan'}>
              <button type="button" class="btn btn-sm" onclick={addRootAndScan} disabled={scanning}>
                <Icon name="folderPlus" size={14} />
                <span class="btn-label-hide-xs">Add folder</span>
              </button>
            </span>
            {#if scanning}
              <button type="button" class="btn btn-sm" onclick={cancelScan}>
                <Icon name="stop" size={13} />
                <span>Cancel</span>
              </button>
            {:else}
              <button
                type="button"
                class="btn btn-sm"
                onclick={async () => {
                  await refreshData();
                  setBanner({ tone: 'info', text: 'Refreshed saved view from disk.' });
                }}
                data-tooltip="Refresh all views from database (stay on current page)"
              >
                <Icon name="refreshAll" size={14} />
                <span class="btn-label-hide-xs">Refresh all</span>
              </button>
              <button type="button" class="btn btn-sm" onclick={() => startScan(false)} data-tooltip="Incremental scan (re-checks live locks, skips unchanged sizes)">
                <Icon name="scan" size={14} />
                <span>Scan</span>
              </button>
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => startScan(true)} data-tooltip="Re-measure every project from disk">
                <Icon name="refreshAll" size={14} />
                <span class="btn-label-hide-sm">Full rescan</span>
              </button>
            {/if}
          </div>
        </div>
      </header>

      <main class="content">
        {#if visitedTabs.has('overview')}
          <div class="tab-pane" hidden={activeTab !== 'overview'}>
            <OverviewView
              {breakdown}
              {projects}
              {cacheItems}
              onAddFolder={addRootAndScan}
              onFreeSpace={selectSafeItemsAndPreview}
              onOpenProject={openProject}
              onGoSettings={() => (activeTab = 'settings')}
            />
          </div>
        {/if}
        {#if visitedTabs.has('projects')}
          <div class="tab-pane" hidden={activeTab !== 'projects'}>
            <div class="projects-layout">
              <ProjectsView
                {projects}
                {projectSettingsList}
                {editors}
                {selectedItemIds}
                {activeProjectId}
                {scanning}
                bind:query={projectsQuery}
                bind:safetyFilter={projectsSafetyFilter}
                bind:typeFilter={projectsTypeFilter}
                bind:hideInUse={projectsHideInUse}
                bind:hideClean={projectsHideClean}
                bind:sortBy={projectsSortBy}
                bind:sortDesc={projectsSortDesc}
                bind:scrollTop={projectsScrollTop}
                bind:searchInputEl
                onSelectProject={(p) => {
                  activeProjectId = p.id;
                  detailOpen = true;
                }}
                onToggleProject={toggleProject}
                onSaveProjectSettings={saveProjectSettings}
                onRefreshProject={refreshSingleProject}
                onOpenFolder={openFolderPath}
                onOpenTerminal={openTerminalPath}
                onRunCommand={runProjectCommand}
                onOpenEditor={openEditorPath}
                onQuickCleanIncremental={previewSpecificItems}
                onRescue={(p) => (rescueProject = p)}
                onManageEditors={() => (activeTab = 'settings')}
              />
              {#if detailOpen && activeProject}
                <DetailPanel
                  project={activeProject}
                  projectSettings={activeProjectSettings}
                  {selectedItemIds}
                  drawer={compact}
                  onToggleItem={toggleItem}
                  onSaveProjectSettings={saveProjectSettings}
                  onRescue={(p) => (rescueProject = p)}
                  onOpenDebugProfile={(p) =>
                    (debugProfileTarget = { projectId: p.id, title: `${p.name} (workspace root Cargo.toml)` })}
                  onClose={() => {
                    detailOpen = false;
                    activeProjectId = null;
                  }}
                />
              {/if}
            </div>
          </div>
        {/if}
        {#if visitedTabs.has('cache')}
          <div class="tab-pane" hidden={activeTab !== 'cache'}>
            <CacheView
              items={cacheItems}
              cargoHome={settings.cargoHome}
              {selectedItemIds}
              onToggleItem={toggleItem}
            />
          </div>
        {/if}
        {#if visitedTabs.has('rules')}
          <div class="tab-pane" hidden={activeTab !== 'rules'}>
            <RulesView
              config={settings.autoClean}
              invalidateVersion={rulesVersion}
              onSaveConfig={saveAutoCleanConfig}
              onPreviewItemIds={previewSpecificItems}
            />
          </div>
        {/if}
        {#if visitedTabs.has('tools')}
          <div class="tab-pane" hidden={activeTab !== 'tools'}>
            <ToolsView {toolchains} rustupHome={settings.rustupHome} />
          </div>
        {/if}
        {#if visitedTabs.has('history')}
          <div class="tab-pane" hidden={activeTab !== 'history'}>
            <HistoryView {history} />
          </div>
        {/if}
        {#if visitedTabs.has('settings')}
          <div class="tab-pane" hidden={activeTab !== 'settings'}>
            <SettingsView
              {settings}
              {roots}
              {exclusions}
              {editors}
              rescueVersion={rescueVersion}
              onAddRoot={addRoot}
              onRemoveRoot={removeRoot}
              onToggleRoot={toggleRoot}
              onScanRoot={scanSingleRoot}
              onAddExclusion={addExclusion}
              onRemoveExclusion={removeExclusion}
              onSaveEditors={saveEditorsList}
              onRedetectEditors={redetectEditors}
              onChangeTheme={changeTheme}
              onChangeDeleteMode={changeDeleteMode}
              onChangeCloseToTray={changeCloseToTray}
              onChangeAutoWatch={changeAutoWatch}
              onChangeStartWithWindows={changeStartWithWindows}
              onChangeStartMinimized={changeStartMinimized}
              onSaveDataDir={saveDataDir}
              onSaveRescueSettings={saveRescueSettings}
              onOpenGlobalDebugProfile={() =>
                (debugProfileTarget = {
                  projectId: null,
                  title: 'All projects (CARGO_HOME/config.toml)',
                })}
              onOpenFolder={openFolderPath}
              onQuitApp={quitApp}
            />
          </div>
        {/if}
      </main>

      {#if selectedStats.count > 0}
        <footer class="selection-bar glass-chrome">
          <div class="sel-info">
            <strong>{selectedStats.count} selected</strong>,
            <span class="num">{formatBytes(selectedStats.bytes)}</span>
          </div>
          <div class="sel-actions btn-group">
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => (selectedItemIds = new Set())}>
              <Icon name="x" size={14} />
              <span>Clear</span>
            </button>
            <button type="button" class="btn btn-primary btn-sm" onclick={openPreview}>
              <Icon name="eye" size={14} />
              <span>Preview removal</span>
            </button>
          </div>
        </footer>
      {/if}
    </div>
  </div>

  {#if activePlan}
    <PreviewDialog
      plan={activePlan}
      {projects}
      cargoHome={settings.cargoHome}
      running={cleanRunning}
      progress={cleanProgress}
      progressEntries={cleanEntries}
      summary={cleanSummary}
      onRescueProject={(proj) => (rescueProject = proj)}
      onConfirm={confirmPlan}
      onClose={closePlanDialog}
    />
  {/if}

  {#if rescueProject}
    <RescueDialog
      project={rescueProject}
      onClose={() => {
        rescueProject = null;
        rescueVersion += 1;
      }}
    />
  {/if}

  {#if debugProfileTarget}
    <DebugProfileDialog
      projectId={debugProfileTarget.projectId}
      title={debugProfileTarget.title}
      onPreviewCleanup={previewSpecificItems}
      onClose={() => (debugProfileTarget = null)}
    />
  {/if}
{/if}
  </div>
  <TooltipHost />
</div>

<style>
  .window-frame {
    height: 100%;
    width: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    background: transparent;
  }

  .window-body {
    flex: 1;
    min-height: 0;
    width: 100%;
    overflow: hidden;
  }

  .center-screen {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }

  .err-card {
    padding: 20px 24px;
    max-width: 520px;
  }

  .shell {
    height: 100%;
    width: 100%;
    display: flex;
    overflow: hidden;
  }

  .main-col {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .topbar {
    height: 52px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 0 var(--space-5);
    border-bottom: 1px solid var(--glass-border);
  }

  .topbar-right {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
  }

  .topbar-left {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    flex: 1;
    overflow: hidden;
  }

  .top-total {
    font-size: var(--text-base);
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .last-scan {
    font-weight: 400;
  }

  .scan-status {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-base);
    font-weight: 500;
    color: var(--accent);
    min-width: 0;
    overflow: hidden;
  }

  .scan-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .scan-path {
    margin-left: var(--space-1);
    font-size: var(--text-sm);
    font-weight: 400;
  }

  .pulse {
    width: 8px;
    height: 8px;
    border-radius: var(--radius-pill);
    background: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
    flex-shrink: 0;
  }

  .banner {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    max-width: 100%;
    font-size: var(--text-sm);
    padding: var(--space-1) var(--space-1) var(--space-1) var(--space-3);
    border-radius: var(--radius-pill);
    min-width: 0;
  }

  .banner-text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .banner-close {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    flex-shrink: 0;
    border: 0;
    border-radius: var(--radius-pill);
    background: transparent;
    color: inherit;
    cursor: pointer;
    opacity: 0.78;
    transition: opacity 120ms ease, background-color 120ms ease;
  }

  .banner-close:hover {
    opacity: 1;
    background: color-mix(in srgb, currentColor 12%, transparent);
  }

  .banner-info {
    background: var(--surface-alt);
    color: var(--text);
    border: 1px solid var(--line);
  }

  .banner-error {
    background: var(--danger-soft);
    color: var(--danger);
    border: 1px solid color-mix(in srgb, var(--danger) 28%, transparent);
  }

  .content {
    flex: 1;
    min-height: 0;
    overflow: hidden;
  }

  .tab-pane {
    height: 100%;
    width: 100%;
    overflow: hidden;
  }

  .tab-pane[hidden] {
    display: none;
  }

  .projects-layout {
    display: flex;
    height: 100%;
    width: 100%;
    overflow: hidden;
  }

  .selection-bar {
    height: 54px;
    flex-shrink: 0;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: 0 var(--space-5);
    border-top: 1px solid var(--glass-border);
  }

  .sel-info {
    font-size: var(--text-base);
  }

  .sel-actions {
    display: flex;
    gap: var(--space-2);
  }

  /* First-load skeleton */
  .skeleton-shell {
    pointer-events: none;
  }

  .sk-sidebar {
    width: 192px;
    flex-shrink: 0;
    padding: var(--space-4) var(--space-2);
    border-right: 1px solid var(--glass-border);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .sk-nav {
    height: var(--control-h);
    width: 100%;
  }

  .sk-line {
    height: 16px;
  }

  .sk-btn {
    height: var(--control-h-sm);
    width: 84px;
  }

  .sk-hero {
    padding: var(--space-6);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .sk-title {
    height: 36px;
    width: 180px;
  }

  .sk-bar {
    height: 14px;
    width: 100%;
    border-radius: var(--radius-pill);
  }

  .sk-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: var(--space-4);
  }

  .sk-card {
    height: 220px;
  }

  @media (max-width: 820px) {
    .topbar {
      padding: 0 var(--space-3);
    }

    .btn-label-hide-sm {
      display: none;
    }

    .scan-path {
      display: none;
    }
  }

  @media (max-width: 620px) {
    .btn-label-hide-xs {
      display: none;
    }
  }
</style>
