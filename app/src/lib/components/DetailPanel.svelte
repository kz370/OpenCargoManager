<script lang="ts">
  import type { Item, ProjectRecord, ProjectSettings } from '../types';
  import { formatBytes, formatRelativeTime, kindLabel } from '../format';
  import SafetyBadge from './SafetyBadge.svelte';
  import Icon from './Icon.svelte';
  import Toggle from './Toggle.svelte';
  import Checkbox from './Checkbox.svelte';

  let {
    project,
    projectSettings = null,
    selectedItemIds,
    onToggleItem,
    onSaveProjectSettings,
    onRescue,
    onOpenDebugProfile,
    onClose,
    drawer = false,
  }: {
    project: ProjectRecord | null;
    projectSettings?: ProjectSettings | null;
    selectedItemIds: Set<number>;
    onToggleItem: (item: Item) => void;
    onSaveProjectSettings?: (next: ProjectSettings) => Promise<void>;
    onRescue: (project: ProjectRecord) => void;
    onOpenDebugProfile?: (project: ProjectRecord) => void;
    onClose: () => void;
    drawer?: boolean;
  } = $props();

  let limitInput = $state('');

  $effect(() => {
    const gb = projectSettings?.sizeLimitGb;
    limitInput = gb !== null && gb !== undefined ? String(gb) : '';
  });

  function updatePin(neverClean: boolean) {
    if (!project || !onSaveProjectSettings) return;
    void onSaveProjectSettings({
      path: project.rootPath,
      neverClean,
      hidden: projectSettings?.hidden ?? false,
      excluded: projectSettings?.excluded ?? false,
      sizeLimitEnabled: projectSettings?.sizeLimitEnabled ?? null,
      sizeLimitGb: projectSettings?.sizeLimitGb ?? null,
    });
  }

  function updateLimitOverride(enabled: boolean) {
    if (!project || !onSaveProjectSettings) return;
    const parsed = parseFloat(limitInput);
    const gb = Number.isFinite(parsed) && parsed > 0 ? parsed : 10;
    limitInput = String(gb);
    void onSaveProjectSettings({
      path: project.rootPath,
      neverClean: projectSettings?.neverClean ?? false,
      hidden: projectSettings?.hidden ?? false,
      excluded: projectSettings?.excluded ?? false,
      sizeLimitEnabled: enabled,
      sizeLimitGb: enabled ? gb : projectSettings?.sizeLimitGb ?? null,
    });
  }

  function saveLimitValue() {
    if (!project || !onSaveProjectSettings) return;
    const parsed = parseFloat(limitInput);
    if (!Number.isFinite(parsed) || parsed <= 0) return;
    void onSaveProjectSettings({
      path: project.rootPath,
      neverClean: projectSettings?.neverClean ?? false,
      hidden: projectSettings?.hidden ?? false,
      excluded: projectSettings?.excluded ?? false,
      sizeLimitEnabled: true,
      sizeLimitGb: parsed,
    });
  }

  const sortedItems = $derived.by(() => {
    if (!project) return [];
    return [...project.items].sort((a, b) => {
      if (a.kind === 'incremental' && b.kind !== 'incremental') return 1;
      if (b.kind === 'incremental' && a.kind !== 'incremental') return -1;
      return b.bytes - a.bytes;
    });
  });

  function itemLabel(item: Item): string {
    if (item.kind === 'incremental') {
      const p = item.profile ?? 'build';
      return item.targetTriple ? `${item.targetTriple}/${p}/incremental` : `${p}/incremental`;
    }
    if (item.targetTriple && item.profile) return `${item.targetTriple}/${item.profile}`;
    if (item.profile) return item.profile;
    return kindLabel(item.kind);
  }
</script>

