<script>
  import { onMount } from 'svelte';
  import { availableBaroWishes, BARO_ALERTS_KEY, BARO_WISHES_EVENT, BARO_WISHES_KEY } from './baroWishlistAlerts.js';
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import Inventory from './Inventory.svelte';
  import Foundry from './Foundry.svelte';
  import Mastery from './Mastery.svelte';
  import World from './World.svelte';
  import WorldAlerts from './WorldAlerts.svelte';
  import Dashboard from './Dashboard.svelte';
  import Syndicates from './Syndicates.svelte';
  import Market from './Market.svelte';
  import Rivens from './Rivens.svelte';
  import Wiki from './Wiki.svelte';
  import History from './History.svelte';
  import Activity from './Activity.svelte';
  import Settings from './Settings.svelte';
  import { readSidebar, sidebarKey, toggleSidebarCompact, visibleSidebarViews } from './sidebarPreferences.js';
  import InventorySetup from './InventorySetup.svelte';
  import RelicImage from './RelicImage.svelte';
  import RelicDetail from './RelicDetail.svelte';
  import { compareRelicRows, matchesRelicRefinement, relicCount, sortRelicRewards } from './relicSort.js';
  import { matchesRelicSearch, relicSearchQuery, relicSearchTerms } from './relicSearch.js';
  import { readRelicEra, writeRelicEra } from './relicEra.js';
  import { ducatsPerPlat, expectedValue, rewardChance } from './relicMath.js';
  import { createWorldRefresh, WORLD_ALERT_REFRESH_MS, WORLD_POLL_MS } from './worldRefresh.js';

  const eras = ['Toutes', 'Lith', 'Meso', 'Neo', 'Axi', 'Requiem', 'Omnia', 'Vanguard'];
  const grades = ['Intacte', 'Exceptionnelle', 'Impeccable', 'Éclatante'];
  const copyThresholds = [2, 4, 6, 8, 10];
  const percentage = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const layoutKey = 'wfhelper-relic-layout-v1';
  const defaultLayout = {
    filters: true, images: true, odds: true, market: true, wide: false,
    filtersAfterGrid: false, filtersCollapsed: false,
  };
  const layoutPresets = [
    ['Standard', defaultLayout],
    ['Récompenses', { ...defaultLayout, market: false, wide: true }],
    ['Comparaison des prix', { ...defaultLayout, images: false, odds: false }],
  ];
  const layoutOptions = [
    ['filters', 'Afficher les filtres'],
    ['images', 'Afficher les miniatures'],
    ['odds', 'Afficher les probabilités'],
    ['market', 'Afficher les prix et les estimations'],
    ['wide', 'Afficher une carte par ligne'],
  ];
  let layout = $state.raw(readRelicLayout());
  let previousLayout = $state.raw(null);
  let editLayout = $state(false);
  let layoutError = $state('');
  let relicFilterHeight = $state(0);
  const relicSections = $derived(layout.filtersAfterGrid ? ['grid', 'filters'] : ['filters', 'grid']);

  function readRelicLayout() {
    try {
      const saved = JSON.parse(localStorage.getItem(layoutKey));
      return Object.fromEntries(Object.entries(defaultLayout).map(([key, fallback]) =>
        [key, typeof saved?.[key] === 'boolean' ? saved[key] : fallback]));
    } catch { return defaultLayout; }
  }

  function sameLayout(left, right) {
    return Object.keys(defaultLayout).every(key => left[key] === right[key]);
  }

  function setRelicLayout(next, remember = true) {
    if (sameLayout(layout, next)) return;
    previousLayout = remember ? layout : null;
    layout = next;
    try {
      localStorage.setItem(layoutKey, JSON.stringify(next));
      layoutError = '';
    } catch {
      layoutError = 'Disposition appliquée pour cette session. Enregistrement indisponible.';
    }
  }
  let relics = $state.raw([]);
  let searchIndex = new Map();
  let source = $state(null);
  let relicRevision = $state(null);
  let message = $state('');
  let busy = $state(false);
  let era = $state(readRelicEra(eras));
  let query = $state('');
  let ownership = $state('owned');
  let refinement = $state('owned');
  let vault = $state('any');
  let copies = $state('any');
  let squad = $state(1);
  let pickerSquadSync = Promise.resolve();
  $effect(() => {
    const players = squad;
    pickerSquadSync = pickerSquadSync
      .then(() => invoke('set_relic_picker_players', { players }))
      .catch(() => {});
  });
  const sortOptions = [
    ['tier', 'Ère puis nom'], ['name', 'Nom'], ['count', 'Quantité'],
    ['ducats', 'Ducats moyens'], ['platinum', 'Platines estimés'], ['ratio', 'Ducats par platine'],
  ];
  let sort = $state('tier');
  let sortDirection = $state(1);
  let sortStatus = $state('');

  function changeSort(criterion, direction) {
    sort = criterion;
    sortDirection = direction;
    limit = 24;
    const label = sortOptions.find(([value]) => value === criterion)[1];
    sortStatus = `Tri par ${label.toLocaleLowerCase('fr')} · ordre ${direction === 1 ? 'croissant' : 'décroissant'}.`;
  }
  let rarity = $state('any');
  let rewardStock = $state('any');
  let goalsWarning = $state(null);
  let masteryWarning = $state(null);
  let limit = $state(24);
  let selections = $state({});
  const initialSidebar = readSidebar(localStorage);
  let sidebar = $state.raw(initialSidebar);
  let view = $state(initialSidebar.hidden.includes('Tableau de bord') ? 'Inventaire' : 'Tableau de bord');
  const visibleNav = $derived(visibleSidebarViews(sidebar, view));
  const compactLabels = { 'Tableau de bord': 'TB', Inventaire: 'IN', Fonderie: 'FO', Maîtrise: 'MA',
    Statistiques: 'ST', Monde: 'MO', Syndicats: 'SY', Marché: 'MC', 'Analyse des échanges': 'ÉC',
    Reliques: 'RE', Wiki: 'WI', Rivens: 'RI', 'Analyse de partie': 'AP', Missions: 'MI', Réglages: 'RG' };
  let sidebarStatus = $state('');

  function applySidebar(next) {
    sidebar = next;
    try { localStorage.setItem(sidebarKey, JSON.stringify(next)); return true; }
    catch { return false; }
  }

  function toggleCompact() {
    sidebarStatus = applySidebar(toggleSidebarCompact(sidebar)) ? ''
      : 'Mode de navigation appliqué pour cette session. Enregistrement indisponible.';
  }
  let statsHistory = $state.raw(null);
  let tradeHistory = $state.raw(null);
  let localTradeHistory = $state.raw(null);
  let tradeSource = $state('ledger');
  let activityHistory = $state.raw({});
  let world = $state.raw(null);
  let worldBusy = $state(false);
  let worldError = $state('');
  let worldTab = $state('Vue d’ensemble');
  const nativePreview = navigator.userAgent.includes('Windows');
  const pickerFilterKey = 'wfhelper-rust:relic-picker-filters';
  let pickerFilters = $state(null);
  let pickerFilterBusy = $state(false);
  let pickerFilterMessage = $state('');
  async function applyPickerFilters(filters) {
    if (pickerFilterBusy) return;
    pickerFilterBusy = true;
    try {
      await invoke('set_relic_picker_filters', { filters });
      pickerFilters = filters;
      pickerFilterMessage = filters ? 'Filtres appliqués à la sélection en mission.' : 'Filtres de sélection réinitialisés.';
      try {
        if (filters) localStorage.setItem(pickerFilterKey, JSON.stringify(filters));
        else localStorage.removeItem(pickerFilterKey);
      } catch {
        pickerFilterMessage += ' Préférences conservées pour cette session.';
      }
    } catch (reason) {
      pickerFilterMessage = String(reason);
    } finally { pickerFilterBusy = false; }
  }

  function sendPickerFilters() {
    const useGoalVerdict = source && (rewardStock === 'goal' || rewardStock === 'mastery');
    const preferred = refinement === 'owned' ? null : refinement === 'all' ? 0 : refinement;
    const neededRewardKeys = useGoalVerdict ? relics.filter(relic => {
      const current = preferred ?? selection(relic);
      return (relic.unrefined ?? relic.variants[current])?.rewards.some(reward =>
        (rarity === 'any' || reward.rarity === rarity) && matchesRewardStock(reward));
    }).map(relic => relic.id) : null;
    return applyPickerFilters({
      query: query.trim(), vault, refinement: preferred, use_owned_refinement: true, pinned: selections,
      owned_above: source && copies !== 'any' ? copies : 0,
      reward_stock: source && (rewardStock === 'held' || rewardStock === 'missing') ? rewardStock : null,
      rarity: rarity === 'any' || useGoalVerdict ? null : rarity,
      needed_reward_keys: neededRewardKeys,
      sort, direction: sortDirection,
    });
  }

  let previewKey = $state(null);
  let previewBusy = $state(false);
  let previewError = $state('');
  let shortcut = $state(null);
  let shortcutBusy = $state(false);
  let shortcutError = $state('');

  const relicPreviewKey = (relic, grade) => `${relic.id}:${grade}:${squad}`;

  async function updateRelicPreview(key, payload) {
    if (previewBusy) return;
    previewBusy = true;
    previewError = '';
    try {
      await invoke('overlay_relic_preview', { payload });
      previewKey = key;
    } catch (reason) {
      previewError = String(reason);
    } finally { previewBusy = false; }
  }

  function previewPayload(relic, grade, drops) {
    return {
      name: relic.name,
      grade: grades[grade],
      players: squad,
      rewards: drops.map(reward => ({ name: reward.name, chance: chance(reward.chance) })),
    };
  }

  function setRelicPreview(relic, grade, drops) {
    const key = relicPreviewKey(relic, grade);
    if (previewKey === key) return updateRelicPreview(null, null);
    return updateRelicPreview(key, previewPayload(relic, grade, drops));
  }

  async function setRelicShortcut(next) {
    if (shortcutBusy) return;
    shortcutBusy = true;
    shortcutError = '';
    try {
      await invoke('overlay_relic_shortcut', { payload: next?.payload ?? null, selection: next?.selection ?? null });
      shortcut = next;
    } catch (reason) {
      shortcutError = String(reason);
    } finally { shortcutBusy = false; }
  }

  function chooseOverlayRelic(relic, grade, drops) {
    const key = relicPreviewKey(relic, grade);
    return setRelicShortcut(shortcut?.key === key ? null : { key, payload: previewPayload(relic, grade, drops) });
  }

  function chooseOverlaySelection() {
    return setRelicShortcut({ key: 'filtered', selection: {
      players: squad, total: overlayRelics.length, rows: overlayRelics.slice(0, 6),
    } });
  }

  const updateWorld = createWorldRefresh(() => invoke('world_snapshot'), ({ data, busy, error }) => {
    if (data !== world) {
      world = data;
      checkBaroWishes(world);
    }
    worldBusy = busy;
    worldError = error;
  });
  const refreshWorld = () => updateWorld(true);
  const refreshWorldForAlerts = () => updateWorld(false, WORLD_ALERT_REFRESH_MS);

  function refreshVisibleWorld() {
    if (document.visibilityState === 'visible' && (view === 'Monde' || view === 'Tableau de bord')) {
      void updateWorld(false);
    }
  }

  function navigate(name) {
    if (view === 'Reliques' && name !== view) {
      if (previewBusy) return;
      detailedRelic = null;
      if (previewKey !== null) {
        previewKey = null;
        invoke('overlay_relic_preview', { payload: null }).catch(() => {});
      }
      previewError = '';
    }
    if (wikiItem?.destination !== name) wikiItem = null;
    if (name !== 'Wiki') wikiQuery = null;
    if (name !== 'Fonderie') foundryTab = null;
    if (name !== 'Maîtrise') masteryTab = null;
    view = name;
    if (name === 'Reliques') refresh(true);
    refreshVisibleWorld();
  }

  function openWorld(tab) {
    worldTab = tab;
    navigate('Monde');
  }
  let foundryTab = $state(null);
  function openFoundry(tab) {
    foundryTab = tab;
    navigate('Fonderie');
  }
  let masteryTab = $state(null);
  function openMasteryGoals() {
    masteryTab = 'Objectifs';
    navigate('Maîtrise');
  }
  let marketItem = $state(null);
  let marketObservations = $state.raw(new Map());
  let wikiItem = $state(null);
  let wikiQuery = $state(null);
  let detailedRelic = $state(null);
  const detailRelic = $derived(relics.find(relic => relic.id === detailedRelic));

  function lookupLoadedRelic(name) {
    const key = value => value.trim().replace(/ relic$/i, '').toLowerCase();
    const requested = key(name);
    const matching = relics.filter(relic => key(relic.name) === requested);
    if (matching.length !== 1) return null;
    return { relic: matching[0], inventoryRevision: relicRevision };
  }

  function showRelicSources(relic) {
    const name = / Relic$/i.test(relic.name) ? relic.name : relic.name + ' Relic';
    showItemSources({ name });
  }

  function showItemSources(item) {
    wikiQuery = { name: item.name, id: item.id ?? null, mode: item.mode, refinement: item.refinement, bounty: item.bounty };
    navigate('Wiki');
  }

  function showWikiItem(destination, item) {
    wikiItem = { destination, item };
    navigate(destination);
  }
  let rewardQuotes = $state.raw({});
  let quoteClock = $state(Date.now());
  let quoteJob = $state(null);
  let quoteIssue = $state.raw(null);
  let quoteStatus = $state('');
  let quoteFromSnapshot = $state(false);
  const quoteIds = (relic, drops = rewards(relic)) => [...new Set(drops.map((reward) => reward.item_id).filter(Boolean))].sort();
  const quoteKey = (relic) => quoteIds(relic).join('\n');
  const quoteExpiry = 5 * 60 * 1000;

  function quoteFor(relic, drops = rewards(relic)) {
    const ids = quoteIds(relic, drops);
    const observedIds = ids.filter(id => Object.hasOwn(rewardQuotes, id));
    if (!observedIds.length) return null;
    const prices = Object.fromEntries(observedIds.map(id => [id, rewardQuotes[id].price]));
    const ducats = Object.fromEntries(observedIds.map(id => [id, rewardQuotes[id].ducats]));
    const oldest = Math.min(...observedIds.map(id => rewardQuotes[id].at));
    const sources = new Set(observedIds.map(id => rewardQuotes[id].fromSnapshot));
    const sourceLabel = sources.size > 1 ? 'Ventes clôturées sur 48 h et offres de vente à l’unité'
      : sources.has(true) ? 'Moyenne des ventes clôturées sur 48 h' : 'Offres de vente à l’unité';
    return { prices, ducats, sourceLabel, complete: observedIds.length === ids.length,
      observed: new Date(oldest).toLocaleTimeString('fr-FR') };
  }

  async function loadQuotes(cards, force = false, dropsFor = rewards) {
    if (quoteJob) return;
    const itemGroups = cards.map(relic => quoteIds(relic, dropsFor(relic)));
    const keys = [...new Set(itemGroups.map(ids => ids.join('\n')))];
    const ids = [...new Set(itemGroups.flat())];
    if (!ids.length) return;
    quoteJob = keys;
    quoteIssue = null;
    quoteStatus = '';
    try {
      const missing = ids.filter(id => force || !rewardQuotes[id] || Date.now() - rewardQuotes[id].at >= quoteExpiry);
      for (let index = 0; index < missing.length; index += 6) {
        const batch = missing.slice(index, index + 6);
        const { prices, ducats, warning, from_snapshot } = await invoke('relic_quotes', { ids: batch });
        quoteFromSnapshot = from_snapshot === true;
        const at = Date.now();
        rewardQuotes = { ...rewardQuotes, ...Object.fromEntries(Object.entries(prices).map(([id, price]) =>
          [id, { price, ducats: ducats[id], at, fromSnapshot: from_snapshot === true }])) };
        if (warning) quoteIssue = warning;
        if (warning && !from_snapshot) return;
      }
      quoteClock = Date.now();
      quoteStatus = cards.length === 1 ? `Prix consultés pour ${cards[0].name}.` : `Prix consultés pour ${cards.length} reliques.`;
    } catch (reason) {
      quoteIssue = String(reason);
    } finally {
      quoteJob = null;
    }
  }
  function showMarket(item) {
    marketItem = item;
    navigate('Marché');
  }
  const amount = (relic) => relicCount(relic);
  const chance = (value) => rewardChance(value, squad);
  const selection = (relic) => {
    if (typeof refinement === 'number') return refinement;
    const pinned = selections[relic.id];
    if (refinement === 'owned') {
      if (relic.counts[pinned] > 0) return pinned;
      return Math.max(0, relic.counts.findLastIndex((count) => count > 0));
    }
    return pinned ?? 0;
  };
  const rewards = (relic) => (relic.unrefined ?? relic.variants[selection(relic)])?.rewards ?? [];
  const rarityName = (value) => ({Common: 'Commune', Uncommon: 'Peu commune', Rare: 'Rare'})[value] ?? '';
  const rewardStockName = (owned) => owned === true ? 'En stock' : owned === false ? 'Hors stock' : 'Stock inconnu';
  function matchesRewardStock(reward) {
    if (rewardStock === 'goal') return reward.goal_missing !== null;
    if (rewardStock === 'mastery') return reward.mastery_missing !== null;
    return rewardStock === 'any' || reward.owned === (rewardStock === 'held');
  }
  let results = $derived.by(() => {
    const search = relicSearchQuery(query);
    const stockFilter = source ? ownership : 'all';
    const rewardFilter = source ? rewardStock : 'any';
    return relics.filter((relic) =>
      (era === 'Toutes' || relic.era === era) &&
      (stockFilter === 'all' || (stockFilter === 'owned' ? amount(relic) > 0 : amount(relic) === 0)) &&
      (vault === 'any' || (vault === 'unknown' ? relic.vaulted === null : relic.vaulted === (vault === 'vaulted'))) &&
      (!source || copies === 'any' || amount(relic) > copies) &&
      matchesRelicRefinement(relic, refinement) &&
      ((rarity === 'any' && rewardFilter === 'any') || rewards(relic).some((reward) =>
        (rarity === 'any' || reward.rarity === rarity) &&
        (rewardFilter === 'any' || matchesRewardStock(reward)))) &&
      matchesRelicSearch(relic, searchIndex.get(relic.id), search, Boolean(source))
    ).map((relic) => {
      const drops = rewards(relic);
      const quote = quoteFor(relic);
      const ducats = expectedValue(drops, squad, (reward) => reward.ducats ?? quote?.ducats[reward.item_id]);
      const platinum = quote ? expectedValue(drops, squad, (reward) => quote.prices[reward.item_id]) : null;
      const count = relicCount(relic, refinement);
      return { relic, count, ducats, platinum, ratio: ducatsPerPlat(ducats, platinum), quote };
    })
    .sort((left, right) => compareRelicRows(left, right, sort, sortDirection, eras));
  });
  const refinementSearch = $derived(source && relicSearchQuery(query).grades.length > 0);
  const overlayRelics = $derived(source ? results.flatMap(({ relic }) => {
    const grade = selection(relic);
    const owned = relic.counts[grade];
    return Number.isSafeInteger(owned) && owned > 0 ? [{ name: relic.name, grade, owned }] : [];
  }) : []);
  const quoteBatch = $derived(results.slice(0, limit).map(row => row.relic)
    .filter(relic => quoteIds(relic).some(id => !rewardQuotes[id] || quoteClock - rewardQuotes[id].at >= quoteExpiry))
    .slice(0, 3));

  async function refresh(force) {
    if (busy) return;
    busy = true;
    try {
      const snapshot = await invoke('relic_snapshot', { force, seen: relicRevision });
      if (snapshot) {
        // An explicit refresh can load the catalog after an earlier offline start.
        if (force) searchIndex.clear();
        searchIndex = new Map(snapshot.relics.map(relic => [relic.id, searchIndex.get(relic.id) ?? relicSearchTerms(relic)]));
        relics = snapshot.relics;
        source = snapshot.source;
        relicRevision = snapshot.revision;
        goalsWarning = snapshot.goals_warning;
        masteryWarning = snapshot.mastery_warning;
        if (goalsWarning && rewardStock === 'goal') rewardStock = 'any';
        if (masteryWarning && rewardStock === 'mastery') rewardStock = 'any';
        message = snapshot.warning ?? '';
      } else {
        message = '';
      }
    } catch (error) {
      message = String(error);
    } finally {
      busy = false;
    }
  }

  let inventorySetup = $state(null);
  const baroSeenKey = 'wfhelper-rust:baro-wish-seen';
  let baroAlerts = $state(false);
  let baroNotice = $state.raw(null);
  let baroSeen;

  function checkBaroWishes(snapshot = world) {
    try {
      baroAlerts = localStorage.getItem(BARO_ALERTS_KEY) === '1';
      if (!baroAlerts) {
        baroNotice = null;
        return;
      }
      const wishes = JSON.parse(localStorage.getItem(BARO_WISHES_KEY) ?? '{}') ?? {};
      const prior = baroSeen ?? JSON.parse(localStorage.getItem(baroSeenKey) ?? 'null');
      const visit = snapshot?.baro;
      if (baroNotice && (baroNotice.start !== visit?.start || Date.now() >= visit.end)) baroNotice = null;
      const matches = availableBaroWishes(visit, wishes, Date.now(), prior);
      if (!matches.length) return;
      const ids = [...new Set([...(prior?.start === visit.start && Array.isArray(prior.ids) ? prior.ids : []),
        ...matches.map(item => item.id)])].slice(-500);
      baroSeen = { start: visit.start, ids };
      baroNotice = { start: visit.start, matching: [...(baroNotice?.matching ?? []), ...matches] };
      localStorage.setItem(baroSeenKey, JSON.stringify(baroSeen));
    } catch {}
  }

  function dismissBaroNotice() {
    baroNotice = null;
    document.querySelector('nav [aria-current=page]')?.focus();
  }

  onMount(() => {
    if (nativePreview) {
      try {
        const saved = JSON.parse(localStorage.getItem(pickerFilterKey) ?? 'null');
        if (saved) void applyPickerFilters(saved);
      } catch {}
    }
    let unlistenWorldLink;
    let disposed = false;
    listen('world-open-link', ({ payload: [destination, item] }) => {
      if (destination === 'sources') showItemSources(item);
      if (destination === 'equipment') showWikiItem('Maîtrise', item);
    }).then(unlisten => {
      if (disposed) unlisten();
      else unlistenWorldLink = unlisten;
    }).catch(() => {});
    checkBaroWishes();
    const updateWishes = () => {
      checkBaroWishes();
      if (baroAlerts) refreshWorldForAlerts();
    };
    const storageChanges = event => {
      if (event.key === null || [BARO_ALERTS_KEY, BARO_WISHES_KEY].includes(event.key)) updateWishes();
    };
    window.addEventListener(BARO_WISHES_EVENT, updateWishes);
    window.addEventListener('storage', storageChanges);
    const baroTimer = setInterval(() => { if (baroAlerts) refreshWorldForAlerts(); }, WORLD_ALERT_REFRESH_MS);
    const worldTimer = setInterval(refreshVisibleWorld, WORLD_POLL_MS);
    document.addEventListener('visibilitychange', refreshVisibleWorld);
    window.addEventListener('focus', refreshVisibleWorld);
    refreshVisibleWorld();
    invoke('inventory_source').then((source) => {
      if (!source.configured) inventorySetup = 'first';
    }).catch(() => {});
    const timer = setInterval(() => {
      if (view === 'Reliques') {
        quoteClock = Date.now();
        refresh(false);
      }
    }, 3500);
    return () => {
      disposed = true;
      unlistenWorldLink?.();
      clearInterval(timer);
      clearInterval(baroTimer);
      clearInterval(worldTimer);
      document.removeEventListener('visibilitychange', refreshVisibleWorld);
      window.removeEventListener('focus', refreshVisibleWorld);
      window.removeEventListener(BARO_WISHES_EVENT, updateWishes);
      window.removeEventListener('storage', storageChanges);
    };
  });
