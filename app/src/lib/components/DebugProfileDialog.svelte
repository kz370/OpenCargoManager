<script lang="ts">
  import { onMount } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import type {
    DebugProfileApplyResult,
    DebugProfilePreset,
    DebugProfilePreview,
  } from '../types';
  import { api } from '../api';
  import { focusTrap } from '../focusTrap';
  import { modalBackdropDuration, modalInParams, modalOutParams } from '../motion';
  import Icon from './Icon.svelte';

  let {
    projectId = null,
    title,
    onPreviewCleanup,
    onClose,
  }: {
    projectId?: number | null;
    title: string;
    onPreviewCleanup: (itemIds: number[]) => void;
    onClose: () => void;
  } = $props();

  let preset = $state<DebugProfilePreset>('balanced');
  let mode = $state<'apply' | 'restore'>('apply');
  let preview = $state<DebugProfilePreview | null>(null);
  let applied = $state<DebugProfileApplyResult | null>(null);
  let loading = $state(true);
  let busy = $state(false);
  let error = $state<string | null>(null);

  const diffLines = $derived(
    (preview?.diff ?? '')
      .split('\n')
      .filter((line, i, arr) => !(i === arr.length - 1 && line === ''))
  );

  async function loadPreview(nextMode: 'apply' | 'restore' = mode, nextPreset: DebugProfilePreset = preset) {
    loading = true;
    error = null;
    applied = null;
    mode = nextMode;
    preset = nextPreset;
    try {
      preview =
        nextMode === 'restore'
          ? await api.previewRestoreDebugProfile(projectId)
          : await api.previewDebugProfile(projectId, nextPreset);
    } catch (err) {
      error = String(err);
      preview = null;
    } finally {
      loading = false;
    }
  }

  async function confirmAction() {
    if (!preview) return;
    busy = true;
    error = null;
    try {
      applied =
        mode === 'restore'
          ? await api.restoreDebugProfile(projectId)
          : await api.applyDebugProfile(projectId, preset);
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }

  function diffClass(line: string): string {
    if (line.startsWith('+++') || line.startsWith('---')) return 'diff-hdr';
    if (line.startsWith('+')) return 'diff-add';
    if (line.startsWith('-')) return 'diff-del';
    return 'diff-ctx';
  }

  onMount(() => {
    void loadPreview('apply', 'balanced');
  });
</script>

<div class="backdrop" role="presentation" transition:fade={{ duration: modalBackdropDuration() }}>
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="dbg-title"
    tabindex="-1"
    in:scale={{ ...modalInParams(), easing: cubicOut }}
    out:scale={{ ...modalOutParams(), easing: cubicOut }}
    {@attach focusTrap}
  >
    <div class="dialog-header">
      <div>
        <h2 id="dbg-title" class="page-title">Reduce debug size</h2>
        <p class="page-sub">{title}</p>
      </div>
      <button type="button" class="btn btn-ghost btn-sm btn-icon-only" onclick={onClose} aria-label="Close dialog">
        <Icon name="x" size={14} />
      </button>
    </div>

    <div class="body">
      {#if !applied}
        <div class="mode-row">
          <div class="preset-group" role="tablist" aria-label="Profile preset">
            <button
              type="button"
              role="tab"
              aria-selected={mode === 'apply' && preset === 'balanced'}
              class={['preset-btn', mode === 'apply' && preset === 'balanced' && 'active']}
              onclick={() => void loadPreview('apply', 'balanced')}
            >
              <strong>Balanced</strong>
              <span class="muted tiny">Full workspace debug, deps = false</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={mode === 'apply' && preset === 'smallest'}
              class={['preset-btn', mode === 'apply' && preset === 'smallest' && 'active']}
              onclick={() => void loadPreview('apply', 'smallest')}
            >
              <strong>Smallest</strong>
              <span class="muted tiny">line-tables-only, deps = false</span>
            </button>
          </div>
          {#if preview?.hasBackup}
            <button
              type="button"
              class={['btn', 'btn-sm', mode === 'restore' && 'btn-restore-active']}
              onclick={() => void loadPreview('restore')}
            >
              <Icon name="refreshAll" size={13} />
              <span>Restore backup</span>
            </button>
          {/if}
        </div>
      {/if}

      {#if error}
        <div class="callout callout-danger" role="alert">{error}</div>
      {/if}

      {#if loading}
        <div class="skeleton sk-box"></div>
      {:else if applied}
        <div class="callout callout-ok" role="status">
          <strong>{applied.action === 'restore' ? 'Restored original values' : 'Profile updated'}</strong>
          <div class="mono tiny" style="margin-top: 4px; word-break: break-all;">{applied.filePath}</div>
        </div>
        <div class="callout callout-warn">
          Your next debug build will be a full rebuild. Old debug build files stay on disk until you clean them.
        </div>
      {:else if preview}
        <div class="file-row">
          <span class="muted tiny uppercase">Target file</span>
          <span class="mono tiny file-path" data-tooltip={preview.filePath}>{preview.filePath}</span>
          {#if preview.isGlobal}
            <span class="tag tag-accent">Overrides Cargo.toml</span>
          {/if}
        </div>

        <table class="keys-table">
          <thead>
            <tr>
              <th>Key</th>
              <th>Current</th>
              <th>{mode === 'restore' ? 'Restored' : 'After'}</th>
            </tr>
          </thead>
          <tbody>
            {#each preview.keys as kv (kv.key)}
              <tr class={[kv.changed && 'row-changed']}>
                <td class="mono tiny">{kv.key}</td>
                <td class="mono tiny muted">{kv.current ?? '(unset)'}</td>
                <td class="mono tiny val-next">{kv.next ?? '(removed)'}</td>
              </tr>
            {/each}
          </tbody>
        </table>

        {#if preview.warnings.length > 0}
          <div class="warn-stack">
            {#each preview.warnings as w, i (i + w)}
              <div class={['callout', preview.modifiedSinceApply.length > 0 && w.includes('edited since') ? 'callout-danger' : 'callout-warn']}>
                <Icon name="alert" size={13} />
                <span>{w}</span>
              </div>
            {/each}
          </div>
        {/if}

        <div class="diff-block">
          <span class="muted tiny uppercase">Exact diff</span>
          {#if diffLines.length === 0}
            <div class="diff-empty muted small">No changes — file already matches these values.</div>
          {:else}
            <pre class="diff-pre mono">{#each diffLines as line, i (i)}<div class={diffClass(line)}>{line}</div>{/each}</pre>
          {/if}
        </div>
      {/if}
    </div>

    <div class="footer">
      {#if applied}
        {#if applied.cleanupItemIds.length > 0}
          <button
            type="button"
            class="btn"
            onclick={() => {
              const ids = applied!.cleanupItemIds;
              onClose();
              onPreviewCleanup(ids);
            }}
          >
            <Icon name="trash" size={14} />
            <span>Preview debug cleanup…</span>
          </button>
        {/if}
        <button type="button" class="btn btn-primary" data-focus-initial onclick={onClose}>
          <Icon name="check" size={14} />
          <span>Done</span>
        </button>
      {:else}
        <div class="btn-group">
          <span class="tt-wrap" data-tooltip={busy ? 'Writing changes to disk…' : undefined}>
            <button type="button" class="btn" data-focus-initial disabled={busy} onclick={onClose}>
              <Icon name="x" size={14} />
              <span>Cancel</span>
            </button>
          </span>
          <span
            class="tt-wrap"
            data-tooltip={loading
              ? 'Loading preview…'
              : busy
                ? 'Writing changes to disk…'
                : !preview
                  ? 'No preview available yet.'
                  : !preview.hasChanges
                    ? 'Already matches this preset — no changes to apply.'
                    : undefined}
          >
            <button
              type="button"
              class="btn btn-primary"
              disabled={loading || busy || !preview || !preview.hasChanges}
              onclick={() => void confirmAction()}
            >
              <Icon name="check" size={14} />
              <span>
                {#if busy}
                  Writing…
                {:else if mode === 'restore'}
                  Confirm restore
                {:else}
                  Apply {preset === 'balanced' ? 'Balanced' : 'Smallest'}
                {/if}
              </span>
            </button>
          </span>
        </div>
      {/if}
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
    z-index: 130;
    padding: var(--space-5);
  }

  .dialog {
    width: min(720px, 100%);
    max-height: 88vh;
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

  .body {
    flex: 1;
    overflow-y: auto;
    padding: var(--space-4) var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .mode-row {
    display: flex;
    align-items: stretch;
    justify-content: space-between;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .preset-group {
    display: flex;
    gap: var(--space-2);
    flex: 1;
    min-width: 240px;
  }

  .preset-btn {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--surface-alt);
    cursor: pointer;
    text-align: left;
    font-size: var(--text-base);
    transition: border-color 120ms ease, background-color 120ms ease;
  }

  .preset-btn.active {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .btn-restore-active {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
  }

  .file-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
  }

  .file-path {
    word-break: break-all;
    flex: 1;
    min-width: 180px;
  }

  .uppercase {
    text-transform: uppercase;
    letter-spacing: 0.04em;
    font-weight: 600;
  }

  .keys-table {
    width: 100%;
    border-collapse: collapse;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .keys-table th,
  .keys-table td {
    text-align: left;
    padding: 7px 10px;
    border-bottom: 1px solid var(--line-subtle);
  }

  .keys-table th {
    font-size: var(--text-xs);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
    background: var(--surface-alt);
  }

  .keys-table tr:last-child td {
    border-bottom: 0;
  }

  .row-changed {
    background: var(--accent-soft);
  }

  .val-next {
    font-weight: 600;
  }

  .warn-stack {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .callout {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
    border: 1px solid transparent;
  }

  .callout-warn {
    background: var(--warn-soft);
    color: var(--warn);
    border-color: color-mix(in srgb, var(--warn) 26%, transparent);
  }

  .callout-danger {
    background: var(--danger-soft);
    color: var(--danger);
    border-color: color-mix(in srgb, var(--danger) 28%, transparent);
  }

  .callout-ok {
    flex-direction: column;
    background: var(--accent-soft);
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 28%, transparent);
  }

  .diff-block {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .diff-empty {
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
  }

  .diff-pre {
    margin: 0;
    padding: var(--space-2) 0;
    border-radius: var(--radius-sm);
    background: var(--surface-alt);
    border: 1px solid var(--line);
    font-size: var(--text-xs);
    line-height: 1.5;
    overflow-x: auto;
    max-height: 220px;
  }

  .diff-pre > div {
    padding: 0 var(--space-3);
    white-space: pre;
  }

  .diff-hdr {
    color: var(--muted);
    font-weight: 600;
  }

  .diff-add {
    background: var(--accent-soft);
    color: var(--accent);
  }

  .diff-del {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .diff-ctx {
    color: var(--muted);
  }

  .sk-box {
    height: 180px;
  }

  .footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-5);
    border-top: 1px solid var(--line);
    background: var(--surface-alt);
  }
</style>
