<script lang="ts">
  import type { AutoCleanConfig, RuleReport } from '../types';
  import { api } from '../api';
  import { formatBytes, kindLabel } from '../format';
  import Icon from './Icon.svelte';
  import Toggle from './Toggle.svelte';

  let {
    config,
    invalidateVersion = 0,
    onSaveConfig,
    onPreviewItemIds,
  }: {
    config: AutoCleanConfig;
    invalidateVersion?: number;
    onSaveConfig: (next: AutoCleanConfig) => Promise<void>;
    onPreviewItemIds: (ids: number[]) => void;
  } = $props();

  let draft = $state<AutoCleanConfig>({
    enabled: false,
    staleDays: 30,
    minFreeGb: 20,
    includeRelease: false,
    idleMinutes: 30,
    sizeLimitEnabled: false,
    sizeLimitDefaultGb: 10,
  });
  let report = $state<RuleReport | null>(null);
  let loadingDryRun = $state(false);
  let saving = $state(false);
  let error = $state<string | null>(null);

  $effect(() => {
    draft = { ...config };
  });

  // Invalidate cached dry-run report only when underlying projects/scans change.
  let seenInvalidateVersion = 0;
  $effect(() => {
    if (invalidateVersion !== seenInvalidateVersion) {
      seenInvalidateVersion = invalidateVersion;
      report = null;
    }
  });

  async function saveAndEvaluate(next: AutoCleanConfig) {
    saving = true;
    error = null;
    try {
      const sanitized: AutoCleanConfig = {
        ...next,
        idleMinutes: Math.max(30, Number(next.idleMinutes) || 30),
        staleDays: Math.max(1, Number(next.staleDays) || 30),
        minFreeGb: Math.max(0, Number(next.minFreeGb) || 0),
        sizeLimitDefaultGb: Math.max(1, Number(next.sizeLimitDefaultGb) || 10),
      };
      await onSaveConfig(sanitized);
      await runDryRun();
    } catch (err) {
      error = String(err);
    } finally {
      saving = false;
    }
  }

  async function runDryRun() {
    loadingDryRun = true;
    error = null;
    try {
      report = await api.evaluateRules();
    } catch (err) {
      error = String(err);
    } finally {
      loadingDryRun = false;
    }
  }
</script>