</script>

<div class="shell" class:compact-sidebar={sidebar.compact} style:--sidebar-width={sidebar.width + 'px'}>
  <aside class="app-sidebar">
    <div class="brand" aria-label="WFHelper Rust">{sidebar.compact ? 'WF' : 'WFHelper'}{#if !sidebar.compact} <span>Rust</span>{/if}</div>
    <button class="sidebar-toggle" type="button" aria-controls="app-navigation" aria-expanded={!sidebar.compact}
      aria-label={sidebar.compact ? 'Développer la barre latérale' : 'Réduire la barre latérale'} onclick={toggleCompact}>
      <span aria-hidden="true">{sidebar.compact ? '»' : '«'}</span>
    </button>
    <p class="sr-only" role="status">{sidebarStatus}</p>
    <nav id="app-navigation" aria-label="Navigation">
      {#each visibleNav as name (name)}
        {@const label = sidebar.labels[name] ?? name}
        <button class:active={view === name} aria-current={view === name ? 'page' : undefined}
          aria-label={sidebar.compact ? label : undefined} title={sidebar.compact ? label : undefined}
          onclick={() => {
            if (name === 'Marché') showMarket(null);
            else { wikiItem = null; wikiQuery = null; navigate(name); }
          }}>{sidebar.compact ? compactLabels[name] : label}</button>
      {/each}
    </nav>
  </aside>
  <main>
    <WorldAlerts data={world} refresh={refreshWorldForAlerts} navigateToSettings={() => openWorld('Fissures')}
      controls={view === 'Monde' && !inventorySetup} showMessages={!inventorySetup} />
    <p class="sr-only" role="status">{baroNotice && !inventorySetup
      ? 'Baro propose ' + baroNotice.matching.length + ' de tes objets favoris.' : ''}</p>
    {#if baroNotice && !inventorySetup}
      <section class="notice baro-wish-notice" aria-label="Favoris disponibles chez Baro">
        <p><strong>Favoris disponibles chez Baro</strong> · {baroNotice.matching.map(item => item.name).join(', ')}</p>
        <button type="button" onclick={() => openWorld('Baro')}>Voir Baro</button>
        <button type="button" onclick={dismissBaroNotice}>Fermer l’alerte</button>
      </section>
    {/if}
    {#if view === 'Tableau de bord'}
      <Dashboard data={world} busy={worldBusy} error={worldError} refresh={refreshWorld} {openWorld} {openFoundry}
        tradeHistory={tradeHistory ?? localTradeHistory} bind:activityHistory openHistory={navigate}
        {marketObservations} openMarket={showMarket} {openMasteryGoals} />
    {:else if view === 'Inventaire'}
      <Inventory initialItem={wikiItem?.destination === 'Inventaire' ? wikiItem.item : null} onMarket={showMarket} onSources={showItemSources} />
    {:else if view === 'Fonderie'}
      <Foundry onSources={showItemSources} initialTab={foundryTab} />
    {:else if view === 'Maîtrise'}
      {#key wikiItem?.destination === 'Maîtrise' ? wikiItem : null}
        <Mastery initialTab={masteryTab} initialItem={wikiItem?.destination === 'Maîtrise' ? wikiItem.item : null} onSources={showItemSources} />
      {/key}
    {:else if view === 'Monde'}
      <World data={world} busy={worldBusy} error={worldError} refresh={refreshWorld} bind:tab={worldTab}
        onEquipment={(item) => showWikiItem('Maîtrise', item)} onSources={showItemSources} />
    {:else if view === 'Syndicats'}
      <Syndicates onSources={showItemSources} onMarket={showMarket} {lookupLoadedRelic} {quoteFor}
        quoteBusy={quoteJob !== null} {quoteIssue}
        onLoadRelicQuotes={(relic, drops, force) => loadQuotes([relic], force, () => drops)} />
    {:else if view === 'Marché'}
      <Market initialItem={marketItem} bind:observed={marketObservations} />
    {:else if view === 'Rivens'}
      <Rivens />
    {:else if view === 'Wiki'}
      {#key wikiQuery}<Wiki onItem={showWikiItem} initialQuery={wikiQuery} />{/key}
    {:else if view === 'Statistiques'}
      <History mode="stats" bind:data={statsHistory} />
    {:else if view === 'Analyse des échanges'}
      <History mode="trades" bind:data={tradeHistory} bind:localTrades={localTradeHistory} bind:tradeSource />
    {:else if view === 'Missions'}
      <Activity missionMode bind:histories={activityHistory} onRewardSources={showItemSources} />
    {:else if view === 'Analyse de partie'}
      <Activity bind:histories={activityHistory} />
    {:else if view === 'Réglages'}
      {#key inventorySetup === 'settings'}
        <Settings data={world} refresh={refreshWorld} onSources={showItemSources}
          openInventorySetup={() => { inventorySetup = 'settings'; }}
          {sidebar} {applySidebar} />
      {/key}
    {:else}
    <header>
      <div>
        <h1>Planificateur de reliques</h1>
        <p>{results.length} {results.length === 1 ? 'relique' : 'reliques'} · {source ? new Date(source * 1000).toLocaleString('fr-FR') : 'Inventaire indisponible'}</p>
      </div>
      <div class="relic-header-actions">
        <button onclick={() => refresh(true)} disabled={busy}>Actualiser</button>
        {#if nativePreview && overlayRelics.length}
          <button type="button" disabled={shortcutBusy} onclick={chooseOverlaySelection}>Envoyer à l’overlay · {Math.min(overlayRelics.length, 6)} sur {overlayRelics.length}</button>
        {/if}
        {#if nativePreview}
          <button type="button" disabled={pickerFilterBusy} onclick={sendPickerFilters}>Appliquer les filtres à la sélection en mission</button>
          {#if pickerFilters}
            <button type="button" disabled={pickerFilterBusy} onclick={() => applyPickerFilters(null)}>Effacer les filtres de sélection en mission</button>
          {/if}
        {/if}
        {#if layout.market && quoteBatch.length}
          <button type="button" disabled={quoteJob !== null} onclick={() => loadQuotes(quoteBatch)}>Charger les prix · {quoteBatch.length} {quoteBatch.length === 1 ? 'carte' : 'cartes'}</button>
        {/if}
        <button aria-expanded={editLayout} aria-controls={editLayout ? 'relic-layout' : undefined}
          onclick={() => { editLayout = !editLayout; }}>Modifier la disposition</button>
      </div>
    </header>
    <p role="status">{pickerFilterMessage}</p>
    {#if editLayout}
      <fieldset id="relic-layout" class="relic-layout">
        <legend>Disposition des reliques</legend>
        <div class="layout-presets" role="group" aria-label="Préréglages de disposition">
          {#each layoutPresets as [label, preset] (label)}
            <button type="button" aria-pressed={sameLayout(layout, preset)} onclick={() => setRelicLayout(preset)}>{label}</button>
          {/each}
          <button type="button" disabled={!previousLayout} onclick={() => previousLayout && setRelicLayout(previousLayout, false)}>Annuler le dernier changement</button>
        </div>
        {#each layoutOptions as [key, label] (key)}
          <div class="layout-check">
            <input id={'relic-layout-' + key} type="checkbox" checked={layout[key]}
              onchange={(event) => setRelicLayout({ ...layout, [key]: event.currentTarget.checked })}>
            <label for={'relic-layout-' + key}>{label}</label>
          </div>
        {/each}
        <label for="relic-filter-position">Position des filtres</label>
        <select id="relic-filter-position" value={layout.filtersAfterGrid ? 'after' : 'before'}
          disabled={!layout.filters}
          onchange={(event) => setRelicLayout({ ...layout, filtersAfterGrid: event.currentTarget.value === 'after' })}>
          <option value="before">Avant les cartes</option>
          <option value="after">Après les cartes</option>
        </select>
        {#if layoutError}<p class="notice" role="status">{layoutError}</p>{/if}
      </fieldset>
    {/if}
    {#if previewError}<p class="notice" role="alert">{previewError}</p>{/if}
    {#if shortcutError}<p class="notice" role="alert">{shortcutError}</p>{/if}
    {#if shortcut}
      <div class="relic-overlay-status">
        <p role="status">Ctrl + Alt + T dans Warframe · {shortcut.selection
          ? `${shortcut.selection.rows.length} reliques sur ${shortcut.selection.total}`
          : `${shortcut.payload.name} · ${shortcut.payload.grade}`}</p>
        <button type="button" disabled={shortcutBusy} onclick={() => setRelicShortcut(null)}>Désactiver le raccourci</button>
      </div>
    {/if}
    {#if previewKey !== null}
      <button disabled={previewBusy} onclick={() => updateRelicPreview(null, null)}>Masquer l’aperçu</button>
    {/if}
    <span class="sr-only" role="status">{quoteStatus}</span>
    {#if quoteFromSnapshot}<p class="notice">Estimations des ventes clôturées sur 48 h</p>{/if}
    {#if quoteJob}<progress aria-label="Consultation des prix des récompenses"></progress>{/if}
    {#if quoteIssue}<p class="notice" role="status">Prix des récompenses · {quoteIssue}</p>{/if}
    <span class="sr-only" role="status">{sortStatus}</span>
    {#if squad > 1}<p class="mode">Chances de voir la récompense au moins une fois avec le même raffinement pour toute l’escouade.</p>{/if}
    {#each relicSections as section (section)}
      {#if section === 'filters'}
        {#if layout.filters}
          <details data-relic-section="filters" class="relic-filters" class:stick={!layout.filtersAfterGrid}
            bind:offsetHeight={relicFilterHeight} open={!layout.filtersCollapsed}
            ontoggle={(event) => setRelicLayout({ ...layout, filtersCollapsed: !event.currentTarget.open })}>
            <summary>Filtres des reliques</summary>
            {@render relicFilters()}
          </details>
        {/if}
      {:else}
        <section data-relic-section="grid" aria-label="Cartes de reliques"
          style:--relic-filter-offset={(layout.filters && !layout.filtersAfterGrid ? relicFilterHeight : 0) + 'px'}>
          {@render relicGrid()}
        </section>
      {/if}
    {/each}
    {#snippet relicFilters()}
    <div class="eras" aria-label="Ère de relique">
      {#each eras as label}
        <button aria-pressed={era === label} onclick={() => { era = label; limit = 24; writeRelicEra(label, eras); }}>{label}</button>
      {/each}
    </div>
    <search class="filters" aria-label="Filtres des reliques" onchange={(event) => {
      if (event.target.closest('.relic-sort')) return;
      limit = 24;
      selections = {};
    }}>
      <div class="search filter-field">
        <label for="relic-query">Recherche</label>
        <input id="relic-query" type="search" maxlength="200" bind:value={query} placeholder="Relique, récompense ou raffinement"
          aria-describedby={refinementSearch ? 'relic-search-refinement' : undefined} oninput={() => { limit = 24; }}>
      </div>
      <label>Stock<select bind:value={ownership} disabled={!source} aria-describedby={!source ? 'relic-stock-unavailable' : undefined}><option value="owned">Possédées</option><option value="all">Toutes</option><option value="missing">Non possédées</option></select></label>
      <label>Rareté<select bind:value={rarity}><option value="any">Toutes</option><option value="Common">Commune</option><option value="Uncommon">Peu commune</option><option value="Rare">Rare</option></select></label>
      <div class="filter-field">
        <label for="reward-stock">Récompenses</label>
        <select id="reward-stock" bind:value={rewardStock} aria-describedby={!source ? 'relic-stock-unavailable' : [goalsWarning && 'relic-goals-unavailable', masteryWarning && 'relic-mastery-unavailable'].filter(Boolean).join(' ') || undefined} disabled={!source}>
          <option value="any">Toutes</option><option value="held">Au moins une en stock</option><option value="missing">Au moins une hors stock</option>
          <option value="goal" disabled={goalsWarning !== null}>Pour mes fabrications</option>
          <option value="mastery" disabled={masteryWarning !== null}>Pour ma maîtrise</option>
        </select>
      </div>
      <label>Raffinement<select bind:value={refinement}><option value="owned">Meilleur possédé</option><option value="all">Intacte par défaut</option>{#each grades as grade, index}<option value={index}>{grade}</option>{/each}</select></label>
      <div class="filter-field">
        <label for="relic-copies">Copies</label>
        <select id="relic-copies" bind:value={copies} disabled={!source} aria-describedby={!source ? 'relic-stock-unavailable' : undefined}>
          <option value="any">Toutes</option>
          {#each copyThresholds as threshold (threshold)}
            <option value={threshold}>Plus de {threshold}</option>
          {/each}
        </select>
      </div>
      <label>Disponibilité<select bind:value={vault}><option value="any">Toutes</option><option value="vaulted">Archivées</option><option value="open">Non archivées</option><option value="unknown">Inconnue</option></select></label>
      <label>Escouade<select bind:value={squad}><option value={1}>Solo</option><option value={2}>2 joueurs</option><option value={3}>3 joueurs</option><option value={4}>4 joueurs</option></select></label>
      <div class="filter-field relic-sort">
        <label for="relic-sort">Tri</label>
        <div class="relic-sort-controls">
          <select id="relic-sort" value={sort} onchange={(event) => {
            const criterion = event.currentTarget.value;
            changeSort(criterion, criterion === 'tier' || criterion === 'name' ? 1 : -1);
          }}>
            {#each sortOptions as [value, label] (value)}
              <option {value}>{label}</option>
            {/each}
          </select>
          <button type="button" aria-label="Ordre décroissant" aria-pressed={sortDirection === -1}
            title={sortDirection === 1 ? 'Ordre croissant' : 'Ordre décroissant'}
            onclick={() => changeSort(sort, -sortDirection)}>{sortDirection === 1 ? '↑' : '↓'}</button>
        </div>
      </div>
    </search>
    {#if refinementSearch}<p id="relic-search-refinement">Le raffinement saisi filtre les exemplaires possédés. Le sélecteur Raffinement reste appliqué à l’affichage.</p>{/if}
    {#if !source}<p id="relic-stock-unavailable">Le catalogue reste consultable. Charge un inventaire pour filtrer les reliques et les récompenses par stock.</p>{/if}
    {#if goalsWarning}<p class="notice" id="relic-goals-unavailable">Besoins de fabrication indisponibles · {goalsWarning}</p>{/if}
    {#if source && masteryWarning}<p class="notice" id="relic-mastery-unavailable">Besoins de maîtrise indisponibles · {masteryWarning}</p>{/if}
    {#if message}<p class="notice" role="status">{message}</p>{/if}
    {/snippet}
    {#snippet relicGrid()}
    {#if results.length === 0}<p class="empty" role="status">{busy ? 'Chargement des reliques…' : 'Aucune relique pour ces filtres.'}</p>{/if}
    <div class="cards relic-cards" class:wide={layout.wide} class:text-only={!layout.images}>
      {#each results.slice(0, limit) as {relic, ducats, platinum, ratio, quote} (relic.id)}
        {@const grade = selection(relic)}
        {@const drops = sortRelicRewards(rewards(relic))}
        <article>
          <div class="card-heading">
            <div class="relic-title">
              {#if layout.images}<RelicImage image={relic.image} size={36} />{/if}
              <div><h2>{relic.name}</h2><span class:archived={relic.vaulted} class="tag">{relic.vaulted === true ? 'Archivée' : relic.vaulted === false ? 'Non archivée' : 'Disponibilité inconnue'}</span></div>
            </div>
            <div class="metric">
              {relic.unrefined ? 'Sans raffinement' : grades[grade]}
              {#if layout.market}
                {#if ducats !== null}<small>{percentage.format(ducats)} ducats moyens</small>{/if}
                {#if platinum !== null}<small>{percentage.format(platinum)} platines estimés</small>{/if}
                {#if ratio !== null}<small title="Ducats moyens divisés par les platines estimés des récompenses">{percentage.format(ratio)} ducats / p</small>{/if}
              {/if}
            </div>
          </div>
          {#if layout.market && drops.some((reward) => reward.item_id)}
            <details class="relic-quotes">
              <summary>Prix des récompenses</summary>
              {#if quote}
                <p>{quote.sourceLabel} · consultées à {quote.observed}</p>
              {/if}
              <ul>
                {#each drops as reward}
                  {@const unit = quote?.prices[reward.item_id]}
                  <li>
                    <span>{reward.name}</span>
                    <strong>{unit === undefined ? 'Non consulté' : unit === null ? 'Indisponible' : unit === 0 ? 'Non échangeable' : percentage.format(unit) + ' p'}</strong>
                    {#if reward.item_id && unit !== 0 && reward.item_id !== '/Lotus/Types/Recipes/Components/FormaBlueprint'}
                      <button type="button" aria-label={'Voir les offres de ' + reward.name} disabled={previewBusy}
                        onclick={() => showMarket({ id: reward.item_id, name: reward.name })}>Voir les offres</button>
                    {/if}
                  </li>
                {/each}
              </ul>
              {#if quote && platinum === null}<p>Estimation indisponible pour cette table.</p>{/if}
              <button disabled={quoteJob !== null} onclick={() => loadQuotes([relic], quote?.complete)}>
                {quoteJob?.includes(quoteKey(relic)) ? 'Consultation…' : quote?.complete ? 'Actualiser les prix' : 'Charger les prix'}
              </button>
            </details>
          {/if}
          {#if drops.length}
            <ul class="rewards" aria-label="Récompenses">
              {#each drops as reward}
                <li class:rare={reward.rarity === 'Rare'} class:uncommon={reward.rarity === 'Uncommon'} class:held={reward.owned === true}
                  title={[rarityName(reward.rarity), rewardStockName(reward.owned)].filter(Boolean).join(' · ')}>
                  {#if layout.images}<RelicImage image={reward.image} fallback={reward.fallback_image} size={34} />{/if}
                  <span>{reward.name}</span>
                  {#if layout.odds}<strong>{percentage.format(chance(reward.chance))} %</strong>{/if}
                    {#if rewardStock === 'mastery' && reward.mastery_missing !== null}
                      <span class="reward-goal">Maîtrise ×{reward.mastery_missing}</span>
                    {:else if reward.goal_missing !== null}
                    <span class="reward-goal">À récolter ×{reward.goal_missing}</span>
                  {:else if reward.owned === true}
                    <span class="reward-stock">En stock</span>
                  {/if}
                </li>
              {/each}
            </ul>
          {:else}
            <p class="empty table-missing">Table de récompenses indisponible.</p>
          {/if}
          {#if relic.other}<p>{relic.other} en stock{relic.unrefined ? '' : ' · Raffinement non renseigné'}</p>{/if}
          {#if !relic.unrefined}
          <div class="grades" aria-label="Raffinement">
            {#each grades as name, index}
              <button title={name} aria-label={name + ', ' + relic.counts[index] + ' en stock'} aria-pressed={grade === index}
                disabled={typeof refinement === 'number' || (refinement === 'owned' ? !relic.counts[index] : !relic.variants[index])}
                onclick={() => { selections[relic.id] = index; }}>
                {['Int.', 'Exc.', 'Imp.', 'Écl.'][index]} <b>{relic.counts[index]}</b>
              </button>
            {/each}
          </div>
          {/if}
          {#if drops.length > 0}
            <div class="relic-preview">
              <button type="button" aria-haspopup="dialog" aria-label={'Détails · ' + relic.name}
                onclick={(event) => { event.currentTarget.focus(); detailedRelic = relic.id; }}>Détails</button>
              <button type="button" aria-label={'Sources de butin · ' + relic.name}
                disabled={previewBusy} onclick={() => showRelicSources(relic)}>Sources de butin</button>
              {#if !relic.unrefined && nativePreview && drops.length <= 6}
              <button type="button" aria-label={'Aperçu de ' + relic.name + ' · ' + grades[grade]}
                aria-pressed={previewKey === relicPreviewKey(relic, grade)} disabled={previewBusy}
                onclick={() => setRelicPreview(relic, grade, drops)}>Aperçu</button>
              <button type="button" aria-label={'Dans Warframe · ' + relic.name + ' · ' + grades[grade]}
                aria-pressed={shortcut?.key === relicPreviewKey(relic, grade)} disabled={shortcutBusy}
                onclick={() => chooseOverlayRelic(relic, grade, drops)}>Dans Warframe</button>
              {/if}
            </div>
          {/if}
        </article>
      {/each}
    </div>
    {#if results.length > limit}<button class="more" onclick={() => { limit += 24; }}>Afficher 24 de plus</button>{/if}
    {/snippet}
    {#if detailRelic}
      <RelicDetail relic={detailRelic} initialGrade={selection(detailRelic)} initialSquad={squad}
        {grades} {quoteFor} quoteBusy={quoteJob !== null} {quoteIssue}
        onLoadQuotes={(drops, force) => loadQuotes([detailRelic], force, () => drops)}
        onMarket={showMarket} onSources={showItemSources} onClose={() => { detailedRelic = null; }} />
    {/if}
    {/if}
  </main>
</div>

{#if inventorySetup}
  <InventorySetup onComplete={() => { inventorySetup = null; }}
    onCancel={inventorySetup === 'settings' ? () => { inventorySetup = null; } : undefined} />
{/if}

<style>
  .relic-header-actions { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: .5rem; }
  .relic-layout { display: flex; flex-wrap: wrap; align-items: center; gap: .65rem 1rem; margin: .9rem 0 0; min-inline-size: 0; border: 1px solid var(--border); border-radius: 8px; }
  .layout-presets { display: flex; flex: 1 0 100%; flex-wrap: wrap; gap: .5rem; }
  .layout-check { display: flex; align-items: center; gap: .35rem; }
  .layout-check input { accent-color: var(--accent); }
  .relic-filters { background: var(--panel); padding-block: .4rem; }
  .relic-filters > summary { cursor: pointer; margin-block-end: .4rem; }
  @media (min-height: 700px) {
    .relic-filters.stick { position: sticky; inset-block-start: 0; z-index: 2; }
    [data-relic-section=grid] :is(button, summary) { scroll-margin-block-start: var(--relic-filter-offset); }
  }
  .relic-cards.wide { grid-template-columns: minmax(0, 1fr); }
  .relic-cards.text-only :global(.rewards li) { min-height: 0; }
  .relic-sort-controls { display: flex; gap: .3rem; }
  .relic-sort-controls button { flex: 0 0 auto; padding-inline: .55rem; }
  .relic-preview, .relic-overlay-status { display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; margin-top: .55rem; }
  .relic-preview button { padding-block: .25rem; }
  .relic-quotes li { flex-wrap: wrap; align-items: baseline; }
  .relic-quotes li span { flex: 1 1 9rem; }
  .relic-quotes li button { margin-top: 0; }
</style>
