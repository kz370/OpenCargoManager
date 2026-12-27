<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import type {
    CleanEntryResult,
    CleanPlan,
    CleanProgressEvent,
    CleanupSummary,
    Item,
    ProjectRecord,
  } from '../types';
  import { formatBytes, relativePath, truncatePathMiddle } from '../format';
  import { focusTrap } from '../focusTrap';
  import { modalBackdropDuration, modalInParams, modalOutParams } from '../motion';
  import SafetyBadge from './SafetyBadge.svelte';
  import Icon from './Icon.svelte';

  let {
    plan,
    projects = [],
    cargoHome = '',
    running = false,
    progress = null,
    progressEntries = [],
    summary = null,
    onRescueProject,
    onConfirm,
    onClose,
  }: {
    plan: CleanPlan;
    projects?: ProjectRecord[];
    cargoHome?: string;
    running?: boolean;
    progress?: CleanProgressEvent | null;
    progressEntries?: CleanEntryResult[];
    summary?: CleanupSummary | null;
    onRescueProject?: (project: ProjectRecord) => void;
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

  const projectById = $derived.by(() => {
    const map = new Map<number, ProjectRecord>();
    for (const p of projects) map.set(p.id, p);
    return map;
  });

  type ItemGroup = {
    key: string;
    title: string;
    subtitle: string;
    baseDir: string;
    subtotal: number;
    items: Item[];
  };

  const groups = $derived.by<ItemGroup[]>(() => {
    const map = new Map<string, ItemGroup>();
    for (const item of plan.items) {
      const proj = item.projectId !== null ? projectById.get(item.projectId) ?? null : null;
      const key = proj ? `p-${proj.id}` : 'cache';
      let g = map.get(key);
      if (!g) {
        g = {
          key,
          title: proj ? proj.name : 'Global Cargo cache',
          subtitle: proj ? proj.targetPath : cargoHome,
          baseDir: proj ? proj.targetPath : cargoHome,
          subtotal: 0,
          items: [],
        };
        map.set(key, g);
      }
      g.items.push(item);
      g.subtotal += item.bytes;
    }
    return [...map.values()].sort((a, b) => b.subtotal - a.subtotal);
  });

  const totalItems = $derived(Math.max(1, progress?.totalItems ?? plan.items.length));
  const doneCount = $derived(progress?.itemsDone ?? progressEntries.length);
  const deletedBytesSoFar = $derived(
    progress
      ? progress.deletedBytes
      : progressEntries
          .filter((e) => e.status === 'deleted')
          .reduce((acc, e) => acc + e.bytes, 0)
  );
  const totalBytesGoal = $derived(
    Math.max(progress?.totalBytes ?? 0, plan.deletableBytes, deletedBytesSoFar)
  );
  const progressPct = $derived.by(() => {
    if (summary) return 100;
    if (totalBytesGoal > 0) {
      return Math.min(99, Math.round((deletedBytesSoFar / totalBytesGoal) * 100));
    }
    return Math.min(99, Math.round((doneCount / totalItems) * 100));
  });
  const deletedFilesCount = $derived(progress?.deletedFiles ?? 0);

  function rescueProjectForWarning(itemId: number, path: string): ProjectRecord | null {
    const item = plan.items.find((i) => i.id === itemId);
    if (item && item.projectId !== null) {
      const p = projectById.get(item.projectId);
      if (p && p.artifacts.length > 0) return p;
    }
    const lower = path.toLowerCase();
    for (const p of projects) {
      if (p.artifacts.length > 0 && lower.startsWith(p.targetPath.toLowerCase())) {
        return p;
      }
    }
    return null;
  }

  function isArtifactWarning(message: string): boolean {
    const m = message.toLowerCase();
    return m.includes('artifact') || m.includes('installer') || m.includes('rescue');
  }

  const warningRows = $derived(
    plan.warnings.map((w) => ({
      ...w,
      rescueProj: isArtifactWarning(w.message) ? rescueProjectForWarning(w.itemId, w.path) : null,
    }))
  );
</script>

<div class="backdrop" role="presentation" transition:fade={{ duration: modalBackdropDuration() }}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="preview-title"
    tabindex="-1"
    in:scale={{ ...modalInParams(), easing: cubicOut }}
    out:scale={{ ...modalOutParams(), easing: cubicOut }}
    {@attach focusTrap}
  >
    <div class="dialog-header">
      <div>
        <h2 id="preview-title" class="page-title">
          {#if summary}
            Cleanup complete
          {:else if running}
            Cleaning…
          {:else}
            Preview removal
          {/if}
        </h2>
        <p class="page-sub">
          {#if summary}
            {#if summary.deleteMode === 'recycleBin'}
              Moved {summary.deletedCount} item(s) to Recycle Bin — space is freed once you empty it ({summary.skippedCount} skipped, {summary.failedCount} failed).
            {:else}
              Freed {formatBytes(summary.freedBytes)} ({summary.deletedCount} deleted, {summary.skippedCount} skipped, {summary.failedCount} failed).
            {/if}
          {:else if isPermanent}
            Permanent deletion frees disk space immediately and cannot be undone.
          {:else}
            Items will be moved to the Recycle Bin. Disk space is freed once you empty it.
          {/if}
        </p>
      </div>
      {#if !running}
        <button type="button" class="btn btn-ghost btn-sm btn-icon-only" onclick={onClose} aria-label="Close dialog">
          <Icon name="x" size={14} />
        </button>
      {/if}
    </div>

    {#if running}
      <div
        class="progress-wrap"
        role="progressbar"
        aria-valuemin="0"
        aria-valuemax={Math.max(totalBytesGoal, 1)}
        aria-valuenow={Math.min(deletedBytesSoFar, Math.max(totalBytesGoal, 1))}
      >
        <div class="progress-label small">
          <span>
            {isPermanent ? 'Deleting items…' : 'Moving to Recycle Bin…'}
            {#if deletedFilesCount > 0}
              <span class="muted"> · {deletedFilesCount.toLocaleString()} files</span>
            {/if}
          </span>
          <span class="num">
            {formatBytes(deletedBytesSoFar)} of {formatBytes(totalBytesGoal)} ({progressPct}%)
          </span>
        </div>
        <div class="progress-track">
          <div class="progress-fill" style="width: {Math.max(progressPct, 3)}%;"></div>
        </div>
        {#if progress?.currentPath}
          <div class="mono muted tiny progress-path" data-tooltip={progress.currentPath}>
            {truncatePathMiddle(progress.currentPath, 76)}
          </div>
        {/if}
      </div>
    {/if}

    {#if warningRows.length > 0 && !summary}
      <div class="warnings">
        {#each warningRows as w (w.itemId + w.message)}
          <div class={['warning-row', w.blocking && 'blocking']}>
            <div class="warning-copy">
              <div>
                <strong>{w.blocking ? 'Blocked:' : 'Note:'}</strong>
                <span> {w.message}</span>
              </div>
              <div class="mono muted warn-path" data-tooltip={w.path}>{w.path}</div>
            </div>
            {#if w.rescueProj && onRescueProject && !running}
              <button
                type="button"
                class="btn btn-sm rescue-inline-btn"
                onclick={() => onRescueProject(w.rescueProj!)}
              >
                <Icon name="archive" size={13} />
                <span>Rescue files</span>
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {/if}

    <div class="groups-wrap">
      {#each groups as group (group.key)}
        <section class="group-card">
          <div class="group-header">
            <div class="group-title-col">
              <span class="group-title">{group.title}</span>
              <span class="mono muted tiny group-sub" data-tooltip={group.subtitle}>{group.subtitle}</span>
            </div>
            <div class="group-meta">
              <span class="muted tiny">{group.items.length} item(s)</span>
              <span class="num group-subtotal">{formatBytes(group.subtotal)}</span>
            </div>
          </div>

          <div class="group-items">
            {#each group.items as item (item.id)}
              <div class={['item-row', blockedIds.has(item.id) && !statusMap.get(item.id) && 'blocked']}>
                <div class="item-path-col">
                  <span class="mono item-path" data-tooltip={item.path}>
                    {relativePath(item.path, group.baseDir)}
                  </span>
                  {#if (running || summary) && statusMap.get(item.id) && statusMap.get(item.id)!.status !== 'deleted' && statusMap.get(item.id)!.message}
                    <span class="muted tiny">{statusMap.get(item.id)!.message}</span>
                  {/if}
                </div>
                <div class="item-badge-col">
                  <SafetyBadge safety={item.safety} inUse={item.inUse} />
                </div>
                <div class="num item-size-col">{formatBytes(item.bytes)}</div>
                {#if running || summary}
                  <div class="item-result-col">
                    {#if statusMap.get(item.id)}
                      <span class="status status-{statusMap.get(item.id)!.status}" data-tooltip={statusMap.get(item.id)!.message}>
                        {statusMap.get(item.id)!.status}
                      </span>
                    {:else}
                      <span class="muted tiny">Pending…</span>
                    {/if}
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </section>
      {/each}
    </div>

    <div class="dialog-footer">
      <div class="footer-note muted small">
        {#if !summary}
          Sizes are estimates and may differ slightly from real space freed.
        {/if}
      </div>
      <div class="footer-actions btn-group">
        {#if summary}
          <button type="button" class="btn btn-primary" data-focus-initial onclick={onClose}>
            <Icon name="check" size={14} />
            <span>Done</span>
          </button>
        {:else}
          <span class="tt-wrap" data-tooltip={running ? 'Wait for deletion to finish before closing.' : undefined}>
            <button type="button" class="btn" data-focus-initial disabled={running} onclick={onClose}>
              <Icon name="x" size={14} />
              <span>Cancel</span>
            </button>
          </span>
          <span
            class="tt-wrap"
            data-tooltip={running
              ? 'Deletion is currently in progress.'
              : plan.deletableBytes === 0
                ? 'Nothing deletable remains in this plan.'
                : undefined}
          >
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
          </span>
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
    padding: var(--space-5);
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
    gap: var(--space-3);
    padding: var(--space-4) var(--space-5);
    border-bottom: 1px solid var(--line);
  }

  .progress-wrap {
    padding: var(--space-3) var(--space-5);
    border-bottom: 1px solid var(--line-subtle);
    background: var(--surface-alt);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .progress-label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    font-weight: 500;
  }

  .progress-path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .progress-track {
    width: 100%;
    height: 8px;
    border-radius: var(--radius-pill);
    background: var(--line);
    overflow: hidden;
  }

  .progress-fill {
    height: 100%;
    border-radius: var(--radius-pill);
    background: var(--accent);
    transition: width 180ms ease;
  }

  .warnings {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: var(--space-3) var(--space-5);
    border-bottom: 1px solid var(--line-subtle);
    background: var(--surface-alt);
    max-height: 160px;
    overflow-y: auto;
  }

  .warning-row {
    font-size: var(--text-sm);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--warn);
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .warning-row.blocking {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .warning-copy {
    flex: 1;
    min-width: 220px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .warn-path {
    font-size: var(--text-xs);
    word-break: break-all;
  }

  .rescue-inline-btn {
    color: var(--text);
    background: var(--surface-solid);
  }

  .groups-wrap {
    flex: 1;
    overflow-y: auto;
    padding: var(--space-4) var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .group-card {
    border: 1px solid var(--line);
    border-radius: var(--radius-md);
    overflow: hidden;
    background: var(--surface);
  }

  .group-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    background: var(--surface-alt);
    border-bottom: 1px solid var(--line-subtle);
  }

  .group-title-col {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .group-title {
    font-weight: 600;
    font-size: var(--text-base);
  }

  .group-sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .group-meta {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-shrink: 0;
  }

  .group-subtotal {
    font-weight: 600;
    font-size: var(--text-base);
  }

  .group-items {
    display: flex;
    flex-direction: column;
  }

  .item-row {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-bottom: 1px solid var(--line-subtle);
    font-size: var(--text-base);
  }

  .item-row:last-child {
    border-bottom: 0;
  }

  .item-row.blocked {
    opacity: 0.6;
  }

  .item-path-col {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .item-path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .item-badge-col {
    flex-shrink: 0;
  }

  .item-size-col {
    width: 78px;
    flex-shrink: 0;
    font-weight: 500;
  }

  .item-result-col {
    width: 68px;
    flex-shrink: 0;
    text-align: right;
  }

  .status {
    display: inline-block;
    font-size: var(--text-sm);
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

  .dialog-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-5);
    border-top: 1px solid var(--line);
    background: var(--surface-alt);
    flex-wrap: wrap;
  }

  .footer-actions {
    display: flex;
    gap: var(--space-2);
    margin-left: auto;
  }
</style>
