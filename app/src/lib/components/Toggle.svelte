<script lang="ts">
  let {
    checked = false,
    indeterminate = false,
    disabled = false,
    ariaLabel,
    onchange,
  }: {
    checked?: boolean;
    indeterminate?: boolean;
    disabled?: boolean;
    ariaLabel?: string;
    onchange?: (next: boolean) => void;
  } = $props();

  function toggle(e: MouseEvent) {
    e.stopPropagation();
    if (disabled) return;
    onchange?.(!checked);
  }
</script>

<button
  type="button"
  role="switch"
  aria-checked={indeterminate ? 'mixed' : checked}
  aria-label={ariaLabel}
  {disabled}
  class={['toggle', checked && 'on', indeterminate && !checked && 'mixed']}
  onclick={toggle}
>
  <span class="thumb" aria-hidden="true"></span>
</button>

<style>
  .toggle {
    position: relative;
    width: 34px;
    height: 20px;
    flex-shrink: 0;
    padding: 0;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--surface-alt);
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.08);
    cursor: pointer;
    transition: background-color 150ms ease, border-color 150ms ease;
    display: inline-flex;
    align-items: center;
  }

  .toggle:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--text) 24%, transparent);
  }

  .toggle.on {
    background: var(--accent);
    border-color: color-mix(in srgb, var(--accent) 88%, black);
    box-shadow: inset 0 1px 1px rgba(0, 0, 0, 0.12);
  }

  .toggle.mixed {
    background: color-mix(in srgb, var(--accent) 32%, var(--surface-alt));
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }

  .toggle:disabled {
    opacity: 0.42;
    cursor: not-allowed;
  }

  .thumb {
    position: absolute;
    left: 2px;
    width: 14px;
    height: 14px;
    border-radius: 999px;
    background: #FFFFFF;
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.2);
    transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1), width 120ms ease;
  }

  .toggle.on .thumb {
    transform: translateX(14px);
  }

  .toggle.mixed .thumb {
    transform: translateX(7px);
    width: 14px;
    height: 4px;
    border-radius: 999px;
  }

  :global([data-theme='dark']) .toggle.on .thumb {
    background: #0B181A;
  }
</style>
