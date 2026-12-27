<script lang="ts">
  import type { DiskUsageBreakdown } from '../types';
  import { formatBytes } from '../format';

  let { breakdown }: { breakdown: DiskUsageBreakdown } = $props();

  const segments = $derived.by(() => {
    const raw = [
      { key: 'build', label: 'Build output', bytes: breakdown.buildOutputBytes, color: 'var(--seg-build)' },
      { key: 'registry', label: 'Registry cache', bytes: breakdown.registryBytes, color: 'var(--seg-registry)' },
      { key: 'git', label: 'Git cache', bytes: breakdown.gitBytes, color: 'var(--seg-git)' },
      { key: 'toolchains', label: 'Toolchains', bytes: breakdown.toolchainBytes, color: 'var(--seg-toolchain)' },
    ];
    const total = Math.max(breakdown.totalBytes, 1);
    return raw.map((s) => ({
      ...s,
      pct: (s.bytes / total) * 100,
    }));
  });

  let hoveredKey = $state<string | null>(null);
</script>

<div class="strip-wrap">
  <div class="strip" role="img" aria-label="Rust disk usage breakdown">
    {#if breakdown.totalBytes <= 0}
      <div class="strip-empty"></div>
    {:else}
      {#each segments as seg (seg.key)}
        {#if seg.bytes > 0}
          <button
            type="button"
            class={['seg', hoveredKey !== null && hoveredKey !== seg.key && 'dimmed']}
            style="width: {Math.max(seg.pct, 0.8)}%; background: {seg.color};"
            data-tooltip="{seg.label}: {formatBytes(seg.bytes)} ({seg.pct.toFixed(1)}%)"
            aria-label="{seg.label}: {formatBytes(seg.bytes)}"
            onmouseenter={() => (hoveredKey = seg.key)}
            onmouseleave={() => (hoveredKey = null)}
            onfocus={() => (hoveredKey = seg.key)}
            onblur={() => (hoveredKey = null)}
          ></button>
        {/if}
      {/each}
    {/if}
  </div>

  <div class="legend">
    {#each segments as seg (seg.key)}
      <div
        class={['legend-item', hoveredKey === seg.key && 'active']}
        onmouseenter={() => (hoveredKey = seg.key)}
        onmouseleave={() => (hoveredKey = null)}
        role="presentation"
      >
        <span class="swatch" style="background: {seg.color};"></span>
        <span class="legend-label">{seg.label}</span>
        <span class="legend-val num">{formatBytes(seg.bytes)}</span>
      </div>
    {/each}
  </div>
</div>

<style>
  .strip-wrap {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .strip {
    display: flex;
    width: 100%;
    height: 14px;
    border-radius: var(--radius-pill);
    overflow: hidden;
    background: var(--line-subtle);
    border: 1px solid var(--line);
    gap: 1.5px;
    padding: 1px;
  }

  .strip-empty {
    width: 100%;
    height: 100%;
    border-radius: var(--radius-pill);
    background: var(--line-subtle);
  }

  .seg {
    height: 100%;
    border: 0;
    padding: 0;
    cursor: default;
    border-radius: var(--radius-pill);
    transition: opacity 140ms ease, filter 140ms ease;
  }

  .seg:hover {
    filter: brightness(1.06);
  }

  .seg.dimmed {
    opacity: 0.42;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-4);
  }

  .legend-item {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: var(--text-sm);
    color: var(--muted);
    padding: 3px var(--space-2);
    border-radius: var(--radius-pill);
    transition: color 120ms ease, background-color 120ms ease;
  }

  .legend-item.active {
    color: var(--text);
    background: var(--surface-alt);
  }

  .swatch {
    width: 10px;
    height: 10px;
    border-radius: var(--radius-xs);
    flex-shrink: 0;
  }

  .legend-val {
    color: var(--text);
    font-weight: 500;
  }
</style>
