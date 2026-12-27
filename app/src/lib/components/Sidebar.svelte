<script lang="ts">
  import type { NavTab } from '../types';

  let {
    active,
    onSelect,
    projectCount = 0,
    compact = false,
  }: {
    active: NavTab;
    onSelect: (tab: NavTab) => void;
    projectCount?: number;
    compact?: boolean;
  } = $props();

  const items: { id: NavTab; label: string }[] = [
    { id: 'overview', label: 'Overview' },
    { id: 'projects', label: 'Projects' },
    { id: 'cache', label: 'Cache' },
    { id: 'tools', label: 'Tools' },
    { id: 'history', label: 'History' },
    { id: 'settings', label: 'Settings' },
  ];
</script>

<nav class="sidebar" class:compact aria-label="Main navigation">
  <div class="brand" title="OpenCargoManager">
    <div class="logo-mark" aria-hidden="true">
      <span style="background: var(--seg-build); flex: 3;"></span>
      <span style="background: var(--seg-registry); flex: 2;"></span>
      <span style="background: var(--seg-git); flex: 1;"></span>
    </div>
    {#if !compact}
      <span class="brand-name">OpenCargo</span>
    {/if}
  </div>

  <div class="nav-list">
    {#each items as item (item.id)}
      <button
        type="button"
        class="nav-item"
        class:active={active === item.id}
        title={compact ? item.label : undefined}
        aria-current={active === item.id ? 'page' : undefined}
        onclick={() => onSelect(item.id)}
      >
        <span class="icon" aria-hidden="true">
          {#if item.id === 'overview'}
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5">
              <rect x="2" y="2" width="5" height="5" rx="1" />
              <rect x="9" y="2" width="5" height="3" rx="1" />
              <rect x="9" y="7" width="5" height="7" rx="1" />
              <rect x="2" y="9" width="5" height="5" rx="1" />
            </svg>
          {:else if item.id === 'projects'}
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5">
              <path d="M2 4.5a1 1 0 011-1h3.2l1.3 1.5H13a1 1 0 011 1v6.5a1 1 0 01-1 1H3a1 1 0 01-1-1V4.5z" stroke-linejoin="round" />
            </svg>
          {:else if item.id === 'cache'}
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5">
              <ellipse cx="8" cy="4" rx="5.5" ry="2" />
              <path d="M2.5 4v8c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2V4" />
              <path d="M2.5 8c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2" />
            </svg>
          {:else if item.id === 'tools'}
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5">
              <path d="M10.5 2.5a3.5 3.5 0 00-3.2 4.9L2.8 11.9a1.4 1.4 0 002 2l4.5-4.5a3.5 3.5 0 004.9-3.2L12 8.4l-2.4-.5L9 5.5l1.5-3z" stroke-linejoin="round" />
            </svg>
          {:else if item.id === 'history'}
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5">
              <circle cx="8" cy="8" r="5.5" />
              <path d="M8 5v3.2l2.2 1.3" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
          {:else}
            <svg viewBox="0 0 16 16" width="16" height="16" fill="none" stroke="currentColor" stroke-width="1.5">
              <circle cx="8" cy="8" r="2.2" />
              <path d="M8 2v1.6M8 12.4V14M2 8h1.6M12.4 8H14M3.8 3.8l1.1 1.1M11.1 11.1l1.1 1.1M12.2 3.8l-1.1 1.1M4.9 11.1l-1.1 1.1" stroke-linecap="round" />
            </svg>
          {/if}
        </span>
        {#if !compact}
          <span class="label">{item.label}</span>
          {#if item.id === 'projects' && projectCount > 0}
            <span class="count num">{projectCount}</span>
          {/if}
        {/if}
      </button>
    {/each}
  </div>

  {#if !compact}
    <div class="footer">
      <span class="local-pill">Local only</span>
    </div>
  {/if}
</nav>

<style>
  .sidebar {
    width: 176px;
    flex-shrink: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border-right: 1px solid var(--line);
    padding: 12px 8px;
    gap: 16px;
  }

  .sidebar.compact {
    width: 56px;
    align-items: center;
    padding: 12px 6px;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 8px;
  }

  .compact .brand {
    padding: 4px;
    justify-content: center;
  }

  .logo-mark {
    width: 24px;
    height: 16px;
    display: flex;
    border-radius: 3px;
    overflow: hidden;
    gap: 1px;
    flex-shrink: 0;
    border: 1px solid var(--line);
  }

  .brand-name {
    font-size: 14px;
    font-weight: 600;
    letter-spacing: -0.01em;
    color: var(--text);
  }

  .nav-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    width: 100%;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: 36px;
    padding: 0 10px;
    border-radius: 4px;
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: 14px;
    font-weight: 500;
    cursor: pointer;
    text-align: left;
    transition: background-color 100ms ease, color 100ms ease;
  }

  .compact .nav-item {
    justify-content: center;
    padding: 0;
  }

  .nav-item:hover {
    background: var(--surface-alt);
    color: var(--text);
  }

  .nav-item.active {
    background: var(--accent-soft);
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 22%, transparent);
  }

  .icon {
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .label {
    flex: 1;
  }

  .count {
    font-size: 12px;
    color: var(--muted);
  }

  .nav-item.active .count {
    color: var(--accent);
  }

  .footer {
    margin-top: auto;
    padding: 8px;
    border-top: 1px solid var(--line-subtle);
  }

  .local-pill {
    font-size: 12px;
    color: var(--muted);
  }
</style>
