<script>
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { worldDate, remaining } from './worldDisplay.js';
  import { baroBudget, baroOffersForVisit } from './baroVisits.js';
  import RelicImage from './RelicImage.svelte';
  import {
    BARO_ALERTS_KEY, BARO_WISHES_EVENT, BARO_WISHES_KEY, changeBaroWish, normalizeBaroWishes,
  } from './baroWishlistAlerts.js';

  let { visit, now, onItem, onSources } = $props();

  const number = new Intl.NumberFormat('fr-FR');
  const date = new Intl.DateTimeFormat('fr-FR');
  const collator = new Intl.Collator('fr-FR');
  const filters = [
    ['all', 'Tout'], ['current', 'Visite actuelle'], ['history', 'Historique'], ['wishlist', 'Favoris'],
  ];
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let query = $state('');
  let unowned = $state(false);
  let filter = $state('all');
  let favoritesOnly = $state(false);
  let selectedVisit = $state('');
  let visitsShown = $state(10);
  let openVisits = $state.raw(new Set());
  let favorites = $state({});
  let wishAlerts = $state(false);
  let wishQuery = $state('');
  let wishInput = $state();
  let wishList = $state();
  let wishResults = $state.raw([]);
  let wishStatus = $state('');
  let wishLimit = $state(100);
  const active = $derived(visit != null && now >= visit.start && now < visit.end);
  const catalog = $derived.by(() => {
    const offers = new Map((data?.history?.rows ?? []).map(row => [row.id, { ...row, current: false }]));
    const knownStock = data?.stock?.ids ?? [];
    for (const offer of active ? visit.inventory : []) {
      const historical = offers.get(offer.id);
      const ownership = knownStock.includes(offer.id) ? true :
        data?.stock?.available && offer.id.startsWith('/Lotus/') ? false : null;
      offers.set(offer.id, { ...offer, current: true, lastSeen: visit.start,
        owned: ownership ?? historical?.owned ?? null });
    }
    for (const [id, saved] of Object.entries(favorites)) {
      if (!offers.has(id)) offers.set(id, { id, name: saved.name, current: false,
        owned: knownStock.includes(id) ? true : data?.stock?.available ? false : null,
        ducats: null, credits: null, lastSeen: null });
    }
    return [...offers.values()].sort((a, b) => Number(b.current) - Number(a.current)
      || collator.compare(a.name, b.name));
  });
  const recordedVisits = $derived(data?.history?.visits ?? []);
  const catalogById = $derived(new Map(catalog.map(offer => [offer.id, offer])));
  const historicalVisit = $derived(filter === 'history' ? recordedVisits.find(entry => entry.id === selectedVisit) : null);
  const visitOffers = $derived(baroOffersForVisit(catalog, historicalVisit, data?.stock));
  const searchTerms = $derived(query.toLowerCase().trim().split(/\s+/).filter(Boolean));
  const visible = $derived(visitOffers.filter(offer => {
    return (!unowned || offer.owned === false)
      && (!(filter === 'wishlist' || favoritesOnly) || favorites[offer.id])
      && (filter !== 'current' || offer.current)
      && (filter !== 'history' || historicalVisit || offer.lastSeen != null)
      && searchTerms.every(term => offer.name.toLowerCase().includes(term) || offer.id.toLowerCase().includes(term));
  }).sort((a, b) => Number(catalogById.get(b.id)?.current === true) - Number(catalogById.get(a.id)?.current === true)
    || collator.compare(a.name, b.name)));
  const budget = $derived(baroBudget(catalog, favorites, data?.stock));
  const wishCount = $derived(Object.values(favorites).reduce((sum, entry) => sum + entry.quantity, 0));
  const wishCandidates = $derived(wishResults.filter(item => !favorites[item.id]));
  const currencies = [['ducats', 'Ducats'], ['credits', 'Crédits']];
  $effect(() => {
    const text = wishQuery.trim();
    const exclude = Object.keys(favorites);
    wishStatus = '';
    if (text.length < 2) return;
    let active = true;
    const timer = setTimeout(async () => {
      try {
        const result = await invoke('baro_catalog', { reload: false, query: text, exclude });
        if (active) {
          wishResults = result.candidates;
          if (!wishResults.length) wishStatus = 'Aucun objet trouvé dans le catalogue.';
        }
      } catch {
        if (active) wishStatus = 'Recherche dans le catalogue indisponible.';
      }
    }, 140);
    return () => { active = false; clearTimeout(timer); };
  });

  async function load(reload = false) {
    if (busy) return;
    busy = true;
    error = '';
    try { data = await invoke('baro_catalog', { reload }); }
    catch (reason) { error = String(reason); }
    finally { busy = false; }
  }

  async function setFavorite(offer, quantity) {
    const mutate = () => {
      const result = changeBaroWish(localStorage, favorites, offer, quantity);
      favorites = result.wishes;
      if (!result.accepted) {
        error = 'Impossible d’ajouter cet objet. La liste accepte jusqu’à 500 favoris.';
      } else if (!result.persisted) {
        error = 'Les favoris sont conservés pour cette session.';
      } else {
        window.dispatchEvent(new Event(BARO_WISHES_EVENT));
      }
      return result.accepted;
    };
    return navigator.locks?.request ? navigator.locks.request(BARO_WISHES_KEY, mutate) : mutate();
  }

  async function changeQuantity(offer, input) {
    const amount = Math.max(0, Math.min(99, Math.floor(Number(input.value))));
    input.value = String(amount);
    if (!(await setFavorite(offer, amount))) input.value = String(favorites[offer.id]?.quantity ?? 0);
  }

  function setWishAlerts(checked) {
    wishAlerts = checked;
    try {
      localStorage.setItem(BARO_ALERTS_KEY, checked ? '1' : '0');
      window.dispatchEvent(new Event(BARO_WISHES_EVENT));
    } catch { error = 'Impossible d’enregistrer le réglage des alertes.'; }
  }

  function toggleVisit(id, isOpen) {
    const next = new Set(openVisits);
    if (isOpen) next.add(id);
    else next.delete(id);
    openVisits = next;
  }

  function chooseVisit(id) {
    selectedVisit = id;
    wishLimit = 100;
  }

  function chooseFilter(next) {
    filter = next;
    favoritesOnly = false;
    wishLimit = 100;
  }

  async function addCatalogFavorite(item, button, index) {
    const hadFocus = document.activeElement === button;
    if (!await setFavorite(item, 1)) return;
    await tick();
    if (hadFocus && (document.activeElement === button || document.activeElement === document.body)) {
      const buttons = wishList?.querySelectorAll('button');
      (buttons?.[index] ?? buttons?.[index - 1] ?? wishInput)?.focus();
    }
  }

  function syncWishes() {
    try {
      wishAlerts = localStorage.getItem(BARO_ALERTS_KEY) === '1';
      const saved = JSON.parse(localStorage.getItem(BARO_WISHES_KEY) ?? '{}');
      favorites = normalizeBaroWishes(saved);
    } catch {}
  }

  function onStorage(event) {
    if (event.key === null || [BARO_ALERTS_KEY, BARO_WISHES_KEY].includes(event.key)) syncWishes();
  }

  onMount(() => {
    syncWishes();
    load();
  });
