<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { worldDate, remaining } from './worldDisplay.js';
  import { baroBudget, baroOffersForVisit } from './baroVisits.js';
  import RelicImage from './RelicImage.svelte';
  import {
    BARO_ALERTS_KEY, BARO_WISHES_EVENT, BARO_WISHES_KEY, changeBaroWish, normalizeBaroWishes,
  } from './baroWishlistAlerts.js';

  let { visit, now, onSources } = $props();

  const number = new Intl.NumberFormat('fr-FR');
  const collator = new Intl.Collator('fr-FR');
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let query = $state('');
  let unowned = $state(false);
  let favoritesOnly = $state(false);
  let currentOnly = $state(false);
  let selectedVisit = $state('');
  let visitsShown = $state(10);
  let openVisits = $state.raw(new Set());
  let favorites = $state({});
  let wishAlerts = $state(false);
  let wishQuery = $state('');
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
  const historicalVisit = $derived(recordedVisits.find(entry => entry.id === selectedVisit));
  const visitOffers = $derived(baroOffersForVisit(catalog, historicalVisit, data?.stock));
  const searchTerms = $derived(query.toLowerCase().trim().split(/\s+/).filter(Boolean));
  const visible = $derived(visitOffers.filter(offer => {
    return (!unowned || offer.owned === false)
      && (!favoritesOnly || favorites[offer.id])
      && (historicalVisit || !currentOnly || offer.current)
      && searchTerms.every(term => offer.name.toLowerCase().includes(term) || offer.id.toLowerCase().includes(term));
  }).sort((a, b) => Number(b.current) - Number(a.current) || collator.compare(a.name, b.name)));
  const budget = $derived(baroBudget(catalog, favorites, data?.stock));
  const currencies = [['ducats', 'Ducats'], ['credits', 'Crédits']];
  $effect(() => {
    const text = wishQuery.trim();
    const exclude = Object.keys(favorites);
    wishResults = [];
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
    if (id) currentOnly = false;
    wishLimit = 100;
  }

  async function addCatalogFavorite(item) {
    if (!await setFavorite(item, 1)) return;
    wishQuery = '';
    query = '';
    unowned = false;
    currentOnly = false;
    favoritesOnly = true;
    chooseVisit('');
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
    <div><h2 id="baro-title">{visit?.name ?? 'Baro Ki’Teer'}</h2>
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
  <label><input type="checkbox" checked={wishAlerts}
    onchange={(event) => setWishAlerts(event.currentTarget.checked)}> M’alerter si Baro propose un favori</label>
  <details class="baro-catalog-search">
    <summary>Ajouter un objet du catalogue aux favoris</summary>
    <div class="baro-catalog-field">
      <label for="baro-wish-query">Recherche dans le catalogue complet</label>
      <input id="baro-wish-query" type="search" bind:value={wishQuery} maxlength="80">
    </div>
    <p role="status">{wishStatus}</p>
    {#if wishResults.length}
      <ul class="baro-candidates">
        {#each wishResults as item (item.id)}
          <li>
            <RelicImage image={item.image} fallback={item.fallbackImage} size={36} />
            <span>{item.name}</span>
            <button type="button" aria-label={'Ajouter ' + item.name + ' depuis le catalogue'}
              onclick={() => addCatalogFavorite(item)}>Ajouter</button>
          </li>
        {/each}
      </ul>
    {/if}
  </details>
  {#if data?.inventoryWarning && !data.stock.available}<p class="notice">{data.inventoryWarning}</p>{/if}
  {#if Object.keys(favorites).length}
    <section class="baro-budget" aria-label="Budget des favoris">
      <h3>Budget des favoris</h3>
      <div class="baro-budget-currencies">
        {#each currencies as [currency, label] (currency)}
          {@const amount = budget[currency]}
          <section aria-label={label}>
            <h4>{label}</h4>
            <dl>
              <dt>Coût total</dt><dd>{amount.total == null ? 'Inconnu' : number.format(amount.total)}</dd>
              <dt>Solde</dt><dd>{amount.balance == null ? 'Inconnu' : number.format(amount.balance)}</dd>
              {#if amount.shortfall != null}
                <dt>Manquant</dt><dd>{number.format(amount.shortfall)}</dd>
              {/if}
            </dl>
          </section>
        {/each}
      </div>
      {#if budget.unknownOffers}<p>{number.format(budget.unknownOffers)} offre(s) à tarif partiel.</p>{/if}
      {#if budget.absent}<p>{number.format(budget.absent)} favori(s) absent(s) de la visite en cours.</p>{/if}
    </section>
  {/if}
  <search class="baro-filters" aria-label="Filtrer les offres de Baro">
    <div><label for="baro-query">Rechercher un objet</label><input id="baro-query" type="search" bind:value={query}></div>
    <span><input id="baro-current" type="checkbox" checked={currentOnly}
      onchange={(event) => {
        currentOnly = event.currentTarget.checked;
        if (currentOnly) chooseVisit('');
      }}><label for="baro-current">Visite actuelle</label></span>
    {#if recordedVisits.length}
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
    <span><input id="baro-favorites" type="checkbox" bind:checked={favoritesOnly}><label for="baro-favorites">Favoris</label></span>
    <span><input id="baro-unowned" type="checkbox" bind:checked={unowned} disabled={!data?.stock?.available}>
      <label for="baro-unowned">Non possédés</label></span>
  </search>
  {#if historicalVisit}<p>Tarifs du {worldDate.format(historicalVisit.activation)} · Fin de la visite le {worldDate.format(historicalVisit.expiry)}</p>{/if}
  {#if data && !data.stock.available}<p>Importe un inventaire complet pour identifier les objets non possédés.</p>{/if}
  <p id="baro-results" role="status">{number.format(visible.length)} offre{visible.length === 1 ? '' : 's'}</p>
  {#if visible.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
    <div class="inventory-table baro-table" tabindex="0" role="region" aria-labelledby="baro-results">
      <table>
        <thead><tr><th scope="col">Objet</th><th scope="col">Ducats</th><th scope="col">Crédits</th>
          <th scope="col">{historicalVisit ? 'Visite sélectionnée' : 'Dernière visite connue'}</th><th scope="col">Inventaire</th><th scope="col">Favori</th></tr></thead>
        <tbody>
          {#each visible.slice(0, wishLimit) as offer (offer.id)}
            <tr>
              <th scope="row">{@render offerName(offer)}</th>
              <td>{offer.ducats == null ? '—' : number.format(offer.ducats)}</td>
              <td>{offer.credits == null ? '—' : number.format(offer.credits)}</td>
              <td>{offer.current ? 'En vente' : offer.lastSeen == null ? '—' : worldDate.format(offer.lastSeen)}</td>
              <td>{offer.owned == null ? 'Inconnu' : offer.owned ? 'Possédé' : 'Non possédé'}</td>
              <td>
                {#if offer.id.startsWith('/Lotus/')}
                  {#if favorites[offer.id]}
                    <label class="sr-only" for={'baro-quantity-' + offer.id}>Quantité souhaitée pour {offer.name}</label>
                    <input id={'baro-quantity-' + offer.id} type="number" min="1" max="99"
                      value={favorites[offer.id].quantity} onchange={(e) => {
                        const amount = e.currentTarget.valueAsNumber;
                        if (Number.isInteger(amount) && amount >= 1 && amount <= 99) setFavorite(offer, amount);
                        else e.currentTarget.value = favorites[offer.id].quantity;
                      }}>
                    <button type="button" onclick={() => setFavorite(offer, 0)} aria-label={'Retirer ' + offer.name + ' des favoris'}>Retirer</button>
                  {:else}
                    <button type="button" onclick={() => setFavorite(offer, 1)} aria-label={'Ajouter ' + offer.name + ' aux favoris'}>Ajouter</button>
                  {/if}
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
</section>

{#snippet offerName(offer)}
  {#if onSources && offer.id.startsWith('/Lotus/')}
    <button class="baro-source" type="button" aria-label={'Voir les sources de ' + offer.name}
      onclick={() => onSources(offer)}>{offer.name}</button>
  {:else}
    {offer.name}
  {/if}
{/snippet}

<style>
  .baro-filters { display: flex; flex-wrap: wrap; align-items: end; gap: .55rem 1rem; margin-block: 1.1rem; }
  .baro-filters > div { display: grid; gap: .25rem; }
  .baro-filters > span { display: flex; align-items: center; gap: .35rem; padding-block-end: .55rem; }
  input[type='checkbox'] { accent-color: var(--accent); }
  input[type='number'] { inline-size: 4.2rem; }
  .baro-budget { margin-block: 1rem; padding: .8rem 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .baro-budget h3, .baro-budget h4 { margin: 0; }
  .baro-budget-currencies { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: .75rem; margin-block-start: .65rem; }
  .baro-budget-currencies section { border: 1px solid var(--border); border-radius: .4rem; padding: .65rem; }
  .baro-budget-currencies dl { display: grid; grid-template-columns: 1fr auto; gap: .25rem .4rem; margin: .45rem 0 0; }
  .baro-budget-currencies dd { margin: 0; font-variant-numeric: tabular-nums; }
  .baro-source { color: var(--accent); background: transparent; padding: 0; border: 0; text-align: start; text-decoration: underline; }
  .baro-table thead { position: sticky; inset-block-start: 0; z-index: 1; background: var(--panel); }
  .baro-table { max-block-size: 50vh; }
  .baro-table table { min-inline-size: 45rem; }
  tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  td:last-child { white-space: nowrap; }
  .baro-visits { margin-block-start: 1rem; }
  .baro-catalog-search { margin-block: 1rem; }
  .baro-catalog-field { display: grid; gap: .3rem; max-inline-size: 30rem; margin-block-start: .5rem; }
  .baro-candidates { padding: 0; list-style: none; }
  .baro-candidates li { display: flex; align-items: center; gap: .5rem; margin-block: .4rem; }
  .baro-visits details { border-block-end: 1px solid var(--border); padding-block: .55rem; }
  .visit-offers { margin-block-start: .4rem; inline-size: 100%; }
  .visit-offers th { position: static; font-weight: normal; }
  .visit-offers thead th { font-weight: 600; }
  summary { cursor: pointer; }
</style>
