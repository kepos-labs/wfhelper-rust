<script>
  let { comparison, display, displayVariation } = $props();
  const current = $derived(comparison.current);
  const previous = $derived(comparison.previous);
  const rows = $derived([
    ['platIn', 'Platine reçu', 'received', null],
    ['platOut', 'Platine dépensé', 'spent', null],
    ['net', 'Solde', 'balance', comparison.balanceChange],
    ['volume', 'Volume', 'volume', comparison.volumeChange],
    ['trades', 'Transactions', 'transactions', null],
  ]);
</script>

<section class="year-panel" aria-label="Comparatif annuel" data-analysis-year>
  <h3 title="Transactions du 1er janvier à la même date, indépendamment des filtres du journal">Comparatif annuel</h3>
  {#if !current.transactions || !previous.transactions}
    <p data-analysis-year-empty>Aucune transaction importée pour
      {#if !current.transactions && !previous.transactions}les deux périodes.
      {:else}{(!current.transactions ? current : previous).to.slice(0, 4)} sur cette période.{/if}
    </p>
  {/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (Exact large amounts can exceed the viewport.) -->
  <div class="columns" role="region" aria-label="Montants par année" tabindex="0">
    <table>
      <thead>
        <tr>
          <th scope="col"><span class="sr-only">Mesure</span></th>
          <th scope="col"><time datetime={current.to}>{current.to.slice(0, 4)}</time><span>Depuis janvier</span></th>
          <th scope="col"><time datetime={previous.to}>{previous.to.slice(0, 4)}</time><span>Même période</span></th>
          <th scope="col">Écart</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as [id, label, key, change] (id)}
          <tr>
            <th scope="row" data-analysis-year-row={id}>{label}</th>
            <td>{current.transactions ? display(current[key]) : '—'}</td>
            <td>{previous.transactions ? display(previous[key]) : '—'}</td>
            <td class:gain={change != null && change >= 0n} class:loss={change != null && change < 0n}>{displayVariation(change)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>

<style>
  .year-panel { display: grid; grid-template-columns: minmax(0, 1fr); gap: .5rem; min-width: 0; margin-bottom: .75rem; padding: .75rem; border: 1px solid var(--border); border-radius: .625rem; background: var(--panel); color: var(--muted); font-size: var(--type-small); line-height: 1rem; }
  .year-panel h3 { margin: 0; font: inherit; font-weight: 600; letter-spacing: .025em; text-transform: uppercase; }
  .year-panel p { margin: 0; }
  .columns { overflow-x: auto; }
  .columns:focus-visible { outline-offset: -2px; }
  .columns table { width: 100%; border-collapse: collapse; font-size: max(12px, .875rem); line-height: 1.25rem; }
  .columns th, .columns td { padding: .25rem 0 0 .75rem; border: 0; background: transparent; text-align: right; white-space: nowrap; font-weight: 400; font-variant-numeric: tabular-nums; }
  .columns thead th { padding-top: 0; font-size: var(--type-caption); line-height: .925rem; letter-spacing: .025em; text-transform: uppercase; }
  .columns thead span:not(.sr-only) { display: block; text-transform: none; }
  .columns th:first-child { width: 100%; padding-inline-start: 0; text-align: left; }
  .columns td:first-of-type { color: light-dark(#232937, #e8e4dc); }
  .columns td:last-child { font-size: var(--type-small); }
  .gain { color: var(--success); }
  .loss { color: var(--electron-danger); }
</style>
