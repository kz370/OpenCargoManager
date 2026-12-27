<script lang="ts">
  let {
    checked = false,
    indeterminate = false,
    disabled = false,
    ariaLabel,
    title,
    onchange,
    onclick,
  }: {
    checked?: boolean;
    indeterminate?: boolean;
    disabled?: boolean;
    ariaLabel?: string;
    title?: string;
    onchange?: (next: boolean) => void;
    onclick?: (e: MouseEvent) => void;
  } = $props();

  function handleChange(e: Event) {
    e.stopPropagation();
    if (disabled) return;
    onchange?.((e.currentTarget as HTMLInputElement).checked);
  }
</script>

<input
  type="checkbox"
  class="cb"
  {checked}
  {indeterminate}
  {disabled}
  aria-label={ariaLabel}
  {title}
  onchange={handleChange}
  onclick={(e) => {
    e.stopPropagation();
    onclick?.(e);
  }}
/>

<style>
  .cb {
    appearance: none;
    -webkit-appearance: none;
    width: 16px;
    height: 16px;
    flex-shrink: 0;
    margin: 0;
    border-radius: var(--radius-xs);
    border: 1.5px solid color-mix(in srgb, var(--text) 32%, transparent);
    background: var(--surface-solid);
    cursor: pointer;
    display: inline-grid;
    place-content: center;
    vertical-align: middle;
    transition: background-color 120ms ease, border-color 120ms ease, box-shadow 120ms ease;
  }

  :global([data-theme='dark']) .cb {
    background: rgba(11, 21, 24, 0.55);
    border-color: color-mix(in srgb, var(--text) 34%, transparent);
  }

  .cb:hover:not(:disabled) {
    border-color: var(--accent);
  }

  .cb:checked,
  .cb:indeterminate {
    background: var(--accent);
    border-color: var(--accent);
  }

  .cb:checked::after {
    content: '';
    width: 9px;
    height: 5px;
    border-left: 2px solid var(--on-accent);
    border-bottom: 2px solid var(--on-accent);
    transform: rotate(-45deg) translate(0.5px, -0.5px);
  }

  .cb:indeterminate::after {
    content: '';
    width: 8px;
    height: 2px;
    border-radius: var(--radius-pill);
    background: var(--on-accent);
  }

  .cb:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .cb:focus-visible {
    outline: none;
    box-shadow: 0 0 0 3px var(--accent-ring);
  }
</style>
