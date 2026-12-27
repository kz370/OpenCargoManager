<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import type { EditorEntry, Item, ProjectRecord, ProjectSettings, Safety } from '../types';
  import { reducedMotion } from '../motion';
  import { formatBytes, formatRelativeTime, projectOpenRoot } from '../format';
  import SafetyBadge from './SafetyBadge.svelte';
  import Icon from './Icon.svelte';
  import Checkbox from './Checkbox.svelte';
  import Toggle from './Toggle.svelte';
  import Select from './Select.svelte';

  type ProjectTab = 'all' | 'notClean' | 'inUse' | 'clean' | 'hidden' | 'excluded';

  let {
    projects,
    projectSettingsList = [],
    editors = [],
    selectedItemIds,
    activeProjectId,
    scanning,
    onSelectProject,
    onToggleProject,
    onSaveProjectSettings,
    onRefreshProject,
    onOpenFolder,
    onOpenTerminal,
    onRunCommand,
    onOpenEditor,
    onQuickCleanIncremental,
    onRescue,
    onManageEditors,
    query = $bindable(''),
    safetyFilter = $bindable('all'),
    typeFilter = $bindable('all'),
    hideInUse = $bindable(false),
    hideClean = $bindable(false),
    sortBy = $bindable('size'),
    sortDesc = $bindable(true),
    scrollTop = $bindable(0),
    searchInputEl = $bindable(null),
  }: {
    projects: ProjectRecord[];
    projectSettingsList?: ProjectSettings[];
    editors?: EditorEntry[];
    selectedItemIds: Set<number>;
    activeProjectId: number | null;
    scanning: boolean;
    onSelectProject: (project: ProjectRecord) => void;
    onToggleProject: (project: ProjectRecord) => void;
    onSaveProjectSettings?: (next: ProjectSettings) => Promise<void>;
    onRefreshProject?: (path: string) => Promise<void>;
    onOpenFolder?: (path: string) => Promise<void>;
    onOpenTerminal?: (path: string) => Promise<void>;
    onRunCommand?: (
      path: string,
      commandId:
        | 'tauri_dev'
        | 'tauri_build'
        | 'cargo_tauri_dev'
        | 'cargo_tauri_build'
        | 'cargo_check'
        | 'cargo_build'
        | 'cargo_build_release'
        | 'cargo_run'
        | 'cargo_test'
        | 'cargo_clippy'
        | 'cargo_update'
        | 'cargo_clean'
        | 'cargo_rebuild'
        | 'cargo_rebuild_release'
    ) => Promise<void>;
    onOpenEditor?: (editorId: string, path: string) => Promise<void>;
    onQuickCleanIncremental?: (itemIds: number[]) => void;
    onRescue?: (project: ProjectRecord) => void;
    onManageEditors?: () => void;
    onToggleItem?: (item: Item) => void;
    query?: string;
    safetyFilter?: 'all' | Safety;
    typeFilter?: 'all' | 'tauri' | 'workspace' | 'orphan';
    hideInUse?: boolean;
    hideClean?: boolean;
    sortBy?: 'size' | 'name' | 'modified' | 'safety';
    sortDesc?: boolean;
    scrollTop?: number;
    searchInputEl?: HTMLInputElement | null;
  } = $props();

  const visibleEditors = $derived(editors.filter((e) => !e.hidden && e.available));

  const validProjectTabs: ProjectTab[] = ['all', 'notClean', 'inUse', 'clean', 'hidden', 'excluded'];
  function loadSavedProjectTab(): ProjectTab {
    try {
      const saved = localStorage.getItem('ocm-projects-tab') as ProjectTab | null;
      if (saved && validProjectTabs.includes(saved)) return saved;
    } catch {
      // Ignore storage errors
    }
    return 'all';
  }
  let activeTab = $state<ProjectTab>(loadSavedProjectTab());
  $effect(() => {
    try {
      localStorage.setItem('ocm-projects-tab', activeTab);
    } catch {
      // Ignore storage errors
    }
  });
  let tableWrapEl = $state<HTMLDivElement | null>(null);
  let selectedProjectIds = $state<Set<number>>(new Set());
  let anchorProjectId = $state<number | null>(null);
  let ctxMenu = $state<{
    proj: ProjectRecord;
    x: number;
    y: number;
    multi: boolean;
    flipSub: boolean;
    flipSubY: boolean;
  } | null>(null);
  let ctxMenuEl = $state<HTMLDivElement | null>(null);
  let openSubmenu = $state<'editor' | 'clean' | 'commands' | null>(null);
  let subPos = $state<{ x: number; y: number } | null>(null);
  let subMenuEl = $state<HTMLDivElement | null>(null);
  let subCloseTimer: ReturnType<typeof setTimeout> | null = null;

  function cancelSubClose() {
    if (subCloseTimer) {
      clearTimeout(subCloseTimer);
      subCloseTimer = null;
    }
  }

  function scheduleSubClose(kind: 'editor' | 'clean' | 'commands') {
    cancelSubClose();
    subCloseTimer = setTimeout(() => {
      if (openSubmenu === kind) {
        openSubmenu = null;
        subPos = null;
      }
      subCloseTimer = null;
    }, 120);
  }

  const hasActiveFilters = $derived(
    query.trim().length > 0 || safetyFilter !== 'all' || typeFilter !== 'all'
  );

  function clearFilters() {
    query = '';
    safetyFilter = 'all';
    typeFilter = 'all';
  }

  function toggleSelectAllVisible() {
    const next = new Set(selectedProjectIds);
    if (allVisibleSelected) {
      for (const p of filtered) next.delete(p.id);
    } else {
      for (const p of filtered) next.add(p.id);
    }
    selectedProjectIds = next;
  }

  function toggleProjectCheck(p: ProjectRecord, e?: MouseEvent) {
    if (e?.shiftKey && anchorProjectId !== null) {
      selectRangeTo(p.id, true);
      return;
    }
    const next = new Set(selectedProjectIds);
    if (next.has(p.id)) next.delete(p.id);
    else next.add(p.id);
    selectedProjectIds = next;
    anchorProjectId = p.id;
  }

  function selectRangeTo(targetId: number, keepExisting: boolean) {
    const startIdx = orderedRows.findIndex((p) => p.id === anchorProjectId);
    const endIdx = orderedRows.findIndex((p) => p.id === targetId);
    if (startIdx < 0 || endIdx < 0) {
      selectedProjectIds = new Set([targetId]);
      anchorProjectId = targetId;
      return;
    }
    const lo = Math.min(startIdx, endIdx);
    const hi = Math.max(startIdx, endIdx);
    const next = keepExisting ? new Set(selectedProjectIds) : new Set<number>();
    for (let i = lo; i <= hi; i++) {
      next.add(orderedRows[i].id);
    }
    selectedProjectIds = next;
  }

  function handleRowClick(e: MouseEvent, proj: ProjectRecord) {
    if (e.shiftKey && anchorProjectId !== null) {
      e.preventDefault();
      selectRangeTo(proj.id, e.ctrlKey || e.metaKey);
      onSelectProject(proj);
      return;
    }
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      toggleProjectCheck(proj);
      onSelectProject(proj);
      return;
    }
    selectedProjectIds = new Set([proj.id]);
    anchorProjectId = proj.id;
    onSelectProject(proj);
  }

  function clearProjectSelection() {
    selectedProjectIds = new Set();
    anchorProjectId = null;
  }

  function patchMany(targets: ProjectRecord[], patch: Partial<ProjectSettings>) {
    if (!onSaveProjectSettings) return;
    for (const proj of targets) {
      const cur = settingsFor(proj);
      void onSaveProjectSettings({
        path: proj.rootPath,
        neverClean: patch.neverClean ?? cur?.neverClean ?? false,
        hidden: patch.hidden ?? cur?.hidden ?? false,
        excluded: patch.excluded ?? cur?.excluded ?? false,
        sizeLimitEnabled:
          patch.sizeLimitEnabled !== undefined
            ? patch.sizeLimitEnabled
            : cur?.sizeLimitEnabled ?? null,
        sizeLimitGb:
          patch.sizeLimitGb !== undefined ? patch.sizeLimitGb : cur?.sizeLimitGb ?? null,
      });
    }
    closeMenu();
  }

  function selectCleanupForMany(targets: ProjectRecord[]) {
    for (const p of targets) {
      if (!isProjectChecked(p)) onToggleProject(p);
    }
    closeMenu();
  }

  function refreshMany(targets: ProjectRecord[]) {
    if (!onRefreshProject) return;
    for (const p of targets) {
      void onRefreshProject(p.rootPath);
    }
    closeMenu();
  }

  function normKey(path: string): string {
    return path.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();
  }

  function settingsFor(p: ProjectRecord): ProjectSettings | null {
    const kr = normKey(p.rootPath);
    const kt = normKey(p.targetPath);
    return (
      projectSettingsList.find((s) => normKey(s.path) === kr || normKey(s.path) === kt) ?? null
    );
  }

  function isClean(p: ProjectRecord): boolean {
    return p.totalBytes === 0 && p.items.length === 0;
  }

  const tabCounts = $derived.by(() => {
    let all = 0;
    let notClean = 0;
    let inUse = 0;
    let clean = 0;
    let hidden = 0;
    let excluded = 0;
    for (const p of projects) {
      const s = settingsFor(p);
      if (s?.excluded) {
        excluded += 1;
        continue;
      }
      if (s?.hidden) {
        hidden += 1;
        continue;
      }
      if (p.inUse) inUse += 1;
      if (isClean(p)) {
        clean += 1;
        if (!hideClean) all += 1;
      } else {
        all += 1;
        if (!hideInUse || !p.inUse) notClean += 1;
      }
    }
    return { all, notClean, inUse, clean, hidden, excluded };
  });

  const tabs: { id: ProjectTab; label: string }[] = [
    { id: 'all', label: 'All' },
    { id: 'notClean', label: 'Not clean' },
    { id: 'inUse', label: 'In use' },
    { id: 'clean', label: 'Clean' },
    { id: 'hidden', label: 'Hidden' },
    { id: 'excluded', label: 'Excluded' },
  ];

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = projects.filter((p) => {
      const s = settingsFor(p);
      const isHidden = s?.hidden ?? false;
      const isExcluded = s?.excluded ?? false;

      if (activeTab === 'excluded' && !isExcluded) return false;
      if (activeTab === 'hidden' && (!isHidden || isExcluded)) return false;
      if (activeTab === 'all' && (isHidden || isExcluded || (hideClean && isClean(p)))) return false;
      if (activeTab === 'notClean' && (isHidden || isExcluded || isClean(p) || (hideInUse && p.inUse))) return false;
      if (activeTab === 'inUse' && (isHidden || isExcluded || !p.inUse)) return false;
      if (activeTab === 'clean' && (isHidden || isExcluded || !isClean(p))) return false;

      if (q) {
        const hit =
          p.name.toLowerCase().includes(q) ||
          p.rootPath.toLowerCase().includes(q) ||
          p.targetPath.toLowerCase().includes(q);
        if (!hit) return false;
      }
      if (safetyFilter !== 'all') {
        if (p.safety !== safetyFilter && !p.items.some((i) => i.safety === safetyFilter)) {
          return false;
        }
      }
      if (typeFilter === 'tauri' && !p.isTauri) return false;
      if (typeFilter === 'workspace' && !p.isWorkspace) return false;
      if (typeFilter === 'orphan' && !p.isOrphan) return false;
      return true;
    });

    const safetyOrder: Record<Safety, number> = {
      safe: 0,
      slowRebuild: 1,
      needsInternet: 2,
      keep: 3,
    };

    list.sort((a, b) => {
      let cmp = 0;
      if (sortBy === 'name') cmp = a.name.toLowerCase().localeCompare(b.name.toLowerCase());
      else if (sortBy === 'modified') cmp = a.lastModified - b.lastModified;
      else if (sortBy === 'safety') cmp = safetyOrder[a.safety] - safetyOrder[b.safety];
      else cmp = a.totalBytes - b.totalBytes;
      return sortDesc ? -cmp : cmp;
    });

    return list;
  });

  const groupedNotClean = $derived.by(() => {
    if (activeTab !== 'notClean' || hideInUse) return null;
    const idle = filtered.filter((p) => !p.inUse);
    const busy = filtered.filter((p) => p.inUse);
    if (busy.length === 0) return null;
    return [
      { key: 'idle', label: 'Ready to clean', count: idle.length, items: idle, busy: false },
      { key: 'busy', label: 'In use', count: busy.length, items: busy, busy: true },
    ].filter((g) => g.items.length > 0);
  });

  const orderedRows = $derived(
    groupedNotClean ? groupedNotClean.flatMap((g) => g.items) : filtered
  );

  const selectedProjects = $derived(
    orderedRows.filter((p) => selectedProjectIds.has(p.id))
  );
  const ctxCleanOpts = $derived(
    ctxMenu ? cleanOptionsFor(ctxMenu.multi ? selectedProjects : [ctxMenu.proj]) : []
  );
  const ctxSelectDisabled = $derived(
    ctxMenu ? ctxMenu.proj.inUse || ctxMenu.proj.items.every((i) => i.safety === 'keep' || i.inUse) : false
  );
  const ctxSelectDisabledReason = $derived(
    ctxMenu && ctxSelectDisabled ? selectDisabledReason(ctxMenu.proj) : ''
  );
  const allVisibleSelected = $derived(
    filtered.length > 0 && filtered.every((p) => selectedProjectIds.has(p.id))
  );
  const someVisibleSelected = $derived(
    filtered.some((p) => selectedProjectIds.has(p.id)) && !allVisibleSelected
  );

  function isProjectChecked(p: ProjectRecord): boolean {
    const deletable = p.items.filter(
      (i) => i.safety !== 'keep' && !i.inUse && i.kind !== 'incremental'
    );
    if (deletable.length === 0) return false;
    return deletable.every((i) => selectedItemIds.has(i.id));
  }

  function toggleSort(col: 'size' | 'name' | 'modified' | 'safety') {
    if (sortBy === col) {
      sortDesc = !sortDesc;
    } else {
      sortBy = col;
      sortDesc = col === 'size' || col === 'modified';
    }
  }

  function handleRowKeydown(e: KeyboardEvent, idx: number, proj: ProjectRecord) {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      const next = orderedRows[Math.min(idx + 1, orderedRows.length - 1)];
      if (next) {
        onSelectProject(next);
        document.getElementById(`proj-row-${next.id}`)?.focus();
      }
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      const prev = orderedRows[Math.max(idx - 1, 0)];
      if (prev) {
        onSelectProject(prev);
        document.getElementById(`proj-row-${prev.id}`)?.focus();
      }
    } else if (e.key === ' ') {
      e.preventDefault();
      onToggleProject(proj);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      onSelectProject(proj);
    }
  }

  type CleanOption = {
    key: string;
    label: string;
    ids: number[];
    bytes: number;
    accent?: boolean;
    disabledReason?: string;
  };

  function dedupBytes(items: Item[]): number {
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
    return bytes;
  }

  function disabledReasonForItems(
    targets: ProjectRecord[],
    matchingRaw: Item[],
    emptyLabel: string
  ): string {
    if (targets.every(isClean)) {
      return targets.length > 1
        ? 'Selected projects have no build output on disk.'
        : 'Project has no build output on disk yet.';
    }
    if (matchingRaw.length === 0) return emptyLabel;
    const busy = matchingRaw.filter((i) => i.inUse);
    if (busy.length > 0) {
      const reasons = [...new Set(busy.map((i) => i.inUseReason?.trim()).filter((r): r is string => Boolean(r)))];
      if (reasons.length === 1) return `In use: ${reasons[0]}`;
      return `${formatBytes(dedupBytes(busy))} currently in use — close the active build or running app first.`;
    }
    if (matchingRaw.every((i) => i.safety === 'keep')) {
      return 'Protected items — never deletable.';
    }
    return 'Nothing available to clean right now.';
  }

  function selectDisabledReason(proj: ProjectRecord): string {
    if (isClean(proj)) return 'Project has no build output on disk yet.';
    const busy = proj.items.filter((i) => i.inUse);
    if (proj.inUse || (busy.length > 0 && proj.items.every((i) => i.safety === 'keep' || i.inUse))) {
      const reasons = [...new Set(busy.map((i) => i.inUseReason?.trim()).filter((r): r is string => Boolean(r)))];
      if (reasons.length === 1) return `In use: ${reasons[0]}`;
      return 'Currently in use by an active build or running executable.';
    }
    if (proj.items.every((i) => i.safety === 'keep')) {
      return 'All items in this project are protected and cannot be deleted.';
    }
    return '';
  }

  function cleanOptionsFor(targets: ProjectRecord[]): CleanOption[] {
    const rawAll = targets.flatMap((p) => p.items);
    const rawInc = rawAll.filter((i) => i.kind === 'incremental');
    const rawDebug = rawAll.filter((i) => i.profile === 'debug' && i.kind !== 'incremental');
    const rawRelease = rawAll.filter((i) => i.profile === 'release');

    const inc = rawInc.filter((i) => i.safety !== 'keep' && !i.inUse);
    const debug = rawDebug.filter((i) => i.safety !== 'keep' && !i.inUse);
    const release = rawRelease.filter((i) => i.safety !== 'keep' && !i.inUse);
    const all = rawAll.filter((i) => i.safety !== 'keep' && !i.inUse);

    return [
      {
        key: 'inc',
        label: 'Incremental cache',
        ids: inc.map((i) => i.id),
        bytes: dedupBytes(inc),
        accent: true,
        disabledReason: inc.length === 0 ? disabledReasonForItems(targets, rawInc, 'No incremental cache found.') : undefined,
      },
      {
        key: 'debug',
        label: 'Debug builds',
        ids: debug.map((i) => i.id),
        bytes: dedupBytes(debug),
        disabledReason: debug.length === 0 ? disabledReasonForItems(targets, rawDebug, 'No debug build outputs found.') : undefined,
      },
      {
        key: 'release',
        label: 'Release builds',
        ids: release.map((i) => i.id),
        bytes: dedupBytes(release),
        disabledReason: release.length === 0 ? disabledReasonForItems(targets, rawRelease, 'No release build outputs found.') : undefined,
      },
      {
        key: 'all',
        label: 'All deletable outputs',
        ids: all.map((i) => i.id),
        bytes: dedupBytes(all),
        disabledReason: all.length === 0 ? disabledReasonForItems(targets, rawAll, 'No deletable outputs found.') : undefined,
      },
    ];
  }

  async function openContextMenu(e: MouseEvent, proj: ProjectRecord) {
    e.preventDefault();
    e.stopPropagation();
    const isMulti = selectedProjectIds.size > 1 && selectedProjectIds.has(proj.id);
    if (!isMulti) {
      selectedProjectIds = new Set([proj.id]);
      anchorProjectId = proj.id;
      onSelectProject(proj);
    }
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const margin = 8;
    const estW = 240;
    const estH = isMulti ? 310 : 500;
    openSubmenu = null;
    subPos = null;
    ctxMenu = {
      proj,
      x: Math.min(e.clientX, Math.max(margin, vw - estW - margin)),
      y: Math.min(e.clientY, Math.max(margin, vh - estH - margin)),
      multi: isMulti,
      flipSub: e.clientX + estW + 276 > vw,
      flipSubY: e.clientY + 430 > vh,
    };
    await tick();
    if (!ctxMenu || !ctxMenuEl) return;
    // Use offsetWidth/offsetHeight so active scale() transitions cannot skew menu measurements.
    const menuW = ctxMenuEl.offsetWidth || estW;
    const menuH = Math.min(ctxMenuEl.scrollHeight || ctxMenuEl.offsetHeight || estH, vh - margin * 2);
    const maxX = Math.max(margin, vw - menuW - margin);
    const maxY = Math.max(margin, vh - menuH - margin);
    const minY = Math.min(42, maxY);
    const clampedX = Math.max(margin, Math.min(maxX, e.clientX));
    const clampedY = Math.max(minY, Math.min(maxY, e.clientY));
    ctxMenu = {
      ...ctxMenu,
      x: clampedX,
      y: clampedY,
      flipSub: clampedX + menuW + 290 > vw,
      flipSubY: clampedY + 460 > vh,
    };
  }

  async function showSubmenu(kind: 'editor' | 'clean' | 'commands', trigger: EventTarget | null) {
    cancelSubClose();
    openSubmenu = kind;
    if (!(trigger instanceof HTMLElement)) {
      subPos = null;
      return;
    }
    const row = trigger.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const margin = 8;
    const estW = kind === 'commands' ? 276 : 240;
    const initialX = row.right + 4 + estW <= vw - margin ? row.right + 4 : Math.max(margin, row.left - estW - 4);
    subPos = { x: initialX, y: Math.max(margin, Math.min(vh - 200, row.top - 5)) };
    await tick();
    if (openSubmenu !== kind || !subMenuEl) return;
    const subW = subMenuEl.offsetWidth || estW;
    const subH = Math.min(subMenuEl.scrollHeight || subMenuEl.offsetHeight || 200, vh - margin * 2);
    const fitsRight = row.right + 4 + subW <= vw - margin;
    const fitsLeft = row.left - 4 - subW >= margin;
    const finalX = fitsRight
      ? row.right + 4
      : fitsLeft
        ? row.left - 4 - subW
        : Math.max(margin, Math.min(vw - subW - margin, row.left));
    const maxTop = Math.max(margin, vh - subH - margin);
    const minTop = Math.min(42, maxTop);
    const finalY = Math.max(minTop, Math.min(maxTop, row.top - 5));
    subPos = { x: finalX, y: finalY };
  }

  function closeMenu() {
    cancelSubClose();
    ctxMenu = null;
    openSubmenu = null;
    subPos = null;
  }

  function patchSetting(proj: ProjectRecord, patch: Partial<ProjectSettings>) {
    if (!onSaveProjectSettings) return;
    const cur = settingsFor(proj);
    void onSaveProjectSettings({
      path: proj.rootPath,
      neverClean: patch.neverClean ?? cur?.neverClean ?? false,
      hidden: patch.hidden ?? cur?.hidden ?? false,
      excluded: patch.excluded ?? cur?.excluded ?? false,
      sizeLimitEnabled:
        patch.sizeLimitEnabled !== undefined
          ? patch.sizeLimitEnabled
          : cur?.sizeLimitEnabled ?? null,
      sizeLimitGb:
        patch.sizeLimitGb !== undefined ? patch.sizeLimitGb : cur?.sizeLimitGb ?? null,
    });
    closeMenu();
  }

  async function copyPath(path: string) {
    try {
      await navigator.clipboard.writeText(path);
    } catch {
      // Ignore clipboard permission errors
    }
    closeMenu();
  }

  function onGlobalKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && ctxMenu) closeMenu();
  }

  onMount(() => {
    if (tableWrapEl && scrollTop > 0) {
      tableWrapEl.scrollTop = scrollTop;
    }
    window.addEventListener('click', closeMenu);
    window.addEventListener('keydown', onGlobalKeydown);
    window.addEventListener('resize', closeMenu);
  });

  onDestroy(() => {
    cancelSubClose();
    window.removeEventListener('click', closeMenu);
    window.removeEventListener('keydown', onGlobalKeydown);
    window.removeEventListener('resize', closeMenu);
  });
