<script lang="ts">
  import type { Item } from '../types';
  import { formatBytes, formatRelativeTime, kindLabel } from '../format';
  import SafetyBadge from './SafetyBadge.svelte';
  import Checkbox from './Checkbox.svelte';
  import Icon from './Icon.svelte';

  let {
    items,
    cargoHome,
    selectedItemIds,
    onToggleItem,
  }: {
    items: Item[];
    cargoHome: string;
    selectedItemIds: Set<number>;
    onToggleItem: (item: Item) => void;
  } = $props();

  const deletable = $derived(items.filter((i) => i.safety !== 'keep'));
  const protectedItems = $derived(items.filter((i) => i.safety === 'keep'));
  const totalBytes = $derived(items.reduce((sum, i) => sum + i.bytes, 0));
</script>

<div class="page-shell">
  <div class="page-header-fixed">
    <div class="page-header card">
      <div class="page-header-main">
        <h1 class="page-title">Global Cargo cache</h1>
        <div class="mono page-sub">{cargoHome}</div>
      </div>
      <div class="page-total num">{formatBytes(totalBytes)}</div>
    </div>
  </div>

  <div class="page-body">
    <div class="page-stack">

    <section class="section">
      <h2 class="section-title">Cache folders</h2>
      {#if deletable.length === 0}
        <div class="card empty-state">
          <div class="empty-state-icon" aria-hidden="true">
            <Icon name="cache" size={20} />
          </div>
          <h3 class="empty-state-title">No Cargo cache folders found</h3>
          <p class="empty-state-text">Run a scan from the top bar to inspect your global Cargo cache.</p>
        </div>
      {:else}
        <div class="card list">
          {#each deletable as item (item.id)}
            <div
              class={[
                'row',
                (item.safety === 'keep' || item.inUse) && 'disabled',
                selectedItemIds.has(item.id) && 'checked',
              ]}
              data-tooltip={item.inUse
                ? item.inUseReason
                  ? `In use: ${item.inUseReason}`
                  : 'Currently in use by an active build or running executable.'
                : item.safety === 'keep'
                  ? 'Protected — never deletable.'
                  : undefined}
              onclick={() => {
                if (item.safety !== 'keep' && !item.inUse) onToggleItem(item);
              }}
              onkeydown={(e) => {
                if ((e.key === 'Enter' || e.key === ' ') && item.safety !== 'keep' && !item.inUse) {
                  e.preventDefault();
                  onToggleItem(item);
                }
              }}
              role="presentation"
            >
              <Checkbox
                checked={selectedItemIds.has(item.id)}
                disabled={item.safety === 'keep' || item.inUse}
                ariaLabel="Select {kindLabel(item.kind)}"
                onchange={() => onToggleItem(item)}
              />
              <div class="row-body">
                <div class="row-top">
                  <span class="mono name">{kindLabel(item.kind)}</span>
                  <SafetyBadge safety={item.safety} inUse={item.inUse} />
                  <span class="spacer"></span>
                  <span class="num size">{formatBytes(item.bytes)}</span>
                </div>
                <div class="note muted">{item.note}</div>
                <div class="meta muted mono">
                  {item.path} · updated {formatRelativeTime(item.lastModified)}
                </div>
                {#if item.inUse && item.inUseReason}
                  <div class="busy-note">{item.inUseReason}</div>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    {#if protectedItems.length > 0}
      <section class="section">
        <h2 class="section-title">Protected &amp; unrecognized (never deletable)</h2>
        <div class="card list">
          {#each protectedItems as item (item.id)}
            <div class="row locked" data-tooltip="Protected — never deletable.">
              <Checkbox checked={false} disabled ariaLabel="Protected item cannot be selected" />
              <div class="row-body">
                <div class="row-top">
                  <span class="mono name">{item.path.split(/[\\/]/).pop()}</span>
                  <SafetyBadge safety="keep" />
                  <span class="spacer"></span>
                  <span class="num size">{formatBytes(item.bytes)}</span>
                </div>
                <div class="note muted">{item.note}</div>
                <div class="meta muted mono">{item.path}</div>
              </div>
            </div>
          {/each}
        </div>
      </section>
    {/if}
    </div>
  </div>
</div>

<style>
  .section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .list {
    overflow: hidden;
  }

  .row {
    display: flex;
    align-items: flex-start;
    gap: var(--space-3);
    padding: var(--space-3) var(--space-4);
    border-bottom: 1px solid var(--line-subtle);
    cursor: pointer;
    transition: background-color 100ms ease;
  }

  .row:last-child {
    border-bottom: 0;
  }

  .row:hover:not(.disabled):not(.locked) {
    background: var(--surface-alt);
  }

  .row.checked {
    background: var(--accent-soft);
  }

  .row.disabled,
  .row.locked {
    cursor: not-allowed;
    opacity: 0.78;
  }

  .row-body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .row-top {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    flex-wrap: wrap;
  }

  .spacer {
    flex: 1;
  }

  .name {
    font-size: var(--text-base);
    font-weight: 600;
  }

  .size {
    font-weight: 600;
  }

  .note {
    font-size: var(--text-base);
  }

  .meta {
    font-size: var(--text-xs);
    word-break: break-all;
  }

  .busy-note {
    font-size: var(--text-sm);
    color: var(--danger);
  }
</style>
