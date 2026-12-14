<script>
  import { choice, readView, saveView } from './viewPreferences.js';
  import { onMount, tick, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { dayInRange, dayKey, historyRange } from './historyDates.js';
  import { chartWindow, fillTradeChartMonths, summarizeHistoryCounter } from './historyChart.js';
  import { localSession } from './historySession.js';
  import { compareTradeYears, groupTradeFlows, recentTradeDays, summarizeTrades, tradePeriod } from './tradeSummary.js';
  import { ledgerSelection, newestFirst } from './tradeLedgerFilter.js';
  import TradeDateRange from './TradeDateRange.svelte';
  import TradeRowEditor from './TradeRowEditor.svelte';
  import TradeLedgerTable from './TradeLedgerTable.svelte';
  import TradeFlowChart from './TradeFlowChart.svelte';
  import TradePartners from './TradePartners.svelte';
  import TradeYearCompare from './TradeYearCompare.svelte';
  import { fifoCostBasis as estimateLots, topItems } from '../../src/lib/stats/tradeAnalytics.ts';
  import TradeSummaryStrip from './TradeSummaryStrip.svelte';
  import TradeGlobalPanel from './TradeGlobalPanel.svelte';
  import TradeCategories from './TradeCategories.svelte';
  import StatsResourcePicker from './StatsResourcePicker.svelte';
  import HistoryChart from './HistoryChart.svelte';
  import { DEFAULT_STAT_RESOURCE_IDS, STAT_RESOURCES } from '../../config/shared/statsTypes.ts';
  import PersonalLoadouts from './PersonalLoadouts.svelte';
  import { averagePrice, fifoCostBasis, summarizeTradeItems } from './tradeItems.js';
  import platinumIcon from '../../assets/Platinum.png?no-inline';
  import ducatsIcon from '../../assets/icons/misc/ducats.png?no-inline';
  import ayaIcon from '../../assets/icons/misc/aya.webp?no-inline';
  import creditsIcon from '../../assets/Bounties/Credits.png?no-inline';
  import endoIcon from '../../assets/Bounties/Endo.png?no-inline';
  import vitusIcon from '../../assets/icons/misc/vitus.png?no-inline';
  import kuvaIcon from '../../assets/icons/misc/KuvaVariantIconRendered.png?no-inline';
  import relicIcon from '../../assets/world-icons/relic-lith.png?no-inline';
  import tradeIcon from '../../assets/icons/misc/trade.png?no-inline';

  let { mode, data = $bindable(null), localTrades = $bindable(null), tradeSource = $bindable('ledger'),
    statsTrades = null, openStatsTrades, onSources } = $props();
  const trading = $derived(mode === 'trades');
  const layoutKey = 'wfhelper-rust:stats-layout';
  const sections = [['summary', 'Résumé'], ['charts', 'Graphiques'], ['trades', 'Échanges']];
  const defaults = { summary: true, charts: true, trades: true, chartsFirst: false };
  function readLayout() {
    try {
      const saved = JSON.parse(localStorage.getItem(layoutKey));
      const next = Object.fromEntries(Object.entries(defaults).map(([key, fallback]) =>
        [key, typeof saved?.[key] === 'boolean' ? saved[key] : fallback]));
      if (next.summary || next.charts) return next;
    } catch { /* use the default layout */ }
    return { ...defaults };
  }
  let layout = $state(readLayout());
  let editing = $state(false);
  let layoutError = $state(false);
  function setLayout(next) {
    layout = next;
    try {
      localStorage.setItem(layoutKey, JSON.stringify(next));
      layoutError = false;
    } catch { layoutError = true; }
  }
  const compact = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  function balanceLabel(raw) {
    if (raw == null) return '—';
    const value = BigInt(raw);
    if (value >= 1000000n) return compact.format(Number(value) / 1000000) + ' M';
    if (value >= 100000n) return compact.format(Number(value) / 1000) + ' k';
    return display(value);
  }
  const statsViewKey = 'wfhelper-rust:stats-view';
  const statsChartsKey = 'wfhelper-rust:stats-chart-resources';
  const resourceLabels = {
    plat: 'Platine', ducats: 'Ducats', aya: 'Aya', credits: 'Crédits', endo: 'Endo',
    vitus: 'Essence de Vitus', kuva: 'Kuva', regalAya: 'Aya royal', voidTraces: 'Vestiges du Néant',
    steelEssence: 'Essence d’acier', rivenSliver: 'Fragment de Riven', vosfor: 'Vosfor',
    nitain: 'Extrait de Nitain', forma: 'Forma', argonCrystal: 'Cristal d’argon', orokinCell: 'Cellule Orokin',
    tellurium: 'Tellure', somaticFibers: 'Fibres somatiques', hexenon: 'Hexenon',
    narmerIsoplast: 'Isoplaste Narmer', cetusWisp: 'Feu follet de Cetus', pathosClamp: 'Pince de Pathos',
  };
  const catalogResources = STAT_RESOURCES.map(({ id }) => [id, resourceLabels[id] ?? id]);
  const chartIcons = { plat: platinumIcon, ducats: ducatsIcon, aya: ayaIcon, credits: creditsIcon,
    endo: endoIcon, vitus: vitusIcon, kuva: kuvaIcon, relics: relicIcon, trades: tradeIcon };
  let profile = $state(readStatsProfile());

  function readStatsProfile() {
    try { return localStorage.getItem(statsViewKey) === 'profile'; }
    catch { return false; }
  }

  function selectStatsView(next) {
    profile = next;
    try { localStorage.setItem(statsViewKey, next ? 'profile' : 'tracking'); }
    catch {}
    if (!next && !archiveRail) void loadLedger();
  }
  const count = new Intl.NumberFormat('fr-FR');
  const signed = new Intl.NumberFormat('fr-FR', { signDisplay: 'exceptZero' });
  const display = (amount, formatter = count) => amount == null ? '—' : formatter.format(BigInt(amount));
  const time = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  const tradeDay = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeZone: 'UTC' });
  const tradeMonth = new Intl.DateTimeFormat('fr-FR', { month: 'long', year: 'numeric', timeZone: 'UTC' });

  const statsPresets = [7, 14, 30, 90, 180, 365].map(value => [value, value + ' j']);
  const presets = $derived([['all', 'Tout'], ...statsPresets]);
  const saved = untrack(() => readView(trading ? 'trades' : 'stats'));
  const savedTradePeriod = () => choice(saved.period, ['ytd', 'all', 30, 90, 365, 'lastYear']);
  const savedStatsPeriod = () => choice(saved.period, presets.map(([id]) => id), 30);
  const startingPreset = untrack(() => {
    if (trading) return tradeSource === 'ledger' ? savedTradePeriod() : 'all';
    return data ? 'all' : savedStatsPeriod();
  });
  // A stats graph spans N intervals, so it includes one more boundary than a trade ledger.
  function windowFor(value, utc) {
    return historyRange(!trading && typeof value === 'number' ? value + 1 : value, new Date(), !trading && utc);
  }
  const startingRange = untrack(() => windowFor(startingPreset, data?.basis === 'Jours UTC'));
  const pageSize = 40;
  let busy = $state(false);
  let exporting = $state(false);
  let exportStatus = $state('');
  let exportError = $state('');
  let error = $state('');
  let start = $state(startingRange.from);
  let end = $state(startingRange.to);
  let preset = $state(startingPreset);
  const reversed = $derived(Boolean(start && end && start > end));

  let query = $state('');
  let type = $state('');
  let resource = $state('');
  let metric = $state(choice(saved.metric, ['delta', 'balance']));
  let showBalance = $state(saved.showBalance !== false);
  let showChange = $state(saved.showChange !== false);
  let chartSelection = $state.raw(readChartSelection());
  let picker = $state(null);
  let expanded = $state(null);
  let expandedKey = $state('');
  let page = $state(0);
  let granularity = $state(choice(saved.granularity, ['day', 'month']));
  let flowPage = $state(0);
  let flowSelection = $state('');
  let itemPage = $state(0);
  let status = $state(null);
  let localStats = $state.raw(null);
  let localClock = $state.raw(new Date());
  let showArchive = $state(Boolean(data));
  let localPending = false;
  let localWarning = $state('');
  const localTradeHelp = 'Échanges de provenance « live » enregistrés dans le registre local. Les imports RGPD n’alimentent pas ce compteur.';
  let ledgerBusy = $state(false);
  let ledgerError = $state('');
  let ledgerMessage = $state('');
  let railKind = $state(choice(saved.railKind, ['', 'Vente', 'Achat', 'Échange']));
  let railQuery = $state('');
  let railLimit = $state(pageSize);
  let pendingImport = $state.raw(null);
  let ledgerFileInput = $state(null);
  let ledgerPreviewHeading = $state(null);
  let ledgerPreviewDialog = $state(null);
  let editRow = $state.raw(null);
  let editForm = $state(null);
  let editDialog = $state(null);
  let editButton = null;
  const tradeKinds = { Vente: 'sale', Achat: 'purchase', Échange: 'trade' };
  const usingLedger = $derived(trading && tradeSource === 'ledger');
  // Never apply an archive's dates to live history or save custom calendar dates.
  $effect(() => {
    if (trading && !usingLedger) return;
    if ((trading || !showArchive) && preset !== 'custom') saved.period = preset;
    if (trading) saveView('trades', { period: saved.period, granularity });
    else saveView('stats', { period: saved.period, metric, showBalance, showChange, railKind });
  });
  const archiveRail = $derived(showArchive && data?.tradeArchive != null);
  const railSource = $derived(trading ? [] : newestFirst((archiveRail ? data.tradeArchive : localTrades)?.rows ?? []));
  const railCounts = $derived.by(() => {
    const all = railSource;
    const counts = { '': all.length };
    for (const row of all) counts[row.kind] = (counts[row.kind] ?? 0) + 1;
    return counts;
  });
  const railRows = $derived(ledgerSelection(railSource, railQuery, railKind, !archiveRail));
  const usingStats = $derived(trading && tradeSource === 'stats' && statsTrades?.rows?.length > 0);
  const activeData = $derived(trading ? (usingLedger ? localTrades : usingStats ? statsTrades : data) : showArchive ? data : localStats?.snapshot);
  const session = $derived(!trading && !showArchive
    ? localSession(localStats?.snapshot, localClock) : null);
  let followedFile = $state('');
  let followWarning = $state('');
  let followBusy = $state(false);
  let pollPending = false;
  let followGeneration = 0;
  let seenRevision = null;
  let unmounted = false;
  const resources = $derived(trading ? [] :
    [...new Map((activeData?.rows ?? []).flatMap(row => row.resources.map(entry => [entry.id, entry.label])))]);
  const filtered = $derived.by(() => {
    if (reversed) return [];
    return (activeData?.rows ?? []).filter(row => {
      const day = trading ? dayKey(new Date(row.date)) : row.date;
      return dayInRange(day, start, end) && (trading || !resource || row.resources.some(entry => entry.id === resource));
    });
  });
  const flows = $derived(trading ? groupTradeFlows(filtered, granularity) : []);
  const selectedFlow = $derived(flows.find(flow => flow.period === flowSelection));
  const rows = $derived(selectedFlow ? filtered.filter(row => tradePeriod(row.date, granularity) === selectedFlow.period) : filtered);
  const ledgerRows = $derived(trading ? newestFirst(rows) : []);
  const exportRowsInView = $derived(trading ? ledgerSelection(ledgerRows, query, type, usingLedger) : rows);
  const activeDays = $derived(trading ? new Set(rows.map(row => tradePeriod(row.date))).size : 0);
  const flowPages = $derived(Math.max(1, Math.ceil(flows.length / pageSize)));
  const activeFlowPage = $derived(Math.min(flowPage, flowPages - 1));
  const visibleFlows = $derived(flows.slice(activeFlowPage * pageSize, (activeFlowPage + 1) * pageSize));
  const pages = $derived(Math.max(1, Math.ceil(rows.length / pageSize)));
  const activePage = $derived(Math.min(page, pages - 1));
  const visible = $derived(rows.slice(activePage * pageSize, (activePage + 1) * pageSize));
  const tradeTotals = $derived(trading ? summarizeTrades(rows) : null);
  const recentDays = $derived(trading && activeData ? recentTradeDays(activeData.rows, localClock) : []);
  const todayTrades = $derived(recentDays.at(-1));
  const yearComparison = $derived(trading && activeData?.rows.length ? compareTradeYears(activeData.rows) : null);
  const tradeItems = $derived(trading ? summarizeTradeItems(rows) : null);
  let showCostBasis = $state(false);
  const costBasis = $derived(trading && activeData?.rows.length ? fifoCostBasis(activeData.rows) : null);
  const monthlyFlows = $derived(trading ? fillTradeChartMonths(groupTradeFlows(filtered, 'month'), start, end) : []);
  function displayTradeCents(value) {
    if (value === null) return 'Inconnue';
    const magnitude = value < 0n ? -value : value;
    return (value < 0n ? '−' : '') + count.format(magnitude / 100n)
      + ',' + (magnitude % 100n).toString().padStart(2, '0') + ' p';
  }
  const matchingItems = $derived.by(() => {
    const term = query.trim().toLocaleLowerCase();
    return tradeItems?.items.filter(item => !term || [...item.aliases].some(value => value.includes(term))) ?? [];
  });
  const itemPages = $derived(Math.max(1, Math.ceil(matchingItems.length / pageSize)));
  const activeItemPage = $derived(Math.min(itemPage, itemPages - 1));
  const visibleItems = $derived(matchingItems.slice(activeItemPage * pageSize, (activeItemPage + 1) * pageSize));
  const activityRows = $derived(trading ? [] : (activeData?.rows ?? []).filter(row => dayInRange(row.date, start, end)));
  const chartRows = $derived(chartWindow(activityRows, start, end));
  const priorReading = $derived(!trading && start ? activeData?.rows.reduce((last, row) =>
    row.date < start && (!last || row.date > last.date) ? row : last, null) : null);
  const activityCounters = [['relics', 'Reliques ouvertes'], ['trades', 'Échanges quotidiens']];
  const chartResources = $derived([...new Map([...catalogResources, ...resources])]);
  const selectedChartIds = $derived(chartSelection ?? DEFAULT_STAT_RESOURCE_IDS);
  const visibleResources = $derived(chartResources.filter(([id]) => selectedChartIds.includes(id)));
  const sessionResources = $derived(new Map(session?.resources.map(entry => [entry.id, entry]) ?? []));
  const chartCards = $derived([
    ...visibleResources.map(entry => ({ key: entry[0], resource: entry })),
    ...activityCounters.map(counter => ({ key: counter[0], counter })),
  ]);
  const expandedChart = $derived(chartCards.find(card => card.key === expandedKey));
  // Adapt local ledger rows without passing partner names or altering the ledger.
  const events = $derived((trading ? rows : []).map(row => ({
    date: new Date(row.date).toISOString(),
    type: row.kind === 'Vente' ? 'sale' : row.kind === 'Achat' ? 'purchase' : 'trade',
    platChange: Number(row.platinum),
    incomplete: row.itemsIncomplete,
    items: row.items.map(item => ({
      displayName: item.name, internalName: item.internalName ?? '', wfmSlug: item.marketSlug,
      count: Number(item.quantity), direction: item.direction === 'Donné' ? 'given' : item.direction === 'Reçu' ? 'received' : null,
    })),
  })));
  const priced = $derived(events.filter(event => !event.incomplete && Number.isSafeInteger(event.platChange)
    && event.items.every(item => item.direction && Number.isSafeInteger(item.count) && item.count > 0)));
  const soldRanking = $derived(topItems(priced, 'sold'));
  const boughtRanking = $derived(topItems(priced, 'bought'));
  const estimatedLots = $derived.by(() => {
    if (!trading || !priced.length || priced.length !== events.length ||
        tradeTotals.volume > BigInt(Number.MAX_SAFE_INTEGER) / 100n) return null;
    const result = estimateLots(priced);
    if (![result.heldUnits, result.swappedUnits, result.soldUnits].every(Number.isSafeInteger)) return null;
    const cents = value => BigInt(Math.round(value * 100));
    return {
      revenue: cents(result.matchedRevenue),
      margin: result.matchedUnits ? cents(result.estimatedMargin) : null,
      unknown: result.unpricedUnits, unpriced: cents(result.unpricedRevenue),
      held: result.heldUnits, heldCost: cents(result.heldCost), swapped: result.swappedUnits,
    };
  });
  const topMoved = $derived.by(() => {
    return (tradeItems?.items ?? []).map(item => ({ ...item, quantity: item.sold + item.bought + item.swappedIn + item.swappedOut }))
      .filter(item => item.quantity > 0n)
      .sort((a, b) => a.quantity === b.quantity ? a.name.localeCompare(b.name, 'fr') : a.quantity > b.quantity ? -1 : 1)
      .slice(0, 8);
  });

  function readChartSelection() {
    try {
      const saved = JSON.parse(localStorage.getItem(statsChartsKey) ?? 'null');
      return Array.isArray(saved) ? [...new Set(saved.filter(id => typeof id === 'string').slice(0, 100))] : null;
    } catch { return null; }
  }

  function chooseChartResources(next) {
    chartSelection = next;
    try { localStorage.setItem(statsChartsKey, JSON.stringify(next)); } catch {}
  }


  async function expandChart(key) {
    expandedKey = key;
    await tick();
    if (expanded?.isConnected && !expanded.open) expanded.showModal();
  }

  function moveExpanded(delta) {
    const index = chartCards.findIndex(card => card.key === expandedKey);
    if (index >= 0) expandedKey = chartCards[(index + delta + chartCards.length) % chartCards.length].key;
  }

  function flowLabel(period, grouping = granularity) {
    return grouping === 'month' ? tradeMonth.format(new Date(period + '-01T00:00:00Z'))
      : tradeDay.format(new Date(period + 'T00:00:00Z'));
  }

  function resetFlow() {
    flowSelection = '';
    flowPage = 0;
    itemPage = 0;
  }

  function selectFlow(period) {
    flowSelection = period;
    page = itemPage = 0;
    requestAnimationFrame(() => status?.focus());
  }

  function displayAverage(amount, units) {
    const value = averagePrice(amount, units);
    return value ? `${display(value[0])},${value[1]}` : '—';
  }

  function displayVariation(value) {
    if (value === null) return '—';
    const sign = value < 0n ? '−' : value > 0n ? '+' : '';
    const absolute = value < 0n ? -value : value;
    return `${sign}${display(absolute / 10n)},${absolute % 10n} %`;
  }

  function applyPreset(value) {
    const range = windowFor(value, activeData?.basis === 'Jours UTC');
    start = range.from;
    end = range.to;
    preset = value;
    page = 0;
    resetFlow();
  }

  function chooseStatsMode(archive) {
    if (showArchive === archive) return;
    showArchive = archive;
    resource = '';
    applyPreset(archive ? 'all' : savedStatsPeriod());
  }

  async function pollLocalStats() {
    const now = new Date();
    if (!showArchive && typeof preset === 'number' && dayKey(now) !== dayKey(localClock)) applyPreset(preset);
    localClock = now;
    if (localPending) return;
    localPending = true;
    try {
      const next = await invoke('local_inventory_stats', { seen: localStats?.revision ?? null });
      if (!unmounted) {
        if (localStats && localStats.revision !== next.revision && !profile && !archiveRail) void loadLedger();
        localStats = { ...next, snapshot: next.snapshot ?? localStats?.snapshot };
        localWarning = next.warning ?? '';
      }
    } catch (reason) {
      if (!unmounted) localWarning = String(reason);
    } finally { localPending = false; }
  }

  function applyStatsSource(result) {
    followedFile = result?.filename ?? '';
    followWarning = result?.warning ? 'Dernier historique valide conservé · ' + result.warning : '';
    seenRevision = result?.revision ?? null;
    if (result?.snapshot) {
      const basisChanged = data && data.basis !== result.snapshot.basis;
      data = result.snapshot;
      if (basisChanged && showArchive && preset !== 'custom') applyPreset(preset);
    }
  }

  async function pollStats() {
    if (trading || busy || followBusy || pollPending) return;
    pollPending = true;
    const generation = followGeneration;
    try {
      const result = await invoke('poll_stats_source', { seen: seenRevision });
      if (!unmounted && !trading && generation === followGeneration) applyStatsSource(result);
    } catch (reason) {
      if (!unmounted && !trading && generation === followGeneration) followWarning = String(reason);
    } finally { pollPending = false; }
  }

  async function changeStatsFollow(stop) {
    if (busy || followBusy) return;
    followBusy = true;
    followGeneration++;
    error = '';
    try {
      if (stop) {
        await invoke('stop_stats_source');
        if (!unmounted) applyStatsSource(null);
      } else {
        const result = await invoke('choose_stats_source');
        if (result && !unmounted) {
          applyStatsSource(result);
          chooseStatsMode(true);
          applyPreset('all');
          resource = '';
        }
      }
    } catch (reason) {
      if (!unmounted) error = String(reason);
    } finally { followBusy = false; }
  }

  onMount(() => {
    if (trading) {
      void loadLedger();
      const clock = setInterval(() => {
        const now = new Date();
        if (usingLedger && preset !== 'custom' && dayKey(now) !== dayKey(localClock)) applyPreset(preset);
        localClock = now;
      }, 60_000);
      return () => { unmounted = true; clearInterval(clock); };
    }
    if (!profile) void loadLedger();
    void pollStats();
    void pollLocalStats();
    const timer = setInterval(() => {
      void pollStats();
      void pollLocalStats();
    }, 4000);
    return () => {
      unmounted = true;
      clearInterval(timer);
    };
  });

  async function importFile(event) {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = '';
    if (!file || busy || followBusy) return;
    error = '';
    if (file.size > 32 * 1024 * 1024) {
      error = 'Le fichier dépasse 32 Mio.';
      return;
    }
    busy = true;
    const requestedTrades = trading;
    if (!requestedTrades) followGeneration++;
    try {
      const result = await invoke(requestedTrades ? 'import_trades' : 'import_stats', { content: await file.text() });
      if (!requestedTrades) {
        await invoke('stop_stats_source');
        applyStatsSource(null);
      }
      data = result;
      if (requestedTrades) tradeSource = 'archive';
      if (!requestedTrades) chooseStatsMode(true);
      applyPreset('all');
      query = type = resource = '';
      page = 0;
    } catch (reason) {
      error = String(reason);
    } finally { busy = false; }
  }

  function chooseTradeSource(source) {
    if (tradeSource === source) return;
    tradeSource = source;
    pendingImport = null;
    editRow = null;
    applyPreset(source === 'ledger' ? savedTradePeriod() : 'all');
    query = type = error = exportError = exportStatus = '';
    if (source === 'ledger' && !localTrades) void loadLedger();
  }

  async function loadLedger() {
    if (ledgerBusy) return;
    ledgerBusy = true;
    ledgerError = '';
    try {
      const result = await invoke('trade_ledger_snapshot');
      if (!unmounted) localTrades = result;
    } catch (reason) {
      if (!unmounted) ledgerError = String(reason);
    } finally { ledgerBusy = false; }
  }

  async function previewLedger(event) {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = '';
    if (!file || ledgerBusy || editRow || exporting) return;
    ledgerError = ledgerMessage = '';
    pendingImport = null;
    if (file.size > 32 * 1024 * 1024) {
      ledgerError = 'Le fichier dépasse 32 Mio.';
      return;
    }
    ledgerBusy = true;
    try {
      const content = await file.text();
      const report = await invoke('trade_ledger_preview', { content });
      if (unmounted) return;
      pendingImport = { name: file.name, content, report };
      await tick();
      ledgerPreviewDialog?.showModal();
      ledgerPreviewHeading?.focus();
    } catch (reason) {
      if (!unmounted) ledgerError = String(reason);
    } finally { ledgerBusy = false; }
  }

  async function cancelLedgerPreview() {
    ledgerPreviewDialog?.close();
    pendingImport = null;
    ledgerError = '';
    await tick();
    ledgerFileInput?.focus();
  }

  async function confirmLedgerImport(event) {
    event.preventDefault();
    if (!pendingImport?.report.added || ledgerBusy) return;
    ledgerBusy = true;
    ledgerError = ledgerMessage = '';
    try {
      // Reuse the reviewed content even if the original file changed on disk.
      // The backend checks the current ledger again under the write lock.
      const { report, snapshot } = await invoke('trade_ledger_import', { content: pendingImport.content });
      if (unmounted) return;
      localTrades = snapshot;
      ledgerPreviewDialog?.close();
      pendingImport = null;
      ledgerMessage = `${report.added} ajoutés · ${report.duplicates} doublons · ${report.conflicts} conflits ignorés · ${report.rejected} échanges écartés · ${report.rejected_items} objets écartés`;
      page = 0;
      resetFlow();
      ledgerBusy = false;
      await tick();
      ledgerFileInput?.focus();
    } catch (reason) {
      if (!unmounted) ledgerError = String(reason);
    } finally { ledgerBusy = false; }
  }

  async function beginTradeEdit(row, event) {
    if (ledgerBusy || pendingImport || exporting) return;
    editButton = event.currentTarget;
    editRow = row;
    ledgerError = ledgerMessage = '';
    await tick();
    editDialog?.showModal();
    editForm?.elements.platChange.focus();
  }

  async function finishTradeEdit() {
    editDialog?.close();
    editRow = null;
    await tick();
    (editButton?.isConnected ? editButton : status)?.focus();
    editButton = null;
  }

  async function saveTrade(event) {
    event.preventDefault();
    if (!editRow || ledgerBusy) return;
    const input = new FormData(event.currentTarget);
    const patch = {};
    for (const [field, previous] of [
      ['type', tradeKinds[editRow.kind]], ['platChange', editRow.platinum],
      ['credits', editRow.credits], ['tradeTax', editRow.tax],
    ]) {
      const value = input.get(field);
      const next = field === 'type' ? value : value === '' ? null : Number(value);
      if (next !== (field === 'type' || previous == null ? previous : Number(previous))) patch[field] = next;
    }
    const partner = String(input.get('partner') ?? '').trim();
    if (partner !== (editRow.partner ?? '')) patch.partner = partner || null;
    if (!Object.keys(patch).length) {
      await finishTradeEdit();
      return;
    }
    ledgerBusy = true;
    ledgerError = ledgerMessage = '';
    try {
      const result = await invoke('trade_ledger_update', { id: editRow.id, patch });
      if (unmounted) return;
      localTrades = result;
      ledgerMessage = 'Correction enregistrée.';
      ledgerBusy = false;
      await finishTradeEdit();
    } catch (reason) {
      if (!unmounted) ledgerError = String(reason);
    } finally { ledgerBusy = false; }
  }

  async function exportRows(format) {
    const rows = exportRowsInView;
    if (busy || ledgerBusy || editRow || exporting || reversed || !rows.length) return;
    exporting = true;
    exportStatus = '';
    exportError = '';
    try {
      const file = usingLedger && format === 'trades-json'
        ? await invoke('trade_ledger_export', { ids: rows.map(row => row.id) })
        : await invoke('export_history', { format, rows, basis: activeData?.basis ?? '' });
      if (file) exportStatus = `Résultats exportés · ${file}`;
    } catch (reason) {
      exportError = String(reason);
    } finally { exporting = false; }
  }
