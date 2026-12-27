const FOCUSABLE_SELECTOR = [
  'button:not([disabled])',
  '[href]',
  'input:not([disabled])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  '[tabindex]:not([tabindex="-1"])',
].join(',');

/**
 * Svelte 5 attachment (`{@attach focusTrap}`) that traps keyboard focus inside a modal dialog,
 * moves initial focus to `[data-focus-initial]` (usually Cancel),
 * and restores focus to the trigger element when closed.
 */
export function focusTrap(node: HTMLElement): () => void {
  const previous = document.activeElement instanceof HTMLElement ? document.activeElement : null;

  function getFocusable(): HTMLElement[] {
    return Array.from(node.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR)).filter(
      (el) => el.offsetParent !== null || el === document.activeElement
    );
  }

  const initial =
    node.querySelector<HTMLElement>('[data-focus-initial]:not([disabled])') ??
    getFocusable()[0] ??
    node;

  requestAnimationFrame(() => {
    initial.focus({ preventScroll: true });
  });

  function onKeydown(e: KeyboardEvent) {
    if (e.key !== 'Tab') return;
    const focusables = getFocusable();
    if (focusables.length === 0) {
      e.preventDefault();
      node.focus();
      return;
    }
    const first = focusables[0];
    const last = focusables[focusables.length - 1];
    const active = document.activeElement;

    if (e.shiftKey) {
      if (active === first || !node.contains(active)) {
        e.preventDefault();
        last.focus();
      }
    } else if (active === last || !node.contains(active)) {
      e.preventDefault();
      first.focus();
    }
  }

  node.addEventListener('keydown', onKeydown);

  return () => {
    node.removeEventListener('keydown', onKeydown);
    if (previous && document.contains(previous)) {
      requestAnimationFrame(() => previous.focus({ preventScroll: true }));
    }
  };
}
