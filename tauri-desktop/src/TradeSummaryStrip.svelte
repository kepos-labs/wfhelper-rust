<script>
  // Electron AnalysisSummary + SummaryStrip (grid), with exact ledger amounts.
  let { totals, activeDays, transactions, basis, best, display, displayTradeCents, displayVariation } = $props();

  // Electron divides by matched revenue. Keep the ratio in signed tenths
  // of a percent, even for ledger amounts beyond Number.MAX_SAFE_INTEGER.
  const marginRate = $derived.by(() => {
    if (basis?.margin == null || basis.revenue <= 0n) return null;
    const magnitude = basis.margin < 0n ? -basis.margin : basis.margin;
    const rounded = (magnitude * 1000n + basis.revenue / 2n) / basis.revenue;
    return basis.margin < 0n ? -rounded : rounded;
  });

  function quantity(value, singular, plural) {
    return display(value) + ' ' + (value === 1 || value === 1n ? singular : plural);
  }

  const bestName = $derived(!best ? (totals.sales ? '—' : 'Aucune')
    : best.rank == null ? best.name : best.name + ' (rang ' + best.rank + ')');
  // The Electron ranking allocates a fractional price for bundles. Never
  // present a rounded allocation as exact if its integer part is unsafe.
  const allocation = $derived(typeof best?.platinum === 'number' ? Math.round(best.platinum) : best?.platinum);
  const bestDetail = $derived(!best ? (totals.sales ? 'Ventes non classées' : 'Aucune vente')
    : quantity(best.units, 'unité', 'unités') + (allocation == null ||
      (typeof allocation === 'number' && !Number.isSafeInteger(allocation)) ? '' : ' · ' + display(allocation) + ' p'));

  const items = $derived([
    ['platIn', 'Platine reçu', display(totals.received), 'gain', quantity(totals.sales, 'vente', 'ventes')],
    ['platOut', 'Platine dépensé', display(totals.spent), 'loss', quantity(totals.purchases, 'achat', 'achats')],
    ['net', 'Solde', display(totals.balance), totals.balance >= 0n ? 'gain' : 'loss', quantity(activeDays, 'jour actif', 'jours actifs')],
    ['volume', 'Volume', display(totals.volume), '', quantity(transactions, 'transaction', 'transactions')],
    ['margin', 'Marge estimée', displayTradeCents(basis?.margin ?? null),
      basis?.margin == null ? '' : basis.margin >= 0n ? 'gain' : 'loss',
      marginRate == null ? 'Taux inconnu' : displayVariation(marginRate)],
    ['best', 'Meilleure vente', bestName, '', bestDetail],
  ]);
</script>

<div class="trade-summary" data-analysis-summary>
  <div class="frame">
    <dl data-summary-strip="grid" aria-label="Bilan des transactions filtrées">
      {#each items as [id, label, value, tone, detail] (id)}
        <div data-summary-item={id}>
          <dt>{label}</dt>
          <dd class={tone}>{value}</dd>
          <dd class="detail" class:warning={id === 'margin' && marginRate == null}>{detail}</dd>
        </div>
      {/each}
    </dl>
  </div>
  <div class="note" data-analysis-estimate-note>
    <span class="badge warning">Estimation</span>
    <span>Sur la sélection, les lots sont répartis par unité et rapprochés des achats les plus anciens.</span>
    {#if basis?.unknown}
      <span data-analysis-unpriced-units>{quantity(basis.unknown, 'unité sans coût connu', 'unités sans coût connu')} · {displayTradeCents(basis.unpriced)}</span>
    {/if}
    {#if basis?.held}<span>{quantity(basis.held, 'unité restante', 'unités restantes')} · {displayTradeCents(basis.heldCost)}</span>{/if}
    {#if basis?.swapped}<span>{quantity(basis.swapped, 'unité troquée', 'unités troquées')}</span>{/if}
  </div>
</div>

<style>
  .trade-summary { display: flex; flex-direction: column; min-width: 0; gap: .5rem; margin-bottom: .75rem; }
  .frame { border: 1px solid var(--border); border-radius: .625rem; background: var(--panel); padding: 1rem .5rem; }
  dl { display: grid; overflow: hidden; margin: 0; grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr)); row-gap: 1rem; }
  dl > div { position: relative; display: flex; flex-direction: column; min-width: 0; gap: .375rem; padding-inline: 1.5rem; text-align: center; overflow-wrap: anywhere; }
  dl > div::before, dl > div::after { position: absolute; content: ''; background: var(--border); }
  dl > div::before { left: -1px; top: 0; width: 1px; height: 100%; }
  dl > div::after { left: 0; top: -.5rem; height: 1px; width: 100%; }
  dt, .detail, .note { font-size: var(--type-small); line-height: 1rem; color: var(--muted); }
  dt, .detail, .badge { font-weight: 600; }
  dt, .badge { text-transform: uppercase; letter-spacing: .025em; }
  dd { margin: 0; }
  dd:first-of-type { font: 700 1.875rem/1 var(--electron-display); }
  .gain { color: var(--success); }
  .loss { color: var(--electron-danger); }
  .warning { color: var(--warning); }
  .note { display: flex; flex-wrap: wrap; align-items: center; gap: .25rem 1rem; padding-inline: .25rem; }
  .badge { border: 1px solid var(--border); border-radius: .375rem; padding: .125rem .375rem; }
</style>