</script>

<header class="history-heading" class:tracking={!trading && !profile}>
  <h1>{trading ? 'Analyse des échanges' : 'Statistiques'}</h1>
  {#if trading}
    <div class="history-toolbar history-actions">
      {#if usingLedger}
        <label class="history-import">Importer des échanges…
          <input type="file" accept=".json,application/json" onchange={previewLedger} bind:this={ledgerFileInput}
            aria-describedby="ledger-format" disabled={ledgerBusy || Boolean(editRow) || exporting} />
        </label>
      {:else}
        {@render archiveImport('Ouvrir une archive JSON…')}
      {/if}
      {@render exports()}
    </div>
  {/if}
</header>

{#if !trading}
  <div class="history-tabs" role="group" aria-label="Vues des statistiques">
    <button type="button" aria-pressed={!profile} onclick={() => selectStatsView(false)}>Suivi</button>
    <button type="button" aria-pressed={profile} onclick={() => selectStatsView(true)}>Personnel</button>
  </div>
{/if}
{#if !trading && profile}
  <PersonalLoadouts />
{:else}

{#if trading}
  <TradeDateRange {preset} {start} {end} {reversed} onChange={(value, range) => {
    preset = value;
    start = range.from;
    end = range.to;
    page = 0;
    resetFlow();
  }} />
  {#if reversed}<p class="notice" id="history-date-error" role="alert">La date de fin doit être égale ou postérieure à la date de début.</p>{/if}
  <fieldset class="stats-mode source-toggle" aria-label="Source des échanges">
    <label><input type="radio" name="trade-source" checked={usingLedger} onchange={() => chooseTradeSource('ledger')} disabled={busy || ledgerBusy || Boolean(editRow) || exporting} /> Registre local</label>
    <label><input type="radio" name="trade-source" checked={!usingLedger && !usingStats} onchange={() => chooseTradeSource('archive')} disabled={busy || ledgerBusy || Boolean(editRow) || exporting} /> Archive en lecture seule</label>
    {#if statsTrades?.rows?.length}
      <label><input type="radio" name="trade-source" checked={usingStats} onchange={() => chooseTradeSource('stats')} disabled={busy || ledgerBusy || Boolean(editRow) || exporting} /> Export Statistiques · lecture seule</label>
    {/if}
  </fieldset>
{/if}
{#if usingLedger}
  <p class="history-note" id="ledger-format">Prévisualise un export JSON WFHelper avant de l’ajouter. Les échanges RGPD déjà normalisés sont acceptés. Le format brut de Digital Extremes reste à vérifier.</p>
  {#if pendingImport}
    {@const report = pendingImport.report}
    <dialog class="history-dialog ledger-dialog" bind:this={ledgerPreviewDialog} aria-labelledby="ledger-preview-title"
      oncancel={(event) => { event.preventDefault(); if (!ledgerBusy) void cancelLedgerPreview(); }}>
    <form class="ledger-edit" aria-labelledby="ledger-preview-title" onsubmit={confirmLedgerImport}>
      <h2 id="ledger-preview-title" tabindex="-1" bind:this={ledgerPreviewHeading}>Aperçu de l’import</h2>
      <p>{pendingImport.name}</p>
      <p>{report.added} à ajouter · {report.duplicates} doublons · {report.conflicts} conflits à ignorer · {report.rejected} échanges écartés · {report.rejected_items} objets écartés</p>
      {#if ledgerError}<p class="notice" role="alert">{ledgerError}</p>{/if}
      <div class="trade-flow-controls">
        {#if report.added}<button type="submit" disabled={ledgerBusy}>Confirmer l’ajout au registre</button>{/if}
        <button type="button" disabled={ledgerBusy} onclick={cancelLedgerPreview}>Annuler l’aperçu</button>
      </div>
    </form>
    </dialog>
  {/if}
  {#if !localTrades && ledgerError}
    <button type="button" disabled={ledgerBusy} onclick={loadLedger}>Réessayer la lecture</button>
  {:else if localTrades && !localTrades.rows.length}
    <p>Le registre est vide. Ajoute un export d’échanges WFHelper pour commencer.</p>
  {/if}
  {#if editRow}
    <TradeRowEditor row={editRow} {tradeKinds} {time} saving={ledgerBusy} error={ledgerError}
      onSave={saveTrade} onClose={finishTradeEdit} bind:dialog={editDialog} bind:form={editForm} />
  {/if}
  <p class="history-status" role="status">{ledgerBusy ? 'Traitement du registre…' : ledgerMessage}</p>
  {#if ledgerError && !pendingImport && !editRow}<p class="notice" role="alert">{ledgerError}</p>{/if}
{/if}
{#if !trading}
  <div class="history-toolbar history-actions stats-controls" data-stats-controls>
    {@render chartDisplay()}
    <button type="button" aria-haspopup="dialog" onclick={() => picker?.showModal()}>Ressources</button>
    {@render rangePreset()}
    {@render exports()}
    {@render archiveImport('Importer AlecaFrame JSON')}
    <button type="button" class="layout-button" aria-expanded={editing} onclick={() => editing = !editing}>
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" aria-hidden="true">
        <rect x="1" y="1" width="5" height="5" rx="1"/><rect x="10" y="1" width="5" height="5" rx="1"/>
        <rect x="1" y="10" width="5" height="5" rx="1"/><rect x="10" y="10" width="5" height="5" rx="1"/>
      </svg>{editing ? 'Terminer' : 'Modifier la disposition'}
    </button>
  </div>
  {#if editing}
    <div class="history-toolbar layout-options" role="group" aria-label="Disposition des statistiques">
      {#each sections as [key, label]}
        <label><input type="checkbox" checked={layout[key]}
          disabled={(key === 'charts' && !layout.summary) || (key === 'summary' && !layout.charts)}
          onchange={event => setLayout({ ...layout, [key]: event.currentTarget.checked })} /> {label}</label>
      {/each}
      <button disabled={!layout.summary || !layout.charts} onclick={() => setLayout({ ...layout, chartsFirst: !layout.chartsFirst })}>
        {layout.chartsFirst ? 'Résumé en premier' : 'Graphiques en premier'}
      </button>
      <button onclick={() => setLayout({ ...defaults })}>Réinitialiser</button>
      {#if layoutError}<span role="alert">Disposition appliquée pour cette session.</span>{/if}
    </div>
  {/if}
  {#if !layout.charts && (showArchive || !visibleResources.length)}
    <p class="history-note">Les graphiques sont masqués. <button onclick={() => setLayout({ ...layout, charts: true })}>Afficher les graphiques</button></p>
  {/if}
  {#if showArchive && data?.tradeArchive}
    <p class="history-note" role="status">
      {data.rows.length} jour(s) · {data.tradeArchive.rows.length} échange(s) en lecture seule
      {#if data.tradeArchive.rejected} · {data.tradeArchive.rejected} écarté(s){/if}
      {#if data.tradeArchive.rows.length && openStatsTrades}
        <button onclick={openStatsTrades}>Voir les échanges de cet export</button>
      {/if}
    </p>
  {/if}

{/if}
{#if busy}<p role="status">Lecture de l’historique…</p>{/if}
{#if error}<p class="notice" role="alert">{data ? 'Historique précédent conservé · ' : ''}{error}</p>{/if}
<p class="history-status" role="status">{exportStatus}</p>
{#if exportError}<p class="notice" role="alert">{exportError}</p>{/if}

{#if trading}
  {@render historyContent()}
{:else}
  <div class="stats-content-frame">
    <div class="stats-content" class:with-rail={layout.trades} data-stats-tracking>
      <div class="stats-primary" class:charts-first={layout.chartsFirst}>
        {#if !activeData || !activeData.rows.length}
          <p class="history-note">{localWarning || (showArchive ? 'Importe une archive JSON ou sélectionne les relevés locaux.' : 'En attente d’un relevé d’inventaire.')}</p>
        {/if}
        {@render historyContent()}
      </div>
      {#if layout.trades}{@render statsTradeRail()}{/if}
    </div>
  </div>
{/if}
{/if}

{#snippet historyContent()}
{#if !trading && !showArchive && localStats}
  {#if layout.summary && !session && activeData?.rows.length}
    <p class="history-note">Aucun relevé local aujourd’hui.</p>
  {:else if layout.summary && session && visibleResources.length}
    <dl class="session-strip" aria-label="Résumé du jour">
      {#each visibleResources as [id, label] (id)}
        {@const entry = sessionResources.get(id)}
        <div data-summary-item={id}>
          <dt>{#if chartIcons[id]}<img src={chartIcons[id]} alt="" width="30" height="30" />{/if}{label}</dt>
          <dd title={display(entry?.balance)}>{balanceLabel(entry?.balance)}</dd>
          <dd class="variation" class:gain={entry?.delta > 0} class:loss={entry?.delta < 0}>{entry?.delta != null && BigInt(entry.delta) === 0n ? '+0' : display(entry?.delta, signed)} aujourd’hui</dd>
        </div>
      {/each}
    </dl>
  {/if}

{/if}

{#if activeData}
  {#if !trading && preset === 'custom'}
  <fieldset class="history-dates">
    <legend>Période</legend>
    {@render rangeBoundaries()}
    {#if reversed}<p class="notice" id="history-date-error" role="alert">La date de fin doit être égale ou postérieure à la date de début.</p>{/if}
  </fieldset>
  {/if}
  {#if selectedFlow}
    <p class="trade-flow-controls">Période sélectionnée · {flowLabel(selectedFlow.period)}
      <button type="button" onclick={() => selectFlow('')}>Retirer le filtre</button>
    </p>
  {/if}
  {#if !reversed && trading}<p class="history-note" id="history-results" role="status" tabindex="-1" bind:this={status}>{count.format(exportRowsInView.length)} / {count.format(activeData.rows.length)} transactions</p>{/if}
  {#if tradeTotals && !reversed && activeData.rows.length}
    <TradeSummaryStrip totals={tradeTotals} {activeDays} transactions={rows.length} basis={estimatedLots} best={soldRanking[0]}
      {display} {displayTradeCents} {displayVariation} />
    {@render tradeHighlights()}
  {/if}
  {#if !trading && layout.charts && !reversed && activityRows.length}
    <div class="history-charts-frame">
      <div class="history-charts" aria-label="Graphiques des statistiques">
        {#each chartCards as card (card.key)}
          <HistoryChart rows={chartRows} {priorReading} resource={card.resource} counter={card.counter} icon={chartIcons[card.key]} {showBalance} {showChange}
            onExpand={() => expandChart(card.key)} />
        {/each}
      </div>
    </div>
    <details class="history-note">
      <summary>Totaux de la période</summary>
      {#each [...activityCounters, ['days', 'Jours joués']] as [key, label]}
        {@const reading = summarizeHistoryCounter(activityRows, key)}
        <p>{label} · {display(reading.total)} ({reading.known} relevés connus)</p>
      {/each}
      {#if !showArchive && activityRows.some(row => row.relics != null)}
        Les reliques ouvertes sont estimées à partir des baisses du stock entre deux relevés.
      {/if}
    </details>
  {/if}
  {#if trading && activeData?.rows.length}
    <details class="trade-flow" bind:open={showCostBasis}>
      <summary>Coût de revient des ventes</summary>
      <p>Les ventes sont rapprochées des achats les plus anciens dans tout le journal importé. Le résultat couvre les unités pour lesquelles un coût a pu être établi.</p>
      {#if showCostBasis && costBasis}
        <dl class="trade-totals" aria-label="Coût de revient estimé">
          <div><dt>Unités rapprochées</dt><dd>{count.format(costBasis.matched)}</dd></div>
          <div><dt>Unités sans marge calculable</dt><dd>{count.format(costBasis.unknown)}</dd></div>
          <div><dt>Coût des unités rapprochées</dt><dd>{displayTradeCents(costBasis.matched ? costBasis.cost : null)}</dd></div>
          <div><dt>Marge estimée</dt><dd>{displayTradeCents(costBasis.margin)}</dd></div>
        </dl>
      {/if}
    </details>
  {/if}
  {#if trading && visibleFlows.length}
    <details class="trade-flow">
      <summary>Flux de platine par période</summary>
      <div class="trade-flow-controls" role="group" aria-label="Regrouper les flux">
        <button type="button" aria-pressed={granularity === 'day'} onclick={() => { granularity = 'day'; resetFlow(); page = 0; }}>Par jour</button>
        <button type="button" aria-pressed={granularity === 'month'} onclick={() => { granularity = 'month'; resetFlow(); page = 0; }}>Par mois</button>
      </div>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
      <div class="inventory-table trade-flow-table" role="region" aria-label="Flux de platine par période" tabindex="0">
        <table>
          <thead><tr><th scope="col">Période</th><th scope="col">Reçu</th><th scope="col">Dépensé</th><th scope="col">Solde</th><th scope="col">Transactions</th></tr></thead>
          <tbody>{#each visibleFlows as flow (flow.period)}
            <tr>
              <th scope="row"><button type="button" aria-pressed={selectedFlow?.period === flow.period}
                onclick={() => selectFlow(flow.period)}>{flowLabel(flow.period)}</button></th>
              <td>{display(flow.received)}</td><td>{display(flow.spent)}</td><td>{display(flow.balance, signed)}</td>
              <td>{count.format(flow.transactions)}</td>
            </tr>
          {/each}</tbody>
        </table>
      </div>
      {#if flowPages > 1}
        <div class="inventory-pages" aria-label="Pages des flux">
          <button type="button" disabled={activeFlowPage === 0} onclick={() => { flowPage = activeFlowPage - 1; }}>Précédente</button>
          <span>{activeFlowPage + 1} / {flowPages}</span>
          <button type="button" disabled={activeFlowPage + 1 === flowPages} onclick={() => { flowPage = activeFlowPage + 1; }}>Suivante</button>
        </div>
      {/if}
    </details>
  {/if}
  {#if trading && rows.length}
    <details class="trade-flow">
      <summary id="trade-items-summary">Bilan par objet · {count.format(matchingItems.length)} objets</summary>
      <p>Les montants et prix moyens proviennent des achats ou ventes d’un seul type d’objet identifié. Les quantités incluent aussi les lots. Une cote du marché est une estimation distincte.</p>
      <p>{display(tradeItems.unallocated)} platine sans attribution par objet
        {#if tradeItems.unidentified} · {display(tradeItems.unidentified)} unité(s) sans identifiant exploitable{/if}
      </p>
      {#if visibleItems.length}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
        <div class="inventory-table trade-items-table" role="region" aria-labelledby="trade-items-summary" tabindex="0">
          <table>
            <thead><tr>
              <th scope="col">Objet</th><th scope="col">Achats</th><th scope="col">Ventes</th>
              <th scope="col">Trocs</th><th scope="col">Observations</th>
            </tr></thead>
            <tbody>{#each visibleItems as item (item.key)}
              <tr>
                <th scope="row">{item.name}<small>{item.identifier}</small></th>
                <td>{display(item.bought)} unité(s)
                  {#if item.spent !== null}
                    <small>{display(item.spent)} pl. payés · {displayAverage(item.spent, item.pricedBought)} pl./u. sur {display(item.pricedBought)} u.</small>
                  {/if}
                </td>
                <td>{display(item.sold)} unité(s)
                  {#if item.received !== null}
                    <small>{display(item.received)} pl. reçus · {displayAverage(item.received, item.pricedSold)} pl./u. sur {display(item.pricedSold)} u.</small>
                  {/if}
                </td>
                <td>{display(item.swappedIn)} reçue(s) · {display(item.swappedOut)} donnée(s)</td>
                <td>{item.other ? `${display(item.other)} unité(s) en contrepartie ou de sens inconnu` : '—'}</td>
              </tr>
            {/each}</tbody>
          </table>
        </div>
      {/if}
      {#if itemPages > 1}
        <div class="inventory-pages" aria-label="Pages des objets échangés">
          <button type="button" disabled={activeItemPage === 0} onclick={() => { itemPage = activeItemPage - 1; }}>Précédente</button>
          <span>{activeItemPage + 1} / {itemPages}</span>
          <button type="button" disabled={activeItemPage + 1 === itemPages} onclick={() => { itemPage = activeItemPage + 1; }}>Suivante</button>
        </div>
      {/if}
    </details>
  {/if}
  {#if trading && !usingLedger && (activeData?.duplicates || activeData?.rejected || activeData?.rejectedItems)}
    <p>{activeData.duplicates} doublons · {activeData.rejected} transactions écartées · {activeData.rejectedItems} objets écartés</p>
  {/if}
  {#if trading && activeData.rows.length && !reversed}
    <TradeLedgerTable rows={exportRowsInView} local={usingLedger} bind:query bind:type bind:page
      disabled={ledgerBusy || Boolean(editRow) || Boolean(pendingImport) || exporting}
      onEdit={beginTradeEdit} {onSources} {display} {time} />
  {:else if !trading && !reversed && activityRows.length}
    <details class="trade-flow history-readings">
      <summary>Relevés du tableau</summary>
      <div class="filters" onchange={() => { page = 0; }}>
        <label>Ressource<select bind:value={resource}><option value="">Toutes</option>
          {#each resources as [id, label] (id)}<option value={id}>{label}</option>{/each}
        </select></label>
        <label>Mesure<select bind:value={metric}><option value="delta">Variation</option><option value="balance">Solde</option></select></label>
      </div>
      <p class="history-note" id="history-results" role="status">{count.format(rows.length)} / {count.format(activeData.rows.length)} relevés</p>
      {@render historyTable()}
    </details>
  {:else if !trading && !reversed && activeData.rows.length}<p class="history-note">Aucun relevé sur cette période.</p>{/if}
{/if}
{#if !trading && !showArchive && localStats}
  <details class="session-summary">
    <summary>Résumé du jour · relevés locaux</summary>
    {#if session}
      {#if session.resources.length}
        <p>Variations entre les relevés d’inventaire acceptés. Les soldes correspondent au dernier relevé connu de chaque ressource.</p>
        {#if localStats.recording === false || localWarning}<p>Derniers relevés valides conservés.</p>{/if}
        <div class="inventory-table">
          <table>
            <thead><tr><th scope="col">Ressource</th><th scope="col">Variation</th><th scope="col">Dernier solde connu</th></tr></thead>
            <tbody>
              {#each session.resources as entry (entry.id)}
                <tr><th scope="row">{entry.label}</th><td>{display(entry.delta, signed)}</td><td>{display(entry.balance)}</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
      {#if session.relics != null}<p>Reliques ouvertes (estimation) · {display(session.relics)}</p>{/if}
      {#if session.trades != null}<p>Échanges du registre · {display(session.trades)}</p>{/if}
    {:else}
      <p>Aucun relevé local aujourd’hui.</p>
    {/if}
    <p>{localTradeHelp}</p>
    {#if localStats.tradeWarning}<p role="status">{localStats.tradeWarning}</p>{/if}
  </details>
{/if}
{#if !trading}
  <details class="stats-follow">
    <summary>Source et suivi des statistiques <small>· {activeData?.basis ?? 'Historique des ressources'}</small></summary>
    <div class="stats-follow-body">
      <p>Les soldes et variations sont enregistrés sur cet appareil à partir des instantanés d’inventaire acceptés.</p>
      <fieldset class="stats-mode">
        <legend>Historique affiché</legend>
        <label><input type="radio" name="stats-mode" checked={!showArchive} onchange={() => chooseStatsMode(false)} /> Relevés locaux</label>
        <label><input type="radio" name="stats-mode" checked={showArchive} onchange={() => chooseStatsMode(true)} /> Archives importées</label>
      </fieldset>
      {#if !showArchive}
        <p class="history-status" role="status">{localWarning || (localStats?.recording === false
          ? 'Connecte une source d’inventaire pour enregistrer de nouveaux relevés.'
          : localStats && !localStats.snapshot?.rows.length ? 'En attente d’un instantané d’inventaire récent.' : '')}</p>
      {/if}
      <p>{followedFile ? `Source suivie · ${followedFile}` : 'Choisis le fichier stats-history.json de WFHelper.'}</p>
      <p class="notice" role="status">{followWarning}</p>
    </div>
    <div class="history-toolbar history-actions">
      <button type="button" disabled={busy || followBusy} onclick={() => changeStatsFollow(false)}>
        {followedFile ? 'Changer de fichier…' : 'Suivre un fichier…'}
      </button>
      {#if followedFile}<button type="button" disabled={busy || followBusy} onclick={() => changeStatsFollow(true)}>Arrêter le suivi</button>{/if}
    </div>
  </details>
{/if}
{/snippet}

{#if !trading && !profile}
  <StatsResourcePicker bind:this={picker} resources={chartResources} selected={selectedChartIds} onSelect={chooseChartResources} />
  {#if expandedChart}
    <dialog class="history-dialog expanded-chart" bind:this={expanded} aria-label="Graphique agrandi"
      onclose={() => { expandedKey = ''; }}>
      <div class="expanded-chart-body">
        <button class="chart-arrow previous" type="button" onclick={() => moveExpanded(-1)} aria-label="Graphique précédent">‹</button>
        <button class="chart-arrow next" type="button" onclick={() => moveExpanded(1)} aria-label="Graphique suivant">›</button>
        <HistoryChart rows={chartRows} {priorReading} resource={expandedChart.resource} counter={expandedChart.counter} icon={chartIcons[expandedChart.key]}
          {showBalance} {showChange} expanded>
          {@render chartDisplay()}
          <form method="dialog"><button class="chart-close" type="submit" aria-label="Fermer">×</button></form>
        </HistoryChart>
      </div>
    </dialog>
  {/if}
{/if}

{#snippet rangePreset()}
  <label class="period-control">
    Période
    <select value={preset} onchange={(event) => {
      const option = event.currentTarget.value;
      if (option === 'custom') preset = 'custom';
      else applyPreset(presets.find(([value]) => String(value) === option)?.[0] ?? 'all');
    }}>
      {#each presets as [value, label] (value)}<option {value}>{label}</option>{/each}
      <option value="custom">Dates personnalisées</option>
    </select>
  </label>
{/snippet}

{#snippet rangeBoundaries()}
  <div class="history-boundaries">
    <label>Du <input id="history-start" type="date" bind:value={start} oninput={() => { preset = 'custom'; page = 0; resetFlow(); }}
      aria-invalid={reversed} aria-describedby={reversed ? 'history-date-error' : undefined} /></label>
    <label>Au <input id="history-end" type="date" bind:value={end} oninput={() => { preset = 'custom'; page = 0; resetFlow(); }}
      aria-invalid={reversed} aria-describedby={reversed ? 'history-date-error' : undefined} /></label>
  </div>
{/snippet}

{#snippet chartDisplay()}
  <div class="chart-display" role="group" aria-label="Séries des graphiques">
    <button type="button" aria-pressed={showBalance} onclick={() => { showBalance = !showBalance; }}>Solde</button>
    <button type="button" aria-pressed={showChange} onclick={() => { showChange = !showChange; }}>Variation</button>
  </div>
{/snippet}

{#snippet exports()}
  {@const unavailable = busy || ledgerBusy || Boolean(editRow) || exporting || !exportRowsInView.length}
  {#if trading}<button type="button" disabled={unavailable} onclick={() => exportRows('trades-csv')}>Exporter CSV…</button>{/if}
  <button type="button" disabled={unavailable} onclick={() => exportRows(trading ? 'trades-json' : 'stats-json')}>
    {!trading ? 'Exporter les stats JSON' : usingLedger ? 'Exporter JSON sans partenaire…' : 'Exporter JSON…'}
  </button>
{/snippet}

{#snippet archiveImport(label)}
  <label class="history-import">{label}
    <input type="file" accept=".json,application/json" onchange={importFile} disabled={busy || followBusy || exporting} />
  </label>
{/snippet}

{#snippet tradeHighlights()}
  <TradeGlobalPanel {onSources} />
  <div class="history-pair flow-charts">
    <TradeFlowChart rows={monthlyFlows} />
    <TradeFlowChart rows={recentDays} daily />
  </div>
  <div class="recent-trades">
      {#if todayTrades}
        <details class="trade-flow">
          <summary>Détail jour par jour</summary>
          <div class="inventory-table trade-years-table">
            <table>
              <thead><tr><th scope="col">Jour</th><th scope="col">Reçu</th><th scope="col">Dépensé</th><th scope="col">Solde</th><th scope="col">Transactions</th></tr></thead>
              <tbody>
              {#each recentDays as day (day.period)}
                <tr><th scope="row">{flowLabel(day.period, 'day')}</th>
                  {#if day.transactions}
                    <td>{display(day.received)}</td><td>{display(day.spent)}</td>
                    <td>{display(day.balance, signed)}</td><td>{count.format(day.transactions)}</td>
                  {:else}<td colspan="4">Aucune transaction dans cette source</td>{/if}
                </tr>
              {/each}
              </tbody>
            </table>
          </div>
        </details>
      {/if}
  </div>
  <div class="history-pair ranking-panels">
    <TradeCategories {events} {priced} {soldRanking} {boughtRanking} {onSources} />
  </div>
  <div class="history-pair comparison-panels">
    <TradePartners {rows} />
    {#if yearComparison}<TradeYearCompare comparison={yearComparison} {display} {displayVariation} />{/if}
  </div>
  <details class="trade-flow">
    <summary>Objets les plus échangés dans le journal</summary>
    {@render rankedItems('Quantités du journal', topMoved)}
  </details>
{/snippet}

{#snippet rankedItems(title, items)}
  <section class="history-panel" aria-label={title}>
    <h2>{title}</h2>
    {#if items.length}
      <ul class="trade-ranking" class:ranking-grid={items === topMoved}>
        {#each items as item (item.key)}
          <li><span>{item.name}</span><strong>{display(item.quantity)}</strong></li>
        {/each}
      </ul>
    {:else}<p>Aucun objet identifiable pour cette sélection.</p>{/if}
  </section>
{/snippet}

{#snippet statsTradeRail()}
  <section class="stats-trade-rail" aria-labelledby="stats-trade-title">
    <div class="stats-trade-header">
      <h2 id="stats-trade-title">Historique des échanges</h2>
      {#if !archiveRail}<button type="button" aria-label="Actualiser le registre" title="Actualiser le registre" disabled={ledgerBusy} onclick={loadLedger}>↻</button>{/if}
    </div>
    <div class="stats-trade-types" role="group" aria-label="Type d’échange">
      {#each [['', 'Tous'], ['Vente', 'Ventes'], ['Achat', 'Achats'], ['Échange', 'Trocs']] as [value, label] (value)}
        <button type="button" aria-pressed={railKind === value} onclick={() => { railKind = value; railLimit = pageSize; }}>
          {label} <small>{count.format(railCounts[value] ?? 0)}</small>
        </button>
      {/each}
    </div>
    <label class="rail-search">
      <span class="sr-only">Rechercher un objet ou un partenaire</span>
      <input type="search" bind:value={railQuery} placeholder="Rechercher un objet ou un joueur…" oninput={() => { railLimit = pageSize; }}>
    </label>
    {#if ledgerError && !archiveRail}<p class="notice" role="alert">{ledgerError}</p>{/if}
    {#if ledgerBusy && !localTrades && !archiveRail}<p class="history-note" role="status">Lecture du registre…</p>
    {:else if !railRows.length}
      <div class="rail-empty">
        <strong>{railSource.length ? 'Aucun résultat pour cette recherche.' : 'Aucun échange enregistré.'}</strong>
        {#if !railSource.length}
          <p>{archiveRail ? 'Cette archive ne contient aucun échange exploitable.' : 'Les échanges du registre local apparaissent ici. Tu peux aussi importer un historique AlecaFrame avec le bouton ci-dessus.'}</p>
        {/if}
      </div>
    {/if}
    <ul class="stats-trade-list">
      {#each railRows.slice(0, railLimit) as row, i (row.id ?? i)}
        <li>
          <div class="rail-entry-title">
            <span class="trade-kind" data-kind={row.kind}>{row.kind}</span>
            <strong>{display(row.platinum)} p</strong>
            <time datetime={new Date(row.date).toISOString()}>{time.format(new Date(row.date))}</time>
          </div>
          {#if row.partner}<p>{row.partner}</p>{/if}
          <ul class="ledger-items">
            {#each row.items as item}<li><small>{item.direction}</small> {item.name} ×{display(item.quantity)}</li>{/each}
          </ul>
        </li>
      {/each}
    </ul>
    {#if railRows.length > railLimit}
      <button type="button" onclick={() => { railLimit += pageSize; }}>Afficher plus d’échanges</button>
    {/if}
  </section>
{/snippet}

{#snippet historyTable()}
  {#if rows.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
    <div class="inventory-table history-table" role="region" aria-labelledby="history-results" tabindex="0">
      <table>
        <thead><tr><th scope="col">Date</th>
          <th scope="col">{metric === 'delta' ? 'Variation' : 'Solde'}</th><th scope="col">Reliques ouvertes</th><th scope="col">Échanges</th><th scope="col">Jours joués</th>
        </tr></thead>
        <tbody>
          {#each visible as row}
            <tr>
              <th scope="row">{row.date}</th>
              <td>{row.resources.filter(entry => !resource || entry.id === resource).map(entry => entry.label + ' ' + display(entry[metric], metric === 'delta' ? signed : count)).join(' · ') || '—'}</td>
              <td>{display(row.relics)}</td><td>{display(row.trades)}</td><td>{display(row.days)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if pages > 1}
    <div class="inventory-pages">
      <button onclick={() => { page = activePage - 1; }} disabled={activePage === 0}>Précédente</button>
      <span>{activePage + 1} / {pages}</span>
      <button onclick={() => { page = activePage + 1; }} disabled={activePage + 1 === pages}>Suivante</button>
    </div>
  {/if}
{/snippet}

<style>
  :global(main:has(> .history-heading.tracking)) {
    display: flex;
    flex-direction: column;
    height: calc(100dvh - var(--statusbar-height, 2rem));
    padding-block: 1.65rem 0;
  }
  .history-heading.tracking { margin: 0 0 .45rem; }
  .history-heading { flex-wrap: wrap; align-items: center; gap: .55rem 1rem; }
  .history-heading h1 { margin-block: 0; }
  .history-tabs { display: flex; flex-wrap: wrap; border-block-end: 1px solid var(--border); margin-block: .35rem 1rem; }
  .history-tabs button { border: 0; border-radius: 0; border-block-end: 3px solid transparent; background: transparent; padding: .5rem 1rem; color: var(--muted); font: 500 1rem/1.5 var(--electron-display); }
  .history-tabs button[aria-pressed=true] { border-block-end-color: currentColor; color: inherit; }
  .history-toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; }
  .history-actions { justify-content: flex-end; }
  .history-toolbar button, .period-control select, .history-import { padding: .36rem .62rem; font-size: var(--type-small); }
  .history-import { position: relative; display: inline-flex; align-items: center; border: 1px solid var(--border); border-radius: .4rem; background: var(--control); }
  .history-import:has(input:enabled):hover { border-color: var(--accent); color: var(--accent); }
  .history-import:has(input:disabled) { opacity: .48; }
  .history-import:focus-within { outline: 2px solid var(--accent); outline-offset: 2px; }
  .history-import input { position: absolute; inset: 0; inline-size: 100%; block-size: 100%; opacity: 0; cursor: pointer; }
  .stats-controls { gap: .5rem; margin-block: 0 1rem; }
  .stats-controls :is(button, .history-import, select) { padding: .25rem .55rem; background: var(--panel); color: var(--muted); line-height: 1.35; }
  .stats-controls .layout-button { display: inline-flex; gap: .4rem; align-items: center; padding: .43rem .65rem; background: var(--control); }
  .layout-options { gap: .6rem 1rem; margin-bottom: .65rem; padding: .6rem; border: 1px solid var(--border); background: var(--panel); border-radius: .6rem; }
  .layout-options label { display: inline-flex; gap: .35rem; align-items: center; }
  .layout-options input { accent-color: var(--accent); }
  .period-control select { inline-size: 5rem; }
  .period-control select:has(option[value="custom"]:checked) { inline-size: auto; }
  .chart-display { display: flex; gap: .25rem; }
  .chart-display button[aria-pressed='true'] { background: var(--nav-selected); color: var(--accent); border-color: var(--accent); font-weight: 600; }
  .period-control { display: inline-flex; align-items: center; gap: .35rem; font-size: var(--type-small); }
  .stats-follow, .session-summary { margin-block: .65rem; }
  .stats-follow-body { margin-block: .45rem; padding: .65rem .85rem; border: 1px solid var(--border); border-radius: .45rem; background: var(--panel); }
  .stats-follow .notice:empty { margin: 0; }
  .stats-mode { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem .85rem; min-inline-size: 0; }
  .source-toggle { border: 0; padding: 0; margin: .75rem 0 .45rem; }
  .stats-mode legend { color: var(--muted); font-size: var(--type-small); }
  .history-dates { min-inline-size: 0; margin: .5rem 0 1rem; border: 1px solid var(--border); border-radius: .45rem; }
  .history-boundaries { display: flex; flex-wrap: wrap; gap: .45rem; }
  .history-boundaries label { display: flex; align-items: center; gap: .3rem; font-size: var(--type-small); color: var(--muted); }
  .history-boundaries input { padding: .18rem .35rem; }
  .history-status:empty { margin: 0; }
  .history-note { color: var(--muted); font-size: var(--type-small); }
  .history-panel { min-inline-size: 0; padding: .65rem .8rem; background: var(--panel); border: 1px solid var(--border); border-radius: .55rem; }
  .history-panel h2 { color: var(--muted); font-size: max(12px, .88rem); font-weight: 650; letter-spacing: .035em; text-transform: uppercase; margin: 0 0 .35rem; }
  .history-charts-frame { container: history-charts / inline-size; }
  .stats-content-frame { container: stats-content / inline-size; flex: 1; min-height: 21rem; }
  .stats-content { display: grid; grid-template-columns: minmax(0, 1fr); align-items: start; gap: 1rem; }
  .stats-primary, .stats-trade-rail { min-inline-size: 0; min-height: 0; }
  .stats-primary { display: flex; flex-direction: column; }
  .stats-primary > :global(*) { flex-shrink: 0; }
  .stats-primary.charts-first .session-strip { order: 1; margin-top: .75rem; }
  .stats-primary > details { order: 2; }
  .stats-primary .history-charts { margin-block: 0; }
  .stats-trade-rail { padding: .4rem .8rem 0; }
  .rail-empty { padding: 2rem .8rem; color: var(--muted); font-size: var(--type-small); text-align: center; }
  .rail-empty p { margin: .55rem 0 0; line-height: 1.6; }
  @container stats-content (inline-size >= 39rem) {
    .stats-content { height: 100%; gap: 0; grid-template-rows: minmax(0, 1fr); align-items: stretch; }
    .stats-content.with-rail { grid-template-columns: minmax(0, 1fr) clamp(15rem, 38%, 20rem); }
    .stats-primary { padding: 1rem; overflow-y: auto; scrollbar-gutter: stable; }
    .stats-trade-rail { border-inline-start: 1px solid var(--border); overflow-y: auto; }
    .stats-trade-rail .stats-trade-list { max-block-size: none; overflow: visible; }
  }
  @container stats-content (inline-size < 39rem) {
    .stats-trade-rail { grid-row: 1; padding-inline: 0; }
    .stats-trade-rail .stats-trade-list { max-block-size: 14rem; }
    .rail-empty { padding: .6rem; }
    .stats-content { padding-bottom: 2rem; }
  }
  .stats-trade-header { display: flex; align-items: center; justify-content: space-between; gap: .5rem; }
  .stats-trade-header h2 { margin: 0; font-size: var(--type-small); letter-spacing: .06em; text-transform: uppercase; color: var(--muted); }
  .stats-trade-types { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .25rem; margin-block: .4rem; }
  .stats-trade-types button, .stats-trade-header button { padding: .2rem .4rem; font-size: var(--type-small); }
  .stats-trade-types button { background: transparent; color: var(--muted); }
  .stats-trade-types button[aria-pressed='true'] { background: var(--accent); border-color: var(--accent); color: light-dark(white,#0a0e17); font-weight: 600; }
  .stats-trade-types button[aria-pressed='true'] small { color: inherit; background: transparent; }
  .stats-trade-header button { padding: .05rem .3rem; background: transparent; border: none; color: var(--muted); }
  .stats-trade-types small { color: var(--muted); background: var(--control); border-radius: .4rem; padding: .02rem .28rem; }
  .rail-search input { inline-size: 100%; padding: .3rem .5rem; font-size: var(--type-small); }
  .stats-trade-list { list-style: none; padding: 0; margin: .55rem 0; max-block-size: 64dvh; overflow-y: auto; }
  .stats-trade-list > li { padding: .5rem; margin-block-end: .4rem; background: var(--panel); border: 1px solid var(--border); border-radius: .4rem; font-size: var(--type-small); overflow-wrap: anywhere; }
  .rail-entry-title { display: flex; flex-wrap: wrap; align-items: center; gap: .25rem .4rem; }
  .rail-entry-title time { margin-inline-start: auto; color: var(--muted); font-size: var(--type-caption); white-space: nowrap; }
  .stats-trade-list p { margin-block: .15rem; }
  .history-charts, .history-pair { display: grid; gap: .75rem; margin-block: .75rem; }
  .history-charts { grid-template-columns: minmax(0, 1fr); }
  .history-pair { grid-template-columns: repeat(auto-fit, minmax(min(100%, 30rem), 1fr)); }
  .ranking-panels { align-items: stretch; }
  .comparison-panels { align-items: start; }
  @container history-charts (inline-size >= 42rem) {
    .history-charts { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .recent-trades { min-inline-size: 0; }
  .recent-trades :is(.history-note, details) { margin: .35rem 0 0; }
  .trade-ranking { display: grid; gap: 0 .85rem; list-style: none; padding: 0; margin: 0; }
  .ranking-grid { grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr)); }
  .trade-ranking li { display: flex; gap: .6rem; justify-content: space-between; align-items: baseline; padding-block: .38rem; border-block-end: 1px solid var(--border); }
  .trade-ranking li span { min-inline-size: 0; overflow-wrap: anywhere; }
  .trade-ranking li strong { flex-shrink: 0; font-variant-numeric: tabular-nums; }
  .trade-totals { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 8.5rem), 1fr)); gap: .5rem; }
  .trade-totals > div { min-inline-size: 0; background: var(--panel); border: 1px solid var(--border); border-radius: 6px; padding: .5rem .7rem; }
  .trade-totals dt { color: var(--muted); font-size: var(--type-small); }
  .trade-totals dd { margin: .2rem 0 0; font-weight: 650; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .session-strip { display: flex; flex-wrap: wrap; row-gap: .6rem; padding: .95rem 1rem; margin: 0; border: 1px solid var(--border); border-radius: .6rem; background: var(--panel); }
  .session-strip > div { position: relative; display: grid; flex: 1 1 auto; grid-template-columns: auto 1fr; align-items: baseline; gap: .32rem .5rem; min-width: 0; max-width: 100%; padding-inline: .875rem; }
  .session-strip > div:not(:last-child) { border-inline-end: 1px solid var(--border); }
  .session-strip > div:has(img) { padding-inline-start: 3.5rem; }
  .session-strip img { position: absolute; inset-inline-start: .875rem; top: 50%; transform: translateY(-50%); object-fit: contain; opacity: .9; }
  .session-strip dt { font-weight: 600; font-size: max(12px, .875rem); text-transform: uppercase; letter-spacing: .05em; }
  .session-strip dd { margin: 0; font-weight: 700; font-size: 1.36rem; line-height: 1; overflow-wrap: anywhere; }
  .session-strip .variation { grid-column: 1 / -1; color: var(--muted); font-size: var(--type-small); font-weight: 600; }
  .session-strip .variation.gain { color: var(--success); }
  .session-strip .variation.loss { color: var(--electron-danger); }
  .trade-flow { margin-block: 1rem; }
  .trade-flow summary { cursor: pointer; }
  .trade-flow-controls { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; margin-block: .6rem; }
  .trade-flow-table { max-block-size: 45vh; }
  .trade-flow-table table { min-inline-size: 30rem; }
  .trade-flow-table td { font-variant-numeric: tabular-nums; }
  .trade-years-table td, .trade-years-table thead th { white-space: nowrap; font-variant-numeric: tabular-nums; }
  .trade-years-table tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  .trade-items-table { max-block-size: 45vh; }
  .trade-items-table table { min-inline-size: 40rem; }
  .trade-items-table th, .trade-items-table td { vertical-align: top; }
  .trade-items-table tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  .trade-items-table thead { z-index: 1; }
  .trade-items-table small { display: block; color: var(--muted); overflow-wrap: anywhere; }
  .history-table table { min-inline-size: 32rem; }
  .history-table th:first-child { white-space: nowrap; }
  .trade-kind { display: inline-block; padding: .15rem .4rem; border-radius: .25rem; background: var(--control); color: var(--muted); font-size: var(--type-small); }
  .trade-kind[data-kind='Vente'] { color: var(--success); }
  .trade-kind[data-kind='Achat'] { color: var(--electron-blue, var(--accent)); }
  .ledger-items { list-style: none; margin: 0; padding: 0; }
  .ledger-items small { color: var(--muted); }
  .history-dialog { max-inline-size: calc(100vw - 2rem); color: inherit; background: var(--panel); border: 1px solid var(--border); border-radius: .65rem; padding: .85rem; }
  .history-dialog::backdrop { background: rgb(0 0 0 / .55); }
  .ledger-dialog { inline-size: min(44rem, calc(100vw - 2rem)); max-block-size: 85dvh; overflow: auto; }
  .ledger-dialog h2 { margin-block: 0 .3rem; font-size: 1.15rem; }
  .expanded-chart { inline-size: 86vw; block-size: 72dvh; }
  .expanded-chart .chart-arrow { position: absolute; z-index: 1; top: 50%; transform: translateY(-50%); width: 2rem; height: 2.6rem; padding: 0; font-size: 1.4rem; color: var(--muted); }
  .chart-arrow.previous { left: .5rem; }
  .chart-arrow.next { right: .5rem; }
  .expanded-chart .chart-close { border: 0; background: transparent; padding: 0 .25rem; font-size: 1.35rem; line-height: 1; color: var(--muted); }
  .expanded-chart .chart-display button { padding: .2rem .55rem; font-size: var(--type-small); font-weight: 600; }
  .expanded-chart-body { display: flex; flex-direction: column; block-size: 100%; min-block-size: 0; }
</style>
