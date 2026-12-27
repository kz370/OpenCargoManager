<script lang="ts">
  import type { Item } from '../types';
  import { formatBytes, formatRelativeTime, kindLabel } from '../format';
  import SafetyBadge from './SafetyBadge.svelte';
  import Toggle from './Toggle.svelte';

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

<div class="cache-view">
  <div class="header card">
    <div>
      <h1>Global Cargo cache</h1>
      <div class="mono muted path">{cargoHome}</div>
    </div>
    <div class="total num">{formatBytes(totalBytes)}</div>
  </div>

  <section class="section">
    <h2 class="section-title">Cache folders</h2>
    {#if deletable.length === 0}
      <div class="card empty muted">No Cargo cache folders found yet. Run a scan to inspect your cache.</div>
    {:else}
      <div class="card list">
        {#each deletable as item (item.id)}
          <div
            class={[
              'row',
              (item.safety === 'keep' || item.inUse) && 'disabled',
              selectedItemIds.has(item.id) && 'checked',
            ]}
            onclick={() => {
              if (item.safety !== 'keep' && !item.inUse) onToggleItem(item);
            }}
            role="presentation"
          >
            <Toggle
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
      <h2 class="section-title">Protected & unrecognized (never deletable)</h2>
      <div class="card list">
        {#each protectedItems as item (item.id)}
          <div class="row locked">
            <Toggle checked={false} disabled ariaLabel="Protected item cannot be selected" />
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

<style>
  .cache-view {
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

  .section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .section-title {
    margin: 0;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .empty {
    padding: 28px;
    text-align: center;
  }

  .list {
    overflow: hidden;
  }

  .row {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    padding: 12px 16px;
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
    gap: 4px;
  }

  .row-top {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .spacer {
    flex: 1;
  }

  .name {
    font-size: 13px;
    font-weight: 600;
  }

  .size {
    font-weight: 600;
  }

  .note {
    font-size: 13px;
  }

  .meta {
    font-size: 11px;
    word-break: break-all;
  }

  .busy-note {
    font-size: 12px;
    color: var(--danger);
  }
</style>