{#if drawer && project}
  <div class="drawer-backdrop" onclick={onClose} role="presentation"></div>
{/if}

<aside class={['detail', drawer && 'drawer']} aria-label="Project details">
  {#if !project}
    <div class="empty">
      <p class="muted">Select a project to inspect profiles, target triples, and artifacts.</p>
    </div>
  {:else}
    <div class="header">
      <div class="title-row">
        <h2 class="title" data-tooltip={project.name}>{project.name}</h2>
        <button type="button" class="btn btn-ghost btn-sm btn-icon-only" onclick={onClose} aria-label="Close detail panel">
          <Icon name="x" size={14} />
        </button>
      </div>
      <div class="total num">{formatBytes(project.totalBytes)}</div>
      <div class="tags">
        <SafetyBadge
          safety={project.safety}
          inUse={project.inUse}
          clean={!project.hasTarget && project.totalBytes === 0 && project.items.length === 0}
        />
        {#if project.isTauri || project.isWorkspace || project.isOrphan}
          <span class="tag-group">
            {#if project.isTauri}<span class="tag tag-tauri" data-tooltip="Tauri desktop app">Tauri</span>{/if}
            {#if project.isWorkspace}<span class="tag tag-ws" data-tooltip="Cargo workspace">Workspace</span>{/if}
            {#if project.isOrphan}<span class="tag tag-orphan" data-tooltip="Orphaned build output (no Cargo.toml)">Orphaned</span>{/if}
          </span>
        {/if}
      </div>
      <div class="meta muted">Last modified {formatRelativeTime(project.lastModified)}</div>
      {#if !project.isOrphan && onOpenDebugProfile}
        <button type="button" class="btn btn-sm" style="align-self: flex-start; margin-top: 4px;" onclick={() => onOpenDebugProfile(project)}>
          <Icon name="tools" size={13} />
          <span>Reduce debug size…</span>
        </button>
      {/if}
    </div>

    {#if project.inUse && project.inUseReason}
      <div class="callout callout-danger">
        <strong>Busy:</strong> {project.inUseReason}
      </div>
    {/if}

    {#if onSaveProjectSettings}
      <section class="section rules-section">
        <h3 class="section-title">Auto-clean rules</h3>
        <div class="rule-line">
          <div class="rule-line-text">
            <span class="rule-label">Never clean</span>
            <span class="muted small">Pinned by path across rescans</span>
          </div>
          <Toggle
            checked={projectSettings?.neverClean ?? false}
            ariaLabel="Pin {project.name} as never clean"
            onchange={updatePin}
          />
        </div>
        <div class="rule-line">
          <div class="rule-line-text">
            <span class="rule-label">Custom size limit</span>
            <span class="muted small">Override global default</span>
          </div>
          <Toggle
            checked={projectSettings?.sizeLimitEnabled ?? false}
            ariaLabel="Enable custom size limit for {project.name}"
            onchange={updateLimitOverride}
          />
        </div>
        {#if projectSettings?.sizeLimitEnabled}
          <div class="limit-row">
            <input
              type="number"
              min="0.5"
              step="0.5"
              class="input input-sm num limit-input"
              placeholder="GB"
              bind:value={limitInput}
              onkeydown={(e) => e.key === 'Enter' && saveLimitValue()}
            />
            <span class="muted small">GB</span>
            <button type="button" class="btn btn-sm" onclick={saveLimitValue}>
              <Icon name="check" size={13} />
              <span>Save</span>
            </button>
          </div>
        {/if}
      </section>
    {/if}

    <section class="section">
      <h3 class="section-title">Paths</h3>
      <div class="path-block">
        <span class="path-label muted">Target</span>
        <div class="mono path-val" data-tooltip={project.targetPath}>{project.targetPath}</div>
      </div>
      {#if !project.isOrphan}
        <div class="path-block">
          <span class="path-label muted">Project</span>
          <div class="mono path-val" data-tooltip={project.rootPath}>{project.rootPath}</div>
        </div>
      {/if}
      {#if project.sharedProjects.length > 1}
        <div class="callout callout-warn">
          <strong>Shared target</strong> used by {project.sharedProjects.length} projects:
          <ul class="shared-list">
            {#each project.sharedProjects as sp (sp)}
              <li class="mono">{sp}</li>
            {/each}
          </ul>
        </div>
      {/if}
    </section>

    <section class="section">
      <h3 class="section-title">Breakdown</h3>
      {#if sortedItems.length === 0}
        <p class="muted small">
          {project.hasTarget
            ? 'No deletable profile or incremental folders found.'
            : 'Clean project — no target build output on disk yet.'}
        </p>
      {:else}
        <div class="item-list">
          {#each sortedItems as item (item.id)}
            <div
              class={[
                'item-row',
                (item.safety === 'keep' || item.inUse) && 'disabled',
                selectedItemIds.has(item.id) && 'checked',
                item.kind === 'incremental' && 'indent',
              ]}
              data-tooltip={item.inUse
                ? item.inUseReason
                  ? `In use: ${item.inUseReason}`
                  : 'Currently in use by an active build or running executable.'
                : item.safety === 'keep'
                  ? 'Protected — never deletable.'
                  : undefined}
              onclick={() => {
                if (item.safety !== 'keep' && !item.inUse) onToggleItem(item);
              }}
              role="presentation"
            >
              <Checkbox
                checked={selectedItemIds.has(item.id)}
                disabled={item.safety === 'keep' || item.inUse}
                ariaLabel="Select {itemLabel(item)}"
                onchange={() => onToggleItem(item)}
              />
              <div class="item-info">
                <div class="item-top">
                  <span class="item-name mono">{itemLabel(item)}</span>
                  <span class="item-size num">{formatBytes(item.bytes)}</span>
                </div>
                <div class="item-bottom">
                  <SafetyBadge safety={item.safety} inUse={item.inUse} />
                </div>
                <div class="item-note muted">{item.note}</div>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>

    {#if project.artifacts.length > 0}
      <section class="section">
        <h3 class="section-title">Rescuable artifacts ({project.artifacts.length})</h3>
        <div class="artifact-list">
          {#each project.artifacts as art (art.path)}
            <div class="artifact-row">
              <span class="mono art-name" data-tooltip={art.path}>{art.name}</span>
              <span class="num muted">{formatBytes(art.bytes)}</span>
            </div>
          {/each}
        </div>
        <button type="button" class="btn btn-sm rescue-btn" onclick={() => onRescue(project)}>
          <Icon name="archive" size={14} />
          <span>Rescue {project.artifacts.length} {project.artifacts.length === 1 ? 'file' : 'files'}</span>
        </button>
      </section>
    {/if}
  {/if}
</aside>

<style>
  .drawer-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(15, 28, 31, 0.35);
    z-index: 40;
  }

  .detail {
    width: clamp(340px, 32vw, 420px);
    flex-shrink: 0;
    height: 100%;
    overflow-y: auto;
    background: var(--surface);
    border-left: 1px solid var(--glass-border);
    padding: var(--space-4);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .detail.drawer {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 50;
    width: min(440px, 94vw);
    box-shadow: var(--shadow-dialog);
  }

  .empty {
    margin: auto;
    text-align: center;
    padding: var(--space-6);
    font-size: var(--text-base);
  }

  .header {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-bottom: var(--space-3);
    border-bottom: 1px solid var(--line-subtle);
  }

  .title-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .title {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .total {
    font-size: var(--text-lg);
    font-weight: 600;
    text-align: left;
    letter-spacing: -0.02em;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
    align-items: center;
  }

  .meta {
    font-size: var(--text-sm);
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .path-block {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .path-label {
    font-size: var(--text-xs);
  }

  .path-val {
    word-break: break-all;
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
    border-radius: var(--radius-sm);
    padding: var(--space-1) var(--space-2);
  }

  .callout {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
    border: 1px solid transparent;
  }

  .callout-danger {
    background: var(--danger-soft);
    border-color: color-mix(in srgb, var(--danger) 30%, transparent);
    color: var(--danger);
  }

  .callout-warn {
    background: var(--warn-soft);
    border-color: color-mix(in srgb, var(--warn) 30%, transparent);
    color: var(--warn);
  }

  .shared-list {
    margin: var(--space-1) 0 0;
    padding-left: var(--space-4);
    word-break: break-all;
  }

  .item-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .item-row {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    border: 1px solid var(--line-subtle);
    background: var(--surface);
    cursor: pointer;
    transition: border-color 120ms ease, background-color 120ms ease;
  }

  .item-row.indent {
    margin-left: var(--space-3);
  }

  .item-row:hover:not(.disabled) {
    border-color: var(--line);
    background: var(--surface-alt);
  }

  .item-row.checked {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .item-row.disabled {
    opacity: 0.65;
    cursor: not-allowed;
  }

  .item-info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .item-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .item-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }

  .item-size {
    font-size: var(--text-sm);
    font-weight: 600;
  }

  .item-note {
    font-size: var(--text-sm);
    line-height: 1.35;
  }

  .artifact-list {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .artifact-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    font-size: var(--text-sm);
    padding: var(--space-1) var(--space-2);
    background: var(--surface-alt);
    border-radius: var(--radius-sm);
  }

  .art-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .rescue-btn {
    align-self: flex-start;
  }

  .rules-section {
    padding: var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
  }

  .rule-line {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
  }

  .rule-line-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .rule-label {
    font-size: var(--text-base);
    font-weight: 500;
  }

  .limit-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .limit-input {
    width: 84px;
    text-align: left;
  }
</style>