</script>

<div class="projects-pane">
  <div class="tabs-bar" role="tablist" aria-label="Project views">
    {#each tabs as tab (tab.id)}
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === tab.id}
        class={['tab-btn', activeTab === tab.id && 'active']}
        onclick={() => (activeTab = tab.id)}
      >
        <span>{tab.label}</span>
        <span class="tab-count num">{tabCounts[tab.id]}</span>
      </button>
    {/each}
  </div>

  <div class="toolbar">
    <input
      bind:this={searchInputEl}
      type="search"
      class="input search"
      placeholder="Search projects or paths… (Ctrl+F)"
      bind:value={query}
      aria-label="Search projects"
    />
    <Select
      value={safetyFilter}
      ariaLabel="Filter by safety"
      options={[
        { value: 'all', label: 'All ratings' },
        { value: 'safe', label: 'Safe' },
        { value: 'slowRebuild', label: 'Slow rebuild' },
        { value: 'needsInternet', label: 'Needs internet' },
        { value: 'keep', label: 'Keep' },
      ]}
      onchange={(v) => (safetyFilter = v as typeof safetyFilter)}
    />
    <Select
      value={typeFilter}
      ariaLabel="Filter by project type"
      options={[
        { value: 'all', label: 'All types' },
        { value: 'tauri', label: 'Tauri apps' },
        { value: 'workspace', label: 'Workspaces' },
        { value: 'orphan', label: 'Orphaned' },
      ]}
      onchange={(v) => (typeFilter = v as typeof typeFilter)}
    />
    {#if activeTab === 'all'}
      <label class="hide-inuse-toggle">
        <Toggle
          checked={hideClean}
          ariaLabel="Hide clean projects"
          onchange={(next) => (hideClean = next)}
        />
        <span>Hide clean</span>
      </label>
    {:else if activeTab === 'notClean'}
      <label class="hide-inuse-toggle">
        <Toggle
          checked={hideInUse}
          ariaLabel="Hide in-use projects"
          onchange={(next) => (hideInUse = next)}
        />
        <span>Hide in use</span>
      </label>
    {/if}
    {#if selectedProjectIds.size > 1}
      <div class="sel-chip">
        <span>{selectedProjectIds.size} selected</span>
        <button
          type="button"
          class="sel-clear"
          aria-label="Clear selection"
          data-tooltip="Clear selection"
          onclick={clearProjectSelection}
        >
          <Icon name="x" size={12} />
        </button>
      </div>
    {/if}
  </div>

  <div
    class="table-wrap"
    bind:this={tableWrapEl}
    onscroll={(e) => {
      closeMenu();
      scrollTop = (e.currentTarget as HTMLDivElement).scrollTop;
    }}
  >
    {#if filtered.length === 0 && !scanning}
      <div class="empty-state">
        <div class="empty-state-icon" aria-hidden="true">
          <Icon name={hasActiveFilters ? 'search' : 'projects'} size={20} />
        </div>
        {#if projects.length === 0}
          <h3 class="empty-state-title">No Rust projects yet</h3>
          <p class="empty-state-text">No Rust projects in these folders. Add another folder from the top bar.</p>
        {:else if hasActiveFilters}
          <h3 class="empty-state-title">No matching projects</h3>
          <p class="empty-state-text">Try adjusting your search or filter selections.</p>
          <div class="empty-state-actions">
            <button type="button" class="btn btn-sm" onclick={clearFilters}>
              <Icon name="x" size={13} />
              <span>Clear filters</span>
            </button>
          </div>
        {:else if activeTab === 'hidden'}
          <h3 class="empty-state-title">No hidden projects</h3>
          <p class="empty-state-text">Right-click any project to hide it from the main list.</p>
        {:else if activeTab === 'excluded'}
          <h3 class="empty-state-title">No excluded projects</h3>
          <p class="empty-state-text">Right-click any project to exclude it from auto clean and the main list.</p>
        {:else if activeTab === 'all' && hideClean}
          <h3 class="empty-state-title">All projects are clean</h3>
          <p class="empty-state-text">Turn off "Hide clean" to view projects with no build output on disk.</p>
        {:else if activeTab === 'notClean'}
          <h3 class="empty-state-title">No non-clean projects{hideInUse ? ' idle' : ''}</h3>
          <p class="empty-state-text">
            {hideInUse
              ? 'All projects with build output are either clean or currently in use. Turn off "Hide in use" to see active ones.'
              : 'Every visible project is clean right now.'}
          </p>
        {:else if activeTab === 'inUse'}
          <h3 class="empty-state-title">No projects in use</h3>
          <p class="empty-state-text">No active Cargo builds or running executables are holding target folders.</p>
        {:else if activeTab === 'clean'}
          <h3 class="empty-state-title">No clean projects</h3>
          <p class="empty-state-text">Every tracked project currently has build output on disk.</p>
        {/if}
      </div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th class="col-check">
              <span
                class="tt-wrap"
                data-tooltip={filtered.length === 0 ? 'No visible projects to select.' : 'Select all visible projects'}
              >
                <Checkbox
                  checked={allVisibleSelected}
                  indeterminate={someVisibleSelected}
                  disabled={filtered.length === 0}
                  ariaLabel="Select all visible projects"
                  onchange={toggleSelectAllVisible}
                />
              </span>
            </th>
            <th class="col-name">
              <button type="button" class="sort-btn" onclick={() => toggleSort('name')}>
                Project {sortBy === 'name' ? (sortDesc ? '↓' : '↑') : ''}
              </button>
            </th>
            <th class="num col-size">
              <button type="button" class="sort-btn" onclick={() => toggleSort('size')}>
                Size {sortBy === 'size' ? (sortDesc ? '↓' : '↑') : ''}
              </button>
            </th>
            <th class="col-used">
              <button type="button" class="sort-btn" onclick={() => toggleSort('modified')}>
                Last built {sortBy === 'modified' ? (sortDesc ? '↓' : '↑') : ''}
              </button>
            </th>
            <th class="col-safety">
              <button type="button" class="sort-btn" onclick={() => toggleSort('safety')}>
                Safety {sortBy === 'safety' ? (sortDesc ? '↓' : '↑') : ''}
              </button>
            </th>
          </tr>
        </thead>
        <tbody>
          {#if groupedNotClean}
            {#each groupedNotClean as group (group.key)}
              <tr class="group-divider-row" aria-label={group.label}>
                <td colspan="5">
                  <div class={['group-divider', group.busy && 'busy']}>
                    <span>{group.label}</span>
                    <span class="tab-count num">{group.count}</span>
                  </div>
                </td>
              </tr>
              {#each group.items as proj (proj.id || proj.targetPath)}
                <tr
                  id="proj-row-{proj.id}"
                  tabindex="0"
                  class={[
                    activeProjectId === proj.id && 'active',
                    selectedProjectIds.has(proj.id) && 'selected',
                    proj.inUse && 'in-use',
                  ]}
                  onclick={(e) => handleRowClick(e, proj)}
                  oncontextmenu={(e) => openContextMenu(e, proj)}
                  onkeydown={(e) =>
                    handleRowKeydown(
                      e,
                      orderedRows.findIndex((x) => x.id === proj.id),
                      proj
                    )}
                >
                  <td class="col-check" onclick={(e) => e.stopPropagation()}>
                    <Checkbox
                      checked={selectedProjectIds.has(proj.id)}
                      ariaLabel="Select {proj.name}"
                      onclick={(e) => toggleProjectCheck(proj, e)}
                    />
                  </td>
                  <td class="col-name">
                    <div class="name-line">
                      <span class="proj-name" data-tooltip={proj.name}>{proj.name}</span>
                      {#if proj.isTauri || proj.isWorkspace || proj.isOrphan || settingsFor(proj)?.neverClean || proj.sharedProjects.length > 1 || proj.artifacts.length > 0}
                        <span class="tag-group">
                          {#if proj.isTauri}<span class="tag tag-tauri" data-tooltip="Tauri desktop app">Tauri</span>{/if}
                          {#if proj.isWorkspace}<span class="tag tag-ws" data-tooltip="Cargo workspace">WS</span>{/if}
                          {#if proj.isOrphan}<span class="tag tag-orphan" data-tooltip="Orphaned build output (no Cargo.toml)">Orphan</span>{/if}
                          {#if settingsFor(proj)?.neverClean}<span class="tag tag-pinned" data-tooltip="Pinned as never clean">Pinned</span>{/if}
                          {#if proj.sharedProjects.length > 1}
                            <span class="tag tag-shared" data-tooltip="Shared across {proj.sharedProjects.length} projects">
                              Shared ({proj.sharedProjects.length})
                            </span>
                          {/if}
                          {#if proj.artifacts.length > 0}
                            <span class="tag tag-pkg" data-tooltip="{proj.artifacts.length} rescuable artifact(s)">
                              {proj.artifacts.length} pkg
                            </span>
                          {/if}
                        </span>
                      {/if}
                    </div>
                    <div class="mono muted proj-path" data-tooltip={proj.targetPath}>{proj.targetPath}</div>
                  </td>
                  <td class="num col-size">{formatBytes(proj.totalBytes)}</td>
                  <td class="col-used muted">{formatRelativeTime(proj.lastModified)}</td>
                  <td class="col-safety">
                    <SafetyBadge
                      safety={proj.safety}
                      inUse={proj.inUse}
                      clean={isClean(proj)}
                    />
                  </td>
                </tr>
              {/each}
            {/each}
          {:else}
            {#each filtered as proj, idx (proj.id || proj.targetPath)}
              <tr
                id="proj-row-{proj.id}"
                tabindex="0"
                class={[
                  activeProjectId === proj.id && 'active',
                  selectedProjectIds.has(proj.id) && 'selected',
                  proj.inUse && 'in-use',
                ]}
                onclick={(e) => handleRowClick(e, proj)}
                oncontextmenu={(e) => openContextMenu(e, proj)}
                onkeydown={(e) => handleRowKeydown(e, idx, proj)}
              >
                <td class="col-check" onclick={(e) => e.stopPropagation()}>
                  <Checkbox
                    checked={selectedProjectIds.has(proj.id)}
                    ariaLabel="Select {proj.name}"
                    onclick={(e) => toggleProjectCheck(proj, e)}
                  />
                </td>
                <td class="col-name">
                  <div class="name-line">
                    <span class="proj-name" data-tooltip={proj.name}>{proj.name}</span>
                    {#if proj.isTauri || proj.isWorkspace || proj.isOrphan || settingsFor(proj)?.neverClean || proj.sharedProjects.length > 1 || proj.artifacts.length > 0}
                      <span class="tag-group">
                        {#if proj.isTauri}<span class="tag tag-tauri" data-tooltip="Tauri desktop app">Tauri</span>{/if}
                        {#if proj.isWorkspace}<span class="tag tag-ws" data-tooltip="Cargo workspace">WS</span>{/if}
                        {#if proj.isOrphan}<span class="tag tag-orphan" data-tooltip="Orphaned build output (no Cargo.toml)">Orphan</span>{/if}
                        {#if settingsFor(proj)?.neverClean}<span class="tag tag-pinned" data-tooltip="Pinned as never clean">Pinned</span>{/if}
                        {#if proj.sharedProjects.length > 1}
                          <span class="tag tag-shared" data-tooltip="Shared across {proj.sharedProjects.length} projects">
                            Shared ({proj.sharedProjects.length})
                          </span>
                        {/if}
                        {#if proj.artifacts.length > 0}
                          <span class="tag tag-pkg" data-tooltip="{proj.artifacts.length} rescuable artifact(s)">
                            {proj.artifacts.length} pkg
                          </span>
                        {/if}
                      </span>
                    {/if}
                  </div>
                  <div class="mono muted proj-path" data-tooltip={proj.targetPath}>{proj.targetPath}</div>
                </td>
                <td class="num col-size">{formatBytes(proj.totalBytes)}</td>
                <td class="col-used muted">{formatRelativeTime(proj.lastModified)}</td>
                <td class="col-safety">
                  <SafetyBadge
                    safety={proj.safety}
                    inUse={proj.inUse}
                    clean={isClean(proj)}
                  />
                </td>
              </tr>
            {/each}
          {/if}
        </tbody>
      </table>
    {/if}
  </div>
</div>

{#if ctxMenu}
  <div
    bind:this={ctxMenuEl}
    class="ctx-menu"
    role="menu"
    tabindex="-1"
    style="left: {ctxMenu.x}px; top: {ctxMenu.y}px; transform-origin: {ctxMenu.flipSub ? 'top right' : 'top left'};"
    transition:scale={{ duration: reducedMotion() ? 0 : 120, start: 0.95, opacity: 0, easing: cubicOut }}
    onclick={(e) => e.stopPropagation()}
    onkeydown={(e) => e.key === 'Escape' && closeMenu()}
    oncontextmenu={(e) => e.preventDefault()}
  >
    {#if ctxMenu.multi}
      <div class="ctx-header">{selectedProjects.length} projects selected</div>
      {#if onQuickCleanIncremental}
        <div
          class="ctx-sub-wrap"
          role="none"
          onmouseenter={(e) => void showSubmenu('clean', e.currentTarget)}
          onmouseleave={() => scheduleSubClose('clean')}
        >
          <button
            type="button"
            class="ctx-item ctx-accent ctx-has-sub"
            role="menuitem"
            aria-haspopup="menu"
            aria-expanded={openSubmenu === 'clean'}
            onclick={(e) => {
              if (openSubmenu === 'clean') {
                openSubmenu = null;
                subPos = null;
              } else {
                void showSubmenu('clean', e.currentTarget.parentElement);
              }
            }}
          >
            <Icon name="clean" size={14} />
            <span class="ctx-text">Clean ({selectedProjects.length})</span>
            <Icon name="chevronRight" size={13} />
          </button>
          {#if openSubmenu === 'clean'}
            <div
              bind:this={subMenuEl}
              class="ctx-submenu ctx-submenu-fixed"
              role="menu"
              tabindex="-1"
              style={subPos ? `left: ${subPos.x}px; top: ${subPos.y}px;` : undefined}
              onmouseenter={cancelSubClose}
            >
              {#each ctxCleanOpts as opt (opt.key)}
                <div class="tt-wrap-block" data-tooltip={opt.disabledReason}>
                  <button
                    type="button"
                    class={['ctx-item', opt.accent && opt.ids.length > 0 && 'ctx-accent']}
                    role="menuitem"
                    disabled={opt.ids.length === 0}
                    onclick={() => {
                      onQuickCleanIncremental(opt.ids);
                      closeMenu();
                    }}
                  >
                    <span class="ctx-text">{opt.label}</span>
                    <span class="ctx-meta num">{opt.ids.length > 0 ? formatBytes(opt.bytes) : '0 B'}</span>
                  </button>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => selectCleanupForMany(selectedProjects)}
      >
        <Icon name="check" size={14} />
        <span>Select outputs for cleanup</span>
      </button>
      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => patchMany(selectedProjects, { neverClean: true })}
      >
        <Icon name="pin" size={14} />
        <span>Pin all as never clean</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => patchMany(selectedProjects, { neverClean: false })}
      >
        <Icon name="pin" size={14} />
        <span>Unpin all</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => patchMany(selectedProjects, { hidden: activeTab !== 'hidden' })}
      >
        <Icon name={activeTab === 'hidden' ? 'eye' : 'eyeOff'} size={14} />
        <span>{activeTab === 'hidden' ? 'Unhide' : 'Hide'} {selectedProjects.length} projects</span>
      </button>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => patchMany(selectedProjects, { excluded: activeTab !== 'excluded' })}
      >
        <Icon name="ban" size={14} />
        <span>{activeTab === 'excluded' ? 'Restore' : 'Exclude'} {selectedProjects.length} projects</span>
      </button>
      <div class="ctx-sep"></div>
      {#if onRefreshProject}
        <button
          type="button"
          class="ctx-item"
          role="menuitem"
          onclick={() => refreshMany(selectedProjects)}
        >
          <Icon name="scan" size={14} />
          <span>Refresh {selectedProjects.length} projects</span>
        </button>
      {/if}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          clearProjectSelection();
          closeMenu();
        }}
      >
        <Icon name="x" size={14} />
        <span>Clear selection</span>
      </button>
    {:else}
    <div class="ctx-header" data-tooltip={ctxMenu.proj.name}>{ctxMenu.proj.name}</div>
    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      onclick={() => {
        onSelectProject(ctxMenu!.proj);
        closeMenu();
      }}
    >
      <Icon name="eye" size={14} />
      <span>Open details</span>
    </button>
    {#if !ctxMenu.proj.isOrphan && onOpenFolder}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          void onOpenFolder(projectOpenRoot(ctxMenu!.proj.rootPath, ctxMenu!.proj.isTauri));
          closeMenu();
        }}
      >
        <Icon name="folder" size={14} />
        <span>Open project folder</span>
      </button>
    {/if}
    {#if !ctxMenu.proj.isOrphan && onOpenTerminal}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          void onOpenTerminal(projectOpenRoot(ctxMenu!.proj.rootPath, ctxMenu!.proj.isTauri));
          closeMenu();
        }}
      >
        <Icon name="terminal" size={14} />
        <span>Open in terminal</span>
      </button>
    {/if}
    {#if !ctxMenu.proj.isOrphan && onRunCommand}
      <div
        class="ctx-sub-wrap"
        role="none"
        onmouseenter={(e) => void showSubmenu('commands', e.currentTarget)}
        onmouseleave={() => scheduleSubClose('commands')}
      >
        <button
          type="button"
          class="ctx-item ctx-has-sub"
          role="menuitem"
          aria-haspopup="menu"
          aria-expanded={openSubmenu === 'commands'}
          onclick={(e) => {
            if (openSubmenu === 'commands') {
              openSubmenu = null;
              subPos = null;
            } else {
              void showSubmenu('commands', e.currentTarget.parentElement);
            }
          }}
        >
          <Icon name="play" size={14} />
          <span class="ctx-text">Commands</span>
          <Icon name="chevronRight" size={13} />
        </button>
        {#if openSubmenu === 'commands'}
          <div
            bind:this={subMenuEl}
            class="ctx-submenu ctx-submenu-fixed ctx-submenu-wide"
            role="menu"
            tabindex="-1"
            style={subPos ? `left: ${subPos.x}px; top: ${subPos.y}px;` : undefined}
            onmouseenter={cancelSubClose}
          >
            {#if ctxMenu.proj.isTauri}
              <button
                type="button"
                class="ctx-item ctx-accent"
                role="menuitem"
                data-tooltip="Launch Tauri dev server in a new terminal (auto-detects pnpm/npm/yarn/bun/cargo)."
                onclick={() => {
                  void onRunCommand(projectOpenRoot(ctxMenu!.proj.rootPath, true), 'tauri_dev');
                  closeMenu();
                }}
              >
                <Icon name="play" size={14} />
                <span class="ctx-text">Run Tauri dev</span>
                <span class="ctx-meta mono">tauri dev</span>
              </button>
              <button
                type="button"
                class="ctx-item"
                role="menuitem"
                data-tooltip="cargo tauri dev"
                onclick={() => {
                  void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_tauri_dev');
                  closeMenu();
                }}
              >
                <Icon name="play" size={14} />
                <span class="ctx-text">Cargo Tauri dev</span>
                <span class="ctx-meta mono">cargo tauri dev</span>
              </button>
              <button
                type="button"
                class="ctx-item"
                role="menuitem"
                data-tooltip="Build production Tauri bundle in a new terminal."
                onclick={() => {
                  void onRunCommand(projectOpenRoot(ctxMenu!.proj.rootPath, true), 'tauri_build');
                  closeMenu();
                }}
              >
                <Icon name="archive" size={14} />
                <span class="ctx-text">Build Tauri app</span>
                <span class="ctx-meta mono">tauri build</span>
              </button>
              <button
                type="button"
                class="ctx-item"
                role="menuitem"
                data-tooltip="cargo tauri build"
                onclick={() => {
                  void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_tauri_build');
                  closeMenu();
                }}
              >
                <Icon name="archive" size={14} />
                <span class="ctx-text">Cargo Tauri build</span>
                <span class="ctx-meta mono">cargo tauri build</span>
              </button>
              <div class="ctx-sep"></div>
            {/if}
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo check"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_check');
                closeMenu();
              }}
            >
              <Icon name="check" size={14} />
              <span class="ctx-text">Check</span>
              <span class="ctx-meta mono">cargo check</span>
            </button>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo build"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_build');
                closeMenu();
              }}
            >
              <Icon name="tools" size={14} />
              <span class="ctx-text">Build (debug)</span>
              <span class="ctx-meta mono">cargo build</span>
            </button>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo build --release"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_build_release');
                closeMenu();
              }}
            >
              <Icon name="tools" size={14} />
              <span class="ctx-text">Build (release)</span>
              <span class="ctx-meta mono">--release</span>
            </button>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo run"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_run');
                closeMenu();
              }}
            >
              <Icon name="play" size={14} />
              <span class="ctx-text">Run</span>
              <span class="ctx-meta mono">cargo run</span>
            </button>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo test"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_test');
                closeMenu();
              }}
            >
              <Icon name="check" size={14} />
              <span class="ctx-text">Test</span>
              <span class="ctx-meta mono">cargo test</span>
            </button>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo clippy --all-targets"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_clippy');
                closeMenu();
              }}
            >
              <Icon name="sparkle" size={14} />
              <span class="ctx-text">Clippy</span>
              <span class="ctx-meta mono">--all-targets</span>
            </button>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo update"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_update');
                closeMenu();
              }}
            >
              <Icon name="refreshAll" size={14} />
              <span class="ctx-text">Update deps</span>
              <span class="ctx-meta mono">cargo update</span>
            </button>
            <div class="ctx-sep"></div>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo clean && cargo build"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_rebuild');
                closeMenu();
              }}
            >
              <Icon name="refreshAll" size={14} />
              <span class="ctx-text">Rebuild (debug)</span>
              <span class="ctx-meta mono">clean + build</span>
            </button>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo clean && cargo build --release"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_rebuild_release');
                closeMenu();
              }}
            >
              <Icon name="refreshAll" size={14} />
              <span class="ctx-text">Rebuild (release)</span>
              <span class="ctx-meta mono">clean + rel</span>
            </button>
            <button
              type="button"
              class="ctx-item"
              role="menuitem"
              data-tooltip="cargo clean"
              onclick={() => {
                void onRunCommand(ctxMenu!.proj.rootPath, 'cargo_clean');
                closeMenu();
              }}
            >
              <Icon name="trash" size={14} />
              <span class="ctx-text">Cargo clean</span>
              <span class="ctx-meta mono">cargo clean</span>
            </button>
          </div>
        {/if}
      </div>
    {/if}
    {#if !ctxMenu.proj.isOrphan && onOpenEditor && (visibleEditors.length > 0 || onManageEditors)}
      <div
        class="ctx-sub-wrap"
        role="none"
        onmouseenter={(e) => void showSubmenu('editor', e.currentTarget)}
        onmouseleave={() => scheduleSubClose('editor')}
      >
        <button
          type="button"
          class="ctx-item ctx-has-sub"
          role="menuitem"
          aria-haspopup="menu"
          aria-expanded={openSubmenu === 'editor'}
          onclick={(e) => {
            if (openSubmenu === 'editor') {
              openSubmenu = null;
              subPos = null;
            } else {
              void showSubmenu('editor', e.currentTarget.parentElement);
            }
          }}
        >
          <Icon name="code" size={14} />
          <span class="ctx-text">Open with editor</span>
          <Icon name="chevronRight" size={13} />
        </button>
        {#if openSubmenu === 'editor'}
          <div
            bind:this={subMenuEl}
            class="ctx-submenu ctx-submenu-fixed"
            role="menu"
            tabindex="-1"
            style={subPos ? `left: ${subPos.x}px; top: ${subPos.y}px;` : undefined}
            onmouseenter={cancelSubClose}
          >
            {#each visibleEditors as ed (ed.id)}
              <button
                type="button"
                class="ctx-item"
                role="menuitem"
                onclick={() => {
                  void onOpenEditor(ed.id, projectOpenRoot(ctxMenu!.proj.rootPath, ctxMenu!.proj.isTauri));
                  closeMenu();
                }}
              >
                <Icon name="code" size={14} />
                <span>{ed.name}</span>
              </button>
            {/each}
            {#if visibleEditors.length === 0}
              <div class="ctx-empty muted">No editors detected</div>
            {/if}
            {#if onManageEditors}
              <div class="ctx-sep"></div>
              <button
                type="button"
                class="ctx-item"
                role="menuitem"
                onclick={() => {
                  onManageEditors();
                  closeMenu();
                }}
              >
                <Icon name="settings" size={14} />
                <span>Customize editors…</span>
              </button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
    <div class="ctx-sep"></div>
    {#if onQuickCleanIncremental}
      <div
        class="ctx-sub-wrap"
        role="none"
        onmouseenter={(e) => void showSubmenu('clean', e.currentTarget)}
        onmouseleave={() => scheduleSubClose('clean')}
      >
        <button
          type="button"
          class="ctx-item ctx-accent ctx-has-sub"
          role="menuitem"
          aria-haspopup="menu"
          aria-expanded={openSubmenu === 'clean'}
          onclick={(e) => {
            if (openSubmenu === 'clean') {
              openSubmenu = null;
              subPos = null;
            } else {
              void showSubmenu('clean', e.currentTarget.parentElement);
            }
          }}
        >
          <Icon name="clean" size={14} />
          <span class="ctx-text">Clean</span>
          <Icon name="chevronRight" size={13} />
        </button>
        {#if openSubmenu === 'clean'}
          <div
            bind:this={subMenuEl}
            class="ctx-submenu ctx-submenu-fixed"
            role="menu"
            tabindex="-1"
            style={subPos ? `left: ${subPos.x}px; top: ${subPos.y}px;` : undefined}
            onmouseenter={cancelSubClose}
          >
            {#each ctxCleanOpts as opt (opt.key)}
              <div class="tt-wrap-block" data-tooltip={opt.disabledReason}>
                <button
                  type="button"
                  class={['ctx-item', opt.accent && opt.ids.length > 0 && 'ctx-accent']}
                  role="menuitem"
                  disabled={opt.ids.length === 0}
                  onclick={() => {
                    onQuickCleanIncremental(opt.ids);
                    closeMenu();
                  }}
                >
                  <span class="ctx-text">{opt.label}</span>
                  <span class="ctx-meta num">{opt.ids.length > 0 ? formatBytes(opt.bytes) : '0 B'}</span>
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
    <div class="tt-wrap-block" data-tooltip={ctxSelectDisabledReason || undefined}>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        disabled={ctxSelectDisabled}
        onclick={() => {
          onToggleProject(ctxMenu!.proj);
          closeMenu();
        }}
      >
        <Icon name="check" size={14} />
        <span>{isProjectChecked(ctxMenu.proj) ? 'Deselect project' : 'Select for cleanup'}</span>
      </button>
    </div>
    {#if onRescue && ctxMenu.proj.artifacts.length > 0}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          onRescue(ctxMenu!.proj);
          closeMenu();
        }}
      >
        <Icon name="archive" size={14} />
        <span>Rescue {ctxMenu.proj.artifacts.length} artifact(s)</span>
      </button>
    {/if}
    <div class="ctx-sep"></div>
    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      onclick={() =>
        patchSetting(ctxMenu!.proj, {
          neverClean: !(settingsFor(ctxMenu!.proj)?.neverClean ?? false),
        })}
    >
      <Icon name="pin" size={14} />
      <span>
        {settingsFor(ctxMenu.proj)?.neverClean ? 'Unpin (allow auto clean)' : 'Pin as never clean'}
      </span>
    </button>
    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      onclick={() =>
        patchSetting(ctxMenu!.proj, {
          hidden: !(settingsFor(ctxMenu!.proj)?.hidden ?? false),
        })}
    >
      <Icon name={settingsFor(ctxMenu.proj)?.hidden ? 'eye' : 'eyeOff'} size={14} />
      <span>{settingsFor(ctxMenu.proj)?.hidden ? 'Unhide project' : 'Hide project'}</span>
    </button>
    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      onclick={() =>
        patchSetting(ctxMenu!.proj, {
          excluded: !(settingsFor(ctxMenu!.proj)?.excluded ?? false),
        })}
    >
      <Icon name="ban" size={14} />
      <span>{settingsFor(ctxMenu.proj)?.excluded ? 'Restore excluded' : 'Exclude project'}</span>
    </button>
    <div class="ctx-sep"></div>
    {#if onRefreshProject}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          void onRefreshProject(ctxMenu!.proj.rootPath);
          closeMenu();
        }}
      >
        <Icon name="scan" size={14} />
        <span>Refresh project</span>
      </button>
    {/if}
    {#if !ctxMenu.proj.isOrphan}
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => void copyPath(projectOpenRoot(ctxMenu!.proj.rootPath, ctxMenu!.proj.isTauri))}
      >
        <Icon name="copy" size={14} />
        <span>Copy project path</span>
      </button>
    {/if}
    <button
      type="button"
      class="ctx-item"
      role="menuitem"
      onclick={() => void copyPath(ctxMenu!.proj.targetPath)}
    >
      <Icon name="copy" size={14} />
      <span>Copy target path</span>
    </button>
    {#if onManageEditors}
      <div class="ctx-sep"></div>
      <button
        type="button"
        class="ctx-item"
        role="menuitem"
        onclick={() => {
          onManageEditors();
          closeMenu();
        }}
      >
        <Icon name="settings" size={14} />
        <span>Customize editors…</span>
      </button>
    {/if}
    {/if}
  </div>
{/if}

<style>
  .projects-pane {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .tabs-bar {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: var(--space-2) var(--space-4) 0;
    background: var(--surface);
    border-bottom: 1px solid var(--line-subtle);
    overflow-x: auto;
  }

  .tab-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--control-h-sm);
    padding: 0 var(--space-3);
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 500;
    cursor: pointer;
    transition: color 120ms ease, border-color 120ms ease;
    white-space: nowrap;
  }

  .tab-btn:hover {
    color: var(--text);
  }

  .tab-btn.active {
    color: var(--accent);
    border-bottom-color: var(--accent);
    font-weight: 600;
  }

  .tab-count {
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
    padding: 0 6px;
    border-radius: var(--radius-pill);
    min-width: 20px;
    text-align: center;
  }

  .tab-btn.active .tab-count {
    color: var(--accent);
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 22%, transparent);
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--line);
    background: var(--surface);
    flex-wrap: wrap;
  }

  .search {
    flex: 1;
    min-width: 160px;
  }

  .hide-inuse-toggle {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    height: var(--control-h);
    padding: 0 var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--surface-alt);
    font-size: var(--text-sm);
    font-weight: 500;
    color: var(--text);
    white-space: nowrap;
    cursor: pointer;
    flex-shrink: 0;
  }

  .table-wrap {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    background: transparent;
  }

  .data-table {
    width: 100%;
    table-layout: fixed;
    border-collapse: collapse;
  }

  .data-table thead th {
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--surface-solid);
    border-bottom: 1px solid var(--line);
    padding: 10px var(--space-3);
    text-align: left;
    font-size: var(--text-sm);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
    white-space: nowrap;
  }

  .data-table thead th.num {
    text-align: right;
  }

  .sort-btn {
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
    padding: 0;
  }

  .sort-btn:hover {
    color: var(--text);
  }

  .data-table tbody tr {
    border-bottom: 1px solid var(--line-subtle);
    cursor: pointer;
    transition: background-color 80ms ease;
    user-select: none;
    -webkit-user-select: none;
  }

  .data-table tbody tr:hover {
    background: var(--surface-alt);
  }

  .data-table tbody tr.active,
  .data-table tbody tr.selected {
    background: var(--accent-soft);
  }

  .data-table tbody tr.selected {
    box-shadow: inset 2px 0 0 var(--accent);
  }

  .data-table tbody tr.group-divider-row,
  .data-table tbody tr.group-divider-row:hover {
    background: var(--surface-alt);
    cursor: default;
  }

  .data-table tbody tr.group-divider-row td {
    padding: 6px var(--space-3);
  }

  .group-divider {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-xs);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .group-divider.busy {
    color: var(--danger);
  }

  .data-table td {
    padding: 10px var(--space-3);
    vertical-align: middle;
  }

  .data-table thead th.col-check,
  .data-table td.col-check {
    width: 44px;
    padding-left: 0;
    padding-right: 0;
    text-align: center;
    vertical-align: middle;
  }

  .col-check :global(.tt-wrap) {
    vertical-align: middle;
  }

  .sel-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--control-h);
    padding: 0 var(--space-2) 0 var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
    border: 1px solid color-mix(in srgb, var(--accent) 26%, transparent);
    color: var(--accent);
    font-size: var(--text-sm);
    font-weight: 600;
    white-space: nowrap;
  }

  .sel-clear {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--accent);
    cursor: pointer;
  }

  .sel-clear:hover {
    background: color-mix(in srgb, var(--accent) 16%, transparent);
  }

  .col-name {
    min-width: 0;
    overflow: hidden;
  }

  .name-line {
    display: flex;
    align-items: center;
    gap: 5px 8px;
    flex-wrap: wrap;
    min-width: 0;
  }

  .proj-name {
    font-weight: 500;
    word-break: break-word;
    min-width: 0;
  }

  .proj-path {
    margin-top: 4px;
    font-size: var(--text-xs);
    word-break: break-word;
    overflow-wrap: anywhere;
    white-space: normal;
    line-height: 1.45;
  }

  .col-size {
    font-weight: 600;
    width: 88px;
  }

  .col-used {
    font-size: var(--text-sm);
    white-space: nowrap;
    width: 102px;
  }

  .col-safety {
    width: 128px;
  }

  /* Custom native-styled context menu */
  .ctx-menu {
    position: fixed;
    z-index: 300;
    min-width: 218px;
    max-width: calc(100vw - 16px);
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    padding: 5px;
    border-radius: var(--radius-md);
    background: var(--surface-solid);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-dialog);
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .ctx-header {
    padding: 4px 10px 5px;
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    border-bottom: 1px solid var(--line-subtle);
    margin-bottom: 2px;
    flex-shrink: 0;
  }

  .ctx-item {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    height: 27px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font-size: var(--text-base);
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    flex-shrink: 0;
    transition: background-color 100ms ease;
  }

  .ctx-item:hover:not(:disabled) {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .ctx-item:disabled {
    opacity: 0.44;
    cursor: not-allowed;
  }

  .ctx-sep {
    height: 1px;
    margin: 3px 6px;
    background: var(--line-subtle);
    flex-shrink: 0;
  }

  .ctx-accent {
    color: var(--accent);
  }

  .ctx-sub-wrap {
    position: relative;
    flex-shrink: 0;
  }

  .ctx-has-sub .ctx-text {
    flex: 1;
  }

  .ctx-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ctx-meta {
    font-size: var(--text-xs);
    color: var(--muted);
    margin-left: var(--space-2);
    white-space: nowrap;
  }

  .ctx-submenu {
    position: fixed;
    min-width: 230px;
    max-width: calc(100vw - 16px);
    padding: 5px;
    border-radius: var(--radius-md);
    background: var(--surface-solid);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-dialog);
    display: flex;
    flex-direction: column;
    gap: 1px;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    z-index: 320;
  }

  .ctx-submenu-wide {
    min-width: 286px;
  }

  .ctx-empty {
    padding: 6px 10px;
    font-size: var(--text-sm);
  }

  @media (max-width: 780px) {
    .col-used {
      width: 90px;
    }

    .col-size {
      width: 76px;
    }

    .col-safety {
      width: 118px;
    }
  }
</style>
