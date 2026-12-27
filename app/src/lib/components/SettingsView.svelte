<script lang="ts">
  import { onMount } from 'svelte';
  import type {
    AppInfo,
    AppSettings,
    DeleteMode,
    EditorEntry,
    Exclusion,
    ScanRoot,
    UpdateCheckResult,
  } from '../types';
  import { api } from '../api';
  import { formatBytes } from '../format';
  import Icon from './Icon.svelte';
  import Toggle from './Toggle.svelte';
  import Select from './Select.svelte';

  let {
    settings,
    roots,
    exclusions,
    editors = [],
    rescueVersion = 0,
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
    onChangeStartMinimized,
    onSaveDataDir,
    onSaveRescueSettings,
    onOpenGlobalDebugProfile,
    onOpenFolder,
    onQuitApp,
  }: {
    settings: AppSettings;
    roots: ScanRoot[];
    exclusions: Exclusion[];
    editors?: EditorEntry[];
    rescueVersion?: number;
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
    onChangeStartMinimized: (enabled: boolean) => Promise<void>;
    onSaveDataDir: (path: string) => Promise<void>;
    onSaveRescueSettings: (mode: 'base' | 'inProject', baseDir: string) => Promise<void>;
    onOpenGlobalDebugProfile?: () => void;
    onOpenFolder: (path: string) => Promise<void>;
    onQuitApp: () => Promise<void>;
  } = $props();

  let dataDirInput = $state('');
  let rescueBaseInput = $state('');
  let rescueFolderPath = $state('');
  let rescueFolderBytes = $state(0);
  let appInfo = $state<AppInfo | null>(null);
  let updateChecking = $state(false);
  let updateInstalling = $state(false);
  let updateNotice = $state<string | null>(null);
  let updateResult = $state<UpdateCheckResult | null>(null);
  let updateError = $state<string | null>(null);

  type SettingsTab = 'general' | 'folders' | 'editors' | 'about';
  const validSettingsTabs: SettingsTab[] = ['general', 'folders', 'editors', 'about'];
  function loadSavedSettingsTab(): SettingsTab {
    try {
      const saved = localStorage.getItem('ocm-settings-tab') as SettingsTab | null;
      if (saved && validSettingsTabs.includes(saved)) return saved;
    } catch {
      // Ignore storage errors
    }
    return 'general';
  }
  let activeTab = $state<SettingsTab>(loadSavedSettingsTab());
  $effect(() => {
    try {
      localStorage.setItem('ocm-settings-tab', activeTab);
    } catch {
      // Ignore storage errors
    }
  });

  async function runUpdateCheck() {
    updateChecking = true;
    updateError = null;
    updateNotice = null;
    try {
      updateResult = await api.checkForUpdates();
    } catch (e) {
      updateError = String(e);
    } finally {
      updateChecking = false;
    }
  }

  async function installUpdate() {
    if (!updateResult?.installerUrl || !updateResult?.sumsUrl) return;
    updateInstalling = true;
    updateError = null;
    updateNotice = null;
    try {
      await api.downloadAndInstallUpdate(
        updateResult.latestVersion,
        updateResult.installerUrl,
        updateResult.sumsUrl
      );
      updateNotice = `Verified SHA-256 and launched OpenCargoManager ${updateResult.latestVersion} installer.`;
    } catch (e) {
      updateError = String(e);
    } finally {
      updateInstalling = false;
    }
  }

  async function openUrl(url: string) {
    try {
      await api.openExternalUrl(url);
    } catch (e) {
      error = String(e);
    }
  }

  $effect(() => {
    dataDirInput = settings.dataDir;
    rescueBaseInput = settings.rescueBaseDir;
  });

  async function refreshRescueInfo() {
    try {
      const [path, bytes] = await api.getRescueFolderInfo();
      rescueFolderPath = path;
      rescueFolderBytes = bytes;
    } catch {
      // Ignore outside Tauri
    }
  }

  onMount(() => {
    void refreshRescueInfo();
    void api
      .getAppInfo()
      .then((info) => {
        appInfo = info;
      })
      .catch(() => {});
  });

  // Re-measure rescue folder only when rescueVersion changes (after rescue or folder edit).
  let seenRescueVersion = 0;
  $effect(() => {
    if (rescueVersion !== seenRescueVersion) {
      seenRescueVersion = rescueVersion;
      void refreshRescueInfo();
    }
  });

  async function pickDataDir() {
    const picked = await api.pickFolder('Select OpenCargoManager data folder');
    if (!picked) return;
    dataDirInput = picked;
    await onSaveDataDir(picked);
    await refreshRescueInfo();
  }

  async function saveDataDir() {
    await onSaveDataDir(dataDirInput.trim());
    await refreshRescueInfo();
  }

  async function pickRescueBase() {
    const picked = await api.pickFolder('Select base folder for rescued artifacts');
    if (!picked) return;
    rescueBaseInput = picked;
    await onSaveRescueSettings(settings.rescueMode, picked);
    await refreshRescueInfo();
  }

  async function saveRescueBase() {
    await onSaveRescueSettings(settings.rescueMode, rescueBaseInput.trim());
    await refreshRescueInfo();
  }

  async function changeRescueMode(mode: 'base' | 'inProject') {
    await onSaveRescueSettings(mode, rescueBaseInput.trim());
    await refreshRescueInfo();
  }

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

