<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import type { McpStatus, ToolchainInfo } from '../types';
  import { api } from '../api';
  import { formatBytes } from '../format';
  import Icon from './Icon.svelte';
  import Toggle from './Toggle.svelte';

  let {
    toolchains,
    rustupHome,
  }: {
    toolchains: ToolchainInfo[];
    rustupHome: string;
  } = $props();

  const totalBytes = $derived(toolchains.reduce((acc, t) => acc + (t.bytes ?? 0), 0));

  type ToolsTab = 'mcp' | 'cli' | 'toolchains';
  const validToolsTabs: ToolsTab[] = ['mcp', 'cli', 'toolchains'];
  function loadSavedToolsTab(): ToolsTab {
    try {
      const saved = localStorage.getItem('ocm-tools-tab') as ToolsTab | null;
      if (saved && validToolsTabs.includes(saved)) return saved;
    } catch {
      // Ignore storage errors
    }
    return 'cli';
  }
  let activeTab = $state<ToolsTab>(loadSavedToolsTab());
  $effect(() => {
    try {
      localStorage.setItem('ocm-tools-tab', activeTab);
    } catch {
      // Ignore storage errors
    }
  });

  let mcp = $state<McpStatus | null>(null);
  let mcpPortInput = $state('3847');
  let mcpBusy = $state(false);
  let mcpError = $state<string | null>(null);
  let revealToken = $state(false);

  const mcpToolGroups = [
    { label: 'Inspect', tools: ['list_projects', 'list_cache_items', 'get_disk_breakdown', 'list_toolchains', 'list_history'] },
    { label: 'Scan & rules', tools: ['scan_projects', 'evaluate_rules'] },
    { label: 'Cleanup', tools: ['preview_clean', 'clean_items'] },
  ];

  const displaySnippet = $derived.by(() => {
    if (!mcp) return '';
    const tok = revealToken ? mcp.token : '••••••••••••';
    return JSON.stringify(
      {
        mcpServers: {
          'open-cargo-manager': {
            url: mcp.url,
            headers: {
              Authorization: `Bearer ${tok}`,
            },
          },
        },
      },
      null,
      2
    );
  });

  const realSnippet = $derived.by(() => {
    if (!mcp) return '';
    return JSON.stringify(
      {
        mcpServers: {
          'open-cargo-manager': {
            url: mcp.url,
            headers: {
              Authorization: `Bearer ${mcp.token}`,
            },
          },
        },
      },
      null,
      2
    );
  });

  async function loadMcp() {
    try {
      const status = await api.getMcpStatus();
      mcp = status;
      mcpPortInput = String(status.port);
      mcpError = status.error;
    } catch (err) {
      mcpError = String(err);
    }
  }

  async function saveMcp(enabled: boolean) {
    const parsed = parseInt(mcpPortInput, 10);
    if (!Number.isFinite(parsed) || parsed < 1024 || parsed > 65535) {
      mcpError = 'Port must be between 1024 and 65535.';
      return;
    }
    mcpBusy = true;
    mcpError = null;
    try {
      const status = await api.setMcpConfig(enabled, parsed);
      mcp = status;
      mcpPortInput = String(status.port);
      mcpError = status.error;
    } catch (err) {
      mcpError = String(err);
    } finally {
      mcpBusy = false;
    }
  }

  async function regenToken() {
    mcpBusy = true;
    mcpError = null;
    try {
      const status = await api.regenerateMcpToken();
      mcp = status;
      mcpError = status.error;
    } catch (err) {
      mcpError = String(err);
    } finally {
      mcpBusy = false;
    }
  }

  type CliCmd = { id: string; cmd: string; desc: string };
  const cliCommands: CliCmd[] = [
    { id: 'scan', cmd: 'ocmc scan D:\\Development', desc: 'Scan a folder for Rust projects and caches (incremental).' },
    { id: 'scan-full', cmd: 'ocmc scan --full', desc: 'Re-measure every saved folder, ignoring timestamps.' },
    { id: 'list', cmd: 'ocmc list', desc: 'Show projects, sizes, safety ratings, and item IDs.' },
    { id: 'cache', cmd: 'ocmc cache', desc: 'Inspect global CARGO_HOME cache and protected entries.' },
    { id: 'toolchains', cmd: 'ocmc toolchains', desc: 'List installed rustup toolchains, sizes, and targets.' },
    { id: 'clean-preview', cmd: 'ocmc clean 101 102', desc: 'Dry-run preview for deleting those item IDs.' },
    { id: 'clean-yes', cmd: 'ocmc clean 101 102 --yes', desc: 'Delete previewed item IDs with safety checks.' },
    { id: 'rescue', cmd: 'ocmc rescue 1 D:\\Releases', desc: 'Copy installers/executables out before cleaning.' },
    { id: 'auto-dry', cmd: 'ocmc auto --dry-run', desc: 'Preview auto-clean rules and size limits.' },
    { id: 'auto', cmd: 'ocmc auto', desc: 'Run auto-clean rules headless (Task Scheduler / cron).' },
    { id: 'history', cmd: 'ocmc history', desc: 'Show past manual and automatic cleanup runs.' },
    { id: 'mcp', cmd: 'ocmc mcp', desc: 'Run the local Bearer-token MCP server headless.' },
  ];

  let copiedId = $state<string | null>(null);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  async function copyText(id: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copiedId = id;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        copiedId = null;
        copyTimer = null;
      }, 1500);
    } catch {
      // Ignore clipboard errors
    }
  }

  onMount(() => {
    void loadMcp();
  });

  onDestroy(() => {
    if (copyTimer) clearTimeout(copyTimer);
  });
