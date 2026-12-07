<script>
  import { onDestroy, onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { ayatanListingValue, ayatanSculpture } from './ayatanMarket.js';
  import MarketHistory from './MarketHistory.svelte';
  import { simulateSale } from './marketSimulation.js';
  import { evaluatedMarketAlert, favoriteKey, marketAlert, marketFavorites, marketAlertObservation, marketFavoriteLabel, marketSubtypeName as subtypeName, MARKET_FAVORITES_KEY, MAX_ALERT_PRICE } from './marketFavorites.js';

  let { initialItem, observed = $bindable(new Map()) } = $props();
  let query = $state('');
  let matches = $state.raw(null);
  let result = $state.raw(null);
  let rank = $state(null);
  let subtype = $state(null);
  let fullBook = $state(false);
  let pages = $state({ sell: 1, buy: 1 });
  const ordersPerPage = 15;
  let error = $state('');
  let busy = $state(false);
  let selected = $state.raw(null);
  let detail = $state(null);
  let copyFeedback = $state('');
  let copyTimer;
  let copyAttempt = 0;
  let favorites = $state.raw([]);
  let favoriteError = $state('');
  let offersHeading = $state(null);
  let tradeSheet = $state.raw(null);
  const checkDate = new Intl.DateTimeFormat('fr-FR', { timeStyle: 'short' });
  const amount = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const presence = (value) => ({ ingame: 'En jeu', online: 'En ligne', offline: 'Hors ligne' })[value] ?? 'Statut inconnu';
  const activeFavorite = $derived(result ? { slug: result.item.slug, name: result.item.name, rank, subtype } : null);
  const currentFavorite = $derived(activeFavorite && favorites.find((item) => favoriteKey(item) === favoriteKey(activeFavorite)));
  const sculpture = $derived(ayatanSculpture(result?.item.slug));
  let simulationStock = $state(null);
  let simulationQuantity = $state(1);
  let simulationStrategy = $state('match');
  let simulationCurrent = $state(undefined);
  const canSimulate = $derived(initialItem?.id && result?.item.game_ref === initialItem.id
    && result.item.max_rank === null && result.item.subtypes.length === 0);
  const simulation = $derived(canSimulate ? simulateSale({
    listings: result.sell, available: simulationStock, quantity: simulationQuantity,
    strategy: simulationStrategy, current: simulationCurrent,
  }) : null);
  const simulationReason = {
    'invalid-quantity': 'Indique une quantité entière positive.',
    'unknown-stock': 'Stock disponible à confirmer dans Inventaire.',
    'insufficient-stock': 'Le lot dépasse le stock disponible.',
    'missing-price': 'Aucune offre publique exploitable.',
    depth: 'La baisse est suspendue faute d’offres comparables.',
    'max-drop': 'La baisse est plafonnée par rapport à ton prix de référence.',
  };

  function saveFavorites(next) {
    try {
      localStorage.setItem(MARKET_FAVORITES_KEY, JSON.stringify(next));
      favorites = next;
      favoriteError = '';
    } catch { favoriteError = 'Impossible d’enregistrer la modification des favoris.'; }
  }

  function toggleFavorite(entry) {
    const key = favoriteKey(entry);
    const next = favorites.some((item) => favoriteKey(item) === key)
      ? favorites.filter((item) => favoriteKey(item) !== key)
      : marketFavorites([...favorites, entry]);
    saveFavorites(next);
  }

  function changeAlert(event) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const alert = marketAlert(form.get('side'), String(Number(form.get('price'))));
    if (!alert) { favoriteError = 'Indique un seuil positif avec deux décimales au maximum.'; return; }
    saveFavorites(favorites.map((item) => favoriteKey(item) === favoriteKey(currentFavorite) ? { ...item, alert } : item));
  }

  function removeAlert() {
    saveFavorites(favorites.map((item) => favoriteKey(item) === favoriteKey(currentFavorite)
      ? { slug: item.slug, name: item.name, rank: item.rank, subtype: item.subtype } : item));
  }

  function alertStatus(item) {
    const observation = observed.get(favoriteKey(item));
    if (!observation) return 'Seuil non vérifié';
    const match = evaluatedMarketAlert(observation.book, item.alert);
    const time = checkDate.format(observation.date);
    if (!match) return `Prix indisponible pour ce côté · ${time}`;
    const { platinum, per_trade: lot } = match.order;
    const price = `${amount.format(platinum)} platines / ${amount.format(lot)} ${lot === 1 ? 'unité' : 'unités'}`;
    return `${match.met ? 'Seuil atteint' : 'Seuil non atteint'} · ${price} · ${time}`;
  }

  async function openCatalogItem(item) {
    if (busy) return;
    if (await offers({ by: 'slug', value: item.slug }, item.rank, item.subtype)) {
      query = item.name;
      matches = null;
      await tick();
      offersHeading?.focus();
    }
  }

  async function loadTradeSheet(slug) {
    if (tradeSheet?.slug === slug && !tradeSheet.error) return;
    const request = { slug };
    tradeSheet = request;
    try {
      const data = await invoke('market_item_set', { slug });
      if (tradeSheet === request) tradeSheet = { slug, data };
    } catch (reason) {
      if (tradeSheet === request) tradeSheet = { slug, error: String(reason) };
    }
  }

  function clearListing() {
    selected = null;
    copyFeedback = '';
    copyAttempt++;
    clearTimeout(copyTimer);
  }

  async function showListing(side, listing) {
    clearListing();
    selected = { side, listing };
    await tick();
    if (selected?.listing === listing && detail && !detail.open) detail.showModal();
  }

  function whisper(side, listing) {
    if (!listing.player) return '';
    const rank = listing.rank == null ? '' : ` · rang ${listing.rank}`;
    const variant = listing.subtype ? ` · ${subtypeName(listing.subtype)}` : '';
    const stars = listing.amber_stars == null && listing.cyan_stars == null ? '' :
      ` · étoiles ambre ${listing.amber_stars ?? '?'} et cyan ${listing.cyan_stars ?? '?'}`;
    return `/w ${listing.player} Bonjour ! Je souhaite ${side === 'sell' ? 'acheter' : 'vendre'} ` +
      `${listing.per_trade} × ${result.item.name}${rank}${variant}${stars} pour ${listing.platinum} platines (warframe.market).`;
  }

  async function copyWhisper(text) {
    const attempt = ++copyAttempt;
    clearTimeout(copyTimer);
    copyFeedback = '';
    let message;
    try {
      await navigator.clipboard.writeText(text);
      message = 'Message copié.';
    } catch { message = 'Copie indisponible. Sélectionne le message pour le copier manuellement.'; }
    if (attempt !== copyAttempt) return;
    copyFeedback = message;
    copyTimer = setTimeout(() => { copyFeedback = ''; }, 4500);
  }

  onDestroy(() => { copyAttempt++; clearTimeout(copyTimer); });

  async function search(event) {
    event.preventDefault();
    if (busy || !query.trim()) return;
    busy = true;
    error = '';
    try {
      matches = await invoke('market_search', { query });
      clearListing();
      result = null;
    } catch (reason) {
      error = String(reason);
    } finally {
      busy = false;
    }
  }

  async function offers(key, requestedRank = null, requestedSubtype = null, full = false) {
    if (busy) return false;
    busy = true;
    error = '';
    try {
      result = await invoke('market_offers', { key, rank: requestedRank, subtype: requestedSubtype, full });
      clearListing();
      rank = requestedRank;
      subtype = requestedSubtype;
      fullBook = full;
      pages = { sell: 1, buy: 1 };
      const observedKey = favoriteKey({ slug: result.item.slug, rank, subtype });
      const next = new Map(observed);
      next.delete(observedKey);
      next.set(observedKey, marketAlertObservation(result, Date.now()));
      if (next.size > 30) next.delete(next.keys().next().value);
      observed = next;
      return true;
    } catch (reason) {
      error = String(reason);
      if (key.by === 'slug') {
        const next = new Map(observed);
        next.delete(favoriteKey({ slug: key.value, rank: requestedRank, subtype: requestedSubtype }));
        observed = next;
      }
      return false;
    } finally {
      busy = false;
    }
  }

  onMount(async () => {
    try { favorites = marketFavorites(JSON.parse(localStorage.getItem(MARKET_FAVORITES_KEY) ?? '[]')); }
    catch { favoriteError = 'Impossible de charger les favoris enregistrés.'; }
    if (initialItem?.slug) {
      await openCatalogItem(initialItem);
    } else if (initialItem) {
      query = initialItem.name;
      if (await offers({ by: 'gameRef', value: initialItem.id })) {
        await tick();
        offersHeading?.focus();
      }
    }
    if (typeof initialItem?.simulationStock === 'bigint' && initialItem.stockRevision) {
      try {
        const change = await invoke('inventory_snapshot', { force: false, seen: initialItem.stockRevision });
        if (change === null) simulationStock = initialItem.simulationStock;
      } catch {
        simulationStock = null;
      }
    }
  });
