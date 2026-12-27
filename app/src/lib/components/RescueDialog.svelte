<script lang="ts">
  import type { ProjectRecord, RescueResult } from '../types';
  import { api } from '../api';
  import { formatBytes } from '../format';
  import { focusTrap } from '../focusTrap';
  import Icon from './Icon.svelte';

  let {
    project,
    onClose,
  }: {
    project: ProjectRecord;
    onClose: () => void;
  } = $props();

  let dest = $state('');
  let busy = $state(false);
  let error = $state<string | null>(null);
  let result = $state<RescueResult | null>(null);

  async function chooseFolder() {
    const picked = await api.pickFolder('Choose destination for rescued artifacts');
    if (picked) dest = picked;
  }

  async function runRescue() {
    if (!dest.trim()) return;
    busy = true;
    error = null;
    try {
      result = await api.rescueArtifacts(project.id, dest.trim());
    } catch (err) {
      error = String(err);
    } finally {
      busy = false;
    }
  }
</script>

<div class="backdrop" role="presentation">
  <div
    class="dialog"
    role="dialog"
    aria-modal="true"
    aria-labelledby="rescue-title"
    tabindex="-1"
    {@attach focusTrap}
  >
    <div class="dialog-header">
      <div>
        <h2 id="rescue-title" class="page-title">Rescue artifacts</h2>
        <p class="page-sub">Copy built installers and executables out of <strong>{project.name}</strong> before cleaning.</p>
      </div>
      <button type="button" class="btn btn-ghost btn-sm btn-icon-only" onclick={onClose} aria-label="Close dialog">
        <Icon name="x" size={14} />
      </button>
    </div>

    <div class="body">
      <div class="artifact-list">
        {#each project.artifacts as art (art.path)}
          <div class="art-row">
            <div class="art-info">
              <div class="art-name mono">{art.name}</div>
              <div class="muted mono tiny art-path" title={art.path}>{art.path}</div>
            </div>
            <span class="num">{formatBytes(art.bytes)}</span>
          </div>
        {/each}
      </div>

      <div class="dest-row">
        <input
          type="text"
          class="input dest-input mono"
          placeholder="Destination folder path…"
          bind:value={dest}
        />
        <button type="button" class="btn" onclick={chooseFolder}>
          <Icon name="folder" size={14} />
          <span>Browse…</span>
        </button>
      </div>

      {#if error}
        <div class="msg msg-error" role="alert">{error}</div>
      {/if}

      {#if result}
        <div class="msg msg-ok" role="status">
          Copied {result.copied.length} file(s) ({formatBytes(result.totalBytes)}).
          {#if result.skipped.length > 0}
            Skipped {result.skipped.length}: {result.skipped.join('; ')}
          {/if}
        </div>
      {/if}
    </div>

    <div class="footer">
      <button type="button" class="btn" data-focus-initial onclick={onClose}>
        <Icon name={result ? 'check' : 'x'} size={14} />
        <span>{result ? 'Done' : 'Cancel'}</span>
      </button>
      {#if !result}
        <button type="button" class="btn btn-primary" disabled={busy || !dest.trim()} onclick={runRescue}>
          <Icon name="copy" size={14} />
          <span>{busy ? 'Copying…' : `Copy ${project.artifacts.length} files`}</span>
        </button>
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
    z-index: 120;
    padding: var(--space-5);
  }

  .dialog {
    width: min(580px, 100%);
    background: var(--surface-solid);
    border: 1px solid var(--glass-border);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-dialog);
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
    padding: var(--space-4) var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .artifact-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 220px;
    overflow-y: auto;
  }

  .art-row {
    display: flex;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--line-subtle);
    border-radius: var(--radius-sm);
    background: var(--surface-alt);
  }

  .art-info {
    min-width: 0;
  }

  .art-name {
    font-weight: 500;
  }

  .art-path {
    word-break: break-all;
  }

  .dest-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .dest-input {
    flex: 1;
    min-width: 0;
  }

  .msg {
    font-size: var(--text-sm);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
  }

  .msg-error {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .msg-ok {
    background: var(--accent-soft);
    color: var(--accent);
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
