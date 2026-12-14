<script>
  import { onDestroy } from 'svelte';
  import { LEDGER_INPUT_DEBOUNCE_MS, RANGE_PRESETS, resolveRangePreset } from '../../src/lib/stats/tradeAnalytics.ts';

  let { preset, start, end, reversed, onChange } = $props();
  const labels = {
    all: 'Tout', '30d': '30 jours', '90d': '90 jours', '365d': '12 mois',
    ytd: 'Cette année', lastYear: 'An dernier', custom: 'Personnalisée',
  };
  const current = $derived(typeof preset === 'number' ? preset + 'd' : preset);
  let from = $derived(start);
  let to = $derived(end);
  let timer;

  function cancel() {
    clearTimeout(timer);
    timer = undefined;
  }

  function pick(key) {
    cancel();
    // An override to a writable derived survives when a preset restores the
    // same committed dates. Reset both draft values even in that case.
    const bounds = resolveRangePreset(key, new Date(), { from: start, to: end });
    from = bounds.from ?? '';
    to = bounds.to ?? '';
    onChange(/^\d+d$/.test(key) ? Number.parseInt(key, 10) : key, { from, to });
  }

  function schedule() {
    cancel();
    timer = setTimeout(() => onChange('custom', { from, to }), LEDGER_INPUT_DEBOUNCE_MS);
  }

  onDestroy(cancel);
</script>

<div class="trade-range-presets" role="group" aria-label="Période" data-analysis-range data-analysis-range-current={current}>
  <span>Période</span>
  {#each RANGE_PRESETS as key (key)}
    <span data-analysis-range-preset={key}><button type="button" aria-pressed={current === key}
      onclick={() => pick(key)}>{labels[key]}</button></span>
  {/each}
  <label data-analysis-range-from>Du
    <input id="history-start" type="date" bind:value={from} oninput={schedule}
      aria-invalid={reversed} aria-describedby={reversed ? 'history-date-error' : undefined}>
  </label>
  <label data-analysis-range-to>Au
    <input id="history-end" type="date" bind:value={to} oninput={schedule}
      aria-invalid={reversed} aria-describedby={reversed ? 'history-date-error' : undefined}>
  </label>
</div>

<style>
  .trade-range-presets, label { display: flex; align-items: center; gap: .5rem; color: var(--muted); font-size: var(--type-small); line-height: 1rem; }
  .trade-range-presets { flex-wrap: wrap; margin-block: .75rem; }
  span:first-child { text-transform: uppercase; letter-spacing: .025em; }
  label { min-width: 0; gap: .375rem; }
  button, input { border: 1px solid var(--border); border-radius: .375rem; font-size: inherit; line-height: inherit; }
  button { height: 1.5rem; padding: 0 .5rem; white-space: nowrap; background: var(--panel); color: var(--muted); }
  button[aria-pressed=true], button:hover { color: var(--accent); border-color: var(--accent); }
  button[aria-pressed=true] { font-weight: 600; background: color-mix(in srgb, var(--accent) 18%, transparent); }
  input { min-width: 0; padding: .125rem .375rem; background: var(--control); }
  input[aria-invalid=true] { border-color: var(--electron-danger); }
</style>
