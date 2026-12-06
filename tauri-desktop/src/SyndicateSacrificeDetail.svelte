<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import { bestMarketOrder } from './marketFavorites.js';

  let { item, onSources, onMarket, onClose } = $props();
  let dialog;
  let result = $state.raw(null);
  let searchError = $state('');
  let wikiError = $state('');
  let marketBusy = $state(false);
  let market = $state.raw(null);
  let marketStatus = $state('');
  let averageStatus = $state('');
  let lastSale = $state(null);
  const amount = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 4 });
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  const missing = $derived(Math.max(0, item.count - item.owned));
  const platinum = value => amount.format(value) + (value < 2 ? ' platine' : ' platines');

  onMount(() => {
    dialog.showModal();
    invoke('wiki_search', {
      query: item.name, itemId: item.id, mode: 'item', exact: true, page: 0, reload: false,
    }).then((sources) => { result = sources; }).catch(() => {
      searchError = 'Les tables de butin sont indisponibles pour le moment.';
    });
  });

  async function openWiki() {
    wikiError = '';
    try { await invoke('wiki_open_page', { page: item.name }); }
    catch (reason) { wikiError = String(reason); }
  }

  async function loadMarket() {
    if (marketBusy) return;
    marketBusy = true;
    market = null;
    marketStatus = '';
    averageStatus = '';
    lastSale = null;
    const [offers, history] = await Promise.allSettled([
      invoke('market_offers', {
        key: { by: 'gameRef', value: item.id }, rank: null, subtype: null, full: false,
      }),
      invoke('market_closed_average', { gameRef: item.id }),
    ]);
    if (offers.status === 'rejected') marketStatus = String(offers.reason);
    else if (offers.value.item?.game_ref !== item.id) marketStatus = 'Correspondance exacte indisponible sur warframe.market.';
    else {
      market = offers.value.item;
      const order = bestMarketOrder(offers.value, 'buy');
      marketStatus = order
        ? `Offre de vente la plus basse · ${platinum(order.platinum / order.per_trade)} par unité`
        : 'Aucune offre de vente publique pour cet objet.';
    }
    if (history.status === 'rejected') averageStatus = 'Historique des ventes indisponible.';
    else if (history.value.game_ref !== item.id) averageStatus = 'Correspondance exacte indisponible pour l’historique.';
    else if (history.value.average == null) averageStatus = 'Aucune vente conclue exploitable sur les dernières 48 h.';
    else {
      averageStatus = `Moyenne pondérée des ventes conclues sur 48 h · ${platinum(history.value.average)}`;
      lastSale = history.value.last_sale_ms;
    }
    marketBusy = false;
  }

  function navigate(action) {
    dialog.close();
    action({ id: item.id, name: item.name });
  }
</script>

<dialog bind:this={dialog} aria-labelledby="sacrifice-detail-title" onclose={onClose}>
  <header>
    <div class="detail-title">
      <RelicImage image={item.image} fallback={item.fallback_image} size={48} />
      <h2 id="sacrifice-detail-title">{item.name}</h2>
    </div>
    <!-- svelte-ignore a11y_autofocus (A native modal starts on its close control.) -->
    <form method="dialog"><button autofocus>Fermer</button></form>
  </header>

  <dl aria-label="Quantités du sacrifice">
    <div><dt>En stock</dt><dd>{amount.format(item.owned)}</dd></div>
    <div><dt>Nécessaire</dt><dd>{amount.format(item.count)}</dd></div>
    <div><dt>Manquant</dt><dd>{amount.format(missing)}</dd></div>
  </dl>

  <h3>Sources d’acquisition</h3>
  {#if searchError}
    <p role="alert">{searchError}</p>
  {:else if !result}
    <p role="status">Recherche des sources…</p>
  {:else if !result.rows.length}
    <p>Aucune source trouvée dans les tables de butin.</p>
  {:else}
    <ul class="sources">
      {#each result.rows as row}
        <li>
          <strong>{row.place}</strong>
          <span>{row.kind}{row.mode ? ' · ' + row.mode : ''}</span>
          {#if row.standing != null}
            <span>{amount.format(row.standing)} points de réputation</span>
          {:else if row.chance != null}
            <span>{amount.format(row.chance)} %</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  <h3>warframe.market</h3>
  <div class="detail-title">
    <button type="button" aria-disabled={marketBusy} onclick={loadMarket}>Consulter les prix publics</button>
    {#if market}<button type="button" onclick={() => navigate(onMarket)}>Voir les offres dans Marché</button>{/if}
  </div>
  {#if marketBusy}<p>Consultation des offres publiques…</p>{/if}
  <div role="status">
    {#if marketStatus}<p>{marketStatus}</p>{/if}
    {#if averageStatus}<p>{averageStatus}</p>{/if}
    {#if lastSale != null}<p>Dernière vente prise en compte · {date.format(lastSale)}</p>{/if}
  </div>
  <footer>
    {#if result?.rows.length}<button type="button" onclick={() => navigate(onSources)}>Consulter les sources dans l’onglet Wiki</button>{/if}
    <button type="button" onclick={openWiki}>Ouvrir sur le Wiki</button>
  </footer>
  {#if wikiError}<p class="notice" role="alert">{wikiError}</p>{/if}
</dialog>

<style>
  dialog { inline-size: min(36rem, calc(100% - 2rem)); max-block-size: calc(100% - 2rem); overflow: auto;
    color: inherit; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; padding: 1rem; }
  dialog:modal { overscroll-behavior: contain; }
  dialog::backdrop { background: rgb(0 0 0 / 55%); overflow: hidden; overscroll-behavior: contain; }
  header, footer, .detail-title { display: flex; flex-wrap: wrap; align-items: center; gap: .6rem; }
  header { justify-content: space-between; }
  h2 { margin: 0; }
  dl { display: flex; flex-wrap: wrap; gap: .5rem 1.4rem; }
  dt, .sources span { color: var(--muted); }
  dd { margin: 0; }
  .sources { padding: 0; list-style: none; }
  .sources li { display: flex; flex-wrap: wrap; align-items: baseline; gap: .25rem .6rem;
    border-block-start: 1px solid var(--border); padding-block: .4rem; }
</style>
