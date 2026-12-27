/**
 * Shared transition timings that respect `prefers-reduced-motion: reduce`.
 */
export function reducedMotion(): boolean {
  if (typeof window === 'undefined' || !window.matchMedia) return false;
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

export function modalBackdropDuration(): number {
  return reducedMotion() ? 0 : 150;
}

export function modalInParams() {
  return reducedMotion()
    ? { duration: 0, start: 1, opacity: 1 }
    : { duration: 190, start: 0.93, opacity: 0 };
}

export function modalOutParams() {
  return reducedMotion()
    ? { duration: 0, start: 1, opacity: 1 }
    : { duration: 135, start: 0.95, opacity: 0 };
}
