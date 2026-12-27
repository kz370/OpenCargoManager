<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { reducedMotion } from '../motion';
  import Icon from './Icon.svelte';

  export interface SelectOption {
    value: string;
    label: string;
    disabled?: boolean;
  }

  let {
    value = $bindable<string>(''),
    options = [],
    ariaLabel = undefined,
    id = undefined,
    disabled = false,
    onchange,
  }: {
    value?: string;
    options: SelectOption[];
    ariaLabel?: string;
    id?: string;
    disabled?: boolean;
    onchange?: (next: string) => void;
  } = $props();

  let open = $state(false);
  let activeIndex = $state(-1);
  let triggerEl = $state<HTMLButtonElement | null>(null);
  let menuEl = $state<HTMLDivElement | null>(null);
  let menuStyle = $state('');

  const selectedOption = $derived(options.find((o) => o.value === value) ?? options[0] ?? null);

  function enabledIndices(): number[] {
    const out: number[] = [];
    for (let i = 0; i < options.length; i++) {
      if (!options[i].disabled) out.push(i);
    }
    return out;
  }

  async function positionMenu() {
    if (!triggerEl) return;
    const rect = triggerEl.getBoundingClientRect();
    const pad = 8;
    const gap = 5;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const minWidth = Math.max(rect.width, 160);

    // Initial placement below trigger so we can measure natural height once mounted.
    menuStyle = `top: ${rect.bottom + gap}px; left: ${rect.left}px; min-width: ${minWidth}px; max-width: ${Math.max(180, vw - pad * 2)}px;`;
    await tick();
    if (!menuEl) return;

    const menuW = Math.max(menuEl.offsetWidth, minWidth);
    const menuH = menuEl.scrollHeight;
    const spaceBelow = vh - rect.bottom - gap - pad;
    const spaceAbove = rect.top - gap - pad;

    let top: number;
    let maxH: number;
    if (menuH <= spaceBelow || spaceBelow >= spaceAbove) {
      top = rect.bottom + gap;
      maxH = Math.max(120, spaceBelow);
    } else {
      maxH = Math.max(120, spaceAbove);
      top = Math.max(pad, rect.top - gap - Math.min(menuH, maxH));
    }

    const left = Math.min(Math.max(pad, rect.left), Math.max(pad, vw - menuW - pad));
    menuStyle = `top: ${Math.round(top)}px; left: ${Math.round(left)}px; min-width: ${Math.round(minWidth)}px; max-width: ${Math.max(180, vw - pad * 2)}px; max-height: ${Math.round(maxH)}px;`;
  }

  function openMenu() {
    if (disabled || options.length === 0) return;
    const idx = options.findIndex((o) => o.value === value && !o.disabled);
    const enabled = enabledIndices();
    activeIndex = idx >= 0 ? idx : (enabled[0] ?? -1);
    open = true;
    void positionMenu();
  }

  function closeMenu(returnFocus = false) {
    if (!open) return;
    open = false;
    activeIndex = -1;
    if (returnFocus) triggerEl?.focus();
  }

  function selectIndex(idx: number) {
    const opt = options[idx];
    if (!opt || opt.disabled) return;
    const changed = opt.value !== value;
    value = opt.value;
    closeMenu(true);
    if (changed) onchange?.(opt.value);
  }

  function moveActive(delta: number) {
    const enabled = enabledIndices();
    if (enabled.length === 0) return;
    const curPos = enabled.indexOf(activeIndex);
    const nextPos = curPos < 0 ? 0 : (curPos + delta + enabled.length) % enabled.length;
    activeIndex = enabled[nextPos];
  }

  function handleTriggerKeydown(e: KeyboardEvent) {
    if (disabled) return;
    if (!open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp' || e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        openMenu();
      }
      return;
    }
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      closeMenu(true);
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      moveActive(1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      moveActive(-1);
    } else if (e.key === 'Home') {
      e.preventDefault();
      activeIndex = enabledIndices()[0] ?? -1;
    } else if (e.key === 'End') {
      e.preventDefault();
      const enabled = enabledIndices();
      activeIndex = enabled[enabled.length - 1] ?? -1;
    } else if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      if (activeIndex >= 0) selectIndex(activeIndex);
      else closeMenu(true);
    } else if (e.key === 'Tab') {
      closeMenu(false);
    }
  }

  function handleWindowPointerDown(e: PointerEvent) {
    if (!open) return;
    const target = e.target as Node | null;
    if (!target) return;
    if (triggerEl?.contains(target) || menuEl?.contains(target)) return;
    closeMenu(false);
  }

  function handleWindowClose() {
    if (open) closeMenu(false);
  }

  $effect(() => {
    if (!open) return;
    window.addEventListener('pointerdown', handleWindowPointerDown, true);
    window.addEventListener('resize', handleWindowClose);
    window.addEventListener('scroll', handleWindowClose, true);
    return () => {
      window.removeEventListener('pointerdown', handleWindowPointerDown, true);
      window.removeEventListener('resize', handleWindowClose);
      window.removeEventListener('scroll', handleWindowClose, true);
    };
  });

  onDestroy(() => {
    open = false;
  });
