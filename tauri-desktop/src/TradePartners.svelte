<script>
  import { formatPlat, partnerRollup } from '../../src/lib/stats/tradeAnalytics.ts';

  let { rows } = $props();

  // Keep the names in this view and pass only the three fields the local rollup reads.
  const partners = $derived.by(() => {
    const events = [];
    for (const { kind, partner, platinum } of rows) {
      if (kind !== 'Vente' && kind !== 'Achat') continue;
      const platChange = Number(platinum);
      if (!Number.isSafeInteger(platChange)) return null;
      events.push({ type: kind === 'Vente' ? 'sale' : 'purchase', partner, platChange });
    }
    const result = partnerRollup(events);
    return result.every(row => Number.isSafeInteger(row.total)) ? result : null;
  });
  const max = $derived(partners?.[0]?.total ?? 0);
</script>

<section data-analysis-partners aria-label="Principaux partenaires">
  <h2>Principaux partenaires</h2>
  {#if !partners}
    <p>Un montant dépasse la précision disponible pour ce classement.</p>
  {:else if !partners.length}
    <p>Aucun partenaire d’échange sur cette période.</p>
  {:else}
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th scope="col">Partenaire</th>
            <th scope="col">Vente</th>
            <th scope="col">Achat</th>
            <th scope="col">Total</th>
          </tr>
        </thead>
        <tbody>
          {#each partners as row (row.partner)}
            <tr>
              <th scope="row">
                <span class="name" title={row.partner}>{row.partner || 'Inconnu'}</span>
                <span class="bar" aria-hidden="true" style:width={max ? Math.max(3, row.total / max * 100) + '%' : '0'}></span>
              </th>
              <td class="sales">{formatPlat(row.salesPlat, 'fr-FR')} <span>x{row.sales}</span></td>
              <td class="purchases">{formatPlat(row.purchasesPlat, 'fr-FR')} <span>x{row.purchases}</span></td>
              <td>{formatPlat(row.total, 'fr-FR')}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  section {
    --edge: light-dark(var(--border), rgb(212 168 67 / .1));
    --secondary: light-dark(var(--muted), #8d9ab3);
    display: flex;
    flex-direction: column;
    gap: .5rem;
    min-width: 0;
    padding: .75rem;
    border: 1px solid var(--edge);
    border-radius: .62rem;
    background: var(--panel);
    font-size: var(--type-small);
    line-height: 1rem;
  }
  h2, thead { text-transform: uppercase; letter-spacing: .025em; color: var(--secondary); }
  h2 { font: inherit; font-weight: 600; margin: 0; }
  p { text-align: center; padding: 1rem 0; color: var(--secondary); font-size: max(12px, .875rem); line-height: 1.25rem; margin: 0; }
  .table-wrap { min-width: 0; overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; font-variant-numeric: tabular-nums; }
  thead { font-size: var(--type-caption); line-height: calc(13rem / 15); }
  th, td { padding: .25rem .5rem .25rem 0; text-align: right; white-space: nowrap; }
  th:first-child { text-align: left; }
  tr > :last-child { padding-right: 0; font-weight: 600; }
  thead th { font-weight: 600; }
  tbody tr { border-top: 1px solid var(--edge); }
  tbody th { max-width: 12rem; font-weight: 400; }
  .name { display: block; overflow: hidden; text-overflow: ellipsis; }
  .bar { display: block; margin-top: .125rem; height: .125rem; background: var(--accent); opacity: .6; border-radius: 999px; }
  .sales { color: var(--success); }
  .purchases { color: var(--electron-danger); }
  td span { color: var(--secondary); }
</style>
