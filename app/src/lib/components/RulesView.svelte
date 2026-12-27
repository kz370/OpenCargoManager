<script lang="ts">
  import type { AutoCleanConfig, RuleReport } from '../types';
  import { api } from '../api';
  import { formatBytes, kindLabel } from '../format';
  import Icon from './Icon.svelte';
  import Toggle from './Toggle.svelte';

  let {
    config,
    onSaveConfig,
    onPreviewItemIds,
  }: {
    config: AutoCleanConfig;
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

<div class="rules-view">
  <div class="header card">
    <div>
      <h1>Auto clean &amp; size limits</h1>
      <p class="muted sub">
        All automatic cleaning is off by default and routes through the same preview &amp; safety checks as manual cleaning.
      </p>
    </div>
    <button type="button" class="btn btn-primary" disabled={loadingDryRun} onclick={runDryRun}>
      <Icon name="eye" size={14} />
      <span>{loadingDryRun ? 'Checking…' : 'Dry-run rules'}</span>
    </button>
  </div>

  {#if error}
    <div class="msg-error">{error}</div>
  {/if}

  <section class="card section">
    <div class="setting-row">
      <div>
        <h2>Auto clean</h2>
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
          class="input num"
          bind:value={draft.staleDays}
        />
      </label>

      <label class="field">
        <span class="field-label muted">Trigger if free disk below (GB)</span>
        <input
          type="number"
          min="0"
          max="2000"
          class="input num"
          bind:value={draft.minFreeGb}
        />
      </label>

      <label class="field">
        <span class="field-label muted">Minimum idle time (min)</span>
        <input
          type="number"
          min="30"
          max="1440"
          class="input num"
          bind:value={draft.idleMinutes}
        />
      </label>
    </div>

    <div class="setting-row border-top">
      <div>
        <h3>Include release output</h3>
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
      <div>
        <h3>Per-project size limit</h3>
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
          class="input num"
          bind:value={draft.sizeLimitDefaultGb}
        />
      </label>
      <button type="button" class="btn" disabled={saving} onclick={() => saveAndEvaluate(draft)}>
        <Icon name="check" size={14} />
        <span>{saving ? 'Saving…' : 'Save rules'}</span>
      </button>
    </div>
  </section>

  {#if report}
    <section class="card section">
      <div class="report-head">
        <div>
          <h2>Dry-run preview</h2>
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
        <div class="empty-line muted">No items match the current rules right now.</div>
      {:else}
        <div class="cand-list">
          {#each report.candidates as c (c.itemId + c.rule)}
            <div class="cand-row">
              <div class="cand-info">
                <div class="cand-top">
                  <strong>{c.projectName}</strong>
                  <span class="chip mono">{kindLabel(c.kind)}</span>
                  <span class="chip rule-chip">{c.rule}</span>
                </div>
                <div class="muted small">{c.reason}</div>
                <div class="mono muted tiny">{c.path}</div>
              </div>
              <span class="num cand-size">{formatBytes(c.bytes)}</span>
            </div>
          {/each}
        </div>
      {/if}

      {#if report.skipped.length > 0}
        <div class="skipped-box">
          <h3 class="skip-title muted">Skipped projects ({report.skipped.length})</h3>
          {#each report.skipped as s (s.projectId + s.reason)}
            <div class="skip-row">
              <strong class="small">{s.projectName}</strong>
              <span class="muted small">— {s.reason}</span>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  {/if}

  <section class="card section cli-hint">
    <div>
      <h3>Task Scheduler / cron</h3>
      <p class="muted">Run the exact same rule engine headless with <code>ocm auto --dry-run</code> or <code>ocm auto</code>.</p>
    </div>
  </section>
</div>

<style>
  .rules-view {
    padding: 20px;
    overflow-y: auto;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 880px;
  }

  .header {
    padding: 18px 20px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  h2 {
    margin: 0;
    font-size: 15.5px;
    font-weight: 600;
  }

  h3 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }

  .sub {
    margin: 4px 0 0;
    font-size: 13px;
  }

  .section {
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .setting-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }

  .setting-row p {
    margin: 2px 0 0;
    font-size: 13px;
    max-width: 58ch;
  }

  .border-top {
    padding-top: 14px;
    border-top: 1px solid var(--line-subtle);
  }

  .toggle-wrap {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 500;
    white-space: nowrap;
  }

  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 12px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .field-label {
    font-size: 12px;
    font-weight: 500;
  }

  .inline-field {
    flex-direction: row;
    align-items: center;
    gap: 10px;
  }

  .inline-field .input {
    width: 96px;
  }

  .save-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    padding-top: 4px;
  }

  .report-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .report-head p {
    margin: 2px 0 0;
    font-size: 13px;
  }

  .warnings {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .warn-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--warn);
    font-size: 12.5px;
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
    gap: 12px;
    padding: 10px 12px;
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

  .chip {
    font-size: 11px;
    padding: 1px 6px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--muted);
  }

  .rule-chip {
    color: var(--accent);
    background: var(--accent-soft);
    border-color: color-mix(in srgb, var(--accent) 22%, transparent);
  }

  .cand-size {
    font-weight: 600;
    font-size: 13px;
  }

  .skipped-box {
    padding-top: 10px;
    border-top: 1px solid var(--line-subtle);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .skip-title {
    margin: 0 0 2px;
    font-size: 12px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .skip-row {
    font-size: 12.5px;
  }

  .cli-hint code {
    font-family: var(--font-mono);
    font-size: 12px;
    background: var(--surface-alt);
    padding: 1px 5px;
    border-radius: 4px;
    border: 1px solid var(--line-subtle);
  }

  .cli-hint p {
    margin: 4px 0 0;
    font-size: 13px;
  }

  .small {
    font-size: 12.5px;
  }

  .tiny {
    font-size: 11px;
    word-break: break-all;
  }

  .empty-line {
    font-size: 13px;
  }

  .msg-error {
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    color: var(--danger);
    font-size: 13px;
  }
</style>
