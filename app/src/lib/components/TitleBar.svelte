<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';

  let { title = 'OpenCargoManager' }: { title?: string } = $props();

  let maximized = $state(false);
  let unlistenResize: (() => void) | null = null;
  const appWindow = getCurrentWindow();

  async function syncMaximized() {
    try {
      maximized = await appWindow.isMaximized();
    } catch {
      // Ignore outside Tauri
    }
  }

  onMount(async () => {
    await syncMaximized();
    try {
      unlistenResize = await appWindow.onResized(() => {
        void syncMaximized();
      });
    } catch {
      // Ignore outside Tauri
    }
  });

  onDestroy(() => {
    if (unlistenResize) unlistenResize();
  });
</script>

<div class="titlebar glass-chrome" data-tauri-drag-region role="presentation">
  <div class="tb-brand" data-tauri-drag-region>
    <div class="tb-mark" aria-hidden="true">
      <span style="background: var(--seg-build); flex: 3;"></span>
      <span style="background: var(--seg-registry); flex: 2;"></span>
      <span style="background: var(--seg-git); flex: 1;"></span>
    </div>
    <span class="tb-title" data-tauri-drag-region>{title}</span>
  </div>

  <div class="tb-controls">
    <button
      type="button"
      class="tb-btn"
      aria-label="Minimize window"
      data-tooltip="Minimize"
      onclick={() => void appWindow.minimize()}
    >
      <svg viewBox="0 0 12 12" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.2">
        <path d="M1.5 6h9" />
      </svg>
    </button>
    <button
      type="button"
      class="tb-btn"
      aria-label={maximized ? 'Restore window' : 'Maximize window'}
      data-tooltip={maximized ? 'Restore' : 'Maximize'}
      onclick={() => void appWindow.toggleMaximize()}
    >
      {#if maximized}
        <svg viewBox="0 0 12 12" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.15">
          <rect x="2" y="3.5" width="6.5" height="6.5" rx="0.5" />
          <path d="M3.8 3.5V2.2h6v6H8.5" />
        </svg>
      {:else}
        <svg viewBox="0 0 12 12" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.15">
          <rect x="2" y="2" width="8" height="8" rx="0.5" />
        </svg>
      {/if}
    </button>
    <button
      type="button"
      class="tb-btn tb-close"
      aria-label="Close window"
      data-tooltip="Close"
      onclick={() => void appWindow.close()}
    >
      <svg viewBox="0 0 12 12" width="11" height="11" fill="none" stroke="currentColor" stroke-width="1.25">
        <path d="M2.2 2.2l7.6 7.6M9.8 2.2l-7.6 7.6" />
      </svg>
    </button>
  </div>
</div>

<style>
  .titlebar {
    height: 36px;
    flex-shrink: 0;
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-bottom: 1px solid var(--glass-border);
    user-select: none;
    -webkit-user-select: none;
    z-index: 200;
  }

  .tb-brand {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-left: 14px;
    min-width: 0;
  }

  .tb-mark {
    width: 20px;
    height: 11px;
    display: flex;
    border-radius: 3px;
    overflow: hidden;
    gap: 1px;
    flex-shrink: 0;
    border: 1px solid var(--line);
  }

  .tb-title {
    font-size: var(--text-sm);
    font-weight: 600;
    color: var(--text);
    opacity: 0.86;
    letter-spacing: -0.01em;
    white-space: nowrap;
  }

  .tb-controls {
    display: flex;
    height: 100%;
    align-items: stretch;
  }

  .tb-btn {
    width: 44px;
    height: 100%;
    border: 0;
    background: transparent;
    color: var(--muted);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background-color 100ms ease, color 100ms ease;
  }

  .tb-btn:hover {
    background: var(--surface-alt);
    color: var(--text);
  }

  .tb-close:hover {
    background: var(--danger);
    color: #FFFFFF;
  }
</style>
