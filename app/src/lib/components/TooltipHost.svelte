<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { fade, scale } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { reducedMotion } from '../motion';

  const VIEWPORT_MARGIN = 8;
  const TITLEBAR_SAFE_TOP = 42;
  const GAP = 8;
  const SHOW_DELAY_MS = 180;

  let text = $state('');
  let visible = $state(false);
  let coords = $state<{ x: number; y: number; origin: string }>({ x: -9999, y: -9999, origin: 'bottom center' });
  let tooltipEl = $state<HTMLDivElement | null>(null);

  let activeTarget: Element | null = null;
  let showTimer: ReturnType<typeof setTimeout> | null = null;
  let lastHideAt = 0;

  function clearTimer() {
    if (showTimer) {
      clearTimeout(showTimer);
      showTimer = null;
    }
  }

  function hide(recordTime = false) {
    clearTimer();
    activeTarget = null;
    if (visible) {
      visible = false;
      if (recordTime) lastHideAt = performance.now();
    }
    text = '';
  }

  function getTooltipEl(node: EventTarget | null): { el: Element; text: string } | null {
    if (!(node instanceof Element)) return null;
    const el = node.closest('[data-tooltip]');
    if (!el) return null;
    const val = el.getAttribute('data-tooltip')?.trim() ?? '';
    if (!val) return null;
    return { el, text: val };
  }

  async function positionFor(target: Element) {
    if (!target.isConnected) {
      hide();
      return;
    }
    const rect = target.getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) {
      hide();
      return;
    }

    await tick();
    const tip = tooltipEl;
    if (!tip || activeTarget !== target) return;

    const tipRect = tip.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;

    const clampX = (val: number) =>
      Math.max(VIEWPORT_MARGIN, Math.min(Math.max(VIEWPORT_MARGIN, vw - tipRect.width - VIEWPORT_MARGIN), val));
    const clampY = (val: number) =>
      Math.max(VIEWPORT_MARGIN, Math.min(Math.max(VIEWPORT_MARGIN, vh - tipRect.height - VIEWPORT_MARGIN), val));

    const inMenu = target.closest('.ctx-menu, .ctx-submenu') !== null;

    if (inMenu) {
      // Prefer placing tooltip beside the menu item so it never hides sibling items.
      const fitsRight = rect.right + GAP + tipRect.width <= vw - VIEWPORT_MARGIN;
      const fitsLeft = rect.left - GAP - tipRect.width >= VIEWPORT_MARGIN;
      let x = rect.right + GAP;
      let origin = 'left center';
      if (!fitsRight && fitsLeft) {
        x = rect.left - GAP - tipRect.width;
        origin = 'right center';
      } else if (!fitsRight) {
        x = clampX(rect.left);
        const above = rect.top - GAP - tipRect.height >= TITLEBAR_SAFE_TOP;
        const y = clampY(above ? rect.top - GAP - tipRect.height : rect.bottom + GAP);
        coords = { x, y, origin: above ? 'bottom center' : 'top center' };
        return;
      }
      const centeredY = rect.top + (rect.height - tipRect.height) / 2;
      const y = clampY(centeredY);
      coords = { x: clampX(x), y, origin };
      return;
    }

    const centeredX = rect.left + (rect.width - tipRect.width) / 2;
    const x = clampX(centeredX);
    const spaceAbove = rect.top - GAP - TITLEBAR_SAFE_TOP;
    const spaceBelow = vh - VIEWPORT_MARGIN - (rect.bottom + GAP);
    const preferTop =
      spaceAbove >= tipRect.height || (spaceAbove >= spaceBelow && rect.top - GAP - tipRect.height >= VIEWPORT_MARGIN);
    const rawY = preferTop ? rect.top - GAP - tipRect.height : rect.bottom + GAP;
    const y = clampY(rawY);
    coords = { x, y, origin: preferTop ? 'bottom center' : 'top center' };
  }

  function showFor(target: Element, value: string, instant: boolean) {
    clearTimer();
    activeTarget = target;
    text = value;

    const trigger = () => {
      if (activeTarget !== target || !target.isConnected) {
        hide();
        return;
      }
      visible = true;
      void positionFor(target);
    };

    if (instant || visible || performance.now() - lastHideAt < 280) {
      trigger();
    } else {
      showTimer = setTimeout(trigger, SHOW_DELAY_MS);
    }
  }

  function onPointerOver(e: PointerEvent) {
    const hit = getTooltipEl(e.target);
    if (!hit) {
      if (activeTarget) hide(true);
      return;
    }
    if (hit.el === activeTarget && hit.text === text && visible) return;
    showFor(hit.el, hit.text, false);
  }

  function onPointerOut(e: PointerEvent) {
    if (!activeTarget) return;
    const next = getTooltipEl(e.relatedTarget);
    if (next && next.el === activeTarget) return;
    hide(true);
  }

  function onFocusIn(e: FocusEvent) {
    const hit = getTooltipEl(e.target);
    if (!hit) return;
    // Only show on keyboard focus (focus-visible) so mouse clicks don't leave sticky tooltips.
    if (e.target instanceof Element && !e.target.matches(':focus-visible')) return;
    showFor(hit.el, hit.text, true);
  }

  function onFocusOut() {
    if (activeTarget) hide();
  }

  function onDismiss() {
    hide();
  }

  let observer: MutationObserver | null = null;

  onMount(() => {
    window.addEventListener('pointerover', onPointerOver, true);
    window.addEventListener('pointerout', onPointerOut, true);
    window.addEventListener('pointerdown', onDismiss, true);
    window.addEventListener('focusin', onFocusIn, true);
    window.addEventListener('focusout', onFocusOut, true);
    window.addEventListener('scroll', onDismiss, true);
    window.addEventListener('resize', onDismiss);
    window.addEventListener('keydown', onDismiss, true);

    observer = new MutationObserver(() => {
      if (activeTarget && !activeTarget.isConnected) {
        hide();
      } else if (activeTarget && visible) {
        const latest = activeTarget.getAttribute('data-tooltip')?.trim() ?? '';
        if (!latest) {
          hide();
        } else if (latest !== text) {
          text = latest;
          void positionFor(activeTarget);
        }
      }
    });
    observer.observe(document.body, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['data-tooltip'],
    });
  });

  onDestroy(() => {
    clearTimer();
    observer?.disconnect();
    window.removeEventListener('pointerover', onPointerOver, true);
    window.removeEventListener('pointerout', onPointerOut, true);
    window.removeEventListener('pointerdown', onDismiss, true);
    window.removeEventListener('focusin', onFocusIn, true);
    window.removeEventListener('focusout', onFocusOut, true);
    window.removeEventListener('scroll', onDismiss, true);
    window.removeEventListener('resize', onDismiss);
    window.removeEventListener('keydown', onDismiss, true);
  });
</script>

{#if visible && text}
  <div
    bind:this={tooltipEl}
    class="ocm-tooltip"
    role="tooltip"
    style="left: {coords.x}px; top: {coords.y}px; transform-origin: {coords.origin};"
    in:scale={{ duration: reducedMotion() ? 0 : 110, start: 0.94, opacity: 0, easing: cubicOut }}
    out:fade={{ duration: reducedMotion() ? 0 : 80 }}
  >
    {text}
  </div>
{/if}

<style>
  .ocm-tooltip {
    position: fixed;
    z-index: 600;
    pointer-events: none;
    max-width: min(300px, calc(100vw - 16px));
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--tooltip-bg);
    color: var(--tooltip-fg);
    border: 1px solid var(--tooltip-border);
    box-shadow: var(--tooltip-shadow);
    font-family: var(--font-sans);
    font-size: var(--text-sm);
    font-weight: 500;
    line-height: 1.38;
    letter-spacing: -0.005em;
    white-space: pre-line;
    overflow-wrap: anywhere;
    user-select: none;
  }
</style>
