<script lang="ts">
  import type { DiskUsageBreakdown, ProjectRecord } from '../types';
  import { formatBytes, formatRelativeTime } from '../format';
  import DiskStrip from './DiskStrip.svelte';
  import SafetyBadge from './SafetyBadge.svelte';

  let {
    breakdown,
    projects,
    scanning,
    onScan,
    onCancelScan,
    onFreeSpace,
    onOpenProject,
    onGoSettings,
  }: {
    breakdown: DiskUsageBreakdown;
    projects: ProjectRecord[];
    scanning: boolean;
    onScan: () => void;
    onCancelScan: () => void;
    onFreeSpace: () => void;
    onOpenProject: (project: ProjectRecord) => void;
    onGoSettings: () => void;
  } = $props();

  const biggest = $derived(
    [...projects].sort((a, b) => b.totalBytes - a.totalBytes).slice(0, 6)
  );
  const stalest = $derived(
    [...projects]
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
          <button type="button" class="btn" onclick={onCancelScan}>Cancel</button>
        {:else}
          <button type="button" class="btn" onclick={onScan}>Scan</button>
        {/if}
        <button
          type="button"
          class="btn btn-primary"
          disabled={breakdown.safeBytes === 0 || scanning}
          onclick={onFreeSpace}
        >
          Free safe space
        </button>
      </div>
    </div>

    <DiskStrip {breakdown} />
  </div>

  {#if projects.length === 0 && !scanning}
    <div class="empty card">
      <p>No Rust projects in these folders. Add another folder.</p>
      <button type="button" class="btn" onclick={onGoSettings}>Manage folders</button>
    </div>
  {:else}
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
    padding: 20px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .hero-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .hero-value {
    font-size: 32px;
    font-weight: 600;
    line-height: 1.15;
    letter-spacing: -0.025em;
    text-align: left;
  }

  .hero-label {
    font-size: 14px;
    margin-top: 2px;
  }

  .safe-hint {
    color: var(--accent);
    font-weight: 500;
  }

  .hero-actions {
    display: flex;
    gap: 8px;
  }

  .empty {
    padding: 36px 20px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 12px;
  }

  .empty p {
    margin: 0;
    color: var(--muted);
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
