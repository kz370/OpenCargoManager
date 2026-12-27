<script lang="ts">
  import type { ToolchainInfo } from '../types';
  import { formatBytes } from '../format';
  import Icon from './Icon.svelte';

  let {
    toolchains,
    rustupHome,
  }: {
    toolchains: ToolchainInfo[];
    rustupHome: string;
  } = $props();

  const totalBytes = $derived(toolchains.reduce((acc, t) => acc + (t.bytes ?? 0), 0));

  type CliCmd = { id: string; cmd: string; desc: string };
  const cliCommands: CliCmd[] = [
    {
      id: 'scan',
      cmd: 'ocmc scan D:\\Development',
      desc: 'Scan a folder for Rust projects and global Cargo caches (incremental).',
    },
    {
      id: 'scan-full',
      cmd: 'ocmc scan --full',
      desc: 'Re-measure every saved folder from scratch, ignoring cached timestamps.',
    },
    {
      id: 'list',
      cmd: 'ocmc list',
      desc: 'Show all discovered projects, sizes, safety ratings, and item IDs.',
    },
    {
      id: 'cache',
      cmd: 'ocmc cache',
      desc: 'Inspect global CARGO_HOME cache folders and protected entries.',
    },
    {
      id: 'toolchains',
      cmd: 'ocmc toolchains',
      desc: 'List installed rustup toolchains, sizes, and target triples.',
    },
    {
      id: 'clean-preview',
      cmd: 'ocmc clean 101 102',
      desc: 'Dry-run preview of what deleting those item IDs would remove.',
    },
    {
      id: 'clean-yes',
      cmd: 'ocmc clean 101 102 --yes',
      desc: 'Delete the previewed item IDs using the same core safety checks.',
    },
    {
      id: 'rescue',
      cmd: 'ocmc rescue 1 D:\\Releases',
      desc: 'Copy built installers and executables out of a project before cleaning.',
    },
    {
      id: 'auto-dry',
      cmd: 'ocmc auto --dry-run',
      desc: 'Preview what automatic cleanup rules and size limits would remove.',
    },
    {
      id: 'auto',
      cmd: 'ocmc auto',
      desc: 'Run auto-clean rules headless (for Windows Task Scheduler or cron).',
    },
    {
      id: 'history',
      cmd: 'ocmc history',
      desc: 'Show past manual and automatic cleanup runs and freed space.',
    },
  ];

  let copiedId = $state<string | null>(null);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  async function copyCommand(entry: CliCmd) {
    try {
      await navigator.clipboard.writeText(entry.cmd);
      copiedId = entry.id;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => {
        copiedId = null;
        copyTimer = null;
      }, 1600);
    } catch {
      // Ignore clipboard errors
    }
  }
</script>

<div class="page-scroll">
  <div class="page-stack">
    <div class="page-header card">
      <div class="page-header-main">
        <h1 class="page-title">Toolchains &amp; CLI</h1>
        <div class="mono page-sub">{rustupHome}</div>
      </div>
      <div class="page-total num">{formatBytes(totalBytes)}</div>
    </div>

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
                <div class="targets">
                  {#each tc.targets as target (target)}
                    <span class="tag tag-mono">{target}</span>
                  {/each}
                </div>
              {/if}
            </div>
          {/each}
        </div>
      {/if}
    </section>

    <section class="section">
      <div class="cli-head">
        <h2 class="section-title">CLI commands (<code class="inline-code">ocmc.exe</code>)</h2>
        <span class="muted small">Desktop app is <code class="inline-code">ocm.exe</code> · Add <code class="inline-code">--json</code> for scripts</span>
      </div>

      <div class="card cli-list">
        {#each cliCommands as entry (entry.id)}
          <div class="cli-row">
            <div class="cli-info">
              <code class="mono cli-cmd">{entry.cmd}</code>
              <div class="muted small">{entry.desc}</div>
            </div>
            <button
              type="button"
              class={['btn', 'btn-sm', 'btn-icon-only', copiedId === entry.id && 'btn-copied']}
              title={copiedId === entry.id ? 'Copied' : 'Copy command'}
              aria-label={copiedId === entry.id ? `Copied ${entry.cmd}` : `Copy command ${entry.cmd}`}
              onclick={() => void copyCommand(entry)}
            >
              <Icon name={copiedId === entry.id ? 'check' : 'copy'} size={14} />
            </button>
          </div>
        {/each}
      </div>
    </section>
  </div>
</div>

<style>
  .section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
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

  .targets {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .cli-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
    margin-top: var(--space-2);
  }

  .cli-list {
    overflow: hidden;
  }

  .cli-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--line-subtle);
  }

  .cli-row:last-child {
    border-bottom: 0;
  }

  .cli-info {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .cli-cmd {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text);
    word-break: break-all;
  }

  .btn-copied {
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 42%, transparent);
    background: var(--accent-soft);
  }
</style>
