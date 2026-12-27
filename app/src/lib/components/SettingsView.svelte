<script lang="ts">
  import type { AppSettings, DeleteMode, EditorEntry, Exclusion, ScanRoot } from '../types';
  import { api } from '../api';
  import Icon from './Icon.svelte';
  import Toggle from './Toggle.svelte';

  let {
    settings,
    roots,
    exclusions,
    editors = [],
    onAddRoot,
    onRemoveRoot,
    onToggleRoot,
    onScanRoot,
    onAddExclusion,
    onRemoveExclusion,
    onSaveEditors,
    onRedetectEditors,
    onChangeTheme,
    onChangeDeleteMode,
    onChangeCloseToTray,
    onChangeAutoWatch,
    onChangeStartWithWindows,
    onQuitApp,
  }: {
    settings: AppSettings;
    roots: ScanRoot[];
    exclusions: Exclusion[];
    editors?: EditorEntry[];
    onAddRoot: (path: string) => Promise<void>;
    onRemoveRoot: (id: number) => Promise<void>;
    onToggleRoot: (id: number, enabled: boolean) => Promise<void>;
    onScanRoot: (path: string) => Promise<void>;
    onAddExclusion: (pattern: string) => Promise<void>;
    onRemoveExclusion: (id: number) => Promise<void>;
    onSaveEditors?: (next: EditorEntry[]) => Promise<void>;
    onRedetectEditors?: () => Promise<void>;
    onChangeTheme: (theme: string) => Promise<void>;
    onChangeDeleteMode: (mode: DeleteMode) => Promise<void>;
    onChangeCloseToTray: (enabled: boolean) => Promise<void>;
    onChangeAutoWatch: (enabled: boolean) => Promise<void>;
    onChangeStartWithWindows: (enabled: boolean) => Promise<void>;
    onQuitApp: () => Promise<void>;
  } = $props();

  let newRoot = $state('');
  let newPattern = $state('');
  let customEdName = $state('');
  let customEdCmd = $state('');
  let customEdArgs = $state('');
  let error = $state<string | null>(null);

  async function toggleEditorHidden(id: string, show: boolean) {
    if (!onSaveEditors) return;
    const next = editors.map((e) => (e.id === id ? { ...e, hidden: !show } : e));
    await onSaveEditors(next);
  }

  async function removeCustomEditor(id: string) {
    if (!onSaveEditors) return;
    const next = editors.filter((e) => e.id !== id);
    await onSaveEditors(next);
  }

  async function addCustomEditor() {
    if (!onSaveEditors || !customEdName.trim() || !customEdCmd.trim()) return;
    error = null;
    try {
      const slug = customEdName
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-');
      const id = `custom-${slug}-${Date.now().toString(36)}`;
      const args = customEdArgs
        .trim()
        .split(/\s+/)
        .filter(Boolean);
      const entry: EditorEntry = {
        id,
        name: customEdName.trim(),
        command: customEdCmd.trim(),
        args,
        hidden: false,
        isCustom: true,
        available: true,
      };
      await onSaveEditors([...editors, entry]);
      customEdName = '';
      customEdCmd = '';
      customEdArgs = '';
    } catch (e) {
      error = String(e);
    }
  }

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
      <button type="button" class="btn btn-sm" onclick={pickRoot}>
        <Icon name="folderPlus" size={14} />
        <span>Browse…</span>
      </button>
    </div>

    <div class="add-row">
      <input
        type="text"
        class="input mono"
        placeholder="Add folder path…"
        bind:value={newRoot}
        onkeydown={(e) => e.key === 'Enter' && submitRoot()}
      />
      <button type="button" class="btn" disabled={!newRoot.trim()} onclick={submitRoot}>
        <Icon name="plus" size={14} />
        <span>Add</span>
      </button>
    </div>

    {#if roots.length === 0}
      <div class="muted empty-line">No scan roots configured.</div>
    {:else}
      <div class="item-list">
        {#each roots as root (root.id)}
          <div class="item-row">
            <div class="root-label">
              <Toggle
                checked={root.enabled}
                ariaLabel="Toggle scan root {root.path}"
                onchange={(next) => onToggleRoot(root.id, next)}
              />
              <span class="mono">{root.path}</span>
            </div>
            <div class="root-actions">
              <button
                type="button"
                class="btn btn-ghost btn-sm"
                title="Scan only this folder"
                onclick={() => onScanRoot(root.path)}
              >
                <Icon name="scan" size={13} />
                <span>Scan</span>
              </button>
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => onRemoveRoot(root.id)}>
                <Icon name="trash" size={13} />
                <span>Remove</span>
              </button>
            </div>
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
      <button type="button" class="btn" disabled={!newPattern.trim()} onclick={submitPattern}>
        <Icon name="plus" size={14} />
        <span>Add</span>
      </button>
    </div>

    {#if exclusions.length === 0}
      <div class="muted empty-line">No custom exclusions.</div>
    {:else}
      <div class="item-list">
        {#each exclusions as ex (ex.id)}
          <div class="item-row">
            <span class="mono">{ex.pattern}</span>
            <button type="button" class="btn btn-ghost btn-sm" onclick={() => onRemoveExclusion(ex.id)}>
              <Icon name="trash" size={13} />
              <span>Remove</span>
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
    <div class="section-head">
      <div>
        <h2>Editors (right-click menu)</h2>
        <p class="muted">Auto-detected editors and custom executables shown under "Open with editor" on project rows. Toggle off to hide from the menu.</p>
      </div>
      {#if onRedetectEditors}
        <button type="button" class="btn btn-sm" onclick={() => void onRedetectEditors()}>
          <Icon name="scan" size={13} />
          <span>Detect editors</span>
        </button>
      {/if}
    </div>

    {#if editors.length === 0}
      <div class="muted empty-line">No editors detected yet. Add one below.</div>
    {:else}
      <div class="item-list">
        {#each editors as ed (ed.id)}
          <div class="item-row">
            <div class="root-label">
              <Toggle
                checked={!ed.hidden}
                ariaLabel="Show {ed.name} in right-click menu"
                onchange={(show) => void toggleEditorHidden(ed.id, show)}
              />
              <div>
                <div style="font-weight: 500;">
                  {ed.name}
                  {#if !ed.available}<span class="muted small"> (not found)</span>{/if}
                  {#if ed.isCustom}<span class="muted small"> · custom</span>{/if}
                </div>
                <div class="mono muted" style="font-size: 11px;">{ed.command}</div>
              </div>
            </div>
            {#if ed.isCustom}
              <button type="button" class="btn btn-ghost btn-sm" onclick={() => void removeCustomEditor(ed.id)}>
                <Icon name="trash" size={13} />
                <span>Remove</span>
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {/if}

    <div class="editor-add-grid">
      <input
        type="text"
        class="input"
        placeholder="Name (e.g. Fleet)"
        bind:value={customEdName}
      />
      <input
        type="text"
        class="input mono"
        placeholder="Command or full path…"
        bind:value={customEdCmd}
      />
      <input
        type="text"
        class="input mono"
        placeholder="Args (optional)"
        bind:value={customEdArgs}
        onkeydown={(e) => e.key === 'Enter' && void addCustomEditor()}
      />
      <button
        type="button"
        class="btn"
        disabled={!customEdName.trim() || !customEdCmd.trim()}
        onclick={() => void addCustomEditor()}
      >
        <Icon name="plus" size={14} />
        <span>Add</span>
      </button>
    </div>
  </section>

  <section class="card section">
    <div class="section-head">
      <div>
        <h2>Auto-watch folders</h2>
        <p class="muted">
          Watch enabled scan roots for new or cleaned projects and refresh only the changed project automatically — no full rescan needed.
        </p>
      </div>
      <div class="toggle-label">
        <Toggle
          checked={settings.autoWatch}
          ariaLabel="Auto-watch folders"
          onchange={(next) => onChangeAutoWatch(next)}
        />
        <span>Watch changes</span>
      </div>
    </div>
  </section>

  <section class="card section">
    <div class="section-head">
      <div>
        <h2>Start with Windows</h2>
        <p class="muted">Launch OpenCargoManager automatically when you sign in so watching and scheduled rules keep running.</p>
      </div>
      <div class="toggle-label">
        <Toggle
          checked={settings.startWithWindows}
          ariaLabel="Start with Windows"
          onchange={(next) => onChangeStartWithWindows(next)}
        />
        <span>{settings.startWithWindows ? 'Enabled' : 'Disabled'}</span>
      </div>
    </div>
  </section>

  <section class="card section">
    <div class="section-head">
      <div>
        <h2>System tray</h2>
        <p class="muted">Keep OpenCargoManager running in the tray when closing the window. Use the tray menu to quit completely.</p>
      </div>
      <div class="toggle-label">
        <Toggle
          checked={settings.closeToTray}
          ariaLabel="Close to system tray"
          onchange={(next) => onChangeCloseToTray(next)}
        />
        <span>Close to tray</span>
      </div>
    </div>
    <div>
      <button type="button" class="btn btn-sm" onclick={onQuitApp}>
        <Icon name="power" size={14} />
        <span>Quit OpenCargoManager</span>
      </button>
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
    align-items: center;
    gap: 8px;
  }

  .editor-add-grid {
    display: grid;
    grid-template-columns: 140px 1fr 140px auto;
    gap: 8px;
    align-items: center;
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
    border-radius: var(--radius-sm);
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

  .root-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .toggle-label {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    cursor: pointer;
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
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
