<script>
  import { formatPlat } from '../../src/lib/stats/tradeAnalytics.ts';

  let { side, rows, links, openItem } = $props();
  const max = $derived(rows.reduce((highest, row) => Math.max(highest, row.platinum), 0));
</script>

<section data-analysis-top-items={side} class:bought={side === 'bought'}>
  <header>
    <h2>{side === 'sold' ? 'Meilleures ventes' : 'Principaux achats'}</h2>
    <small>Lots répartis par unité</small>
  </header>
  {#snippet body(row)}
    <span class="line">
      <span class="name" title={row.name}>{row.name}</span>
      {#if row.secondary}<small>{row.secondary}</small>{/if}
      {#if row.rank != null}<small>Rang {row.rank}</small>{/if}
      <strong>{formatPlat(row.platinum, 'fr-FR')}</strong>
    </span>
    <span class="line">
      <span class="track"><span style:width={max > 0 ? Math.max(2, row.platinum / max * 100) + '%' : '0%'}></span></span>
      <small>×{row.units} · moy. {row.avgUnitPlat == null ? '—' : formatPlat(row.avgUnitPlat, 'fr-FR')}</small>
    </span>
  {/snippet}
  <ol>
    {#each rows as row (row.key)}
      {@const id = links.get(row.key)}
      <li data-analysis-item-row={row.key}>
        {#if id}
          <button type="button" aria-haspopup="dialog" aria-label={'Détail de ' + row.name + (row.rank == null ? '' : ', rang ' + row.rank)}
            onclick={() => openItem(id, row.name)}>{@render body(row)}</button>
        {:else}
          <div>{@render body(row)}</div>
        {/if}
      </li>
    {:else}
      <li class="empty">Aucun objet sur cette période.</li>
    {/each}
  </ol>
</section>

<style>
  section { min-width: 0; background: var(--panel); border: 1px solid var(--border); border-radius: .62rem; padding: .75rem; }
  header, .line { display: flex; align-items: baseline; gap: .5rem; justify-content: space-between; }
  header { flex-wrap: wrap; margin-bottom: .5rem; color: var(--muted); }
  h2 { margin: 0; font-size: var(--type-small); line-height: 1rem; text-transform: uppercase; letter-spacing: .025em; }
  small { font-size: var(--type-caption); line-height: .975rem; color: var(--muted); }
  ol { list-style: none; padding: 0; margin: 0; display: grid; gap: .375rem; }
  li { min-width: 0; }
  .empty { color: var(--muted); text-align: center; padding: 1rem 0; }
  button, li > div { display: grid; gap: .25rem; width: 100%; padding: 0; background: transparent; border: 0; text-align: start; color: inherit; font: inherit; }
  button:hover { background: var(--control); }
  .name { font-size: max(12px, .875rem); line-height: 1.25rem; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  strong { margin-inline-start: auto; font-size: 1rem; line-height: 1.5rem; font-variant-numeric: tabular-nums; }
  .line + .line { align-items: center; }
  .track { flex: 1; background: var(--border); height: .25rem; border-radius: 1rem; }
  .track span { display: block; height: 100%; border-radius: inherit; background: var(--success); opacity: .75; }
  .bought .track span { background: var(--electron-danger); }
</style>
