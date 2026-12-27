<script lang="ts">
  import type { DiskUsageBreakdown, ProjectRecord } from '../types';
  import { formatBytes, formatRelativeTime } from '../format';
  import DiskStrip from './DiskStrip.svelte';
  import SafetyBadge from './SafetyBadge.svelte';
  import Icon from './Icon.svelte';

  let {
    breakdown,
    projects,
    scanning,
    onScan,
    onCancelScan,
    onAddFolder,
    onFreeSpace,
    onOpenProject,
    onGoSettings,
  }: {
    breakdown: DiskUsageBreakdown;
    projects: ProjectRecord[];
    scanning: boolean;
    onScan: () => void;
    onCancelScan: () => void;
    onAddFolder: () => void;
    onFreeSpace: () => void;
    onOpenProject: (project: ProjectRecord) => void;
    onGoSettings: () => void;
  } = $props();

  const withOutput = $derived(projects.filter((p) => p.totalBytes > 0));
  const cleanCount = $derived(projects.length - withOutput.length);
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

<div class="overview">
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
        {#if scanning}
          <button type="button" class="btn" onclick={onCancelScan}>
            <Icon name="stop" size={14} />
            <span>Cancel</span>
          </button>
        {:else}
          <button type="button" class="btn" onclick={onScan}>
            <Icon name="scan" size={14} />
            <span>Scan</span>
          </button>
        {/if}
        <button
          type="button"
          class="btn btn-primary"
          disabled={breakdown.safeBytes === 0 || scanning}
          onclick={onFreeSpace}
        >
          <Icon name="clean" size={14} />
          <span>Free safe space</span>
        </button>
      </div>
    </div>

    <DiskStrip {breakdown} />
  </div>

  {#if projects.length === 0 && !scanning}
    <div class="empty card">
      <div class="empty-icon" aria-hidden="true">
        <Icon name="folderPlus" size={22} />
      </div>
      <h3>No Rust projects in these folders yet</h3>
      <p class="muted">Add a folder containing your Rust or Tauri projects to see build output sizes.</p>
      <div class="empty-actions">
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
  {:else if withOutput.length === 0 && !scanning}
    <div class="empty card">
      <div class="empty-icon" aria-hidden="true">
        <Icon name="check" size={22} />
      </div>
      <h3>All {projects.length} discovered projects are clean</h3>
      <p class="muted">
        Watching your folders — any new Cargo build output will appear automatically without rescanning everything.
      </p>
      <div class="empty-actions">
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
      <div class="muted summary-line">
        {withOutput.length} project(s) with build output · {cleanCount} clean project(s) tracked
      </div>
    {/if}
    <div class="grid">
      <section class="card list-card">
        <div class="list-header">
          <h2>Biggest projects</h2>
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
          <h2>Stalest projects</h2>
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

<style>
  .overview {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 20px;
    overflow-y: auto;
    height: 100%;
  }

  .hero {
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .hero-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .hero-value {
    font-size: 36px;
    font-weight: 700;
    line-height: 1.1;
    letter-spacing: -0.035em;
    text-align: left;
  }

  .hero-label {
    font-size: 13.5px;
    margin-top: 4px;
  }

  .safe-hint {
    color: var(--accent);
    font-weight: 600;
  }

  .hero-actions {
    display: flex;
    gap: 8px;
  }

  .empty {
    padding: 44px 24px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }

  .empty-icon {
    width: 48px;
    height: 48px;
    border-radius: 14px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--accent-soft);
    color: var(--accent);
    border: 1px solid color-mix(in srgb, var(--accent) 20%, transparent);
    margin-bottom: 4px;
  }

  .empty h3 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    letter-spacing: -0.015em;
  }

  .empty p {
    margin: 0;
    font-size: 13px;
    max-width: 420px;
  }

  .empty-actions {
    display: flex;
    gap: 8px;
    margin-top: 6px;
    flex-wrap: wrap;
    justify-content: center;
  }

  .summary-line {
    font-size: 12.5px;
    padding: 0 4px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 16px;
  }

  .list-card {
    padding: 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .list-header {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
  }

  .list-header h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }

  .small {
    font-size: 12px;
  }

  .rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .row-btn {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 8px 10px;
    border-radius: 4px;
    border: 1px solid transparent;
    background: transparent;
    cursor: pointer;
    text-align: left;
    transition: background-color 100ms ease, border-color 100ms ease;
  }

  .row-btn:hover {
    background: var(--surface-alt);
    border-color: var(--line-subtle);
  }

  .row-main {
    display: flex;
    align-items: center;
    gap: 8px;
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
    font-size: 13px;
  }
</style>
