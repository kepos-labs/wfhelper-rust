<script module>
  // Ephemeral context for the inventory → Wiki → inventory round trip.
  let wikiOrigin = null;
</script>

<script>
  import InventoryShards from './InventoryShards.svelte';
  import { onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { GROUPS, inventoryGroup } from './inventoryGroups.js';
  import { effectiveReserve, foundryReservations, manualReservation, MAX_SPARE, protectionKey, readDefaultReserve, readProtections, reservationLabel, setReservation, stockProtection, writeProtections } from './inventoryReservations.js';
  import { compareInventorySetProgress, inventorySetProgress } from './inventorySetProgress.js';
  import { decodeMasteryPins, masteryPinKey } from './masteryPins.js';
  import { inventoryValue, nextPriceExpiry, setPartValue, withRankPrices } from './inventoryValue.js';
  import { favoriteKey } from './marketFavorites.js';
  import { groupPreferences, readGroup, saveGroup, inventoryFavorite, readFavorites, toggleInventoryFavorite } from './inventoryPreferences.js';
  import { isRankedGroup, rankedRows } from './inventoryRanks.js';
  import { itemNames, localizeRows } from './itemLanguage.js';
  import InventoryCard from './InventoryCard.svelte';
  import InventoryList from './InventoryList.svelte';
  import { compareQuote, estimateFor, quote, toggleRange, quoteLabel } from './inventoryDisplay.js';
  import InventoryOrders from './InventoryOrders.svelte';
  import RelicImage from './RelicImage.svelte';
  import SegmentedControl from './SegmentedControl.svelte';
  import PetGenetics from './PetGenetics.svelte';
  import platinumIcon from '../../assets/Platinum.png?no-inline';
  import ducatIcon from '../../assets/icons/misc/ducats.png?no-inline';
  let { onMarket, onSources, onRelic = null, initialItem, catalogRevision } = $props();

  import { badgeTitles, readItems } from './itemPreferences.js';
  const options = readItems();
  let marks = $state.raw({});
  let nextClaim = Infinity;
  const pageSize = 48;
  const inventoryOptions = [...GROUPS.slice(0, 5), ['sets', 'Ensembles'], ...GROUPS.slice(5)];
  const preferencesKey = 'wfhelper-rust:inventory-display';
  function preferences() {
    try { return JSON.parse(localStorage.getItem(preferencesKey)) ?? {}; }
    catch { return {}; }
  }
  const saved = preferences();
  let editing = $state(false);
  let filters = $state(false);
  let showValue = $state(saved.value !== false);
  let showSearch = $state(saved.search !== false);
  let showSort = $state(saved.sort !== false);
  let selectionMode = $state(false);
  const selectionKey = 'wfhelper-rust:inventory-selections';
  function savedSelections() {
    try {
      const entries = JSON.parse(localStorage.getItem(selectionKey) ?? '[]');
      return Array.isArray(entries) ? entries.filter(entry => typeof entry?.name === 'string'
        && Array.isArray(entry.keys) && entry.keys.every(k => typeof k === 'string')) : [];
    } catch { return []; }
  }
  let selections = $state.raw(savedSelections());
  let selectionName = $state('');
  let selectionMessage = $state('');
  const named = $derived(selections.find(entry => entry.group === group && entry.name === selectionName.trim()));
  function persistSelection(remove) {
    const name = selectionName.trim();
    if (!name || (!remove && !picked.length)) return;
    const next = selections.filter(entry => entry !== named);
    if (!remove) next.push({ name, group, keys: picked.map(row => row.key) });
    try {
      localStorage.setItem(selectionKey, JSON.stringify(next));
      selections = next;
      selectionMessage = remove ? 'Sélection supprimée.' : 'Sélection enregistrée sur cet appareil.';
      if (remove) selectionName = '';
    } catch { selectionMessage = 'Enregistrement local impossible.'; }
  }
  function loadSelection(name) {
    selectionName = name;
    if (!named) return;
    const keys = new Set(named.keys);
    checked = new Set(grouped.filter(row => keys.has(row.key)).map(row => row.key));
    anchor = null;
    selectionMessage = checked.size + ' / ' + keys.size + ' objets retrouvés.';
  }
  let checked = $state.raw(new Set());
  let anchor = null;
  let dialog = $state(null);
  let toolbarHeight = $state(0);
  const origin = untrack(() => wikiOrigin && (!initialItem || wikiOrigin.id === initialItem.id)
    ? wikiOrigin : null);
  const firstGroup = untrack(() => origin ? origin.group : initialItem ? 'all'
    : inventoryOptions.some(([id]) => id === saved.group) ? saved.group : 'parts');
  let group = $state(firstGroup);
  let copies = $state(false);
  let favorite = $state('');
  let favorites = $state.raw([]);
  let favoriteError = $state('');
  const marketReady = $derived(valuation.catalogReady ?? Object.entries(valuation.items).some(([key, item]) => !key.startsWith('set:') && item.slug));
  const favoriteKeys = $derived(new Set(favorites.map(favoriteKey)));
  function toggleFavorite(entry) {
    try {
      favorites = toggleInventoryFavorite(entry);
      favoriteError = '';
    } catch (error) { favoriteError = error.message; }
  }
  let mastered = $state('');
  let vaulted = $state('');
  let minimum = $state(undefined);
  let rankFilter = $state('');
  const activeFilters = $derived([category, copies, mastered, vaulted, favorite, minimum, rankFilter, resourceMinimum].filter(Boolean).length);
  function applyFilters(values) {
    ({ category, copies, mastered, vaulted, favorite, minimum, rankFilter, resourceMinimum,
      sort, completeOnly, valueFloor, valueScope } = values);
    if (source != null && category && !categories.includes(category)) category = '';
    sortStatus = '';
    page = 0;
  }
  function resetFilters() {
    query = '';
    applyFilters(groupPreferences(group));
  }
  function toggle(row, event) {
    if (showOrders) closeDetail();
    selectionMode = true;
    const shift = event.shiftKey;
    checked = toggleRange(checked, matches, row.key, anchor, shift);
    anchor = row.key;
  }
  function saveDisplay() {
    try {
      localStorage.setItem(preferencesKey, JSON.stringify({
        group, mode, value: showValue, search: showSearch, sort: showSort,
      }));
    } catch { sortStatus = 'Disposition conservée pour cette session seulement.'; }
  }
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
  const allRanks = $derived(rankedRows(rows, modRanks, valuation.items));
  const displayRows = $derived(category
    ? rankedRows(rows.filter(row => row.category === category), modRanks, valuation.items) : allRanks);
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
  const overallValue = $derived(valuationAvailable ? inventoryValue(allRanks, valuation.items, valueScope, valueFloor, valuation.received, valuationClock) : null);

  let warning = $state('');
  let selected = $state(null);
  let query = $state(saved.search === false ? '' : origin?.query ?? '');
  let mode = $state(saved.mode === 'table' ? 'table' : 'cards');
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
  let incomingId = $state(untrack(() => origin ? null : initialItem?.id ?? null));
  let incomingMissing = $state('');
  let itemHeading = $state(null);
  let detailTrigger;
  let filtersButton;
  let orderPanel = $state(false);

  function focusDetail() {
    if (dialog && !dialog.open) dialog.showModal();
    itemHeading?.focus({ preventScroll: true });
  }
  async function openCard(row, trigger, expand = false) {
    favoriteError = '';
    if (row.group === 'relics' && onRelic && !row.build) {
      trigger?.focus({ preventScroll: true });
      if (await onRelic(row, trigger) !== false) return;
    }
    detailTrigger = trigger;
    orderPanel = !expand && mode === 'cards' && !row.build &&
      (row.group === 'parts' || (isRankedGroup(row.group) && row.rank != null));
    selected = row.key;
    await tick();
    if (orderPanel) itemHeading?.focus({ preventScroll: true });
    else focusDetail();
  }

  function closeDetail() {
    dialog?.close();
    orderPanel = false;
    selected = null;
    (detailTrigger?.isConnected ? detailTrigger : filtersButton)?.focus({ preventScroll: true });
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
  function rowMarks(row) { return marks[row.parts ? 'set:' + row.id : row.id] ?? ''; }
  function advancedMatch(row) {
    if (copies && row.quantity <= 1n) return false;
    if (favorite && marketReady) {
      const entry = inventoryFavorite(row, estimateFor(row, valuation.items));
      if (Boolean(entry && favoriteKeys.has(favoriteKey(entry))) !== (favorite === 'yes')) return false;
    }
    if (mastered && rowMarks(row).includes('M') !== (mastered === 'yes')) return false;
    if (vaulted && rowMarks(row).includes('V') !== (vaulted === 'yes')) return false;
    if (rankFilter && (row.rank == null || (row.rank > 0) !== (rankFilter === 'yes'))) return false;
    if (+minimum > 0 && (quote(row, valuation, valuationClock, 'platinum') ?? 0) < +minimum) return false;
    return true;
  }
  const matches = $derived.by(() => {
    const terms = normal(query.trim()).split(/\s+/).filter(Boolean);
    const activeSort = sort;
    return grouped.filter((row) => (!incomingId || incomingId === row.id) && (!category || category === row.category) &&
      (group !== 'sets' || !completeOnly || row.quantity > 0n) &&
      (group !== 'resources' || row.quantity >= minimumStock) &&
      advancedMatch(row) && terms.every((term) => row.search.includes(term))).sort((a, b) => {
        if (/^(platinum|ducats)/.test(activeSort)) {
          const order = compareQuote(a, b, activeSort, valuation, valuationClock);
          if (order) return order;
        }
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
  const picked = $derived(grouped.filter(row => checked.has(row.key)));
  const pickedValue = $derived(selectionMode && picked.length
    ? inventoryValue(picked, valuation.items, 'tradable', 0, valuation.received, valuationClock) : null);
  const pageCount = $derived(Math.max(1, Math.ceil(matches.length / pageSize)));
  const currentPage = $derived(Math.min(page, pageCount - 1));
  const details = $derived(grouped.find((row) => row.key === selected));
  const showOrders = $derived(orderPanel && mode === 'cards' && details != null);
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
    query = '';
    applyFilters(readGroup(next));
    filters = false;
    selectionMode = false;
    selectionMessage = selectionName = '';
    checked = new Set();
    anchor = null;
    saveDisplay();
    selected = null;
    page = 0;
  }

  let heading = $state(null);
  function goPage(index) {
    page = index;
    heading?.scrollIntoView({ block: 'start' });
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
    const next = nextPriceExpiry(valuation.items, valuation.received, valuationClock);
    if (Number.isFinite(next)) valuationExpiry = setTimeout(trackValuationExpiry, Math.max(1, next - valuationClock));
  }

  let checkedPrices = false;
  async function readValuation(refresh = false) {
    if (valuationBusy || source == null || disposed) return;
    valuationBusy = true;
    const requestedRevision = revision;
    const received = performance.now();
    try {
      const report = await invoke('inventory_market_values', { refresh });
      if (disposed || revision !== requestedRevision) return;
      valuation = { items: withRankPrices(report), received, catalogReady: report.catalog_ready };
      trackValuationExpiry();
      valuationWarning = report.warning ?? '';
      if (!checkedPrices && !refresh && (
        (!report.ranks && rows.some(row => isRankedGroup(row.group)))
        || (favorites.length && !marketReady)
        || (sets.length && !Object.keys(report.items).some(key => key.startsWith('set:')))
      )) {
        checkedPrices = true;
        queueMicrotask(() => { if (!disposed) void readValuation(true); });
      }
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
        const shards = snapshot.archon_shards;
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
            shardCopies: group === 'equipment' ? shards?.copies?.[row.id]?.map(copy => ({
              slots: copy.slots.map(slot => slot && ({ ...slot,
                stock: shards.stock.find(entry => entry.kind === slot.kind && entry.tauforged === slot.tauforged),
              })),
            })) : undefined,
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
        if (selected && !details) closeDetail();
        if (checked.size) checked = new Set(picked.map(row => row.key));
      } else {
        warning = '';
      }
    } catch (error) {
      warning = String(error);
    } finally {
      busy = false;
    }
  }

  untrack(() => applyFilters(incomingId ? groupPreferences(firstGroup) : readGroup(firstGroup)));
  if (origin) page = origin.page;
  $effect(() => {
    if (incomingId) return;
    saveGroup(group, { category, copies, mastered, vaulted, favorite, minimum, rankFilter, resourceMinimum,
      sort, completeOnly, valueFloor, valueScope });
  });
  function showSources(item) {
    wikiOrigin = { id: item.id, group, query, page: currentPage };
    onSources({ ...item, exact: true });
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
    wikiOrigin = null;
    try { favorites = readFavorites(); }
    catch { favoriteError = 'Favoris du Marché illisibles.'; }
    if (initialItem && !origin) {
      refresh(true).then(async () => {
        if (incomingId !== initialItem.id) return;
        const row = displayRows.find((row) => row.id === initialItem.id && row.quantity > 0n);
        if (row) {
          if (row.group === 'resources') group = 'resources';
          selected = row.key;
          await tick();
          focusDetail();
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
  {#each [...rowMarks(row)] as letter}
    {#if options[letter]}<span class="mark" data-mark={letter} title={badgeTitles[letter]}>{letter}</span>{/if}
  {/each}
{/snippet}

<svelte:window onkeydown={(event) => {
  if (event.key === 'Escape' && !event.defaultPrevented && showOrders) closeDetail();
}} />

<header class="stock-heading" bind:this={heading}>
  <h1>Inventaire ({number.format(matches.length)})</h1>
  <div class="quick-actions">
    <button title={source ? 'Relevé du ' + date.format(source * 1000) : 'Inventaire indisponible'}
      aria-label="Actualiser l’inventaire" onclick={() => refresh(true)} disabled={busy}>↻</button>
    <button aria-expanded={editing} onclick={() => editing = !editing}>
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true">
        <rect x="1" y="1" width="5" height="5" rx="1"/><rect x="10" y="1" width="5" height="5" rx="1"/>
        <rect x="1" y="10" width="5" height="5" rx="1"/><rect x="10" y="10" width="5" height="5" rx="1"/>
      </svg>{editing ? 'Terminer' : 'Modifier la disposition'}
    </button>
  </div>
</header>
{#if editing}
  <div class="advanced" role="group" aria-label="Disposition de l’inventaire">
    <label><input type="checkbox" checked={showValue} onchange={() => { showValue = !showValue; saveDisplay(); }} /> Estimation du stock</label>
    <label><input type="checkbox" checked={showSearch} onchange={() => { showSearch = !showSearch; query = ''; page = 0; saveDisplay(); }} /> Recherche</label>
    <label><input type="checkbox" checked={showSort} onchange={() => { showSort = !showSort; saveDisplay(); }} /> Tri</label>
    <button onclick={() => { showValue = showSearch = showSort = true; saveDisplay(); }}>Réinitialiser</button>
  </div>
{/if}

<div class="inventory-sticky" bind:clientHeight={toolbarHeight}>
<div class="inventory-toolbar">
<SegmentedControl label="Groupes de l’inventaire" value={group} options={inventoryOptions} onChange={chooseGroup} />
<search class="inventory-filters" onchange={() => { page = 0; }}>
  {#if showSearch}
    <label class="lookup">
      <svg aria-hidden="true" width="14" height="14" viewBox="0 0 16 16" stroke="currentColor" stroke-width="1.5" fill="none"><circle cx="6" cy="6" r="4.5"/><path d="m9.5 9.5 4 4"/></svg>
      <input type="search" aria-label="Rechercher dans l’inventaire" name="inventory" bind:value={query}
        placeholder="Rechercher…" oninput={() => { page = 0; incomingId = null; incomingMissing = ''; }} />
    </label>
  {/if}
  {#if showSort}
    {@const active = sort}
    {@const base = active.replace(/-(asc|desc)$/, '')}
    {@const ascending = active === 'name' || active.endsWith('-asc')}
    <label>Tri
      <select aria-label="Trier par" value={base} onchange={event => {
        chooseSort(event.currentTarget.value);
      }}>
        <option value="name">Nom</option><option value="quantity">Quantité</option>
        {#if group !== 'resources'}
          <option value="category">Catégorie</option><option value="platinum">Platines</option>
          <option value="ducats">Ducats</option>
          {#if showSetProgress}<option value="missing-parts">Pièces à compléter</option>{/if}
        {/if}
      </select>
    </label>
    <button type="button" class="direction" disabled={['category','missing-parts'].includes(base)}
      aria-label="Inverser le tri" title={ascending ? 'Ordre croissant' : 'Ordre décroissant'}
      onclick={() => {
        const next = base === 'name' ? ascending ? 'name-desc' : 'name' : ascending ? base : base + '-asc';
        chooseSort(next);
      }}>{ascending ? '↑' : '↓'}</button>
  {/if}
  {#if group !== 'resources'}
    <button type="button" data-inventory-mode aria-label={mode === 'cards' ? 'Afficher en liste' : 'Afficher en cartes'}
      title={mode === 'cards' ? 'Liste' : 'Cartes'} onclick={() => {
        mode = mode === 'cards' ? 'table' : 'cards'; closeDetail(); saveDisplay();
      }}>{mode === 'cards' ? '☷ Liste' : '▦ Cartes'}</button>
    <button type="button" aria-pressed={selectionMode} data-inventory-select-toggle
      onclick={() => { if (showOrders) closeDetail(); selectionMode = !selectionMode; checked = new Set(); anchor = null; }}>
      Sélection
    </button>
  {/if}
  <button type="button" bind:this={filtersButton} aria-expanded={filters} class:highlight={activeFilters > 0 || filters}
    onclick={() => filters = !filters}>Filtres{activeFilters ? ' (' + activeFilters + ')' : ''}</button>
</search>
</div>
{#if filters}
  <div class="advanced" role="group" aria-label="Filtres avancés" onchange={() => page = 0}>
    <label>Catégorie<select bind:value={category} onchange={() => { selected = null; page = 0; }}>
      <option value="">Toutes</option>
      {#each categories as code}<option value={code}>{categoryName(code)}{code === 'RawUpgrades' ? ' bruts' : ''}</option>{/each}
    </select></label>
    {#if group === 'resources'}
      <label>Stock minimum<input type="text" name="resourceMinimum" inputmode="numeric" pattern="[0-9]*" bind:value={resourceMinimum} oninput={() => page = 0} /></label>
    {:else}
      <label>Favoris du Marché<select bind:value={favorite}><option value="">Tous</option><option value="yes">Oui</option><option value="no">Non</option></select></label>
      <label>Maîtrisé<select bind:value={mastered}><option value="">Tous</option><option value="yes">Oui</option><option value="no">Sans badge M</option></select></label>
      <label>En voûte<select bind:value={vaulted}><option value="">Tous</option><option value="yes">Oui</option><option value="no">Sans badge V</option></select></label>
      <label>Prix minimum (p)<input type="number" min="0" step="any" placeholder="Tous" bind:value={minimum} oninput={() => page = 0} /></label>
      {#if isRankedGroup(group) || group === 'all'}
        <label>Rang<select bind:value={rankFilter}><option value="">Tous</option><option value="yes">Amélioré</option><option value="no">Rang 0</option></select></label>
      {/if}
    {/if}
    <label><input type="checkbox" bind:checked={copies} /> Plusieurs exemplaires</label>
    <button onclick={resetFilters}>Réinitialiser</button>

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


  </div>
{/if}
{#if selectionMode}
  <div class="advanced select-bar" data-inventory-select-bar>
    <strong>{picked.length} sélectionné(s)</strong>
    <button data-inventory-select-all onclick={() => checked = new Set([...checked, ...matches.map(row => row.key)])}>Tout sélectionner ({matches.length})</button>
    <button disabled={!checked.size} onclick={() => { checked = new Set(); anchor = null; }}>Effacer</button>
    {#if pickedValue?.counted}{@render valuationTotal('Estimation', pickedValue)}{/if}
    <small>Maj + clic pour sélectionner une plage</small>
    {#if group !== 'all' && group !== 'equipment'}
      <label>Nom <input type="text" maxlength="60" bind:value={selectionName} oninput={() => selectionMessage = ''} /></label>
      <button disabled={!selectionName.trim() || !picked.length} onclick={() => persistSelection(false)}>{named ? 'Remplacer' : 'Enregistrer'}</button>
      {#if selections.some(entry => entry.group === group)}
        <select aria-label="Sélections enregistrées" value={named?.name ?? ''} onchange={event => loadSelection(event.currentTarget.value)}>
          <option value="">Sélections enregistrées</option>
          {#each selections.filter(entry => entry.group === group) as entry}<option value={entry.name}>{entry.name}</option>{/each}
        </select>
        <button disabled={!named} onclick={() => persistSelection(true)}>Supprimer</button>
      {/if}
      {#if selectionMessage}<span role="status">{selectionMessage}</span>{/if}
    {/if}
  </div>
{/if}
</div>
{#if group === 'sets'}
  <label class="set-filter"><input type="checkbox" checked={completeOnly} onchange={toggleCompleteOnly}> Ensembles complets uniquement</label>
{/if}
{#if group === 'pets' && source != null}
  <PetGenetics animals={animals.filter((animal) => normal([animal.name, animal.species_name, animal.species].join(' ')).includes(normal(query.trim())))} />
{/if}
{#if valuationAvailable && showValue}
  <section class="inventory-value" data-inventory-value-strip aria-label="Estimation du stock">
    <div class="quick-actions">
      <SegmentedControl label="Périmètre" value={valueScope} options={[['prime','Prime'],['tradable','Échangeables']]} onChange={value => valueScope = value} />
      <SegmentedControl label="Prix minimum par exemplaire" value={valueFloor} options={[0,5,10,15].map(n => [n, n ? n + '+ p' : 'Tous'])} onChange={value => valueFloor = value} />
      <button type="button" title="Charger les cotations groupées" aria-label="Charger les cotations groupées" disabled={valuationBusy} onclick={() => readValuation(true)}>↻</button>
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
{#if favorite && !marketReady && !valuationBusy}
  <p class="notice" role="status">Filtre des favoris suspendu. <button onclick={() => readValuation(true)}>Charger le catalogue du Marché</button></p>
{/if}
<span class="sr-only" role="status">{sortStatus}</span>
{#if warning}<p class="notice" role="status">{warning}</p>{/if}
{#if incomingId}
  <p>{initialItem.name} · Depuis le Wiki <button type="button" onclick={() => chooseGroup(group)}>Afficher tout l’inventaire</button></p>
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
            <h2><button type="button" aria-pressed={selected === row.key} onclick={event => openCard(row, event.currentTarget)}>{row.name}</button></h2>
            <p class="resource-count">{resourceNumber.format(row.quantity)}</p>
            <button type="button" class="resource-sources" aria-label={'Sources de butin · ' + row.name}
              onclick={() => showSources(row)}>Sources de butin ↗</button>
          </div>
        </article>
      {/each}
    </section>
  {:else if mode === 'cards'}
    <div class:with-orders={showOrders} style:--inventory-sticky-height={toolbarHeight + 'px'}>
    <div class="inventory-cards" aria-label="Objets et quantités en stock">
      {#each shown as row (row.key)}
        {@const estimate = estimateFor(row, valuation.items)}
        {@const platinum = quote(row, valuation, valuationClock, 'platinum')}
        {@const ducats = quote(row, valuation, valuationClock, 'ducats')}
        {@const rankCap = isRankedGroup(row.group) && row.maxRank > 0 ? row.maxRank : null}
        <InventoryCard received={valuation.received} now={valuationClock} {row} {group} {platinum} {ducats} {rankCap} {estimate} {showSetProgress} {badges}
          category={displayCategory(row)} active={selected === row.key} {selectionMode} selected={checked.has(row.key)}
          onOpen={openCard} onExpand={(item, trigger) => openCard(item, trigger, true)} onToggle={toggle} />
      {/each}
    </div>
    {#if showOrders}
      {#key details.key}
        <InventoryOrders item={details} bind:heading={itemHeading} close={closeDetail}
          openMarket={rank => onMarket({ ...details, rank })}
          openDetails={async () => { orderPanel = false; await tick(); focusDetail(); }} />
      {/key}
    {/if}
    </div>
  {:else}
    <InventoryList rows={shown} {selected} {showSetProgress} {sort} {displayCategory} {valuation}
      {valuationClock} {badges} {marks} {group} {onMarket} {selectionMode} onOpen={openCard}
      onSort={chooseSort} isChecked={row => checked.has(row.key)} onToggle={toggle} />
  {/if}
  {#if pageCount > 1}
    <div class="inventory-pages" aria-label="Pagination">
      <button disabled={currentPage === 0} onclick={() => goPage(currentPage - 1)}>Précédent</button>
      <span>Page {currentPage + 1} sur {pageCount}</span>
      <button disabled={currentPage === pageCount - 1} onclick={() => goPage(currentPage + 1)}>Suivant</button>
    </div>
  {/if}
{/if}
{#if details && !showOrders}
      {@const price = quote(details, valuation, valuationClock, 'platinum')}
      {@const worth = quote(details, valuation, valuationClock, 'ducats')}
      {@const estimate = estimateFor(details, valuation.items)}
      {@const entry = inventoryFavorite(details, estimate)}
  <dialog class="item-dialog" bind:this={dialog} aria-label="Détails de l’objet"
    oncancel={event => { event.preventDefault(); closeDetail(); }}
    onclick={event => { if (event.target === dialog) closeDetail(); }}>
  <section class="inventory-detail" aria-label="Détails de l’objet">
    <div class="detail-title"><RelicImage image={details.image} fallback={details.fallback_image} size={64} /><div><h2 tabindex="-1" bind:this={itemHeading}>{details.name}</h2><p>{displayCategory(details)} · {number.format(details.quantity)} {details.parts ? setLabel(details.quantity) : 'en stock'}</p></div></div>
    <button class="close-item" aria-label="Fermer le détail" onclick={closeDetail}>×</button>
    <div class="detail-badges">{@render badges(details)}
      {#if details.parts}
        {@const pieces = setPartValue(details, valuation, valuationClock)}
        <span>Ensemble · {price == null ? '—' : number.format(price) + ' PL'}</span>
        <span>Pièces séparées · {pieces == null ? '—' : number.format(pieces) + ' PL'}</span>
      {:else if price}<span><img src={platinumIcon} alt="Platines" /> {number.format(price)}</span>{/if}
      {#if worth}<span><img src={ducatIcon} alt="Ducats" /> {number.format(worth)}</span>{/if}
    </div>
    {#if price != null}<small>{quoteLabel(details, estimate, price)}</small>{/if}
    <details class="internal-id"><summary>Identifiant du catalogue</summary><code>{details.id}</code></details>
    {#if details.shardCopies?.length}
      <section class="installed-shards">
        <h3>Éclats d’Archonte installés</h3>
        <InventoryShards copies={details.shardCopies} detailed />
      </section>
    {/if}
    {#if details.rank !== undefined}
      <p>{details.rank === null ? 'Rang inconnu' : 'Rang ' + details.rank} · {number.format(details.quantity)} à ce rang</p>
    {/if}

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
      {#if entry}
        {@const starred = favoriteKeys.has(favoriteKey(entry))}
        <button type="button" aria-pressed={starred} onclick={() => toggleFavorite(entry)}>
          {starred ? '★ Retirer des favoris du Marché' : '☆ Ajouter aux favoris du Marché'}
        </button>
      {/if}
      {#if !marketReady && !details.build && details.group !== 'resources'}
        <button onclick={() => readValuation(true)} disabled={valuationBusy}>Charger les références du Marché</button>
      {/if}
      {#if favoriteError}<p class="notice" role="status">{favoriteError}</p>{/if}
      {#if details.group !== 'resources' && (!details.parts || estimate?.slug)}
        <button onclick={() => { const item = { ...details, slug: details.parts ? estimate.slug : undefined, simulationStock: stockEstimate?.free ?? null, stockRevision: revision }; closeDetail(); onMarket(item); }}>Voir les offres du marché</button>
      {/if}
      <button type="button" aria-label={'Sources de butin · ' + details.name} onclick={() => { const item = details; closeDetail(); showSources(item); }}>Sources de butin</button>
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
          {#if details.rank !== undefined}<p>Cette protection s’applique à tous les rangs de cet objet.</p>{/if}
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
  </dialog>
{/if}

{#snippet valuationTotal(label, value)}
  <p class="valuation-total"><strong>{label}</strong> <img src={platinumIcon} alt="Platines" /> {value.platinumUnknown ? 'Au moins ' : ''}{number.format(value.platinum)}
    {#if value.ducats || value.ducatsUnknown} <img src={ducatIcon} alt="Ducats" /> {value.ducatsUnknown ? 'Au moins ' : ''}{number.format(value.ducats)}{/if}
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
  .stock-heading { display: flex; align-items: center; flex-wrap: wrap; gap: .6rem; margin-block-end: .5rem; }
  .stock-heading h1 { margin: 0; line-height: 1.25; font-size: 2.2rem; }
  .quick-actions, .advanced { display: flex; align-items: center; flex-wrap: wrap; gap: .5rem; font-size: var(--type-small); }
  .quick-actions { margin-inline-start: auto; }
  .quick-actions button, .inventory-filters button, .advanced button { display: inline-flex; gap: .35rem; align-items: center; padding: .38rem .63rem; color: var(--muted); font-size: var(--type-small); }
  .quick-actions :global(.eras) { margin: 0; gap: .25rem; flex-wrap: wrap; }
  .quick-actions :global(.eras button) { padding: .24rem .46rem; font-size: var(--type-small); }
  .quick-actions :global(.eras button[aria-pressed=true]), .inventory-filters button:is(.highlight,[aria-pressed=true]) { color: var(--accent); background: var(--nav-selected); border-color: var(--accent); }
  .advanced, .inventory-value { padding: .65rem .85rem; border: 1px solid var(--border); border-radius: .7rem; background: var(--panel); color: var(--muted); }
  .advanced { gap: .65rem; max-height: 52dvh; overflow-y: auto; }
  .advanced label { display: flex; align-items: center; gap: .4rem; flex-wrap: wrap; }
  .advanced :is(input:not([type=checkbox]),select) { max-width: 12rem; padding: .25rem .4rem; }
  .advanced input[type=number] { width: 6rem; }
  .advanced input[type=checkbox] { accent-color: var(--accent); }
  .select-bar { margin-top: .5rem; }
  .inventory-value { border: 0; background: transparent; padding: 0 .25rem; display: flex; gap: .6rem; flex-wrap: wrap; align-items: center; font-size: var(--type-small); }
  .inventory-value .quick-actions { order: 2; }
  .valuation-total { display: flex; align-items: center; gap: .4rem; flex-wrap: wrap; }
  .valuation-total img { width: 1.2rem; height: 1.2rem; object-fit: contain; }
  .inventory-sticky { background: light-dark(#f8f8fa,#0a0e17); z-index: 3; }
  @media (min-height: 650px) and (min-width: 850px) { .inventory-sticky { position: sticky; top: 0; } }
  .inventory-filters label { display: flex; align-items: center; gap: .45rem; color: var(--muted); font-size: var(--type-small); }
  .lookup { position: relative; }
  .lookup svg { position: absolute; left: .6rem; }
  .inventory-toolbar .lookup input[type=search] { padding-left: 2rem; width: min(13rem, 100%); }
  .inventory-filters .direction { color: var(--accent); background: var(--nav-selected); margin-inline-start: -.45rem; }
  .item-dialog { background: var(--panel); border: 1px solid var(--border); color: inherit; border-radius: .8rem; padding: 0; width: min(44rem,94vw); max-height: 86dvh; overflow: auto; }
  .item-dialog::backdrop { background: rgb(0 0 0 / .62); }
  .item-dialog .inventory-detail { margin: 0; border: 0; justify-content: flex-start; gap: .75rem; }
  .item-dialog .installed-shards { width: 100%; }
  .installed-shards h3 { margin: 0 0 .4rem; font-size: 1rem; }
  .item-dialog .detail-title, .item-dialog .inventory-detail > small { flex-basis: 100%; }
  .item-dialog .detail-title { flex: 1 1 100%; min-width: 0; padding-right: 1.8rem; overflow-wrap: anywhere; }
  .item-dialog .detail-title h2 { margin: 0; }
  .item-dialog .close-item { position: absolute; top: .7rem; right: .8rem; font-size: 1.4rem; border: 0; background: transparent; padding: 0 .45rem; }
  .detail-badges { flex-basis: 100%; display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; }
  .detail-badges:empty { display: none; }
  .detail-badges img { width: 1.1rem; height: 1.1rem; object-fit: contain; vertical-align: middle; }
  .internal-id { order: 10; width: 100%; color: var(--muted); font-size: var(--type-small); }
  .item-dialog code { font-size: var(--type-small); }
  .inventory-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: .45rem .8rem;
    margin-block: .35rem .65rem;
    padding-block-end: .5rem;
    border-block-end: 1px solid var(--border);
  }
  .inventory-toolbar :global(.eras) { flex: 1 1 max-content; min-inline-size: 0; margin: 0; gap: .25rem; }
  .inventory-toolbar :global(.eras > button) {
    min-block-size: 2rem;
    padding: .4rem .42rem;
    font: 500 1rem/1.5 var(--electron-display);
    border: 0;
    border-block-end: 2px solid transparent;
    border-radius: 0;
    background: transparent;
    color: var(--muted);
  }
  .inventory-toolbar :global(.eras > button[aria-pressed=true]) {
    border-block-end: 3px solid currentColor;
    color: inherit;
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
  .inventory-toolbar .inventory-filters select { width: min(10rem, 100%); }
  .inventory-sticky:has(.advanced) { max-height: 73dvh; overflow-y: auto; }
  .advanced input[type=text] { min-width: 0; width: 10rem; }
  .valuation-total strong { color: inherit; }
  .valuation-total { color: var(--accent); }
  .inventory-value { margin-block: .7rem; }
  .inventory-value p { margin-block: .35rem; }
  .inventory-cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr)); gap: .75rem; margin-block: 1rem; }
  @media (max-width: 1100px) {
    .inventory-cards { grid-template-columns: repeat(auto-fill, minmax(min(100%, 160px), 1fr)); }
  }
  .mark { color: var(--success); background: var(--panel); border: 1px solid currentColor; padding: 0 .22rem; border-radius: .25rem; font: 700 13px/1.25 var(--electron-display); }
  .mark[data-mark=V] { color: var(--danger, #ff7777); }
  .mark[data-mark=C] { color: var(--electron-blue); }
  .mark[data-mark=F] { color: var(--warning); }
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
  .resource-card .resource-sources { color: var(--muted); font-size: var(--type-small); }
  .resource-count { margin: 0; color: var(--muted); font-size: var(--type-small); font-variant-numeric: tabular-nums; }
  .detail-title { display: flex; align-items: center; gap: .55rem; }
  .detail-title :global(img) { flex-shrink: 0; }
  .set-filter { display: inline-flex; gap: .45rem; align-items: center; margin-block: .65rem 0; }
  .set-parts { flex-basis: 100%; list-style: none; padding: 0; margin: 0; }
  .set-parts li { display: flex; justify-content: space-between; gap: .6rem; padding: .3rem 0; }
  .stock-reservations { flex-basis: 100%; }
  .stock-reservations summary { cursor: pointer; margin-block: .4rem; }
  .protection-form { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  .protection-form input[type="number"] { inline-size: 5rem; }
  .protection-form + p:empty { margin: 0; }
</style>
