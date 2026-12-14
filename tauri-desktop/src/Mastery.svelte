<script>
  import { onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { itemNames, localizeRows } from './itemLanguage.js';
  import RelicImage from './RelicImage.svelte';
  import MasteryBreakdownRow from './MasteryBreakdownRow.svelte';
  import MasteryComponentDialog from './MasteryComponentDialog.svelte';
  import WorldItemDialog from './WorldItemDialog.svelte';
  import SegmentedControl from './SegmentedControl.svelte';
  import creditsIcon from '../../assets/Bounties/Credits.png?no-inline';
  import { incarnonFilters, incarnonStatus, incarnonSummary, paginateIncarnonGroups, validIncarnonFilter } from './masteryIncarnon.js';
  import { mergeProfileScans, scanProgress, selectCodexRows } from './masteryCodex.js';
  import { matchesCollectionStatus, collectionQuoteBatch, foundryCollectionLabels, matchesEquipmentAvailability, matchesFoundryState, sortMasteryCollection, summarizeCollection, validCollectionPrice } from './masteryCollection.js';
  import { decodeMasteryPins, masteredPins, masteryPinKey, restoreMasteryPins, toggleMasteryPin } from './masteryPins.js';
  import { rankMasteryPlatinum, selectMasteryQuoteIds } from './masteryPlatinum.js';
  import { masteryProjection, sumMasteryXp } from './masteryProjection.js';
  import { groupMasteryObjectives, masteryObjectiveRows, objectiveMaterialCoverage, selectObjectiveMaterials, sortObjectiveMaterials, validPlannerSort } from './masteryPlanner.js';
  import { roadmapCategories, roadmapRankRequirement, selectRoadmap, summarizeRoadmapRoute, validRoadmapMode } from './masteryRoadmap.js';
  import { watchMasteryInventory } from './masteryInventoryWatch.js';
  import { createWindowedGrid } from '../../src/lib/windowedGrid.ts';
  let { initialItem, initialTab = null, onSources, catalogRevision } = $props();

  const views = ['Collection', 'Feuille de route', 'Objectifs', 'Codex', 'Incarnon'];
  const viewKey = 'wfhelper.mastery.view';
  const collectionFiltersKey = 'wfhelper.mastery.collection.filters';
  const collectionStatuses = ['all', 'mastered', 'progress', 'missing', 'owned', 'history', 'untracked', 'subsumed', 'not-subsumed', 'shards'];
  const incarnonFilterKey = 'wfhelper.mastery.incarnon.filter';
  const breakdownKey = 'wfhelper.mastery.breakdown';
  const breakdownExpandedKey = 'wfhelper.mastery.breakdown.expanded';
  const archonExpandedKey = 'wfhelper.mastery.archon.expanded';
  const plannerSortKey = 'wfhelper.mastery.planner.sort';
  const objectiveMaterialPreviewLimit = 4;
  const roadmapModeKey = 'wfhelper.mastery.roadmap.mode';
  import { founderKey as founderPreferenceKey, readItems } from './itemPreferences.js';
  const showVaulted = readItems().V;
  const componentStateLabels = {
    building: 'En fabrication', blueprint: 'Schéma possédé, composant à fabriquer',
    owned: 'Possédé', missing: 'Manquant', unknown: 'Stock inconnu',
  };
  const goalLabels = {
    mastered: 'Maîtrisé', owned: 'Possédé', queued: 'Déjà en Fonderie',
    unavailable: 'Recette indisponible', materials: 'Composants ou schéma manquants',
    ready: 'Prêt à fabriquer',
  };
  const count = new Intl.NumberFormat('fr-FR');
  const setCategory = 'incomplete-sets';
  const categoryOrder = ['Warframes', 'Principales', 'Secondaires', 'Mêlée', 'Compagnons', 'Archwing', 'Amplificateurs', 'Nécramechs', 'Autres'];
  const ringRadius = 52;
  const ringLength = 2 * Math.PI * ringRadius;
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
  const percent = new Intl.NumberFormat('fr-FR', { style: 'percent', maximumFractionDigits: 2 });
  const platinumNumber = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const collator = new Intl.Collator('fr-FR', { numeric: true, sensitivity: 'base' });
  const fold = (text) => text.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
  let tab = $state(views[0]);
  let data = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let query = $state('');
  let filter = $state('all');
  let family = $state('');
  let sort = $state('name');
  let sortReversed = $state(false);
  let savedPins = $state.raw({ ids: [], keep: [] });
  const pins = $derived(savedPins.ids);
  let completedPins = $state.raw([]);
  let pinnedOnly = $state(false);
  let hideFounder = $state(false);
  let foundryFilter = $state('all');
  let primeFilter = $state('all');
  let vaultFilter = $state('all');
  let pinError = $state('');
  let materialsFor = $state('');
  let plannerSort = $state('xp');
  let showCoveredMaterials = $state(false);
  let limit = $state(40);
  let acquisitionsLoaded = $state(false);
  let acquisitionSource = $state('all');
  let acquisitionLimit = $state(20);
  let roadmapMode = $state('easy');
  let roadmapCategory = $state('');
  let roadmapSort = $state('recommended');
  let platinumQuotes = $state.raw(new Map());
  let roadmapQuoteExpiry = $state.raw(new Map());
  const roadmapQuoteObserved = new Map();
  let roadmapRelicSnapshot = $state.raw(null);
  let roadmapPlatinumSnapshot = $state.raw(null);
  let platinumBusy = $state(false);
  let platinumWarning = $state('');
  let bulkPricesBusy = $state(false);
  let bulkPriceWarning = $state('');
  let detailId = $state(null);
  let partSelection = $state.raw(null);
  let partTrigger;
  let linkError = $state('');
  let linkedId = $state(null);
  let completionOpen = $state(false);
  let archonOpen = $state(false);
  let filtersExpanded = $state(false);
  let searchInput = $state(null);
  let breakdown = $state('bars');
  let collectionLayout = $state('cards');
  let viewRoot = $state(null);
  const collectionGrid = createWindowedGrid();
  let incarnonFilter = $state('all');
  let incarnonRotation = $state.raw(null);
  let incarnonDetail = $state(null);
  let incarnonDetailHeading = $state(null);
  let incarnonDialog = $state(null);
  let incarnonTrigger;
  let codexProfile = $state.raw(null);
  let onlineCodex = $state.raw(null);
  let boundCodexAvailable = $state(false);
  let preferredCodexSaved = $state(false);
  let codexLinkRevision = $state(null);
  let onlineCodexLinkBusy = $state(false);
  let onlineCodexBusy = $state(false);
  let onlineCodexRetryAt = $state(0);
  let onlineCodexNow = $state(0);
  const onlineCodexWait = $derived(Math.max(0, Math.ceil((onlineCodexRetryAt - onlineCodexNow) / 1000)));
  let onlineCodexError = $state('');
  let codexHeading = $state(null);
  let codexDetailId = $state(null);
  let codexDetailHeading = $state(null);
  let codexDialog = $state(null);
  let codexDetailTrigger;
  let codexSort = $state('name');
  let codexImportError = $state('');
  let codexImportBusy = $state(false);
  let codexWarning = $state('');
  let codexPolling = $state(false);
  let codexGeneration = 0;
  let disposed = false;
  const completionGroups = [
    { title: 'Carte céleste', rows: [
      ['Normal', 'nodes'], ['Jonctions', 'junctions'],
      ['Route de l’Acier', 'steel_nodes'], ['Jonctions de la Route de l’Acier', 'steel_junctions']
    ] },
    { title: 'Inhérences', rows: [['Railjack', 'railjack'], ['Duviri', 'drifter']] },
  ];
  const shardColors = {
    crimson: 'Écarlate', amber: 'Ambre', azure: 'Azur',
    emerald: 'Émeraude', topaz: 'Topaze', violet: 'Violet',
  };
  const shardLabel = (kind, tauforged) => `${shardColors[kind] ?? 'Couleur inconnue'}${tauforged ? ' · Tauforgé' : ''}`;
  const shardKey = (kind, tauforged) => `${kind}-${tauforged}`;
  const shardStock = $derived(new Map((data?.archon_shards?.stock ?? []).map(row => [shardKey(row.kind, row.tauforged), row])));
  const codexFactions = {
    grineer: 'Grineer', corpus: 'Corpus', infestation: 'Infestation', orokin: 'Orokin', sentient: 'Sentients',
    narmer: 'Narmer', themurmur: 'Les Murmures', techrot: 'Techrot', scaldra: 'Scaldra', anarchs: 'Anarques',
    stalker: 'Stalker', unaffiliated: 'Sans faction', wildlife: 'Faune', objects: 'Objets', lore: 'Fragments',
    unknown: 'Faction inconnue',
  };
  const factionLabel = (id) => codexFactions[id] ?? id ?? 'Inconnue';
  const codexAvailable = $derived(mergeProfileScans(data?.codex?.rows ?? [], onlineCodex?.scans ?? codexProfile?.scans));
  const selectedCodex = $derived(codexAvailable.find(row => row.id === codexDetailId));
  const enemyQuery = $derived(selectedCodex && !['lore', 'objects'].includes(selectedCodex.faction)
    ? selectedCodex.name : null);
  let enemyDrops = $state.raw(null);
  const dropChance = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const dropRarities = { Common: 'Commun', Uncommon: 'Peu commun', Rare: 'Rare', Legendary: 'Légendaire' };
  const codexGroups = $derived.by(() => {
    const present = new Set(codexAvailable.map(row => row.faction ?? 'unknown'));
    return Object.keys(codexFactions).filter(faction => present.has(faction));
  });
  const codexRows = $derived(selectCodexRows(codexAvailable, { faction: family, filter, query, sort: codexSort }));
  const codexKnown = $derived(codexAvailable.filter(row => scanProgress(row) != null).length);
  const codexComplete = $derived(codexAvailable.filter(row => scanProgress(row) === 1).length);
  const codexRefreshBlocked = $derived(busy || onlineCodexBusy || codexPolling || codexImportBusy
    || onlineCodexLinkBusy || Boolean(onlineCodex && onlineCodexWait));

  let names = $state.raw(null);
  let english = $state.raw(null);
  const searchTerm = $derived(fold(query.trim()));
  const match = (text) => fold(text ?? '').includes(searchTerm);
  const matchesItem = row => !searchTerm || match(row.name) || match(row.originalName)
    || match(english?.[row.id]) || match(row.id);
  const matchesRoute = row => matchesItem(row) || row.parts?.some(matchesItem);
  function localizeEquipment(rows, labels, field = 'parts') {
    return localizeRows(rows, labels)?.map(row => row[field]
      ? { ...row, [field]: localizeRows(row[field], labels) } : row) ?? rows;
  }
  const categories = $derived.by(() => {
    const present = new Set((data?.collection ?? []).map(row => row.category));
    return [...categoryOrder.filter(category => present.delete(category)), ...[...present].sort(collator.compare)];
  });
  const categoryTabs = $derived.by(() => {
    const tabs = [...categories];
    const misc = tabs.indexOf('Autres');
    tabs.splice(misc < 0 ? tabs.length : misc, 0, setCategory);
    return ['', ...tabs];
  });
  const collectionSummary = $derived(summarizeCollection(data?.collection ?? [], data?.source != null));
  const effectiveFoundryFilter = $derived(data?.foundry_states_available ? foundryFilter : 'all');
  const foundryStateById = $derived(new Map((data?.roadmap ?? [])
    .filter(row => row.foundry_state).map(row => [row.id, row.foundry_state])));
  const collection = $derived(sortMasteryCollection((data?.collection ?? []).filter((row) =>
    (!linkedId || linkedId === row.id) &&
    (!family || row.category === family) && (!pinnedOnly || pins.includes(row.id)) &&
    matchesEquipmentAvailability(row, primeFilter, vaultFilter) &&
    matchesFoundryState(foundryStateById.get(row.id), effectiveFoundryFilter, data?.foundry_states_available) &&
    matchesItem(row) && (matchesCollectionStatus(row, filter, data?.mastery_history_available === true) ||
      (filter === 'subsumed' && row.subsumed === true) || (filter === 'not-subsumed' && row.subsumed === false) ||
      (filter === 'shards' && data?.archon_shards?.copies[row.id]?.length))), sort, undefined, platinumQuotes, sortReversed));

  const collectionById = $derived(new Map((data?.collection ?? []).map(row => [row.id, row])));
  const incompleteSets = $derived(sortMasteryCollection((data?.incomplete_sets ?? []).filter(set => {
    const equipment = collectionById.get(set.id);
    return matchesRoute(set) &&
      (!pinnedOnly || pins.includes(set.id)) &&
      matchesEquipmentAvailability(set, primeFilter, vaultFilter) &&
      matchesFoundryState(foundryStateById.get(set.id), effectiveFoundryFilter, data?.foundry_states_available) &&
      (matchesCollectionStatus(equipment, filter, data?.mastery_history_available === true) ||
        (filter === 'untracked' && !equipment));
  }), sort, collectionById, platinumQuotes, sortReversed));
  const collectionRows = $derived(family === setCategory ? incompleteSets : collection);
  const windowedCards = $derived(family === setCategory || collectionLayout === 'cards');
  const visibleCards = $derived(collectionRows.slice($collectionGrid.start, $collectionGrid.end));
  const nextCollectionQuotes = $derived(collectionQuoteBatch(collectionRows, platinumQuotes));
  const visibleCollectionQuotes = $derived(collectionQuoteBatch(windowedCards ? visibleCards : collectionRows.slice(0, limit), platinumQuotes, true));
  $effect(() => {
    if (tab !== 'Collection' || !windowedCards) return;
    const identity = JSON.stringify([family, sort, data?.source_revision, collectionRows.map(row => row.id)]);
    collectionGrid.setItems(collectionRows.length, identity);
  });
  const routeCategories = $derived(roadmapCategories(collectionById, roadmapCategory,
    data?.roadmap, cachedRelicRoute?.rows, cachedPlatinumRows));
  const suggestions = $derived(selectRoadmap((data?.roadmap ?? []).filter(matchesItem),
    collectionById, roadmapCategory, roadmapSort));
  const relicRecommendations = $derived(selectRoadmap((cachedRelicRoute?.rows ?? []).filter(matchesRoute),
    collectionById, roadmapCategory, roadmapSort));
  const platinumRecommendations = $derived(rankMasteryPlatinum(
    (cachedPlatinumRows ?? []).filter(row => (!roadmapCategory || row.category === roadmapCategory) && matchesRoute(row)),
    platinumQuotes, roadmapSort,
  ));
  const platinumBatch = $derived(selectMasteryQuoteIds(platinumRecommendations, platinumQuotes));
  const acquisitions = $derived((data?.acquisitions ?? []).filter((row) =>
    matchesItem(row) && (acquisitionSource === 'all' || row.sources[acquisitionSource]))
    .sort((a, b) => collator.compare(a.name, b.name)));
  const incarnonRows = $derived((data?.incarnons ?? []).map(row => ({
    ...row,
    weeks: incarnonRotation?.weeks.get(row.id ?? row.name) ?? null,
  })));
  const incarnation = $derived(incarnonSummary(incarnonRows));
  const incarnonGroups = [
    { key: 'Genesis', label: 'Adaptateurs Genesis' }, { key: 'Natif', label: 'Armes Incarnon natives' },
    { key: 'Type inconnu', label: 'Type à confirmer' },
  ];
  const incarnons = $derived(incarnonRows.filter(row =>
    (!family || row.slot === family) && (match(row.name) || match(row.id)) &&
    (incarnonFilter === 'all' || (incarnonFilter === 'upcoming' ? row.weeks != null : incarnonStatus(row) === incarnonFilter))));
  const incarnonPages = $derived(paginateIncarnonGroups(incarnons, incarnonGroups, limit));
  const selectedIncarnon = $derived(incarnonRows.find(row => (row.id ?? row.name) === incarnonDetail));
  const objectives = $derived(masteryObjectiveRows(pins, data?.collection));
  const foundryAction = $derived(new Map((data?.roadmap ?? []).map((item) => [item.id, item.action])));
  const objectiveXp = $derived(sumMasteryXp(objectives.map(item => item.remaining_xp)));
  const knownXp = $derived(objectiveXp.known);
  const unknownXp = $derived(objectiveXp.unknown);
  const trustedAccount = $derived(data?.source != null && !data?.warning);
  const earnedRank = $derived(trustedAccount ? data?.account?.rank ?? null : null);
  // Keep the raw route cache independent of the language, including price-only refreshes.
  const cachedRelicRoute = $derived.by(() => {
    if (!trustedAccount || roadmapRelicSnapshot?.revision !== data?.source_revision) return null;
    const route = roadmapRelicSnapshot?.route;
    return route ? { ...route, rows: localizeEquipment(route.rows, names) } : null;
  });
  const cachedPlatinumRows = $derived(trustedAccount && roadmapPlatinumSnapshot?.revision === data?.source_revision
    ? localizeEquipment(roadmapPlatinumSnapshot?.rows, names)?.map(row => ({
        ...row, resources: localizeRows(row.resources, names),
      })) : null);
  const cachedPlatinumRoutes = $derived(cachedPlatinumRows ? rankMasteryPlatinum(cachedPlatinumRows, platinumQuotes, 'recommended') : null);
  const easyXp = $derived(trustedAccount ? summarizeRoadmapRoute((data?.roadmap ?? []).map(item => ({
    xp: item.xp ?? collectionById.get(item.id)?.remaining_xp,
  }))) : null);
  const relicXp = $derived(summarizeRoadmapRoute(cachedRelicRoute?.rows));
  const pricedXp = $derived(summarizeRoadmapRoute(cachedPlatinumRoutes, item => item.estimate != null));
  const bestPlatinum = $derived(cachedPlatinumRoutes?.find(item => item.efficiency != null));
  const readyItems = $derived((data?.roadmap ?? []).filter(item => item.ready));
  const readyXp = $derived(sumMasteryXp(readyItems.map(item => item.xp ?? collectionById.get(item.id)?.remaining_xp)));
  const easyProjection = $derived(masteryProjection(data?.account, data?.account?.easy_rank, trustedAccount));
  const readyProjection = $derived(masteryProjection(data?.account, data?.account?.ready_rank, trustedAccount));
  const objectiveProjection = $derived(masteryProjection(data?.account, materialsFor === JSON.stringify(pins) ? data?.account?.objective_rank : null, trustedAccount));
  const neededXp = $derived(data?.account?.xp_into_rank != null && data.account.xp_required != null
    ? Math.max(0, data.account.xp_required - data.account.xp_into_rank) : null);
  const materialPlan = $derived(materialsFor === JSON.stringify(pins) ? data?.objective_materials : null);
  const objectiveCredits = $derived(materialPlan?.credits);
  const partialCreditCost = $derived(BigInt(objectiveCredits?.unknown_builds ?? 0) > 0n);
  const hasCreditCost = $derived(objectiveCredits != null && (partialCreditCost || BigInt(objectiveCredits.needed ?? 0) > 0n));
  const sharedMaterials = $derived(sortObjectiveMaterials([
    ...(materialPlan?.requirements ?? []),
    ...(hasCreditCost ? [{ ...objectiveCredits, id: 'credits', name: 'Crédits', partial: partialCreditCost }] : []),
  ]));
  const uncoveredMaterials = $derived(sharedMaterials.filter(row => row.partial || row.missing == null || BigInt(row.missing) > 0n));
  const visibleMaterials = $derived(showCoveredMaterials ? sharedMaterials : uncoveredMaterials);
  const plannerGroups = $derived(groupMasteryObjectives(objectives, trustedAccount ? materialPlan?.goals : null, plannerSort));
  const selectedSet = $derived(tab === 'Collection' && family === setCategory
    ? data?.incomplete_sets?.find(row => row.id === detailId) : null);
  const selectedEquipment = $derived(collectionById.get(detailId) ?? selectedSet);
  const equipmentDetail = $derived(data?.equipment_detail?.id === detailId ? data.equipment_detail : null);
  const selectedShardCopies = $derived(data?.archon_shards?.copies[detailId] ?? []);
  const selectedRelicRoute = $derived(tab === 'Feuille de route' && roadmapMode === 'relics' && detailId
    ? cachedRelicRoute?.rows.find(row => row.id === detailId) : null);
  const selectedPlatinumRoute = $derived(tab === 'Feuille de route' && roadmapMode === 'platinum' && detailId
    ? cachedPlatinumRoutes?.find(row => row.id === detailId) : null);

  $effect(() => {
    if (selectedIncarnon && tab === 'Incarnon' && incarnonDialog) {
      if (!incarnonDialog.open) incarnonDialog.showModal();
    } else if (incarnonDialog?.open) {
      incarnonDialog.close();
    }
  });

  $effect(() => {
    if (selectedCodex && tab === 'Codex' && codexDialog) {
      if (!codexDialog.open) codexDialog.showModal();
    } else if (codexDialog?.open) {
      codexDialog.close();
    }
  });

  function chooseStatus(value) {
    filter = value;
    limit = 40;
    saveCollectionFilters();
  }

  function clearSearch() {
    query = '';
    limit = 40;
    acquisitionLimit = 20;
    linkedId = null;
    searchInput?.focus();
  }

  function resetCollectionFilters() {
    clearSearch();
    sort = 'name';
    sortReversed = false;
    primeFilter = 'all';
    vaultFilter = 'all';
    foundryFilter = 'all';
    pinnedOnly = false;
    chooseStatus('all');
  }

  async function showEquipment(id, event, loadAcquisition = false) {
    if (busy) return;
    event.currentTarget.focus({ preventScroll: true });
    linkError = '';
    detailId = id;
    if (loadAcquisition) await refresh(false, true, true);
    else await refresh();
  }

  function closeEquipment() {
    detailId = null;
  }

  function focusCollectionCard(event) {
    event.currentTarget.querySelector('.card-trigger')?.focus({ preventScroll: true });
  }

  function showComponent(part, parent, event, source = 'collection') {
    partTrigger = event.currentTarget;
    partSelection = { part, parent, source };
  }

  const partDetail = $derived.by(() => {
    if (!partSelection) return null;
    const { part: initial, parent: original, source } = partSelection;
    const parent = collectionById.get(original.id) ?? original;
    const component = parent.components?.find(row => row.id === initial.id);
    const unknown = { ...initial, available: null, state: 'unknown' };
    if (!trustedAccount) return { parent, part: unknown };
    if (source === 'collection') return { parent, part: component ?? unknown };
    const goal = materialPlan?.goals.find(row => row.id === parent.id);
    const part = goal?.[source]?.find(row => row.id === initial.id);
    if (!part || part.missing == null) return { parent, part: unknown };
    let state = 'owned';
    if (BigInt(part.missing) > 0n) {
      state = component?.state === 'blueprint' || component?.state === 'building' ? component.state : 'missing';
    }
    return { parent, part: {
      id: part.id, name: part.name, available: part.owned, needed: BigInt(part.needed),
      state, tradable: component?.tradable,
    } };
  });

  function objectiveComponentTiles(item) {
    const components = new Map((item.components ?? []).map(component => [component.id, component]));
    return (item.plan?.parts ?? []).flatMap(part => {
      const component = components.get(part.id);
      const building = component?.state === 'building';
      const blueprint = component?.state === 'blueprint';
      // Like Electron's isRecipePartPath, distinguish recipe items from raw materials.
      const recipePart = /\/Types\/Recipes\//i.test(part.id);
      if (!recipePart && !blueprint && !building) return [];

      const short = BigInt(part.missing) > 0n;
      const heldRecipe = !short && /Blueprint$/i.test(part.id);
      if (!short && !heldRecipe && !building) return [];

      return [{ part, art: collectionById.get(part.id),
        state: building ? 'building' : blueprint ? 'blueprint' : heldRecipe ? 'recipe' : 'missing' }];
    });
  }

  function closeComponent() {
    partSelection = null;
    if (partTrigger?.isConnected) partTrigger.focus({ preventScroll: true });
    partTrigger = null;
  }

  function chooseTab(name) {
    if (tab === 'Feuille de route' && name !== tab) {
      roadmapCategory = '';
      roadmapSort = 'recommended';
    }
    tab = name;
    query = '';
    restoreCollectionFilters();
    limit = 40;
    detailId = null;
    linkedId = null;
    incarnonDetail = null;
    codexDetailId = null;
    try { localStorage.setItem(viewKey, name); } catch {}
    if (name === 'Codex' && !data?.codex) refresh();
    if (name === 'Codex') pollCodexProfile().then(restoreOnlineCodex);
    if (name === 'Incarnon') refresh(true);
    if (name === 'Feuille de route') refresh().then(refreshRoadmapPrices);
    if (name === 'Objectifs') refreshObjectives();
    if (name === 'Collection' && family === setCategory && data?.incomplete_sets == null) refresh();
  }

  async function showCodexDetail(id, event) {
    if (busy) return;
    codexDetailTrigger = event.currentTarget;
    linkError = '';
    codexDetailId = id;
    enemyDrops = enemyQuery ? invoke('wiki_search', {
      query: enemyQuery, mode: 'place', exact: false, page: 0, reload: false, codexOrder: true,
    }) : null;
    await tick();
    codexDetailHeading?.focus();
    await refresh();
  }

  function closeCodexDetail() {
    codexDetailId = null;
  }

  function restoreCodexFocus() {
    if (codexDetailTrigger?.isConnected && !codexDetailTrigger.disabled) codexDetailTrigger.focus({ preventScroll: true });
    else codexHeading?.focus({ preventScroll: true });
    codexDetailTrigger = null;
  }

  function choosePlannerSort(value) {
    plannerSort = validPlannerSort(value);
    try { localStorage.setItem(plannerSortKey, plannerSort); } catch {}
  }

  function chooseRoadmapMode(mode) {
    if (busy) return;
    roadmapMode = validRoadmapMode(mode);
    roadmapSort = 'recommended';
    limit = 40;
    try { localStorage.setItem(roadmapModeKey, roadmapMode); } catch {}
    if (mode !== 'easy' && data?.source != null) refresh();
  }

  function expireRoadmapQuotes() {
    const now = performance.now();
    if (![...roadmapQuoteExpiry.values()].some(expiry => expiry <= now)) return;
    const next = new Map(platinumQuotes);
    const expiries = new Map(roadmapQuoteExpiry);
    for (const [id, expiry] of expiries) {
      if (expiry > now) continue;
      expiries.delete(id);
      roadmapQuoteObserved.delete(id);
      next.delete(id);
    }
    roadmapQuoteExpiry = expiries;
    platinumQuotes = next;
  }

  async function quotePlatinum(ids) {
    if (!ids.length || platinumBusy) return;
    platinumBusy = true;
    platinumWarning = '';
    try {
      let failed = 0;
      for (const id of ids.slice(0, 16)) {
        if (disposed) return;
        try {
          const history = await invoke('market_closed_average', { gameRef: id });
          if (history.game_ref !== id) throw new Error('Résultat du Marché incohérent.');
          if (disposed) return;
          mergeRoadmapPrices({ roadmap_prices: { [id]: {
            price: history.average, ttl_ms: history.valid_until_ms - Date.now(),
            observed_at: history.observed_at ?? Date.now(),
          } } }, performance.now());
        } catch (reason) {
          failed += 1;
          if (failed === 1) platinumWarning = String(reason);
          if (/429/.test(String(reason))) break;
          // A transient failure stays unknown, but skipping it briefly
          // allows the next explicit batch to reach other equipment.
          if (disposed) return;
          if (!platinumQuotes.has(id)) {
            mergeRoadmapPrices({ roadmap_prices: { [id]: { price: null, ttl_ms: 30_000, observed_at: 0 } } }, performance.now());
          }
        }
      }
    } catch (reason) {
      if (!disposed) platinumWarning = String(reason);
    } finally { platinumBusy = false; }
  }

  function chooseIncarnonFilter(value) {
    incarnonFilter = value;
    limit = 40;
    try { localStorage.setItem(incarnonFilterKey, value); } catch {}
  }

  async function showIncarnon(row, event) {
    if (busy) return;
    incarnonTrigger = event.currentTarget;
    incarnonDetail = row.id ?? row.name;
    detailId = collectionById.has(row.id) ? row.id : null;
    linkError = '';
    await tick();
    incarnonDetailHeading?.focus();
    if (detailId) await refresh(false, true, true);
  }

  async function showIncarnonVariant(id) {
    if (busy) return;
    detailId = id;
    linkError = '';
    await tick();
    incarnonDetailHeading?.focus();
    await refresh(false, true, true);
  }

  function closeIncarnon() {
    incarnonDetail = null;
    detailId = null;
  }

  function restoreIncarnonFocus() {
    if (incarnonTrigger?.isConnected) incarnonTrigger.focus({ preventScroll: true });
    incarnonTrigger = null;
  }

  function chooseFamily(value) {
    family = value;
    if (value === setCategory && ['subsumed', 'not-subsumed', 'shards'].includes(filter)) filter = 'all';
    limit = 40;
    linkedId = null;
    detailId = null;
    if (value === setCategory && data?.incomplete_sets == null) refresh();
    saveCollectionFilters();
  }

  function restoreCollectionFilters() {
    family = '';
    filter = 'all';
    if (tab !== 'Collection') return;
    try {
      const saved = JSON.parse(localStorage.getItem(collectionFiltersKey) ?? '{}');
      if (typeof saved?.family === 'string') family = saved.family;
      if (collectionStatuses.includes(saved?.filter)) filter = saved.filter;
      if (family === setCategory && ['subsumed', 'not-subsumed', 'shards'].includes(filter)) filter = 'all';
    } catch {}
  }

  function saveCollectionFilters() {
    if (tab !== 'Collection') return;
    try { localStorage.setItem(collectionFiltersKey, JSON.stringify({ family, filter })); } catch {}
  }

  function chooseBreakdown(value) {
    breakdown = value;
    try { localStorage.setItem(breakdownKey, value); } catch {}
  }

  function toggleBreakdown(event) {
    completionOpen = event.currentTarget.open;
    try { localStorage.setItem(breakdownExpandedKey, String(completionOpen)); } catch {}
    if (completionOpen && data?.source != null && !data.completion?.nodes && !data.completion_error) {
      refresh(false, false, acquisitionsLoaded, true);
    }
  }

  function applyCodexProfile(report) {
    if (report.snapshot) {
      onlineCodex = null;
      codexProfile = {
        name: report.filename, revision: report.revision, scans: new Map(report.snapshot.scans),
        fromCache: report.snapshot.source === 'wfhelper-cache', fetchedAt: report.snapshot.fetched_at,
      };
    }
    codexWarning = report.warning ?? '';
  }

  async function importCodex() {
    if (codexImportBusy) return;
    const generation = ++codexGeneration;
    codexImportBusy = true;
    codexImportError = '';
    try {
      const report = await invoke('choose_codex_profile');
      if (!report || disposed || generation !== codexGeneration) return;
      await invoke('forget_online_codex');
      if (disposed || generation !== codexGeneration) return;
      applyCodexProfile(report);
      family = '';
      limit = 40;
    } catch (reason) {
      if (!disposed && generation === codexGeneration) codexImportError = String(reason);
    } finally {
      codexImportBusy = false;
    }
  }

  function submitOnlineCodex(event) {
    event.preventDefault();
    onlineCodexNow = Date.now();
    if (onlineCodexWait) return;
    const form = event.currentTarget;
    const accountId = String(new FormData(form).get('profile-id') ?? '').trim().toLowerCase();
    form.reset();
    void fetchOnlineCodex(accountId);
  }

  async function fetchOnlineCodex(accountId = null, useBoundAccount = false) {
    onlineCodexNow = Date.now();
    if (onlineCodexBusy || onlineCodexWait || codexProfile || codexImportBusy) return;
    onlineCodexRetryAt = onlineCodexNow + 60_000;
    if (accountId !== null || useBoundAccount) onlineCodex = null;
    onlineCodexBusy = true;
    onlineCodexError = '';
    try {
      const report = await invoke('refresh_online_codex', { accountId, useBoundAccount });
      if (disposed || codexProfile) return;
      onlineCodex = { scans: new Map(report.scans), fetchedAt: report.fetched_at, cached: report.cached === true };
      onlineCodexError = report.warning ? `Dernier relevé conservé · ${report.warning}` : '';
      if ((accountId !== null || useBoundAccount) && tab === 'Codex') {
        family = '';
        limit = 40;
      }
    } catch (reason) {
      if (!disposed) onlineCodexError = String(reason);
    } finally { onlineCodexBusy = false; }
  }

  async function refreshCodex() {
    if (codexRefreshBlocked) return;
    await refresh();
    if (disposed || tab !== 'Codex') return;
    if (onlineCodex) await fetchOnlineCodex();
    else {
      await pollCodexProfile();
      await restoreOnlineCodex();
    }
  }

  async function clearOnlineCodex() {
    try {
      await invoke('forget_online_codex');
      onlineCodex = null;
      onlineCodexError = '';
    } catch (reason) {
      onlineCodexError = String(reason);
    }
  }

  async function linkCodexInventory() {
    if (!codexLinkRevision || onlineCodexLinkBusy) return;
    onlineCodexLinkBusy = true;
    onlineCodexError = '';
    try {
      await invoke('link_online_codex_to_inventory', { inventoryRevision: codexLinkRevision });
      if (!disposed) await restoreOnlineCodex();
    } catch (reason) {
      if (!disposed) onlineCodexError = String(reason);
    } finally {
      onlineCodexLinkBusy = false;
    }
  }

  async function changePreferredCodex(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const id = String(new FormData(form).get('preferred-profile-id') ?? '');
    if (await savePreferredCodex(id)) form.reset();
  }

  async function savePreferredCodex(accountId) {
    if (onlineCodexLinkBusy || onlineCodexBusy || codexImportBusy) return false;
    onlineCodexLinkBusy = true;
    onlineCodexError = '';
    const generation = ++codexGeneration;
    try {
      await invoke('set_preferred_codex_profile', { accountId });
      if (disposed || generation !== codexGeneration) return false;
      preferredCodexSaved = accountId !== null;
      onlineCodex = null;
      onlineCodexRetryAt = 0;
      return true;
    } catch (reason) {
      if (!disposed) onlineCodexError = String(reason);
      return false;
    } finally {
      onlineCodexLinkBusy = false;
      if (!disposed) await restoreOnlineCodex();
    }
  }

  async function restoreOnlineCodex() {
    if (disposed || codexImportBusy || onlineCodexBusy || onlineCodexLinkBusy) return;
    const generation = codexGeneration;
    try {
      const state = await invoke('current_online_codex');
      if (!state || disposed || generation !== codexGeneration || codexImportBusy || onlineCodexBusy || onlineCodexLinkBusy) return;
      preferredCodexSaved = state.preferred_profile_saved === true;
      if (codexProfile) return;
      boundCodexAvailable = state.bound_profile_available === true;
      codexLinkRevision = state.link_inventory_revision ?? null;
      if (state.report && !onlineCodex) {
        onlineCodex = { scans: new Map(state.report.scans), fetchedAt: state.report.fetched_at, cached: state.report.cached === true };
      } else if (!state.report) {
        onlineCodex = null;
      }
      if (state.retry_after_ms > 0) {
        onlineCodexNow = Date.now();
        onlineCodexRetryAt = onlineCodexNow + state.retry_after_ms;
      }
    } catch (reason) {
      if (!disposed && generation === codexGeneration) onlineCodexError = String(reason);
    }
  }


  async function pollCodexProfile() {
    if (codexPolling || codexImportBusy || disposed) return;
    const generation = codexGeneration;
    codexPolling = true;
    try {
      const report = await invoke('poll_codex_profile', { seen: codexProfile?.revision ?? null });
      if (!disposed && generation === codexGeneration) {
        if (report) applyCodexProfile(report);
        else { codexProfile = null; codexWarning = ''; }
      }
    } catch (reason) {
      if (!disposed && generation === codexGeneration) codexWarning = String(reason);
    } finally { codexPolling = false; }
  }

  async function clearCodexProfile() {
    if (codexImportBusy) return;
    const generation = ++codexGeneration;
    codexImportBusy = true;
    codexImportError = '';
    try {
      await invoke('stop_codex_profile');
      if (disposed || generation !== codexGeneration) return;
      codexProfile = null;
      codexWarning = '';
      family = '';
      limit = 40;
    } catch (reason) {
      if (!disposed && generation === codexGeneration) codexImportError = String(reason);
    } finally { codexImportBusy = false; }
  }

  async function openWiki(page, id) {
    linkError = '';
    try { await invoke('wiki_open_page', { page, itemId: id?.startsWith('/Lotus/') ? id : undefined }); }
    catch (reason) { linkError = String(reason); }
  }

  async function openMarket(gameRef) {
    linkError = '';
    try { await invoke('market_open_item', { gameRef }); }
    catch (reason) { if (!disposed && detailId === gameRef) linkError = String(reason); }
  }

  function showMaterialSources(item) {
    onSources({ id: item.id, name: item.originalName ?? item.name, mode: 'item' });
  }

  function togglePin(id) {
    const next = toggleMasteryPin(savedPins, id, collectionById.get(id)?.mastered === true);
    if (!next) { pinError = 'La liste peut contenir jusqu’à 200 objectifs.'; return; }
    if (savePins(next)) refreshObjectives();
  }

  let objectivesPending = false;
  function refreshObjectives() {
    if (tab !== 'Objectifs' || !pins.length || disposed) return;
    if (busy) objectivesPending = true;
    else void refresh(false, true);
  }

  function savePins(next) {
    try {
      localStorage.setItem(masteryPinKey, JSON.stringify(next));
      savedPins = next;
      pinError = '';
      return true;
    } catch {
      pinError = 'Impossible d’enregistrer les objectifs.';
      return false;
    }
  }

  function removeCompletedPins(report) {
    const finished = masteredPins(savedPins, report.collection ?? [], report.source != null && !report.warning);
    if (!finished.length) return false;
    const removed = new Set(finished.map(row => row.id));
    const next = { ids: pins.filter(id => !removed.has(id)), keep: savedPins.keep };
    if (!savePins(next)) return false;
    completedPins = [...completedPins.filter(row => !removed.has(row.id)), ...finished];
    return true;
  }

  function undoCompletedPins() {
    const next = restoreMasteryPins(savedPins, completedPins.map(row => row.id));
    if (!savePins(next)) return;
    completedPins = completedPins.filter(row => !next.ids.includes(row.id));
    if (completedPins.length) pinError = 'La liste est pleine. Retire un objectif pour restaurer les autres.';
    refreshObjectives();
  }

  function mergeRoadmapPrices(snapshot, requestTime) {
    const next = new Map(platinumQuotes);
    const expiries = new Map(roadmapQuoteExpiry);
    const now = performance.now();
    for (const [id, {price, ttl_ms, observed_at = 0}] of Object.entries(snapshot.roadmap_prices ?? {})) {
      const expiry = requestTime + ttl_ms;
      const previousStamp = (expiries.get(id) ?? 0) > now ? roadmapQuoteObserved.get(id) : undefined;
      if (expiry <= now || observed_at < (previousStamp ?? 0)) continue;
      if (observed_at === previousStamp && expiry <= expiries.get(id)) continue;
      next.set(id, price);
      expiries.set(id, expiry);
      roadmapQuoteObserved.set(id, observed_at);
    }
    roadmapQuoteExpiry = expiries;
    platinumQuotes = next;
    expireRoadmapQuotes();
  }

  async function refreshRoadmapPrices(loaded) {
    if (!loaded || disposed || tab !== 'Feuille de route' || data?.source == null || bulkPricesBusy) return;
    bulkPricesBusy = true;
    try {
      const revision = data.source_revision;
      const hideFounderAtRequest = hideFounder;
      const requestTime = performance.now();
      const snapshot = await invoke('mastery_snapshot', {
        cachedRoadmap: true, refreshRoadmapPrices: true,
        loadPlatinumRoutes: roadmapMode === 'platinum', hideFounder: hideFounderAtRequest,
      });
      if (disposed || tab !== 'Feuille de route') return;
      bulkPriceWarning = snapshot.roadmap_price_warning ?? '';
      if (data?.source_revision !== revision || snapshot.source_revision !== revision || hideFounder !== hideFounderAtRequest) return;
      if (snapshot.platinum_routes) roadmapPlatinumSnapshot = { revision, rows: snapshot.platinum_routes };
      mergeRoadmapPrices(snapshot, requestTime);
    } catch (problem) {
      if (!disposed && tab === 'Feuille de route') bulkPriceWarning = String(problem);
    } finally {
      bulkPricesBusy = false;
    }
  }

  async function refresh(loadCircuit = false, loadRecipes = false, loadAcquisitions = acquisitionsLoaded, loadCompletion = false, fetchRelicRoutes = false) {
    if (busy) return;
    busy = true;
    try {
      const objectiveIds = [...pins];
      const previousCompletionError = data?.completion_error;
      const cachedRoadmap = tab === 'Feuille de route';
      const loadRelicRoutes = cachedRoadmap && roadmapMode === 'relics' && fetchRelicRoutes;
      const loadPlatinumRoutes = cachedRoadmap && roadmapMode === 'platinum';
      const requestTime = performance.now();
      const readAcquisitions = loadAcquisitions && (!cachedRoadmap || loadRecipes);
      const snapshot = await invoke('mastery_snapshot', { loadCircuit, loadRecipes, objectiveIds, loadGoalRequirements: tab === 'Objectifs', loadAcquisitions: readAcquisitions, detailId, hideFounder, loadCodex: tab === 'Codex', codexDetailId, loadCompletion,
        loadSets: tab === 'Collection' && family === setCategory, loadRelicRoutes, loadPlatinumRoutes, cachedRoadmap });
      [names, english] = await Promise.all([itemNames(invoke), itemNames(invoke, 'en')]);
      snapshot.collection = localizeEquipment(snapshot.collection, names, 'components');
      snapshot.incomplete_sets = localizeEquipment(snapshot.incomplete_sets, names);
      snapshot.roadmap = localizeRows(snapshot.roadmap, names);
      snapshot.acquisitions = localizeRows(snapshot.acquisitions, names);
      for (const recipe of snapshot.equipment_detail?.recipes ?? []) {
        recipe.materials = localizeRows(recipe.materials, names);
        recipe.blueprint_name = names?.[recipe.blueprint] ?? recipe.blueprint_name;
      }
      const plan = snapshot.objective_materials;
      if (plan) {
        plan.requirements = localizeRows(plan.requirements, names);
        for (const goal of plan.goals) {
          goal.parts = localizeRows(goal.parts, names);
          goal.requirements = localizeRows(goal.requirements, names);
        }
      }
      if (disposed) return false;
      data = !loadCompletion && previousCompletionError && !snapshot.completion?.nodes
        ? { ...snapshot, completion_error: previousCompletionError } : snapshot;
      if (roadmapRelicSnapshot?.revision !== data.source_revision) roadmapRelicSnapshot = null;
      if (roadmapPlatinumSnapshot?.revision !== data.source_revision) roadmapPlatinumSnapshot = null;
      if (data.relic_routes) roadmapRelicSnapshot = { revision: data.source_revision, route: data.relic_routes };
      if (data.platinum_routes) roadmapPlatinumSnapshot = { revision: data.source_revision, rows: data.platinum_routes };
      if (cachedRoadmap) {
        bulkPriceWarning = data.roadmap_price_warning ?? '';
        mergeRoadmapPrices(data, requestTime);
      }
      const autoRemoved = removeCompletedPins(data);
      if (loadCircuit) {
        incarnonRotation = {
          circuit: data.circuit, warning: data.catalog_warning,
          weeks: new Map(data.incarnons.filter(row => row.weeks != null).map(row => [row.id ?? row.name, row.weeks])),
        };
      }
      acquisitionsLoaded = data.acquisitions !== null;
      materialsFor = JSON.stringify(autoRemoved ? pins : objectiveIds);
      error = data.warning ?? '';
      return true;
    } catch (problem) {
      error = String(problem);
      return false;
    } finally {
      busy = false;
      if (objectivesPending) {
        objectivesPending = false;
        refreshObjectives();
      }
    }
  }

  async function changeFounderPreference(event) {
    const previous = hideFounder;
    hideFounder = event.currentTarget.checked;
    limit = 40;
    roadmapRelicSnapshot = null;
    roadmapPlatinumSnapshot = null;
    if (!await refresh(false, false, acquisitionsLoaded, completionOpen)) {
      hideFounder = previous;
      return;
    }
    try { localStorage.setItem(founderPreferenceKey, String(hideFounder)); } catch {}
  }

  let loadedCatalog = untrack(() => catalogRevision);
  $effect(() => {
    if (loadedCatalog === catalogRevision || busy) return;
    loadedCatalog = catalogRevision;
    untrack(() => refresh(tab === 'Incarnon', !!detailId || tab === 'Objectifs' || tab === 'Feuille de route',
      acquisitionsLoaded, completionOpen && tab === 'Collection', !!roadmapRelicSnapshot));
  });

  onMount(() => {
    try {
      savedPins = decodeMasteryPins(localStorage.getItem(masteryPinKey));
    } catch {}
    try {
      const lastView = localStorage.getItem(viewKey);
      if (!initialItem && views.includes(lastView)) tab = lastView;
      incarnonFilter = validIncarnonFilter(localStorage.getItem(incarnonFilterKey));
      if (localStorage.getItem(breakdownKey) === 'rings') breakdown = 'rings';
      completionOpen = localStorage.getItem(breakdownExpandedKey) === 'true';
      archonOpen = localStorage.getItem(archonExpandedKey) === 'true';
      plannerSort = validPlannerSort(localStorage.getItem(plannerSortKey));
      roadmapMode = validRoadmapMode(localStorage.getItem(roadmapModeKey));
      hideFounder = localStorage.getItem(founderPreferenceKey) === 'true';
    } catch {}
    if (!initialItem && views.includes(initialTab)) tab = initialTab;
    if (!initialItem) restoreCollectionFilters();
    if (initialItem) {
      linkedId = initialItem.id;
      detailId = initialItem.id;
      refresh(false, true, true);
    } else {
      const loaded = refresh(tab === 'Incarnon', tab === 'Objectifs' && pins.length > 0,
        false, tab === 'Collection' && completionOpen);
      if (tab === 'Feuille de route') loaded.then(refreshRoadmapPrices);
    }
    if (tab === 'Codex') pollCodexProfile().then(restoreOnlineCodex);
    const inventoryWatch = watchMasteryInventory({
      snapshot: () => data,
      busy: () => busy || document.hidden,
      probe: () => invoke('inventory_source'),
      refresh: () => refresh(),
    });
    const inventoryTimer = setInterval(() => { inventoryWatch.poll(); expireRoadmapQuotes(); }, 5000);
    document.addEventListener('visibilitychange', inventoryWatch.poll);
    const timer = setInterval(() => { if (tab === 'Incarnon') refresh(true); }, 5 * 60_000);
    const codexTimer = setInterval(() => {
      if (tab === 'Codex') pollCodexProfile().then(restoreOnlineCodex);
    }, 4000);
    const codexClock = setInterval(() => {
      if (tab === 'Codex' && onlineCodexRetryAt > onlineCodexNow) onlineCodexNow = Date.now();
    }, 1000);
    return () => {
      disposed = true;
      inventoryWatch.stop();
      clearInterval(inventoryTimer);
      document.removeEventListener('visibilitychange', inventoryWatch.poll);
      clearInterval(timer);
      clearInterval(codexTimer);
      clearInterval(codexClock);
    };
  });
</script>

{#snippet rankRequirement(required)}
  {@const requirement = roadmapRankRequirement(required, earnedRank)}
  {#if requirement}
    <p class:rank-locked={requirement.locked}>Rang de maîtrise {requirement.rank} requis{requirement.locked ? ' · Rang actuel ' + earnedRank : ''}</p>
  {/if}
{/snippet}

{#snippet dojoResearch(price)}
  {#if price !== undefined}
    <p>Schéma au Dojo · {price == null ? 'Prix de duplication inconnu' : count.format(price) + ' crédits pour la duplication'} · Recherche selon le clan</p>
  {/if}
{/snippet}

{#snippet collectionPrice(id)}
  {@const price = validCollectionPrice(platinumQuotes.get(id))}
  <span class="mastery-upgrade">
    {price != null ? platinumNumber.format(price) + ' platines' : platinumQuotes.has(id) ? 'Sans cotation' : 'À coter'}
  </span>
{/snippet}

{#snippet itemArt(item)}
  <RelicImage image={item.image} fallback={item.fallback_image} size={96} />
  <svg class="art-placeholder" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.25" aria-hidden="true">
    <rect x="3" y="3" width="18" height="18" rx="2" /><circle cx="8.5" cy="8.5" r="1.5" /><path d="m21 15-5-5L5 21" />
  </svg>
{/snippet}

{#snippet shardCounts(row)}
  {@const available = BigInt(row.unsocketed)}
  {count.format(row.installed)} {row.installed === 1 ? 'installé' : 'installés'}
  · {count.format(available)} {available === 1n ? 'disponible' : 'disponibles'}
{/snippet}

{#snippet shardPip(shard)}
  {@const stock = shardStock.get(shardKey(shard.kind, shard.tauforged))}
  <span class="shard-pip" data-kind={shard.kind ?? 'unknown'} data-archon-pip={shard.kind ?? 'unknown'}
    data-archon-tau={shard.tauforged ? 'true' : null} title={shardLabel(shard.kind, shard.tauforged)}>
    <RelicImage image={stock?.image} fallback={stock?.fallback_image} size={16} />
  </span>
{/snippet}

{#snippet masteryOverview()}
  {#if collectionSummary}
    {@const total = collectionSummary.overall}
    {@const rate = total.total ? total.mastered / total.total : 0}
    <section class="mastery-overview" aria-label="Bilan de la collection" data-mastery-summary>
      <div class="mastery-ring">
        {#if total.total}
          <progress class="visually-hidden" aria-label="Équipements maîtrisés"
            value={total.mastered} max={total.total}></progress>
        {/if}
        <svg viewBox="0 0 120 120" aria-hidden="true">
          <circle cx="60" cy="60" r={ringRadius} fill="none" stroke="var(--mastery-track)" stroke-width="8" />
          <circle cx="60" cy="60" r={ringRadius} fill="none" stroke="var(--mastery-blue)" stroke-width="8"
            stroke-dasharray={ringLength} stroke-dashoffset={ringLength * (1 - rate)} stroke-linecap="round"
            transform="rotate(-90 60 60)" />
          <text class="ring-value" x="60" y="55" text-anchor="middle">{(100 * rate).toFixed(1)}%</text>
          <text class="ring-caption" x="60" y="72" text-anchor="middle">Maîtrisés</text>
        </svg>
      </div>
      <div class="mastery-panel summary-panel">
        <div class="mastery-metrics" data-summary-strip="mastery">
          <div class="metric-mastered" data-summary-item="mastered"><span class="metric-value">{count.format(total.mastered)}</span><span class="metric-label">Maîtrisés</span></div>
          <div class="metric-progress" data-summary-item="progress"><span class="metric-value">{count.format(total.progress)}</span><span class="metric-label">En cours</span></div>
          <div class="metric-missing" data-summary-item="missing"><span class="metric-value">{count.format(total.untracked)}</span><span class="metric-label">{data?.mastery_history_available ? 'Manquants' : 'Sans progression connue'}</span></div>
          <div data-summary-item="total"><span class="metric-value">{count.format(total.total)}</span><span class="metric-label">Total</span></div>
          {#if earnedRank != null}
            <div class="metric-rank" data-summary-item="mr"><span class="metric-value">MR {earnedRank}</span>
              <span class="metric-label">{neededXp === 0 ? `Test MR ${earnedRank + 1} disponible` : neededXp != null ? `MR ${earnedRank + 1} dans ${count.format(neededXp)} XP` : 'Progression indisponible'}</span>
              {#if readyProjection?.projected != null}<span class="metric-subtext">Projection avec les équipements prêts · MR {readyProjection.projected}</span>{/if}
            </div>
          {/if}
        </div>
      </div>
    </section>
  {/if}
{/snippet}

<div class="mastery-view" class:mastery-collection-scroll={tab === 'Collection' && windowedCards} bind:this={viewRoot}>
<header class="mastery-header">
  <h1>Maîtrise</h1>
  {#if tab !== 'Codex'}
  <button title={data?.source ? `Inventaire du ${date.format(data.source * 1000)}` : 'Inventaire indisponible'} onclick={() => {
    refresh(tab === 'Incarnon', (tab === 'Objectifs' && pins.length > 0) || (tab === 'Feuille de route' && roadmapMode !== 'easy'),
      acquisitionsLoaded, completionOpen && tab === 'Collection').then(refreshRoadmapPrices);
  }} disabled={busy}>Actualiser</button>
  {/if}
</header>
<div class="mastery-tabs" role="group" aria-label="Vues de maîtrise">
  {#each views as name}
    <button aria-pressed={tab === name} disabled={busy} onclick={() => chooseTab(name)}>{name}</button>
  {/each}
</div>
{#if error}<p class="notice" role="status">{error}</p>{/if}
{#if pinError}<p class="notice" role="alert">{pinError}</p>{/if}
<div class="mastery-completed" class:inventory-detail={completedPins.length > 0}>
  <p role="status">{#if completedPins.length}{completedPins.length === 1
      ? `${completedPins[0].name} est maîtrisé et a été retiré des objectifs.`
      : `${count.format(completedPins.length)} équipements maîtrisés ont été retirés des objectifs.`}{/if}</p>
  {#if completedPins.length}
    <div>
      <button type="button" onclick={undoCompletedPins}>Restaurer {completedPins.length === 1 ? 'l’objectif' : 'les objectifs'}</button>
      <button type="button" onclick={() => { completedPins = []; }}>Fermer le message</button>
    </div>
  {/if}
</div>
{#if busy}<p role="status">Actualisation de la maîtrise…</p>{/if}
{#snippet collectionTags(row)}
  {#if foundryStateById.has(row.id)}<span class="mastery-upgrade">{foundryCollectionLabels[foundryStateById.get(row.id)]}</span>{/if}
  {#if row.subsumed}<span class="mastery-upgrade">Absorbé par le Helminth</span>{/if}
  {#if showVaulted && row.vaulted}<span class="mastery-upgrade">En voûte</span>{/if}
  {#if sort === 'parts' && row.parts_owned != null}<span class="mastery-upgrade">{count.format(row.parts_owned)} {Number(row.parts_owned) === 1 ? 'type de pièce fabriqué ou détenu' : 'types de pièces fabriqués ou détenus'}</span>{/if}
  {#if sort === 'xp' && row.remaining_xp != null}<span class="mastery-upgrade">{count.format(row.remaining_xp)} XP restants</span>{/if}
  {#if sort === 'platinum'}{@render collectionPrice(row.id)}{/if}
  {#if data?.archon_shards?.copies[row.id]?.length}<span class="mastery-upgrade">Éclats installés</span>{/if}
{/snippet}

{#snippet masterySearch()}
  <div class="collection-search">
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="7" /><path d="m16.65 16.65 4.35 4.35" /></svg>
    <input type="search" aria-label="Recherche" placeholder="Rechercher…" bind:this={searchInput} bind:value={query}
      oninput={() => { limit = 40; acquisitionLimit = 20; linkedId = null; }} />
    {#if query}<button type="button" aria-label="Effacer la recherche" onclick={clearSearch}>×</button>{/if}
  </div>
{/snippet}

{#snippet collectionFilters()}
<div class="collection-filter-row">
    {@render masterySearch()}
    <label class="advanced-filter" for="mastery-status">État<select id="mastery-status" bind:value={filter} onchange={event => {
      filter = event.currentTarget.value;
      limit = 40;
      saveCollectionFilters();
    }}>
      <option value="all">Tous</option>
        <option value="missing">Manquants</option><option value="mastered">Maîtrisés</option><option value="progress">En cours</option><option value="owned">Possédés à terminer</option><option value="history">Historique sans exemplaire</option><option value="untracked">Sans progression connue</option>
        {#if family !== setCategory}
          <option value="subsumed">Absorbés par le Helminth</option><option value="not-subsumed">À absorber par le Helminth</option>
          <option value="shards">Avec éclats d’Archonte</option>
        {/if}
    </select></label>
    <div class="advanced-filter"><label for="mastery-category">Catégorie</label>
    <select id="mastery-category" value={family} disabled={busy} onchange={(event) => chooseFamily(event.currentTarget.value)}><option value="">Toutes</option>
      <option value={setCategory}>Ensembles incomplets</option>
      {#each categories as group (group)}<option value={group}>{group}</option>{/each}
    </select></div>
    <label>Prime<select bind:value={primeFilter} onchange={() => { limit = 40; }}>
      <option value="all">Toutes</option><option value="prime">Prime</option><option value="regular">Non-Prime</option>
    </select></label>
    <label>Voûte<select bind:value={vaultFilter} onchange={() => { limit = 40; }}>
      <option value="all">Tous les états</option><option value="vaulted">En voûte</option><option value="unvaulted">Hors voûte</option>
    </select></label>
    <div class="collection-sort"><label>Tri<select bind:value={sort} onchange={() => { limit = 40; sortReversed = false; }}>
      <option value="name">Nom</option><option value="rank">Rang crédité</option>
      <option value="owned">Équipements possédés</option><option value="parts">Pièces détenues</option><option value="xp">XP restants</option>
      <option value="platinum">Platine</option>
    </select></label>
        <button type="button" title={(sort === 'name') !== sortReversed ? 'Tri croissant' : 'Tri décroissant'} aria-label="Inverser le sens du tri"
      onclick={() => { sortReversed = !sortReversed; limit = 40; }}>
      <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
        <path d={(sort === 'name') !== sortReversed ? 'M4 13V3m-2 2 2-2 2 2M8 5h4M8 8h5M8 11h6' : 'M4 3v10m-2-2 2 2 2-2M8 5h6M8 8h5M8 11h4'} />
      </svg>
    </button></div>
    <label class:advanced-filter={!data?.foundry_states_available}>Fonderie<select value={effectiveFoundryFilter} disabled={busy || !data?.foundry_states_available} onchange={event => {
      foundryFilter = event.currentTarget.value;
      limit = 40;
    }}>
      <option value="all">Tous les états</option>
      {#each Object.entries(foundryCollectionLabels) as [key, label] (key)}<option value={key}>{label}</option>{/each}
      <option value="not-ready">Ni à récupérer ni fabricables</option>
    </select></label>
    {#if !data?.foundry_states_available && data?.source != null && !data?.warning}
      <button class="advanced-filter" type="button" disabled={busy} onclick={() => refresh(false, true)}>Charger les états de fabrication</button>
    {/if}
    <label class="pin-filter advanced-filter"><input type="checkbox" bind:checked={pinnedOnly} /> Épinglés</label>
    <label class="pin-filter advanced-filter"><input type="checkbox" checked={hideFounder} disabled={busy} onchange={changeFounderPreference} /> Masquer les équipements Fondateurs</label>
    <button type="button" onclick={resetCollectionFilters}>Réinitialiser</button>
    <button type="button" aria-label="Personnaliser les filtres" aria-expanded={filtersExpanded} onclick={() => { filtersExpanded = !filtersExpanded; }}>
      <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" aria-hidden="true">
        <path d="M2 4.5h9M13 4.5h1M2 11.5h3M7 11.5h7" /><circle cx="12" cy="4.5" r="1.6" /><circle cx="6" cy="11.5" r="1.6" />
      </svg>
    </button>
</div>
{/snippet}
{#if tab === 'Feuille de route' || tab === 'Objectifs'}{@render masteryOverview()}{/if}

{#if tab === 'Collection'}
  {@render masteryOverview()}
  {#if sort === 'platinum'}
    <div class="roadmap-heading">
      <p>Moyenne pondérée des ventes closes sur 48 h pour l’équipement ou l’ensemble complet, du prix le plus élevé au plus bas.</p>
      <div>
        <button type="button" disabled={platinumBusy || !nextCollectionQuotes.length} onclick={() => quotePlatinum(nextCollectionQuotes)}>Coter les suivants</button>
        <button type="button" disabled={platinumBusy || !visibleCollectionQuotes.length} onclick={() => quotePlatinum(visibleCollectionQuotes)}>Vérifier les premiers prix</button>
      </div>
    </div>
    {#if platinumWarning}<p class="notice" role="status">{platinumWarning}</p>{/if}
  {/if}
  {#if data?.catalog_warning && !data?.foundry_states_available}
    <p class="notice" role="status">{data.catalog_warning}</p>
  {/if}
  {#if collectionSummary}
    <div class="breakdown-region">
      <div class="breakdown-options" role="group" aria-label="Présentation de la progression">
        <button type="button" aria-pressed={breakdown === 'bars'} data-breakdown-style="bars" onclick={() => chooseBreakdown('bars')}>Barres</button>
        <button type="button" aria-pressed={breakdown === 'rings'} data-breakdown-style="rings" onclick={() => chooseBreakdown('rings')}>Anneaux</button>
      </div>
      <details class="mastery-breakdown" open={completionOpen} ontoggle={toggleBreakdown}>
        <summary class="mastery-section-title">Progression par catégorie</summary>
        <div class="mastery-panel breakdown-panel" class:category-bars={breakdown === 'bars'}>
          {#each categories as group (group)}
            {@const counts = collectionSummary.groups.get(group)}
            {#if counts?.total}
              <MasteryBreakdownRow label={group} done={counts.mastered} total={counts.total} inProgress={counts.progress} display={breakdown} />
            {/if}
          {/each}
        </div>
        <div class="breakdown-pairs">
          {#each completionGroups as group, index (group.title)}
            {#if group.rows.some(([, key]) => data?.completion?.[key] != null)}
              <div class="mastery-panel breakdown-panel" class:category-bars={breakdown === 'bars'} class:intrinsics={index === 1}>
                <strong class="breakdown-title">{group.title}</strong>
                {#each group.rows as [label, key] (key)}
                  {@const progress = data?.completion?.[key]}
                  <MasteryBreakdownRow {label} done={progress?.done} total={progress?.total} display={breakdown} tone={index === 0 ? 'info' : 'accent'} />
                {/each}
              </div>
            {/if}
          {/each}
        </div>
        {#if !data?.completion?.nodes && (!busy || data?.completion_error)}
          <button type="button" disabled={busy} onclick={() => refresh(false, false, acquisitionsLoaded, true)}>Charger la carte céleste</button>
        {/if}
        {#if data?.completion_error}<p class="notice" role="status">Carte céleste · {data.completion_error}</p>{/if}
      </details>
    </div>
  {/if}
  {#if data?.archon_shards && (data.archon_shards.installed || data.archon_shards.stock.length)}
    {@const shards = data.archon_shards}
    <details class="mastery-archon" bind:open={archonOpen}
      ontoggle={event => {
        try { localStorage.setItem(archonExpandedKey, String(event.currentTarget.open)); } catch {}
      }}>
      <summary class="mastery-section-title">Éclats d’Archonte</summary>
      <section class="mastery-panel shard-panel" aria-label="Stock d’éclats d’Archonte" data-archon-summary>
        <div class="shard-overview" title={shards.suits_with_shards === 1 ? '1 exemplaire équipé' : count.format(shards.suits_with_shards) + ' exemplaires équipés'}>
          <strong>Éclats d’Archonte</strong>
          <span>{@render shardCounts(shards)}</span>
          {#if shards.unknown_installed}<span>{count.format(shards.unknown_installed)} de couleur inconnue</span>{/if}
        </div>
        {#each shards.stock as row (shardKey(row.kind, row.tauforged))}
          <div class="shard-stock" data-archon-stock={shardKey(row.kind, row.tauforged)}>
            {@render shardPip(row)}
            <span>{shardLabel(row.kind, row.tauforged)}</span>
            <strong>{count.format(BigInt(row.total))}</strong>
            <div class="shard-holders">
              <span>{@render shardCounts(row)}</span>
              {#each row.holders as holder (shardKey(holder.item_type, holder.copy))}
                {#if collectionById.has(holder.item_type)}
                  <button type="button" aria-haspopup="dialog" title={'Exemplaire ' + holder.copy} aria-disabled={busy} data-archon-holder={holder.item_type}
                    onclick={(event) => showEquipment(holder.item_type, event)}>
                    {holder.name}{holder.count > 1 ? ' ×' + holder.count : ''}
                  </button>
                {:else}
                  <span>{holder.name}{holder.count > 1 ? ' ×' + holder.count : ''}</span>
                {/if}
              {/each}
            </div>
          </div>
        {/each}
      </section>
    </details>
  {/if}
  <div class="collection-controls" class:filters-expanded={filtersExpanded}>
      {@render collectionFilters()}
    <div class="mastery-tabs" role="group" aria-label="Catégories de la collection">
      {#each categoryTabs as group (group)}
        <button type="button" aria-pressed={family === group} disabled={busy} onclick={() => chooseFamily(group)}>
          {group === setCategory ? 'Ensembles incomplets' : group || 'Tout'}
        </button>
      {/each}
    </div>
    {#if family !== setCategory}
      <div class="mastery-tabs" role="group" aria-label="États courants">
        {#each [['all', 'Tous'], ['missing', 'Manquants'], ['progress', 'En cours'], ['mastered', 'Maîtrisés']] as [value, label] (value)}
          <button type="button" aria-pressed={filter === value} onclick={() => chooseStatus(value)}>{label}</button>
        {/each}
      </div>
      {#if filtersExpanded}
        <SegmentedControl label="Affichage de la collection" value={collectionLayout}
          options={ [['cards', 'Cartes'], ['table', 'Tableau']] }
          onChange={(value) => { collectionLayout = value; }} />
      {/if}
    {/if}
  </div>
  {#if linkedId}<p>{initialItem.name} · Depuis le Wiki <button type="button" onclick={() => { linkedId = null; }}>Afficher toute la collection</button></p>{/if}
  {#if initialItem && detailId === initialItem.id && data && !selectedEquipment}
    <p class="notice" role="status">{data.source ? `${initialItem.name} ne figure pas dans la collection chargée.` : 'Inventaire de maîtrise indisponible.'}</p>
  {/if}
  {#if filter === 'missing' && !data?.mastery_history_available && !busy}
    <p class="notice" role="status">Un historique de maîtrise valide est nécessaire pour identifier les équipements manquants.</p>
  {/if}
  {#if family === setCategory}
    {#if data?.source}
      {#if !busy && data.incomplete_sets && !incompleteSets.length}<p class="collection-empty">Aucun ensemble en cours.</p>{/if}
      <ul class="collection-cards mastery-sets" data-mastery-grid data-item-count={incompleteSets.length}
        role="list" aria-label="Ensembles incomplets" use:collectionGrid.attach={viewRoot}>
        {@render gridSpacer($collectionGrid.topSpacer)}
        {#each visibleCards as set, index (set.id)}
          {@const missing = set.parts_total - set.parts_owned}
          <li class="collection-card" data-masterable-id={set.id} tabindex="-1" onfocus={focusCollectionCard}
            aria-posinset={$collectionGrid.start + index + 1} aria-setsize={incompleteSets.length}>
            <div class="collection-art">
              {@render itemArt(set)}
              {#if showVaulted && set.vaulted}<span class="vault-badge" title="En voûte">V</span>{/if}
              <span class="set-tally">{set.parts_owned}/{set.parts_total}</span>
            </div>
            <div class="collection-card-body">
              <button type="button" class="equipment-link card-trigger" aria-disabled={busy} aria-haspopup="dialog"
                onclick={(event) => showEquipment(set.id, event)}>{set.name}</button>
              <span class="collection-type">{missing === 1 ? '1 pièce manquante' : count.format(missing) + ' pièces manquantes'}</span>
              {#if sort === 'platinum'}{@render collectionPrice(set.id)}{/if}
            </div>
          </li>
        {/each}
        {@render gridSpacer($collectionGrid.bottomSpacer)}
      </ul>
    {:else if !busy}<p>Connecte un inventaire pour calculer les ensembles incomplets.</p>{/if}
  {:else}
  {#if collectionLayout === 'cards'}
    <ul class="collection-cards" data-mastery-grid data-item-count={collection.length}
      role="list" aria-label="Collection de maîtrise" use:collectionGrid.attach={viewRoot}>
      {@render gridSpacer($collectionGrid.topSpacer)}
      {#each visibleCards as row, index (row.id)}
        {@const state = row.mastered ? 'Maîtrisé' : row.gilding ? 'À dorer' : row.owned ? 'Possédé' : row.owned === false ? 'Historique' : data?.mastery_history_available ? 'Manquant' : 'Non suivi'}
        {@const stateId = 'mastery-card-state-' + index}
        {@const known = row.mastered || row.owned != null || row.credited > 0}
        {@const ratio = row.maximum > 0 ? Math.max(0, Math.min(100, 100 * row.credited / row.maximum)) : 0}
        {@const pinned = pins.includes(row.id)}
        {@const foundry = foundryStateById.get(row.id)}
        {@const price = validCollectionPrice(platinumQuotes.get(row.id))}
        <li class="collection-card" class:mastered={row.mastered} class:progressing={known && !row.mastered}
          class:missing={state === 'Manquant'} data-masterable-id={row.id} tabindex="-1" onfocus={focusCollectionCard}
          aria-posinset={$collectionGrid.start + index + 1} aria-setsize={collection.length}>
          <div class="collection-art">
            {@render itemArt(row)}
            {#if showVaulted && row.vaulted}<span class="vault-badge" title="En voûte">V</span>{/if}
            <button type="button" class="card-pin" aria-label={pinned ? 'Désépingler ' + row.name : 'Épingler ' + row.name}
              title={pinned ? 'Désépingler' : 'Épingler'} aria-pressed={pinned} onclick={() => togglePin(row.id)}>
              <svg viewBox="0 0 16 16" fill={pinned ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.4" aria-hidden="true">
                <path d="M9.5 1.5l5 5-2 .5-3 3 .5 2.5-5-5-2.5 4 4-2.5-5-5 2.5.5 3-3 .5-2z" />
              </svg>
            </button>
            {#if data?.archon_shards?.copies[row.id]?.length}
              <div class="card-shards">
                {#each data.archon_shards.copies[row.id] as copy}
                  {@const filled = copy.slots.filter(Boolean)}
                  <span class="card-shard-copy" data-archon-pips title={filled.length === 1 ? '1 éclat d’Archonte' : filled.length + ' éclats d’Archonte'}>
                    {#each filled as shard}{@render shardPip(shard)}{/each}
                  </span>
                {/each}
              </div>
            {/if}
            <span class="collection-state" title={state}><span id={stateId} class="visually-hidden">{state}</span></span>
          </div>
          <div class="collection-card-body">
            <button type="button" class="equipment-link card-trigger" aria-disabled={busy} aria-haspopup="dialog"
              aria-describedby={stateId} onclick={(event) => showEquipment(row.id, event)}>{row.name}</button>
            <span class="collection-type">{row.category}{#if row.mastery_required > 0} · MR {row.mastery_required}{/if}</span>
            {#if foundry || row.subsumed || row.remaining_xp > 0 || price != null}
              <div class="collection-badges">
                {#if row.remaining_xp > 0}<span class="mastery-badge">+{count.format(row.remaining_xp)} XP</span>{/if}
                {#if price != null}<span class="mastery-badge info">{platinumNumber.format(price)}p</span>{/if}
                {#if foundry === 'building'}<span class="mastery-badge building">En fabrication</span>{/if}
                {#if foundry === 'claimable'}<span class="mastery-badge ready">Prêt</span>{/if}
                {#if row.subsumed}<span class="mastery-badge info">Absorbé</span>{/if}
              </div>
            {/if}
            {#if row.credited != null && row.maximum > 0}
              <svg class="collection-rank" viewBox="0 0 100 4" preserveAspectRatio="none" aria-hidden="true">
                <rect x="0" y="0" width={ratio} height="4" rx="2" />
              </svg>
              <span class="collection-rank-text">Rang {row.credited}/{row.maximum} ({ratio.toFixed(0)}%)</span>
            {:else if row.current != null}
              <span class="collection-rank-text">Rang actuel {row.current}</span>
            {:else if !known}
              <span class="collection-rank-text">{state === 'Manquant' ? 'Non possédé' : 'Progression inconnue'}</span>
            {/if}
            {#if sort === 'parts' && row.parts_owned != null}<span class="collection-rank-text">{count.format(row.parts_owned)} {Number(row.parts_owned) === 1 ? 'type de pièce réuni' : 'types de pièces réunis'}</span>{/if}
            {#if row.components?.length}
              <div class="component-dots">
                {#each row.components as part (part.id)}
                  <button type="button" class="component-dot" data-part-state={part.state} data-component-id={part.id}
                    title={`${part.name} · ${componentStateLabels[part.state]}`} aria-label={`Ouvrir la fiche de ${part.name}`}
                    aria-haspopup="dialog" onclick={(event) => showComponent(part, row, event)}></button>
                {/each}
              </div>
            {/if}
          </div>
        </li>
      {/each}
      {@render gridSpacer($collectionGrid.bottomSpacer)}
    </ul>
  {:else}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
  <div class="inventory-table mastery-table" role="region" aria-label="Collection de maîtrise" tabindex="0">
    <table aria-label="Collection de maîtrise">
      <thead><tr><th scope="col">Équipement</th><th scope="col">Catégorie</th><th scope="col">État</th><th scope="col">Rang actuel</th><th scope="col">Rang crédité</th><th scope="col">XP de maîtrise</th></tr></thead>
      <tbody>
        {#each collection.slice(0, limit) as row (row.id)}
          <tr><th scope="row"><button class="pin" aria-label={'Épingler ' + row.name} aria-pressed={pins.includes(row.id)} onclick={() => togglePin(row.id)}>{pins.includes(row.id) ? '★' : '☆'}</button>
            <button type="button" class="equipment-link" aria-pressed={detailId === row.id} aria-disabled={busy}
              onclick={(event) => showEquipment(row.id, event)}>{row.name}</button></th>
            <td>{row.category}</td><td>{row.mastered ? 'Maîtrisé' : row.gilding ? 'À dorer' : row.owned ? 'Possédé' : row.owned === false ? 'Historique' : data?.mastery_history_available ? 'Manquant' : 'Non suivi'}
              {@render collectionTags(row)}
            </td>
            <td>{row.current ?? '—'}</td><td>{row.credited ?? '—'} / {row.maximum ?? '—'}</td>
            <td>{row.xp === null ? '—' : count.format(row.xp)}</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  {/if}
  {#if data && !collection.length && !(filter === 'missing' && !data.mastery_history_available)}<p class="collection-empty">Aucun équipement pour ces filtres.</p>{/if}
  {#if collectionLayout === 'table' && limit < collection.length}<button class="more" onclick={() => { limit += 40; }}>Afficher 40 de plus</button>{/if}
  {/if}
{:else if tab === 'Feuille de route'}
  <details class="roadmap-account">
    <summary class="mastery-section-title">Progression du compte</summary>
  <section class="inventory-detail" aria-label="Progression du compte">
    <div><h2>{data?.account?.rank != null ? 'Rang de maîtrise ' + data.account.rank : 'Rang de maîtrise inconnu'}</h2>
      {#if data?.account?.xp_into_rank != null && data.account.xp_required != null}
        <p>{count.format(data.account.xp_into_rank)} / {count.format(data.account.xp_required)} XP vers le prochain rang</p>
      {:else if data?.account?.observed_xp != null}
        <p>Au moins {count.format(data.account.observed_xp)} XP de maîtrise selon les données disponibles.</p>
      {:else}<p>Progression vers le prochain rang absente de l’instantané.</p>{/if}
      {#if data?.account?.test_ready}<p>Test de rang disponible.</p>{/if}
      {#if trustedAccount && data?.account?.total_xp == null && !data?.completion?.nodes}
        <button type="button" disabled={busy} onclick={() => refresh(false, false, acquisitionsLoaded, true)}>Inclure la carte céleste</button>
        {#if data?.completion_error}<p class="notice" role="status">{data.completion_error}</p>{/if}
      {/if}
    </div>
    {#if data?.account?.progress != null}
      <progress aria-label="Progression vers le prochain rang" max="1000" value={data.account.progress}></progress>
    {/if}
  </section>
  {#if easyProjection?.pending}
    <p>L’XP acquise couvre déjà le rang {easyProjection.banked} · {count.format(easyProjection.pending)} {easyProjection.pending === 1 ? 'test en attente' : 'tests en attente'}.</p>
  {/if}
  {#if readyItems.length && trustedAccount}
    <p>{count.format(readyItems.length)} {readyItems.length === 1 ? 'équipement prêt' : 'équipements prêts'} en Fonderie
      {#if readyXp.known > 0} · {count.format(readyXp.known)} XP connus après maîtrise{/if}
      {#if readyXp.unknown} · {count.format(readyXp.unknown)} sans estimation{/if}
      {#if readyProjection?.projected != null} · Rang {readyProjection.projected} {readyXp.unknown || data?.account?.observed_xp != null ? 'au moins' : 'atteignable'}{/if}
    </p>
  {/if}
  </details>
  {#snippet routeXp(title, details, unavailable, tone)}
    <article class="mastery-panel route-stat {tone}">
      <h3>{title}</h3>
      {#if details}
        <strong>{count.format(details.known)} XP</strong>
        <p>{count.format(details.total)} {details.total === 1 ? 'équipement' : 'équipements'}
          {#if details.unknown} · {count.format(details.unknown)} sans estimation{/if}</p>
      {:else}<p>{unavailable}</p>{/if}
    </article>
  {/snippet}
  <section class="mastery-stats" aria-label="Résumé des parcours de maîtrise">
    {@render routeXp('Actions accessibles', easyXp, 'Inventaire nécessaire', 'green')}
    {@render routeXp('Avec les reliques possédées', relicXp, 'Tables de reliques à charger', 'gold')}
    {@render routeXp('Acquisitions avec une cotation', pricedXp?.total ? pricedXp : null, 'Aucun historique de ventes en cache', 'blue')}
    <article class="mastery-panel route-stat gold">
      <h3>Meilleur gain par platine</h3>
      {#if bestPlatinum}
        <strong>{bestPlatinum.name}</strong>
        <p>{platinumNumber.format(bestPlatinum.efficiency)} XP par platine
          · {platinumNumber.format(bestPlatinum.estimate.cost)} platines</p>
      {:else}<p>Aucun gain coté pour le moment.</p>{/if}
    </article>
  </section>
  {#if bulkPricesBusy}<p>Chargement des cotations groupées…</p>{/if}
  {#if bulkPriceWarning}<p class="notice" role="status">{bulkPriceWarning}</p>{/if}
  {#if pricedXp?.total}<p role="status">Estimations fondées sur la moyenne pondérée des ventes closes sur 48 h de warframe.market, hors frais d’échange.</p>{/if}
  <div class="collection-controls roadmap-controls">
    <div class="roadmap-control-row">
      <div class="mastery-tabs" role="group" aria-label="Sources de progression">
        <button type="button" aria-pressed={roadmapMode === 'easy'} aria-disabled={busy} onclick={() => chooseRoadmapMode('easy')}>Actions accessibles</button>
        <button type="button" aria-pressed={roadmapMode === 'relics'} aria-disabled={busy} onclick={() => chooseRoadmapMode('relics')}>Reliques possédées</button>
        <button type="button" aria-pressed={roadmapMode === 'platinum'} aria-disabled={busy} onclick={() => chooseRoadmapMode('platinum')}>Platine</button>
      </div>
      <div class="collection-filter-row roadmap-filter-row">
        {@render masterySearch()}
        <label>Catégorie<select bind:value={roadmapCategory} onchange={() => { limit = 40; }}>
          <option value="">Toutes</option>
          {#each routeCategories as name (name)}<option value={name}>{name}</option>{/each}
        </select></label>
        <label>Tri<select bind:value={roadmapSort} onchange={() => { limit = 40; }}>
          <option value="recommended">Recommandés</option><option value="xp">XP restants</option>
          {#if roadmapMode === 'platinum'}<option value="cost">Coût croissant</option>{/if}
        </select></label>
      </div>
    </div>
  </div>
  {#snippet roadmapItemLink(item)}
    {#if collectionById.has(item.id)}
      <button type="button" class="equipment-link" aria-disabled={busy} onclick={(event) => showEquipment(item.id, event, true)}>{item.name}</button>
    {:else}{item.name}{/if}
  {/snippet}
  {#snippet roadmapProgress(equipment, category)}
    {@const parts = equipment?.parts_progress}
    {@const components = equipment?.components}
    <p class="roadmap-tile-progress">
      {#if category}{category} · {/if}
      {#if equipment?.owned && equipment.current != null && equipment.maximum != null}
        Niveau {count.format(equipment.current)}/{count.format(equipment.maximum)}
      {:else if trustedAccount && components?.length && components.every(part => part.state !== 'unknown')}
        {@const owned = components.filter(part => part.state === 'owned').length}
        {@const held = components.filter(part => part.state === 'blueprint').length}
        {count.format(owned)}/{count.format(components.length)} composants possédés{#if held} · {count.format(held)} schéma(s) à fabriquer{/if}
      {:else if parts?.total > 0}
        {count.format(parts.built)}/{count.format(parts.total)} pièces construites{#if parts.craftable > 0} · {count.format(parts.craftable)}/{count.format(parts.total)} fabricables{/if}
      {:else if equipment?.owned === false}Non possédé
      {:else if equipment?.owned}Possédé
      {:else}Possession à confirmer{/if}
    </p>
  {/snippet}
  {#snippet roadmapTile(item, details)}
    {@const equipment = collectionById.get(item.id)}
    {@const requirement = roadmapRankRequirement(equipment?.mastery_required, earnedRank)}
    <article class="mastery-panel roadmap-tile" aria-label={item.name}>
      <div class="roadmap-art">{@render itemArt(equipment ?? item)}</div>
      <div class="roadmap-tile-info">
        <div class="roadmap-tile-name">
          {#if equipment}
            <button type="button" class="equipment-link card-trigger" aria-haspopup="dialog" aria-disabled={busy}
              onclick={(event) => showEquipment(item.id, event, true)}>{item.name}</button>
          {:else}<strong>{item.name}</strong>{/if}
          {#if requirement}
            <span class="mastery-badge" class:building={requirement.locked} data-roadmap-mr={requirement.rank}
              data-roadmap-mr-locked={requirement.locked ? 'true' : null}
              title={requirement.locked ? `Rang actuel ${earnedRank}` : undefined}>MR {requirement.rank}</span>
          {/if}
          {#if equipment?.dojo_research !== undefined}
            <span class="mastery-badge info" data-roadmap-dojo="true" title="Recherche selon le clan">Dojo</span>
          {/if}
        </div>
        {@render details()}
        {@render roadmapProgress(equipment, roadmapMode === 'relics' ? item.category : null)}
        {#if !equipment}
          {#if roadmapMode === 'platinum'}{@render roadmapQuote(item)}{/if}
          {#if roadmapMode === 'relics'}{@render roadmapRelicParts(item)}{/if}
          <button type="button" class="pin roadmap-action" aria-pressed={pins.includes(item.id)} onclick={() => togglePin(item.id)}>Épingler <span class="visually-hidden">{item.name}</span></button>
        {/if}
      </div>
      <div class="roadmap-tile-score">
        {#if item.xp != null}<strong>+{count.format(item.xp)} XP</strong>{/if}
        {#if item.estimate}<span>{platinumNumber.format(item.estimate.cost)}p</span>{/if}
        {#if item.efficiency != null}<small>{count.format(Math.round(item.efficiency))} XP/p</small>{/if}
      </div>
    </article>
  {/snippet}
  {#if roadmapMode === 'relics'}
    <div class="roadmap-heading"><h2>Équipements à compléter avec tes reliques</h2>
      <button type="button" disabled={busy || data?.source == null} onclick={() => refresh(false, true, false, false, true)}>{cachedRelicRoute ? 'Recalculer' : 'Charger les tables de reliques'}</button>
    </div>
    {#if data?.relic_error}<p class="notice" role="status">{data.relic_error}</p>{/if}
    {#if !busy && data?.source == null}<p>Connecte un inventaire pour comparer tes reliques et tes pièces.</p>{/if}
    {#if cachedRelicRoute}
      <p>Pour chaque équipement, la probabilité utilise tes reliques aux raffinements actuels. Elle suppose une récompense par ouverture en solo.</p>
      {#if cachedRelicRoute.insufficient_catalog}<p class="notice">Tables incomplètes pour {count.format(cachedRelicRoute.insufficient_catalog)} variantes possédées. Les chances affichées utilisent les récompenses identifiées.</p>{/if}
      {#if cachedRelicRoute.excessive_stock}<p class="notice">{count.format(cachedRelicRoute.excessive_stock)} calculs dépassent la limite de calcul locale.</p>{/if}
      <div class="roadmap-tiles">
        {#each relicRecommendations.slice(0, limit) as item (item.id)}
          {@render roadmapTile(item, details)}
          {#snippet details()}
            <p class="route-relic-chance">{item.chance < .00005 ? '< 0,01 %' : percent.format(item.chance)} de chances avec {count.format(item.copies)} {item.copies === 1 ? 'relique possédée' : 'reliques possédées'}</p>
          {/snippet}
        {/each}
      </div>
      {#if !relicRecommendations.length}<p class="empty">Aucun équipement ne peut être complété avec ces reliques et ces filtres.</p>{/if}
      {#if limit < relicRecommendations.length}<button class="more" onclick={() => { limit += 40; }}>Afficher 40 de plus</button>{/if}
    {/if}
  {:else if roadmapMode === 'platinum'}
    <div class="roadmap-heading"><h2>Équipements à compléter en platine</h2>
      <button type="button" disabled={platinumBusy || !platinumBatch.length} onclick={() => quotePlatinum(platinumBatch)}>Coter les prochains objets</button>
    </div>
    {#if !busy && data?.source == null}<p>Connecte un inventaire pour comparer tes pièces aux ventes closes.</p>{/if}
    {#if !busy && !data?.foundry_states_available && data?.source != null}
      <button type="button" onclick={() => refresh(false, true, false)}>Charger les recettes</button>
    {/if}
    {#if platinumWarning}<p class="notice" role="status">{platinumWarning}</p>{/if}
    {#if cachedPlatinumRows}
      <p>Moyenne pondérée par quantité des ventes closes sur les 48 dernières heures, hors frais d’échange. Utilise la cotation individuelle pour les objets absents du snapshot.</p>
      <div class="roadmap-tiles">
        {#each platinumRecommendations.slice(0, limit) as item (item.id)}
          {@render roadmapTile(item, details)}
          {#snippet details()}
            {#if item.estimate}
              <p>{item.category} · {item.direct ? 'Équipement complet' : item.parts.some(part => part.outside_set)
                ? 'Achats avec prérequis' : item.estimate.purchase === 'set' ? 'Ensemble complet' : 'Pièces manquantes'}</p>
            {:else if item.resources?.length}<p>{item.category} · Ressources manquantes</p>
            {:else if item.direct}<p>{item.category} · {platinumQuotes.has(item.id) ? 'Sans cotation' : 'À coter'}</p>
            {:else}<p>{item.category} · Estimation indisponible</p>{/if}
          {/snippet}
        {/each}
      </div>
      {#if !platinumRecommendations.length}<p class="empty">Aucun équipement ne correspond à ces filtres.</p>{/if}
      {#if limit < platinumRecommendations.length}<button class="more" onclick={() => { limit += 40; }}>Afficher 40 de plus</button>{/if}
    {/if}
  {:else}
  <div class="roadmap-heading"><h2>Actions accessibles</h2><button disabled={busy} onclick={() => refresh(false, true)}>Charger les recettes</button></div>
  {#if easyProjection?.projected != null && easyXp}
    <p>Rang {easyProjection.projected} {easyXp.unknown || data?.account?.observed_xp != null ? 'au moins' : 'atteignable'} avec les actions accessibles.</p>
  {/if}
  {#if data?.catalog_warning}<p class="notice" role="status">Catalogue · {data.catalog_warning}</p>{/if}
  <div class="roadmap-tiles">
    {#each suggestions.slice(0, limit) as item (item.id)}
      {@render roadmapTile(item, details)}
      {#snippet details()}
        <p>{#if item.category}{item.category} · {/if}{#if item.blueprint_credits != null}Schéma au Marché du jeu : {count.format(item.blueprint_credits)} crédits{:else}{item.action}{/if}{#if item.xp == null} · Gain à confirmer{/if}</p>
      {/snippet}
    {/each}
  </div>
  {#if data && !suggestions.length}<p class="empty">Aucun équipement pour cette recherche.</p>{/if}
  {#if limit < suggestions.length}<button class="more" onclick={() => { limit += 40; }}>Afficher 40 de plus</button>{/if}
  <details class="acquisition-details">
    <summary>Schémas du Marché du jeu et du Dojo</summary>
    {#if !acquisitionsLoaded}
      <button type="button" disabled={busy} onclick={() => refresh(false, true, true)}>Charger les sources d’acquisition</button>
    {:else}
      <div class="filters"><label>Source<select bind:value={acquisitionSource} onchange={() => { acquisitionLimit = 20; }}>
        <option value="all">Toutes</option><option value="market">Marché du jeu</option><option value="dojo">Dojo</option>
      </select></label></div>
      {#if !data?.source}<p>Inventaire indisponible. Les schémas déjà possédés peuvent apparaître.</p>{/if}
      <p>{count.format(acquisitions.length)} équipements · Prix du schéma, hors fabrication</p>
      <p>La disponibilité des recherches dépend du clan.</p>
      {#if acquisitions.length}
        <ul class="objective-list">
          {#each acquisitions.slice(0, acquisitionLimit) as item (item.id)}
            <li><div><strong>{@render roadmapItemLink(item)}</strong>
              {#if item.sources.market}<p>Marché du jeu · {item.sources.market_credits == null ? 'Prix inconnu' : count.format(item.sources.market_credits) + ' crédits'}</p>{/if}
              {#if item.sources.dojo}<p>Dojo · {item.sources.dojo_credits == null ? 'Prix de duplication inconnu' : count.format(item.sources.dojo_credits) + ' crédits pour la duplication'}</p>{/if}
            </div><button type="button" aria-pressed={pins.includes(item.id)} onclick={() => togglePin(item.id)}>Épingler<span class="visually-hidden"> {item.name}</span></button></li>
          {/each}
        </ul>
        {#if acquisitionLimit < acquisitions.length}<button type="button" class="more" onclick={() => { acquisitionLimit += 20; }}>Afficher 20 schémas de plus</button>{/if}
      {/if}
    {/if}
  </details>
  {/if}
{:else if tab === 'Objectifs'}
  {#if pins.length}
    <section class="mastery-stats" aria-label="Gain des objectifs">
      <article class="mastery-panel route-stat"><h3>Objectifs épinglés</h3><strong>{count.format(pins.length)}</strong></article>
      <article class="mastery-panel route-stat green"><h3>Prêts à fabriquer</h3><strong>{materialPlan ? count.format(plannerGroups.ready.length) : '—'}</strong></article>
      <article class="mastery-panel route-stat gold"><h3>Maîtrise</h3>
        <strong>{unknownXp === pins.length ? '—' : count.format(knownXp) + ' XP'}</strong>
        {#if unknownXp}<p>{count.format(unknownXp)} sans estimation</p>{/if}
      </article>
      <article class="mastery-panel route-stat blue"><h3>Crédits</h3>
        <strong>{objectiveCredits?.needed == null ? '—' : count.format(BigInt(objectiveCredits.needed))}</strong>
        {#if partialCreditCost}<p>Coût partiel</p>{/if}
      </article>
    </section>
    <details class="planner-projection">
      <summary class="mastery-section-title">Projection du prochain rang</summary>
      <div>
        {#if objectiveProjection?.projected != null}
          <p>Rang {objectiveProjection.projected} {unknownXp || data?.account?.observed_xp != null ? 'au moins' : 'atteignable'} avec ces objectifs.</p>
        {:else if objectiveProjection?.pending}
          <p>Ton XP acquise couvre déjà le rang {objectiveProjection.banked}.</p>
        {/if}
        {#if neededXp === null}<p>Le prochain seuil ne peut pas être comparé aux objectifs avec cet instantané.</p>
        {:else if neededXp === 0}<p>Le seuil du prochain rang est déjà atteint.</p>
        {:else}
          <p>{count.format(neededXp)} XP pour le prochain rang{unknownXp === pins.length ? '' : ' · ' + (knownXp >= neededXp ? 'Le gain connu atteint ce seuil' : count.format(neededXp - knownXp) + ' XP restent à couvrir avec les gains connus')}</p>
          {#if unknownXp !== pins.length}<progress aria-label="Part du prochain seuil couverte par les objectifs" value={Math.min(knownXp, neededXp)} max={neededXp}></progress>{/if}
        {/if}
      </div>
    </details>
    <div class="collection-filter-row planner-toolbar">
      <button disabled={busy} onclick={() => refresh(false, true)}>Calculer les composants</button>
      <div class="planner-sort">
        <span>Tri</span>
        <SegmentedControl label="Tri des objectifs" value={plannerSort}
          options={ [['xp', 'XP restants'], ['completeness', 'Composants disponibles'], ['name', 'Nom']] } onChange={choosePlannerSort} />
      </div>
    </div>
    {#snippet objectiveMaterialButton(part, item, detailed)}
      {@const quantityId = `objective-quantity-${encodeURIComponent(item.id)}:${encodeURIComponent(part.id)}:${detailed ? 'detail' : 'preview'}`}
      <button type="button" class="planner-chip-button" aria-label={(detailed ? 'Sources · ' : 'Ouvrir la fiche de ') + part.name}
        aria-describedby={quantityId} aria-haspopup="dialog" onclick={(event) => showComponent(part, item, event, 'requirements')}>{part.name}</button>
      <span class="visually-hidden" id={quantityId}>{count.format(BigInt(part.owned))} en stock, {count.format(BigInt(part.needed))} requis</span>
    {/snippet}
    {#snippet objectiveRow(item)}
      {@const goalCredits = item.plan?.credits}
      {@const goalMaterials = selectObjectiveMaterials(item.plan?.requirements ?? [], false).sort((a, b) =>
        Number(BigInt(b.missing) - BigInt(a.missing)) || Number(BigInt(b.needed) - BigInt(a.needed)) || collator.compare(a.name, b.name))}
      {@const goalParts = item.plan?.parts ?? []}
      {@const componentTiles = objectiveComponentTiles(item)}
      {@const equipment = collectionById.get(item.id)}
      {@const ready = item.plan?.state === 'ready'}
      {@const completeness = Number.isFinite(item.plan?.completeness) ? item.plan.completeness * 100 : null}
      <li class="mastery-panel planner-tile">
        <div class="planner-card-heading" class:has-equipment={equipment != null}>
          <div class="roadmap-art" aria-hidden="true">{#if equipment}{@render itemArt(equipment)}{/if}</div>
          <div class="planner-card-title">
            <strong>
              <span title={item.name}>{item.name}</span>
              {#if equipment}
                <button type="button" class="planner-card-action planner-open-item" aria-label={'Ouvrir la fiche de ' + item.name} title="Ouvrir la fiche"
                  aria-haspopup="dialog" aria-disabled={busy} onclick={(event) => showEquipment(item.id, event, true)}>
                  <span class="visually-hidden">{item.name}</span>
                  <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><circle cx="8" cy="8" r="6"/><path d="M8 7v4M8 5h.01"/></svg>
                </button>
              {/if}
            </strong>
            <div class="planner-card-status">
              {#if item.remaining_xp != null}
                <span class="mastery-badge">{item.remaining_xp > 0 ? '+' : ''}{count.format(item.remaining_xp)} XP</span>
              {:else}<span>Gain inconnu</span>{/if}
              {#if ready}<span class="mastery-badge ready">Prêt à fabriquer</span>
              {:else if completeness != null}<span>{count.format(Math.round(completeness))} %</span>
              {:else}<span>{goalLabels[item.plan?.state] ?? (item.mastered ? 'Maîtrisé' : foundryAction.get(item.id) ?? (item.owned ? 'Possédé' : 'Acquisition à confirmer'))}</span>{/if}
            </div>
          </div>
          <button type="button" class="planner-card-action" aria-label={'Retirer ' + item.name} title="Retirer l’objectif" disabled={busy} onclick={() => togglePin(item.id)}>
            <span class="visually-hidden">Retirer</span>
            <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="M4 4l8 8M12 4l-8 8"/></svg>
          </button>
        </div>
        {#if completeness != null}
          <progress class="planner-progress" class:ready max="100" value={completeness} aria-label={'Composants disponibles pour ' + item.name}></progress>
        {/if}
        {#if componentTiles.length}
          <div class="planner-card-section">
            <h4>Composants</h4>
            <div class="planner-parts-strip">
              {#each componentTiles as {part, art, state} (part.id)}
                <button type="button" class="planner-part" class:short={state === 'missing'} data-part-state={state}
                  aria-label={'Ouvrir la fiche de ' + part.name} aria-haspopup="dialog" onclick={(event) => showComponent(part, item, event, 'parts')}>
                  <span class="planner-part-art" aria-hidden="true">{@render itemArt(art ?? {})}</span>
                  {#if state !== 'missing'}
                    {@const stateLabel = state === 'recipe' ? 'Schéma en stock' : componentStateLabels[state]}
                    <span class="planner-part-dot" role="img" title={stateLabel} aria-label={stateLabel}></span>
                  {/if}
                  <span>{part.name}</span>
                  <span>{count.format(BigInt(part.owned))}/{count.format(BigInt(part.needed))}</span>
                </button>
              {/each}
            </div>
          </div>
        {/if}
        {#if goalMaterials.length}
          <div class="planner-card-section">
            <h4>Matériaux pour cette fabrication</h4>
            <div class="planner-material-controls">
              <div class="planner-material-preview">
                {#each goalMaterials.slice(0, objectiveMaterialPreviewLimit) as part (part.id)}
                  <span class="planner-chip">
                    {@render objectiveMaterialButton(part, item, false)}
                    <span class="planner-chip-ratio" aria-hidden="true">{count.format(BigInt(part.owned))}/{count.format(BigInt(part.needed))}</span>
                  </span>
                {/each}
              </div>
              <details class="planner-material-details">
                <summary data-preview-label={goalMaterials.length > objectiveMaterialPreviewLimit ? `+${count.format(goalMaterials.length - objectiveMaterialPreviewLimit)}` : 'Voir les quantités'}>
                  <span class="visually-hidden">Besoins restants, sous-recettes comprises</span>
                </summary>
                <dl class="planner-material-chips">
                  {#each goalMaterials as part (part.id)}
                    <div class="planner-chip">
                      <dt>{@render objectiveMaterialButton(part, item, true)}</dt>
                      <dd class="visually-hidden">{count.format(BigInt(part.missing))} à obtenir</dd>
                      <dd class="planner-chip-ratio" aria-hidden="true">{count.format(BigInt(part.owned))}/{count.format(BigInt(part.needed))}</dd>
                    </div>
                  {/each}
                </dl>
              </details>
            </div>
          </div>
        {/if}
        <div class="planner-card-footer">
          {#if goalParts.length}
            <details class="planner-direct-details">
              <summary>Composants directs</summary>
              <dl class="objective-parts">
                {#each goalParts as part (part.id)}
                  <div><dt title={part.id}><button type="button" class="equipment-link" aria-label={'Sources · ' + part.name} aria-haspopup="dialog"
                onclick={(event) => showComponent(part, item, event, 'parts')}>{part.name}</button></dt><dd>{count.format(BigInt(part.owned))} / {count.format(BigInt(part.needed))}</dd></div>
                {/each}
              </dl>
            </details>
          {/if}
          {#if goalCredits}
            {@const unknownCost = BigInt(goalCredits.unknown_builds) > 0n}
            {#if goalCredits.needed == null}
              <span>Coût en crédits inconnu</span>
            {:else if BigInt(goalCredits.needed) > 0n}
              <span>Crédits : {unknownCost ? 'au moins ' : ''}{count.format(BigInt(goalCredits.needed))}</span>
            {/if}
          {/if}
        </div>
      </li>
    {/snippet}
    {#if data?.catalog_warning}<p class="notice" role="status">{data.catalog_warning}</p>{/if}
    {#if materialPlan}
      {#if materialPlan.error}<p class="notice" role="alert">{materialPlan.error}</p>{/if}
      {#if materialPlan.queued.length}<p>Déjà en fonderie · {materialPlan.queued.join(', ')}</p>{/if}
      {#if materialPlan.unavailable.length}<p>Recette indisponible · {materialPlan.unavailable.join(', ')}</p>{/if}
      {#if materialPlan.credits !== null}
        <section class="mastery-panel planner-materials" aria-labelledby="planner-materials">
          <div class="planner-materials-heading">
            <h3 id="planner-materials">Composants, ressources et crédits en commun</h3>
            <div class="planner-materials-controls">
              <span>{count.format(pins.length)} {pins.length === 1 ? 'épinglé' : 'épinglés'}</span>
              {#if uncoveredMaterials.length < sharedMaterials.length}
                <button type="button" aria-expanded={showCoveredMaterials} aria-controls="planner-materials-content"
                  onclick={() => { showCoveredMaterials = !showCoveredMaterials; }}>
                  {showCoveredMaterials ? 'Afficher moins' : `Afficher les ${count.format(sharedMaterials.length)} besoins`}
                </button>
              {/if}
            </div>
          </div>
          {#if partialCreditCost}<p class="notice" role="status">Le coût en crédits est inconnu pour une partie des fabrications.</p>{/if}
          <div id="planner-materials-content">
            {#if visibleMaterials.length}
              <!-- svelte-ignore a11y_no_redundant_roles (Safari drops the list role when markers are removed.) -->
              <ul class="planner-material-grid" role="list" aria-label="Besoins des objectifs">
                {#each visibleMaterials as row (row.id)}
                  {@const coverage = objectiveMaterialCoverage(row)}
                  {@const owned = row.owned == null ? 'Inconnu' : count.format(BigInt(row.owned))}
                  {@const needed = row.needed == null ? 'Inconnu' : (row.partial ? '≥ ' : '') + count.format(BigInt(row.needed))}
                  {@const missing = row.missing == null ? 'Inconnu' : (row.partial ? 'Au moins ' : '') + count.format(BigInt(row.missing))}
                  <li class="planner-material" class:covered={coverage === 100} data-material-id={row.id} data-material-coverage={coverage}
                    title={`${row.name}\nEn stock : ${owned} · Requis : ${needed}\nManquant : ${missing}`}>
                    {#if coverage != null}<span class="planner-material-fill" style:width={coverage + '%'} aria-hidden="true"></span>{/if}
                    {#if row.id === 'credits'}
                      <img src={creditsIcon} alt="" />
                      <span class="planner-material-label">{row.name}</span>
                    {:else}
                      <button type="button" class="planner-material-label" aria-label={'Sources · ' + row.name}
                        onclick={() => showMaterialSources(row)}>{row.name}</button>
                    {/if}
                    <span class="planner-material-amount"><span class="visually-hidden">En stock / Requis : </span>{owned} / {needed}</span>
                    <span class="planner-material-coverage">{coverage == null ? '—' : coverage + '%'}</span>
                    <span class="visually-hidden">Manquant : {missing}</span>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="planner-material-empty">Tous les besoins calculés sont couverts.</p>
            {/if}
          </div>
        </section>
      {/if}
    {/if}
    {#if plannerGroups.ready.length}
      <h3 class="planner-group-heading">Prêts à fabriquer</h3>
      <ul class="objective-list roadmap-tiles planner-goals" aria-label="Objectifs prêts à fabriquer">
        {#each plannerGroups.ready as item (item.id)}{@render objectiveRow(item)}{/each}
      </ul>
    {/if}
    {#if plannerGroups.remaining.length}
      <h3 class="planner-group-heading">Autres objectifs</h3>
      <ul class="objective-list roadmap-tiles planner-goals" aria-label="Autres objectifs de maîtrise">
        {#each plannerGroups.remaining as item (item.id)}{@render objectiveRow(item)}{/each}
      </ul>
    {/if}
  {:else}
    <div class="mastery-panel planner-empty collection-empty">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
        <path d="M9 3h6l-1 6 4 3v2H6v-2l4-3-1-6Z" /><path d="M12 14v7" />
      </svg>
      <p>Épingle un équipement dans la Collection pour préparer sa maîtrise.</p>
    </div>
  {/if}
{:else if tab === 'Codex'}
  <section class="codex-section" aria-labelledby="codex-heading">
    <h2 class="visually-hidden" id="codex-heading" tabindex="-1" bind:this={codexHeading}>Catalogue du Codex</h2>
    <div class="collection-filter-row codex-toolbar">
      <div class="collection-search">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m16.65 16.65 4.35 4.35"/></svg>
        <input bind:this={searchInput} type="search" aria-label="Recherche" placeholder="Rechercher une entrée…"
          bind:value={query} oninput={() => { limit = 40; }} />
        {#if query}<button type="button" aria-label="Effacer la recherche" onclick={clearSearch}>×</button>{/if}
      </div>
      <label><input type="checkbox" checked={filter === 'incomplete'} onchange={event => {
        filter = event.currentTarget.checked ? 'incomplete' : 'all';
        limit = 40;
      }} /> Entrées incomplètes</label>
      <label>Tri<select bind:value={codexSort} onchange={() => { limit = 40; }}>
        <option value="name">Nom</option><option value="scans">Nombre de scans</option><option value="progress">Progression</option>
      </select></label>
      <div class="codex-toolbar-actions">
        {#if onlineCodex?.fetchedAt || codexProfile?.fetchedAt}
          <span>Mis à jour le {date.format(onlineCodex?.fetchedAt ?? codexProfile.fetchedAt)}</span>
        {/if}
        <button data-codex-refresh type="button" aria-disabled={codexRefreshBlocked} onclick={refreshCodex}>
          {busy || onlineCodexBusy ? 'Actualisation…'
            : onlineCodex && onlineCodexWait ? 'Nouvelle requête dans ' + onlineCodexWait + ' s'
            : onlineCodex ? 'Actualiser les scans' : 'Actualiser'}
        </button>
      </div>
    </div>
    {#if codexProfile}
      <p>{codexProfile.fromCache ? 'Cache WFHelper suivi' : 'Fichier suivi'} · {codexProfile.name} · {count.format(codexProfile.scans.size)} relevés
        {#if codexProfile.fetchedAt != null} · Synchronisé le {date.format(codexProfile.fetchedAt)}{/if}</p>
    {:else if onlineCodex}
      <p class="codex-quiet">Profil Warframe consulté · {count.format(onlineCodex.scans.size)} relevés{onlineCodex.cached ? ' · Copie locale' : ''}</p>
    {/if}
    {#if onlineCodexWait && !onlineCodex}<p id="codex-refresh-delay" class="codex-quiet">Nouvelle requête dans {onlineCodexWait} s.</p>{/if}
    {#if onlineCodexError}<p class="notice" role="alert">{onlineCodexError}</p>{/if}
    <details class="codex-sources">
      <summary>Sources et profil du Codex</summary>
      <p>Avec un profil chargé, les entrées absentes du relevé comptent pour zéro. Les correspondances ambiguës restent inconnues. Sans profil, seuls les fragments relevés dans l’inventaire ont un nombre de scans connu.</p>
    <div class="filters">
      <label>État<select bind:value={filter} onchange={() => { limit = 40; }}>
        <option value="all">Tous</option><option value="incomplete">Incomplets seulement</option>
        <option value="complete">Complets</option><option value="observed">Nombre de scans connu</option>
      </select></label>
      <button type="button" onclick={() => openWiki('Codex')}>Ouvrir le Codex sur le Wiki</button>
      <button type="button" disabled={codexImportBusy || onlineCodexBusy} onclick={importCodex}>{codexProfile ? 'Changer de fichier JSON…' : 'Suivre un fichier de scans JSON…'}</button>
      {#if codexProfile}<button type="button" disabled={codexImportBusy} onclick={clearCodexProfile}>Revenir à l’inventaire</button>{/if}
      {#if onlineCodex}
        <button type="button" disabled={onlineCodexBusy || onlineCodexLinkBusy} onclick={clearOnlineCodex}>Revenir à l’inventaire</button>
      {/if}
    </div>
    {#if onlineCodex && codexLinkRevision}
      <p>Associe ce profil à l’instantané affiché pour retrouver ses scans hors ligne. Cette association vaut pour cet instantané.</p>
      <button type="button" disabled={onlineCodexBusy || onlineCodexLinkBusy} onclick={linkCodexInventory}>
        Associer ce profil à l’inventaire
      </button>
    {/if}
    <details>
      <summary>Réglages du profil Codex</summary>
      <p>{preferredCodexSaved ? 'Profil enregistré. Les mises à jour de l’inventaire conservent ce choix.' : 'Enregistre ton profil pour le retrouver après chaque mise à jour de l’inventaire.'}</p>
      <form class="filters" onsubmit={changePreferredCodex}>
        <label>Identifiant à enregistrer <input name="preferred-profile-id" type="password" autocomplete="off" required minlength="24" maxlength="24" pattern={'[a-fA-F0-9]{24}'} /></label>
        <button type="submit" disabled={onlineCodexBusy || codexImportBusy || onlineCodexLinkBusy}>
          {preferredCodexSaved ? 'Changer de profil' : 'Enregistrer mon profil'}
        </button>
        {#if preferredCodexSaved}
          <button type="button" disabled={onlineCodexBusy || codexImportBusy || onlineCodexLinkBusy}
            onclick={() => savePreferredCodex(null)}>Retirer le profil enregistré</button>
        {/if}
      </form>
    </details>
    <details>
      <summary>Actualisation manuelle depuis Warframe · Expérimental</summary>
      {#if codexProfile}
        <p>Reviens à l’inventaire pour consulter ton profil Warframe.</p>
      {:else}
        {#if boundCodexAvailable && !onlineCodex}
          <button type="button" disabled={onlineCodexBusy || codexImportBusy || onlineCodexWait > 0}
            onclick={() => fetchOnlineCodex(null, true)}>{preferredCodexSaved ? 'Consulter le profil enregistré' : 'Consulter le profil associé à l’inventaire'}</button>
        {/if}
        <p>Saisis l’identifiant de ton propre profil. Il est transmis uniquement à Warframe. Les scans d’un profil associé à l’inventaire sont enregistrés sur cet appareil.</p>
        <form class="filters" onsubmit={submitOnlineCodex}>
          <label>Identifiant du profil <input name="profile-id" type="password" autocomplete="off" required minlength="24" maxlength="24" pattern={'[a-fA-F0-9]{24}'} /></label>
          <button type="submit" disabled={onlineCodexBusy || codexImportBusy || onlineCodexWait > 0}>
            {onlineCodexBusy ? 'Consultation…' : 'Consulter mon profil'}
          </button>
        </form>
      {/if}
    </details>
    </details>
    {#if codexImportError}<p class="notice" role="alert">{codexImportError}</p>{/if}
    <p class:notice={Boolean(codexWarning)} role="status">{codexWarning ? `Dernier relevé conservé · ${codexWarning}` : ''}</p>
    {#if linkError}<p class="notice" role="alert">{linkError}</p>{/if}
    <dialog class="mastery-dialog" aria-labelledby="codex-entry-heading" bind:this={codexDialog}
      oncancel={(event) => { event.preventDefault(); closeCodexDetail(); }} onclose={restoreCodexFocus}>
    {#if selectedCodex}
      {@const detail = data?.codex_detail?.id === selectedCodex.id ? data.codex_detail : null}
      <header class="mastery-dialog-header codex-header">
        <div class="dialog-art">{@render itemArt(selectedCodex)}</div>
        <div class="codex-identity">
          <h2 id="codex-entry-heading" tabindex="-1" bind:this={codexDetailHeading}>{selectedCodex.name}</h2>
          <div class="codex-tags">
            <span>{factionLabel(selectedCodex.faction)}</span>
            {#if detail?.class}<span>{detail.class}</span>{/if}
            {#if detail?.base_level != null}<span>Niveau de base {count.format(detail.base_level)}</span>{/if}
          </div>
          {#if detail?.description}<p>{detail.description}</p>{/if}
          <p>{selectedCodex.scans == null ? 'Scans inconnus' : count.format(selectedCodex.scans) + ' scans'}
            {#if selectedCodex.required != null} / {count.format(selectedCodex.required)} requis{/if}</p>
        </div>
        {#if detail?.wiki_page || selectedCodex.wiki_page}
          <button type="button" aria-label="Ouvrir sur le Wiki" onclick={() => openWiki(detail?.wiki_page ?? selectedCodex.wiki_page)}>↗ Wiki</button>
        {/if}
        <button type="button" aria-label="Fermer la fiche" onclick={closeCodexDetail}>×</button>
      </header>
      <div class="mastery-dialog-body enemy-body">
        {#if busy}<p role="status">Chargement de la fiche du Codex…</p>
        {:else if detail}
          {#if detail.tiles.length}<p>Environnements · {detail.tiles.join(', ')}</p>{/if}
          {#if detail.missions.length}<p>Missions · {detail.missions.join(', ')}</p>{/if}
        {/if}
        {#if selectedCodex.planets.length}
          <h3>Zones d’apparition</h3>
          <p class="planet-label">Planètes de la faction</p>
          <ul class="codex-planets">{#each selectedCodex.planets as planet}<li>{planet}</li>{/each}</ul>
        {/if}
        {#if enemyDrops}
          <section class="codex-drops">
            <h3>Butin</h3>
            {#await enemyDrops}
              <p role="status">Chargement du butin…</p>
            {:then result}
              {#if result.rows.length}
                <table>
                  <thead><tr><th>Objet</th><th>Source</th><th>Rareté et chance</th></tr></thead>
                  <tbody>
                    {#each result.rows.slice(0, 40) as row}
                      <tr><td>{row.item}</td><td>{row.place}</td>
                        <td data-rarity={row.rarity}>{dropRarities[row.rarity] ?? row.rarity ?? ''}
                          {#if row.chance != null}<strong>{dropChance.format(row.chance)} %</strong>{/if}
                        </td></tr>
                    {/each}
                  </tbody>
                </table>
                <footer>
                  {#if result.total > 40}<span>40 sur {count.format(result.total)}</span>{/if}
                  <button type="button" onclick={() => onSources({
                    name: enemyQuery, mode: 'place', exact: false,
                    codexEntry: { id: selectedCodex.id, scans: selectedCodex.scans },
                  })}>Tout rechercher dans le Wiki</button>
                </footer>
              {:else}<p role="status">Aucune table de butin pour cette source.</p>{/if}
            {:catch}
              <p role="status">Données de butin indisponibles pour le moment.</p>
            {/await}
          </section>
        {/if}
      </div>
    {/if}
    </dialog>
    {#if data?.codex}
      <div class="mastery-pills codex-factions" role="group" aria-label="Factions du Codex" data-tour="mastery-codex-factions">
        <button type="button" aria-pressed={!family} onclick={() => chooseFamily('')}>Toutes</button>
        {#each codexGroups as faction (faction)}
          <button type="button" aria-pressed={family === faction} onclick={() => chooseFamily(faction)}>{factionLabel(faction)}</button>
        {/each}
      </div>
      <p>{count.format(codexComplete)} entrées complètes sur {count.format(codexKnown)} à progression connue
        · {count.format(codexRows.length)} résultats</p>
      {#if codexRows.length}
        <div class="codex-grid" data-tour="mastery-codex-list">
          {#each codexRows.slice(0, limit) as row, index (row.id)}
            {@const complete = scanProgress(row) === 1}
            {@const nameId = 'codex-card-name-' + index}
            {@const scansId = 'codex-card-scans-' + index}
            <button type="button" class="codex-card mastery-panel" title={row.id} aria-haspopup="dialog" disabled={busy}
              aria-labelledby={nameId} aria-describedby={scansId} data-codex-entry={row.id}
              onclick={event => showCodexDetail(row.id, event)}>
              <span class="codex-art">
                <RelicImage image={row.image} size={112} />
                <span class="codex-placeholder" aria-hidden="true">{row.name.slice(0, 1)}</span>
                {#if complete}<span class="codex-complete" aria-label="Complet">✓</span>{/if}
              </span>
              <span class="codex-body">
                <strong id={nameId} title={row.name} data-codex-card-name>{row.name}</strong>
                <span id={scansId} class:complete title="Scans"><span data-codex-scans>{row.scans == null ? 'Inconnus' : count.format(row.scans)}</span>
                  {#if row.required != null} / {count.format(row.required)}{/if}
                </span>
              </span>
            </button>
          {/each}
        </div>
        {#if limit < codexRows.length}<button class="more" type="button" onclick={() => { limit += 40; }}>Afficher 40 entrées de plus</button>{/if}
      {:else}<p class="empty">Aucune entrée pour ces filtres.</p>{/if}
    {/if}
    <p class="codex-credit">Exigences et lieux issus de Warframe Wiki (CC BY-SA) et données complémentaires de l’export public de Digital Extremes.</p>
  </section>
{:else}
  <div class="incarnon-toolbar">
    <div class="mastery-pills" role="group" aria-label="État des armes Incarnon" data-incarnon-filters>
      {#each ['all', 'unlocked', 'adapter', 'missing'] as key (key)}
        <button type="button" aria-pressed={incarnonFilter === key} data-incarnon-filter={key}
          onclick={() => chooseIncarnonFilter(key)}>{incarnonFilters[key]}</button>
      {/each}
    </div>
    <span data-incarnon-summary>{count.format(incarnation.unlocked)}/{count.format(incarnation.total)} déverrouillés
      {#if incarnation.unknown} · {count.format(incarnation.unknown)} statuts inconnus{/if}</span>
  </div>
  {#if incarnonRotation?.warning}<p class="notice" role="status">Catalogue ou rotation · {incarnonRotation.warning}</p>{/if}
  {#if data && !data.source}<p>L’inventaire est indisponible. Les conditions de possession restent à confirmer.</p>{/if}
  <details class="incarnon-options">
    <summary class="mastery-section-title">Filtres et rotation</summary>
    <div class="collection-filter-row">
      <label>Recherche<input type="search" bind:value={query} oninput={() => { limit = 40; }}></label>
      <label>Emplacement<select bind:value={family} onchange={() => { limit = 40; }}><option value="">Tous</option>
        <option>Principale</option><option>Secondaire</option><option>Mêlée</option>
      </select></label>
      <div class="mastery-pills" role="group" aria-label="États supplémentaires">
        {#each ['upcoming', 'unknown'] as key (key)}
          <button type="button" aria-pressed={incarnonFilter === key} onclick={() => chooseIncarnonFilter(key)}>{incarnonFilters[key]}</button>
        {/each}
      </div>
      <button type="button" disabled={busy} onclick={() => refresh(true)}>Actualiser la rotation</button>
    </div>
    {#if incarnonRotation?.circuit.length}<p>Circuit de la Route de l’Acier cette semaine · {incarnonRotation.circuit.join(', ')}</p>{/if}
  </details>
  {#if data && !incarnons.length}<p class="collection-empty">Aucune arme pour ces filtres.</p>{/if}
  {#each incarnonPages as group (group.key)}
    <section class="incarnon-group" data-incarnon-group={group.key === 'Genesis' ? 'genesis' : group.key === 'Natif' ? 'native' : 'unknown'}>
      <h3>{group.label} ({count.format(group.total)})</h3>
      <div class="incarnon-grid">
        {#each group.rows as item (item.id ?? item.name)}
          {@const status = incarnonStatus(item)}
          {@const hasAdapters = BigInt(item.adapters) > 0n}
          <article class="collection-card incarnon-card" class:mastered={status === 'unlocked'}
            class:adapter={status === 'adapter'} class:incarnon-unavailable={status === 'missing' || status === 'unknown'}
            data-incarnon-card={item.name} data-incarnon-status={status}>
            <div class="collection-art">
              {@render itemArt(item)}
              {#if hasAdapters}
                <span class="incarnon-adapter" title={'Adaptateurs en réserve : ' + count.format(BigInt(item.adapters))} data-incarnon-adapters={item.adapters}>×{count.format(BigInt(item.adapters))}</span>
              {/if}
              <span class="collection-state" aria-hidden="true"></span>
            </div>
            <div class="collection-card-body">
              <button type="button" class="equipment-link card-trigger" aria-haspopup="dialog" aria-disabled={busy} onclick={(event) => showIncarnon(item, event)}>{item.name}</button>
              <span class="collection-type" data-incarnon-line>
                {#if status === 'unlocked'}
                  {#if item.evolution}Évolution {count.format(item.evolution)}/5
                  {:else if item.kind === 'Natif'}Possédé
                  {:else}Installé{/if}
                {:else if status === 'adapter'}
                  Adaptateurs en réserve : {count.format(BigInt(item.adapters))}
                {:else if status === 'unknown'}
                  État inconnu
                {:else if item.kind === 'Natif'}
                  {item.blueprint ? 'Schéma possédé' : 'Non possédé'}
                {:else if item.weeks != null}
                  {item.weeks === 0 ? 'Disponible cette semaine' : 'Rotation dans ' + item.weeks + (item.weeks === 1 ? ' semaine' : ' semaines')}
                {:else}
                  Manquant
                {/if}
              </span>
              {#if status === 'adapter' && item.owned !== true}
                <span class="incarnon-weapon-warning">{item.owned === false ? 'Arme de base manquante' : 'Possession de l’arme à confirmer'}</span>
              {/if}
              {#if item.evolution}
                <progress class="visually-hidden" aria-label={'Évolution de ' + item.name} max="5" value={item.evolution}></progress>
                <div class="incarnon-pips" aria-hidden="true" title={'Évolution ' + item.evolution + ' / 5'} data-incarnon-evolution={item.evolution}>
                  {#each [1, 2, 3, 4, 5] as level (level)}<span class:filled={level <= item.evolution}></span>{/each}
                </div>
              {/if}
            </div>
          </article>
        {/each}
      </div>
    </section>
  {/each}
  {#if incarnonPages.some(group => group.total > limit)}<button class="more" onclick={() => { limit += 40; }}>Afficher plus d’armes</button>{/if}
  <dialog class="mastery-dialog" aria-labelledby="incarnon-detail-title" bind:this={incarnonDialog}
    oncancel={(event) => { event.preventDefault(); closeIncarnon(); }} onclose={restoreIncarnonFocus}>
  {#if selectedIncarnon}
    <header class="mastery-dialog-header">
      <div class="dialog-art">{@render itemArt(selectedEquipment ?? selectedIncarnon)}</div>
      <h2 id="incarnon-detail-title" tabindex="-1" bind:this={incarnonDetailHeading}>{selectedEquipment?.name ?? selectedIncarnon.name}</h2>
      <button type="button" aria-label="Fermer la fiche" onclick={closeIncarnon}>×</button>
    </header>
    <div class="mastery-dialog-body">
      <p>{selectedIncarnon.owned === null ? 'Possession inconnue' : selectedIncarnon.owned ? 'Arme possédée' : 'Arme non possédée'}</p>
      {#if selectedIncarnon.kind === 'Genesis'}<p>Adaptateur Genesis pour la famille {selectedIncarnon.name}</p>{/if}
      {#if BigInt(selectedIncarnon.adapters) > 0n}<p>Adaptateurs ×{count.format(BigInt(selectedIncarnon.adapters))}</p>{/if}
      {#if selectedIncarnon.blueprint}<p>Schéma possédé</p>{/if}
      {#if selectedIncarnon.evolution != null}<p>Évolution {selectedIncarnon.evolution} / 5</p>{/if}
      {#if incarnonStatus(selectedIncarnon) === 'adapter' && selectedIncarnon.owned !== true}
        <p>{selectedIncarnon.owned === false ? 'Arme de base manquante' : 'Possession de l’arme à confirmer'}</p>
      {/if}
      {#if selectedIncarnon.installed_variants?.length}
        <h4>Adaptateur installé sur</h4>
        <ul>
          {#each selectedIncarnon.installed_variants as variant (variant.id)}
            <li>
              {#if collectionById.has(variant.id)}
                <button type="button" class="equipment-link" aria-pressed={detailId === variant.id} aria-disabled={busy}
                  onclick={() => showIncarnonVariant(variant.id)}>{variant.name}</button>
              {:else}{variant.name}{/if}
            </li>
          {/each}
        </ul>
      {/if}
      {#if selectedEquipment}
        {@render equipmentContent()}
      {:else}
        {#if linkError}<p class="notice" role="alert">{linkError}</p>{/if}
        <button type="button" onclick={() => openWiki(selectedIncarnon.name, selectedIncarnon.id)}>Ouvrir sur le Wiki</button>
      {/if}
    </div>
  {/if}
  </dialog>
{/if}

  {#if selectedEquipment && tab !== 'Incarnon'}
    <WorldItemDialog item={selectedEquipment} {names} {onSources} onClose={closeEquipment} tradeSet={selectedSet}
      detailRevision={data?.source_revision}>
      {#snippet itemActions()}
        <button type="button" aria-pressed={pins.includes(selectedEquipment.id)} onclick={() => togglePin(selectedEquipment.id)}>Épingler</button>
      {/snippet}
      {#snippet itemDetails()}
        {#if selectedRelicRoute}{@render roadmapRelicParts(selectedRelicRoute)}{/if}
        {#if selectedPlatinumRoute}{@render roadmapQuote(selectedPlatinumRoute)}{/if}
        <details open={selectedShardCopies.length > 0}>
          <summary>Progression et fabrication</summary>
          {@render equipmentContent(true)}
        </details>
      {/snippet}
    </WorldItemDialog>
  {/if}

  {#snippet equipmentContent(sharedPanel = false)}
      <p>{selectedEquipment.category} · {equipmentDetail?.owned != null ? count.format(BigInt(equipmentDetail.owned)) + ' en stock' :
        selectedEquipment.owned === true ? 'Équipement possédé · quantité inconnue' : 'Quantité en stock inconnue'}</p>
      <p>{selectedEquipment.mastered ? 'Maîtrisé' : selectedEquipment.gilding ? 'À dorer' :
        selectedEquipment.remaining_xp != null ? count.format(selectedEquipment.remaining_xp) + ' XP de maîtrise restants' : 'Progression restante inconnue'}</p>
      {#if selectedEquipment.subsumed != null}<p>Helminth · {selectedEquipment.subsumed ? 'Absorbé' : 'À absorber'}</p>{/if}
      {#if selectedEquipment.vaulted != null}<p>Voûte · {selectedEquipment.vaulted ? 'En voûte' : 'Hors voûte'} · Catalogue WFCD</p>{/if}
      {@render rankRequirement(selectedEquipment.mastery_required)}
      {#if selectedShardCopies.length}
        <h3>Éclats implantés</h3>
        <div class="completion-groups">
          {#each selectedShardCopies as copy, copyIndex}
            <section>
              <h4>Exemplaire {copyIndex + 1}</h4>
              <ol>
                {#each copy.slots as slot}
                  <li>{slot ? shardLabel(slot.kind, slot.tauforged) : 'Emplacement vide'}
                    {#if slot?.effect} · {slot.effect}{/if}</li>
                {/each}
                {#each { length: Math.max(0, 5 - copy.slots.length) } as _}<li>Emplacement vide</li>{/each}
              </ol>
            </section>
          {/each}
        </div>
      {/if}
      {#if !sharedPanel}
      <button type="button" onclick={() => openWiki(selectedEquipment.name, selectedEquipment.id)}>Ouvrir sur le Wiki</button>
      <button type="button" onclick={() => openMarket(selectedEquipment.id)}>Ouvrir sur warframe.market</button>
      <button type="button" aria-pressed={pins.includes(selectedEquipment.id)} onclick={() => togglePin(selectedEquipment.id)}>Épingler</button>
      {/if}
      {#if linkError}<p class="notice" role="alert">{linkError}</p>{/if}
      {#if !equipmentDetail?.recipes_loaded || !acquisitionsLoaded}
        <button type="button" disabled={busy} onclick={() => refresh(false, true, true)}>Charger recettes et sources</button>
      {/if}
      {#if data?.catalog_warning}<p class="notice" role="status">{data.catalog_warning}</p>{/if}
      {#if equipmentDetail?.sources}
        {@const sources = equipmentDetail.sources}
        {#if sources.market}<p>Schéma au Marché du jeu · {sources.market_credits == null ? 'Prix inconnu' : count.format(sources.market_credits) + ' crédits'}</p>{/if}
        {@render dojoResearch(sources.dojo ? sources.dojo_credits : selectedEquipment.dojo_research)}
      {:else}
        {@render dojoResearch(selectedEquipment.dojo_research)}
      {/if}
      {#if equipmentDetail?.recipes_loaded && !equipmentDetail.recipes.length}<p>Aucune recette dans le catalogue chargé.</p>{/if}
      {#each equipmentDetail?.recipes ?? [] as recipe (recipe.blueprint)}
        <details>
          <summary>{recipe.blueprint_name}{recipe.reusable ? ' · Réutilisable' : ''}</summary>
          <p>Fabrication · {recipe.credits == null ? 'Coût inconnu' : count.format(BigInt(recipe.credits)) + ' crédits'}
            {#if recipe.pending && BigInt(recipe.pending) > 0n} · {count.format(BigInt(recipe.pending))} en fonderie{/if}
          </p>
          {#if !sharedPanel}
          <ul class="objective-list">
            {#each recipe.materials as item}
              <li><div><strong>{item.name}</strong><p>{count.format(BigInt(item.needed))} requis ·
                {item.available == null ? 'Stock inconnu' : count.format(BigInt(item.available)) + ' disponibles'}</p></div>
                <button type="button" onclick={() => showMaterialSources(item)} aria-label={'Sources · ' + item.name}>Sources</button></li>
            {/each}
          </ul>
          {/if}
        </details>
      {/each}
  {/snippet}
  {#if partDetail}
    <MasteryComponentDialog part={partDetail.part} parent={partDetail.parent}
      stateLabel={componentStateLabels[partDetail.part.state]} onSources={showMaterialSources} onClose={closeComponent} />
  {/if}
</div>

{#snippet roadmapRelicParts(item)}
  {#if item.parts.length}
    <h3>Pièces à obtenir avec les reliques</h3>
    <ul>{#each item.parts as part (part.id)}
      <li>{part.name} · ×{count.format(part.missing)}</li>
    {/each}</ul>
  {/if}
{/snippet}

{#snippet roadmapQuote(item)}
  {@const requiresWeapons = item.parts.some(part => part.outside_set)}
  {#if requiresWeapons}
    <p>Les armes requises sont vendues en ensembles séparés. Leurs ressources de fabrication restent à vérifier.</p>
  {/if}
  {#if item.resources?.length}
    <p>À récolter · {item.resources.map(part => part.name + ' × ' + count.format(part.missing)).join(' · ')}</p>
  {/if}
  <p role="status">{item.estimate ? 'Estimation · ' + platinumNumber.format(item.estimate.cost) + ' platines' : 'Estimation indisponible'}</p>
  {#if item.parts.length}
    <details>
      <summary>Prix des pièces</summary>
      <ul>{#each item.parts as part (part.id)}
        <li>{part.name} · ×{count.format(part.missing)} · {platinumQuotes.get(part.id) != null
          ? platinumNumber.format(platinumQuotes.get(part.id)) + (part.outside_set ? ' platines par ensemble prérequis' : ' platines par pièce')
          : platinumQuotes.has(part.id) ? 'Sans cotation' : 'À coter'}</li>
      {/each}</ul>
      {#if platinumQuotes.get(item.id) != null && item.parts.some(part => !part.outside_set)}
        <p>{requiresWeapons ? 'Ensemble hors prérequis' : 'Ensemble complet'} · {platinumNumber.format(platinumQuotes.get(item.id))} platines</p>
      {/if}
    </details>
  {/if}
  <button type="button" class="roadmap-quote" aria-disabled={platinumBusy} onclick={() => quotePlatinum(selectMasteryQuoteIds([item], new Map()))}>Coter <span class="visually-hidden">{item.name}</span></button>
  {#if platinumWarning && detailId}<p class="notice" role="status">{platinumWarning}</p>{/if}
{/snippet}

{#snippet gridSpacer(height)}
  {#if height != null}<li class="collection-spacer" data-grid-spacer role="presentation" aria-hidden="true" style:block-size={`${height}px`}></li>{/if}
{/snippet}

<style>
  /* Electron MasteryView, MasteryBreakdownRow and SummaryStrip (WFHelper, MIT). */
  .mastery-view {
    --mastery-display: var(--electron-display, "Rajdhani", "Segoe UI", sans-serif);
    --mastery-secondary: var(--muted);
    --mastery-blue: var(--electron-blue, light-dark(#255e94, #60a5fa));
    --mastery-danger: var(--electron-danger, light-dark(#9e3232, #f87171));
    --mastery-base: light-dark(#f8f8fa, #0a0e17);
    --mastery-track: light-dark(rgb(0 0 0 / .08), rgb(255 255 255 / .05));
    --mastery-gutter: clamp(1rem, 2.4vw, 1.75rem);
  }
  .mastery-collection-scroll {
    block-size: calc(100dvh - var(--statusbar-height) - 2 * clamp(1rem, 3vw, 2.4rem));
    overflow: auto;
    overscroll-behavior: contain;
  }
  .mastery-header { align-items: center; margin-block-end: 1rem; }
  .mastery-header h1 { font-family: var(--mastery-display); font-weight: 600; letter-spacing: .03em; }
  .mastery-header button { padding: .3rem .6rem; }
  .mastery-tabs { display: flex; flex-wrap: wrap; border-block-end: 1px solid var(--border); }
  .mastery-view > .mastery-tabs { margin-block-end: .75rem; }
  .mastery-tabs button {
    border: 0;
    border-block-end: 3px solid transparent;
    border-radius: 0;
    background: transparent;
    padding: .5rem 1rem;
    margin-block-end: -1px;
    color: var(--mastery-secondary);
    font: 500 max(14px, 1rem)/1.5 "Segoe UI", system-ui, sans-serif;
    white-space: nowrap;
    transition: color .15s, border-color .15s;
  }
  .mastery-tabs button[aria-pressed=true] { border-block-end-color: currentColor; color: inherit; }
  .mastery-tabs button:hover { color: inherit; }
  .mastery-overview { display: flex; align-items: center; gap: .875rem; margin-block-end: .875rem; }
  .mastery-ring { flex: 0 0 auto; }
  .mastery-ring svg { display: block; inline-size: 120px; block-size: 120px; }
  .ring-value { fill: currentColor; font: 700 22px var(--mastery-display); }
  .ring-caption { fill: var(--muted); font: 600 12px "Segoe UI", sans-serif; text-transform: uppercase; }
  .mastery-panel { border: 1px solid var(--border); border-radius: .62rem; background: var(--panel); min-inline-size: 0; }
  .summary-panel { inline-size: fit-content; max-inline-size: 100%; padding: 1.25rem 1.75rem; }
  .mastery-metrics { display: flex; flex-wrap: wrap; gap: 1rem 0; overflow: hidden; margin: 0; }
  .mastery-metrics > div { position: relative; display: flex; flex-wrap: wrap; align-items: center; gap: .25rem 1rem; min-inline-size: 0; max-inline-size: 100%; padding-inline: 1.5rem; }
  .mastery-metrics > div::before { content: ''; position: absolute; inset-block: 0; inset-inline-start: -1px; border-inline-start: 1px solid var(--border); }
  .mastery-metrics .metric-label { color: var(--mastery-secondary); font-size: 1.5rem; font-weight: 600; }
  .mastery-metrics .metric-value { margin: 0; font: 700 3rem/1 var(--mastery-display); white-space: nowrap; }
  .metric-mastered .metric-value { color: var(--success); }
  .metric-progress .metric-value { color: var(--warning); }
  .metric-missing .metric-value { color: var(--mastery-danger); }
  .metric-rank .metric-subtext { flex-basis: 100%; color: var(--success); font-size: 1.125rem; font-weight: 600; }
  .breakdown-region { position: relative; margin-block-end: .85rem; }
  .mastery-section-title { display: flex; align-items: center; gap: .4rem; inline-size: fit-content; min-block-size: 1.75rem; cursor: pointer; list-style: none; font: 700 max(14px, 1rem)/1.35 var(--mastery-display); letter-spacing: .04em; }
  .mastery-section-title::before { content: ''; display: inline-block; flex: 0 0 auto; inline-size: .73rem; block-size: .73rem; background: var(--muted); clip-path: polygon(18% 25%, 82% 25%, 50% 75%); transform: rotate(-90deg); transition: transform .15s ease; }
  details[open] > .mastery-section-title::before { transform: none; }
  .mastery-section-title::-webkit-details-marker { display: none; }
  .mastery-breakdown > summary { max-inline-size: calc(100% - 9rem); }
  .breakdown-options { position: absolute; inset-block-start: 0; inset-inline-end: 0; display: flex; gap: .25rem; }
  .breakdown-options button, .collection-filter-row > button { padding: .25rem .55rem; font-size: var(--type-small); }
  .breakdown-panel { display: grid; align-content: start; gap: 1rem .75rem; grid-template-columns: repeat(auto-fit, minmax(min(100%, 6.5rem), 1fr)); margin-block-start: .55rem; padding: 1rem; }
  .breakdown-panel.intrinsics:not(.category-bars) { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .breakdown-panel.category-bars { grid-template-columns: minmax(0, 1fr) auto; gap: .5rem .75rem; padding: .625rem; }
  .breakdown-title { grid-column: 1 / -1; color: var(--mastery-secondary); font-size: max(14px, 1rem); }
  .breakdown-pairs { display: grid; gap: 0 .5rem; margin-block-start: .25rem; }
  .mastery-archon { margin-block-end: 1.4rem; }
  .mastery-archon summary { margin-block-end: .55rem; }
  .mastery-archon summary::before { inline-size: .95lh; block-size: .95lh; }
  .shard-panel {
    --shard-border: light-dark(var(--border), rgb(255 255 255 / .12));
    display: grid; gap: .5rem; padding: .625rem;
    color: light-dark(var(--muted), #8d9ab3); font-size: var(--type-small); line-height: 1rem;
  }
  .shard-overview, .shard-holders { display: flex; flex-wrap: wrap; align-items: baseline; gap: .25rem .5rem; }
  .shard-overview { column-gap: .75rem; }
  .shard-overview strong { font: 600 max(12px, .875rem)/1.25rem var(--mastery-display); color: var(--muted); }
  .shard-stock { display: grid; grid-template-columns: auto minmax(96px, 150px) auto minmax(0, 1fr); align-items: start; gap: .5rem; }
  .shard-stock > span { color: var(--muted); }
  .shard-stock strong { font: 700 max(12px, .875rem)/1.25rem var(--mastery-display); font-variant-numeric: tabular-nums; color: light-dark(#232937, #e8e4dc); }
  .shard-stock:not(:last-child) { padding-block-end: .375rem; border-block-end: 1px dashed var(--shard-border); }
  .shard-holders > span:first-child { white-space: nowrap; }
  .shard-holders button {
    padding: 0 .375rem; border: 1px solid var(--shard-border); border-radius: .28rem;
    color: var(--muted); background: transparent; font-size: var(--type-caption); line-height: 1.35;
    transition: color .15s, border-color .15s;
  }
  .shard-holders button:hover { color: var(--accent); border-color: var(--accent); }
  .card-shards { position: absolute; inset-block-end: .375rem; inset-inline-start: .375rem; display: grid; gap: .125rem; }
  .card-shard-copy { display: flex; align-items: center; gap: 5px; }
  .shard-pip { display: inline-flex; flex: none; }
  .shard-pip :global(img) { filter: drop-shadow(0 0 1px rgb(10 14 23 / .85)); }
  .shard-pip:not(:has(:global(img))) {
    inline-size: 16px; block-size: 16px; border-radius: 50%;
    background: color-mix(in oklab, var(--shard-hue, var(--muted)) 72%, transparent);
    border: 1px solid color-mix(in oklab, var(--shard-hue, var(--muted)) 55%, transparent);
    box-shadow: 0 0 0 1px rgb(10 14 23 / .4);
  }
  .shard-pip[data-archon-tau=true]:not(:has(:global(img))) {
    inline-size: 15px; block-size: 15px; border-radius: 1px; transform: rotate(45deg);
    background: var(--shard-hue, var(--muted)); border-color: color-mix(in oklab, var(--shard-hue, white) 45%, white);
  }
  .shard-pip[data-kind=unknown]:not(:has(:global(img))) {
    background: var(--muted); border-color: color-mix(in oklab, var(--muted) 60%, white);
  }
  .shard-pip[data-kind=crimson] { --shard-hue: #e2465b; }
  .shard-pip[data-kind=amber] { --shard-hue: #e8a63a; }
  .shard-pip[data-kind=azure] { --shard-hue: #3f9ee0; }
  .shard-pip[data-kind=emerald] { --shard-hue: #3fc489; }
  .shard-pip[data-kind=topaz] { --shard-hue: #ef8a3c; }
  .shard-pip[data-kind=violet] { --shard-hue: #a271e6; }
  @media (min-width: 640px) {
    .breakdown-panel.category-bars { grid-template-columns: minmax(6rem, 12rem) auto minmax(60px, 1fr); }
    .breakdown-pairs .category-bars { grid-template-columns: minmax(6rem, 11rem) auto minmax(60px, 1fr); }
  }
  @media (min-width: 1150px) { .breakdown-pairs { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  @media (max-width: 510px) {
    .mastery-overview { flex-wrap: wrap; }
    .summary-panel { padding: .9rem; }
    .mastery-metrics > div { padding-inline: .75rem; }
    .mastery-metrics .metric-label { font-size: 1.1rem; }
    .mastery-metrics .metric-value { font-size: 2rem; }
    .shard-stock { grid-template-columns: auto minmax(0, 1fr) auto; }
    .shard-holders { grid-column: 2 / -1; }
  }

  .collection-controls {
    position: sticky;
    inset-block-start: 0;
    z-index: 15;
    display: grid;
    gap: .5rem;
    margin: 0 calc(-1 * var(--mastery-gutter)) .75rem;
    padding: .5rem var(--mastery-gutter) 0;
    background: var(--mastery-base);
  }
  .collection-filter-row { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem .625rem; }
  .collection-filter-row label, .collection-filter-row > div.advanced-filter, .collection-sort { display: inline-flex; min-inline-size: 0; max-inline-size: 100%; align-items: center; gap: .35rem; }
  .collection-filter-row label, .collection-filter-row > div.advanced-filter { color: var(--mastery-secondary); font-size: var(--type-small); }
  .collection-filter-row select { min-inline-size: 0; padding: .24rem .4rem; }
  .collection-filter-row button, .collection-filter-row select { border-radius: .42rem; }
  .collection-filter-row button svg { display: block; inline-size: 14px; block-size: 14px; }
  .collection-sort { gap: .2rem; }
  .collection-sort button { padding: .35rem; }
  .collection-controls:not(.filters-expanded) .advanced-filter { display: none; }
  .collection-search { position: relative; flex: 0 1 11.5rem; min-inline-size: 8rem; }
  .collection-search input { inline-size: 100%; padding: .33rem 1.5rem .33rem 1.85rem; font-size: max(12px, .875rem); border-radius: .42rem; }
  .collection-search input::-webkit-search-cancel-button { display: none; }
  .collection-search > svg { position: absolute; inset-inline-start: .55rem; inset-block-start: 50%; translate: 0 -50%; inline-size: .9rem; block-size: .9rem; color: var(--muted); pointer-events: none; }
  .collection-search button { position: absolute; inset-inline-end: .3rem; inset-block-start: 50%; translate: 0 -50%; background: transparent; padding: 0 .2rem; border: 0; }
  @media (max-height: 570px) { .collection-controls { position: static; } }

  .collection-cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr)); gap: .75rem; list-style: none; padding: 0; margin: 0; }
  .collection-spacer { grid-column: 1 / -1; overflow-anchor: none; }
  .component-dots { display: flex; flex-wrap: wrap; gap: .25rem; margin-block-start: .375rem; }
  .component-dot {
    --part-tone: var(--muted);
    position: relative;
    z-index: 1;
    inline-size: .375rem;
    block-size: .375rem;
    padding: 0;
    border: 1px solid color-mix(in oklab, var(--part-tone) 60%, transparent);
    border-radius: 50%;
    background: color-mix(in oklab, var(--part-tone) 65%, transparent);
  }
  .component-dot[data-part-state=owned] { --part-tone: var(--success); }
  .component-dot[data-part-state=missing] { --part-tone: var(--mastery-danger); }
  .component-dot:is([data-part-state=building], [data-part-state=blueprint]) { --part-tone: var(--warning); }
  @media (max-width: 800px) { .collection-cards { grid-template-columns: repeat(auto-fill, minmax(min(100%, 160px), 1fr)); } }
  .collection-card { position: relative; min-inline-size: 0; border: 1px solid var(--border); border-radius: .62rem; overflow: hidden; background: var(--panel); transition: border-color .12s, background-color .12s; }
  .collection-card.mastered { border-color: color-mix(in oklab, var(--success) 25%, transparent); }
  .collection-card.progressing { border-color: color-mix(in oklab, var(--warning) 25%, transparent); }
  .mastery-sets .collection-card { border-color: color-mix(in oklab, var(--mastery-blue) 25%, transparent); }
  .collection-card.missing { opacity: .6; }
  .collection-card:hover { border-color: color-mix(in oklab, var(--accent) 25%, transparent); background: var(--control); }
  .collection-card:has(.card-trigger:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .collection-art { position: relative; display: flex; align-items: center; justify-content: center; block-size: 120px; padding: .6rem; border-block-end: 1px solid var(--border); background: light-dark(var(--control), color-mix(in oklab, var(--panel) 65%, black)); }
  .collection-art > :global(img), .dialog-art > :global(img) { max-inline-size: 96px; max-block-size: 96px; }
  .art-placeholder { inline-size: 3rem; block-size: 3rem; color: var(--muted); opacity: .3; }
  :is(.collection-art, .dialog-art):has(> :global(img)) .art-placeholder { display: none; }
  .collection-card-body { display: flex; flex-direction: column; gap: .2rem; min-inline-size: 0; padding: .62rem .68rem; }
  .collection-card .card-trigger { background: transparent; padding: 0; color: inherit; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font: 600 max(12px, .9rem)/1.5 var(--mastery-display); }
  .card-trigger::after { content: ''; position: absolute; inset: 0; }
  .card-trigger:focus-visible { outline: none; }
  .collection-type, .collection-rank-text { font-size: var(--type-small); color: var(--mastery-secondary); }
  .collection-state { position: absolute; inset-block-end: .375rem; inset-inline-end: .375rem; inline-size: .375rem; block-size: .375rem; border-radius: 50%; background: var(--muted); box-shadow: 0 0 0 2px rgb(0 0 0 / .38); pointer-events: none; }
  .mastered .collection-state { background: var(--success); }
  .progressing .collection-state { background: var(--warning); }
  .missing .collection-state { background: var(--mastery-danger); }
  .collection-rank { display: block; inline-size: 100%; block-size: .28rem; margin-block-start: .2rem; border-radius: 999px; background: var(--mastery-track); }
  .collection-rank rect { fill: var(--warning); }
  .mastered .collection-rank rect { fill: var(--success); }
  .card-pin { position: absolute; z-index: 1; inset-block-start: .375rem; inset-inline-end: .375rem; display: grid; place-items: center; inline-size: 1.5rem; block-size: 1.5rem; padding: 0; border-radius: .28rem; color: var(--muted); background: color-mix(in oklab, var(--mastery-base) 35%, transparent); opacity: 0; transition: opacity .1s, color .1s, border-color .1s; }
  .card-pin svg { inline-size: .875rem; block-size: .875rem; }
  .collection-card:hover .card-pin, .card-pin:focus-visible, .card-pin[aria-pressed=true] { opacity: 1; }
  .card-pin[aria-pressed=true] { border-color: var(--accent); color: var(--accent); background: color-mix(in oklab, var(--mastery-base) 35%, transparent); }
  .vault-badge, .set-tally { position: absolute; font-family: var(--mastery-display); font-weight: 700; }
  .vault-badge { inset-block-start: .4rem; inset-inline-start: .4rem; padding: .12rem .42rem; border: 1px solid color-mix(in oklab, var(--mastery-danger) 65%, transparent); border-radius: 999px; color: var(--mastery-danger); background: color-mix(in oklab, var(--mastery-danger) 12%, transparent); font-size: var(--type-caption); letter-spacing: .04em; }
  .set-tally { inset-block-end: .375rem; inset-inline-end: .5rem; color: var(--mastery-blue); }
  .collection-badges { display: flex; flex-wrap: wrap; gap: .25rem; margin-block-start: .25rem; }
  .collection-badges:empty { display: none; }
  .mastery-badge { --badge-tone: var(--accent); display: inline-flex; align-items: center; padding: .02rem .3rem; border: 1px solid color-mix(in oklab, var(--badge-tone) 40%, transparent); border-radius: .28rem; color: var(--badge-tone); background: color-mix(in oklab, var(--badge-tone) 14%, transparent); font: 700 var(--type-caption)/1.3 var(--mastery-display); letter-spacing: .03em; text-transform: uppercase; }
  .mastery-badge.building { --badge-tone: var(--warning); }
  .mastery-badge.ready { --badge-tone: var(--success); }
  .mastery-badge.info { --badge-tone: var(--mastery-blue); }
  .collection-empty { padding: 2rem 1rem; text-align: center; }
  @media (hover: none) { .card-pin { opacity: 1; } }
  @media (prefers-reduced-motion: reduce) {
    .mastery-tabs button, .mastery-section-title::before, .card-pin, .collection-card { transition: none; }
  }

  .mastery-dialog { padding: 0; inline-size: min(840px, calc(100vw - 2rem)); max-block-size: min(85dvh, 960px); border: 1px solid var(--border); border-radius: .75rem; background: var(--panel); color: inherit; }
  .mastery-dialog::backdrop { background: rgb(0 0 0 / .6); }
  .mastery-dialog-header { display: flex; justify-content: flex-start; align-items: center; gap: 1rem; padding: 1rem; border-block-end: 1px solid var(--border); }
  .mastery-dialog-header h2 { font: 700 1.75rem var(--mastery-display); }
  .mastery-dialog-header > button { align-self: flex-start; margin-inline-start: auto; font-size: 1.4rem; line-height: 1; }
  .mastery-dialog-header span { color: var(--muted); }
  .dialog-art { flex: 0 0 auto; display: grid; place-items: center; inline-size: 108px; block-size: 108px; background: var(--control); border: 1px solid var(--border); border-radius: .42rem; }
  .mastery-dialog-body { padding: 1rem; }
  .mastery-dialog-header.codex-header { align-items: flex-start; gap: .75rem; border: 0; padding-block-end: 0; }
  .codex-header .codex-identity { flex: 1; min-inline-size: 0; overflow-wrap: anywhere; }
  .codex-header h2 { margin: 0; font-size: 1.45rem; }
  .codex-header h2:focus { outline: none; }
  .codex-header p { margin: .25rem 0 0; line-height: 1.3; font-size: max(12px, .88rem); }
  .codex-header > button { padding: .2rem; background: transparent; border: 0; font-size: var(--type-small); white-space: nowrap; color: var(--muted); }
  .codex-header > button:hover { color: var(--accent); }
  .codex-tags, .codex-planets { display: flex; flex-wrap: wrap; gap: .35rem; padding: 0; margin: .35rem 0 0; list-style: none; }
  .codex-tags span { padding: .15rem .4rem; border-radius: .25rem; font: 700 var(--type-caption) var(--mastery-display); text-transform: uppercase; background: var(--control); color: var(--accent); }
  .codex-tags span:first-child { color: var(--success); }
  .codex-planets li { border: 1px solid var(--border); border-radius: .35rem; padding: .1rem .375rem; color: var(--muted); font-size: var(--type-small); }
  .enemy-body { padding-block-start: .55rem; }
  .enemy-body .planet-label { margin: .25rem 0; text-transform: uppercase; font-size: var(--type-small); letter-spacing: .05em; }
  .enemy-body h3 { font-size: 1rem; }
  @media (max-width: 520px) {
    .codex-header .dialog-art { display: none; }
  }
  .mastery-dialog[aria-labelledby="codex-entry-heading"] { inline-size: min(41.33rem, calc(100vw - 2rem)); }
  .codex-drops table { inline-size: 100%; border-collapse: separate; border-spacing: 0; border: 1px solid var(--border); border-radius: .6rem; overflow: hidden; font-size: max(12px, .875rem); overflow-wrap: anywhere; }
  .codex-drops tr:last-child td { border-block-end: 0; }
  .codex-drops :is(th, td) { padding: .25rem .6rem; text-align: start; border-block-end: 1px solid var(--border); }
  .codex-drops td:nth-child(2) { color: var(--muted); }
  .codex-drops td:last-child { color: var(--muted); font-weight: 600; }
  .codex-drops td:is([data-rarity=Rare], [data-rarity=Legendary]) { color: var(--accent); }
  .codex-drops td[data-rarity=Common] { color: #be965e; }
  .codex-drops footer button { font-size: var(--type-small); padding: .4rem .65rem; }
  .codex-drops th { color: var(--muted); background: var(--control); font-size: var(--type-small); text-transform: uppercase; }
  .codex-drops :is(th, td):last-child { text-align: end; }
  .codex-drops strong { color: var(--accent); margin-inline-start: .35rem; white-space: nowrap; }
  .codex-drops footer { display: flex; align-items: center; gap: .5rem; flex-wrap: wrap; margin-block-start: .5rem; }
  .codex-drops button { margin-inline-start: auto; }
  .mastery-dialog-body h3 { margin-block: .9rem .35rem; font-family: var(--mastery-display); }
  .mastery-dialog-body details { margin-block: .75rem; }
  .mastery-dialog-body summary { cursor: pointer; }
  .mastery-stats { display: grid; gap: .5rem; margin-block: .75rem; }
  .route-stat { padding: .75rem; }
  .route-stat h3, .incarnon-group h3, .planner-group-heading { margin: 0; color: var(--muted); font: 700 var(--type-small) var(--mastery-display); letter-spacing: .06em; text-transform: uppercase; }
  .route-stat strong { display: block; font: 700 1.5rem/1.2 var(--mastery-display); overflow-wrap: anywhere; }
  .route-stat p { margin: .2rem 0 0; font-size: var(--type-small); }
  .route-stat.green strong { color: var(--success); }
  .route-stat.gold strong, .roadmap-tile-score strong { color: var(--accent); }
  .route-stat.blue strong, .roadmap-tile-score span { color: var(--mastery-blue); }
  /* Match the Electron MasteryRoadmap filter row and its wrapping (WFHelper, MIT). */
  .roadmap-controls { grid-template-columns: minmax(0, 1fr); }
  .roadmap-control-row { display: flex; flex-wrap: wrap; align-items: end; border-block-end: 1px solid var(--border); }
  .roadmap-controls .mastery-tabs { border: 0; }
  .roadmap-controls .mastery-tabs button { white-space: nowrap; }
  .roadmap-filter-row { inline-size: max-content; max-inline-size: 100%; justify-content: flex-end; gap: .5rem; margin-inline-start: auto; padding-block-end: .5rem; }
  .roadmap-filter-row .collection-search { flex: 0 1 auto; inline-size: 13.6875rem; min-inline-size: min(100%, 12rem); }
  .roadmap-filter-row input, .roadmap-filter-row select { block-size: 2.1rem; }
  .roadmap-filter-row input { padding-inline-start: 2.25rem; }
  .roadmap-filter-row .collection-search > svg { inset-inline-start: .75rem; opacity: .6; }
  .roadmap-filter-row .collection-search button { min-block-size: 24px; min-inline-size: 24px; }
  .roadmap-filter-row label { font: 500 var(--type-small) "Segoe UI", system-ui, sans-serif; letter-spacing: .03em; gap: .45rem; }
  .roadmap-filter-row select { min-inline-size: 8rem; padding-inline: .7rem; font: 400 max(12px, .875rem) "Barlow", "Segoe UI", sans-serif; letter-spacing: normal; }
  .roadmap-filter-row label:last-child select { min-inline-size: 10.5rem; }
  .roadmap-tiles { display: grid; align-items: start; gap: .5rem; padding: 0; }
  /* The Electron MasteryRoadmap cards reserve a 4rem square for artwork (WFHelper, MIT). */
  .roadmap-tile { position: relative; display: grid; grid-template-columns: 4rem minmax(0, 1fr) auto; gap: .75rem; align-items: center; padding: .625rem; }
  .roadmap-tile:hover, .roadmap-tile:focus-within { border-color: var(--accent); }
  .roadmap-tile:has(.card-trigger):hover { background: var(--control); }
  .roadmap-tile:has(.card-trigger:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .roadmap-art { inline-size: 4rem; block-size: 4rem; display: grid; place-items: center; border-radius: .42rem; background: var(--control); }
  .roadmap-art :global(img) { max-inline-size: 100%; max-block-size: 100%; }
  .roadmap-art:has(:global(img)) .art-placeholder { display: none; }
  .roadmap-tile .roadmap-art { overflow: hidden; }
  .roadmap-tile .roadmap-art :global(img) { inline-size: 100%; block-size: 100%; }
  .roadmap-tile-name { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; }
  .roadmap-tile-name > :is(button, strong) { padding: 0; font: 700 1rem/1.5 var(--mastery-display); color: inherit; overflow-wrap: anywhere; }
  .roadmap-tile-info p { margin: 0; color: var(--mastery-secondary); font-size: var(--type-small); line-height: 1.5; }
  .roadmap-tile-info .roadmap-tile-progress { margin-block-start: .25rem; }
  .roadmap-tile-info .route-relic-chance { color: var(--success); font-weight: 600; }
  .roadmap-tile-score { display: grid; justify-items: end; gap: .25rem; white-space: nowrap; }
  .roadmap-tile-score strong { font: 700 1rem/1.5 var(--mastery-display); }
  .roadmap-tile-score span { font-size: max(12px, .875rem); line-height: 1.25rem; font-weight: 600; }
  .roadmap-tile-score small { color: var(--muted); font-size: var(--type-caption); line-height: 1.5; }
  .roadmap-action { padding: .15rem .35rem; font-size: var(--type-small); }
  .roadmap-quote[aria-disabled=true] { opacity: .48; cursor: default; }
  .mastery-pills { display: flex; align-items: center; flex-wrap: wrap; gap: .25rem; }
  .mastery-pills button { padding: .35rem .65rem; font-size: var(--type-small); }
  /* Match the four status controls of Electron's IncarnonTracker (WFHelper, MIT). */
  .incarnon-toolbar { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .5rem; margin-block-end: .75rem; color: var(--mastery-secondary); font-size: max(12px, .875rem); }
  .incarnon-toolbar .mastery-pills { gap: .375rem; }
  .incarnon-toolbar .mastery-pills button { padding: .5rem .75rem; border-color: transparent; border-radius: .42rem; color: var(--mastery-secondary); font: 500 var(--type-small)/1.5 var(--mastery-display); letter-spacing: .03em; }
  .incarnon-toolbar .mastery-pills button:hover { border-color: var(--border); color: inherit; }
  .incarnon-toolbar .mastery-pills button[aria-pressed=true] { border-color: var(--accent); background: var(--nav-selected); color: var(--accent); }
  .incarnon-options { margin-block-end: .75rem; }
  .incarnon-options input { min-inline-size: 0; inline-size: 10rem; }
  .incarnon-group { margin-block-end: 1rem; }
  .incarnon-group h3 { margin-block-end: .5rem; }
  .incarnon-grid { display: grid; gap: .5rem; grid-template-columns: repeat(auto-fill, minmax(min(100%, 150px), 1fr)); }
  .incarnon-card .collection-art { block-size: 6rem; padding: .5rem; background: var(--control); }
  .incarnon-card .collection-art :global(img) { inline-size: auto; block-size: auto; max-block-size: 5rem; max-inline-size: 100%; }
  .incarnon-card .collection-state { box-shadow: none; }
  .incarnon-card.adapter { border-color: color-mix(in oklab, var(--mastery-blue) 30%, transparent); }
  .incarnon-card.adapter .collection-state { background: var(--mastery-blue); }
  .incarnon-unavailable { opacity: .7; }
  .incarnon-unavailable[data-incarnon-status=missing] .collection-state { background: var(--mastery-danger); opacity: .7; }
  .incarnon-adapter { position: absolute; inset-block-start: .375rem; inset-inline-start: .375rem; padding: 0 .25rem; border: 1px solid color-mix(in oklab, var(--mastery-blue) 40%, transparent); border-radius: .28rem; color: var(--mastery-blue); background: var(--mastery-base); font: 700 var(--type-small)/1rem var(--mastery-display); }
  .incarnon-weapon-warning { color: var(--warning); font-size: var(--type-small); }
  .incarnon-pips { display: flex; gap: .125rem; margin-block-start: .25rem; }
  .incarnon-pips span { flex: 1; block-size: .25rem; border-radius: 999px; background: var(--border); }
  .incarnon-pips .filled { background: var(--success); }
  .planner-toolbar { justify-content: space-between; margin-block: .75rem; }
  .planner-sort { display: flex; flex-wrap: wrap; align-items: center; justify-content: end; gap: .5rem; margin-inline-start: auto; font-size: var(--type-small); color: var(--muted); }
  .planner-sort :global(.eras) { gap: 0; margin: 0; border: 1px solid var(--border); border-radius: .42rem; }
  .planner-sort :global(.eras button) { border: 0; border-radius: 0; padding: .25rem .5rem; }
  .planner-sort :global(.eras button + button) { border-inline-start: 1px solid var(--border); }
  .planner-sort :global(.eras button[aria-pressed=true]) { background: var(--accent); color: var(--mastery-base); font-weight: 600; }
  .planner-empty svg { inline-size: 32px; block-size: 32px; color: var(--muted); }
  .objective-list.planner-goals { margin-block: .5rem .85rem; }
  /* Match the card sections and spacing of Electron's MasteryPlanner (WFHelper, MIT). */
  .objective-list .planner-tile { display: grid; grid-template-columns: minmax(0, 1fr); align-content: start; align-items: start; gap: .5rem; padding: .625rem; border-block-end: 1px solid var(--border); }
  .planner-card-heading { position: relative; display: grid; grid-template-columns: 4rem minmax(0, 1fr) auto; align-items: center; gap: .75rem; min-inline-size: 0; }
  .planner-card-heading.has-equipment .planner-card-title { padding-inline-end: 1.75rem; }
  .planner-card-heading .roadmap-art { inline-size: 4rem; block-size: 4rem; overflow: hidden; }
  .planner-card-heading .roadmap-art :global(img), .planner-part-art :global(img) { inline-size: 100%; block-size: 100%; }
  .planner-card-title > strong { display: block; font: 700 1rem/1.5 var(--mastery-display); }
  .planner-card-title > strong > span { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .planner-card-status { display: flex; align-items: center; flex-wrap: wrap; gap: .375rem; margin-block-start: .25rem; color: var(--muted); font-size: var(--type-small); }
  .planner-card-action { display: grid; place-items: center; inline-size: 1.5rem; block-size: 1.5rem; padding: 0; border-radius: .28rem; color: var(--muted); }
  .planner-card-action:hover { border-color: var(--accent); color: var(--accent); }
  .planner-card-action[aria-disabled=true] { opacity: .48; cursor: default; }
  .planner-card-action svg { inline-size: .875rem; block-size: .875rem; }
  .planner-open-item { position: absolute; inset-inline-end: 1.75rem; inset-block-start: 50%; translate: 0 -50%; }
  .planner-progress { --planner-progress-color: var(--accent); appearance: none; inline-size: 100%; block-size: .25rem; border: 0; border-radius: 999px; overflow: hidden; background: var(--mastery-track); accent-color: var(--planner-progress-color); }
  .planner-progress.ready { --planner-progress-color: var(--success); }
  .planner-progress::-webkit-progress-bar { background: var(--mastery-track); }
  .planner-progress::-webkit-progress-value { background: var(--planner-progress-color); }
  .planner-progress::-moz-progress-bar { background: var(--planner-progress-color); }
  .planner-card-section { display: grid; min-inline-size: 0; gap: .25rem; }
  .planner-card-section h4 { margin: 0; color: var(--muted); font: 600 var(--type-caption)/1.5 var(--mastery-display); letter-spacing: .06em; text-transform: uppercase; }
  .planner-parts-strip, .planner-material-controls, .planner-material-chips { display: flex; flex-wrap: wrap; align-items: start; gap: .375rem; min-inline-size: 0; }
  .planner-part { position: relative; display: grid; justify-items: center; align-content: start; gap: .25rem; inline-size: 6rem; max-inline-size: 100%; padding: .25rem; border: 1px solid transparent; border-radius: .42rem; background: transparent; color: var(--muted); font-size: var(--type-small); line-height: 1.25; text-align: center; overflow-wrap: anywhere; }
  .planner-part-art { display: grid; place-items: center; inline-size: 3.5rem; block-size: 3.5rem; overflow: hidden; }
  .planner-part-art:has(> :global(img)) .art-placeholder { display: none; }
  .planner-part-dot { position: absolute; inset-block-start: .25rem; inset-inline-end: .25rem; inline-size: .625rem; block-size: .625rem; border-radius: 50%; border: 1px solid color-mix(in oklab, var(--warning) 40%, transparent); background: var(--warning); }
  .planner-chip, .planner-material-details > summary { display: inline-flex; align-items: center; gap: .35rem; max-inline-size: min(100%, 15rem); padding: .1rem .4rem; border: 1px solid var(--border); border-radius: .28rem; font-size: var(--type-small); line-height: 1.5; }
  .planner-part.short, .planner-chip { border-color: color-mix(in oklab, var(--mastery-danger) 40%, transparent); background: color-mix(in oklab, var(--mastery-danger) 12%, transparent); }
  .planner-part:hover, .planner-chip:hover { border-color: var(--accent); }
  .planner-chip { position: relative; color: color-mix(in oklab, var(--mastery-danger) 88%, white); }
  .planner-chip dt { min-inline-size: 0; }
  .planner-chip-button { max-inline-size: 100%; padding: 0; border: 0; background: transparent; color: inherit; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .planner-chip-button::after { position: absolute; inset: 0; content: ''; }
  .planner-chip:has(:focus-visible) { outline: 2px solid var(--accent); outline-offset: 2px; }
  .planner-chip-button:focus-visible { outline: 0; }
  .planner-chip-ratio { margin: 0; color: light-dark(#232937, #e8e4dc); font-weight: 600; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .planner-material-preview { display: contents; }
  .planner-material-controls:has(> details[open]) .planner-material-preview { display: none; }
  .planner-tile .planner-card-section details, .planner-tile .planner-card-footer details { margin: 0; }
  .planner-material-details { font-size: var(--type-small); }
  .planner-material-details > summary { vertical-align: top; background: var(--control); color: var(--muted); cursor: pointer; }
  .planner-material-details > summary::after { content: attr(data-preview-label); }
  .planner-material-details[open] { flex-basis: 100%; }
  .planner-material-details[open] > summary::after { content: 'Afficher moins'; }
  .planner-material-chips { margin: .375rem 0 0; }
  .planner-material-chips > div { position: relative; min-inline-size: 0; max-inline-size: 100%; }
  @supports selector(details::details-content) {
    .planner-material-details[open],
    .planner-material-details[open]::details-content,
    .planner-material-details[open] .planner-material-chips { display: contents; }
    .planner-material-details[open] > summary { order: 1; }
  }
  .planner-card-footer { display: flex; flex-wrap: wrap; align-items: baseline; gap: .375rem .75rem; color: var(--muted); font-size: var(--type-small); }
  .planner-card-footer:empty { display: none; }
  .planner-direct-details { max-inline-size: 100%; }
  .planner-direct-details summary { cursor: pointer; }
  .planner-direct-details .objective-parts dt { min-inline-size: 0; }
  .planner-direct-details button { overflow-wrap: anywhere; }
  /* Coverage cards follow MasteryPlanner in the Electron reference (WFHelper, MIT). */
  .planner-materials { display: grid; gap: .5rem; padding: .75rem; margin-block: .75rem; }
  .planner-materials-heading, .planner-materials-controls { display: flex; flex-wrap: wrap; gap: .5rem; align-items: center; }
  .planner-materials-heading { justify-content: space-between; }
  .planner-materials-heading h3 { margin: 0; color: var(--mastery-secondary); font: 600 max(12px, .875rem) var(--mastery-display); }
  .planner-materials-controls, .planner-material-empty { color: var(--muted); font-size: var(--type-small); }
  .planner-materials-controls button { border-radius: .25rem; padding: .125rem .375rem; line-height: 1rem; }
  .planner-material-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 270px), 1fr)); gap: .5rem; margin: 0; padding: 0; list-style: none; }
  .planner-material { position: relative; display: flex; align-items: center; gap: .5rem; min-inline-size: 0; overflow: hidden; border: 1px solid var(--border); border-radius: .375rem; background: var(--control); padding: .375rem .5rem; font-size: var(--type-small); }
  .planner-material > :not(.planner-material-fill, .visually-hidden) { position: relative; }
  .planner-material-fill { position: absolute; inset: 0 auto 0 0; background: color-mix(in oklab, var(--warning) 26%, transparent); }
  .planner-material.covered .planner-material-fill { background: color-mix(in oklab, var(--success) 26%, transparent); }
  .planner-material img { inline-size: 1rem; block-size: 1rem; flex: none; object-fit: contain; }
  .planner-material-label { flex: 1; min-inline-size: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button.planner-material-label { border: 0; background: none; padding: 0; text-align: start; }
  button.planner-material-label:hover, button.planner-material-label:focus-visible { color: var(--accent); text-decoration: underline; }
  .planner-material-amount, .planner-material-coverage { border-radius: .25rem; padding: .125rem .25rem; background: color-mix(in oklab, var(--mastery-base) 55%, transparent); text-align: end; line-height: 1.25; font-variant-numeric: tabular-nums; }
  .planner-material-amount { inline-size: min(6.25rem, 48%); flex: none; overflow-wrap: anywhere; }
  .planner-material-coverage { inline-size: 2.75rem; flex: none; font-family: var(--mastery-display); }
  .planner-material-empty { margin: 0; }
  .codex-section { position: relative; }
  .codex-toolbar { margin-block: .65rem; }
  .codex-toolbar .collection-search { flex-basis: 15rem; }
  .codex-toolbar-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; margin-inline-start: auto; }
  .codex-toolbar-actions > span, .codex-quiet { color: var(--mastery-secondary); font-size: var(--type-small); }
  .codex-toolbar-actions button, .codex-sources button { padding: .3rem .55rem; font-size: var(--type-small); }
  .codex-sources { margin-block: .5rem; color: var(--mastery-secondary); font-size: var(--type-small); }
  .codex-sources > summary { cursor: pointer; }
  .codex-sources[open] { padding: .5rem .7rem; border: 1px solid var(--border); border-radius: .4rem; }
  .codex-factions { margin-block: .65rem; }
  .codex-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .5rem; margin-block: .55rem; }
  .codex-card { padding: 0; overflow: hidden; color: inherit; text-align: start; }
  .codex-card:hover { border-color: var(--accent); }
  .codex-art { position: relative; display: grid; place-items: center; block-size: 7rem; background: var(--control); }
  .codex-art :global(img) { inline-size: 100%; block-size: 100%; padding: .25rem; }
  .codex-art:has(:global(img)) .codex-placeholder { display: none; }
  .codex-placeholder { font: 700 1.875rem var(--mastery-display); color: var(--muted); }
  .codex-complete { position: absolute; inset-block-start: .25rem; inset-inline-end: .25rem; color: var(--success); background: color-mix(in oklab, var(--success) 15%, transparent); border-radius: .28rem; padding: 0 .375rem; }
  .codex-body { display: grid; gap: .125rem; padding: .375rem .5rem; border-block-start: 1px solid var(--border); font-size: var(--type-small); }
  .codex-body strong { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; text-transform: uppercase; letter-spacing: .025em; }
  .codex-body > span { color: var(--muted); }
  .codex-body > span.complete { color: var(--success); }
  @media (min-width: 640px) { .codex-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  @media (min-width: 768px) { .codex-grid { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  @media (min-width: 1024px) { .codex-grid { grid-template-columns: repeat(5, minmax(0, 1fr)); } }
  @media (min-width: 1536px) { .codex-grid { grid-template-columns: repeat(6, minmax(0, 1fr)); } }
  @media (min-width: 900px) {
    .mastery-stats, .roadmap-tiles { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  @media (min-width: 1400px) {
    .mastery-stats { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  }
  @media (max-width: 450px) {
    .roadmap-tile { grid-template-columns: 3rem minmax(0, 1fr); }
    .roadmap-art { inline-size: 3rem; block-size: 3rem; }
    .roadmap-tile-score { grid-column: 2; justify-items: start; }
  }
  .rank-locked { color: var(--warning, var(--accent)); font-weight: 600; }
  .codex-credit { color: var(--muted); }
  .equipment-link { background: transparent; padding: 0 .2rem; border: 0; color: var(--accent); text-align: start; }
  :is(.equipment-link, .codex-section button)[aria-disabled=true] { opacity: .48; cursor: default; }
  .acquisition-details { margin-block: 1rem; }
  .acquisition-details summary { cursor: pointer; margin-block-end: .6rem; }
  .completion-groups { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr)); gap: 1rem; align-items: start; }
  .mastery-upgrade { display: block; color: var(--muted); font-size: .85em; }
  .mastery-completed { flex-wrap: wrap; }
  .mastery-completed p:empty { margin: 0; }
  .mastery-table { overflow: auto; }
  .mastery-table table { min-inline-size: 46rem; }
  .pin { padding: .2rem .4rem; min-block-size: 24px; color: var(--accent); }
  .pin-filter { align-self: end; display: flex; align-items: center; gap: .35rem; padding: .6rem 0; }
  .roadmap-heading { display: flex; align-items: center; justify-content: space-between; gap: .75rem; margin-block: 1rem .5rem; }
  .roadmap-heading h2 { margin: 0; }
  .rotation { color: var(--accent); }
  .objective-list { padding: 0; list-style: none; }
  .objective-list li { display: flex; align-items: center; justify-content: space-between; gap: .75rem; padding: .65rem 0; border-bottom: 1px solid var(--border); }
  .objective-list p { margin: .2rem 0 0; color: var(--muted); }
  .objective-list details { margin-top: .35rem; }
  .objective-parts { margin: .35rem 0; }
  .objective-parts div { display: flex; justify-content: space-between; gap: .75rem; }
  .objective-parts dd { margin: 0; white-space: nowrap; }
  progress { accent-color: var(--accent); inline-size: min(100%, 24rem); }
  .visually-hidden { position: absolute; inline-size: 1px; block-size: 1px; overflow: hidden; clip-path: inset(50%); }
</style>
