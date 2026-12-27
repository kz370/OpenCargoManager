<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import type { UnlistenFn } from '@tauri-apps/api/event';
  import type {
    AppSettings,
    CleanEntryResult,
    CleanPlan,
    CleanupHistoryRecord,
    CleanupSummary,
    DeleteMode,
    DiskUsageBreakdown,
    Exclusion,
    Item,
    NavTab,
    ProjectRecord,
    ScanProgressEvent,
    ScanRoot,
    ToolchainInfo,
  } from './lib/types';
  import { api } from './lib/api';
  import { formatBytes } from './lib/format';
  import Sidebar from './lib/components/Sidebar.svelte';
  import OverviewView from './lib/components/OverviewView.svelte';
  import ProjectsView from './lib/components/ProjectsView.svelte';
  import DetailPanel from './lib/components/DetailPanel.svelte';
  import CacheView from './lib/components/CacheView.svelte';
  import ToolsView from './lib/components/ToolsView.svelte';
  import HistoryView from './lib/components/HistoryView.svelte';
  import SettingsView from './lib/components/SettingsView.svelte';
  import FirstRun from './lib/components/FirstRun.svelte';
  import PreviewDialog from './lib/components/PreviewDialog.svelte';
  import RescueDialog from './lib/components/RescueDialog.svelte';
  import TitleBar from './lib/components/TitleBar.svelte';
  import Icon from './lib/components/Icon.svelte';

  let loading = $state(true);
  let fatalError = $state<string | null>(null);
  let banner = $state<{ tone: 'info' | 'error'; text: string } | null>(null);

  let activeTab = $state<NavTab>('overview');
  let windowWidth = $state(typeof window !== 'undefined' ? window.innerWidth : 1160);
  const compact = $derived(windowWidth < 1000);

  let settings = $state<AppSettings>({
    theme: 'system',
    deleteMode: 'permanent',
    firstRunComplete: false,
    closeToTray: true,
    autoWatch: true,
    cargoHome: '',
    rustupHome: '',
  });
  let roots = $state<ScanRoot[]>([]);
  let exclusions = $state<Exclusion[]>([]);
  let projects = $state<ProjectRecord[]>([]);
  let cacheItems = $state<Item[]>([]);
  let toolchains = $state<ToolchainInfo[]>([]);
  let history = $state<CleanupHistoryRecord[]>([]);
  let breakdown = $state<DiskUsageBreakdown>({
    totalBytes: 0,
    buildOutputBytes: 0,
    registryBytes: 0,
    gitBytes: 0,
    toolchainBytes: 0,
    safeBytes: 0,
  });

  let scanning = $state(false);
  let scanProgress = $state<ScanProgressEvent | null>(null);
  let selectedItemIds = $state<Set<number>>(new Set());
  let activeProjectId = $state<number | null>(null);
  let detailOpen = $state(true);

  let activePlan = $state<CleanPlan | null>(null);
  let cleanRunning = $state(false);
  let cleanEntries = $state<CleanEntryResult[]>([]);
  let cleanSummary = $state<CleanupSummary | null>(null);
  let rescueProject = $state<ProjectRecord | null>(null);

  let searchInputEl = $state<HTMLInputElement | null>(null);

  const activeProject = $derived(
    projects.find((p) => p.id === activeProjectId) ?? null
  );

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

  function applyTheme(theme: string) {
    let resolved = theme;
    if (theme === 'system') {
      resolved = window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    }
    document.documentElement.setAttribute('data-theme', resolved);
  }

  async function refreshData() {
    const [p, c, h, b] = await Promise.all([
      api.listProjects({
        sortBy: 'size',
        sortDesc: true,
        onlyTauri: false,
        onlyOrphan: false,
        hideInUse: false,
      }),
      api.listCacheItems(),
      api.listCleanupHistory(),
      api.getBreakdown(false),
    ]);
    projects = p;
    cacheItems = c;
    history = h;
    const tcBytes = toolchains.reduce((sum, t) => sum + (t.bytes ?? 0), 0);
    breakdown = {
      ...b,
      toolchainBytes: tcBytes,
      totalBytes: b.buildOutputBytes + b.registryBytes + b.gitBytes + tcBytes,
    };
    if (activeProjectId !== null && !projects.some((x) => x.id === activeProjectId)) {
      activeProjectId = null;
    }
  }

  async function loadToolchainsAsync() {
    try {
      toolchains = await api.listToolchains();
      const tcBytes = toolchains.reduce((sum, t) => sum + (t.bytes ?? 0), 0);
      breakdown = {
        ...breakdown,
        toolchainBytes: tcBytes,
        totalBytes: breakdown.buildOutputBytes + breakdown.registryBytes + breakdown.gitBytes + tcBytes,
      };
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
      if (rescueProject) rescueProject = null;
      else if (activePlan && !cleanRunning) closePlanDialog();
      else if (compact && detailOpen && activeProject) detailOpen = false;
    }
  }

  function handleResize() {
    windowWidth = window.innerWidth;
  }

  onMount(async () => {
    window.addEventListener('resize', handleResize);
    window.addEventListener('keydown', handleKeydown);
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
          // Stream live rows while scanning
          const idx = projects.findIndex((p) => p.targetPath === proj.targetPath);
          if (idx >= 0) {
            projects[idx] = proj;
          } else {
            projects = [...projects, proj];
          }
        }),
        api.onScanDone(async (ev) => {
          scanning = false;
          scanProgress = null;
          selectedItemIds = new Set();
          await refreshData();
          if (ev.cancelled) {
            banner = { tone: 'info', text: 'Scan cancelled.' };
          } else if (ev.warnings.length > 0) {
            banner = { tone: 'info', text: ev.warnings[0] };
          } else {
            banner = null;
          }
        }),
        api.onCleanItem((entry) => {
          cleanEntries = [...cleanEntries, entry];
        }),
        api.onCleanDone(async (summary) => {
          cleanRunning = false;
          cleanSummary = summary;
          selectedItemIds = new Set();
          await refreshData();
        }),
        api.onWatchUpdated(async () => {
          await refreshData();
        }),
      ]);

      const [s, r, ex] = await Promise.all([
        api.getSettings(),
        api.listScanRoots(),
        api.listExclusions(),
      ]);
      settings = s;
      roots = r;
      exclusions = ex;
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
    for (const u of unlisteners) u();
  });

  async function startScan() {
    if (scanning) return;
    banner = null;
    scanning = true;
    projects = [];
    selectedItemIds = new Set();
    scanProgress = {
      phase: 'starting',
      scannedDirs: 0,
      foundProjects: 0,
      currentPath: '',
    };
    try {
      await api.startScan();
    } catch (err) {
      scanning = false;
      scanProgress = null;
      banner = { tone: 'error', text: String(err) };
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
      banner = { tone: 'error', text: String(err) };
    }
  }

  async function scanSingleRoot(path: string) {
    if (scanning) return;
    banner = null;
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
      banner = { tone: 'error', text: String(err) };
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
      banner = { tone: 'info', text: 'No Safe items available to clean.' };
      return;
    }
    selectedItemIds = next;
    void openPreview();
  }

  async function openPreview() {
    if (selectedItemIds.size === 0) return;
    banner = null;
    try {
      const plan = await api.buildPlan([...selectedItemIds]);
      cleanEntries = [];
      cleanSummary = null;
      cleanRunning = false;
      activePlan = plan;
    } catch (err) {
      banner = { tone: 'error', text: String(err) };
    }
  }

  async function confirmPlan(planId: number) {
    cleanRunning = true;
    cleanEntries = [];
    cleanSummary = null;
    try {
      await api.runPlan(planId);
    } catch (err) {
      cleanRunning = false;
      banner = { tone: 'error', text: String(err) };
    }
  }

  function closePlanDialog() {
    activePlan = null;
    cleanEntries = [];
    cleanSummary = null;
    cleanRunning = false;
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
  <div class="center-screen muted">Loading OpenCargoManager…</div>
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
      onSelect={(tab) => (activeTab = tab)}
    />

    <div class="main-col">
      <header class="topbar glass-chrome">
        <div class="topbar-left">
          {#if scanning && scanProgress}
            <span class="scan-status">
              <span class="pulse" aria-hidden="true"></span>
              Scanning ({scanProgress.phase}): {scanProgress.scannedDirs} dirs, {scanProgress.foundProjects} projects
            </span>
          {:else if banner}
            <span class="banner banner-{banner.tone}">{banner.text}</span>
          {:else}
            <span class="muted top-total num">
              {formatBytes(breakdown.totalBytes)} used by Rust
            </span>
          {/if}
        </div>
        <div class="topbar-right">
          <button type="button" class="btn btn-sm" onclick={addRootAndScan} disabled={scanning}>
            <Icon name="folderPlus" size={14} />
            <span>Add folder</span>
          </button>
          {#if scanning}
            <button type="button" class="btn btn-sm" onclick={cancelScan}>
              <Icon name="stop" size={13} />
              <span>Cancel</span>
            </button>
          {:else}
            <button type="button" class="btn btn-sm" onclick={startScan}>
              <Icon name="scan" size={14} />
              <span>Scan</span>
            </button>
          {/if}
        </div>
      </header>

      <main class="content">
        {#if activeTab === 'overview'}
          <OverviewView
            {breakdown}
            {projects}
            {scanning}
            onScan={startScan}
            onCancelScan={cancelScan}
            onAddFolder={addRootAndScan}
            onFreeSpace={selectSafeItemsAndPreview}
            onOpenProject={openProject}
            onGoSettings={() => (activeTab = 'settings')}
          />
        {:else if activeTab === 'projects'}
          <div class="projects-layout">
            <ProjectsView
              {projects}
              {selectedItemIds}
              {activeProjectId}
              {scanning}
              bind:searchInputEl
              onSelectProject={(p) => {
                activeProjectId = p.id;
                detailOpen = true;
              }}
              onToggleProject={toggleProject}
            />
            {#if (!compact && detailOpen) || (compact && detailOpen && activeProject)}
              <DetailPanel
                project={activeProject}
                {selectedItemIds}
                drawer={compact}
                onToggleItem={toggleItem}
                onRescue={(p) => (rescueProject = p)}
                onClose={() => (detailOpen = false)}
              />
            {/if}
          </div>
        {:else if activeTab === 'cache'}
          <CacheView
            items={cacheItems}
            cargoHome={settings.cargoHome}
            {selectedItemIds}
            onToggleItem={toggleItem}
          />
        {:else if activeTab === 'tools'}
          <ToolsView {toolchains} rustupHome={settings.rustupHome} />
        {:else if activeTab === 'history'}
          <HistoryView {history} />
        {:else if activeTab === 'settings'}
          <SettingsView
            {settings}
            {roots}
            {exclusions}
            onAddRoot={addRoot}
            onRemoveRoot={removeRoot}
            onToggleRoot={toggleRoot}
            onScanRoot={scanSingleRoot}
            onAddExclusion={addExclusion}
            onRemoveExclusion={removeExclusion}
            onChangeTheme={changeTheme}
            onChangeDeleteMode={changeDeleteMode}
            onChangeCloseToTray={changeCloseToTray}
            onChangeAutoWatch={changeAutoWatch}
            onQuitApp={quitApp}
          />
        {/if}
      </main>

      {#if selectedStats.count > 0}
        <footer class="selection-bar glass-chrome">
          <div class="sel-info">
            <strong>{selectedStats.count} selected</strong>,
            <span class="num">{formatBytes(selectedStats.bytes)}</span>
          </div>
          <div class="sel-actions">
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
      running={cleanRunning}
      progressEntries={cleanEntries}
      summary={cleanSummary}
      onConfirm={confirmPlan}
      onClose={closePlanDialog}
    />
  {/if}

  {#if rescueProject}
    <RescueDialog project={rescueProject} onClose={() => (rescueProject = null)} />
  {/if}
{/if}
  </div>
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
    gap: 12px;
    padding: 0 20px;
    border-bottom: 1px solid var(--glass-border);
  }

  .topbar-right {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .topbar-left {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    overflow: hidden;
  }

  .top-total {
    font-size: 13px;
    font-weight: 500;
  }

  .scan-status {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 500;
    color: var(--accent);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .pulse {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft);
    flex-shrink: 0;
  }

  .banner {
    font-size: 12.5px;
    padding: 4px 10px;
    border-radius: 999px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .banner-info {
    background: var(--surface-alt);
    color: var(--muted);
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
    gap: 12px;
    padding: 0 20px;
    border-top: 1px solid var(--glass-border);
  }

  .sel-info {
    font-size: 13px;
  }

  .sel-actions {
    display: flex;
    gap: 8px;
  }
</style>
