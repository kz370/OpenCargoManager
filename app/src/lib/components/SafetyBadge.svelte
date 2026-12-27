<script lang="ts">
  import type { Safety } from '../types';
  import { safetyLabel } from '../format';

  let {
    safety,
    inUse = false,
    clean = false,
  }: {
    safety: Safety;
    inUse?: boolean;
    clean?: boolean;
  } = $props();

  const label = $derived(inUse ? 'In use' : clean ? 'Clean' : safetyLabel(safety));
  const tone = $derived(inUse ? 'inUse' : clean ? 'clean' : safety);
  const tooltip = $derived.by(() => {
    if (inUse) return 'A running process is using this target folder — close it before cleaning.';
    if (clean) return 'No build output to clean (0 B).';
    switch (safety) {
      case 'safe':
        return 'Safe to remove — Cargo rebuilds this automatically.';
      case 'slowRebuild':
        return 'Safe to remove, but the next build will take longer.';
      case 'needsInternet':
        return 'Removing this requires internet access to re-download crates or toolchains.';
      case 'keep':
        return 'Protected — do not delete, or nothing cleanable here.';
    }
  });
</script>

<span class="badge badge-{tone}" data-tooltip={tooltip}>
  {#if inUse}
    <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
      <circle cx="8" cy="8" r="5.5" />
      <path d="M8 5v3l2 1.5" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  {:else if clean}
    <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.7" aria-hidden="true">
      <circle cx="8" cy="8" r="5.2" />
      <path d="M5.7 8.1l1.6 1.6 3.2-3.2" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  {:else if safety === 'safe'}
    <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
      <path d="M3.2 8.4l3 3 6.6-6.6" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  {:else if safety === 'slowRebuild'}
    <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
      <path d="M8 2.4l6 10.6H2L8 2.4z" stroke-linejoin="round" />
      <path d="M8 6.5v3" stroke-linecap="round" />
      <circle cx="8" cy="11.2" r="0.6" fill="currentColor" stroke="none" />
    </svg>
  {:else if safety === 'needsInternet'}
    <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
      <circle cx="8" cy="8" r="5.5" />
      <ellipse cx="8" cy="8" rx="2.4" ry="5.5" />
      <path d="M2.8 8h10.4" />
    </svg>
  {:else}
    <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true">
      <rect x="3.5" y="7" width="9" height="6.5" rx="1.2" />
      <path d="M5.5 7V5a2.5 2.5 0 015 0v2" stroke-linecap="round" />
    </svg>
  {/if}
  <span>{label}</span>
</span>

<style>
  .badge {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px var(--space-2);
    border-radius: var(--radius-pill);
    font-size: var(--text-sm);
    font-weight: 500;
    line-height: 1.35;
    white-space: nowrap;
    border: 1px solid transparent;
  }

  .badge-safe {
    color: var(--accent);
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 28%, transparent);
  }

  .badge-slowRebuild {
    color: var(--warn);
    background: var(--warn-soft);
    border-color: color-mix(in srgb, var(--warn) 28%, transparent);
  }

  .badge-needsInternet {
    color: var(--net);
    background: var(--net-soft);
    border-color: color-mix(in srgb, var(--net) 28%, transparent);
  }

  .badge-keep {
    color: var(--muted);
    background: var(--surface-alt);
    border-color: var(--line);
  }

  .badge-clean {
    color: var(--muted);
    background: transparent;
    border-color: var(--line);
  }

  .badge-inUse {
    color: var(--danger);
    background: var(--danger-soft);
    border-color: color-mix(in srgb, var(--danger) 30%, transparent);
  }
</style>
