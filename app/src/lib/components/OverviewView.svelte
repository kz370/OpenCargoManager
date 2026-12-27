<script lang="ts">
  import type { DiskUsageBreakdown, Item, ProjectRecord } from '../types';
  import { formatBytes, formatRelativeTime } from '../format';
  import DiskStrip from './DiskStrip.svelte';
  import SafetyBadge from './SafetyBadge.svelte';
  import Icon from './Icon.svelte';

  let {
    breakdown,
    projects,
    cacheItems = [],
    onAddFolder,
    onFreeSpace,
    onOpenProject,
    onGoSettings,
  }: {
    breakdown: DiskUsageBreakdown;
    projects: ProjectRecord[];
    cacheItems?: Item[];
    onAddFolder: () => void;
    onFreeSpace: () => void;
    onOpenProject: (project: ProjectRecord) => void;
    onGoSettings: () => void;
  } = $props();

  const withOutput = $derived(projects.filter((p) => p.totalBytes > 0));
  const cleanCount = $derived(projects.length - withOutput.length);
  const busySafeItems = $derived([
    ...projects.flatMap((p) => p.items.filter((i) => i.safety === 'safe' && i.inUse)),
    ...cacheItems.filter((i) => i.safety === 'safe' && i.inUse),
  ]);
  const busySafeBytes = $derived(busySafeItems.reduce((sum, i) => sum + i.bytes, 0));
  const busySafeReasons = $derived(
    [...new Set(busySafeItems.map((i) => i.inUseReason?.trim()).filter((r): r is string => Boolean(r)))]
  );
  const freeDisabledReason = $derived(
    breakdown.safeBytes > 0
      ? ''
      : busySafeBytes > 0
        ? busySafeReasons.length === 1
          ? `${formatBytes(busySafeBytes)} of safe items are in use: ${busySafeReasons[0]}`
          : `${formatBytes(busySafeBytes)} of safe items are currently in use (active build or running executable).`
        : 'No safe items available to clean right now.'
  );
  const biggest = $derived(
    [...withOutput].sort((a, b) => b.totalBytes - a.totalBytes).slice(0, 6)
  );
  const stalest = $derived(
    [...withOutput]
      .filter((p) => p.lastModified > 0)
      .sort((a, b) => a.lastModified - b.lastModified)
      .slice(0, 6)
  );
</script>