<div class="page-shell">
  <div class="page-header-fixed">
    <div class="page-stack page-narrow">
      <div class="page-header card">
        <div class="page-header-main">
          <h1 class="page-title">Auto clean &amp; size limits</h1>
          <p class="page-sub">
            All automatic cleaning is off by default and routes through the same preview &amp; safety checks as manual cleaning.
          </p>
        </div>
        <span class="tt-wrap" data-tooltip={loadingDryRun ? 'Evaluating rules…' : undefined}>
          <button type="button" class="btn btn-primary" disabled={loadingDryRun} onclick={runDryRun}>
            <Icon name="eye" size={14} />
            <span>{loadingDryRun ? 'Checking…' : 'Dry-run rules'}</span>
          </button>
        </span>
      </div>
    </div>
  </div>

  <div class="page-body">
    <div class="page-stack page-narrow">

    {#if error}
      <div class="msg-error" role="alert">{error}</div>
    {/if}

    <div class="sheet">
    <section class="section">
      <div class="setting-row">
        <div class="setting-copy">
          <h2 class="sub-heading">Auto clean</h2>
          <p class="muted">Run cleanup rules periodically in the background when enabled. Only projects idle at least 30 minutes are eligible.</p>
        </div>
        <div class="toggle-wrap">
          <Toggle
            checked={draft.enabled}
            ariaLabel="Enable auto clean"
            onchange={(next) => {
              draft = { ...draft, enabled: next };
              void saveAndEvaluate(draft);
            }}
          />
          <span>{draft.enabled ? 'On' : 'Off'}</span>
        </div>
      </div>

      <div class="fields">
        <label class="field">
          <span class="field-label muted">Stale after (days)</span>
          <input
            type="number"
            min="1"
            max="365"
            class="input field-num"
            bind:value={draft.staleDays}
          />
        </label>

        <label class="field">
          <span class="field-label muted">Trigger if free disk below (GB)</span>
          <input
            type="number"
            min="0"
            max="2000"
            class="input field-num"
            bind:value={draft.minFreeGb}
          />
        </label>

        <label class="field">
          <span class="field-label muted">Minimum idle time (min)</span>
          <input
            type="number"
            min="30"
            max="1440"
            class="input field-num"
            bind:value={draft.idleMinutes}
          />
        </label>
      </div>

      <div class="setting-row border-top">
        <div class="setting-copy">
          <h3 class="row-heading">Include release output</h3>
          <p class="muted">Default scope is incremental data only. Opt in to allow cleaning release profiles and target triples.</p>
        </div>
        <div class="toggle-wrap">
          <Toggle
            checked={draft.includeRelease}
            ariaLabel="Include release output"
            onchange={(next) => {
              draft = { ...draft, includeRelease: next };
              void saveAndEvaluate(draft);
            }}
          />
          <span>{draft.includeRelease ? 'Allowed' : 'Protected'}</span>
        </div>
      </div>

      <div class="setting-row border-top">
        <div class="setting-copy">
          <h3 class="row-heading">Per-project size limit</h3>
          <p class="muted">When a project exceeds its limit, removes in order: incremental → older target triples → oldest profile. Stops as soon as it fits.</p>
        </div>
        <div class="toggle-wrap">
          <Toggle
            checked={draft.sizeLimitEnabled}
            ariaLabel="Enable global per-project size limit"
            onchange={(next) => {
              draft = { ...draft, sizeLimitEnabled: next };
              void saveAndEvaluate(draft);
            }}
          />
          <span>{draft.sizeLimitEnabled ? 'On' : 'Off'}</span>
        </div>
      </div>

      <div class="save-row">
        <label class="field inline-field">
          <span class="field-label muted">Default limit (GB)</span>
          <input
            type="number"
            min="1"
            max="500"
            class="input field-num inline-num"
            bind:value={draft.sizeLimitDefaultGb}
          />
        </label>
        <span class="tt-wrap" data-tooltip={saving ? 'Saving rule settings…' : undefined}>
          <button type="button" class="btn" disabled={saving} onclick={() => saveAndEvaluate(draft)}>
            <Icon name="check" size={14} />
            <span>{saving ? 'Saving…' : 'Save rules'}</span>
          </button>
        </span>
      </div>
    </section>

    {#if report}
      <section class="section">
        <div class="report-head">
          <div class="setting-copy">
            <h2 class="sub-heading">Dry-run preview</h2>
            <p class="muted">
              {report.candidates.length} candidate(s), <strong class="num">{formatBytes(report.totalBytes)}</strong> total ·
              {report.skipped.length} project(s) skipped
            </p>
          </div>
          {#if report.itemIds.length > 0}
            <button type="button" class="btn btn-primary btn-sm" onclick={() => onPreviewItemIds(report!.itemIds)}>
              <Icon name="trash" size={14} />
              <span>Preview removal</span>
            </button>
          {/if}
        </div>

        {#if report.warnings.length > 0}
          <div class="warnings">
            {#each report.warnings as w, i (i + w.message)}
              <div class="warn-row">
                <Icon name="alert" size={14} />
                <span>{w.message}</span>
              </div>
            {/each}
          </div>
        {/if}

        {#if report.candidates.length === 0}
          <div class="empty-state">
            <p class="empty-state-text">No items match the current rules right now.</p>
          </div>
        {:else}
          <div class="cand-list">
            {#each report.candidates as c (c.itemId + c.rule)}
              <div class="cand-row">
                <div class="cand-info">
                  <div class="cand-top">
                    <strong>{c.projectName}</strong>
                    <span class="tag tag-mono">{kindLabel(c.kind)}</span>
                    <span class="tag tag-accent">{c.rule}</span>
                  </div>
                  <div class="muted small">{c.reason}</div>
                  <div class="mono muted tiny cand-path">{c.path}</div>
                </div>
                <span class="num cand-size">{formatBytes(c.bytes)}</span>
              </div>
            {/each}
          </div>
        {/if}

        {#if report.skipped.length > 0}
          <div class="skipped-box">
            <h3 class="section-title">Skipped projects ({report.skipped.length})</h3>
            {#each report.skipped as s (s.projectId + s.reason)}
              <div class="skip-row small">
                <strong>{s.projectName}</strong>
                <span class="muted"> — {s.reason}</span>
              </div>
            {/each}
          </div>
        {/if}
      </section>
    {/if}

    <section class="section cli-hint">
      <div>
        <h3 class="row-heading">Task Scheduler / cron</h3>
        <p class="muted">
          Run the exact same rule engine headless with <code class="inline-code">ocmc auto --dry-run</code> or <code class="inline-code">ocmc auto</code>.
        </p>
      </div>
    </section>
    </div>
    </div>
  </div>
</div>

<style>
  .section {
    padding: var(--space-4) var(--space-5);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  .sub-heading {
    margin: 0;
    font-size: var(--text-md);
    font-weight: 600;
  }

  .row-heading {
    margin: 0;
    font-size: var(--text-base);
    font-weight: 600;
  }

  .setting-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-4);
    flex-wrap: wrap;
  }

  .setting-copy {
    flex: 1;
    min-width: 220px;
  }

  .setting-row p {
    margin: 2px 0 0;
    font-size: var(--text-base);
    max-width: 58ch;
  }

  .border-top {
    padding-top: var(--space-3);
    border-top: 1px solid var(--line-subtle);
  }

  .toggle-wrap {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    font-size: var(--text-base);
    font-weight: 500;
    white-space: nowrap;
  }

  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: var(--space-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-size: var(--text-sm);
    font-weight: 500;
  }

  .field-num {
    font-variant-numeric: tabular-nums;
    text-align: left;
  }

  .inline-field {
    flex-direction: row;
    align-items: center;
    gap: var(--space-2);
  }

  .inline-num {
    width: 96px;
  }

  .save-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
    padding-top: var(--space-1);
  }

  .report-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    flex-wrap: wrap;
  }

  .report-head p {
    margin: 2px 0 0;
    font-size: var(--text-base);
  }

  .warnings {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .warn-row {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--warn);
    font-size: var(--text-sm);
  }

  .cand-list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .cand-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--surface-alt);
    border: 1px solid var(--line-subtle);
  }

  .cand-info {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .cand-top {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
  }

  .cand-path {
    word-break: break-all;
  }

  .cand-size {
    font-weight: 600;
    font-size: var(--text-base);
    flex-shrink: 0;
  }

  .skipped-box {
    padding-top: var(--space-3);
    border-top: 1px solid var(--line-subtle);
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  .cli-hint p {
    margin: var(--space-1) 0 0;
    font-size: var(--text-base);
  }

  .msg-error {
    padding: var(--space-2) var(--space-3);
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    color: var(--danger);
    font-size: var(--text-base);
  }
</style>