</script>

<header>
  <div><h1>Marché</h1><p>Offres publiques des joueurs en ligne · warframe.market</p></div>
</header>

<form class="market-form" onsubmit={search}>
  <label>Objet échangeable <input type="search" bind:value={query} maxlength="120" /></label>
  <button disabled={busy || !query.trim()}>Rechercher</button>
</form>

{#if busy}<p role="status">Consultation de warframe.market…</p>{/if}
{#if error}<p class="notice" role="alert">{error}</p>{/if}
{#if favoriteError}<p class="notice" role="alert">{favoriteError}</p>{/if}
{#if favorites.length}
  <section class="market-favorites" aria-labelledby="market-favorites-title">
    <h2 id="market-favorites-title">Favoris</h2>
    <ul>
      {#each favorites as item (favoriteKey(item))}
        {@const label = marketFavoriteLabel(item)}
        <li><button type="button" disabled={busy} onclick={() => openCatalogItem(item)}>{label}</button>
          <button type="button" aria-label={'Retirer le favori ' + label} onclick={() => toggleFavorite(item)}>×</button>
          {#if item.alert}<small>{alertStatus(item)}</small>{/if}</li>
      {/each}
    </ul>
  </section>
{/if}

{#if matches}
  <div class="market-results">
    {#each matches as item (item.slug)}
      <button disabled={busy} aria-pressed={result?.item.slug === item.slug}
        onclick={() => offers({ by: 'slug', value: item.slug })}>{item.name}</button>
    {:else}
      <p>Aucun objet trouvé.</p>
    {/each}
  </div>
{/if}

{#if result}
  <section class="market-offers" aria-label="Offres">
    <div class="market-item-heading">
      <h2 tabindex="-1" bind:this={offersHeading}>{result.item.name}</h2>
      <button type="button" aria-pressed={Boolean(currentFavorite)} aria-label={'Favori · ' + result.item.name}
        onclick={() => toggleFavorite(activeFavorite)}>Favori</button>
    </div>
    {#key result.item.slug}
      {@const slug = result.item.slug}
      <MarketHistory {slug} />
      <details class="market-trade-sheet" ontoggle={(event) => {
        if (event.currentTarget.open) loadTradeSheet(slug);
      }}>
        <summary>Fiche d’échange</summary>
        {#if tradeSheet?.slug === slug}
          {#if tradeSheet.data}
            {@const { item, root, components, incomplete } = tradeSheet.data}
            <dl class="market-detail-metrics">
              <div><dt>Taxe de l’objet</dt><dd>{item.trading_tax === null ? 'Inconnue' : amount.format(item.trading_tax) + ' crédits'}</dd></div>
              {#if item.req_mastery_rank !== null}<div><dt>Maîtrise requise</dt><dd>{item.req_mastery_rank}</dd></div>{/if}
              {#if item.ducats !== null}<div><dt>Valeur en ducats</dt><dd>{amount.format(item.ducats)}</dd></div>{/if}
            </dl>
            {#if root && root.slug !== slug}
              <button type="button" disabled={busy} onclick={() => openCatalogItem(root)}>Offres · {root.name}</button>
            {/if}
            {#if components.length}
              <h3>Pièces de l’ensemble</h3>
              <ul class="market-set-parts">
                {#each components as piece}
                  <li>
                    {#if piece.slug === slug}
                      <strong>{piece.name}</strong>
                    {:else}
                      <button type="button" disabled={busy} onclick={() => openCatalogItem(piece)}>{piece.name}</button>
                    {/if}
                    <span>{piece.quantity_in_set === null ? 'Quantité inconnue' : '×' + amount.format(piece.quantity_in_set)}</span>
                  </li>
                {/each}
              </ul>
            {/if}
            {#if incomplete}<p>Warframe.market fournit une composition incomplète pour cet ensemble.</p>{/if}
          {:else if tradeSheet.error}
            <p class="notice" role="alert">{tradeSheet.error}</p>
            <button type="button" onclick={() => loadTradeSheet(slug)}>Réessayer</button>
          {:else}
            <p role="status">Chargement de la fiche…</p>
          {/if}
        {/if}
      </details>
    {/key}
    {#if currentFavorite}
      {#key favoriteKey(currentFavorite)}
        <details class="market-alert">
          <summary>Alerte de prix</summary>
          <form class="market-form" onsubmit={changeAlert}>
            <label>Règle<select name="side" value={currentFavorite.alert?.side ?? 'buy'}>
              <option value="buy">Acheter au plus à</option><option value="sell">Vendre au moins à</option>
            </select></label>
            <label>Platines par unité<input name="price" type="number" min="0.01" max={MAX_ALERT_PRICE} step="0.01" required value={currentFavorite.alert?.price ?? ''}></label>
            <button type="submit">Enregistrer</button>
            {#if currentFavorite.alert}<button type="button" onclick={removeAlert}>Retirer l’alerte</button>{/if}
          </form>
          <p>Vérification lors de la consultation des offres de ce favori.</p>
          {#if currentFavorite.alert}
            <p role="status">{alertStatus(currentFavorite)}</p>
            <button type="button" disabled={busy} onclick={() => offers({ by: 'slug', value: currentFavorite.slug }, currentFavorite.rank, currentFavorite.subtype, fullBook)}>Vérifier le prix</button>
          {/if}
        </details>
      {/key}
    {/if}
    {#key result.item.slug}
      <form class="market-form" onsubmit={(event) => {
        event.preventDefault();
        const values = new FormData(event.currentTarget);
        const selectedRank = values.get('rank');
        const showFullBook = event.submitter?.name === 'toggle-book' ? !fullBook : fullBook;
        offers({ by: 'slug', value: result.item.slug },
          selectedRank ? Number(selectedRank) : null, values.get('subtype') || null, showFullBook);
      }}>
        {#if result.item.max_rank !== null}
          <label>Rang
            <select name="rank" value={rank === null ? '' : String(rank)} disabled={busy}>
              <option value="">Tous</option>
              {#each Array.from({ length: result.item.max_rank + 1 }, (_, index) => index) as value (value)}
                <option value={String(value)}>{value}</option>
              {/each}
            </select>
          </label>
        {/if}
        {#if result.item.subtypes.length}
          <label>Variante
            <select name="subtype" value={subtype ?? ''} disabled={busy}>
              <option value="">Toutes</option>
              {#each result.item.subtypes as value (value)}
                <option {value}>{subtypeName(value)}</option>
              {/each}
            </select>
          </label>
        {/if}
        <button disabled={busy}>{result.item.subtypes.length || result.item.max_rank !== null ? 'Appliquer aux offres' : 'Actualiser les offres'}</button>
        <button name="toggle-book" disabled={busy}>
          {fullBook ? 'Revenir aux meilleures offres' : 'Voir toutes les offres en ligne'}
        </button>
      </form>
    {/key}
    {#if canSimulate}
      <details>
        <summary>Simuler un prix de vente</summary>
        <div class="market-form">
          <label>Unités par lot <input type="number" min="1" step="1" bind:value={simulationQuantity}></label>
          <label>Stratégie
            <select bind:value={simulationStrategy}>
              <option value="match">Meilleure offre</option>
              <option value="minus-one">Un platine de moins par unité</option>
            </select>
          </label>
          <label>Prix de référence par lot <input type="number" min="1" step="1" bind:value={simulationCurrent}></label>
        </div>
        {#if simulationStock !== null}<p>Stock disponible à l’ouverture · {amount.format(simulationStock)}</p>{/if}
        <p role="status">
          {#if simulation?.price != null}{amount.format(simulation.price)} platines par lot. {/if}
          {simulationReason[simulation?.reason] ?? ''}
        </p>
      </details>
    {/if}
    <div class="market-grid">
      {#each [['sell', 'Ventes', result.sell], ['buy', 'Achats', result.buy]] as [side, title, listings] (side)}
        {@const totalPages = Math.ceil(listings.length / ordersPerPage)}
        {@const page = pages[side]}
        <section>
          <h3>{title}{fullBook ? ' · ' + amount.format(listings.length) : ''}</h3>
          {#if listings.length}
            <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
            <div class="inventory-table market-table" tabindex="0" role="region" aria-label={title}>
              <table aria-label={title}>
                <thead><tr><th scope="col">Joueur</th><th scope="col">Platines / lot</th>
                  {#if fullBook}<th scope="col" aria-sort={side === 'sell' ? 'ascending' : 'descending'}>Platines / unité</th>{/if}
                  <th scope="col">Stock</th><th scope="col">Lot</th>
                  {#if result.item.max_rank !== null}<th scope="col">Rang</th>{/if}
                  {#if result.item.subtypes.length}<th scope="col">Variante</th>{/if}
                  {#if sculpture}<th scope="col">Endo / platine</th>{/if}
                </tr></thead>
                <tbody>
                  {#each listings.slice((page - 1) * ordersPerPage, page * ordersPerPage) as listing}
                    <tr>
                      <td><button class="listing-button" type="button" aria-haspopup="dialog"
                        aria-label={(listing.player ?? 'Détail') + ' · ' + listing.platinum + ' platines par lot'}
                        onclick={() => showListing(side, listing)}>{listing.player ?? 'Détail'}</button>
                        {#if listing.status}<small class="market-presence">{presence(listing.status)}</small>{/if}
                      </td>
                      <td>{listing.platinum}</td>
                      {#if fullBook}<td>{amount.format(listing.platinum / listing.per_trade)}</td>{/if}
                      <td>{listing.quantity}</td><td>{listing.per_trade}</td>
                      {#if result.item.max_rank !== null}<td>{listing.rank ?? '—'}</td>{/if}
                      {#if result.item.subtypes.length}<td>{subtypeName(listing.subtype) ?? '—'}</td>{/if}
                      {#if sculpture}
                        {@const { endoPerPlatinum } = ayatanListingValue(sculpture, listing)}
                        <td>{endoPerPlatinum === null ? '—' : amount.format(endoPerPlatinum)}</td>
                      {/if}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
            {#if totalPages > 1}
              <nav class="market-pagination" aria-label={'Pagination · ' + title}>
                <button type="button" disabled={page === 1} onclick={() => { pages[side]--; }}>Précédente</button>
                <span role="status">Page {page} / {totalPages}</span>
                <button type="button" disabled={page === totalPages} onclick={() => { pages[side]++; }}>Suivante</button>
              </nav>
            {/if}
          {:else}
            <p>Aucune offre en ligne.</p>
          {/if}
        </section>
      {/each}
    </div>
    {#if selected}
      {@const listing = selected.listing}
      {@const message = whisper(selected.side, listing)}
      {@const ayatan = sculpture ? ayatanListingValue(sculpture, listing) : null}
      <dialog class="market-detail" aria-labelledby="market-detail-title" bind:this={detail} onclose={clearListing}>
        <div class="market-detail-heading">
          <div>
            <h1 id="market-detail-title">{result.item.name}</h1>
            <p>{selected.side === 'sell' ? 'Annonce de vente' : 'Annonce d’achat'}{listing.player ? ' · ' + listing.player : ''} · {presence(listing.status)}</p>
          </div>
          <form method="dialog"><button>Fermer</button></form>
        </div>
        <dl class="market-detail-metrics">
          <div><dt>Platines par lot</dt><dd>{amount.format(listing.platinum)}</dd></div>
          <div><dt>Platines par unité</dt><dd>{amount.format(listing.platinum / listing.per_trade)}</dd></div>
          <div><dt>Unités par lot</dt><dd>{amount.format(listing.per_trade)}</dd></div>
          <div><dt>{selected.side === 'sell' ? 'Quantité disponible' : 'Quantité recherchée'}</dt><dd>{amount.format(listing.quantity)}</dd></div>
          {#if listing.rank != null}<div><dt>Rang</dt><dd>{listing.rank}</dd></div>{/if}
          {#if listing.subtype}<div><dt>Variante</dt><dd>{subtypeName(listing.subtype)}</dd></div>{/if}
          {#if ayatan}
            <div><dt>Étoiles Ayatan</dt><dd>{ayatan.stars.amber} ambre · {ayatan.stars.cyan} cyan</dd></div>
            <div><dt>Endo par sculpture</dt><dd>{amount.format(ayatan.endo)}</dd></div>
            {#if ayatan.endoPerPlatinum !== null}
              <div><dt>Endo par platine</dt><dd>{amount.format(ayatan.endoPerPlatinum)}</dd></div>
            {/if}
          {/if}
        </dl>
        {#if message}
          <label for="market-whisper">Message à coller dans le chat de Warframe</label>
          <textarea id="market-whisper" value={message} readonly rows="2"
            oncommand={(event) => { if (event.command === '--copy') copyWhisper(message); }}></textarea>
          <button type="button" class="market-copy" command="--copy" commandfor="market-whisper"
            onclick={() => { if (!('CommandEvent' in window)) copyWhisper(message); }}>Copier le message</button>
          <span role="status">{copyFeedback}</span>
        {/if}
      </dialog>
    {/if}
  </section>
{/if}

<style>
  .market-alert, .market-trade-sheet { margin-block: .7rem; }
  .market-alert summary, .market-trade-sheet summary { cursor: pointer; }
  .market-set-parts { display: grid; gap: .4rem; margin-block: .4rem; padding-inline-start: 1.25rem; }
  .market-set-parts span { margin-inline-start: .4rem; color: var(--muted); }
  .market-favorites small { flex-basis: 100%; color: var(--muted); }
  .market-item-heading, .market-favorites ul, .market-favorites li { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; }
  .market-item-heading h2 { margin: 0 .4rem 0 0; }
  .market-favorites h2 { margin-block-end: .4rem; }
  .market-favorites ul { list-style: none; margin: 0; padding: 0; }
  .market-form { display: flex; flex-wrap: wrap; align-items: end; gap: .75rem; margin-block: 1rem; }
  .market-form label { display: grid; gap: .25rem; color: var(--muted); }
  input { width: min(22rem, 100%); }
  .market-results { display: flex; flex-wrap: wrap; gap: .4rem; max-height: 12rem; overflow: auto; padding: .25rem; }
  .market-offers { margin-top: 1.25rem; border-top: 1px solid var(--border); padding-top: 1rem; }
  .market-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr)); gap: 1rem; }
  .market-grid section { min-width: 0; }
  .market-grid h3 { margin: 0 0 .45rem; color: var(--accent); }
  .market-table { margin: 0; }
  .market-table td { font-variant-numeric: tabular-nums; white-space: nowrap; }
  .market-pagination { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; margin-block-start: .5rem; }
  .listing-button, .market-copy { min-inline-size: 24px; min-block-size: 24px; }
  .market-presence { display: block; color: var(--muted); }
  .market-detail { inline-size: min(40rem, calc(100% - 2rem)); max-block-size: calc(100% - 2rem); padding: 1.25rem; border: 1px solid var(--border); border-radius: .6rem; background: var(--panel); color: inherit; }
  .market-detail:modal { overscroll-behavior: contain; }
  .market-detail::backdrop { background: rgb(0 0 0 / 55%); overflow: hidden; overscroll-behavior: contain; }
  .market-detail-heading { display: flex; justify-content: space-between; align-items: start; gap: .75rem; }
  .market-detail-heading h1 { margin-block: 0 .25rem; font-size: 1.25rem; overflow-wrap: anywhere; }
  .market-detail-heading p { margin: 0; color: var(--muted); overflow-wrap: anywhere; }
  .market-detail-metrics { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr)); gap: .75rem; margin-block: 1rem; }
  .market-detail-metrics dt { color: var(--muted); }
  .market-detail-metrics dd { margin: 0; font-variant-numeric: tabular-nums; }
  .market-detail label { display: block; }
  .market-detail textarea { display: block; inline-size: 100%; margin-block: .4rem; resize: vertical; }
  .market-detail [role="status"] { margin-inline-start: .5rem; }
</style>
