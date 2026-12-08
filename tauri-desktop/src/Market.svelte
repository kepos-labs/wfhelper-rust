<script>
  import { onDestroy, onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { ayatanListingValue, ayatanSculpture } from './ayatanMarket.js';
  import MarketHistory from './MarketHistory.svelte';
  import RelicImage from './RelicImage.svelte';
  import { simulateSale } from './marketSimulation.js';
  import { evaluatedMarketAlert, favoriteKey, marketAlert, marketFavorites, marketAlertObservation, marketFavoriteLabel, marketSubtypeName as subtypeName, MARKET_FAVORITES_KEY, MAX_ALERT_PRICE } from './marketFavorites.js';

  let { initialItem, observed = $bindable(new Map()) } = $props();
  let query = $state('');
  let matches = $state.raw(null);
  let searchInput = $state(null);
  let searchFocused = $state(false);
  let activeMatch = $state(0);
  let searchTimer;
  let searchAttempt = 0;
  let searchError = $state('');
  const searchId = $props.id();
  const suggestionsOpen = $derived(searchFocused && Boolean(matches?.length));
  let result = $state.raw(null);
  let presentation = $state.raw(null);
  const itemId = $derived(result?.item.game_ref);
  const creditsIcon = new URL('../../assets/Bounties/Credits.png', import.meta.url).href;
  let tab = $state('browse');
  let content = $state('orders');
  let historyOpened = $state(false);
  let side = $state('sell');
  let status = $state('ingame');
  let rank = $state(null);
  let subtype = $state(null);
  let minPrice = $state(undefined);
  let maxPrice = $state(undefined);
  const rowBatch = 50;
  let rowLimit = $state(rowBatch);
  let checkedAt = $state(null);
  let autoRefreshTimer;
  let error = $state('');
  let busy = $state(false);
  let selected = $state.raw(null);
  let detail = $state(null);
  let listingTrigger;
  let copyFeedback = $state('');
  let copiedListing = $state.raw(null);
  let copyTimer;
  let copyAttempt = 0;
  let favorites = $state.raw([]);
  let favoriteError = $state('');
  let offersHeading = $state(null);
  let sheet = $state(null);
  let tradeSheet = $state.raw(null);
  const checkDate = new Intl.DateTimeFormat('fr-FR', { timeStyle: 'short' });
  const amount = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const presence = (value) => ({ ingame: 'En jeu', online: 'En ligne', offline: 'Hors ligne' })[value] ?? 'Statut inconnu';
  const activeFavorite = $derived(result ? { slug: result.item.slug, name: result.item.name, rank, subtype } : null);
  const currentFavorite = $derived(activeFavorite && favorites.find((item) => favoriteKey(item) === favoriteKey(activeFavorite)));
  const sculpture = $derived(ayatanSculpture(result?.item.slug));
  const rows = $derived((result?.[side] ?? []).filter((listing) => {
    const unitPrice = listing.platinum / listing.per_trade;
    return (status === 'all' || listing.status === status)
      && (rank === null || listing.rank === rank)
      && (!(minPrice > 0) || unitPrice >= minPrice)
      && (!(maxPrice > 0) || unitPrice <= maxPrice);
  }));
  const availableRank = $derived(result?.item.max_rank ?? null);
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

  function changeAlert(event, favorite) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    const alert = marketAlert(form.get('side'), String(Number(form.get('price'))));
    if (!alert) { favoriteError = 'Indique un seuil positif avec deux décimales au maximum.'; return; }
    saveFavorites(favorites.map((item) => favoriteKey(item) === favoriteKey(favorite) ? { ...item, alert } : item));
  }

  function removeAlert(favorite) {
    saveFavorites(favorites.map((item) => favoriteKey(item) === favoriteKey(favorite)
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
    const fromAlerts = tab === 'alerts';
    clearSearchRequest();
    searchFocused = false;
    tab = 'browse';
    content = 'orders';
    const defaultSubtype = item.subtypes?.includes('regular') && item.subtypes.includes('atragraph') ? 'regular' : null;
    if (await offers({ by: 'slug', value: item.slug }, item.rank ?? null, item.subtype ?? defaultSubtype)) {
      query = item.name;
      matches = null;
      if (fromAlerts) {
        await tick();
        offersHeading?.focus();
      }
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
    copiedListing = null;
    copyFeedback = '';
    copyAttempt++;
    clearTimeout(copyTimer);
  }

  async function showListing(event, side, listing) {
    clearListing();
    listingTrigger = event.currentTarget;
    selected = { side, listing };
    await tick();
    if (selected?.listing === listing && detail && !detail.open) detail.showModal();
  }

  async function closeListing() {
    const trigger = listingTrigger;
    listingTrigger = null;
    clearListing();
    await tick();
    if (trigger?.isConnected) trigger.focus({ preventScroll: true });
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

  async function copyWhisper(text, listing = null) {
    const attempt = ++copyAttempt;
    clearTimeout(copyTimer);
    copyFeedback = '';
    let message;
    try {
      await navigator.clipboard.writeText(text);
      message = 'Message copié.';
    } catch { message = 'Copie indisponible. Sélectionne le message pour le copier manuellement.'; }
    if (attempt !== copyAttempt) return;
    copiedListing = message === 'Message copié.' ? listing : null;
    copyFeedback = message;
    copyTimer = setTimeout(() => { copyFeedback = ''; copiedListing = null; }, 2500);
  }

  function clearSearchRequest() {
    searchAttempt++;
    clearTimeout(searchTimer);
  }

  function searchSoon(event) {
    query = event.currentTarget.value;
    searchFocused = true;
    clearSearchRequest();
    matches = null;
    searchError = '';
    const value = query.trim();
    if (value.length >= 2) searchTimer = setTimeout(() => loadSearch(value), 180);
  }

  async function loadSearch(value) {
    const attempt = ++searchAttempt;
    try {
      const results = await invoke('market_search', { query: value });
      if (attempt !== searchAttempt) return;
      matches = results.slice(0, 8);
      activeMatch = 0;
    } catch (reason) {
      if (attempt === searchAttempt) searchError = String(reason);
    }
  }

  function handleSearchKeys(event) {
    if (event.isComposing) return;
    if (event.key === 'Escape') {
      searchFocused = false;
      return;
    }
    if (suggestionsOpen && ['ArrowDown', 'ArrowUp'].includes(event.key)) {
      event.preventDefault();
      activeMatch = (activeMatch + (event.key === 'ArrowDown' ? 1 : -1) + matches.length) % matches.length;
    }
    if (suggestionsOpen && event.key === 'Tab' && !event.shiftKey && !busy) {
      event.preventDefault();
      void openCatalogItem(matches[activeMatch]);
    }
  }

  function search(event) {
    event.preventDefault();
    if (busy || query.trim().length < 2) return;
    if (suggestionsOpen) void openCatalogItem(matches[activeMatch]);
    else {
      clearSearchRequest();
      searchFocused = true;
      void loadSearch(query.trim());
    }
  }

  function clearSearch() {
    clearSearchRequest();
    query = '';
    matches = null;
    searchError = '';
    searchInput?.focus();
  }

  function recordObservation(book, selectedRank, variant) {
    const scoped = selectedRank === null ? book : {
      sell: book.sell.filter(listing => listing.rank === selectedRank),
      buy: book.buy.filter(listing => listing.rank === selectedRank),
    };
    const observedKey = favoriteKey({ slug: book.item.slug, rank: selectedRank, subtype: variant });
    const next = new Map(observed);
    next.delete(observedKey);
    next.set(observedKey, marketAlertObservation(scoped, Date.now()));
    if (next.size > 30) next.delete(next.keys().next().value);
    observed = next;
  }

  function selectRank(value) {
    rank = value;
    rowLimit = rowBatch;
    recordObservation(result, rank, subtype);
  }

  async function offers(key, requestedRank = null, requestedSubtype = null, background = false) {
    if (busy) return false;
    busy = true;
    error = '';
    try {
      let book = await invoke('market_offers', { key, rank: null, subtype: requestedSubtype, full: true });
      if (requestedSubtype === null && book.item.subtypes.includes('regular') && book.item.subtypes.includes('atragraph')) {
        requestedSubtype = 'regular';
        book = await invoke('market_offers', { key: { by: 'slug', value: book.item.slug }, rank: null, subtype: requestedSubtype, full: true });
      }
      if (result?.item.slug !== book.item.slug) historyOpened = false;
      result = book;
      if (!background) {
        clearListing();
        rank = requestedRank;
        subtype = requestedSubtype;
        rowLimit = rowBatch;
      }
      checkedAt = Date.now();
      recordObservation(book, rank, subtype);
      void loadTradeSheet(book.item.slug);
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

  async function checkAlert(item) {
    if (busy) return;
    busy = true;
    favoriteError = '';
    try {
      const book = await invoke('market_offers', {
        key: { by: 'slug', value: item.slug }, rank: item.rank, subtype: item.subtype, full: true,
      });
      recordObservation(book, item.rank, item.subtype);
    } catch (reason) {
      favoriteError = String(reason);
    } finally { busy = false; }
  }

  function variantChanged(event) {
    const control = event.currentTarget;
    const value = control.value || null;
    void offers({ by: 'slug', value: result.item.slug }, rank, value).then(loaded => {
      if (!loaded && control.isConnected) control.value = subtype ?? '';
    });
  }

  async function openItemLink(wiki = false) {
    error = '';
    try {
      if (wiki) await invoke('wiki_open_page', { page: result.item.name, itemId });
      else await invoke('market_open_item', { slug: result.item.slug });
    } catch (reason) { error = String(reason); }
  }

  $effect(() => {
    const id = itemId;
    presentation = null;
    if (typeof id !== 'string' || !id.startsWith('/Lotus/')) return;
    let active = true;
    void invoke('world_item_detail', { id }).then(value => {
      if (active) presentation = value;
    }).catch(() => {});
    return () => { active = false; };
  });

  onDestroy(() => {
    clearSearchRequest();
    clearInterval(autoRefreshTimer);
    copyAttempt++;
    clearTimeout(copyTimer);
  });

  onMount(async () => {
    autoRefreshTimer = setInterval(() => {
      if (!document.hidden && result && !selected && tab === 'browse' && content === 'orders') {
        void offers({ by: 'slug', value: result.item.slug }, rank, subtype, true);
      }
    }, 45_000);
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

<section class="market-view" data-market-view>
  <header class="market-heading"><h1>{tab === 'alerts' ? 'Alertes du marché' : 'Parcourir warframe.market'}</h1></header>
  <div class="market-header-tabs" role="group" aria-label="Marché">
    <button type="button" aria-pressed={tab === 'browse'} onclick={() => { tab = 'browse'; }}>Parcourir</button>
    <button type="button" aria-pressed={tab === 'alerts'} onclick={() => { tab = 'alerts'; }}>Alertes</button>
  </div>

  {#if favoriteError}<p class="market-feedback market-error" role="alert">{favoriteError}</p>{/if}
  {#if error}<p class="market-feedback market-error" role="alert">{error}</p>{/if}

  {#if tab === 'alerts'}
    <section class="market-alerts" aria-label="Alertes du marché">
      {#each favorites as item (favoriteKey(item))}
        <article class="market-alert">
          <div class="market-alert-heading">
            <h2>{marketFavoriteLabel(item)}</h2>
            <button type="button" class="market-link" disabled={busy} onclick={() => openCatalogItem(item)}>Ouvrir les offres</button>
          </div>
          {@render alertForm(item)}
        </article>
      {:else}
        <p class="market-empty">Enregistre un objet en favori pour définir une alerte de prix.</p>
      {/each}
    </section>
  {:else}
    <div class="market-browse">
      <div class="market-search-row">
        <form class="market-search" onsubmit={search}>
          <div class="market-search-control">
            <input id={searchId} type="search" role="combobox" aria-label="Objet échangeable"
              aria-expanded={suggestionsOpen} aria-autocomplete="list" aria-controls={suggestionsOpen ? searchId + '-suggestions' : undefined}
              aria-activedescendant={suggestionsOpen ? searchId + '-' + activeMatch : undefined}
              autocomplete="off" placeholder="Rechercher un objet échangeable…" maxlength="120" value={query} bind:this={searchInput}
              oninput={searchSoon} onfocus={() => { searchFocused = true; }} onblur={() => { searchFocused = false; }} onkeydown={handleSearchKeys} />
            {#if query}
              <button type="button" class="market-clear" aria-label="Effacer la recherche"
                onpointerdown={(event) => event.preventDefault()} onclick={clearSearch}>×</button>
            {/if}
            <button class="market-search-button" aria-label="Rechercher" disabled={query.trim().length < 2 || busy}
              onpointerdown={(event) => event.preventDefault()}>
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
                <circle cx="11" cy="11" r="7" /><path d="M21 21l-4.35-4.35" />
              </svg>
            </button>
          </div>
          {#if suggestionsOpen}
            <div class="market-suggestions" id={searchId + '-suggestions'} role="listbox" aria-label="Objets trouvés">
              {#each matches as item, index (item.slug)}
                <button type="button" role="option" tabindex="-1" aria-selected={index === activeMatch}
                  id={searchId + '-' + index} onpointerdown={(event) => event.preventDefault()}
                  onclick={() => openCatalogItem(item)}>
                  <span class="market-suggestion-image" aria-hidden="true">{@render missingArt()}</span>
                  {item.name}
                </button>
              {/each}
            </div>
          {/if}
        </form>
        <button type="button" class="market-save" aria-label="Favori" title={currentFavorite ? 'Retirer le favori' : 'Enregistrer dans les favoris'}
          disabled={!activeFavorite} aria-pressed={Boolean(currentFavorite)} onclick={() => toggleFavorite(activeFavorite)}>★</button>
      </div>

      {#if favorites.length}
        <div class="market-favorites" aria-label="Favoris">
          <span>Favoris</span>
          {#each favorites as item (favoriteKey(item))}
            {@const label = marketFavoriteLabel(item)}
            <div class="market-favorite" class:current={currentFavorite && favoriteKey(item) === favoriteKey(currentFavorite)}>
              <button type="button" disabled={busy} onclick={() => openCatalogItem(item)}>{label}</button>
              <button type="button" aria-label={'Retirer le favori ' + label} onclick={() => toggleFavorite(item)}>×</button>
            </div>
          {/each}
        </div>
      {/if}

      {#if searchError}<p class="market-feedback market-error" role="alert">{searchError}</p>
      {:else if searchFocused && matches?.length === 0}<p class="market-feedback" role="status">Aucun objet trouvé.</p>{/if}

      {#if !result}
        <p class="market-empty market-intro" role="status">
          {busy ? 'Consultation de warframe.market…' : 'Recherche un objet échangeable pour consulter les offres d’achat et de vente de warframe.market.'}
        </p>
      {:else}
        {@const slug = result.item.slug}
        <section class="market-item" aria-label="Offres">
          <header class="market-item-heading">
            <span class="market-item-image" aria-hidden="true">
              <RelicImage image={presentation?.image ?? (initialItem?.id === itemId ? initialItem?.image : null)}
                fallback={presentation?.fallback_image} size={72} />
              <span class="market-placeholder">{@render missingArt()}</span>
            </span>
            <div class="market-item-title">
              <h2 tabindex="-1" bind:this={offersHeading}>{result.item.name}</h2>
              <div class="market-item-meta">
                {#if presentation?.owned != null}<span class:held={presentation.owned}>{presentation.owned ? 'Possédé' : 'Non possédé'}</span>{/if}
                {#if tradeSheet?.data?.item.trading_tax != null && tradeSheet.slug === slug}
                  <span class="market-tax">Taxe {amount.format(tradeSheet.data.item.trading_tax)}
                    <img src={creditsIcon} width="14" height="14" alt="crédits" />
                  </span>
                {/if}
                {#if availableRank !== null}<span>Rang maximal {availableRank}</span>{/if}
                <button class="market-link" type="button" onclick={() => openItemLink()}>Ouvrir sur warframe.market</button>
                {#if checkedAt !== null}<span>Actualisé à {checkDate.format(checkedAt)}</span>{/if}
              </div>
            </div>
            <div class="market-item-actions">
              <button type="button" onclick={() => { if (sheet) sheet.open = !sheet.open; }}>Détails</button>
              <button type="button" class="market-link market-wiki" title="Ouvrir sur le Wiki" onclick={() => openItemLink(true)}>
                <svg viewBox="0 0 16 16" width="14" height="14" fill="currentColor" aria-hidden="true">
                  <path d="M9 2h5v5l-1.8-1.8L9 8.4 7.6 7l3.2-3.2L9 2zM4 4h3v1.5H4v7h7V9.5h1.5V13a.5.5 0 0 1-.5.5H3.5A.5.5 0 0 1 3 13V4.5A.5.5 0 0 1 3.5 4H4z" />
                </svg>
                Wiki
              </button>
              <button type="button" disabled={busy} onclick={() => offers({ by: 'slug', value: slug }, rank, subtype)}>Actualiser</button>
            </div>
          </header>

          <div class="market-tabs" role="group" aria-label="Données de l’objet">
            <button type="button" aria-pressed={content === 'orders'} onclick={() => { content = 'orders'; }}>Offres</button>
            <button type="button" aria-pressed={content === 'stats'} disabled={subtype === 'atragraph'}
              onclick={() => { historyOpened = true; content = 'stats'; }}>Statistiques</button>
          </div>

          {#if historyOpened}
            {#key slug}
              <div hidden={content !== 'stats'}><MarketHistory {slug} /></div>
            {/key}
          {/if}
          {#if content === 'orders'}
            <div class="market-order-filters">
              {#if result.item.subtypes.length}
                <label class="market-filter">Variante
                  <select aria-label="Variante" value={subtype ?? ''} disabled={busy} onchange={variantChanged}>
                    {#if !(result.item.subtypes.includes('regular') && result.item.subtypes.includes('atragraph'))}
                      <option value="">Toutes</option>
                    {/if}
                    {#each result.item.subtypes as value (value)}
                      <option {value}>{subtypeName(value)}</option>
                    {/each}
                  </select>
                </label>
              {/if}
              <div class="market-filter">
                <span>Type d’offre</span>
                <div class="market-tabs" role="group" aria-label="Type d’offre">
                  <button type="button" class="sell-tab" aria-pressed={side === 'sell'} onclick={() => { side = 'sell'; rowLimit = rowBatch; }}>Vendeurs</button>
                  <button type="button" class="buy-tab" aria-pressed={side === 'buy'} onclick={() => { side = 'buy'; rowLimit = rowBatch; }}>Acheteurs</button>
                </div>
              </div>
              <div class="market-filter">
                <span>Statut</span>
                <div class="market-tabs" role="group" aria-label="Statut">
                  {#each [['ingame', 'En jeu'], ['online', 'En ligne'], ['all', 'Tous']] as [value, label] (value)}
                    <button type="button" aria-pressed={status === value} onclick={() => { status = value; rowLimit = rowBatch; }}>{label}</button>
                  {/each}
                </div>
              </div>
              {#if availableRank !== null}
                <div class="market-filter">
                  <span>Rang</span>
                  <div class="market-tabs" role="group" aria-label="Rang">
                    <button type="button" aria-pressed={rank === null} onclick={() => selectRank(null)}>Tous</button>
                    <button type="button" aria-pressed={rank === availableRank} onclick={() => selectRank(availableRank)}>Maximum</button>
                    {#if rank !== null && rank !== availableRank}<button type="button" aria-pressed="true" onclick={() => selectRank(null)}>Rang {rank}</button>{/if}
                  </div>
                </div>
              {/if}
              <div class="market-filter">
                <span>Prix</span>
                <div class="market-price-range">
                  <input aria-label="Prix minimum par unité" type="number" min="0" placeholder="Min" bind:value={minPrice} oninput={() => { rowLimit = rowBatch; }}>
                  <span aria-hidden="true">–</span>
                  <input aria-label="Prix maximum par unité" type="number" min="0" placeholder="Max" bind:value={maxPrice} oninput={() => { rowLimit = rowBatch; }}>
                </div>
              </div>
            </div>

            {#if rows.length}
              {@render orderTable()}
            {:else}
              <p class="market-empty" role="status">{busy ? 'Chargement des offres…' : (side === 'sell' ? 'Aucune offre de vente pour ces filtres.' : 'Aucune offre d’achat pour ces filtres.')}</p>
            {/if}
            {#if copyFeedback && !selected}
              <p class="market-feedback" role="status">{copyFeedback}</p>
            {/if}
          {/if}

          {#key slug}
      <details class="market-disclosure" bind:this={sheet} ontoggle={(event) => {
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
    {#if canSimulate}
      <details class="market-disclosure">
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
          {#if currentFavorite}
            <details class="market-disclosure">
              <summary>Alerte de prix</summary>
              {#key favoriteKey(currentFavorite)}{@render alertForm(currentFavorite)}{/key}
            </details>
          {/if}
        </section>
      {/if}
    </div>
  {/if}
    {#if selected}
      {@const listing = selected.listing}
      {@const message = whisper(selected.side, listing)}
      {@const ayatan = sculpture ? ayatanListingValue(sculpture, listing) : null}
      <dialog class="market-detail" aria-labelledby="market-detail-title" bind:this={detail} onclose={closeListing}>
        <div class="market-detail-heading">
          <div>
            <h2 id="market-detail-title">{result.item.name}</h2>
            <p>{selected.side === 'sell' ? 'Annonce de vente' : 'Annonce d’achat'}{listing.player ? ' · ' + listing.player : ''} · {presence(listing.status)}</p>
          </div>
          <form method="dialog"><button class="market-close" aria-label="Fermer">×</button></form>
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

{#snippet missingArt()}
  <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1" aria-hidden="true">
    <rect x="4" y="4" width="16" height="16" rx="3" stroke-dasharray="3 2.5" />
    <path d="M9.6 9.9a2.4 2.4 0 1 1 3.3 2.2c-.6.25-.9.6-.9 1.2v.45" />
    <circle cx="12" cy="16.4" r="0.4" fill="currentColor" />
  </svg>
{/snippet}

{#snippet alertForm(item)}
  <form class="market-form" onsubmit={(event) => changeAlert(event, item)}>
    <label>Règle<select name="side" value={item.alert?.side ?? 'buy'}>
      <option value="buy">Acheter au plus à</option><option value="sell">Vendre au moins à</option>
    </select></label>
    <label>Platines par unité<input name="price" type="number" min="0.01" max={MAX_ALERT_PRICE} step="0.01" required value={item.alert?.price ?? ''}></label>
    <button type="submit">Enregistrer</button>
    {#if item.alert}<button type="button" onclick={() => removeAlert(item)}>Retirer l’alerte</button>{/if}
  </form>
  {#if item.alert}
    <p role="status">{alertStatus(item)}</p>
    <button type="button" disabled={busy} onclick={() => checkAlert(item)}>Vérifier le prix</button>
  {/if}
{/snippet}

{#snippet orderTable()}
  {@const title = side === 'sell' ? 'Vendeurs' : 'Acheteurs'}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
  <div class="market-table" tabindex="0" role="region" aria-label={title}>
    <table aria-label={title}>
      <thead>
        <tr>
          <th scope="col">Qté</th><th scope="col">Joueur</th><th scope="col">Statut</th>
          {#if availableRank !== null}<th scope="col" class="market-numeric">Rang</th>{/if}
          <th scope="col" class="market-numeric" aria-sort={side === 'sell' ? 'ascending' : 'descending'}>Prix unitaire</th>
          {#if sculpture}<th scope="col" class="market-numeric">Endo / platine</th>{/if}
          <th scope="col" class="market-numeric">{side === 'sell' ? 'Acheter' : 'Vendre'}</th>
        </tr>
      </thead>
      <tbody>
        {#each rows.slice(0, rowLimit) as listing}
          {@const ayatan = sculpture ? ayatanListingValue(sculpture, listing) : null}
          {@const message = whisper(side, listing)}
          <tr>
            <td>×{amount.format(listing.quantity)}</td>
            <th scope="row">
              <button class="market-link market-player" type="button" aria-haspopup="dialog"
                title="Ouvrir la fiche de l’annonce" onclick={(event) => showListing(event, side, listing)}>
                <span aria-hidden="true">{(listing.player ?? '?').slice(0, 1).toUpperCase()}</span>
                {listing.player ?? 'Détail'}
              </button>
            </th>
            <td><span class="market-presence" class:ingame={listing.status === 'ingame'} class:online={listing.status === 'online'}>{presence(listing.status)}</span></td>
            {#if availableRank !== null}<td class="market-numeric">{listing.rank == null ? '—' : 'R' + listing.rank}</td>{/if}
            <td class="market-numeric market-unit-price">
              {amount.format(listing.platinum / listing.per_trade)}p
              {#if listing.per_trade > 1}
                <small>{listing.per_trade} pour {amount.format(listing.platinum)}p</small>
              {/if}
              {#if !subtype && listing.subtype}<small>{subtypeName(listing.subtype)}</small>{/if}
            </td>
            {#if ayatan}
              <td class="market-numeric">
                {ayatan.endoPerPlatinum === null ? '—' : amount.format(ayatan.endoPerPlatinum)}
                <small>{amount.format(ayatan.endo)} Endo</small>
              </td>
            {/if}
            <td class="market-numeric">
              <button type="button" class="market-whisper" disabled={!message} title={message || undefined}
                onclick={() => copyWhisper(message, listing)}>{copiedListing === listing ? 'Copié' : 'Copier le message'}</button>
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="market-row-count">
    {amount.format(Math.min(rows.length, rowLimit))} sur {amount.format(rows.length)} offres · Actualisation automatique
    {#if rows.length > rowLimit}
      <button class="market-link" type="button" onclick={() => { rowLimit += rowBatch; }}>Afficher {Math.min(rowBatch, rows.length - rowLimit)} de plus</button>
    {/if}
  </div>
{/snippet}

<style>
  .market-view {
    --market-border: light-dark(var(--border), rgb(212 168 67 / .1));
    --market-muted: light-dark(var(--muted), #8d9ab3);
    --market-hover: light-dark(var(--control), rgb(255 255 255 / .05));
    --market-info: var(--electron-blue, var(--accent));
    --market-danger: var(--electron-danger, var(--warning));
    --market-font-display: var(--electron-display, 'Rajdhani', sans-serif);
    --market-accent-soft: color-mix(in srgb, var(--accent) 15%, transparent);
    min-inline-size: 0;
  }
  .market-heading { margin-block-end: 1rem; }
  .market-heading h1 {
    margin: 0;
    font: 600 1.875rem/1.5 var(--market-font-display);
    letter-spacing: .03em;
  }
  .market-header-tabs { display: flex; flex-wrap: wrap; margin-block-end: .625rem; border-block-end: 1px solid var(--market-border); }
  .market-header-tabs button {
    border: 0;
    border-radius: 0;
    border-block-end: 2px solid transparent;
    padding: .5rem .85rem;
    background: transparent;
    color: var(--market-muted);
    font: 600 1rem/1.35 var(--market-font-display);
  }
  .market-header-tabs button[aria-pressed=true] { border-block-end-color: currentColor; color: inherit; }
  .market-header-tabs button:hover { color: inherit; }
  .market-browse, .market-item { display: grid; gap: .75rem; min-inline-size: 0; }
  .market-search-row, .market-favorites, .market-intro { inline-size: min(640px, 100%); margin-inline: auto; }
  .market-search-row, .market-search-control { display: flex; gap: .5rem; align-items: center; }
  .market-search { position: relative; flex: 1; min-inline-size: 0; }
  .market-search-control { gap: 0; align-items: stretch; border: 1px solid var(--market-border); border-radius: .5rem; background: var(--panel); }
  .market-search-control:focus-within { border-color: var(--accent); box-shadow: 0 0 0 2px color-mix(in oklab, var(--accent) 28%, transparent); }
  .market-search-control input {
    flex: 1;
    min-inline-size: 0;
    border: 0;
    padding: .625rem .875rem;
    background: transparent;
    font-size: 1rem;
    line-height: 1.5;
  }
  .market-search-control input:focus { outline: none; }
  .market-search-control input::-webkit-search-cancel-button { display: none; }
  .market-search-control input::placeholder { color: var(--market-muted); }
  .market-clear, .market-search-button { display: grid; place-items: center; border: 0; background: transparent; padding: 0 .5rem; color: var(--market-muted); }
  .market-search-button { padding-inline: .75rem; border-inline-start: 1px solid var(--market-border); border-radius: 0 .5rem .5rem 0; background: var(--market-accent-soft); color: var(--accent); }
  .market-suggestions {
    display: grid;
    position: absolute;
    z-index: 3;
    inset: calc(100% + .25rem) 0 auto;
    max-block-size: 22rem;
    overflow: auto;
    border: 1px solid var(--market-border);
    border-radius: .5rem;
    background: var(--control);
  }
  .market-suggestions button {
    display: flex;
    align-items: center;
    gap: .625rem;
    min-block-size: 2.5rem;
    padding: .5rem .75rem;
    border: 0;
    border-radius: 0;
    background: transparent;
    text-align: start;
    font-size: .875rem;
  }
  .market-suggestion-image {
    display: grid;
    place-items: center;
    flex: none;
    inline-size: 2rem;
    block-size: 2rem;
    border: 1px solid var(--market-border);
    border-radius: .25rem;
    background: var(--control);
  }
  .market-suggestion-image :global(svg) { inline-size: 1.5rem; block-size: 1.5rem; opacity: .3; }
  .market-suggestions button:is(:hover,[aria-selected=true]) { background: var(--market-hover); color: var(--accent); }
  .market-save, .market-favorite { border: 1px solid var(--market-border); border-radius: .5rem; background: var(--panel); color: var(--market-muted); }
  .market-save { padding: .5rem .75rem; }
  .market-save[aria-pressed=true], .market-favorite.current { border-color: color-mix(in srgb, var(--accent) 50%, transparent); background: var(--market-accent-soft); color: var(--accent); }
  .market-favorites, .market-favorite { display: flex; flex-wrap: wrap; align-items: center; gap: .375rem; }
  .market-favorites > span { color: var(--market-muted); font-size: .75rem; letter-spacing: .05em; text-transform: uppercase; }
  .market-favorite { padding: .25rem .625rem; font-size: .875rem; }
  .market-favorite button { padding: 0; border: 0; background: transparent; }
  .market-favorite button:hover, .market-link:hover { color: var(--accent); }
  .market-empty { margin-block: 0; padding: 1.5rem 1rem; border: 1px dashed var(--market-border); border-radius: .75rem; color: var(--market-muted); background: var(--panel); text-align: center; font-size: .875rem; }
  .market-intro { padding-block: 2rem; }
  .market-feedback { margin-block: .25rem; color: var(--market-muted); font-size: .875rem; }
  .market-feedback.market-error { color: var(--market-danger); }
  .market-item-heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-start;
    gap: 1rem;
    padding: 1rem;
    border: 1px solid var(--market-border);
    border-radius: .75rem;
    background: var(--panel);
  }
  .market-item-image, .market-player > span {
    display: grid;
    flex: none;
    place-items: center;
    border-radius: 50%;
  }
  .market-item-image { inline-size: 84px; block-size: 84px; border: 2px solid var(--accent); background: var(--control); }
  .market-item-image:has(:global(img)) .market-placeholder { display: none; }
  .market-placeholder { inline-size: 3rem; block-size: 3rem; color: var(--market-muted); opacity: .3; }
  .market-item-title { flex: 1 1 15rem; min-inline-size: 0; }
  .market-item-title h2 {
    margin: 0;
    font: 700 1.5rem/1.25 var(--market-font-display);
    letter-spacing: .04em;
    text-transform: uppercase;
    overflow-wrap: anywhere;
  }
  .market-item-meta, .market-item-actions, .market-tax { display: flex; flex-wrap: wrap; align-items: center; }
  .market-item-meta { margin-block-start: .25rem; gap: .45rem .75rem; color: var(--market-muted); font-size: .75rem; }
  .market-item-meta .held { color: var(--success); }
  .market-item-actions, .market-tax { gap: .375rem; }
  .market-tax img { object-fit: contain; }
  .market-item-actions button, .market-form > button, .market-whisper {
    padding: .375rem .625rem;
    border: 1px solid var(--market-border);
    border-radius: .42rem;
    background: var(--control);
    font: 500 .75rem/1.35 var(--market-font-display);
  }
  .market-link, .market-item-actions .market-link {
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    text-align: start;
  }
  .market-link:hover, .market-link:focus-visible { color: var(--accent); }
  .market-item-meta .market-link, .market-player { color: var(--accent); text-decoration: underline; }
  .market-item-actions .market-wiki { display: flex; align-items: center; gap: .25rem; padding-inline: .5rem; color: var(--market-muted); }
  .market-tabs, .market-order-filters { display: flex; flex-wrap: wrap; align-items: center; gap: .375rem; }
  .market-tabs button, .market-filter select {
    border: 1px solid transparent;
    border-radius: .42rem;
    padding: .5rem .75rem;
    background: var(--control);
    color: var(--market-muted);
    font: 500 .75rem/1.5 var(--market-font-display);
    letter-spacing: .03em;
  }
  .market-tabs button:hover:not(:disabled) { background: var(--market-hover); color: inherit; border-color: var(--market-border); }
  .market-tabs button[aria-pressed=true] { border-color: var(--accent); background: var(--market-accent-soft); color: var(--accent); }
  .market-tabs .sell-tab { --side-accent: var(--success); }
  .market-tabs .buy-tab { --side-accent: var(--market-danger); }
  .market-tabs :is(.sell-tab,.buy-tab) { color: color-mix(in srgb, var(--side-accent) 65%, var(--market-muted)); }
  .market-tabs :is(.sell-tab,.buy-tab)[aria-pressed=true] {
    color: var(--side-accent);
    border-color: color-mix(in srgb, var(--side-accent) 55%, transparent);
    background: color-mix(in srgb, var(--side-accent) 12%, transparent);
  }
  .market-order-filters { align-items: end; gap: .5rem 1rem; }
  .market-filter { display: grid; gap: .25rem; color: var(--market-muted); font-size: .75rem; letter-spacing: .05em; text-transform: uppercase; }
  .market-filter select { border-color: var(--market-border); }
  .market-price-range { display: flex; align-items: center; gap: .375rem; }
  .market-price-range input { inline-size: 4.65rem; min-block-size: 2.25rem; padding: .25rem .5rem; font: 500 .85rem/1.25 var(--market-font-display); }
  .market-table { min-inline-size: 0; overflow-x: auto; border: 1px solid var(--market-border); border-radius: .75rem; }
  .market-table table { inline-size: 100%; border-collapse: collapse; background: var(--panel); font-size: .875rem; }
  .market-table th, .market-table td { padding: .5rem .75rem; text-align: start; }
  .market-table thead th { background: var(--control); color: var(--market-muted); font-size: .75rem; font-weight: 600; letter-spacing: .05em; text-transform: uppercase; }
  .market-table tbody tr { border-block-start: 1px solid var(--market-border); }
  .market-table tbody tr:hover { background: var(--market-hover); }
  .market-table .market-numeric { text-align: end; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .market-table small { display: block; color: var(--market-muted); font: 400 .68rem/1.25 'Barlow', sans-serif; }
  .market-player { display: flex; align-items: center; gap: .5rem; min-inline-size: max-content; min-block-size: 24px; font-weight: 600; }
  .market-player > span { inline-size: 1.5rem; block-size: 1.5rem; background: var(--control); border: 1px solid var(--market-border); color: var(--market-muted); font-size: .67rem; }
  .market-presence { color: var(--market-muted); white-space: nowrap; font-size: .75rem; font-weight: 600; text-transform: uppercase; }
  .market-presence.ingame { color: var(--success); }
  .market-presence.online { color: var(--market-info); }
  .market-unit-price { color: var(--accent); font: 700 1rem/1.3 var(--market-font-display); }
  .market-whisper { min-inline-size: 104px; min-block-size: 24px; }
  .market-whisper:hover:not(:disabled), .market-item-actions button:hover:not(:disabled) { border-color: var(--accent); color: var(--accent); }
  .market-row-count { display: flex; flex-wrap: wrap; justify-content: center; align-items: baseline; gap: .375rem; font-size: .75rem; color: var(--market-muted); }
  .market-disclosure { border-block-start: 1px solid var(--market-border); padding-block-start: .5rem; color: var(--market-muted); font-size: .875rem; }
  .market-disclosure summary { cursor: pointer; }
  .market-alerts { display: grid; gap: .75rem; }
  .market-alert { border: 1px solid var(--market-border); border-radius: .75rem; background: var(--panel); padding: .75rem; }
  .market-alert-heading { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: .5rem; }
  .market-alert-heading h2 { margin: 0; font: 600 1.05rem/1.4 var(--market-font-display); }
  .market-set-parts { display: grid; gap: .4rem; margin-block: .4rem; padding-inline-start: 1.25rem; }
  .market-set-parts span { margin-inline-start: .4rem; color: var(--market-muted); }
  .market-form { display: flex; flex-wrap: wrap; align-items: end; gap: .75rem; margin-block: .6rem; }
  .market-form label { display: grid; gap: .25rem; min-inline-size: 0; color: var(--market-muted); }
  .market-detail {
    inline-size: min(620px, 90vw);
    max-block-size: 85vh;
    padding: 1rem;
    border: 1px solid var(--market-border);
    border-radius: .78rem;
    background: var(--panel);
    color: inherit;
  }
  .market-detail:modal { overscroll-behavior: contain; }
  .market-detail::backdrop { background: rgb(6 10 18 / 60%); }
  .market-detail-heading { display: flex; justify-content: space-between; align-items: start; gap: .75rem; }
  .market-detail-heading h2 { margin: 0; font: 700 1.4rem/1.25 var(--market-font-display); overflow-wrap: anywhere; }
  .market-detail-heading p { margin: 0; color: var(--market-muted); overflow-wrap: anywhere; }
  .market-close { border: 0; padding: .25rem .5rem; background: transparent; font-size: 1.4rem; line-height: 1; }
  .market-detail-metrics { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr)); gap: .75rem; margin-block: 1rem; }
  .market-detail-metrics dt { color: var(--market-muted); }
  .market-detail-metrics dd { margin: 0; font-variant-numeric: tabular-nums; }
  .market-detail label { display: block; }
  .market-detail textarea {
    display: block;
    inline-size: 100%;
    margin-block: .4rem;
    padding: .5rem;
    border: 1px solid var(--market-border);
    border-radius: .42rem;
    background: var(--control);
    color: inherit;
    resize: vertical;
  }
  .market-detail [role="status"] { margin-inline-start: .5rem; }
  @media (max-width: 800px) {
    .market-heading h1 { font-size: 1.5rem; }
  }
</style>