<div class="page-shell">
  <div class="page-header-fixed">
    <div class="hero card">
      <div class="hero-top">
        <div>
          <div class="hero-value num">{formatBytes(breakdown.totalBytes)}</div>
          <div class="hero-label muted">
            used by Rust
            {#if breakdown.safeBytes > 0}
              · <span class="safe-hint">{formatBytes(breakdown.safeBytes)} safe to remove</span>
            {/if}
          </div>
        </div>
        <div class="hero-actions">
          <span
            class="tt-wrap"
            data-tooltip={freeDisabledReason || `Clean ${formatBytes(breakdown.safeBytes)} of safe items`}
          >
            <button
              type="button"
              class="btn btn-primary"
              disabled={breakdown.safeBytes === 0}
              onclick={onFreeSpace}
            >
              <Icon name="clean" size={14} />
              <span>Free safe space</span>
            </button>
          </span>
        </div>
      </div>

      {#if breakdown.safeBytes === 0 && busySafeBytes > 0}
        <div class="busy-safe-hint small">
          <Icon name="clock" size={13} />
          <span>{freeDisabledReason}</span>
        </div>
      {/if}

      <DiskStrip {breakdown} />
    </div>
  </div>

  <div class="page-body">
    <div class="page-stack">
    {#if projects.length === 0}
      <div class="empty-state card">
        <div class="empty-state-icon" aria-hidden="true">
          <Icon name="folderPlus" size={20} />
        </div>
        <h3 class="empty-state-title">No Rust projects in these folders yet</h3>
        <p class="empty-state-text">Add a folder containing your Rust or Tauri projects to see build output sizes.</p>
        <div class="empty-state-actions btn-group">
          <button type="button" class="btn btn-primary" onclick={onAddFolder}>
            <Icon name="folderPlus" size={15} />
            <span>Add folder</span>
          </button>
          <button type="button" class="btn" onclick={onGoSettings}>
            <Icon name="settings" size={14} />
            <span>Manage folders</span>
          </button>
        </div>
      </div>
    {:else if withOutput.length === 0}
      <div class="empty-state card">
        <div class="empty-state-icon" aria-hidden="true">
          <Icon name="check" size={20} />
        </div>
        <h3 class="empty-state-title">All {projects.length} discovered projects are clean</h3>
        <p class="empty-state-text">
          Watching your folders — any new Cargo build output will appear automatically without rescanning everything.
        </p>
        <div class="empty-state-actions btn-group">
          <button type="button" class="btn" onclick={onAddFolder}>
            <Icon name="folderPlus" size={14} />
            <span>Add folder</span>
          </button>
          <button type="button" class="btn" onclick={() => onOpenProject(projects[0])}>
            <Icon name="projects" size={14} />
            <span>View {projects.length} projects</span>
          </button>
        </div>
      </div>
    {:else}
      {#if cleanCount > 0}
        <div class="muted summary-line small">
          {withOutput.length} project(s) with build output · {cleanCount} clean project(s) tracked
        </div>
      {/if}
      <div class="grid">
        <section class="card list-card">
          <div class="list-header">
            <h2 class="section-title">Biggest projects</h2>
            <span class="muted small">By build output</span>
          </div>
          <div class="rows">
            {#each biggest as p (p.id)}
              <button type="button" class="row-btn" onclick={() => onOpenProject(p)}>
                <div class="row-main">
                  <span class="row-name">{p.name}</span>
                  <SafetyBadge safety={p.safety} inUse={p.inUse} />
                </div>
                <span class="num row-size">{formatBytes(p.totalBytes)}</span>
              </button>
            {/each}
          </div>
        </section>

        <section class="card list-card">
          <div class="list-header">
            <h2 class="section-title">Stalest projects</h2>
            <span class="muted small">Oldest build output</span>
          </div>
          <div class="rows">
            {#each stalest as p (p.id)}
              <button type="button" class="row-btn" onclick={() => onOpenProject(p)}>
                <div class="row-main">
                  <span class="row-name">{p.name}</span>
                  <span class="muted small">{formatRelativeTime(p.lastModified)}</span>
                </div>
                <span class="num row-size">{formatBytes(p.totalBytes)}</span>
              </button>
            {/each}
          </div>
        </section>
      </div>
    {/if}
    </div>
  </div>
</div>

<style>
  .hero {
    padding: var(--space-6);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .hero-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  .hero-value {
    font-size: var(--text-xl);
    font-weight: 700;
    line-height: 1.1;
    letter-spacing: -0.035em;
    text-align: left;
  }

  .hero-label {
    font-size: var(--text-base);
    margin-top: var(--space-1);
  }

  .safe-hint {
    color: var(--accent);
    font-weight: 600;
  }

  .busy-safe-hint {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--warn);
    align-self: flex-start;
  }

  .hero-actions {
    display: flex;
    gap: var(--space-2);
  }

  .summary-line {
    padding: 0 var(--space-1);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: var(--space-4);
  }

  .list-card {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    min-width: 0;
  }

  .list-header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .row-btn {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    width: 100%;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    cursor: pointer;
    text-align: left;
    min-width: 0;
    transition: background-color 100ms ease, border-color 100ms ease;
  }

  .row-btn:hover {
    background: var(--surface-alt);
    border-color: var(--line-subtle);
  }

  .row-main {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    flex-wrap: wrap;
  }

  .row-name {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .row-size {
    font-weight: 600;
    font-size: var(--text-base);
    flex-shrink: 0;
  }
</style>
