<script lang="ts">
  import type { AppSettings, DeleteMode, Exclusion, ScanRoot } from '../types';
  import { api } from '../api';

  let {
    settings,
    roots,
    exclusions,
    onAddRoot,
    onRemoveRoot,
    onToggleRoot,
    onAddExclusion,
    onRemoveExclusion,
    onChangeTheme,
    onChangeDeleteMode,
  }: {
    settings: AppSettings;
    roots: ScanRoot[];
    exclusions: Exclusion[];
    onAddRoot: (path: string) => Promise<void>;
    onRemoveRoot: (id: number) => Promise<void>;
    onToggleRoot: (id: number, enabled: boolean) => Promise<void>;
    onAddExclusion: (pattern: string) => Promise<void>;
    onRemoveExclusion: (id: number) => Promise<void>;
    onChangeTheme: (theme: string) => Promise<void>;
    onChangeDeleteMode: (mode: DeleteMode) => Promise<void>;
  } = $props();

  let newRoot = $state('');
  let newPattern = $state('');
  let error = $state<string | null>(null);

  async function pickRoot() {
    error = null;
    try {
      const picked = await api.pickFolder('Add folder to scan');
      if (picked) await onAddRoot(picked);
    } catch (e) {
      error = String(e);
    }
  }

  async function submitRoot() {
    if (!newRoot.trim()) return;
    error = null;
    try {
      await onAddRoot(newRoot.trim());
      newRoot = '';
    } catch (e) {
      error = String(e);
    }
  }

  async function submitPattern() {
    if (!newPattern.trim()) return;
    error = null;
    try {
      await onAddExclusion(newPattern.trim());
      newPattern = '';
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="settings-view">
  <h1>Settings</h1>

  {#if error}
    <div class="error">{error}</div>
  {/if}

  <section class="card section">
    <div class="section-head">
      <div>
        <h2>Scan roots</h2>
        <p class="muted">Folders scanned for Cargo projects and orphaned target directories.</p>
      </div>
      <button type="button" class="btn btn-sm" onclick={pickRoot}>Browse…</button>
    </div>

    <div class="add-row">
      <input
        type="text"
        class="input mono"
        placeholder="Add folder path…"
        bind:value={newRoot}
        onkeydown={(e) => e.key === 'Enter' && submitRoot()}
      />
      <button type="button" class="btn btn-sm" disabled={!newRoot.trim()} onclick={submitRoot}>Add</button>
    </div>

    {#if roots.length === 0}
      <div class="muted empty-line">No scan roots configured.</div>
    {:else}
      <div class="item-list">
        {#each roots as root (root.id)}
          <div class="item-row">
            <label class="root-label">
              <input
                type="checkbox"
                class="checkbox"
                checked={root.enabled}
                onchange={(e) => onToggleRoot(root.id, (e.currentTarget as HTMLInputElement).checked)}
              />
              <span class="mono">{root.path}</span>
            </label>
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => onRemoveRoot(root.id)}>
              Remove
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="card section">
    <div class="section-head">
      <div>
        <h2>Exclusions</h2>
        <p class="muted">Glob patterns skipped during scanning (e.g. <code>**/archive/**</code> or <code>vendor</code>).</p>
      </div>
    </div>

    <div class="add-row">
      <input
        type="text"
        class="input mono"
        placeholder="Glob pattern…"
        bind:value={newPattern}
        onkeydown={(e) => e.key === 'Enter' && submitPattern()}
      />
      <button type="button" class="btn btn-sm" disabled={!newPattern.trim()} onclick={submitPattern}>Add</button>
    </div>

    {#if exclusions.length === 0}
      <div class="muted empty-line">No custom exclusions.</div>
    {:else}
      <div class="item-list">
        {#each exclusions as ex (ex.id)}
          <div class="item-row">
            <span class="mono">{ex.pattern}</span>
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => onRemoveExclusion(ex.id)}>
              Remove
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </section>

  <section class="card section">
    <div class="section-head">
      <div>
        <h2>Appearance</h2>
        <p class="muted">Match system theme or force light/dark.</p>
      </div>
      <select
        class="select"
        value={settings.theme}
        onchange={(e) => onChangeTheme((e.currentTarget as HTMLSelectElement).value)}
      >
        <option value="system">System</option>
        <option value="light">Light</option>
        <option value="dark">Dark</option>
      </select>
    </div>
  </section>

  <section class="card section">
    <div class="section-head">
      <div>
        <h2>Deletion method</h2>
        <p class="muted">
          Permanent deletion frees gigabytes immediately. Moving huge targets to the Recycle Bin frees no space until emptied.
        </p>
      </div>
      <select
        class="select"
        value={settings.deleteMode}
        onchange={(e) => onChangeDeleteMode((e.currentTarget as HTMLSelectElement).value as DeleteMode)}
      >
        <option value="permanent">Permanent delete (default)</option>
        <option value="recycleBin">Move to Recycle Bin</option>
      </select>
    </div>
  </section>

  <section class="card section">
    <h2>Detected environments</h2>
    <div class="env-grid">
      <div>
        <div class="muted small">CARGO_HOME</div>
        <div class="mono">{settings.cargoHome}</div>
      </div>
      <div>
        <div class="muted small">RUSTUP_HOME</div>
        <div class="mono">{settings.rustupHome}</div>
      </div>
    </div>
  </section>
</div>

<style>
  .settings-view {
    padding: 20px;
    overflow-y: auto;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 820px;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
  }

  .section {
    padding: 16px 20px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .section-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .section-head p {
    margin: 2px 0 0;
    font-size: 13px;
  }

  .section-head code {
    font-family: var(--font-mono);
    font-size: 12px;
    background: var(--surface-alt);
    padding: 0 4px;
    border-radius: 3px;
  }

  .add-row {
    display: flex;
    gap: 8px;
  }

  .add-row .input {
    flex: 1;
  }

  .item-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .item-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 6px 10px;
    border-radius: 4px;
    border: 1px solid var(--line-subtle);
    background: var(--surface-alt);
  }

  .root-label {
    display: flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    min-width: 0;
    word-break: break-all;
  }

  .empty-line {
    font-size: 13px;
  }

  .env-grid {
    display: flex;
    flex-direction: column;
    gap: 8px;
    word-break: break-all;
  }

  .small {
    font-size: 12px;
  }

  .error {
    font-size: 13px;
    color: var(--danger);
    background: var(--danger-soft);
    padding: 8px 12px;
    border-radius: 4px;
  }
</style>
