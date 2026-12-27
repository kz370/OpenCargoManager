<script lang="ts">
  import type { NavTab } from '../types';
  import Icon, { type IconName } from './Icon.svelte';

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

  const items: { id: NavTab; label: string; icon: IconName }[] = [
    { id: 'overview', label: 'Overview', icon: 'overview' },
    { id: 'projects', label: 'Projects', icon: 'projects' },
    { id: 'cache', label: 'Cache', icon: 'cache' },
    { id: 'rules', label: 'Rules', icon: 'rules' },
    { id: 'tools', label: 'Tools', icon: 'tools' },
    { id: 'history', label: 'History', icon: 'history' },
    { id: 'settings', label: 'Settings', icon: 'settings' },
  ];
</script>

<nav class={['sidebar', 'glass-chrome', compact && 'compact']} aria-label="Main navigation">
  <div class="nav-list">
    {#each items as item (item.id)}
      <button
        type="button"
        class={['nav-item', active === item.id && 'active']}
        data-tooltip={compact ? item.label : undefined}
        aria-current={active === item.id ? 'page' : undefined}
        onclick={() => onSelect(item.id)}
      >
        <span class="icon" aria-hidden="true">
          <Icon name={item.icon} size={15} />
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
      <Icon name="lock" size={12} />
      <span class="local-pill">Local only · no telemetry</span>
    </div>
  {/if}
</nav>

<style>
  .sidebar {
    width: 192px;
    flex-shrink: 0;
    height: 100%;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--glass-border);
    padding: var(--space-3) var(--space-2);
    gap: var(--space-3);
  }

  .sidebar.compact {
    width: 56px;
    align-items: center;
    padding: var(--space-3) var(--space-2);
  }

  .nav-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
  }

  .nav-item {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    height: var(--control-h);
    padding: 0 11px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: var(--text-base);
    font-weight: 500;
    cursor: pointer;
    text-align: left;
    transition: background-color 120ms ease, color 120ms ease, border-color 120ms ease;
  }

  .compact .nav-item {
    justify-content: center;
    padding: 0;
  }

  .nav-item:hover {
    background: var(--surface-hover);
    color: var(--text);
  }

  .nav-item.active {
    background: var(--accent-soft);
    color: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 24%, transparent);
    font-weight: 600;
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
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--muted);
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
    padding: 1px 6px;
    border-radius: var(--radius-pill);
  }

  .nav-item.active .count {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    border-color: color-mix(in srgb, var(--accent) 22%, transparent);
  }

  .footer {
    margin-top: auto;
    padding: 10px var(--space-2) 2px;
    border-top: 1px solid var(--line-subtle);
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }

  .local-pill {
    font-size: var(--text-xs);
    font-weight: 500;
  }
</style>