</script>

<button
  bind:this={triggerEl}
  type="button"
  {id}
  class={['themed-select', open && 'open']}
  role="combobox"
  aria-label={ariaLabel}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-controls={open ? `${id ?? 'select'}-listbox` : undefined}
  {disabled}
  onclick={() => (open ? closeMenu(false) : openMenu())}
  onkeydown={handleTriggerKeydown}
>
  <span class="themed-select-label">{selectedOption?.label ?? ''}</span>
  <span class={['themed-select-chevron', open && 'rotated']} aria-hidden="true">
    <Icon name="chevronDown" size={14} />
  </span>
</button>

{#if open}
  <div
    bind:this={menuEl}
    id="{id ?? 'select'}-listbox"
    class="themed-select-menu"
    role="listbox"
    tabindex="-1"
    aria-label={ariaLabel}
    style={menuStyle}
    in:scale={{ start: 0.96, duration: reducedMotion() ? 0 : 120, easing: cubicOut }}
    out:scale={{ start: 0.97, duration: reducedMotion() ? 0 : 85, easing: cubicOut }}
  >
    {#each options as opt, i (opt.value)}
      <button
        type="button"
        role="option"
        tabindex="-1"
        aria-selected={opt.value === value}
        disabled={opt.disabled}
        class={[
          'themed-select-option',
          opt.value === value && 'selected',
          i === activeIndex && 'active',
        ]}
        onpointerenter={() => {
          if (!opt.disabled) activeIndex = i;
        }}
        onclick={() => selectIndex(i)}
      >
        <span class="option-label">{opt.label}</span>
        {#if opt.value === value}
          <span class="option-check" aria-hidden="true">
            <Icon name="check" size={13} />
          </span>
        {/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .themed-select {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    height: var(--control-h);
    min-width: 128px;
    padding: 0 10px 0 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--surface-solid);
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.03);
    color: var(--text);
    font-family: inherit;
    font-size: var(--text-base);
    font-weight: 500;
    line-height: 1;
    cursor: pointer;
    text-align: left;
    transition: border-color 140ms ease, box-shadow 140ms ease, background-color 140ms ease;
  }

  :global([data-theme='dark']) .themed-select {
    background: rgba(11, 21, 24, 0.55);
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.22);
  }

  .themed-select:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--text) 20%, transparent);
    background: var(--surface-hover);
  }

  .themed-select.open,
  .themed-select:focus-visible {
    border-color: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-ring);
    outline: none;
  }

  .themed-select:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }

  .themed-select-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .themed-select-chevron {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: var(--muted);
    flex-shrink: 0;
    transition: transform 140ms ease, color 140ms ease;
  }

  .themed-select-chevron.rotated {
    transform: rotate(180deg);
    color: var(--accent);
  }

  .themed-select-menu {
    position: fixed;
    z-index: 260;
    padding: 5px;
    border-radius: var(--radius-md);
    border: 1px solid var(--glass-border);
    background: var(--surface-solid);
    box-shadow: var(--shadow-dialog);
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-y: auto;
    transform-origin: top center;
  }

  .themed-select-option {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font-family: inherit;
    font-size: var(--text-base);
    font-weight: 450;
    line-height: 1.3;
    text-align: left;
    cursor: pointer;
    white-space: nowrap;
    transition: background-color 90ms ease, color 90ms ease;
  }

  .themed-select-option.active {
    background: var(--surface-hover);
  }

  .themed-select-option.selected {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .themed-select-option.selected.active {
    background: color-mix(in srgb, var(--accent) 20%, transparent);
  }

  .themed-select-option:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }

  .option-label {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .option-check {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }
</style>