</script>

<div class="page-shell">
  <div class="page-header-fixed tools-header-fixed">
    <div class="page-stack tools-header-stack">
      <div class="page-header card">
        <div class="page-header-main">
          <h1 class="page-title">Tools</h1>
          <div class="mono page-sub">{rustupHome}</div>
        </div>
        <div class="page-total num">{formatBytes(totalBytes)}</div>
      </div>

      <div class="tabs-bar" role="tablist" aria-label="Tools sections">
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === 'cli'}
        class={['tab-btn', activeTab === 'cli' && 'active']}
        onclick={() => (activeTab = 'cli')}
      >
        <Icon name="terminal" size={13} />
        <span>CLI commands</span>
        <span class="tab-count num">{cliCommands.length}</span>
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === 'mcp'}
        class={['tab-btn', activeTab === 'mcp' && 'active']}
        onclick={() => (activeTab = 'mcp')}
      >
        <Icon name="lock" size={13} />
        <span>MCP server</span>
        {#if mcp}
          <span class={['tab-count', mcp.running && 'tab-count-on']}>
            {mcp.running ? 'On' : 'Off'}
          </span>
        {/if}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === 'toolchains'}
        class={['tab-btn', activeTab === 'toolchains' && 'active']}
        onclick={() => (activeTab = 'toolchains')}
      >
        <Icon name="tools" size={13} />
        <span>Toolchains</span>
        <span class="tab-count num">{toolchains.length}</span>
      </button>
    </div>
    </div>
  </div>

  <div class="page-body">
    <div class="page-stack">
    {#if activeTab === 'mcp'}
    <section class="section">
      <div class="sec-head">
        <h2 class="section-title">MCP server (local HTTP + Bearer token)</h2>
        {#if mcp}
          <span class={['tag', mcp.running && 'tag-accent']}>
            {mcp.running ? 'Running' : 'Stopped'}
          </span>
        {/if}
      </div>

      <div class="card mcp-card">
        <div class="mcp-top">
          <div class="mcp-copy">
            <strong>Enable local MCP server</strong>
            <p class="muted small">
              Binds only to <code class="inline-code">127.0.0.1</code> and requires a Bearer token on every call. Deletions still run through <code class="inline-code">build_plan</code> and require <code class="inline-code">confirm: true</code>.
            </p>
          </div>
          <Toggle
            checked={mcp?.enabled ?? false}
            disabled={mcpBusy || !mcp}
            ariaLabel="Enable local MCP server"
            onchange={(next) => void saveMcp(next)}
          />
        </div>

        {#if mcpError}
          <div class="mcp-error" role="alert">{mcpError}</div>
        {/if}

        {#if mcp}
          <div class="mcp-grid">
            <div class="mcp-field">
              <span class="mcp-label muted">Endpoint</span>
              <div class="mcp-input-row">
                <input type="text" class="input input-sm mono flex-1" readonly value={mcp.url} aria-label="MCP endpoint URL" />
                <button
                  type="button"
                  class={['btn', 'btn-sm', 'btn-icon-only', copiedId === 'mcp-url' && 'btn-copied']}
                  data-tooltip={copiedId === 'mcp-url' ? 'Copied' : 'Copy endpoint URL'}
                  aria-label="Copy MCP endpoint URL"
                  onclick={() => void copyText('mcp-url', mcp!.url)}
                >
                  <Icon name={copiedId === 'mcp-url' ? 'check' : 'copy'} size={14} />
                </button>
              </div>
            </div>

            <div class="mcp-field mcp-port-field">
              <span class="mcp-label muted">Port</span>
              <div class="mcp-input-row">
                <input
                  type="number"
                  min="1024"
                  max="65535"
                  class="input input-sm mono mcp-port"
                  bind:value={mcpPortInput}
                  aria-label="MCP port"
                  onkeydown={(e) => e.key === 'Enter' && void saveMcp(mcp!.enabled)}
                />
                <span class="tt-wrap" data-tooltip={mcpBusy ? 'Updating MCP server…' : undefined}>
                  <button
                    type="button"
                    class="btn btn-sm"
                    disabled={mcpBusy}
                    onclick={() => void saveMcp(mcp!.enabled)}
                  >
                    <Icon name="check" size={13} />
                    <span>Save</span>
                  </button>
                </span>
              </div>
            </div>
          </div>

          <div class="mcp-field">
            <span class="mcp-label muted">Bearer token</span>
            <div class="mcp-input-row">
              <input
                type={revealToken ? 'text' : 'password'}
                class="input input-sm mono flex-1"
                readonly
                value={mcp.token}
                aria-label="MCP bearer token"
              />
              <div class="btn-group">
                <button
                  type="button"
                  class="btn btn-sm btn-icon-only"
                  data-tooltip={revealToken ? 'Hide token' : 'Reveal token'}
                  aria-label={revealToken ? 'Hide token' : 'Reveal token'}
                  onclick={() => (revealToken = !revealToken)}
                >
                  <Icon name={revealToken ? 'eyeOff' : 'eye'} size={14} />
                </button>
                <button
                  type="button"
                  class={['btn', 'btn-sm', 'btn-icon-only', copiedId === 'mcp-tok' && 'btn-copied']}
                  data-tooltip={copiedId === 'mcp-tok' ? 'Copied' : 'Copy bearer token'}
                  aria-label="Copy MCP bearer token"
                  onclick={() => void copyText('mcp-tok', mcp!.token)}
                >
                  <Icon name={copiedId === 'mcp-tok' ? 'check' : 'copy'} size={14} />
                </button>
                <span class="tt-wrap" data-tooltip={mcpBusy ? 'Updating MCP server…' : undefined}>
                  <button
                    type="button"
                    class="btn btn-sm"
                    disabled={mcpBusy}
                    onclick={() => void regenToken()}
                  >
                    <Icon name="refreshAll" size={13} />
                    <span>Regenerate</span>
                  </button>
                </span>
              </div>
            </div>
          </div>

          <div class="mcp-field">
            <div class="sec-head">
              <span class="mcp-label muted">Client config snippet</span>
              <button
                type="button"
                class={['btn', 'btn-sm', 'btn-icon-only', copiedId === 'mcp-cfg' && 'btn-copied']}
                data-tooltip={copiedId === 'mcp-cfg' ? 'Copied' : 'Copy client config JSON'}
                aria-label="Copy MCP client config JSON"
                onclick={() => void copyText('mcp-cfg', realSnippet)}
              >
                <Icon name={copiedId === 'mcp-cfg' ? 'check' : 'copy'} size={14} />
              </button>
            </div>
            <pre class="mcp-pre mono"><code>{displaySnippet}</code></pre>
          </div>

          <div class="mcp-field">
            <span class="mcp-label muted">Available tools</span>
            <div class="grouped-panel">
              {#each mcpToolGroups as group (group.label)}
                <div class="grouped-row">
                  <span class="grouped-key">{group.label}</span>
                  <div class="grouped-vals">
                    {#each group.tools as tool, i (tool)}
                      {#if i > 0}<span class="grouped-sep" aria-hidden="true">·</span>{/if}
                      <span class="grouped-val">{tool}</span>
                    {/each}
                  </div>
                </div>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    </section>
    {:else if activeTab === 'cli'}
    <section class="section">
      <div class="sec-head">
        <h2 class="section-title">CLI commands (<code class="inline-code">ocmc.exe</code>)</h2>
        <span class="muted small">Desktop app is <code class="inline-code">ocm.exe</code> · Add <code class="inline-code">--json</code> for scripts</span>
      </div>

      <div class="card table-card">
        <table class="cli-table">
          <thead>
            <tr>
              <th class="col-cmd">Command</th>
              <th class="col-info">Description</th>
            </tr>
          </thead>
          <tbody>
            {#each cliCommands as entry (entry.id)}
              <tr>
                <td class="col-cmd">
                  <div class="cmd-cell">
                    <button
                      type="button"
                      class={['btn', 'btn-sm', 'btn-icon-only', 'copy-btn', copiedId === entry.id && 'btn-copied']}
                      data-tooltip={copiedId === entry.id ? 'Copied' : 'Copy command'}
                      aria-label={copiedId === entry.id ? `Copied ${entry.cmd}` : `Copy command ${entry.cmd}`}
                      onclick={() => void copyText(entry.id, entry.cmd)}
                    >
                      <Icon name={copiedId === entry.id ? 'check' : 'copy'} size={13} />
                    </button>
                    <code class="mono cli-cmd">{entry.cmd}</code>
                  </div>
                </td>
                <td class="col-info muted">{entry.desc}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </section>
    {:else}
    <section class="section">
      <h2 class="section-title">Rustup toolchains</h2>
      <div class="notice card muted">
        Read-only view in version 1. Use <code class="inline-code">rustup toolchain uninstall</code> or <code class="inline-code">rustup target remove</code> to manage installed toolchains safely.
      </div>

      {#if toolchains.length === 0}
        <div class="card empty-state">
          <div class="empty-state-icon" aria-hidden="true">
            <Icon name="tools" size={20} />
          </div>
          <h3 class="empty-state-title">No rustup toolchains detected</h3>
          <p class="empty-state-text">Install Rust via rustup or check your RUSTUP_HOME environment variable in Settings.</p>
        </div>
      {:else}
        <div class="list">
          {#each toolchains as tc (tc.name)}
            <div class="card tc-card">
              <div class="tc-top">
                <div class="tc-name-row">
                  <span class="mono tc-name">{tc.name}</span>
                  {#if tc.isDefault}<span class="tag tag-accent">default</span>{/if}
                  {#if tc.isActive && !tc.isDefault}<span class="tag">active</span>{/if}
                </div>
                <span class="num tc-size">{tc.bytes !== null ? formatBytes(tc.bytes) : '—'}</span>
              </div>
              {#if tc.path}
                <div class="mono muted tiny tc-path">{tc.path}</div>
              {/if}
              {#if tc.targets.length > 0}
                <div class="grouped-panel">
                  <div class="grouped-row">
                    <span class="grouped-key">Targets</span>
                    <div class="grouped-vals">
                      {#each tc.targets as target, i (target)}
                        {#if i > 0}<span class="grouped-sep" aria-hidden="true">·</span>{/if}
                        <span class="grouped-val">{target}</span>
                      {/each}
                    </div>
                  </div>
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </section>
    {/if}
    </div>
  </div>
</div>

<style>
  .tools-header-fixed {
    padding-bottom: 0;
  }

  .tools-header-stack {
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
    height: 36px;
    padding: 0 var(--space-3);
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 500;
    cursor: pointer;
    white-space: nowrap;
    transition: color 120ms ease, border-color 120ms ease;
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
    min-width: 22px;
    text-align: center;
  }

  .tab-btn.active .tab-count,
  .tab-count-on {
    color: var(--accent);
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 26%, transparent);
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .sec-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .notice {
    padding: var(--space-3) var(--space-4);
    font-size: var(--text-base);
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .tc-card {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .tc-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .tc-name-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
    min-width: 0;
  }

  .tc-name {
    font-size: var(--text-base);
    font-weight: 600;
    word-break: break-all;
  }

  .tc-size {
    font-size: var(--text-base);
    font-weight: 600;
  }

  .tc-path {
    word-break: break-all;
  }

  /* MCP Server card */
  .mcp-card {
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .mcp-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
  }

  .mcp-copy {
    min-width: 0;
  }

  .mcp-copy p {
    margin: 3px 0 0;
  }

  .mcp-grid {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: var(--space-3);
  }

  @media (max-width: 780px) {
    .mcp-grid {
      grid-template-columns: 1fr;
    }
  }

  .mcp-field {
    display: flex;
    flex-direction: column;
    gap: 5px;
    min-width: 0;
  }

  .mcp-label {
    font-size: var(--text-xs);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .mcp-input-row {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .flex-1 {
    flex: 1;
    min-width: 0;
  }

  .mcp-port {
    width: 96px;
  }

  .mcp-pre {
    margin: 0;
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
    font-size: var(--text-xs);
    line-height: 1.5;
    overflow-x: auto;
  }

  .mcp-error {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    color: var(--danger);
    font-size: var(--text-sm);
  }

  /* Compact CLI table */
  .table-card {
    overflow: hidden;
  }

  .cli-table {
    width: 100%;
    table-layout: fixed;
    border-collapse: collapse;
    font-size: var(--text-sm);
  }

  .cli-table thead th {
    text-align: left;
    padding: var(--space-2) var(--space-3);
    font-size: var(--text-xs);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
    background: var(--surface-alt);
    border-bottom: 1px solid var(--line);
  }

  .cli-table tbody td {
    padding: 7px var(--space-3);
    border-bottom: 1px solid var(--line-subtle);
    vertical-align: middle;
  }

  .cli-table tbody tr:last-child td {
    border-bottom: 0;
  }

  .cli-table tbody tr:hover {
    background: var(--surface-alt);
  }

  .col-cmd {
    width: 44%;
  }

  .col-info {
    width: 56%;
  }

  .cmd-cell {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
  }

  .copy-btn {
    width: 26px;
    height: 26px;
  }

  .cli-cmd {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .btn-copied {
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 42%, transparent);
    background: var(--accent-soft);
  }

  @media (max-width: 780px) {
    .col-cmd {
      width: 50%;
    }
    .col-info {
      width: 50%;
    }
  }
</style>
