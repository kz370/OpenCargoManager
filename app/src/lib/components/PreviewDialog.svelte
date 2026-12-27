<script lang="ts">
  import type { CleanEntryResult, CleanPlan, CleanupSummary } from '../types';
  import { formatBytes } from '../format';
  import SafetyBadge from './SafetyBadge.svelte';
  import Icon from './Icon.svelte';

  let {
    plan,
    running = false,
    progressEntries = [],
    summary = null,
    onConfirm,
    onClose,
  }: {
    plan: CleanPlan;
    running?: boolean;
    progressEntries?: CleanEntryResult[];
    summary?: CleanupSummary | null;
    onConfirm: (planId: number) => void;
    onClose: () => void;
  } = $props();

  const isPermanent = $derived(plan.deleteMode === 'permanent');
  const blockedIds = $derived(new Set(plan.warnings.filter((w) => w.blocking).map((w) => w.itemId)));
  const statusMap = $derived.by(() => {
    const map = new Map<number, CleanEntryResult>();
    for (const e of progressEntries) map.set(e.itemId, e);
    return map;
  });
</script>

<div class="backdrop" role="presentation">
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="preview-title">
    <div class="dialog-header">
      <div>
        <h2 id="preview-title" class="dialog-title">
          {#if summary}
            Cleanup complete
          {:else if running}
            Cleaning…
          {:else}
            Preview removal
          {/if}
        </h2>
        <p class="dialog-sub muted">
          {#if summary}
            {#if summary.deleteMode === 'recycleBin'}
              Moved {summary.deletedCount} item(s) to Recycle Bin — space is freed once you empty it ({summary.skippedCount} skipped, {summary.failedCount} failed).
            {:else}
              Freed {formatBytes(summary.freedBytes)} ({summary.deletedCount} deleted, {summary.skippedCount} skipped, {summary.failedCount} failed).
            {/if}
          {:else}
            {#if isPermanent}
              Permanent deletion frees disk space immediately and cannot be undone.
            {:else}
              Items will be moved to the Recycle Bin. Disk space is freed once you empty it.
            {/if}
          {/if}
        </p>
      </div>
      {#if !running}
        <button type="button" class="btn btn-ghost btn-sm btn-icon-only" onclick={onClose} aria-label="Close dialog">
          <Icon name="x" size={14} />
        </button>
      {/if}
    </div>

    {#if plan.warnings.length > 0 && !summary}
      <div class="warnings">
        {#each plan.warnings as w (w.itemId + w.message)}
          <div class={['warning-row', w.blocking && 'blocking']}>
            <strong>{w.blocking ? 'Blocked:' : 'Note:'}</strong>
            <span>{w.message}</span>
            <span class="mono muted warn-path">{w.path}</span>
          </div>
        {/each}
      </div>
    {/if}

    <div class="table-wrap">
      <table class="preview-table">
        <thead>
          <tr>
            <th>Exact path</th>
            <th>Safety</th>
            <th class="num">Size</th>
            {#if running || summary}
              <th>Result</th>
            {/if}
          </tr>
        </thead>
        <tbody>
          {#each plan.items as item (item.id)}
            <tr class={[blockedIds.has(item.id) && !statusMap.get(item.id) && 'blocked']}>
              <td class="mono path-cell" title={item.path}>{item.path}</td>
              <td><SafetyBadge safety={item.safety} inUse={item.inUse} /></td>
              <td class="num">{formatBytes(item.bytes)}</td>
              {#if running || summary}
                <td class="result-cell">
                  {#if statusMap.get(item.id)}
                    <span class="status status-{statusMap.get(item.id)!.status}" title={statusMap.get(item.id)!.message}>
                      {statusMap.get(item.id)!.status}
                    </span>
                    {#if statusMap.get(item.id)!.status !== 'deleted'}
                      <div class="muted small">{statusMap.get(item.id)!.message}</div>
                    {/if}
                  {:else}
                    <span class="muted small">Pending…</span>
                  {/if}
                </td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="dialog-footer">
      <div class="footer-note muted">
        {#if !summary}
          Sizes are estimates and may differ slightly from real space freed.
        {/if}
      </div>
      <div class="footer-actions">
        {#if summary}
          <button type="button" class="btn btn-primary" onclick={onClose}>
            <Icon name="check" size={14} />
            <span>Done</span>
          </button>
        {:else}
          <button type="button" class="btn" disabled={running} onclick={onClose}>
            <Icon name="x" size={14} />
            <span>Cancel</span>
          </button>
          <button
            type="button"
            class="btn btn-danger"
            disabled={running || plan.deletableBytes === 0}
            onclick={() => onConfirm(plan.id)}
          >
            <Icon name="trash" size={14} />
            <span>
              {#if running}
                Deleting…
              {:else if isPermanent}
                Delete {formatBytes(plan.deletableBytes)}
              {:else}
                Move {formatBytes(plan.deletableBytes)} to Trash
              {/if}
            </span>
          </button>
        {/if}
      </div>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(8, 16, 19, 0.44);
    backdrop-filter: blur(6px);
    -webkit-backdrop-filter: blur(6px);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 100;
    padding: 20px;
  }

  .dialog {
    width: min(760px, 100%);
    max-height: 86vh;
    background: var(--surface-solid);
    border: 1px solid var(--glass-border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-dialog);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .dialog-header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
    padding: 16px 20px;
    border-bottom: 1px solid var(--line);
  }

  .dialog-title {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  .dialog-sub {
    margin: 4px 0 0;
    font-size: 13px;
  }

  .warnings {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 12px 20px;
    border-bottom: 1px solid var(--line-subtle);
    background: var(--surface-alt);
    max-height: 140px;
    overflow-y: auto;
  }

  .warning-row {
    font-size: 12px;
    padding: 6px 8px;
    border-radius: 4px;
    background: var(--warn-soft);
    color: var(--warn);
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .warning-row.blocking {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .warn-path {
    word-break: break-all;
  }

  .table-wrap {
    flex: 1;
    overflow-y: auto;
    padding: 0 20px;
  }

  .preview-table {
    width: 100%;
    border-collapse: collapse;
    font-size: 13px;
  }

  .preview-table th {
    position: sticky;
    top: 0;
    background: var(--surface);
    text-align: left;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
    padding: 10px 8px;
    border-bottom: 1px solid var(--line);
  }

  .preview-table th.num {
    text-align: right;
  }

  .preview-table td {
    padding: 10px 8px;
    border-bottom: 1px solid var(--line-subtle);
    vertical-align: top;
  }

  .path-cell {
    word-break: break-all;
  }

  tr.blocked {
    opacity: 0.6;
  }

  .status {
    display: inline-block;
    font-size: 12px;
    font-weight: 600;
    text-transform: capitalize;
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
    font-size: 11px;
  }

  .dialog-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 20px;
    border-top: 1px solid var(--line);
    background: var(--surface-alt);
  }

  .footer-note {
    font-size: 12px;
  }

  .footer-actions {
    display: flex;
    gap: 8px;
  }
</style>
