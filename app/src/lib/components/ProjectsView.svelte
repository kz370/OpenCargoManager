<script lang="ts">
  import type { Item, ProjectRecord, Safety } from '../types';
  import { formatBytes, formatRelativeTime } from '../format';
  import SafetyBadge from './SafetyBadge.svelte';
  import Toggle from './Toggle.svelte';

  let {
    projects,
    selectedItemIds,
    activeProjectId,
    scanning,
    onSelectProject,
    onToggleProject,
    onToggleItem,
    searchInputEl = $bindable(null),
  }: {
    projects: ProjectRecord[];
    selectedItemIds: Set<number>;
    activeProjectId: number | null;
    scanning: boolean;
    onSelectProject: (project: ProjectRecord) => void;
    onToggleProject: (project: ProjectRecord) => void;
    onToggleItem?: (item: Item) => void;
    searchInputEl?: HTMLInputElement | null;
  } = $props();

  let query = $state('');
  let safetyFilter = $state<'all' | Safety>('all');
  let typeFilter = $state<'all' | 'tauri' | 'workspace' | 'orphan'>('all');
  let hideEmpty = $state(false);
  let sortBy = $state<'size' | 'name' | 'modified' | 'safety'>('size');
  let sortDesc = $state(true);

  const filtered = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = projects.filter((p) => {
      if (hideEmpty && p.totalBytes === 0 && p.items.length === 0) return false;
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

  function isProjectChecked(p: ProjectRecord): boolean {
    const deletable = p.items.filter((i) => i.safety !== 'keep' && !i.inUse && i.kind !== 'incremental');
    if (deletable.length === 0) return false;
    return deletable.every((i) => selectedItemIds.has(i.id));
  }

  function isProjectPartial(p: ProjectRecord): boolean {
    if (isProjectChecked(p)) return false;
    return p.items.some((i) => selectedItemIds.has(i.id));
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
      const next = filtered[Math.min(idx + 1, filtered.length - 1)];
      if (next) {
        onSelectProject(next);
        document.getElementById(`proj-row-${next.id}`)?.focus();
      }
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      const prev = filtered[Math.max(idx - 1, 0)];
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
</script>

<div class="projects-pane">
  <div class="toolbar">
    <input
      bind:this={searchInputEl}
      type="search"
      class="input search"
      placeholder="Search projects or paths… (Ctrl+F)"
      bind:value={query}
      aria-label="Search projects"
    />
    <select class="select" bind:value={safetyFilter} aria-label="Filter by safety">
      <option value="all">All ratings</option>
      <option value="safe">Safe</option>
      <option value="slowRebuild">Slow rebuild</option>
      <option value="needsInternet">Needs internet</option>
      <option value="keep">Keep</option>
    </select>
    <select class="select" bind:value={typeFilter} aria-label="Filter by project type">
      <option value="all">All types</option>
      <option value="tauri">Tauri apps</option>
      <option value="workspace">Workspaces</option>
      <option value="orphan">Orphaned</option>
    </select>
    <div class="hide-empty-toggle">
      <Toggle
        checked={hideEmpty}
        ariaLabel="Hide projects with no build output"
        onchange={(next) => (hideEmpty = next)}
      />
      <span class="muted">Hide empty</span>
    </div>
  </div>

  <div class="table-wrap">
    {#if filtered.length === 0 && !scanning}
      <div class="empty muted">
        {#if projects.length === 0}
          No Rust projects in these folders. Add another folder.
        {:else}
          No projects match the current filters.
        {/if}
      </div>
    {:else}
      <table class="data-table">
        <thead>
          <tr>
            <th class="col-check" aria-label="Select"></th>
            <th>
              <button type="button" class="sort-btn" onclick={() => toggleSort('name')}>
                Project {sortBy === 'name' ? (sortDesc ? '↓' : '↑') : ''}
              </button>
            </th>
            <th class="num">
              <button type="button" class="sort-btn" onclick={() => toggleSort('size')}>
                Size {sortBy === 'size' ? (sortDesc ? '↓' : '↑') : ''}
              </button>
            </th>
            <th>
              <button type="button" class="sort-btn" onclick={() => toggleSort('modified')}>
                Used {sortBy === 'modified' ? (sortDesc ? '↓' : '↑') : ''}
              </button>
            </th>
            <th>
              <button type="button" class="sort-btn" onclick={() => toggleSort('safety')}>
                Safety {sortBy === 'safety' ? (sortDesc ? '↓' : '↑') : ''}
              </button>
            </th>
          </tr>
        </thead>
        <tbody>
          {#each filtered as proj, idx (proj.id || proj.targetPath)}
            <tr
              id="proj-row-{proj.id}"
              tabindex="0"
              class={[activeProjectId === proj.id && 'active', proj.inUse && 'in-use']}
              onclick={() => onSelectProject(proj)}
              onkeydown={(e) => handleRowKeydown(e, idx, proj)}
            >
              <td class="col-check" onclick={(e) => e.stopPropagation()}>
                <Toggle
                  checked={isProjectChecked(proj)}
                  indeterminate={isProjectPartial(proj)}
                  disabled={proj.inUse || proj.items.every((i) => i.safety === 'keep' || i.inUse)}
                  ariaLabel="Select {proj.name}"
                  onchange={() => onToggleProject(proj)}
                />
              </td>
              <td class="col-name">
                <div class="name-line">
                  <span class="proj-name">{proj.name}</span>
                  {#if proj.isTauri}<span class="mini-tag">Tauri</span>{/if}
                  {#if proj.isWorkspace}<span class="mini-tag">WS</span>{/if}
                  {#if proj.isOrphan}<span class="mini-tag">Orphan</span>{/if}
                  {#if proj.sharedProjects.length > 1}
                    <span class="mini-tag" title="Shared across {proj.sharedProjects.length} projects">
                      Shared ({proj.sharedProjects.length})
                    </span>
                  {/if}
                  {#if proj.artifacts.length > 0}
                    <span class="mini-tag" title="{proj.artifacts.length} rescuable artifact(s)">
                      {proj.artifacts.length} pkg
                    </span>
                  {/if}
                </div>
                <div class="mono muted proj-path" title={proj.targetPath}>{proj.targetPath}</div>
              </td>
              <td class="num col-size">{formatBytes(proj.totalBytes)}</td>
              <td class="col-used muted">{formatRelativeTime(proj.lastModified)}</td>
              <td class="col-safety">
                <SafetyBadge
                  safety={proj.safety}
                  inUse={proj.inUse}
                  clean={!proj.hasTarget && proj.totalBytes === 0 && proj.items.length === 0}
                />
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</div>

<style>
  .projects-pane {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
    flex-wrap: wrap;
  }

  .search {
    flex: 1;
    min-width: 180px;
  }

  .hide-empty-toggle {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
    white-space: nowrap;
    padding-left: 4px;
  }

  .table-wrap {
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
    background: transparent;
  }

  .empty {
    padding: 40px 20px;
    text-align: center;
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
    padding: 10px 12px;
    text-align: left;
    font-size: 11.5px;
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
  }

  .data-table tbody tr:hover {
    background: var(--surface-alt);
  }

  .data-table tbody tr.active {
    background: var(--accent-soft);
  }

  .data-table td {
    padding: 10px 12px;
    vertical-align: middle;
  }

  .col-check {
    width: 52px;
    padding-right: 0 !important;
  }

  .col-name {
    min-width: 0;
  }

  .name-line {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .proj-name {
    font-weight: 500;
  }

  .proj-path {
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .mini-tag {
    font-size: 11px;
    font-weight: 500;
    padding: 1px 6px;
    border-radius: 999px;
    border: 1px solid var(--line);
    color: var(--muted);
    background: var(--surface-alt);
  }

  .col-size {
    font-weight: 600;
    width: 96px;
  }

  .col-used {
    font-size: 12px;
    white-space: nowrap;
    width: 96px;
  }

  .col-safety {
    width: 132px;
  }
</style>
