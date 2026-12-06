<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { worldDate, remaining } from './worldDisplay.js';

  let { visit, now } = $props();
  const WISHES = 'wfhelper-rust:baro-wishes';
  const number = new Intl.NumberFormat('fr-FR');
  const collator = new Intl.Collator('fr-FR');
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let query = $state('');
  let unowned = $state(false);
  let favoritesOnly = $state(false);
  let currentOnly = $state(false);
  let visitsShown = $state(10);
  let openVisits = $state.raw(new Set());
  let favorites = $state({});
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
  const visible = $derived(catalog.filter(offer => {
    const tokens = query.toLowerCase().trim().split(/\s+/).filter(Boolean);
    return (!unowned || offer.owned === false)
      && (!favoritesOnly || favorites[offer.id])
      && (!currentOnly || offer.current)
      && tokens.every(term => offer.name.toLowerCase().includes(term) || offer.id.toLowerCase().includes(term));
  }));
  const budget = $derived.by(() => {
    let ducats = 0, credits = 0, unknown = 0, absent = 0;
    for (const offer of catalog) {
      const quantity = favorites[offer.id]?.quantity ?? 0;
      if (!quantity) continue;
      if (!offer.current) { absent++; continue; }
      if (offer.ducats == null || offer.credits == null) unknown++;
      ducats += (offer.ducats ?? 0) * quantity;
      credits += (offer.credits ?? 0) * quantity;
    }
    return { ducats, credits, unknown, absent };
  });

  async function load(reload = false) {
    if (busy) return;
    busy = true;
    error = '';
    try { data = await invoke('baro_catalog', { reload }); }
    catch (reason) { error = String(reason); }
    finally { busy = false; }
  }

  function setFavorite(offer, quantity) {
    if (quantity > 0) {
      favorites[offer.id] = { name: offer.name, quantity };
    } else {
      delete favorites[offer.id];
    }
    try { localStorage.setItem(WISHES, JSON.stringify(favorites)); }
    catch { error = 'Les favoris sont conservés pour cette session.'; }
  }

  function toggleVisit(id, isOpen) {
    const next = new Set(openVisits);
    if (isOpen) next.add(id);
    else next.delete(id);
    openVisits = next;
  }

  onMount(() => {
    try {
      const saved = JSON.parse(localStorage.getItem(WISHES) ?? '{}');
      favorites = Object.fromEntries(Object.entries(saved)
        .filter(([id, item]) => id.startsWith('/Lotus/') && item && typeof item.name === 'string'
          && Number.isInteger(item.quantity) && item.quantity >= 1 && item.quantity <= 99));
    } catch {}
    load();
  });
</script>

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
  {#if data?.inventoryWarning && !data.stock.available}<p class="notice">{data.inventoryWarning}</p>{/if}
  {#if Object.keys(favorites).length}
    <section class="baro-budget" aria-label="Budget des favoris">
      <h3>Budget des favoris</h3>
      <p>{number.format(budget.ducats)} ducats · {number.format(budget.credits)} crédits
        {#if budget.unknown} · tarifs partiels{/if}</p>
      {#if budget.absent}<p>{number.format(budget.absent)} favori(s) absent(s) de la visite en cours.</p>{/if}
      {#if !budget.unknown && (data?.stock?.ducats != null || data?.stock?.credits != null)}
        <p>
          {#if data.stock.ducats != null}{number.format(Math.max(0, budget.ducats - data.stock.ducats))} ducats manquants{/if}
          {#if data.stock.ducats != null && data.stock.credits != null} · {/if}
          {#if data.stock.credits != null}{number.format(Math.max(0, budget.credits - data.stock.credits))} crédits manquants{/if}
        </p>
      {/if}
    </section>
  {/if}
  <search class="baro-filters" aria-label="Filtrer les offres de Baro">
    <div><label for="baro-query">Rechercher un objet</label><input id="baro-query" type="search" bind:value={query}></div>
    <span><input id="baro-current" type="checkbox" bind:checked={currentOnly}><label for="baro-current">Visite actuelle</label></span>
    <span><input id="baro-favorites" type="checkbox" bind:checked={favoritesOnly}><label for="baro-favorites">Favoris</label></span>
    <span><input id="baro-unowned" type="checkbox" bind:checked={unowned} disabled={!data?.stock?.available}>
      <label for="baro-unowned">Non possédés</label></span>
  </search>
  {#if data && !data.stock.available}<p>Importe un inventaire complet pour identifier les objets non possédés.</p>{/if}
  <p id="baro-results" role="status">{number.format(visible.length)} offre{visible.length === 1 ? '' : 's'}</p>
  {#if visible.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable results need a keyboard focus target.) -->
    <div class="inventory-table baro-table" tabindex="0" role="region" aria-labelledby="baro-results">
      <table>
        <thead><tr><th scope="col">Objet</th><th scope="col">Ducats</th><th scope="col">Crédits</th>
          <th scope="col">Dernière visite connue</th><th scope="col">Inventaire</th><th scope="col">Favori</th></tr></thead>
        <tbody>
          {#each visible as offer (offer.id)}
            <tr>
              <th scope="row">{offer.name}</th>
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
                    <tr><th scope="row">{offer.name}</th>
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

<style>
  .baro-filters { display: flex; flex-wrap: wrap; align-items: end; gap: .55rem 1rem; margin-block: 1.1rem; }
  .baro-filters > div { display: grid; gap: .25rem; }
  .baro-filters > span { display: flex; align-items: center; gap: .35rem; padding-block-end: .55rem; }
  input[type='checkbox'] { accent-color: var(--accent); }
  input[type='number'] { inline-size: 4.2rem; }
  .baro-budget { margin-block: 1rem; padding: .8rem 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .baro-budget h3 { margin: 0; }
  .baro-table { max-block-size: 50vh; }
  .baro-table table { min-inline-size: 45rem; }
  tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  td:last-child { white-space: nowrap; }
  .baro-visits { margin-block-start: 1rem; }
  .baro-visits details { border-block-end: 1px solid var(--border); padding-block: .55rem; }
  .visit-offers { margin-block-start: .4rem; inline-size: 100%; }
  .visit-offers th { position: static; font-weight: normal; }
  .visit-offers thead th { font-weight: 600; }
  summary { cursor: pointer; }
</style>
