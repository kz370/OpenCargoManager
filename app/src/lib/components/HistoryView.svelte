<script lang="ts">
  import type { CleanupHistoryRecord } from '../types';
  import { formatBytes, formatTimestamp } from '../format';
  import Icon from './Icon.svelte';

  let { history }: { history: CleanupHistoryRecord[] } = $props();

  let expandedId = $state<number | null>(null);
  const totalFreed = $derived(history.reduce((sum, h) => sum + h.freedBytes, 0));
</script>

<div class="page-shell">
  <div class="page-header-fixed">
    <div class="page-header card">
      <div class="page-header-main">
        <h1 class="page-title">Cleanup history</h1>
        <div class="page-sub">Recorded locally on this machine.</div>
      </div>
      <div class="page-total num total-accent">{formatBytes(totalFreed)} freed total</div>
    </div>
  </div>

  <div class="page-body">
    <div class="page-stack">

    {#if history.length === 0}
      <div class="card empty-state">
        <div class="empty-state-icon" aria-hidden="true">
          <Icon name="history" size={20} />
        </div>
        <h3 class="empty-state-title">No cleanups yet</h3>
        <p class="empty-state-text">Completed manual and automatic cleanups will appear here with exact sizes and outcomes.</p>
      </div>
    {:else}
      <div class="list">
        {#each history as rec (rec.id)}
          <div class="card rec-card">
            <button
              type="button"
              class="rec-header"
              aria-expanded={expandedId === rec.id}
              onclick={() => (expandedId = expandedId === rec.id ? null : rec.id)}
            >
              <div class="rec-meta">
                <span class="chev" aria-hidden="true">
                  <Icon name={expandedId === rec.id ? 'chevronDown' : 'chevronRight'} size={14} />
                </span>
                <span class="rec-date">{formatTimestamp(rec.startedAt)}</span>
                <span class={['tag', rec.source === 'automatic' && 'tag-accent']}>
                  {rec.source === 'automatic' ? 'Automatic' : 'Manual'}
                </span>
                <span class="tag">
                  {rec.deleteMode === 'permanent' ? 'Permanent' : 'Recycle Bin'}
                </span>
                <span class="muted small">{rec.entries.length} item(s)</span>
              </div>
              <span class="num rec-freed">
                {#if rec.deleteMode === 'recycleBin' && rec.freedBytes === 0}
                  Moved to bin
                {:else}
                  {formatBytes(rec.freedBytes)}
                {/if}
              </span>
            </button>

            {#if expandedId === rec.id}
              <div class="entries">
                {#each rec.entries as entry, i (entry.path + i)}
                  <div class="entry-row">
                    <span class="status status-{entry.status}">{entry.status}</span>
                    <div class="entry-main">
                      <div class="mono entry-path">{entry.path}</div>
                      {#if entry.message}
                        <div class="muted small">{entry.message}</div>
                      {/if}
                    </div>
                    <span class="num small">{formatBytes(entry.bytes)}</span>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
    </div>
  </div>
</div>

<style>
  .total-accent {
    color: var(--accent);
    font-size: var(--text-md);
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .rec-card {
    overflow: hidden;
  }

  .rec-header {
    width: 100%;
    border: 0;
    background: transparent;
    padding: var(--space-3) var(--space-4);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    cursor: pointer;
    text-align: left;
  }

  .rec-header:hover {
    background: var(--surface-alt);
  }

  .rec-meta {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
    min-width: 0;
  }

  .chev {
    color: var(--muted);
    display: flex;
    align-items: center;
  }

  .rec-date {
    font-weight: 500;
  }

  .rec-freed {
    font-weight: 600;
    flex-shrink: 0;
  }

  .entries {
    border-top: 1px solid var(--line-subtle);
    background: var(--surface-alt);
  }

  .entry-row {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-4);
    border-bottom: 1px solid var(--line-subtle);
  }

  .entry-row:last-child {
    border-bottom: 0;
  }

  .entry-main {
    flex: 1;
    min-width: 0;
  }

  .entry-path {
    word-break: break-all;
  }

  .status {
    font-size: var(--text-xs);
    font-weight: 600;
    text-transform: uppercase;
    min-width: 58px;
  }

  .status-deleted {
    color: var(--accent);
  }

  .status-skipped {
    color: var(--warn);
  }

  .status-failed {
    color: var(--danger);
  }
</style>
