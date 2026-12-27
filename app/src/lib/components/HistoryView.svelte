<script lang="ts">
  import type { CleanupHistoryRecord } from '../types';
  import { formatBytes, formatTimestamp } from '../format';
  import Icon from './Icon.svelte';

  let { history }: { history: CleanupHistoryRecord[] } = $props();

  let expandedId = $state<number | null>(null);
  const totalFreed = $derived(history.reduce((sum, h) => sum + h.freedBytes, 0));
</script>

<div class="history-view">
  <div class="header card">
    <div>
      <h1>Cleanup history</h1>
      <div class="muted sub">Recorded locally on this machine.</div>
    </div>
    <div class="total num">{formatBytes(totalFreed)} freed total</div>
  </div>

  {#if history.length === 0}
    <div class="card empty muted">No cleanups have been run yet.</div>
  {:else}
    <div class="list">
      {#each history as rec (rec.id)}
        <div class="card rec-card">
          <button
            type="button"
            class="rec-header"
            onclick={() => (expandedId = expandedId === rec.id ? null : rec.id)}
          >
            <div class="rec-meta">
              <span class="chev" aria-hidden="true">
                <Icon name={expandedId === rec.id ? 'chevronDown' : 'chevronRight'} size={14} />
              </span>
              <span class="rec-date">{formatTimestamp(rec.startedAt)}</span>
              <span class={['mode-tag', rec.source === 'automatic' && 'auto-tag']}>
                {rec.source === 'automatic' ? 'Automatic' : 'Manual'}
              </span>
              <span class="mode-tag">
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

<style>
  .history-view {
    padding: 20px;
    overflow-y: auto;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .header {
    padding: 16px 20px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  .sub {
    font-size: 13px;
  }

  .total {
    font-size: 16px;
    font-weight: 600;
    color: var(--accent);
  }

  .empty {
    padding: 36px;
    text-align: center;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .rec-card {
    overflow: hidden;
  }

  .rec-header {
    width: 100%;
    border: 0;
    background: transparent;
    padding: 12px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    cursor: pointer;
    text-align: left;
  }

  .rec-header:hover {
    background: var(--surface-alt);
  }

  .rec-meta {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .chev {
    color: var(--muted);
    display: flex;
    align-items: center;
  }

  .rec-date {
    font-weight: 500;
  }

  .mode-tag {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 999px;
    border: 1px solid var(--line);
    color: var(--muted);
    background: var(--surface-alt);
  }

  .auto-tag {
    color: var(--accent);
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 26%, transparent);
    font-weight: 500;
  }

  .rec-freed {
    font-weight: 600;
  }

  .entries {
    border-top: 1px solid var(--line-subtle);
    background: var(--surface-alt);
  }

  .entry-row {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 8px 16px;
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
    font-size: 11px;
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

  .small {
    font-size: 12px;
  }
</style>