<div class="page-shell">
  <div class="page-header-fixed settings-header-fixed">
    <div class="page-stack page-narrow settings-header-stack">
      <div class="page-header card">
        <div class="page-header-main">
          <h1 class="page-title">Settings</h1>
          <p class="page-sub">Configure appearance, folders, editors, updates, and background behavior.</p>
        </div>
      </div>

      <div class="tabs-bar" role="tablist" aria-label="Settings sections">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'general'}
          class={['tab-btn', activeTab === 'general' && 'active']}
          onclick={() => (activeTab = 'general')}
        >
          <Icon name="settings" size={13} />
          <span>General</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'folders'}
          class={['tab-btn', activeTab === 'folders' && 'active']}
          onclick={() => (activeTab = 'folders')}
        >
          <Icon name="folder" size={13} />
          <span>Folders</span>
          {#if roots.length > 0}
            <span class="tab-count num">{roots.length}</span>
          {/if}
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'editors'}
          class={['tab-btn', activeTab === 'editors' && 'active']}
          onclick={() => (activeTab = 'editors')}
        >
          <Icon name="code" size={13} />
          <span>Editors &amp; Debug</span>
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'about'}
          class={['tab-btn', activeTab === 'about' && 'active']}
          onclick={() => (activeTab = 'about')}
        >
          <Icon name="refreshAll" size={13} />
          <span>Updates &amp; About</span>
          {#if updateResult?.status === 'updateAvailable'}
            <span class="tab-count tab-count-warn">1</span>
          {/if}
        </button>
      </div>
    </div>
  </div>

  <div class="page-body">
    <div class="page-stack page-narrow">

    {#if error}
      <div class="error" role="alert">{error}</div>
    {/if}

  <div class="sheet">
  {#if activeTab === 'general'}
  <section class="section">
    <div class="section-head">
      <div>
        <h2>Appearance</h2>
        <p class="muted">Choose Light, Dark, or follow your System theme automatically.</p>
      </div>
      <div class="theme-seg" role="radiogroup" aria-label="Color theme">
        <button
          type="button"
          role="radio"
          aria-checked={settings.theme === 'light'}
          class={['theme-opt', settings.theme === 'light' && 'active']}
          onclick={() => void onChangeTheme('light')}
        >
          <Icon name="sun" size={14} />
          <span>Light</span>
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={settings.theme === 'dark'}
          class={['theme-opt', settings.theme === 'dark' && 'active']}
          onclick={() => void onChangeTheme('dark')}
        >
          <Icon name="moon" size={14} />
          <span>Dark</span>
        </button>
        <button
          type="button"
          role="radio"
          aria-checked={settings.theme === 'system'}
          class={['theme-opt', settings.theme === 'system' && 'active']}
          onclick={() => void onChangeTheme('system')}
        >
          <Icon name="monitor" size={14} />
          <span>System</span>
        </button>
      </div>
    </div>
  </section>

  <section class="section">
    <div class="section-head">
      <div>
        <h2>Deletion method</h2>
        <p class="muted">
          Permanent deletion frees gigabytes immediately. Moving huge targets to the Recycle Bin frees no space until emptied.
        </p>
      </div>
      <Select
        value={settings.deleteMode}
        ariaLabel="Deletion method"
        options={[
          { value: 'permanent', label: 'Permanent delete (default)' },
          { value: 'recycleBin', label: 'Move to Recycle Bin' },
        ]}
        onchange={(v) => onChangeDeleteMode(v as DeleteMode)}
      />
    </div>
  </section>

  <section class="section">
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

  <section class="section">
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
    <div class="section-head" style="padding-top: var(--space-3); border-top: 1px solid var(--line-subtle);">
      <div>
        <h3 style="margin: 0; font-size: var(--text-base); font-weight: 600;">Start minimized</h3>
        <p class="muted">Start hidden to the system tray (or minimized if close to tray is off). Passes <code>--minimized</code> when launching with Windows.</p>
      </div>
      <div class="toggle-label">
        <Toggle
          checked={settings.startMinimized}
          ariaLabel="Start minimized"
          onchange={(next) => onChangeStartMinimized(next)}
        />
        <span>{settings.startMinimized ? 'Enabled' : 'Disabled'}</span>
      </div>
    </div>
  </section>

  <section class="section">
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
  {/if}

  {#if activeTab === 'folders'}
  <section class="section">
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
      <span class="tt-wrap" data-tooltip={!newRoot.trim() ? 'Enter a folder path first.' : undefined}>
        <button type="button" class="btn" disabled={!newRoot.trim()} onclick={submitRoot}>
          <Icon name="plus" size={14} />
          <span>Add</span>
        </button>
      </span>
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
            <div class="root-actions btn-group">
              <button
                type="button"
                class="btn btn-ghost btn-sm"
                data-tooltip="Scan only this folder"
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

  <section class="section">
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
      <span class="tt-wrap" data-tooltip={!newPattern.trim() ? 'Enter a glob pattern first.' : undefined}>
        <button type="button" class="btn" disabled={!newPattern.trim()} onclick={submitPattern}>
          <Icon name="plus" size={14} />
          <span>Add</span>
        </button>
      </span>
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

  <section class="section">
    <div class="section-head">
      <div>
        <h2>Data &amp; rescue folders</h2>
        <p class="muted">Default data folder is <code>&lt;user home&gt;\OpenCargoManager</code>. Rescued artifacts are never auto-cleaned.</p>
      </div>
      {#if rescueFolderPath}
        <div class="root-actions">
          <span class="tag tag-accent num">{formatBytes(rescueFolderBytes)} rescued</span>
          <button type="button" class="btn btn-sm" onclick={() => void onOpenFolder(rescueFolderPath)}>
            <Icon name="folder" size={13} />
            <span>Open folder</span>
          </button>
        </div>
      {/if}
    </div>

    <div class="add-row">
      <input
        type="text"
        class="input mono"
        placeholder="Data folder (blank = <user home>\OpenCargoManager)"
        bind:value={dataDirInput}
        aria-label="OpenCargoManager data folder"
        onkeydown={(e) => e.key === 'Enter' && void saveDataDir()}
      />
      <button type="button" class="btn btn-sm" onclick={() => void pickDataDir()}>
        <Icon name="folder" size={13} />
        <span>Browse…</span>
      </button>
      <button type="button" class="btn btn-sm" onclick={() => void saveDataDir()}>
        <Icon name="check" size={13} />
        <span>Save</span>
      </button>
    </div>

    <div class="section-head" style="padding-top: var(--space-3); border-top: 1px solid var(--line-subtle);">
      <div>
        <h3 style="margin: 0; font-size: var(--text-base); font-weight: 600;">Default rescue destination</h3>
        <p class="muted">Orphaned target folders always use the base folder.</p>
      </div>
      <Select
        value={settings.rescueMode}
        ariaLabel="Default rescue destination mode"
        options={[
          { value: 'base', label: 'Base folder (<base>\\<project>\\<date>\\)' },
          { value: 'inProject', label: 'Inside project (<project>\\rescue-artifacts)' },
        ]}
        onchange={(v) => void changeRescueMode(v as 'base' | 'inProject')}
      />
    </div>

    {#if settings.rescueMode === 'inProject'}
      <div class="callout-hint">
        OpenCargoManager will not edit your <code>.gitignore</code>. Add <code>rescue-artifacts/</code> to <code>.gitignore</code> if you do not want rescued binaries committed.
      </div>
    {/if}

    <div class="add-row">
      <input
        type="text"
        class="input mono"
        placeholder="Custom rescue base folder (blank = <data folder>\Rescued)"
        bind:value={rescueBaseInput}
        aria-label="Custom rescue base folder"
        onkeydown={(e) => e.key === 'Enter' && void saveRescueBase()}
      />
      <button type="button" class="btn btn-sm" onclick={() => void pickRescueBase()}>
        <Icon name="folder" size={13} />
        <span>Browse…</span>
      </button>
      <button type="button" class="btn btn-sm" onclick={() => void saveRescueBase()}>
        <Icon name="check" size={13} />
        <span>Save</span>
      </button>
    </div>
    {#if rescueFolderPath}
      <div class="muted small mono">Active rescue base: {rescueFolderPath}</div>
    {/if}
  </section>

  <section class="section">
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
  {/if}

  {#if activeTab === 'editors'}
  <section class="section">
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
      <span
        class="tt-wrap"
        data-tooltip={!customEdName.trim() || !customEdCmd.trim()
          ? 'Enter both an editor name and command or path first.'
          : undefined}
      >
        <button
          type="button"
          class="btn"
          disabled={!customEdName.trim() || !customEdCmd.trim()}
          onclick={() => void addCustomEditor()}
        >
          <Icon name="plus" size={14} />
          <span>Add</span>
        </button>
      </span>
    </div>
  </section>

  <section class="section">
    <div class="section-head">
      <div>
        <h2>Reduce debug size (all projects)</h2>
        <p class="muted">
          Applies <code>profile.dev</code> debug presets to <code>CARGO_HOME/config.toml</code> with exact diff preview and restore. Settings in <code>config.toml</code> override <code>Cargo.toml</code>.
        </p>
      </div>
      {#if onOpenGlobalDebugProfile}
        <button type="button" class="btn btn-sm" onclick={onOpenGlobalDebugProfile}>
          <Icon name="tools" size={13} />
          <span>Configure…</span>
        </button>
      {/if}
    </div>
  </section>
  {/if}

  {#if activeTab === 'about'}
  <section class="section">
    <div class="section-head">
      <div>
        <h2>Updates</h2>
        <p class="muted">
          Checks the latest GitHub Release manually. Downloads verify SHA-256 against <code>SHA256SUMS.txt</code> before running the installer.
        </p>
      </div>
      <div class="btn-group">
        <span class="tt-wrap" data-tooltip={updateChecking ? 'Checking GitHub Releases…' : undefined}>
          <button
            type="button"
            class="btn btn-sm"
            disabled={updateChecking || updateInstalling}
            onclick={() => void runUpdateCheck()}
          >
            <Icon name="refreshAll" size={13} />
            <span>{updateChecking ? 'Checking…' : 'Check for updates'}</span>
          </button>
        </span>
        {#if updateResult?.status === 'updateAvailable' && updateResult.installerUrl && updateResult.sumsUrl}
          <span class="tt-wrap" data-tooltip={updateInstalling ? 'Downloading & verifying SHA-256…' : 'Download, verify SHA-256, and launch installer'}>
            <button
              type="button"
              class="btn btn-primary btn-sm"
              disabled={updateInstalling}
              onclick={() => void installUpdate()}
            >
              <Icon name="check" size={13} />
              <span>{updateInstalling ? 'Installing…' : `Install v${updateResult.latestVersion}`}</span>
            </button>
          </span>
        {/if}
        {#if updateResult?.status === 'updateAvailable'}
          <button
            type="button"
            class="btn btn-sm"
            onclick={() => void openUrl(updateResult!.releaseUrl)}
          >
            <Icon name="globe" size={13} />
            <span>Release page</span>
          </button>
        {/if}
      </div>
    </div>

    <div class="grouped-panel">
      <div class="grouped-row">
        <span class="grouped-key">Installed</span>
        <div class="grouped-vals">
          <span class="grouped-val">v{appInfo?.version ?? '0.1.0'}</span>
        </div>
      </div>
      <div class="grouped-row">
        <span class="grouped-key">Status</span>
        <div class="grouped-vals">
          {#if updateError}
            <span class="update-err">{updateError}</span>
          {:else if updateNotice}
            <span class="tag tag-tauri">{updateNotice}</span>
          {:else if updateResult}
            {#if updateResult.status === 'updateAvailable'}
              <span class="tag tag-orphan">Update available: v{updateResult.latestVersion}</span>
            {:else if updateResult.status === 'developmentVersion'}
              <span class="tag tag-ws">Development version (latest release: v{updateResult.latestVersion})</span>
            {:else if updateResult.status === 'noRelease'}
              <span class="tag tag-ws">No published release yet (running v{updateResult.currentVersion})</span>
            {:else}
              <span class="tag tag-tauri">Up to date (v{updateResult.latestVersion})</span>
            {/if}
          {:else}
            <span class="muted">Not checked yet. Click "Check for updates".</span>
          {/if}
        </div>
      </div>
    </div>
  </section>

  <section class="section">
    <div class="section-head">
      <div>
        <h2>About</h2>
        <p class="muted">
          A local-only desktop app and CLI that inspects, protects, and cleans Rust build output safely.
        </p>
      </div>
      <span class="tag tag-tauri">v{appInfo?.version ?? '0.1.0'}</span>
    </div>

    <div class="grouped-panel">
      <div class="grouped-row">
        <span class="grouped-key">License</span>
        <div class="grouped-vals">
          <span class="grouped-val">{appInfo?.license ?? 'MIT'}</span>
          <span class="grouped-sep" aria-hidden="true">·</span>
          <span class="muted">Local only · Zero telemetry · No account</span>
        </div>
      </div>
      <div class="grouped-row">
        <span class="grouped-key">Executables</span>
        <div class="grouped-vals">
          <span class="grouped-val">ocm.exe</span>
          <span class="grouped-sep" aria-hidden="true">·</span>
          <span class="grouped-val">ocmc.exe</span>
          <span class="grouped-sep" aria-hidden="true">·</span>
          <span class="muted">Built-in loopback MCP server</span>
        </div>
      </div>
    </div>

    <div class="about-actions">
      <div class="btn-group">
        <button
          type="button"
          class="btn btn-sm"
          onclick={() => void openUrl(appInfo?.repoUrl ?? 'https://github.com/kz370/OpenCargoManager')}
        >
          <Icon name="code" size={13} />
          <span>GitHub</span>
        </button>
        <button
          type="button"
          class="btn btn-sm"
          onclick={() => void openUrl(appInfo?.websiteUrl ?? 'https://kz370.github.io/OpenCargoManager/')}
        >
          <Icon name="globe" size={13} />
          <span>Website</span>
        </button>
        <button
          type="button"
          class="btn btn-sm"
          onclick={() => void openUrl(appInfo?.releasesUrl ?? 'https://github.com/kz370/OpenCargoManager/releases')}
        >
          <Icon name="archive" size={13} />
          <span>Releases</span>
        </button>
      </div>
    </div>
  </section>
  {/if}
  </div>
    </div>
  </div>
</div>

<style>
  h2 {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }

  .section {
    padding: var(--space-4) var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .section-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  .section-head > div:first-child {
    flex: 1;
    min-width: 220px;
  }

  .section-head p {
    margin: 2px 0 0;
    font-size: var(--text-base);
  }

  .section-head code {
    font-family: var(--font-mono);
    font-size: var(--text-sm);
    background: var(--surface-alt);
    padding: 0 var(--space-1);
    border-radius: var(--radius-xs);
  }

  .add-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .editor-add-grid {
    display: grid;
    grid-template-columns: 140px 1fr 140px auto;
    gap: var(--space-2);
    align-items: center;
  }

  @media (max-width: 780px) {
    .editor-add-grid {
      grid-template-columns: 1fr 1fr;
    }
  }

  .add-row .input {
    flex: 1;
    min-width: 0;
  }

  .item-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .item-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line-subtle);
    background: var(--surface-alt);
  }

  .root-label {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    cursor: pointer;
    min-width: 0;
    word-break: break-all;
  }

  .root-actions {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    flex-shrink: 0;
  }

  .toggle-label {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    cursor: pointer;
    font-size: var(--text-base);
    font-weight: 500;
    white-space: nowrap;
  }

  .empty-line {
    font-size: var(--text-base);
  }

  .env-grid {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    word-break: break-all;
  }

  .error {
    font-size: var(--text-base);
    color: var(--danger);
    background: var(--danger-soft);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
  }

  .callout-hint {
    font-size: var(--text-sm);
    color: var(--warn);
    background: var(--warn-soft);
    border: 1px solid color-mix(in srgb, var(--warn) 28%, transparent);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
  }

  .theme-seg {
    display: inline-flex;
    align-items: center;
    padding: 3px;
    gap: 2px;
    border-radius: var(--radius-sm);
    background: var(--surface-alt);
    border: 1px solid var(--line);
    flex-shrink: 0;
  }

  .theme-opt {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: calc(var(--control-h) - 6px);
    padding: 0 12px;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--muted);
    font-size: var(--text-sm);
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
  }

  .theme-opt:hover {
    color: var(--text);
  }

  .theme-opt.active {
    background: var(--surface-solid);
    color: var(--accent);
    font-weight: 600;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
  }

  :global([data-theme='dark']) .theme-opt.active {
    background: var(--accent-soft);
  }

  .about-actions {
    display: flex;
    align-items: center;
  }

  .update-err {
    color: var(--danger);
    font-size: var(--text-xs);
  }

  .settings-header-fixed {
    padding-bottom: 0;
  }

  .settings-header-stack {
    gap: var(--space-3);
  }

  .tabs-bar {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    padding: 0 var(--space-1);
    overflow-x: auto;
  }

  .tab-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--control-h-sm);
    padding: 0 var(--space-3);
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
  }

  .tab-btn:hover {
    color: var(--text);
  }

  .tab-btn.active {
    color: var(--accent);
    border-bottom-color: var(--accent);
    font-weight: 600;
  }

  .tab-count {
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
    padding: 0 6px;
    border-radius: var(--radius-pill);
    min-width: 20px;
    text-align: center;
  }

  .tab-btn.active .tab-count {
    color: var(--accent);
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 22%, transparent);
  }

  .tab-count-warn {
    color: var(--warn);
    background: var(--warn-soft);
    border-color: color-mix(in srgb, var(--warn) 28%, transparent);
  }
</style>
