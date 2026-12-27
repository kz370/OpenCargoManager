<script lang="ts">
  import type { ToolchainInfo } from '../types';
  import { formatBytes } from '../format';

  let {
    toolchains,
    rustupHome,
  }: {
    toolchains: ToolchainInfo[];
    rustupHome: string;
  } = $props();

  const totalBytes = $derived(toolchains.reduce((acc, t) => acc + (t.bytes ?? 0), 0));
</script>

<div class="tools-view">
  <div class="header card">
    <div>
      <h1>Toolchains & targets</h1>
      <div class="mono muted path">{rustupHome}</div>
    </div>
    <div class="total num">{formatBytes(totalBytes)}</div>
  </div>

  <div class="notice card muted">
    Read-only view in version 1. Use <code>rustup toolchain uninstall</code> or <code>rustup target remove</code> to manage installed toolchains safely.
  </div>

  {#if toolchains.length === 0}
    <div class="card empty muted">No rustup toolchains detected.</div>
  {:else}
    <div class="list">
      {#each toolchains as tc (tc.name)}
        <div class="card tc-card">
          <div class="tc-top">
            <div class="tc-name-row">
              <span class="mono tc-name">{tc.name}</span>
              {#if tc.isDefault}<span class="pill pill-accent">default</span>{/if}
              {#if tc.isActive && !tc.isDefault}<span class="pill">active</span>{/if}
            </div>
            <span class="num tc-size">{tc.bytes !== null ? formatBytes(tc.bytes) : '—'}</span>
          </div>
          {#if tc.path}
            <div class="mono muted tc-path">{tc.path}</div>
          {/if}
          {#if tc.targets.length > 0}
            <div class="targets">
              {#each tc.targets as target (target)}
                <span class="target-chip mono">{target}</span>
              {/each}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>

<style>
  .tools-view {
    padding: 20px;
    overflow-y: auto;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .header {
    padding: 16px 20px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 600;
  }

  .path {
    margin-top: 2px;
  }

  .total {
    font-size: 20px;
    font-weight: 600;
  }

  .notice {
    padding: 10px 14px;
    font-size: 13px;
  }

  .notice code {
    font-family: var(--font-mono);
    font-size: 12px;
    background: var(--surface-alt);
    padding: 1px 4px;
    border-radius: 3px;
  }

  .empty {
    padding: 36px;
    text-align: center;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .tc-card {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .tc-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .tc-name-row {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .tc-name {
    font-size: 14px;
    font-weight: 600;
  }

  .tc-size {
    font-size: 14px;
    font-weight: 600;
  }

  .tc-path {
    font-size: 11px;
    word-break: break-all;
  }

  .pill {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 4px;
    border: 1px solid var(--line);
    color: var(--muted);
    background: var(--surface-alt);
  }

  .pill-accent {
    color: var(--accent);
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 28%, transparent);
  }

  .targets {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .target-chip {
    font-size: 11px;
    padding: 2px 6px;
    border-radius: 4px;
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
    color: var(--text);
  }
</style>
