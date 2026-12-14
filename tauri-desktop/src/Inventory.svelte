<script>
  import { onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { GROUPS, inventoryGroup } from './inventoryGroups.js';
  import { effectiveReserve, foundryReservations, manualReservation, MAX_SPARE, protectionKey, readDefaultReserve, readProtections, reservationLabel, setReservation, stockProtection, writeProtections } from './inventoryReservations.js';
  import { compareInventorySetProgress, inventorySetProgress } from './inventorySetProgress.js';
  import { decodeMasteryPins, masteryPinKey } from './masteryPins.js';
  import { inventoryValue } from './inventoryValue.js';
  import { rankedRows } from './inventoryRanks.js';
  import { itemNames, localizeRows } from './itemLanguage.js';
  import InventoryOrders from './InventoryOrders.svelte';
  import RelicImage from './RelicImage.svelte';
  import SegmentedControl from './SegmentedControl.svelte';
  import PetGenetics from './PetGenetics.svelte';
  import platinumIcon from '../../assets/Platinum.png?no-inline';
  import ducatIcon from '../../assets/icons/misc/ducats.png?no-inline';
  let { onMarket, onSources, initialItem, catalogRevision } = $props();

  import { badgeTitles, readItems } from './itemPreferences.js';
  const options = readItems();
  let marks = $state.raw({});
  let nextClaim = Infinity;
  const pageSize = 48;
  const inventoryOptions = [...GROUPS, ['sets', 'Ensembles Prime']];
  const number = new Intl.NumberFormat('fr-FR');
  const setLabel = count => count === 1n ? 'ensemble complet' : 'ensembles complets';
  const resourceNumber = new Intl.NumberFormat('fr-FR', { useGrouping: 'always' });
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
  const labels = {
    Suits: 'Warframes', LongGuns: 'Armes principales', Pistols: 'Armes secondaires',
    Melee: 'Mêlée', Sentinels: 'Compagnons', Upgrades: 'Mods', RawUpgrades: 'Mods',
    Recipes: 'Schémas', MiscItems: 'Objets divers', Consumables: 'Consommables',
    LevelKeys: 'Reliques et clés', SpaceSuits: 'Archwings', SpaceGuns: 'Arch-fusils',
    SpaceMelee: 'Arch-mêlée', OperatorAmps: 'Amplificateurs', Arcanes: 'Arcanes',
    SentinelWeapons: 'Armes de sentinelles', KubrowPets: 'Compagnons organiques',
    KubrowPetPrints: 'Empreintes génétiques', MoaPets: 'Compagnons modulaires',
    MechSuits: 'Necramechs', Hoverboards: 'K-Drives', FusionTreasures: 'Trésors Ayatan',
  };
  const categoryName = (category) => labels[category] ?? category;
  const displayCategory = (row) => row.build?.kind ?? (row.group === 'arcanes' ? 'Arcanes' : categoryName(row.category));
  const normal = (text) => text.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
  const collator = new Intl.Collator('fr', { numeric: true, sensitivity: 'base' });
  let rows = $state.raw([]);
  let modRanks = $state.raw(null);
  const displayRows = $derived(rankedRows(category ? rows.filter(row => row.category === category) : rows, modRanks, valuation.items));
  let sets = $state.raw([]);
  let animals = $state.raw([]);
  let source = $state(null);
  let revision = $state(null);
  let busy = $state(false);
  let valueScope = $state('prime');
  let valueFloor = $state(0);
  let valuation = $state.raw({ items: {}, received: 0 });
  let valuationClock = $state(0);
  let valuationExpiry = null;
  let valuationBusy = $state(false);
  let valuationWarning = $state('');
  let disposed = false;
  const valuationAvailable = $derived(source != null && group !== 'resources' && group !== 'pets');
  const currentValue = $derived(valuationAvailable ? inventoryValue(matches, valuation.items, valueScope, valueFloor, valuation.received, valuationClock) : null);
  const overallValue = $derived(valuationAvailable ? inventoryValue(rows, valuation.items, valueScope, valueFloor, valuation.received, valuationClock) : null);

  let warning = $state('');
  let selected = $state(null);
  let query = $state('');
  let group = $state('all');
  let mode = $state('table');
  let resourceSort = $state('name');
  let resourceMinimum = $state('');
  const minimumStock = $derived(/^\d+$/.test(resourceMinimum) ? BigInt(resourceMinimum) : 0n);
  let category = $state('');
  let sort = $state('name');
  let sortStatus = $state('');
  let page = $state(0);
  let completeOnly = $state(true);
  let reservations = $state.raw(null);
  let reservationBusy = $state(false);
  let reservationError = $state('');
  let incomingId = $state(null);
  let incomingMissing = $state('');
  let itemHeading = $state(null);
  let detailTrigger;
  let orderPanel = $state(false);

  async function openCard(row, trigger) {
    detailTrigger = trigger;
    orderPanel = row.group === 'mods' && row.rank != null;
    selected = row.key;
    await tick();
    itemHeading?.focus({ preventScroll: orderPanel });
  }

  function closeDetail() {
    orderPanel = false;
    selected = null;
    detailTrigger?.focus();
    detailTrigger = null;
  }
  const protectionStorageKey = 'wfhelper.inventory.protection';
  const defaultReserveKey = 'wfhelper.inventory.defaultReserve';
  let protections = $state.raw(new Map());
  let defaultReserve = $state(0);
  let defaultReserveStatus = $state('');
  let defaultReserveError = $state('');
  let protectionError = $state('');
  let protectionStatus = $state(null);

  const grouped = $derived(group === 'sets' ? sets :
    group === 'all' ? displayRows : displayRows.filter((row) => row.group === group));
  const showSetProgress = $derived(group === 'sets' && !completeOnly);
  const categories = $derived([...new Set((group === 'sets' ? sets : rows.filter(row => group === 'all' || group === row.group)).map((row) => row.category))]
    .sort((a, b) => collator.compare(categoryName(a), categoryName(b)) || collator.compare(a, b)));
  const matches = $derived.by(() => {
    const terms = normal(query.trim()).split(/\s+/).filter(Boolean);
    const activeSort = group === 'resources' ? resourceSort : sort;
    return grouped.filter((row) => (!incomingId || incomingId === row.id) && (!category || category === row.category) &&
      (group !== 'sets' || !completeOnly || row.quantity > 0n) &&
      (group !== 'resources' || row.quantity >= minimumStock) &&
      terms.every((term) => row.search.includes(term))).sort((a, b) => {
        if ((activeSort === 'quantity' || activeSort === 'quantity-asc') && a.quantity !== b.quantity) {
          return (a.quantity > b.quantity ? -1 : 1) * (activeSort === 'quantity' ? 1 : -1);
        }
        if (activeSort === 'missing-parts') {
          const order = compareInventorySetProgress(a, b);
          if (order) return order;
        }
        if (activeSort === 'category') {
          const order = collator.compare(displayCategory(a), displayCategory(b));
          if (order) return order;
        }
        const byName = collator.compare(a.name, b.name);
        return (activeSort === 'name-desc' ? -byName : byName) || collator.compare(a.id, b.id);
      });
  });
  const pageCount = $derived(Math.max(1, Math.ceil(matches.length / pageSize)));
  const currentPage = $derived(Math.min(page, pageCount - 1));
  const details = $derived(grouped.find((row) => row.key === selected));
  const showOrders = $derived(orderPanel && mode === 'cards' && details?.group === 'mods' && details.rank != null);
  const shown = $derived(matches.slice(currentPage * pageSize, (currentPage + 1) * pageSize));
  const foundryReport = $derived(revision && reservations?.foundry?.revision === revision ? reservations.foundry : null);
  const masteryReport = $derived(revision && reservations?.mastery?.revision === revision ? reservations.mastery : null);
  const exactStack = $derived(details && rows.filter((row) => row.id === details.id).length === 1
    && rows.some(row => row.id === details.id && row.quantity === details.quantity));
  const foundryObject = $derived(details && foundryReport?.items.get(details.id));
  const masteryObject = $derived(details && masteryReport?.items.get(details.id));
  const foundrySet = $derived(details?.parts && foundryReport ? setReservation(details.parts, foundryReport.items) : null);
  const masterySet = $derived(details?.parts && masteryReport ? setReservation(details.parts, masteryReport.items) : null);
  const itemProtection = $derived(details && protections.get(protectionKey(details)));
  const itemReserve = $derived(effectiveReserve(itemProtection, defaultReserve));
  const manual = $derived(details && (details.parts || exactStack) ? manualReservation(details, protections, defaultReserve) : null);
  const partFacts = $derived.by(() => {
    const facts = new Map();
    const seen = new Set();
    for (const row of rows) {
      if (seen.has(row.id)) facts.delete(row.id);
      else if (row.protection && !row.build) facts.set(row.id, row.protection);
      seen.add(row.id);
    }
    return facts;
  });
  const stockEstimate = $derived(source && !warning && details && (details.parts || exactStack || details.build)
    ? stockProtection(details, {
      protections, defaultReserve, partFacts,
      foundry: foundryReport && !foundryReport.incomplete ? foundryReport.items : null,
      mastery: masteryReport && !masteryReport.incomplete ? masteryReport.items
        : reservations?.revision === revision && reservations.masteryGoalsKnown && !reservations.hasMasteryGoals ? new Map() : null,
    }) : null);
  const stockReason = {
    manual: 'réserve manuelle', equipment: 'équipement ou rang', 'last-copy': 'dernière copie pour la maîtrise',
    foundry: 'fonderie', mastery: 'maîtrise', untradable: 'objet non échangeable', component: 'composants',
    tradability: 'échangeabilité',
  };

  function loadProtections() {
    protections = readProtections(JSON.parse(localStorage.getItem(protectionStorageKey) ?? '[]'));
  }

  function saveDefaultReserve(event) {
    event.preventDefault();
    defaultReserveStatus = '';
    defaultReserveError = '';
    const spare = Number(new FormData(event.currentTarget).get('defaultReserve'));
    try {
      localStorage.setItem(defaultReserveKey, String(spare));
      defaultReserve = spare;
      defaultReserveStatus = 'Réserve globale enregistrée.';
    } catch { defaultReserveError = 'Impossible d’enregistrer la réserve globale.'; }
  }

  function saveProtection(event, item) {
    event.preventDefault();
    protectionError = '';
    protectionStatus = null;
    const form = new FormData(event.currentTarget);
    const rawSpare = form.get('spare');
    const spare = rawSpare === '' ? null : Number(rawSpare);
    const locked = form.has('locked');
    const key = protectionKey(item);
    try {
      loadProtections();
      const next = new Map(protections);
      if (locked || spare !== null) next.set(key, { locked, spare });
      else next.delete(key);
      localStorage.setItem(protectionStorageKey, JSON.stringify(writeProtections(next)));
      protections = next;
      protectionStatus = key;
    } catch { protectionError = 'Impossible d’enregistrer la protection de cet objet.'; }
  }

  async function loadReservations() {
    if (reservationBusy || !source) return;
    reservationBusy = true;
    const requestedRevision = revision;
    reservationError = '';
    try {
      let objectiveIds = [];
      let masteryGoalsKnown = true;
      try {
        objectiveIds = decodeMasteryPins(localStorage.getItem(masteryPinKey)).ids;
      } catch {
        masteryGoalsKnown = false;
        reservationError = 'Les objectifs de maîtrise enregistrés sont indisponibles.';
      }
      const [foundry] = await Promise.allSettled([invoke('foundry_snapshot')]);
      const [mastery] = await Promise.allSettled([
        objectiveIds.length ? invoke('mastery_snapshot', { objectiveIds }) : Promise.resolve(null)
      ]);
      const stock = foundry.status === 'fulfilled' ? foundry.value : null;
      const plan = mastery.status === 'fulfilled' ? mastery.value : null;
      reservations = {
        revision: requestedRevision,
        foundry: stock && { revision: stock.source_revision, items: foundryReservations(stock.shopping?.lines ?? []),
          incomplete: Boolean(stock.goals.length && !stock.shopping) || stock.warnings.length > 0 },
        mastery: plan && { revision: plan.source_revision, items: foundryReservations(plan.objective_materials?.requirements ?? []),
          incomplete: !plan.objective_materials || Boolean(plan.warning || plan.objective_materials.error ||
            plan.objective_materials.unavailable.length) },
        hasMasteryGoals: objectiveIds.length > 0,
        masteryGoalsKnown,
      };
      if (foundry.status === 'rejected') reservationError = 'Impossible de calculer le rapport de fonderie.';
      if (mastery.status === 'rejected') reservationError = 'Impossible de calculer le rapport de maîtrise.';
    } catch (reason) { reservationError = String(reason); }
    finally { reservationBusy = false; }
  }

  function chooseGroup(next) {
    incomingId = null;
    incomingMissing = '';
    group = next;
    if (next !== 'sets' && sort === 'missing-parts') chooseSort('name');
    category = '';
    selected = null;
    page = 0;
  }

  function chooseSort(next) {
    sort = next;
    sortStatus = next === 'missing-parts' ? 'Ensembles incomplets en premier, par nombre croissant de pièces à compléter.' : '';
    page = 0;
  }

  function toggleCompleteOnly(event) {
    completeOnly = event.currentTarget.checked;
    if (!completeOnly) chooseSort('missing-parts');
    else if (sort === 'missing-parts') chooseSort('name');
    page = 0;
  }

  function trackValuationExpiry() {
    clearTimeout(valuationExpiry);
    valuationClock = performance.now();
    const next = Object.values(valuation.items).reduce((next, item) => {
      const expiration = valuation.received + item.ttl_ms;
      return expiration > valuationClock ? Math.min(next, expiration) : next;
    }, Infinity);
    if (Number.isFinite(next)) valuationExpiry = setTimeout(trackValuationExpiry, Math.max(1, next - valuationClock));
  }

  async function readValuation(refresh = false) {
    if (valuationBusy || source == null || disposed) return;
    valuationBusy = true;
    const requestedRevision = revision;
    const received = performance.now();
    try {
      const report = await invoke('inventory_market_values', { refresh });
      if (disposed || revision !== requestedRevision) return;
      valuation = { items: report.items, received };
      trackValuationExpiry();
      valuationWarning = report.warning ?? '';
    } catch (error) {
      if (!disposed) valuationWarning = String(error);
    } finally {
      valuationBusy = false;
      if (!disposed && revision !== requestedRevision) void readValuation();
    }
  }

  async function refresh(force) {
    if (busy) return;
    busy = true;
    try {
      const snapshot = await invoke('inventory_snapshot', { force, seen: revision, hidePending: options.pending });
      if (snapshot) {
        const [names, french, english] = await Promise.all([
          itemNames(invoke), itemNames(invoke, 'fr'), itemNames(invoke, 'en'),
        ]);
        const aliases = id => [french?.[id], english?.[id]];
        if (disposed) return;
        marks = snapshot.marks ?? {};
        nextClaim = snapshot.next_claim_ms ?? Infinity;
        modRanks = snapshot.mod_ranks ?? null;
        const duplicates = new Map();
        rows = localizeRows(snapshot.rows, names).map((row) => {
          const prefix = JSON.stringify([row.category, row.id]);
          const occurrence = duplicates.get(prefix) ?? 0;
          duplicates.set(prefix, occurrence + 1);
          const group = inventoryGroup(row);
          return {
            ...row,
            key: row.build ? 'build:' + row.build.key : prefix + occurrence,
            group,
            quantity: BigInt(row.quantity),
            search: normal([row.name, row.originalName, row.id, ...aliases(row.id), displayCategory({ ...row, group }), categoryName(row.category),
              ...(row.build?.parts.flatMap(({ id, name }) => [id, name]) ?? [])].join(' ')),
          };
        });
        sets = (snapshot.sets ?? []).map((row) => {
          const label = names?.[row.id];
          const name = label ? 'Ensemble ' + label : row.name;
          const parts = localizeRows(row.parts, names);
          return {
            ...row,
            ...inventorySetProgress(parts),
            name,
            originalName: row.name,
            key: 'set:' + row.id,
            group: 'sets',
            quantity: BigInt(row.quantity),
            search: normal([name, row.name, row.id, ...aliases(row.id), categoryName(row.category),
              ...parts.flatMap(part => [part.name, part.originalName, part.id, ...aliases(part.id)])].join(' ')),
          };
        });
        source = snapshot.source;
        animals = snapshot.pet_genetics ?? [];
        revision = snapshot.revision;
        warning = snapshot.warning ?? '';
        void readValuation();
        if (category && !categories.includes(category)) category = '';
      } else {
        warning = '';
      }
    } catch (error) {
      warning = String(error);
    } finally {
      busy = false;
    }
  }

  let loadedCatalog = untrack(() => catalogRevision);
  $effect(() => {
    if (loadedCatalog === catalogRevision || busy) return;
    loadedCatalog = catalogRevision;
    untrack(() => refresh(true));
  });

  onMount(() => {
    try { defaultReserve = readDefaultReserve(Number(localStorage.getItem(defaultReserveKey) ?? '0')); }
    catch { defaultReserveError = 'Impossible de relire la réserve globale.'; }
    try { loadProtections(); }
    catch { protectionError = 'Impossible de relire les protections enregistrées.'; }
    if (initialItem) {
      incomingId = initialItem.id;
      refresh(true).then(async () => {
        if (incomingId !== initialItem.id) return;
        const row = displayRows.find((row) => row.id === initialItem.id && row.quantity > 0n);
        if (row) {
          if (row.group === 'resources') group = 'resources';
          selected = row.key;
          await tick();
          itemHeading?.focus();
        } else {
          incomingMissing = source ? `${initialItem.name} ne figure plus dans le stock chargé.` :
            `L’inventaire est indisponible pour afficher ${initialItem.name}.`;
        }
      });
    } else refresh(true);
    const timer = setInterval(() => refresh(options.F && Date.now() >= nextClaim), 3500);
    return () => {
      disposed = true;
      clearInterval(timer);
      clearTimeout(valuationExpiry);
    };
  });
</script>

{#snippet badges(row)}
  {#each [...(marks[row.group === 'sets' ? 'set:' + row.id : row.id] ?? '')] as letter}
    {#if options[letter]}<span class="mark" data-mark={letter} title={badgeTitles[letter]}>{letter}</span>{/if}
  {/each}
{/snippet}

<svelte:window onkeydown={(event) => {
  if (event.key === 'Escape' && !event.defaultPrevented && (showOrders || event.target.closest?.('.inventory-detail'))) closeDetail();
}} />

<header>
  <div>
    <h1>Inventaire</h1>
    <p>{number.format(matches.length)} / {number.format(grouped.length)} lignes · {source ? date.format(source * 1000) : 'Inventaire indisponible'}</p>
  </div>
  <button onclick={() => refresh(true)} disabled={busy}>Actualiser</button>
</header>

{#if group !== 'resources'}
<details class="stock-reservations">
  <summary>Réserve globale</summary>
  <form class="protection-form" onsubmit={saveDefaultReserve}>
    <label>Exemplaires à conserver par défaut
      <input name="defaultReserve" type="number" min="0" max={MAX_SPARE} step="1" required value={defaultReserve}
        aria-describedby="inventory-default-reserve-help">
    </label>
    <button type="submit">Enregistrer</button>
  </form>
  <p id="inventory-default-reserve-help">Une réserve individuelle remplace ce nombre, même à zéro. Un verrou exclut toute la quantité.</p>
  {#if defaultReserveError}<p class="notice" role="alert">{defaultReserveError}</p>{/if}
  <p role="status">{defaultReserveStatus}</p>
</details>
{/if}

<div class="inventory-toolbar">
<SegmentedControl label="Groupes de l’inventaire" value={group} options={inventoryOptions} onChange={chooseGroup} />
<search class="filters inventory-filters" onchange={() => { page = 0; }}>
  <label class="search">Recherche<input type="search" name="inventory" bind:value={query} placeholder="Objet ou identifiant" oninput={() => { page = 0; incomingId = null; incomingMissing = ''; }}></label>
  {#if group === 'resources'}
  <label>Stock minimum<input type="text" name="resourceMinimum" inputmode="numeric" pattern="[0-9]*"
    bind:value={resourceMinimum} oninput={() => { page = 0; }}></label>
  <label>Tri<select bind:value={resourceSort}>
    <option value="quantity">Quantité décroissante</option><option value="quantity-asc">Quantité croissante</option>
    <option value="name">Nom croissant</option><option value="name-desc">Nom décroissant</option>
  </select></label>
  {:else}
  <label>Catégorie<select bind:value={category} onchange={() => { selected = null; page = 0; }}><option value="">Toutes</option>
    {#each categories as code}<option value={code}>{categoryName(code)}{code === 'RawUpgrades' ? ' bruts' : ''}</option>{/each}
  </select></label>
  <label>Tri<select value={sort} onchange={(event) => chooseSort(event.currentTarget.value)}>
    <option value="name">Nom</option><option value="quantity">Quantité décroissante</option><option value="category">Catégorie</option>
    {#if showSetProgress}<option value="missing-parts">Pièces à compléter</option>{/if}
  </select></label>
  <label>Affichage<select bind:value={mode}><option value="table">Liste</option><option value="cards">Cartes</option></select></label>
  {/if}
</search>
</div>
{#if group === 'sets'}
  <label class="set-filter"><input type="checkbox" checked={completeOnly} onchange={toggleCompleteOnly}> Ensembles complets uniquement</label>
{/if}
{#if group === 'pets' && source != null}
  <PetGenetics animals={animals.filter((animal) => normal([animal.name, animal.species_name, animal.species].join(' ')).includes(normal(query.trim())))} />
{/if}
{#if valuationAvailable}
  <section class="inventory-value" aria-label="Estimation du stock">
    <div class="filters">
      <label>Périmètre<select bind:value={valueScope}>
        <option value="prime">Pièces Prime</option><option value="tradable">Objets répertoriés au Marché</option>
      </select></label>
      <label>Platine par exemplaire<select bind:value={valueFloor}>
        {#each [0, 5, 10, 15] as floor}<option value={floor}>{floor ? floor + '+' : 'Sans minimum'}</option>{/each}
      </select></label>
      <button type="button" disabled={valuationBusy} onclick={() => readValuation(true)}>Charger les cotations groupées</button>
    </div>
    {#if valuationBusy}<p>Lecture des cotations…</p>{/if}
    {#if valuationWarning}<p class="notice" role="status">{valuationWarning}</p>{/if}
    {#if overallValue?.counted}
      {#if currentValue?.counted}{@render valuationTotal('Dans cette vue', currentValue)}{/if}
      {#if !currentValue?.counted || currentValue.counted < overallValue.counted}
        {@render valuationTotal('Tout l’inventaire', overallValue)}
      {/if}
    {:else if !valuationBusy}
      <p>Aucune estimation disponible pour ce périmètre.</p>
    {/if}
  </section>
{/if}
<span class="sr-only" role="status">{sortStatus}</span>
{#if warning}<p class="notice" role="status">{warning}</p>{/if}
{#if incomingId}
  <p>{initialItem.name} · Depuis le Wiki <button type="button" onclick={() => { incomingId = null; incomingMissing = ''; }}>Afficher tout l’inventaire</button></p>
{/if}
{#if incomingMissing}<p class="notice" role="status">{incomingMissing}</p>{/if}
{#if !shown.length}
  <p class="empty" role="status">{busy ? 'Chargement de l’inventaire…' : 'Aucun objet pour ces filtres.'}</p>
{:else}
  {#if group === 'resources'}
    <section class="inventory-cards resource-grid" aria-label="Ressources en stock">
      {#each shown as row (row.id)}
        <article class="resource-card">
          <span class="resource-art" aria-hidden="true">
            <RelicImage image={row.image} fallback={row.fallback_image} size={42} />
          </span>
          <div>
            <h2><button type="button" aria-pressed={selected === row.key} onclick={() => { selected = row.key; }}>{row.name}</button></h2>
            <p class="resource-count">{resourceNumber.format(row.quantity)}</p>
          </div>
        </article>
      {/each}
    </section>
  {:else if mode === 'cards'}
    <div class:with-orders={showOrders}>
    <div class="inventory-cards" aria-label="Objets et quantités en stock">
      {#each shown as row (row.key)}
        {@const estimate = !row.build && Object.hasOwn(valuation.items, row.id) ? valuation.items[row.id] : null}
        {@const platinum = estimate && valuationClock < valuation.received + estimate.ttl_ms && estimate.platinum > 0 ? estimate.platinum : null}
        {@const ducats = estimate?.ducats > 0 ? estimate.ducats : null}
        {@const rankCap = row.group === 'mods' && row.maxRank > 0 ? row.maxRank : null}
        <button class="item-card" aria-pressed={selected === row.key} onclick={(event) => openCard(row, event.currentTarget)}>
          <span class="item-img-wrap">
            <RelicImage image={row.image} fallback={row.fallback_image} size={96} />
            <span class="marks">{@render badges(row)}</span>
            <span class="card-detail">Détails</span>
            {#if showSetProgress && row.missingTypes}
              <b class="incomplete">{row.parts.length - row.missingTypes}/{row.parts.length}</b>
            {:else}
              <b>x{number.format(row.quantity)}</b>
            {/if}
          </span>
          <span class="item-body">
            <span class="item-name" title={row.name}>{row.name}</span>
            <span class="item-type">{row.group === 'mods' ? 'Mod' : displayCategory(row)}
              {#if showSetProgress && row.missingTypes}
                · {number.format(row.missingTypes)} {row.missingTypes === 1 ? 'pièce' : 'pièces'} à compléter
              {/if}
            </span>
            <span class="metrics">
              <span class:known={platinum != null}><img src={platinumIcon} alt="Platines" />{platinum ?? '-'}</span>
              {#if group === 'all' || group === 'parts' || group === 'sets'}
                <span class:known={ducats != null}><img src={ducatIcon} alt="Ducats" />{ducats ?? '-'}</span>
                <span class:known={ducats && platinum}><img src={ducatIcon} alt="Ducats" />/<img src={platinumIcon} alt="Platine" />{ducats && platinum ? Number((ducats / platinum).toFixed(2)) : '-'}</span>
              {/if}
            </span>
            {#if rankCap !== null && estimate?.max_rank === rankCap}
              <!-- The shared estimate has no buy/sell orders by rank. -->
              <span class="rank-orders" title="Offres par rang indisponibles">
                {#each [rankCap, 0] as rank}
                  {#each ['WTS', 'WTB'] as side}
                    <span class="inventory-rank-order-box">
                      <span>{side} R{rank}</span>
                      <strong>-</strong>
                    </span>
                  {/each}
                {/each}
              </span>
            {/if}
            {#if row.rank != null && rankCap !== null}
              <span class="item-rank-bar" aria-hidden="true"><span class:max={row.rank === rankCap} style:width={100 * row.rank / rankCap + '%'}></span></span>
              <span class="item-rank-text" aria-label={'Rang ' + row.rank + ' sur ' + rankCap}>{row.rank}/{rankCap}</span>
            {:else if row.rank !== undefined}
              <span class="item-rank-text">{row.rank === null ? 'Rang inconnu' : 'Rang ' + row.rank}</span>
            {:else if rankCap !== null}
              <span class="item-rank-text" title="Rang individuel indisponible">Rang max. {rankCap}</span>
            {/if}
          </span>
        </button>
      {/each}
    </div>
    {#if showOrders}
      {#key details.key}
        <InventoryOrders item={details} bind:heading={itemHeading} close={closeDetail}
          openMarket={rank => onMarket({ ...details, rank })}
          openDetails={async () => { orderPanel = false; await tick(); itemHeading?.focus(); }} />
      {/key}
    {/if}
    </div>
  {:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (the overflow region must be keyboard scrollable) -->
  <div class="inventory-table" role="region" aria-label="Objets et quantités en stock" tabindex="0">
    <table aria-label="Objets et quantités en stock">
      <thead><tr><th scope="col">Objet</th><th scope="col">Catégorie</th>
        {#if showSetProgress}<th scope="col" aria-sort={sort === 'missing-parts' ? 'other' : undefined}>Pièces à compléter</th>{/if}
        <th scope="col">Quantité</th>
      </tr></thead>
      <tbody>
        {#each shown as row (row.key)}
          <tr class:selected={selected === row.key}>
            <th scope="row"><button class="row-name" aria-pressed={selected === row.key} onclick={() => { selected = row.key; }}><RelicImage image={row.image} fallback={row.fallback_image} size={24} />{row.name}{@render badges(row)}</button></th>
            <td>{displayCategory(row)}{#if row.rank !== undefined} · {row.rank === null ? 'Rang inconnu' : 'Rang ' + row.rank}{/if}</td>
            {#if showSetProgress}<td>{number.format(row.missingTypes)}</td>{/if}
            <td>{number.format(row.quantity)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
  {/if}
  {#if pageCount > 1}
    <div class="inventory-pages" aria-label="Pagination">
      <button disabled={currentPage === 0} onclick={() => { page = currentPage - 1; }}>Précédent</button>
      <span>Page {currentPage + 1} sur {pageCount}</span>
      <button disabled={currentPage === pageCount - 1} onclick={() => { page = currentPage + 1; }}>Suivant</button>
    </div>
  {/if}
{/if}
{#if details && !showOrders}
  <section class="inventory-detail" aria-label="Détails de l’objet">
    <div class="detail-title"><RelicImage image={details.image} fallback={details.fallback_image} size={64} /><div><h2 tabindex="-1" bind:this={itemHeading}>{details.name}</h2><p>{displayCategory(details)} · {number.format(details.quantity)} {details.parts ? setLabel(details.quantity) : 'en stock'}</p></div></div>
    <code>{details.id}</code>
    {#if details.rank !== undefined}
      <p>{details.rank === null ? 'Rang inconnu' : 'Rang ' + details.rank} · {number.format(details.quantity)} à ce rang</p>
    {/if}
    <button onclick={closeDetail}>Fermer le détail</button>
    {#if details.build}
      {#if details.build.parts.length}
        <ul class="set-parts" aria-label="Pièces montées">
          {#each details.build.parts as part}
            <li><span>{part.name}</span><code>{part.id}</code></li>
          {/each}
        </ul>
      {:else}
        <p>Pièces montées non renseignées dans l’inventaire.</p>
      {/if}
    {:else}
      {#if details.group !== 'resources'}
        <button onclick={() => onMarket({ ...details, simulationStock: stockEstimate?.free ?? null, stockRevision: revision })}>Voir les offres du marché</button>
      {/if}
      <button type="button" aria-label={'Sources de butin · ' + details.name} onclick={() => onSources(details)}>Sources de butin</button>
      {#if details.parts}
        <ul class="set-parts" aria-label="Pièces nécessaires pour un ensemble">
          {#each details.parts as part (part.id)}
            <li>
              <span>{part.name}</span>
              <strong>{number.format(part.owned)} / {number.format(part.required)}{#if part.missing > 0n}
                <small> · {number.format(part.missing)} {part.missing === 1n ? 'manquant' : 'manquants'}</small>
              {/if}</strong>
            </li>
          {/each}
        </ul>
      {/if}
      <details class="stock-reservations">
        <summary>Stock réservé aux objectifs</summary>
        <button type="button" disabled={reservationBusy || !source} onclick={loadReservations}>
          {reservations ? 'Recalculer les réservations' : 'Calculer les réservations'}
        </button>
        {#if reservationBusy}<p role="status">Calcul des besoins…</p>{/if}
        {#if reservationError}<p class="notice" role="alert">{reservationError}</p>{/if}
        {#if stockEstimate}
          <p>Disponibles pour la revente · {stockEstimate.free === null ? 'Inconnu' : number.format(stockEstimate.free)}.</p>
          {#if stockEstimate.reasons.length}
            <p>{reservationLabel(stockEstimate.reserved)} · {stockEstimate.reasons.map(reason => stockReason[reason]).join(', ')}.</p>
          {/if}
          {#if stockEstimate.free === null && stockEstimate.unknown.length}
            <p>Données à confirmer · {stockEstimate.unknown.map(reason => stockReason[reason]).join(', ')}.</p>
          {/if}
        {/if}
        {#if reservations}
          {#if foundryReport?.incomplete}<p>Fonderie · Le rapport est incomplet. Vérifie le catalogue de recettes et les objectifs.</p>
          {:else if foundrySet}
            {@render setNeeds('Fonderie', foundrySet)}
          {:else if foundryReport}
            <p>Fonderie · {reservationLabel(foundryObject?.reserved, foundryObject?.missing)}.
              {#if exactStack && details.quantity >= (foundryObject?.reserved ?? 0n)}
                {number.format(details.quantity - (foundryObject?.reserved ?? 0n))} hors besoins de fonderie.
              {/if}
            </p>
          {/if}
          {#if !reservations.masteryGoalsKnown}
            <p>Maîtrise · Les objectifs à protéger restent inconnus.</p>
          {:else if reservations.hasMasteryGoals}
            {#if masteryReport?.incomplete}<p>Maîtrise · Rapport incomplet. Charge les recettes dans la feuille de route et vérifie les objectifs.</p>
            {:else if masterySet}
              {@render setNeeds('Maîtrise', masterySet)}
            {:else if masteryReport && !details.parts}
              <p>Maîtrise · {reservationLabel(masteryObject?.reserved, masteryObject?.missing)}.</p>
            {/if}
          {/if}
          {#if (reservations.foundry && !foundryReport) || (reservations.mastery && !masteryReport)}
            <p role="status">L’instantané a changé. Recalcule les réservations pour voir les quantités à jour.</p>
          {/if}
          {#if foundryReport && masteryReport}<p>Un même exemplaire peut figurer dans les deux rapports.</p>{/if}
        {/if}
      </details>
      {#if details.group !== 'resources'}
      {#key protectionKey(details)}
        <details class="stock-reservations">
          <summary>Protection manuelle pour la revente</summary>
          {#if details.rank !== undefined}<p>Cette protection s’applique à tous les rangs de ce mod.</p>{/if}
          <form class="protection-form" onsubmit={(event) => saveProtection(event, details)}>
            <label><input name="locked" type="checkbox" checked={itemProtection?.locked ?? false}> Exclure toute la quantité</label>
            <label>Exemplaires de secours <input name="spare" type="number" min="0" max={MAX_SPARE} step="1" value={itemProtection?.spare ?? ''}
              aria-describedby="inventory-item-reserve-help"></label>
            <button type="submit">Enregistrer</button>
          </form>
          <p id="inventory-item-reserve-help">Laisse le champ vide pour appliquer la réserve globale de {number.format(defaultReserve)}.</p>
          {#if protectionError}<p class="notice" role="alert">{protectionError}</p>{/if}
          <p role="status">{protectionStatus === protectionKey(details) ? 'Protection enregistrée.' : ''}</p>
          {#if manual}
            <p>{number.format(manual.reserved)} protégés · {number.format(manual.free)} hors protection manuelle.</p>
          {:else if itemProtection?.locked}
            <p>Toutes les piles de cet identifiant sont exclues.</p>
          {:else if itemReserve}
            <p>{number.format(itemReserve)} à conserver pour cet identifiant, sur l’ensemble de ses piles.</p>
          {/if}
          <p>Les objectifs de Fonderie et de Maîtrise ont leurs propres estimations ci-dessus.</p>
        </details>
      {/key}
      {/if}
    {/if}
  </section>
{/if}

{#snippet valuationTotal(label, value)}
  <p><strong>{label}</strong> · {value.platinumUnknown ? 'Au moins ' : ''}{number.format(value.platinum)} platines
    {#if value.ducats || value.ducatsUnknown} · {value.ducatsUnknown ? 'Au moins ' : ''}{number.format(value.ducats)} ducats{/if}
    {#if value.platinumUnknown} · {number.format(value.platinumUnknown)} sans prix en platine{/if}
    {#if value.ducatsUnknown} · {number.format(value.ducatsUnknown)} sans valeur en ducats{/if}
  </p>
{/snippet}

{#snippet setNeeds(label, plan)}
  {#if plan.possible !== null}<p>{label} · {number.format(plan.possible)} {setLabel(plan.possible)} après réservation.</p>{/if}
  {#each plan.components.filter((part) => part.reserved > 0n) as part (part.id)}
    <p>{part.name} · {reservationLabel(part.reserved)}.</p>
  {/each}
{/snippet}

<style>
  .with-orders { display: grid; grid-template-columns: minmax(0, 1fr) 360px; align-items: start; gap: .75rem; }
  @media (max-width: 1100px) { .with-orders { display: block; } }
  .inventory-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: .45rem .8rem;
    margin-block: 1rem .75rem;
    padding-block-end: .5rem;
    border-block-end: 1px solid var(--border);
  }
  .inventory-toolbar :global(.eras) { flex: 1 1 max-content; min-inline-size: 0; margin: 0; gap: .25rem; }
  .inventory-toolbar :global(.eras > button) {
    min-block-size: 2rem;
    padding: .3rem .6rem;
    border: 0;
    border-block-end: 2px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
  }
  .inventory-toolbar :global(.eras > button[aria-pressed=true]) {
    border-block-end-color: var(--accent);
    color: var(--accent);
  }
  .inventory-toolbar .inventory-filters {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    justify-content: flex-end;
    gap: .35rem .5rem;
    margin-inline-start: auto;
    max-inline-size: 100%;
    padding: 0;
    border: 0;
  }
  .inventory-toolbar .inventory-filters :is(input, select) { min-block-size: 2rem; max-inline-size: 100%; padding: .25rem .4rem; }
  .inventory-toolbar .inventory-filters label { min-inline-size: 0; }
  .inventory-value { margin-block: .7rem; }
  .inventory-value p { margin-block: .35rem; }
  .inventory-cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr)); gap: .75rem; margin-block: 1rem; }
  @media (max-width: 800px) {
    .inventory-cards { grid-template-columns: repeat(auto-fill, minmax(min(100%, 160px), 1fr)); }
  }
  .item-card {
    display: flex; flex-direction: column; padding: 0; overflow: hidden;
    text-align: start; border-radius: .62rem; background: var(--panel);
    transition: border-color .12s, background-color .12s;
  }
  .item-card:hover { border-color: color-mix(in srgb, var(--accent) 25%, transparent); background: var(--control); }
  .item-card[aria-pressed=true] { border-color: var(--accent); }
  .marks { position: absolute; inset: .4rem auto auto .4rem; display: flex; gap: .2rem; }
  .mark { color: var(--success); background: var(--panel); border: 1px solid currentColor; padding: 0 .22rem; border-radius: .25rem; font: 700 13px/1.25 var(--electron-display); }
  .mark[data-mark=V] { color: var(--danger, #ff7777); }
  .mark[data-mark=C] { color: var(--electron-blue); }
  .mark[data-mark=F] { color: var(--warning); }
  .item-img-wrap {
    position: relative; display: grid; place-items: center; height: 120px;
    padding: .6rem; border-bottom: 1px solid var(--border);
    background: color-mix(in oklab, var(--panel) 65%, black);
  }
  .item-img-wrap b {
    position: absolute; right: .5rem; bottom: .375rem;
    font: 700 1rem/1.5 var(--electron-display); color: var(--success);
    text-shadow: 0 1px 2px rgb(0 0 0 / .8);
  }
  .item-img-wrap .incomplete { color: var(--electron-blue); }
  .card-detail {
    position: absolute; top: .375rem; right: .375rem; padding: .125rem .375rem;
    border: 1px solid var(--border); border-radius: .25rem;
    background: var(--sidebar); color: var(--muted);
    font: 600 var(--type-small)/1.33 var(--electron-display); opacity: 0;
  }
  .item-card:is(:hover, :focus-visible) .card-detail { opacity: 1; }
  .item-body { display: flex; flex-direction: column; gap: .2rem; padding: .62rem .68rem; }
  .item-name { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; font: 600 max(12px, .9rem)/1.5 var(--electron-display); }
  .item-type { font-size: var(--type-small); color: var(--muted); }
  .metrics {
    display: flex; flex-wrap: wrap; align-items: center; gap: .25rem .75rem;
    min-height: 1.75rem; margin-top: .25rem; font: 700 1rem/1.5 var(--electron-display);
    letter-spacing: .02em; color: var(--muted); overflow-wrap: anywhere;
  }
  .metrics span { display: inline-flex; align-items: center; gap: .25rem; }
  .metrics img { width: 1rem; height: 1rem; object-fit: contain; }
  .metrics .known { color: var(--accent); }
  .rank-orders { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .25rem; }
  .inventory-rank-order-box {
    display: grid; gap: .125rem; min-height: 2rem; align-content: center;
    border: 1px solid color-mix(in oklab, var(--accent) 50%, transparent);
    background: color-mix(in oklab, var(--accent) 20%, transparent);
    border-radius: .375rem; padding: .25rem .375rem;
    font: 400 var(--type-small)/1.33 var(--electron-display); letter-spacing: .04em;
    color: color-mix(in oklab, var(--accent) 80%, white);
  }
  .inventory-rank-order-box strong { font: 700 var(--type-small)/1.05 var(--electron-display); letter-spacing: .01em; color: var(--accent); }
  .item-rank-text { font-size: var(--type-caption); color: var(--muted); }
  .item-rank-bar { margin-top: .2rem; height: .28rem; width: 100%; overflow: hidden; border-radius: 999px; background: var(--border); }
  .item-rank-bar span { display: block; height: 100%; background: var(--warning); border-radius: inherit; }
  .item-rank-bar .max { background: var(--success); }
  .resource-grid {
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 13rem), 1fr));
    gap: .75rem;
  }
  .resource-card {
    display: grid;
    grid-template-columns: 52px minmax(0, 1fr);
    align-items: center;
    gap: .625rem;
    padding: .5rem .625rem;
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: .65rem;
  }
  .resource-card:hover { background: var(--control); }
  .resource-art {
    display: grid;
    place-items: center;
    inline-size: 52px;
    block-size: 52px;
    border-radius: .4rem;
    background: var(--control);
  }
  .resource-card h2 { font-size: max(12px, .9rem); margin: 0 0 .25rem; line-height: 1.15; }
  .resource-card button {
    border: 0;
    padding: .125rem 0;
    text-align: start;
    overflow-wrap: anywhere;
    font: inherit;
    background: transparent;
  }
  .resource-card button[aria-pressed=true] { color: var(--accent); background: transparent; }
  .resource-count { margin: 0; color: var(--muted); font-size: var(--type-small); font-variant-numeric: tabular-nums; }
  .row-name, .detail-title { display: flex; align-items: center; gap: .55rem; }
  .row-name :global(img), .detail-title :global(img) { flex-shrink: 0; }
  .set-filter { display: inline-flex; gap: .45rem; align-items: center; margin-block: .65rem 0; }
  .set-parts { flex-basis: 100%; list-style: none; padding: 0; margin: 0; }
  .set-parts li { display: flex; justify-content: space-between; gap: .6rem; padding: .3rem 0; }
  .stock-reservations { flex-basis: 100%; }
  .stock-reservations summary { cursor: pointer; margin-block: .4rem; }
  .protection-form { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  .protection-form input[type="number"] { inline-size: 5rem; }
  .protection-form + p:empty { margin: 0; }
</style>
