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
</script>

<div class="page-scroll">
  <div class="page-stack">
    <div class="page-header card">
      <div class="page-header-main">
        <h1 class="page-title">Toolchains &amp; targets</h1>
        <div class="mono page-sub">{rustupHome}</div>
      </div>
      <div class="page-total num">{formatBytes(totalBytes)}</div>
    </div>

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
  </div>
</div>

<style>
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
</style>
