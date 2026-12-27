<script lang="ts">
  import type { ScanRoot } from '../types';
  import { api } from '../api';
  import Icon from './Icon.svelte';

  let {
    roots,
    onAddRoot,
    onRemoveRoot,
    onStartScan,
  }: {
    roots: ScanRoot[];
    onAddRoot: (path: string) => Promise<void>;
    onRemoveRoot: (id: number) => Promise<void>;
    onStartScan: () => Promise<void>;
  } = $props();

  let manualPath = $state('');
  let error = $state<string | null>(null);

  async function browse() {
    error = null;
    try {
      const picked = await api.pickFolder('Select a folder containing Rust projects');
      if (picked) await onAddRoot(picked);
    } catch (e) {
      error = String(e);
    }
  }

  async function addManual() {
    if (!manualPath.trim()) return;
    error = null;
    try {
      await onAddRoot(manualPath.trim());
      manualPath = '';
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="first-run">
  <div class="panel card">
    <div class="brand-row">
      <div class="strip-mark" aria-hidden="true">
        <span style="background: var(--seg-build); flex: 3;"></span>
        <span style="background: var(--seg-registry); flex: 2;"></span>
        <span style="background: var(--seg-git); flex: 1;"></span>
        <span style="background: var(--seg-toolchain); flex: 1;"></span>
      </div>
      <span class="muted">OpenCargoManager</span>
    </div>

    <h1>See what Rust is using on your disk.</h1>
    <p class="lead muted">
      Choose the folders where you keep Rust or Tauri projects. Scanning is strictly read-only —
      nothing is changed or deleted without a preview and your explicit confirmation.
    </p>

    <div class="principles">
      <div class="principle">
        <strong>Explain before deleting</strong>
        <span class="muted">Every item shows why it exists and what removing it costs.</span>
      </div>
      <div class="principle">
        <strong>Local only</strong>
        <span class="muted">No telemetry, no account, no network requests.</span>
      </div>
    </div>

    <div class="roots-box">
      <div class="roots-header">
        <span class="label">Folders to scan</span>
        <button type="button" class="btn btn-sm" onclick={browse}>
          <Icon name="folderPlus" size={14} />
          <span>Add folder…</span>
        </button>
      </div>

      <div class="manual-row">
        <input
          type="text"
          class="input mono"
          placeholder="Or paste a folder path (e.g. D:\Development)"
          bind:value={manualPath}
          onkeydown={(e) => e.key === 'Enter' && addManual()}
        />
        <button type="button" class="btn" disabled={!manualPath.trim()} onclick={addManual}>
          <Icon name="plus" size={14} />
          <span>Add</span>
        </button>
      </div>

      {#if error}
        <div class="error">{error}</div>
      {/if}

      {#if roots.length === 0}
        <div class="empty-roots muted">No folders added yet. Your global Cargo cache will also be inspected.</div>
      {:else}
        <ul class="root-list">
          {#each roots as root (root.id)}
            <li class="root-item">
              <span class="mono">{root.path}</span>
              <button
                type="button"
                class="btn btn-ghost btn-sm"
                onclick={() => onRemoveRoot(root.id)}
                aria-label="Remove {root.path}"
              >
                <Icon name="trash" size={13} />
                <span>Remove</span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>

    <div class="actions">
      <button type="button" class="btn btn-primary" onclick={onStartScan}>
        <Icon name="scan" size={14} />
        <span>{roots.length > 0 ? 'Scan folders' : 'Scan global cache only'}</span>
      </button>
    </div>
  </div>
</div>

<style>
  .first-run {
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    background: var(--bg);
    overflow-y: auto;
  }

  .panel {
    width: min(620px, 100%);
    padding: 32px;
    border-radius: var(--radius-lg);
    background: var(--glass-bg);
    backdrop-filter: blur(16px) saturate(145%);
    -webkit-backdrop-filter: blur(16px) saturate(145%);
    box-shadow: var(--shadow-dialog);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .brand-row {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    font-weight: 500;
  }

  .strip-mark {
    width: 28px;
    height: 12px;
    display: flex;
    border-radius: 3px;
    overflow: hidden;
    gap: 1px;
  }

  h1 {
    margin: 0;
    font-size: 24px;
    font-weight: 600;
    letter-spacing: -0.02em;
  }

  .lead {
    margin: 0;
    font-size: 14px;
    line-height: 1.5;
  }

  .principles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 12px;
  }

  .principle {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 10px 12px;
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
    border-radius: 4px;
    font-size: 13px;
  }

  .roots-box {
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-top: 1px solid var(--line-subtle);
    padding-top: 16px;
  }

  .roots-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .label {
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .manual-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .manual-row .input {
    flex: 1;
  }

  .empty-roots {
    font-size: 13px;
    padding: 12px;
    text-align: center;
    background: var(--surface-alt);
    border: 1px dashed var(--line);
    border-radius: 4px;
  }

  .root-list {
    list-style: none;
    padding: 0;
    margin: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .root-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 10px;
    border: 1px solid var(--line-subtle);
    border-radius: 4px;
    background: var(--surface-alt);
  }

  .error {
    font-size: 12px;
    color: var(--danger);
    background: var(--danger-soft);
    padding: 6px 10px;
    border-radius: 4px;
  }

  .actions {
    display: flex;
    justify-content: flex-end;
    padding-top: 4px;
  }
</style>
