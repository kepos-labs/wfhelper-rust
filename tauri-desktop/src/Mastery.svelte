<script>
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import RelicImage from './RelicImage.svelte';
  import SegmentedControl from './SegmentedControl.svelte';
  import { incarnonFilters, incarnonStatus, incarnonSummary, paginateIncarnonGroups, validIncarnonFilter } from './masteryIncarnon.js';
  import { mergeProfileScans, scanProgress, selectCodexRows } from './masteryCodex.js';
  import { matchesCollectionStatus, collectionQuoteBatch, foundryCollectionLabels, matchesEquipmentAvailability, matchesFoundryState, sortMasteryCollection, summarizeCollection, validCollectionPrice } from './masteryCollection.js';
  import { decodeMasteryPins, masteredPins, masteryPinKey, restoreMasteryPins, toggleMasteryPin } from './masteryPins.js';
  import { rankMasteryPlatinum, selectMasteryQuoteIds } from './masteryPlatinum.js';
  import { masteryProjection, sumMasteryXp } from './masteryProjection.js';
  import { groupMasteryObjectives, masteryObjectiveRows, selectObjectiveMaterials, validPlannerSort } from './masteryPlanner.js';
  import { roadmapRankRequirement, selectRoadmap, summarizeRoadmapRoute, validRoadmapMode } from './masteryRoadmap.js';
  import { watchMasteryInventory } from './masteryInventoryWatch.js';
  let { initialItem, initialTab = null, onSources } = $props();

  const views = ['Collection', 'Feuille de route', 'Objectifs', 'Codex', 'Incarnon'];
  const viewKey = 'wfhelper.mastery.view';
  const collectionFiltersKey = 'wfhelper.mastery.collection.filters';
  const collectionStatuses = ['all', 'mastered', 'progress', 'missing', 'owned', 'history', 'untracked', 'subsumed', 'not-subsumed', 'shards'];
  const incarnonFilterKey = 'wfhelper.mastery.incarnon.filter';
  const breakdownKey = 'wfhelper.mastery.breakdown';
  const plannerSortKey = 'wfhelper.mastery.planner.sort';
  const roadmapModeKey = 'wfhelper.mastery.roadmap.mode';
  const founderPreferenceKey = 'wfhelper.mastery.hide-founder';
  const goalLabels = {
    mastered: 'Maîtrisé', owned: 'Possédé', queued: 'Déjà en Fonderie',
    unavailable: 'Recette indisponible', materials: 'Composants ou schéma manquants',
    ready: 'Prêt à fabriquer',
  };
  const count = new Intl.NumberFormat('fr-FR');
  const masteryPercent = new Intl.NumberFormat('fr-FR', { style: 'percent', maximumFractionDigits: 1 });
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
  let easyCategory = $state('');
  let roadmapSort = $state('recommended');
  let relicCategory = $state('');
  let platinumCategory = $state('');
  let platinumSort = $state('efficiency');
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
  let detailHeading = $state(null);
  let detailTrigger;
  let linkError = $state('');
  let linkedId = $state(null);
  let completionOpen = $state(false);
  let breakdown = $state('bars');
  let collectionLayout = $state('cards');
  let incarnonFilter = $state('all');
  let incarnonRotation = $state.raw(null);
  let incarnonDetail = $state(null);
  let incarnonDetailHeading = $state(null);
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
  let codexDetailTrigger;
  let codexSort = $state('name');
  let codexImportError = $state('');
  let codexImportBusy = $state(false);
  let codexWarning = $state('');
  let codexPolling = false;
  let codexGeneration = 0;
  let disposed = false;
  const completionGroups = [
    { title: 'Carte céleste', rows: [
      ['Nœuds', 'nodes'], ['Jonctions', 'junctions'],
      ['Nœuds de la Route de l’Acier', 'steel_nodes'], ['Jonctions de la Route de l’Acier', 'steel_junctions']
    ] },
    { title: 'Inhérences', rows: [['Railjack', 'railjack'], ['Duviri', 'drifter']] },
  ];
  const shardColors = {
    crimson: 'Écarlate', amber: 'Ambre', azure: 'Azur',
    emerald: 'Émeraude', topaz: 'Topaze', violet: 'Violet',
  };
  const shardLabel = (kind, tauforged) => `${shardColors[kind] ?? 'Couleur inconnue'}${tauforged ? ' · Tauforgé' : ''}`;
  const codexFactions = {
    grineer: 'Grineer', corpus: 'Corpus', infestation: 'Infestation', orokin: 'Orokin', sentient: 'Sentients',
    narmer: 'Narmer', themurmur: 'Les Murmures', techrot: 'Techrot', scaldra: 'Scaldra', anarchs: 'Anarques',
    stalker: 'Stalker', unaffiliated: 'Sans faction', wildlife: 'Faune', objects: 'Objets', lore: 'Fragments',
    unknown: 'Faction inconnue',
  };
  const factionLabel = (id) => codexFactions[id] ?? id ?? 'Inconnue';
  const codexAvailable = $derived(mergeProfileScans(data?.codex?.rows ?? [], onlineCodex?.scans ?? codexProfile?.scans));
  const selectedCodex = $derived(codexAvailable.find(row => row.id === codexDetailId));
  const codexGroups = $derived.by(() => {
    const present = new Set(codexAvailable.map(row => row.faction ?? 'unknown'));
    return Object.keys(codexFactions).filter(faction => present.has(faction));
  });
  const codexRows = $derived(selectCodexRows(codexAvailable, { faction: family, filter, query, sort: codexSort }));
  const codexKnown = $derived(codexAvailable.filter(row => scanProgress(row) != null).length);
  const codexComplete = $derived(codexAvailable.filter(row => scanProgress(row) === 1).length);

  const match = (text) => fold(text ?? '').includes(fold(query.trim()));
  const categories = $derived([...new Set((data?.collection ?? []).map((row) => row.category))].sort(collator.compare));
  const collectionSummary = $derived(summarizeCollection(data?.collection ?? [], data?.source != null));
  const effectiveFoundryFilter = $derived(data?.foundry_states_available ? foundryFilter : 'all');
  const foundryStateById = $derived(new Map((data?.roadmap ?? [])
    .filter(row => row.foundry_state).map(row => [row.id, row.foundry_state])));
  const collection = $derived(sortMasteryCollection((data?.collection ?? []).filter((row) =>
    (!linkedId || linkedId === row.id) &&
    (!family || row.category === family) && (!pinnedOnly || pins.includes(row.id)) &&
    matchesEquipmentAvailability(row, primeFilter, vaultFilter) &&
    matchesFoundryState(foundryStateById.get(row.id), effectiveFoundryFilter, data?.foundry_states_available) &&
    (match(row.name) || match(row.id)) && (matchesCollectionStatus(row, filter, data?.mastery_history_available === true) ||
      (filter === 'subsumed' && row.subsumed === true) || (filter === 'not-subsumed' && row.subsumed === false) ||
      (filter === 'shards' && data?.archon_shards?.copies[row.id]?.length))), sort, undefined, platinumQuotes));
  const setCategory = 'incomplete-sets';
  const collectionById = $derived(new Map((data?.collection ?? []).map(row => [row.id, row])));
  const incompleteSets = $derived(sortMasteryCollection((data?.incomplete_sets ?? []).filter(set => {
    const equipment = collectionById.get(set.id);
    return (match(set.name) || set.parts.some(part => match(part.name))) &&
      (!pinnedOnly || pins.includes(set.id)) &&
      matchesEquipmentAvailability(set, primeFilter, vaultFilter) &&
      matchesFoundryState(foundryStateById.get(set.id), effectiveFoundryFilter, data?.foundry_states_available) &&
      (matchesCollectionStatus(equipment, filter, data?.mastery_history_available === true) ||
        (filter === 'untracked' && !equipment));
  }), sort, collectionById, platinumQuotes));
  const collectionQuotes = $derived(family === setCategory ? incompleteSets : collection);
  const nextCollectionQuotes = $derived(collectionQuoteBatch(collectionQuotes, platinumQuotes));
  const visibleCollectionQuotes = $derived(collectionQuoteBatch(collectionQuotes.slice(0, limit), platinumQuotes, true));
  const easyCategories = $derived([...new Set((data?.roadmap ?? []).map(row => collectionById.get(row.id)?.category)
    .filter(Boolean))].sort(collator.compare));
  const suggestions = $derived(selectRoadmap((data?.roadmap ?? []).filter(row => match(row.name)),
    collectionById, easyCategory, roadmapSort));
  const relicCategories = $derived([...new Set((data?.relic_routes?.rows ?? []).map(row => row.category))].sort(collator.compare));
  const relicRecommendations = $derived(selectRoadmap((data?.relic_routes?.rows ?? []).filter(row =>
    match(row.name) || row.parts.some(part => match(part.name))), collectionById, relicCategory, roadmapSort));
  const platinumCategories = $derived([...new Set((data?.platinum_routes ?? []).map(row => row.category))].sort(collator.compare));
  const platinumRecommendations = $derived(rankMasteryPlatinum(
    (data?.platinum_routes ?? []).filter(row =>
      (!platinumCategory || row.category === platinumCategory) && (match(row.name) || row.parts.some(part => match(part.name)))),
    platinumQuotes, platinumSort,
  ));
  const platinumBatch = $derived(selectMasteryQuoteIds(platinumRecommendations, platinumQuotes));
  const acquisitions = $derived((data?.acquisitions ?? []).filter((row) =>
    match(row.name) && (acquisitionSource === 'all' || row.sources[acquisitionSource]))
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
  const cachedRelicRoutes = $derived(trustedAccount && roadmapRelicSnapshot && roadmapRelicSnapshot.revision === data?.source_revision
    ? roadmapRelicSnapshot.rows : null);
  const cachedPlatinumRoutes = $derived(trustedAccount && roadmapPlatinumSnapshot && roadmapPlatinumSnapshot.revision === data?.source_revision
    ? rankMasteryPlatinum(roadmapPlatinumSnapshot.rows, platinumQuotes, 'efficiency') : null);
  const easyXp = $derived(trustedAccount ? summarizeRoadmapRoute((data?.roadmap ?? []).map(item => ({
    xp: item.xp ?? collectionById.get(item.id)?.remaining_xp,
  }))) : null);
  const relicXp = $derived(summarizeRoadmapRoute(cachedRelicRoutes));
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
  const sharedMaterials = $derived(selectObjectiveMaterials(materialPlan?.requirements ?? [], showCoveredMaterials));
  const objectiveCredits = $derived(materialPlan?.credits);
  const partialCreditCost = $derived(BigInt(objectiveCredits?.unknown_builds ?? 0) > 0n);
  const creditRowVisible = $derived(objectiveCredits != null && (partialCreditCost
    || (BigInt(objectiveCredits.needed ?? 0) > 0n && (showCoveredMaterials
      || objectiveCredits.missing == null || BigInt(objectiveCredits.missing) > 0n))));
  const plannerGroups = $derived(groupMasteryObjectives(objectives, trustedAccount ? materialPlan?.goals : null, plannerSort));
  const selectedEquipment = $derived((data?.collection ?? []).find((row) => row.id === detailId));
  const equipmentDetail = $derived(data?.equipment_detail?.id === detailId ? data.equipment_detail : null);
  const selectedShardCopies = $derived(data?.archon_shards?.copies[detailId] ?? []);

  async function showEquipment(id, event, loadAcquisition = false) {
    if (busy) return;
    detailTrigger = event.currentTarget;
    linkError = '';
    detailId = id;
    await tick();
    detailHeading?.focus();
    if (loadAcquisition) await refresh(false, true, true);
    else await refresh();
  }

  function closeEquipment() {
    detailId = null;
    detailTrigger?.focus();
  }

  function chooseTab(name) {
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
    if (name === 'Objectifs' && pins.length) refresh(false, true);
    if (name === 'Collection' && family === setCategory && data?.incomplete_sets == null) refresh();
  }

  async function showCodexDetail(id, event) {
    if (busy) return;
    codexDetailTrigger = event.currentTarget;
    linkError = '';
    codexDetailId = id;
    await tick();
    codexDetailHeading?.focus();
    await refresh();
  }

  function closeCodexDetail() {
    codexDetailId = null;
    if (codexDetailTrigger?.isConnected && !codexDetailTrigger.disabled) codexDetailTrigger.focus();
    else codexHeading?.focus();
  }

  function choosePlannerSort(event) {
    plannerSort = validPlannerSort(event.currentTarget.value);
    try { localStorage.setItem(plannerSortKey, plannerSort); } catch {}
  }

  function chooseRoadmapMode(mode) {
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
    incarnonTrigger?.focus();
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

  async function openWiki(page) {
    linkError = '';
    try { await invoke('wiki_open_page', { page }); }
    catch (reason) { linkError = String(reason); }
  }

  async function openMarket(gameRef) {
    linkError = '';
    try { await invoke('market_open_item', { gameRef }); }
    catch (reason) { if (!disposed && detailId === gameRef) linkError = String(reason); }
  }

  function showMaterialSources(item) {
    onSources({ id: item.id, name: item.name, mode: 'item' });
  }

  function togglePin(id) {
    const next = toggleMasteryPin(savedPins, id, collectionById.get(id)?.mastered === true);
    if (!next) { pinError = 'La liste peut contenir jusqu’à 200 objectifs.'; return; }
    if (savePins(next) && tab === 'Objectifs' && pins.length) refresh(false, true);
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
      if (disposed) return false;
      data = !loadCompletion && previousCompletionError && !snapshot.completion?.nodes
        ? { ...snapshot, completion_error: previousCompletionError } : snapshot;
      if (roadmapRelicSnapshot?.revision !== data.source_revision) roadmapRelicSnapshot = null;
      if (roadmapPlatinumSnapshot?.revision !== data.source_revision) roadmapPlatinumSnapshot = null;
      if (data.relic_routes) roadmapRelicSnapshot = { revision: data.source_revision, rows: data.relic_routes.rows };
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

  onMount(() => {
    try {
      savedPins = decodeMasteryPins(localStorage.getItem(masteryPinKey));
    } catch {}
    try {
      const lastView = localStorage.getItem(viewKey);
      if (!initialItem && views.includes(lastView)) tab = lastView;
      incarnonFilter = validIncarnonFilter(localStorage.getItem(incarnonFilterKey));
      if (localStorage.getItem(breakdownKey) === 'rings') breakdown = 'rings';
      plannerSort = validPlannerSort(localStorage.getItem(plannerSortKey));
      roadmapMode = validRoadmapMode(localStorage.getItem(roadmapModeKey));
      hideFounder = localStorage.getItem(founderPreferenceKey) === 'true';
    } catch {}
    if (!initialItem && views.includes(initialTab)) tab = initialTab;
    if (!initialItem) restoreCollectionFilters();
    if (initialItem) {
      linkedId = initialItem.id;
      detailId = initialItem.id;
      refresh(false, true, true).then(async () => {
        if (detailId !== initialItem.id) return;
        await tick();
        detailHeading?.focus();
      });
    } else {
      const loaded = refresh(tab === 'Incarnon', tab === 'Objectifs' && pins.length > 0);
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

{#snippet masteryOverview()}
  {#if collectionSummary}
    {@const total = collectionSummary.overall}
    {@const rate = total.total ? total.mastered / total.total : 0}
    <section class="mastery-overview" aria-label="Bilan de la collection">
      <div class="mastery-ring category-ring" style:--filled={(rate * 100) + '%'}>
        {#if total.total}
          <progress class="visually-hidden" aria-label="Équipements maîtrisés"
            value={total.mastered} max={total.total}></progress>
        {/if}
        <div aria-hidden="true"><strong>{total.total ? masteryPercent.format(rate) : '—'}</strong><span>Maîtrisés</span></div>
      </div>
      <dl class="mastery-metrics">
        <div class="metric-mastered"><dt>Maîtrisés</dt><dd>{count.format(total.mastered)}</dd></div>
        <div class="metric-progress"><dt>En cours</dt><dd>{count.format(total.progress)}</dd></div>
        <div><dt>{data?.mastery_history_available ? 'Manquants' : 'Sans progression connue'}</dt><dd>{count.format(total.untracked)}</dd></div>
        <div><dt>Total</dt><dd>{count.format(total.total)}</dd></div>
        <div class="metric-rank"><dt>Rang de maîtrise</dt><dd>{earnedRank ?? '—'}</dd>
          {#if earnedRank != null && neededXp != null}<span>{neededXp === 0 ? 'Test de rang disponible' : count.format(neededXp) + ' XP avant le prochain rang'}</span>{/if}
        </div>
      </dl>
    </section>
  {/if}
{/snippet}

<header>
  <div><h1>Maîtrise</h1><p>{data?.source ? date.format(data.source * 1000) : 'Inventaire indisponible'}</p></div>
  <button onclick={() => {
    refresh(tab === 'Incarnon', (tab === 'Objectifs' && pins.length > 0) || (tab === 'Feuille de route' && roadmapMode !== 'easy'),
      acquisitionsLoaded, completionOpen && tab === 'Collection').then(refreshRoadmapPrices);
    if (tab === 'Codex') pollCodexProfile();
  }} disabled={busy}>Actualiser</button>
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
  {#if row.vaulted}<span class="mastery-upgrade">En voûte</span>{/if}
  {#if sort === 'parts' && row.parts_owned != null}<span class="mastery-upgrade">{count.format(row.parts_owned)} types de pièces fabriqués ou détenus</span>{/if}
  {#if sort === 'xp' && row.remaining_xp != null}<span class="mastery-upgrade">{count.format(row.remaining_xp)} XP restants</span>{/if}
  {#if sort === 'platinum'}{@render collectionPrice(row.id)}{/if}
  {#if data?.archon_shards?.copies[row.id]?.length}<span class="mastery-upgrade">Éclats installés</span>{/if}
{/snippet}

{#snippet masteryFilters()}
{#if tab !== 'Objectifs'}
<div class="filters">
  <label class="search">Recherche<input type="search" bind:value={query} oninput={() => { limit = 40; acquisitionLimit = 20; linkedId = null; }}></label>
  {#if tab !== 'Feuille de route' && tab !== 'Incarnon'}
    <label for="mastery-status">État<select id="mastery-status" bind:value={filter} onchange={event => {
      filter = event.currentTarget.value;
      limit = 40;
      saveCollectionFilters();
    }}>
      <option value="all">Tous</option>
      {#if tab === 'Collection'}
        <option value="missing">Manquants</option><option value="mastered">Maîtrisés</option><option value="progress">En cours</option><option value="owned">Possédés à terminer</option><option value="history">Historique sans exemplaire</option><option value="untracked">Sans progression connue</option>
        {#if family !== setCategory}
          <option value="subsumed">Absorbés par le Helminth</option><option value="not-subsumed">À absorber par le Helminth</option>
          <option value="shards">Avec éclats d’Archonte</option>
        {/if}
      {:else if tab === 'Codex'}
        <option value="incomplete">Incomplets seulement</option>
        <option value="complete">Complets</option>
        <option value="observed">Nombre de scans connu</option>
      {/if}
    </select></label>
  {/if}
  {#if tab === 'Collection'}
    <div><label for="mastery-category">Catégorie</label>
    <select id="mastery-category" value={family} disabled={busy} onchange={(event) => chooseFamily(event.currentTarget.value)}><option value="">Toutes</option>
      <option value={setCategory}>Ensembles incomplets</option>
      {#each categories as group (group)}<option value={group}>{group}</option>{/each}
    </select></div>
    <label>Variante<select bind:value={primeFilter} onchange={() => { limit = 40; }}>
      <option value="all">Toutes</option><option value="prime">Prime</option><option value="regular">Non-Prime</option>
    </select></label>
    <label>Voûte<select bind:value={vaultFilter} onchange={() => { limit = 40; }}>
      <option value="all">Tous les états</option><option value="vaulted">En voûte</option><option value="unvaulted">Hors voûte</option>
    </select></label>
    <label>Ordre<select bind:value={sort} onchange={() => { limit = 40; }}>
      <option value="name">Nom</option><option value="rank">Rang crédité</option>
      <option value="owned">Équipements possédés</option><option value="parts">Pièces détenues</option><option value="xp">XP restants</option>
      <option value="platinum">Platine</option>
    </select></label>
    <label>Fonderie<select value={effectiveFoundryFilter} disabled={busy || !data?.foundry_states_available} onchange={event => {
      foundryFilter = event.currentTarget.value;
      limit = 40;
    }}>
      <option value="all">Tous les états</option>
      {#each Object.entries(foundryCollectionLabels) as [key, label] (key)}<option value={key}>{label}</option>{/each}
      <option value="not-ready">Ni à récupérer ni fabricables</option>
    </select></label>
    {#if !data?.foundry_states_available && data?.source != null && !data?.warning}
      <button type="button" disabled={busy} onclick={() => refresh(false, true)}>Charger les états de fabrication</button>
    {/if}
    <label class="pin-filter"><input type="checkbox" bind:checked={pinnedOnly} /> Épinglés</label>
    <label class="pin-filter"><input type="checkbox" checked={hideFounder} disabled={busy} onchange={changeFounderPreference} /> Masquer les équipements Fondateurs</label>
  {:else if tab === 'Incarnon'}
    <label>Emplacement<select bind:value={family} onchange={() => { limit = 40; }}><option value="">Tous</option>
      <option>Principale</option><option>Secondaire</option><option>Mêlée</option>
    </select></label>
  {:else if tab === 'Codex'}
    <label>Tri<select bind:value={codexSort} onchange={() => { limit = 40; }}>
      <option value="name">Nom</option><option value="scans">Nombre de scans</option><option value="progress">Progression</option>
    </select></label>
  {/if}
</div>
{/if}
{/snippet}
{#if tab !== 'Collection'}
  {#if tab === 'Feuille de route' || tab === 'Objectifs'}{@render masteryOverview()}{/if}
  {@render masteryFilters()}
{/if}

{#if tab === 'Collection'}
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
    {@render masteryOverview()}
    <details class="acquisition-details mastery-breakdown" open>
      <summary>Progression par catégorie</summary>
      <div class="eras" role="group" aria-label="Présentation de la progression">
        <button type="button" aria-pressed={breakdown === 'bars'} onclick={() => chooseBreakdown('bars')}>Barres</button>
        <button type="button" aria-pressed={breakdown === 'rings'} onclick={() => chooseBreakdown('rings')}>Anneaux</button>
      </div>
      <div class="completion-groups category-breakdown" class:category-bars={breakdown === 'bars'}>
        {#each categories as group (group)}
          {@const counts = collectionSummary.groups.get(group)}
          {#if counts?.total}
            {@const label = `${counts.mastered} sur ${counts.total} maîtrisés`}
            <section class="category-progress">
              <button type="button" class="equipment-link" aria-pressed={family === group} onclick={() => chooseFamily(family === group ? '' : group)}>{group}</button>
              {#if breakdown === 'rings'}
                <div class="category-ring" style:--filled={(100 * counts.mastered / counts.total) + '%'}>
                  <progress class="visually-hidden" aria-label={group} aria-valuetext={label} value={counts.mastered} max={counts.total}></progress>
                  <span aria-hidden="true">{count.format(counts.mastered)} / {count.format(counts.total)}</span>
                </div>
              {:else}
                <span class="category-count">{count.format(counts.mastered)} / {count.format(counts.total)} <small>{masteryPercent.format(counts.mastered / counts.total)}</small></span>
                <progress aria-label={group} aria-valuetext={label} value={counts.mastered} max={counts.total}></progress>
              {/if}
              {#if breakdown === 'rings'}<p>{count.format(counts.progress)} en cours · {count.format(counts.untracked)} sans progression connue</p>{/if}
            </section>
          {/if}
        {/each}
      </div>
    </details>
  {/if}
  <details class="acquisition-details" bind:open={completionOpen}>
    <summary>Détail de la progression</summary>
    {#if !data?.completion?.nodes}
      <button type="button" disabled={busy} onclick={() => refresh(false, false, acquisitionsLoaded, true)}>Charger la carte céleste</button>
    {/if}
    {#if data?.completion_error}<p class="notice" role="status">Carte céleste · {data.completion_error}</p>{/if}
    <div class="completion-groups">
      {#each completionGroups as group (group.title)}
        <table class="completion-table">
          <caption>{group.title}</caption>
          <thead class="visually-hidden"><tr><th scope="col">Progression</th><th scope="col">Atteint / total</th><th scope="col">Avancement</th></tr></thead>
          <tbody>
            {#each group.rows as [label, key] (key)}
              {@const progress = data?.completion?.[key]}
              <tr><th scope="row">{label}</th>
                <td>{progress ? `${progress.done == null ? 'Inconnu' : count.format(progress.done)} / ${count.format(progress.total)}` : 'Indisponible'}</td>
                <td class="completion-track">{#if progress?.done != null && progress.total > 0}
                  <progress aria-label={label} max={progress.total} value={progress.done}></progress>
                {/if}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/each}
    </div>
  </details>
  {#if data?.archon_shards && (data.archon_shards.installed || data.archon_shards.stock.length)}
    {@const shards = data.archon_shards}
    <details class="acquisition-details">
      <summary>Éclats d’Archonte</summary>
      <p>{count.format(shards.installed)} installés sur {count.format(shards.suits_with_shards)} exemplaires
        · {count.format(BigInt(shards.unsocketed))} disponibles
        {#if shards.unknown_installed} · {count.format(shards.unknown_installed)} installés de couleur inconnue{/if}</p>
      {#if shards.stock.length}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
        <div class="inventory-table" role="region" aria-label="Stock d’éclats d’Archonte" tabindex="0">
          <table>
            <thead><tr><th scope="col">Éclat</th><th scope="col">Installés</th><th scope="col">Disponibles</th><th scope="col">Total</th><th scope="col">Équipés sur</th></tr></thead>
            <tbody>
              {#each shards.stock as row (`${row.kind}-${row.tauforged}`)}
                <tr>
                  <th scope="row"><span class="shard-kind"><RelicImage image={row.image} fallback={row.fallback_image} size={26} />{shardLabel(row.kind, row.tauforged)}</span></th>
                  <td>{count.format(row.installed)}</td><td>{count.format(BigInt(row.unsocketed))}</td><td>{count.format(BigInt(row.total))}</td>
                  <td>
                    {#each row.holders as holder (`${holder.item_type}-${holder.copy}`)}
                      {#if collectionById.has(holder.item_type)}
                        <button class="equipment-link" type="button" aria-disabled={busy} onclick={(event) => showEquipment(holder.item_type, event)}>
                          {holder.name} · exemplaire {holder.copy} · ×{holder.count}
                        </button>
                      {:else}
                        <span>{holder.name} · exemplaire {holder.copy} · ×{holder.count}</span>
                      {/if}
                    {:else}—{/each}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </details>
  {/if}
  <div class="collection-controls">
    {@render masteryFilters()}
    <div class="collection-shortcuts">
      <div class="eras" role="group" aria-label="Catégories de la collection">
        <button type="button" class:active={!family} aria-pressed={!family} disabled={busy} onclick={() => chooseFamily('')}>Toutes</button>
        {#each categories as group (group)}
          <button type="button" class:active={family === group} aria-pressed={family === group} disabled={busy} onclick={() => chooseFamily(group)}>{group}</button>
        {/each}
        <button type="button" class:active={family === setCategory} aria-pressed={family === setCategory} disabled={busy} onclick={() => chooseFamily(setCategory)}>Ensembles incomplets</button>
      </div>
      {#if family !== setCategory}
        <SegmentedControl label="États courants" value={filter}
          options={ [['all', 'Tous'], ['missing', 'Manquants'], ['progress', 'En cours'], ['mastered', 'Maîtrisés']] }
          onChange={(value) => {
            filter = value;
            limit = 40;
            saveCollectionFilters();
          }} />
        <div class="collection-layout">
          <SegmentedControl label="Affichage de la collection" value={collectionLayout}
            options={ [['cards', 'Cartes'], ['table', 'Tableau']] }
            onChange={(value) => { collectionLayout = value; }} />
        </div>
      {/if}
    </div>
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
      <p>{count.format(incompleteSets.length)} ensembles incomplets</p>
      {#if !busy && data.incomplete_sets && !incompleteSets.length}<p>Aucun ensemble pour ces filtres.</p>{/if}
      <div class="cards mastery-sets">
        {#each incompleteSets.slice(0, limit) as set (set.id)}
          {@const equipment = collectionById.get(set.id)}
          <article>
            <div class="set-heading">
              <RelicImage image={set.image} fallback={set.fallback_image} size={44} />
              <div>
                <h2>{set.name}</h2>
                <p>{equipment?.mastered ? 'Maîtrisé' : equipment?.owned ? 'Équipement possédé' : 'Maîtrise inconnue ou incomplète'}</p>
                {#if set.parts_total != null}<p>{count.format(set.parts_owned)} / {count.format(set.parts_total)} types de pièces réunis</p>{/if}
                {#if sort === 'platinum'}{@render collectionPrice(set.id)}{/if}
                {#if set.vaulted}<p>En voûte</p>{/if}
              </div>
            </div>
            <ul>
              {#each set.parts as part (part.id)}
                <li>
                  <button type="button" class="equipment-link" aria-label={'Sources · ' + part.name}
                    onclick={() => showMaterialSources(part)}>{part.name}</button>
                  · {count.format(BigInt(part.owned))} / {count.format(BigInt(part.required))}
                </li>
              {/each}
            </ul>
            {#if equipment}
              <button type="button" class="equipment-action" aria-pressed={detailId === set.id} aria-disabled={busy}
                onclick={(event) => showEquipment(set.id, event)}>Voir l’équipement</button>
            {/if}
          </article>
        {/each}
      </div>
      {#if limit < incompleteSets.length}<button class="more" onclick={() => { limit += 40; }}>Afficher 40 de plus</button>{/if}
    {:else if !busy}<p>Connecte un inventaire pour calculer les ensembles incomplets.</p>{/if}
  {:else}
  <p>{count.format(collection.length)} équipements pour ces filtres</p>
  {#if collectionLayout === 'cards'}
    <ul class="collection-cards" role="list" aria-label="Collection de maîtrise">
      {#each collection.slice(0, limit) as row (row.id)}
        {@const state = row.mastered ? 'Maîtrisé' : row.gilding ? 'À dorer' : row.owned ? 'Possédé' : row.owned === false ? 'Historique' : data?.mastery_history_available ? 'Manquant' : 'Non suivi'}
        <li class:mastered={row.mastered}>
          <div class="collection-art">
            <RelicImage image={row.image} fallback={row.fallback_image} size={128} />
            <button type="button" class="pin" aria-label={'Épingler ' + row.name} aria-pressed={pins.includes(row.id)} onclick={() => togglePin(row.id)}>{pins.includes(row.id) ? '★' : '☆'}</button>
          </div>
          <div class="collection-card-body">
            <div class="collection-card-heading">
              <button type="button" class="equipment-link" aria-pressed={detailId === row.id} aria-disabled={busy} onclick={(event) => showEquipment(row.id, event)}>{row.name}</button>
              <span class="collection-state">{state}</span>
            </div>
            <p>{row.category}{#if row.mastery_required != null} · MR {row.mastery_required}{/if}</p>
            {#if row.credited != null && row.maximum > 0}
              <progress aria-label={'Maîtrise · ' + row.name} value={row.credited} max={row.maximum}></progress>
              <p>Rang crédité {row.credited} / {row.maximum}{#if row.current != null && row.current !== row.credited} · Actuel {row.current}{/if}</p>
            {:else if row.current != null}
              <p>Rang actuel {row.current}</p>
            {/if}
            {@render collectionTags(row)}
          </div>
        </li>
      {/each}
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
  {#if data && !collection.length && !(filter === 'missing' && !data.mastery_history_available)}<p class="empty">Aucun équipement pour ces filtres.</p>{/if}
  {#if limit < collection.length}<button class="more" onclick={() => { limit += 40; }}>Afficher 40 de plus</button>{/if}
  {/if}
{:else if tab === 'Feuille de route'}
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
  {#snippet routeXp(title, details, unavailable)}
    <article>
      <h3>{title}</h3>
      {#if details}
        <p><strong>{count.format(details.known)} XP connus</strong> · {count.format(details.total)}
          {details.total === 1 ? 'équipement' : 'équipements'}
          {#if details.unknown} · {count.format(details.unknown)} sans estimation{/if}</p>
      {:else}<p>{unavailable}</p>{/if}
    </article>
  {/snippet}
  <section class="cards" aria-label="Résumé des parcours de maîtrise">
    {@render routeXp('Actions accessibles', easyXp, 'Inventaire nécessaire')}
    {@render routeXp('Avec les reliques possédées', relicXp, 'Tables de reliques à charger')}
    {@render routeXp('Acquisitions avec une cotation', pricedXp?.total ? pricedXp : null, 'Aucun historique de ventes en cache')}
    <article>
      <h3>Meilleur gain par platine</h3>
      {#if bestPlatinum}
        <p><strong>{bestPlatinum.name}</strong> · {platinumNumber.format(bestPlatinum.efficiency)} XP par platine
          · {platinumNumber.format(bestPlatinum.estimate.cost)} platines</p>
      {:else}<p>Aucun gain coté pour le moment.</p>{/if}
    </article>
  </section>
  {#if bulkPricesBusy}<p>Chargement des cotations groupées…</p>{/if}
  {#if bulkPriceWarning}<p class="notice" role="status">{bulkPriceWarning}</p>{/if}
  {#if pricedXp?.total}<p role="status">Estimations fondées sur la moyenne pondérée des ventes closes sur 48 h de warframe.market, hors frais d’échange.</p>{/if}
  <div class="eras" role="group" aria-label="Sources de progression">
    <button type="button" aria-pressed={roadmapMode === 'easy'} disabled={busy} onclick={() => chooseRoadmapMode('easy')}>Actions accessibles</button>
    <button type="button" aria-pressed={roadmapMode === 'relics'} disabled={busy} onclick={() => chooseRoadmapMode('relics')}>Reliques possédées</button>
    <button type="button" aria-pressed={roadmapMode === 'platinum'} disabled={busy} onclick={() => chooseRoadmapMode('platinum')}>Platine</button>
  </div>
  {#snippet roadmapFilters(categories, category, chooseCategory)}
    <div class="filters">
      <label>Catégorie<select value={category} onchange={event => {
        chooseCategory(event.currentTarget.value);
        limit = 40;
      }}>
        <option value="">Toutes</option>
        {#each categories as name (name)}<option value={name}>{name}</option>{/each}
      </select></label>
      <label>Tri<select bind:value={roadmapSort} onchange={() => { limit = 40; }}>
        <option value="recommended">Recommandés</option><option value="xp">XP restants</option>
      </select></label>
    </div>
  {/snippet}
  {#snippet roadmapItemLink(item)}
    {#if collectionById.has(item.id)}
      <button type="button" class="equipment-link" aria-disabled={busy} onclick={(event) => showEquipment(item.id, event, true)}>{item.name}</button>
    {:else}{item.name}{/if}
  {/snippet}
  {#snippet roadmapProgress(id)}
    {@const equipment = collectionById.get(id)}
    {@const parts = equipment?.parts_progress}
    {#if equipment?.owned && equipment.current != null && equipment.maximum != null}
      <p>Niveau {count.format(equipment.current)} / {count.format(equipment.maximum)}</p>
    {:else if parts?.total > 0}
      <p>{count.format(parts.built)} / {count.format(parts.total)} pièces construites
        {#if parts.craftable != null} · {count.format(parts.craftable)} {parts.craftable === 1 ? 'fabricable' : 'fabricables'} séparément{/if}</p>
    {/if}
  {/snippet}
  {#if roadmapMode === 'relics'}
    <div class="roadmap-heading"><h2>Équipements à compléter avec tes reliques</h2>
      <button type="button" disabled={busy || data?.source == null} onclick={() => refresh(false, true, false, false, true)}>{data?.relic_routes ? 'Recalculer' : 'Charger les tables de reliques'}</button>
    </div>
    {#if data?.relic_error}<p class="notice" role="status">{data.relic_error}</p>{/if}
    {#if !busy && data?.source == null}<p>Connecte un inventaire pour comparer tes reliques et tes pièces.</p>{/if}
    {#if data?.relic_routes}
      <p>Pour chaque équipement, la probabilité utilise tes reliques aux raffinements actuels. Elle suppose une récompense par ouverture en solo.</p>
      {#if data.relic_routes.insufficient_catalog}<p class="notice">Tables incomplètes pour {count.format(data.relic_routes.insufficient_catalog)} variantes possédées. Les chances affichées utilisent les récompenses identifiées.</p>{/if}
      {#if data.relic_routes.excessive_stock}<p class="notice">{count.format(data.relic_routes.excessive_stock)} calculs dépassent la limite de calcul locale.</p>{/if}
      {@render roadmapFilters(relicCategories, relicCategory, value => { relicCategory = value; })}
      <div class="cards">
        {#each relicRecommendations.slice(0, limit) as item (item.id)}
          <article>
            <RelicImage image={item.image} fallback={item.fallback_image} size={48} />
            <h3>{@render roadmapItemLink(item)}</h3>
            {@render rankRequirement(collectionById.get(item.id)?.mastery_required)}
            {@render dojoResearch(collectionById.get(item.id)?.dojo_research)}
            <p>{item.chance < .00005 ? '< 0,01 %' : percent.format(item.chance)} · {count.format(item.copies)} reliques utiles
              {#if item.xp != null} · {count.format(item.xp)} XP restants{/if}</p>
            {@render roadmapProgress(item.id)}
            <ul>{#each item.parts as part (part.id)}<li>{part.name} · ×{count.format(part.missing)}</li>{/each}</ul>
            <button type="button" class="pin" aria-pressed={pins.includes(item.id)} onclick={() => togglePin(item.id)}>Épingler <span class="visually-hidden">{item.name}</span></button>
          </article>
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
    {#if data?.platinum_routes}
      <p>Moyenne pondérée par quantité des ventes closes sur les 48 dernières heures, hors frais d’échange. Utilise la cotation individuelle pour les objets absents du snapshot.</p>
      <div class="filters">
        <label>Catégorie<select bind:value={platinumCategory} onchange={() => { limit = 40; }}>
          <option value="">Toutes</option>
          {#each platinumCategories as category (category)}<option value={category}>{category}</option>{/each}
        </select></label>
        <label>Tri<select bind:value={platinumSort} onchange={() => { limit = 40; }}>
          <option value="efficiency">XP par platine</option><option value="cost">Coût croissant</option>
          <option value="xp">XP restants</option><option value="name">Nom</option>
        </select></label>
      </div>
      <div class="cards">
        {#each platinumRecommendations.slice(0, limit) as item (item.id)}
          <article>
            <RelicImage image={item.image} fallback={item.fallback_image} size={48} />
            <h3>{@render roadmapItemLink(item)}</h3>
            {@render rankRequirement(collectionById.get(item.id)?.mastery_required)}
            {@render dojoResearch(collectionById.get(item.id)?.dojo_research)}
            {#if item.estimate}
              <p>{platinumNumber.format(item.estimate.cost)} platines · {item.direct ? 'Équipement complet' : item.estimate.purchase === 'set' ? 'Ensemble complet' : 'Pièces manquantes'}
                {#if item.efficiency != null} · {platinumNumber.format(item.efficiency)} XP par platine{/if}</p>
            {:else if item.direct}<p>Équipement complet · {platinumQuotes.has(item.id) ? 'Sans cotation' : 'À coter'}</p>
            {:else}<p>Estimation indisponible · Une cotation par pièce est nécessaire.</p>{/if}
            {#if item.xp != null}<p>{count.format(item.xp)} XP restants</p>{/if}
            {@render roadmapProgress(item.id)}
            {#if item.parts.length}
              <ul>{#each item.parts as part (part.id)}
                <li>{part.name} · ×{count.format(part.missing)} · {platinumQuotes.get(part.id) != null
                  ? platinumNumber.format(platinumQuotes.get(part.id)) + ' platines par pièce'
                  : platinumQuotes.has(part.id) ? 'Sans cotation' : 'À coter'}</li>
              {/each}</ul>
              {#if platinumQuotes.get(item.id) != null}<p>Ensemble complet · {platinumNumber.format(platinumQuotes.get(item.id))} platines</p>{/if}
            {/if}
            <button type="button" disabled={platinumBusy} onclick={() => quotePlatinum(selectMasteryQuoteIds([item], new Map()))}>Coter <span class="visually-hidden">{item.name}</span></button>
            <button type="button" class="pin" aria-pressed={pins.includes(item.id)} onclick={() => togglePin(item.id)}>Épingler <span class="visually-hidden">{item.name}</span></button>
          </article>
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
  {@render roadmapFilters(easyCategories, easyCategory, value => { easyCategory = value; })}
  <div class="cards">
    {#each suggestions.slice(0, limit) as item (item.id)}
      <article><h3>{@render roadmapItemLink(item)}</h3>
        {@render rankRequirement(collectionById.get(item.id)?.mastery_required)}
        {@render dojoResearch(collectionById.get(item.id)?.dojo_research)}
        <p>{item.action} · {item.xp == null ? 'Gain à confirmer' : '+' + count.format(item.xp) + ' XP'}</p>
        {@render roadmapProgress(item.id)}
        {#if item.blueprint_credits != null}<p>Schéma · {count.format(item.blueprint_credits)} crédits, hors fabrication</p>{/if}
        <button class="pin" aria-pressed={pins.includes(item.id)} onclick={() => togglePin(item.id)}>Épingler</button>
      </article>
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
  <div class="roadmap-heading"><h2>Objectifs de maîtrise</h2><button disabled={busy || !pins.length} onclick={() => refresh(false, true)}>Calculer les composants</button></div>
  {#if pins.length}
    {#if materialPlan}<p>Les pièces et ressources sont attribuées selon l’ordre d’épinglage.</p>{/if}
    <section class="inventory-detail" aria-label="Gain des objectifs">
      <div>
        <h3>{unknownXp === pins.length ? 'Gain de maîtrise inconnu' : count.format(knownXp) + (unknownXp ? ' XP de maîtrise estimés' : ' XP de maîtrise à gagner')}</h3>
        <p>{count.format(pins.length)} objectifs{unknownXp ? ' · ' + count.format(unknownXp) + ' sans estimation' : ''}</p>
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
    </section>
    <div class="filters">
      <label>Tri des objectifs
        <select value={plannerSort} onchange={choosePlannerSort}>
          <option value="xp">XP restants</option>
          <option value="completeness">Composants disponibles</option>
          <option value="name">Nom</option>
        </select>
      </label>
    </div>
    {#snippet objectiveRow(item)}
      {@const goalCredits = item.plan?.credits}
      {@const goalMaterials = selectObjectiveMaterials(item.plan?.requirements ?? [], false)}
      <li>
        <div>
          <strong>
            {#if collectionById.has(item.id)}
              <button type="button" class="equipment-link" aria-disabled={busy} onclick={(event) => showEquipment(item.id, event, true)}>{item.name}</button>
            {:else}{item.name}{/if}
          </strong>
          <p>{goalLabels[item.plan?.state] ?? (item.mastered ? 'Maîtrisé' : foundryAction.get(item.id) ?? (item.owned ? 'Possédé' : 'Acquisition à confirmer'))}
            · {item.remaining_xp == null ? 'Gain inconnu' : count.format(item.remaining_xp) + ' XP restants'}</p>
          {#if item.plan?.parts?.length}
            <details>
              <summary>{percent.format(item.plan.completeness)} des composants directs disponibles</summary>
              <dl class="objective-parts">
                {#each item.plan.parts as part (part.id)}
                  <div><dt title={part.id}><button type="button" class="equipment-link" aria-label={'Sources · ' + part.name}
                    onclick={() => showMaterialSources(part)}>{part.name}</button></dt><dd>{count.format(BigInt(part.owned))} / {count.format(BigInt(part.needed))}</dd></div>
                {/each}
              </dl>
            </details>
          {/if}
          {#if goalMaterials.length}
            <details>
              <summary>Besoins restants, sous-recettes comprises</summary>
              <dl class="objective-parts">
                {#each goalMaterials as part}
                  <div><dt title={part.id}><button type="button" class="equipment-link" aria-label={'Sources · ' + part.name}
                    onclick={() => showMaterialSources(part)}>{part.name}</button></dt><dd>{count.format(BigInt(part.missing))} à obtenir</dd></div>
                {/each}
              </dl>
            </details>
          {/if}
          {#if goalCredits}
            {@const unknownCost = BigInt(goalCredits.unknown_builds) > 0n}
            {#if goalCredits.needed == null}
              <p>Coût en crédits inconnu</p>
            {:else if BigInt(goalCredits.needed) > 0n}
              <p>Fabrication · {unknownCost ? 'Au moins ' : ''}{count.format(BigInt(goalCredits.needed))} crédits</p>
            {/if}
          {/if}
        </div>
        <button type="button" aria-label={'Retirer ' + item.name} disabled={busy} onclick={() => togglePin(item.id)}>Retirer</button>
      </li>
    {/snippet}
    {#if plannerGroups.ready.length}
      <h3>Prêts à fabriquer</h3>
      <ul class="objective-list" aria-label="Objectifs prêts à fabriquer">
        {#each plannerGroups.ready as item (item.id)}{@render objectiveRow(item)}{/each}
      </ul>
    {/if}
    {#if plannerGroups.remaining.length}
      {#if plannerGroups.ready.length}<h3>Autres objectifs</h3>{/if}
      <ul class="objective-list" aria-label="Autres objectifs de maîtrise">
        {#each plannerGroups.remaining as item (item.id)}{@render objectiveRow(item)}{/each}
      </ul>
    {/if}
    {#if data?.catalog_warning}<p class="notice" role="status">{data.catalog_warning}</p>{/if}
    {#if materialPlan}
      {#if materialPlan.error}<p class="notice" role="alert">{materialPlan.error}</p>{/if}
      {#if materialPlan.queued.length}<p>Déjà en fonderie · {materialPlan.queued.join(', ')}</p>{/if}
      {#if materialPlan.unavailable.length}<p>Recette indisponible · {materialPlan.unavailable.join(', ')}</p>{/if}
      {#if materialPlan.credits !== null}
        <h3>Composants, ressources et crédits en commun</h3>
        {#if partialCreditCost}<p class="notice" role="status">Le coût en crédits est inconnu pour une partie des fabrications.</p>{/if}
        {#if materialPlan.requirements.length || BigInt(objectiveCredits?.needed ?? 0) > 0n}
          <label><input type="checkbox" bind:checked={showCoveredMaterials} /> Afficher les besoins déjà couverts</label>
        {/if}
        {#if !sharedMaterials.length && !creditRowVisible}
          <p>Tous les besoins calculés sont couverts.</p>
        {:else}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
        <div class="inventory-table" role="region" aria-label="Besoins des objectifs" tabindex="0">
          <table><thead><tr><th scope="col">Besoin</th><th scope="col">Requis</th><th scope="col">En stock</th><th scope="col">Manquant</th></tr></thead>
            <tbody>
              {#if creditRowVisible}
                <tr><th scope="row">Crédits</th>
                  <td>{objectiveCredits.needed == null ? 'Inconnu' : (partialCreditCost ? 'Au moins ' : '') + count.format(BigInt(objectiveCredits.needed))}</td>
                  <td>{objectiveCredits.owned == null ? 'Inconnu' : count.format(BigInt(objectiveCredits.owned))}</td>
                  <td>{objectiveCredits.missing == null ? 'Inconnu' : (partialCreditCost ? 'Au moins ' : '') + count.format(BigInt(objectiveCredits.missing))}</td>
                </tr>
              {/if}
              {#each sharedMaterials as row}
              <tr><th scope="row" title={row.id}><button type="button" class="equipment-link" aria-label={'Sources · ' + row.name}
                onclick={() => showMaterialSources(row)}>{row.name}</button></th><td>{count.format(BigInt(row.needed))}</td><td>{count.format(BigInt(row.owned))}</td><td>{count.format(BigInt(row.missing))}</td></tr>
            {/each}</tbody>
          </table>
        </div>
        {/if}
      {/if}
    {/if}
  {:else}
    <p class="empty">Épingle un équipement dans la Collection ou la Feuille de route pour préparer sa maîtrise.</p>
  {/if}
{:else if tab === 'Codex'}
  <section class="codex-section" aria-labelledby="codex-heading">
    <div class="roadmap-heading"><h2 id="codex-heading" tabindex="-1" bind:this={codexHeading}>Catalogue du Codex</h2><button type="button" onclick={() => openWiki('Codex')}>Ouvrir le Codex sur le Wiki</button></div>
    {#if codexProfile}
      <p>{codexProfile.fromCache ? 'Cache WFHelper suivi' : 'Fichier suivi'} · {codexProfile.name} · {count.format(codexProfile.scans.size)} relevés
        {#if codexProfile.fetchedAt != null} · Synchronisé le {date.format(codexProfile.fetchedAt)}{/if}</p>
    {:else if onlineCodex}
      <p>Profil Warframe consulté · {count.format(onlineCodex.scans.size)} relevés · {date.format(onlineCodex.fetchedAt)}{onlineCodex.cached ? ' · Copie locale' : ''}</p>
    {:else}
      <p>Les scans connus proviennent des fragments de l’instantané local. Les autres entrées indiquent une progression inconnue.</p>
      <p>Tu peux aussi suivre un export de profil ou le fichier codex-scans.json de WFHelper.</p>
    {/if}
    <div class="filters">
      <button type="button" disabled={codexImportBusy || onlineCodexBusy} onclick={importCodex}>{codexProfile ? 'Changer de fichier JSON…' : 'Suivre un fichier de scans JSON…'}</button>
      {#if codexProfile}<button type="button" disabled={codexImportBusy} onclick={clearCodexProfile}>Revenir à l’inventaire</button>{/if}
      {#if onlineCodex}
        <button type="button" aria-disabled={onlineCodexBusy || onlineCodexWait > 0} aria-describedby={onlineCodexWait ? "codex-refresh-delay" : undefined} onclick={() => fetchOnlineCodex()}>
          {onlineCodexBusy ? 'Actualisation…' : 'Actualiser les scans'}
        </button>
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
          <button type="submit" disabled={onlineCodexBusy || codexImportBusy} aria-disabled={onlineCodexWait > 0} aria-describedby={onlineCodexWait ? "codex-refresh-delay" : undefined}>{onlineCodexBusy ? 'Consultation…' : 'Consulter mon profil'}</button>
        </form>
      {/if}
      {#if onlineCodexWait}<p id="codex-refresh-delay">Nouvelle requête dans {onlineCodexWait} s.</p>{/if}
      {#if onlineCodexError}<p class="notice" role="alert">{onlineCodexError}</p>{/if}
    </details>
    {#if codexImportError}<p class="notice" role="alert">{codexImportError}</p>{/if}
    <p class:notice={Boolean(codexWarning)} role="status">{codexWarning ? `Dernier relevé conservé · ${codexWarning}` : ''}</p>
    {#if linkError}<p class="notice" role="alert">{linkError}</p>{/if}
    {#if selectedCodex}
      {@const detail = data?.codex_detail?.id === selectedCodex.id ? data.codex_detail : null}
      <section class="equipment-detail" aria-labelledby="codex-entry-heading">
        <div class="roadmap-heading">
          <h3 id="codex-entry-heading" class="codex-portrait" tabindex="-1" bind:this={codexDetailHeading}>
            <RelicImage image={selectedCodex.image} size={64} />{selectedCodex.name}
          </h3>
          <button type="button" onclick={closeCodexDetail}>Fermer la fiche</button>
        </div>
        <p>{factionLabel(selectedCodex.faction)} · {selectedCodex.scans == null ? 'Scans inconnus' : count.format(selectedCodex.scans) + ' scans'}
          {#if selectedCodex.required != null} / {count.format(selectedCodex.required)} requis{/if}</p>
        {#if busy}<p role="status">Chargement de la fiche du Codex…</p>
        {:else if detail}
          {#if detail.class}<p>Classe · {detail.class}</p>{/if}
          {#if detail.base_level != null}<p>Niveau de base · {count.format(detail.base_level)}</p>{/if}
          {#if detail.description}<p>{detail.description}</p>{/if}
          {#if detail.tiles.length}<p>Environnements · {detail.tiles.join(', ')}</p>{/if}
          {#if detail.missions.length}<p>Missions · {detail.missions.join(', ')}</p>{/if}
        {/if}
        {#if selectedCodex.planets.length}<p>Planètes · {selectedCodex.planets.join(', ')}</p>{/if}
        {#if detail?.wiki_page || selectedCodex.wiki_page}
          <button type="button" onclick={() => openWiki(detail?.wiki_page ?? selectedCodex.wiki_page)}>Ouvrir sur le Wiki</button>
        {/if}
      </section>
    {/if}
    {#if data?.codex}
      <div class="eras" role="group" aria-label="Factions du Codex">
        <button type="button" aria-pressed={!family} onclick={() => chooseFamily('')}>Toutes</button>
        {#each codexGroups as faction (faction)}
          <button type="button" aria-pressed={family === faction} onclick={() => chooseFamily(faction)}>{factionLabel(faction)}</button>
        {/each}
      </div>
      <p>{count.format(codexComplete)} entrées complètes sur {count.format(codexKnown)} à progression connue
        · {count.format(codexRows.length)} résultats</p>
      {#if codexRows.length}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
        <div class="inventory-table codex-table" role="region" aria-labelledby="codex-heading" tabindex="0">
          <table><thead><tr><th scope="col">Entrée</th><th scope="col">Faction</th><th scope="col">Scans</th><th scope="col">Scans requis</th><th scope="col">Planètes</th></tr></thead>
            <tbody>
              {#each codexRows.slice(0, limit) as row (row.id)}
                <tr><th scope="row">
                  <button type="button" class="equipment-link codex-portrait" aria-pressed={codexDetailId === row.id}
                    title={row.id} disabled={busy} onclick={event => showCodexDetail(row.id, event)}>
                    <RelicImage image={row.image} size={28} />{row.name}
                  </button>
                </th><td>{factionLabel(row.faction)}</td>
                  <td>{row.scans == null ? 'Inconnus' : count.format(row.scans)}{row.scans != null && row.required != null && row.scans >= row.required ? ' · Complet' : ''}</td>
                  <td>{row.required == null ? 'Inconnus' : count.format(row.required)}</td><td>{row.planets.join(', ') || '—'}</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
        {#if limit < codexRows.length}<button class="more" type="button" onclick={() => { limit += 40; }}>Afficher 40 entrées de plus</button>{/if}
      {:else}<p class="empty">Aucune entrée pour ces filtres.</p>{/if}
    {/if}
    <p class="codex-credit">Exigences et lieux issus de Warframe Wiki (CC BY-SA) et données complémentaires de l’export public de Digital Extremes.</p>
  </section>
{:else}
  <div class="roadmap-heading"><h2>Armes Incarnon</h2><button disabled={busy} onclick={() => refresh(true)}>Actualiser la rotation</button></div>
  {#if incarnonRotation?.warning}<p class="notice" role="status">Catalogue ou rotation · {incarnonRotation.warning}</p>{/if}
  {#if incarnonRotation?.circuit.length}<p>Circuit de la Route de l’Acier cette semaine · {incarnonRotation.circuit.join(', ')}</p>{/if}
  <p>{count.format(incarnation.unlocked)} / {count.format(incarnation.total)} déverrouillés
    {#if incarnation.unknown} · {count.format(incarnation.unknown)} statuts inconnus{/if}</p>
  {#if data && !data.source}<p>L’inventaire est indisponible. Les conditions de possession restent à confirmer.</p>{/if}
  <div class="eras" role="group" aria-label="État des armes Incarnon">
    {#each Object.entries(incarnonFilters) as [key, label] (key)}
      <button type="button" aria-pressed={incarnonFilter === key} onclick={() => chooseIncarnonFilter(key)}>{label}</button>
    {/each}
  </div>
  {#if data && !incarnons.length}<p class="empty">Aucune arme pour ces filtres.</p>{/if}
  {#each incarnonPages as group (group.key)}
      <section>
        <h3>{group.label}</h3>
        <div class="cards">
          {#each group.rows as item (item.id ?? item.name)}
            {@const status = incarnonStatus(item)}
            <article class="incarnon-card">
              <button type="button" class="equipment-link incarnon-link" aria-pressed={incarnonDetail === (item.id ?? item.name)} aria-disabled={busy}
                onclick={(event) => showIncarnon(item, event)}>
                <RelicImage image={item.image} fallback={item.fallback_image} size={48} />
                <strong>{item.name}</strong>
              </button>
              <p>{status === 'unlocked' ? 'Déverrouillé' : status === 'adapter' ? 'Adaptateur en stock' :
                status === 'missing' ? 'Manquant' : 'État inconnu'}{item.slot ? ' · ' + item.slot : ''}</p>
              {#if BigInt(item.adapters) > 0n}<p>Adaptateurs ×{count.format(BigInt(item.adapters))}</p>{/if}
              {#if item.blueprint}<p>Schéma possédé</p>{/if}
              {#if status === 'adapter' && item.owned !== true}<p>{item.owned === false ? 'Arme de base manquante' : 'Possession de l’arme à confirmer'}</p>{/if}
              {#if item.evolution !== null}
                <p>Évolution {item.evolution} / 5</p>
                <progress aria-label={'Évolution de ' + item.name} max="5" value={item.evolution}></progress>
              {/if}
              {#if item.weeks != null}<p class="rotation">{item.weeks === 0 ? 'Disponible cette semaine' : 'Dans ' + item.weeks + (item.weeks === 1 ? ' semaine' : ' semaines')}</p>{/if}
            </article>
          {/each}
        </div>
      </section>
  {/each}
  {#if incarnonPages.some(group => group.total > limit)}<button class="more" onclick={() => { limit += 40; }}>Afficher plus d’armes</button>{/if}
  {#if selectedIncarnon}
    <section class="equipment-detail" aria-labelledby="incarnon-detail-title">
      <div class="roadmap-heading">
        <h3 id="incarnon-detail-title" tabindex="-1" bind:this={incarnonDetailHeading}>{selectedEquipment?.name ?? selectedIncarnon.name}</h3>
        <button type="button" onclick={closeIncarnon}>Fermer la fiche</button>
      </div>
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
        <button type="button" onclick={() => openWiki(selectedIncarnon.name)}>Ouvrir sur le Wiki</button>
      {/if}
    </section>
  {/if}
{/if}

  {#if selectedEquipment && tab !== 'Incarnon'}
    <section class="equipment-detail" aria-labelledby="mastery-equipment-title">
      <div class="roadmap-heading"><h2 id="mastery-equipment-title" tabindex="-1" bind:this={detailHeading}>{selectedEquipment.name}</h2>
        <button type="button" onclick={closeEquipment}>Fermer la fiche</button></div>
      {@render equipmentContent()}
    </section>
  {/if}

  {#snippet equipmentContent()}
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
      <button type="button" onclick={() => openWiki(selectedEquipment.name)}>Ouvrir sur le Wiki</button>
      <button type="button" onclick={() => openMarket(selectedEquipment.id)}>Ouvrir sur warframe.market</button>
      <button type="button" aria-pressed={pins.includes(selectedEquipment.id)} onclick={() => togglePin(selectedEquipment.id)}>Épingler</button>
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
          <ul class="objective-list">
            {#each recipe.materials as item}
              <li><div><strong>{item.name}</strong><p>{count.format(BigInt(item.needed))} requis ·
                {item.available == null ? 'Stock inconnu' : count.format(BigInt(item.available)) + ' disponibles'}</p></div>
                <button type="button" onclick={() => showMaterialSources(item)} aria-label={'Sources · ' + item.name}>Sources</button></li>
            {/each}
          </ul>
        </details>
      {/each}
  {/snippet}

<style>
  .collection-controls { background: var(--panel); margin-block: 1.25rem .7rem; padding: .65rem .8rem; border: 1px solid var(--border); border-radius: .65rem; }
  @media (min-height: 680px) and (min-width: 760px) {
    .collection-controls { position: sticky; top: 0; z-index: 2; padding-block: .45rem; }
  }
  .collection-shortcuts { display: flex; flex-wrap: wrap; align-items: baseline; gap: .25rem 1rem; }
  .collection-controls :global(.filters) { gap: .45rem .65rem; padding-block-end: .45rem; }
  .collection-controls :global(.filters .pin-filter) { display: inline-flex; }
  .collection-controls :global(.filters .pin-filter input) { flex: none; width: auto; }
  .collection-shortcuts :global(.eras) { display: flex; flex-wrap: wrap; margin-block: .1rem; }
  .collection-shortcuts > .eras { flex-basis: 100%; }
  .collection-shortcuts :global(.eras button) { padding: .3rem .6rem; }
  .collection-layout { margin-inline-start: auto; }
  .collection-cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr)); gap: .8rem; list-style: none; padding: 0; }
  .collection-cards > li { min-width: 0; border: 1px solid var(--border); border-radius: .65rem; background: var(--panel); }
  .collection-art { min-height: 8.5rem; display: grid; place-items: center; position: relative; background: var(--reward-card); border-radius: .65rem .65rem 0 0; }
  .collection-art .pin { position: absolute; inset-block-start: .45rem; inset-inline-end: .45rem; }
  .collection-card-body { padding: .7rem; }
  .collection-card-body > p { margin-block: .25rem; }
  .collection-card-body > progress { width: 100%; height: .4rem; display: block; margin-block-start: .5rem; accent-color: var(--accent); }
  .collection-card-heading { display: flex; align-items: baseline; justify-content: space-between; gap: .4rem; }
  .collection-card-heading > button { text-align: start; overflow-wrap: anywhere; }
  .collection-state { font-size: .73rem; color: var(--muted); }
  .mastered .collection-state { color: var(--accent); }
  .mastery-tabs { display: flex; flex-wrap: wrap; gap: .25rem 1rem; border-block-end: 1px solid var(--border); margin-block: .4rem 1rem; }
  .mastery-tabs button { border: 0; border-radius: 0; border-block-end: 2px solid transparent; background: transparent; padding: .65rem .5rem; color: var(--muted); }
  .mastery-tabs button[aria-pressed=true] { border-block-end-color: var(--accent); color: var(--accent); font-weight: 650; }
  .mastery-overview { display: flex; flex-wrap: wrap; align-items: center; gap: .85rem 1.15rem; margin-block: .8rem 1.2rem; }
  .mastery-overview .mastery-ring { inline-size: 7rem; margin: 0; flex: none; }
  .mastery-ring > div { display: grid; text-align: center; }
  .mastery-ring strong { font-size: 1.35rem; }
  .mastery-ring span, .mastery-metrics dt, .mastery-metrics .metric-rank span { color: var(--muted); font-size: .82rem; }
  .mastery-metrics { flex: 1 1 32rem; display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 7.5rem), 1fr)); gap: .75rem; margin: 0; padding: .8rem 1rem; border: 1px solid var(--border); border-radius: .75rem; background: var(--panel); }
  .mastery-metrics > div { padding-inline-start: .7rem; border-inline-start: 2px solid var(--border); min-inline-size: 0; }
  .mastery-metrics dd { margin: 0; font-size: clamp(1.35rem, 3vw, 2rem); font-weight: 720; font-variant-numeric: tabular-nums; }
  .metric-mastered dd { color: var(--success, #43c790); }
  .metric-progress dd { color: var(--warning, #dfa94c); }
  .mastery-metrics .metric-rank { grid-column: span 2; }
  .mastery-breakdown .eras { margin-block: .3rem .7rem; }
  .category-breakdown.category-bars { grid-template-columns: minmax(0, 1fr); gap: .36rem; padding: .65rem .9rem; border: 1px solid var(--border); border-radius: .65rem; background: var(--panel); }
  .category-bars .category-progress { display: grid; grid-template-columns: minmax(7rem, 10rem) minmax(7rem, auto) minmax(2rem, 1fr); gap: .55rem; align-items: center; border: 0; padding: .12rem 0; }
  .category-count { font-variant-numeric: tabular-nums; color: var(--muted); text-align: end; }
  .category-count small { margin-inline-start: .3rem; }
  .category-bars progress, .completion-track progress { inline-size: 100%; block-size: .4rem; }
  .category-bars progress { accent-color: var(--success, #43c790); }
  .completion-table { background: var(--panel); }
  .completion-track { inline-size: 45%; }
  .completion-table:nth-child(2) progress { accent-color: var(--warning, #dfa94c); }
  @media (max-width: 650px) {
    .category-bars .category-progress { grid-template-columns: 1fr auto; }
    .category-bars progress { grid-column: 1 / -1; }
    .completion-track { inline-size: 25%; }
  }

  .rank-locked { color: var(--warning, var(--accent)); font-weight: 600; }
  .set-heading { display: flex; gap: .75rem; align-items: center; }
  .set-heading h2 { margin: 0; }
  .set-heading p { margin-block: .2rem 0; }
  .mastery-sets ul { padding-inline-start: 1.15rem; }
  .codex-table thead { position: sticky; inset-block-start: 0; z-index: 1; background: var(--panel); }
  .codex-portrait { display: inline-flex; align-items: center; gap: .55rem; text-align: start; }
  .codex-credit { color: var(--muted); }
  .equipment-link { background: transparent; padding: 0 .2rem; border: 0; color: var(--accent); text-align: start; }
  :is(.equipment-link, .equipment-action, .codex-section button)[aria-disabled=true] { opacity: .48; cursor: default; }
  .equipment-detail { margin-block: 1rem; padding: 1rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .equipment-detail details { margin-block-start: .6rem; }
  .equipment-detail summary { cursor: pointer; }
  .acquisition-details { margin-block: 1rem; }
  .acquisition-details summary { cursor: pointer; margin-block-end: .6rem; }
  .completion-groups { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr)); gap: 1rem; align-items: start; }
  .completion-table { inline-size: 100%; }
  .completion-table caption { color: var(--accent); font-weight: 600; text-align: start; padding: .5rem; }
  .completion-table th { text-align: start; }
  .category-progress { padding: .6rem; border: 1px solid var(--border); border-radius: .55rem; }
  .category-progress p { margin: .25rem 0 0; color: var(--muted); }
  .category-ring { display: grid; place-items: center; inline-size: 4.7rem; aspect-ratio: 1; position: relative; margin-block: .35rem; }
  .category-ring::before {
    content: ''; position: absolute; inset: 0; border-radius: 50%;
    background: conic-gradient(var(--accent) var(--filled), var(--border) var(--filled));
    mask-image: radial-gradient(transparent 58%, black 61%);
  }
  @media (forced-colors: active) {
    .category-ring::before { forced-color-adjust: none; background: conic-gradient(Highlight var(--filled), CanvasText var(--filled)); }
  }
  .shard-kind { display: flex; align-items: center; gap: .35rem; }
  .mastery-upgrade { display: block; color: var(--muted); font-size: .85em; }
  .mastery-completed { flex-wrap: wrap; }
  .mastery-completed p:empty { margin: 0; }
  .incarnon-link { display: flex; align-items: center; gap: .6rem; }
  .incarnon-card progress { max-inline-size: 8rem; }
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