</script>

<svelte:window onstorage={onStorage} />

<section aria-labelledby="baro-title">
  <header>
    <div><h2 id="baro-title">Planificateur Baro</h2>
      {#if visit}
        <p>{visit.location} · {now < visit.start ? 'Arrivée dans ' + remaining(visit.start, now) :
          active ? 'Départ dans ' + remaining(visit.end, now) : 'Visite terminée'}</p>
      {:else}<p>Visite actuelle indisponible.</p>{/if}
      {#if data?.history}<p>Historique WFHelper · {worldDate.format(data.history.updated)}</p>{/if}
    </div>
    <button type="button" disabled={busy} onclick={() => load(true)}>Actualiser l’historique</button>
  </header>
  {#if busy && !data}<p role="status">Chargement de l’historique de Baro…</p>{/if}
  {#if error}<p class="notice" role="status">{error}</p>{/if}
  {#if data?.historyWarning}
    <p class="notice" role="status">{data.history ? '' : 'Historique indisponible · '}{data.historyWarning}</p>
  {/if}
  {#if data?.inventoryWarning && !data.stock.available}<p class="notice">{data.inventoryWarning}</p>{/if}
  {#if data}
    <section class="baro-budget" aria-label="Budget des favoris">
      <div class="baro-budget-heading">
        <h3>Budget de la visite actuelle</h3>
        <span>{number.format(wishCount)} {wishCount === 1 ? 'unité souhaitée' : 'unités souhaitées'}</span>
      </div>
      <div class="baro-budget-currencies">
        {#each currencies as [currency, label] (currency)}
          {@const amount = budget[currency]}
          <section aria-label={label}>
            <h4>{label}</h4>
            <p class="baro-total" aria-label={'Coût total en ' + label.toLowerCase()}>{amount.total == null ? 'Inconnu' : number.format(amount.total)}</p>
            <p class="baro-balance">Solde · {amount.balance == null ? 'Inconnu' : number.format(amount.balance)}</p>
            {#if amount.shortfall != null}
              <p class="baro-shortfall" class:covered={amount.shortfall === 0}>Manquant · {number.format(amount.shortfall)}</p>
            {/if}
          </section>
        {/each}
      </div>
      <p class="baro-budget-scope">Le budget couvre les favoris disponibles pendant cette visite.</p>
      {#if budget.unknownOffers}<p>{number.format(budget.unknownOffers)} offre(s) à tarif partiel.</p>{/if}
      {#if budget.absent}<p>{number.format(budget.absent)} favori(s) absent(s) de la visite en cours.</p>{/if}
    </section>
  {/if}
  <search class="baro-filters" aria-label="Filtrer les offres de Baro">
    <div class="baro-filter-tabs" role="group" aria-label="Offres à afficher">
      {#each filters as [value, label] (value)}
        <button type="button" aria-pressed={filter === value} onclick={() => chooseFilter(value)}>{label}</button>
      {/each}
    </div>
    <label class="baro-search-field">
      <span class="sr-only">Rechercher un objet</span>
      <input id="baro-query" type="search" placeholder="Rechercher…" bind:value={query} oninput={() => { wishLimit = 100; }}>
    </label>
    <span><input id="baro-unowned" type="checkbox" bind:checked={unowned} disabled={!data?.stock?.available}>
      <label for="baro-unowned">Non possédés</label></span>
    {#if filter === 'current' || filter === 'history'}
      <span><input id="baro-favorites" type="checkbox" bind:checked={favoritesOnly}><label for="baro-favorites">Favoris seulement</label></span>
    {/if}
    {#if filter === 'history' && recordedVisits.length}
      <div>
        <label for="baro-recorded-visit">Visite enregistrée</label>
        <select id="baro-recorded-visit" value={selectedVisit} onchange={(event) => chooseVisit(event.currentTarget.value)}>
          <option value="">Tous les relevés</option>
          {#each recordedVisits as entry (entry.id)}
            <option value={entry.id}>{worldDate.format(entry.activation)} · {entry.location || 'Lieu inconnu'}</option>
          {/each}
        </select>
      </div>
    {/if}
  </search>
  {#if historicalVisit}<p>Tarifs du {worldDate.format(historicalVisit.activation)} · Fin de la visite le {worldDate.format(historicalVisit.expiry)}</p>{/if}
  {#if data && !data.stock.available}<p>Importe un inventaire complet pour identifier les objets non possédés.</p>{/if}
  <p id="baro-results" role="status">{number.format(visible.length)} offre{visible.length === 1 ? '' : 's'}</p>
  {#if visible.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
    <div class="inventory-table baro-table" tabindex="0" role="region" aria-labelledby="baro-results">
      <table>
        <thead><tr><th scope="col">Objet</th>
          <th scope="col">Disponibilité et historique</th>
          <th scope="col" class="baro-amount">Ducats</th><th scope="col" class="baro-amount">Crédits</th>
          <th scope="col" class="baro-amount">Quantité souhaitée</th></tr></thead>
        <tbody>
          {#each visible.slice(0, wishLimit) as offer, index (offer.id)}
            {@const latest = catalogById.get(offer.id)}
            {@const lastSeen = Math.max(latest?.lastSeen ?? 0, offer.lastSeen ?? 0)}
            {#if filter === 'wishlist' && (index === 0 || visible[index - 1].current !== offer.current)}
              <tr class="baro-wish-group"><th scope="colgroup" colspan="5">{offer.current ? 'Favoris disponibles' : 'Favoris pour les prochaines visites'}</th></tr>
            {/if}
            <tr>
              <th scope="row">
                <div class="baro-offer-name">
                  <span class="baro-offer-image"><RelicImage image={offer.image} fallback={offer.fallbackImage} size={44} /></span>
                  <span>{@render offerName(offer)}
                    {#if offer.owned === true}<small class="baro-owned">Possédé</small>
                    {:else if offer.owned === false}<small>Non possédé</small>{/if}
                  </span>
                </div>
              </th>
              <td>
                {#if latest?.current}<span class="baro-live">Disponible pendant la visite actuelle</span>
                {:else if lastSeen}
                  <span class="baro-last-seen">Dernière apparition · <time datetime={new Date(lastSeen).toISOString()}>{date.format(lastSeen)}</time></span>
                {:else if busy && !data?.history}<span class="baro-last-seen">Chargement…</span>
                {:else if !data?.history && data?.historyWarning}<span class="baro-last-seen">Historique indisponible</span>
                {:else}<span class="baro-last-seen">Aucun relevé Baro enregistré</span>{/if}
                {#if historicalVisit || (!offer.current && offer.lastSeen != null)}
                  <small class="baro-historical-price">Prix historique · le tarif peut changer</small>
                {/if}
              </td>
              <td class="baro-amount">{offer.ducats == null ? 'Inconnu' : number.format(offer.ducats)}</td>
              <td class="baro-amount">{offer.credits == null ? 'Inconnu' : number.format(offer.credits)}</td>
              <td class="baro-wish-cell">
                {#if offer.id.startsWith('/Lotus/')}
                  <label class="sr-only" for={'baro-quantity-' + offer.id}>Quantité souhaitée pour {offer.name}</label>
                  <input id={'baro-quantity-' + offer.id} type="number" min="0" max="99"
                    value={favorites[offer.id]?.quantity ?? 0} onchange={(e) => changeQuantity(offer, e.currentTarget)}>
                {:else}—{/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if visible.length > wishLimit}<button type="button" class="more" onclick={() => { wishLimit += 100; }}>Afficher plus d’offres</button>{/if}
  {:else if data}<p>Aucune offre pour ces filtres.</p>{/if}
  {#if data?.history?.visits.length}
    <section class="baro-visits" aria-labelledby="baro-visits-title">
      <h3 id="baro-visits-title">Visites enregistrées</h3>
      {#each data.history.visits.slice(0, visitsShown) as entry (entry.id)}
        <details ontoggle={(event) => toggleVisit(entry.id, event.currentTarget.open)}>
          <summary>
            <time datetime={new Date(entry.activation).toISOString()}>{worldDate.format(entry.activation)}</time>
            · {entry.location || 'Lieu inconnu'} · {number.format(entry.offers.length)} offre{entry.offers.length === 1 ? '' : 's'}
          </summary>
          {#if openVisits.has(entry.id)}
            {#if entry.offers.length}
              <table class="visit-offers">
                <thead><tr><th scope="col">Objet</th><th scope="col">Ducats</th><th scope="col">Crédits</th></tr></thead>
                <tbody>
                  {#each [...entry.offers].sort((a, b) => collator.compare(a.name, b.name)) as offer (offer.id)}
                    <tr><th scope="row">{@render offerName(offer)}</th>
                      <td>{offer.ducats == null ? 'Inconnu' : number.format(offer.ducats)}</td>
                      <td>{offer.credits == null ? 'Inconnu' : number.format(offer.credits)}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            {:else}<p>Aucune offre renseignée pour cette visite.</p>{/if}
          {/if}
        </details>
      {/each}
      {#if visitsShown < data.history.visits.length}
        <button type="button" class="more" onclick={() => { visitsShown += 10; }}>Afficher plus de visites</button>
      {/if}
    </section>
  {/if}
  <section class="baro-catalog-search" aria-labelledby="baro-wish-title">
    <h3 id="baro-wish-title">Ajouter un objet du catalogue aux favoris</h3>
    <label><input type="checkbox" checked={wishAlerts}
      onchange={(event) => setWishAlerts(event.currentTarget.checked)}> M’alerter si Baro propose un favori</label>
    <p class="baro-catalog-hint">Le catalogue inclut les objets sans historique Baro. Un favori peut ne jamais avoir été proposé.</p>
    <div class="baro-catalog-field">
      <label for="baro-wish-query">Recherche dans le catalogue complet</label>
      <input id="baro-wish-query" type="search" bind:this={wishInput} bind:value={wishQuery} maxlength="80"
        oninput={() => { wishResults = []; }}>
    </div>
    {#if wishStatus}<p role="status">{wishStatus}</p>{/if}
    {#if wishCandidates.length}
      <ul class="baro-candidates" bind:this={wishList}>
        {#each wishCandidates as item, index (item.id)}
          <li>
            <RelicImage image={item.image} fallback={item.fallbackImage} size={36} />
            <span>{item.name}</span>
            <button type="button" aria-label={'Ajouter ' + item.name + ' depuis le catalogue'}
              onclick={(event) => addCatalogFavorite(item, event.currentTarget, index)}>Ajouter</button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</section>

{#snippet offerName(offer)}
  {#if onItem}
    <button class="baro-source" type="button" onclick={() => onItem(offer)}>{offer.name}</button>
  {:else if onSources && offer.id.startsWith('/Lotus/')}
    <button class="baro-source" type="button" aria-label={'Voir les sources de ' + offer.name}
      onclick={() => onSources(offer)}>{offer.name}</button>
  {:else}
    {offer.name}
  {/if}
{/snippet}

<style>
  #baro-title { font-family: var(--electron-display, inherit); font-size: 1.65rem; font-weight: 500; }
  header p { margin-block: .3rem; font-size: max(12px, .88rem); }
  .baro-filters { display: flex; flex-wrap: wrap; align-items: end; gap: .55rem 1rem; margin-block: 1.1rem; }
  .baro-filters > div:not(.baro-filter-tabs) { display: grid; gap: .25rem; }
  .baro-filter-tabs { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; }
  .baro-filter-tabs button { background: var(--control); padding: .3rem .6rem; border-color: transparent; font-size: var(--type-small); }
  .baro-filter-tabs button[aria-pressed='true'] { background: var(--nav-selected); color: var(--accent); border-color: var(--accent); }
  .baro-search-field { inline-size: min(16rem, 100%); }
  .baro-search-field input { inline-size: 100%; padding: .35rem .65rem; }
  .baro-filters > span { display: flex; align-items: center; gap: .35rem; padding-block-end: .55rem; }
  input[type='checkbox'] { accent-color: var(--accent); }
  input[type='number'] { inline-size: 4.2rem; }
  .baro-budget { margin-block: 1rem; padding: .8rem 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .baro-budget-heading { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: .3rem .8rem; }
  .baro-budget-heading span { font-size: var(--type-small); color: var(--muted); }
  .baro-budget h3, .baro-budget h4 { margin: 0; }
  .baro-budget h3 { font-family: var(--electron-display, inherit); font-weight: 600; }
  .baro-budget-scope { margin-block: .65rem 0; font-size: var(--type-small); }
  .baro-budget-currencies { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr)); gap: .75rem; margin-block-start: .65rem; }
  .baro-budget-currencies section { border: 1px solid var(--border); border-radius: .4rem; padding: .65rem; }
  .baro-budget-currencies h4 { font-size: var(--type-small); color: var(--muted); text-transform: uppercase; }
  .baro-budget-currencies p { margin: .2rem 0 0; }
  .baro-total { color: inherit; font: 600 1.5rem var(--electron-display, inherit); font-variant-numeric: tabular-nums; }
  .baro-balance, .baro-shortfall { color: var(--muted); font-size: var(--type-small); }
  .baro-shortfall { color: var(--warning); }
  .baro-shortfall.covered { color: var(--success); }
  .baro-source { color: inherit; background: transparent; padding: 0; border: 0; text-align: start; }
  .baro-source:hover { color: var(--accent); }
  .baro-offer-name { display: flex; align-items: center; gap: .65rem; }
  .baro-offer-image { display: grid; place-items: center; flex: 0 0 44px; min-block-size: 44px; }
  .baro-offer-name small { display: block; color: var(--muted); font-size: var(--type-small); }
  .baro-offer-name .baro-owned { color: var(--success); }
  .baro-amount { text-align: end; font-variant-numeric: tabular-nums; }
  .baro-table thead { position: sticky; inset-block-start: 0; z-index: 1; background: var(--panel); }
  .baro-table { max-block-size: 50vh; background: var(--panel); }
  .baro-table table { min-inline-size: 42rem; }
  .baro-table thead th { color: var(--muted); font-size: var(--type-small); text-transform: uppercase; }
  .baro-live { color: var(--success); font-size: var(--type-small); }
  .baro-last-seen { color: var(--muted); font-size: var(--type-small); }
  .baro-wish-cell { white-space: nowrap; text-align: end; }
  .baro-wish-cell input { text-align: end; }
  .baro-wish-group th { color: var(--muted); font-size: var(--type-small); text-transform: uppercase; background: var(--control); }
  .baro-historical-price { display: block; color: var(--muted); font-size: var(--type-small); }
  tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  td:last-child { white-space: nowrap; }
  .baro-visits { margin-block-start: 1rem; }
  .baro-catalog-search { margin-block: 1rem; padding: .8rem 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .baro-catalog-search h3 { margin-block: 0 .45rem; }
  .baro-catalog-hint { color: var(--muted); font-size: var(--type-small); }
  .baro-catalog-field { display: grid; gap: .3rem; max-inline-size: 24rem; margin-block-start: .5rem; }
  .baro-candidates { display: grid; gap: .5rem; padding: 0; list-style: none; }
  @media (width >= 1024px) {
    .baro-candidates { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .baro-candidates li { display: flex; align-items: center; gap: .5rem; padding: .5rem; border: 1px solid var(--border); border-radius: .4rem; }
  .baro-candidates li > span { flex: 1; min-inline-size: 0; overflow-wrap: anywhere; }
  .baro-candidates li > button { flex: none; padding: .3rem .6rem; font-size: var(--type-small); }
  .baro-visits details { border-block-end: 1px solid var(--border); padding-block: .55rem; }
  .visit-offers { margin-block-start: .4rem; inline-size: 100%; }
  .visit-offers th { position: static; font-weight: normal; }
  .visit-offers thead th { font-weight: 600; }
  summary { cursor: pointer; }
</style>
