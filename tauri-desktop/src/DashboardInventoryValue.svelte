<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { inventoryValue } from './inventoryValue.js';

  let { showSettings, children } = $props();
  const scopeKey = 'wfhelper-dashboard-inventory-value-scope';
  const number = new Intl.NumberFormat('fr-FR');
  let scope = $state('prime');
  let report = $state.raw(null);
  let warning = $state('');
  let busy = $state(false);
  let closed = false;
  let measured = $state(0);
  let expiryTimer;
  const totals = $derived(report
    ? inventoryValue(report.stocks, report.items, scope, 0, report.received, measured)
    : null);

  function chooseScope(event) {
    scope = event.currentTarget.value;
    try { localStorage.setItem(scopeKey, scope); } catch {}
  }

  function trackExpiry() {
    clearTimeout(expiryTimer);
    measured = performance.now();
    const next = Object.values(report.items).reduce((next, item) => {
      const expiration = report.received + item.ttl_ms;
      return expiration > measured ? Math.min(next, expiration) : next;
    }, Infinity);
    if (Number.isFinite(next)) expiryTimer = setTimeout(trackExpiry, Math.max(1, next - measured));
  }

  export async function refresh() {
    if (busy) return;
    busy = true;
    const received = performance.now();
    try {
      const result = await invoke('inventory_market_values', { refresh: false, includeStock: true });
      if (closed) return;
      report = {
        stocks: (result.stocks ?? []).map(row => ({ ...row, quantity: BigInt(row.quantity) })),
        items: result.items,
        received,
      };
      trackExpiry();
      warning = result.warning ?? '';
    } catch (reason) {
      if (!closed) warning = String(reason);
    } finally { busy = false; }
  }

  onMount(() => {
    try { if (localStorage.getItem(scopeKey) === 'tradable') scope = 'tradable'; } catch {}
    void refresh();
    const timer = setInterval(() => { if (!document.hidden) void refresh(); }, 30_000);
    return () => { closed = true; clearInterval(timer); clearTimeout(expiryTimer); };
  });
</script>

<article class="inventory-value-widget">
  {#if showSettings}
    <label for="dashboard-stock-value-scope">Périmètre de la valeur du stock</label>
    <select id="dashboard-stock-value-scope" value={scope} onchange={chooseScope}>
      <option value="prime">Pièces Prime</option>
      <option value="tradable">Objets répertoriés au Marché</option>
    </select>
  {/if}
  {#if warning}<p class="notice" role="status">{warning}</p>{/if}
  {#if totals?.counted}
    <dl>
      <div>
        <dt>Platine</dt>
        <dd>{totals.platinumUnknown === totals.counted ? 'Inconnu' : (totals.platinumUnknown ? 'Au moins ' : '') + number.format(totals.platinum)}</dd>
      </div>
      <div>
        <dt>Ducats</dt>
        <dd>{totals.ducatsUnknown && !totals.ducats ? 'Inconnus' : (totals.ducatsUnknown ? 'Au moins ' : '') + number.format(totals.ducats)}</dd>
      </div>
    </dl>
    {#if totals.platinumUnknown}<p>{number.format(totals.platinumUnknown)} sans prix en platine</p>{/if}
    {#if totals.ducatsUnknown}<p>{number.format(totals.ducatsUnknown)} sans valeur en ducats</p>{/if}
  {:else if busy}
    <p>Lecture du stock et des cotations…</p>
  {:else}
    {@render children()}
  {/if}
</article>

<style>
  .inventory-value-widget dl { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .6rem; }
  .inventory-value-widget dd { margin: .2rem 0 0; font-size: 1.15rem; font-weight: 650; }
  .inventory-value-widget label { display: block; margin-block-end: .3rem; }
</style>
