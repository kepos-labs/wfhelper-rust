<script>
  import { onMount, tick, untrack } from 'svelte';
  import { choice, readView, saveView } from './viewPreferences.js';
  import { invoke } from '@tauri-apps/api/core';
  import { dayInRange, dayKey, historyRange } from './historyDates.js';
  import { missionHistoryOverview, missionRewardSource, missionPeriodStart, rewardSummary, withReward } from './missionRewardSummary.js';
  import { matchesArbitrationRuns, eligibleArbitrationRun } from './arbitrationRunFilters.js';
  import { arbitrationAveragePool, arbitrationComparison, vitusRate } from './arbitrationComparison.js';
  import ArbitrationVitus from './ArbitrationVitus.svelte';
  import { readVitus, saveVitus, vitusKey } from './arbitrationVitus.js';
  import ArbitrationTimeline from './ArbitrationTimeline.svelte';
  import { activityNoteKey } from './activityNotes.js';
  import ActivityNote from './ActivityNote.svelte';
  import ProfitTakerComparison from './ProfitTakerComparison.svelte';
  import ProfitTakerTags from './ProfitTakerTags.svelte';
  import { matchesProfitTakerTag, profitTakerTagStorageKey, readProfitTakerTags, tagKey, writeProfitTakerTags } from './profitTakerTags.js';
  import ProfitTakerTrend from './ProfitTakerTrend.svelte';
  import { profitTakerMetrics, profitTakerPhaseRows, profitTakerTime } from './profitTakerComparison.js';
  import { matchesProfitTakerFilters } from './profitTakerFilters.js';
  import MissionReplay from './MissionReplay.svelte';
  import { inventoryValue } from './inventoryValue.js';
  import RelicImage from './RelicImage.svelte';
  import WorldItemDialog from './WorldItemDialog.svelte';
  import creditsIcon from '../../assets/Bounties/Credits.png?no-inline';
  import endoIcon from '../../assets/Bounties/Endo.png?no-inline';
  import platIcon from '../../assets/Platinum.png?no-inline';
  import ducatsIcon from '../../assets/icons/misc/ducats.png?no-inline';
  import ProfitTakerReplay from './ProfitTakerReplay.svelte';
  import ArbitrationReplay from './ArbitrationReplay.svelte';

  let { missionMode = false, histories = $bindable({}), onRewardSources = null } = $props();
  const saved = untrack(() => missionMode ? {} : readView('analysis'));
  const initialKind = choice(saved.kind, ['arbitrations', 'profit-taker']);
  let runKind = $state(initialKind);
  const kind = $derived(missionMode ? 'missions' : runKind);
  const original = $derived(histories[kind]);
  let vitusOverrides = $state.raw(new Map());
  let vitusWarning = $state('');
  const source = $derived(kind === 'arbitrations' && original ? {
    ...original, rows: original.rows.map(row => {
      const key = vitusKey(row);
      return vitusOverrides.has(key) ? { ...row, vitus: vitusOverrides.get(key), localVitus: true } : row;
    }),
  } : original);
  $effect(() => {
    if (kind !== 'arbitrations') return;
    const overrides = new Map();
    vitusWarning = '';
    for (const row of original?.rows ?? []) {
      try {
        const saved = readVitus(row);
        if (saved.localVitus) overrides.set(vitusKey(row), saved.vitus);
      } catch { vitusWarning = 'Certaines quantités locales sont illisibles. Valeurs de la source affichées.'; }
    }
    vitusOverrides = overrides;
  });
  function updateVitus(row, text) {
    saveVitus(row, text);
    const next = new Map(vitusOverrides);
    if (text === undefined) next.delete(vitusKey(row));
    else next.set(vitusKey(row), text === '' ? null : Number(text));
    vitusOverrides = next;
  }
  let day = $state(new Date());
  const missionOverview = $derived(missionMode && source ? missionHistoryOverview(source.rows, dayKey(day)) : null);
  const fileNames = { missions: 'mission-history.json', arbitrations: 'arbi-runs.json', 'profit-taker': 'pt-runs.json' };
  const number = new Intl.NumberFormat('fr-FR');
  const decimal = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const date = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeStyle: 'short' });
  const periods = [['all', 'Tout'], [1, 'Aujourd’hui'], [7, '7 jours'], [30, '30 jours']];
  const missionDate = new Intl.DateTimeFormat('fr-FR', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  let estimates = $state.raw({});
  let artwork = $state.raw({});
  let rewardDetail = $state.raw(null);

  function openReward(destination) {
    const art = artwork[destination.id];
    rewardDetail = { ...destination, image: art?.image, fallbackImage: art?.fallback_image };
  }
  let received = $state(0);
  let measured = $state(0);
  $effect(() => {
    estimates = {};
    artwork = {};
    if (!missionMode || !source?.rows?.length) return;
    const ids = new Set();
    collect: for (const row of source.rows) {
      for (const item of row.items) {
        const id = missionRewardSource(item)?.id;
        if (id) ids.add(id);
        if (ids.size >= 1000) break collect;
      }
    }
    if (!ids.size) return;
    const itemIds = [...ids];
    let active = true;
    let timer;
    let expiry;
    function expirePrices() {
      measured = performance.now();
      const next = Object.values(estimates).reduce((min, quote) => {
        const deadline = received + quote.ttl_ms;
        return deadline > measured ? Math.min(min, deadline) : min;
      }, Infinity);
      if (Number.isFinite(next)) expiry = setTimeout(expirePrices, Math.max(1, next - measured));
    }
    async function readCache() {
      const start = performance.now();
      try {
        const report = await invoke('inventory_market_values', { refresh: false, includeStock: false, itemIds });
        if (!active) return;
        estimates = report?.items ?? {};
        artwork = report?.art ?? {};
        received = start;
      } catch {
        if (active) estimates = {};
      }
      if (active) {
        clearTimeout(expiry);
        expirePrices();
        timer = setTimeout(readCache, 30000);
      }
    }
    void readCache();
    return () => { active = false; clearTimeout(timer); clearTimeout(expiry); };
  });

  function values(items) {
    const stock = items.map(item => ({ id: item.key, quantity: BigInt(item.quantity) }));
    const totals = inventoryValue(stock, estimates, 'tradable', 0, received, measured);
    const missing = items.length - totals.counted;
    const amount = (value, unknown) => unknown ? (value ? '≥ ' + number.format(value) : '—') : number.format(value);
    return {
      plat: amount(totals.platinum, missing + totals.platinumUnknown),
      ducats: amount(totals.ducats, missing + totals.ducatsUnknown),
    };
  }
  const perMinute = (count, seconds) => count == null || seconds <= 0 ? '—' :
    new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 }).format(count / (seconds / 60));
  const types = {
    MT_CAPTURE: 'Capture', MT_DEFENSE: 'Défense', MT_SURVIVAL: 'Survie',
    MT_EXTERMINATION: 'Extermination', MT_RESCUE: 'Sauvetage', MT_SPY: 'Espionnage',
    MT_MOBILE_DEFENSE: 'Défense mobile', MT_SABOTAGE: 'Sabotage', MT_EXCAVATE: 'Excavation',
    MT_INTERCEPTION: 'Interception',
  };
  const typeName = (value) => types[value] ?? value ?? 'Type inconnu';
  const rowTypes = $derived([...new Set((source?.rows ?? []).map(row => row.type).filter(Boolean))]
    .sort((a, b) => typeName(a).localeCompare(typeName(b), 'fr')));
  const periodOptions = periods.map(([value]) => value);
  const recentPeriods = {
    arbitrations: choice(saved.arbitrations, periodOptions),
    'profit-taker': choice(saved['profit-taker'], periodOptions),
  };
  let period = $state(recentPeriods[initialKind]);
  let search = $state('');
  let missionType = $state('');
  let profitTakerSquad = $state(choice(saved.squad, ['all', '1', '2', '3', '4', 'unknown']));
  let profitTakerStatus = $state(choice(saved.status, ['all', 'eligible', 'bugged', 'incomplete']));
  let showProfitTakerDuplicates = $state(saved.profitDuplicates === true);
  let profitTakerTag = $state('');
  let tagOverrides = $state.raw(new Map());
  let tagStorageWarning = $state('');
  const profitTakerTags = $derived.by(() => {
    if (missionMode) return [];
    const unique = new Map();
    for (const row of source?.rows ?? []) for (const tag of tagsFor(row)) unique.set(tagKey(tag), tag);
    return [...unique.entries()].sort(([, a], [, b]) => a.localeCompare(b, 'fr'));
  });
  const selectedTag = $derived(profitTakerTags.some(([key]) => key === profitTakerTag) ? profitTakerTag : '');
  let customFrom = $state('');
  let customTo = $state('');
  const reversedPeriod = $derived(kind === 'profit-taker' && period === 'custom'
    && Boolean(customFrom && customTo && customFrom > customTo));
  let busy = $state(false);
  let error = $state('');
  let page = $state(0);
  let rewardPage = $state(0);
  let rewardKey = $state('');
  let resultStatus = $state(null);
  let selectedRuns = $state([]);
  const arbitrationSources = { live: 'Suivi direct', imported: 'Journal importé' };
  let arbitrationFilters = $state({
    vitus: undefined, rotations: undefined, minutes: undefined,
    source: choice(saved.source, ['all', ...Object.keys(arbitrationSources)]),
    showDuplicates: saved.arbitrationDuplicates === true,
  });
  let arbitrationAverageScope = $state(choice(saved.average, ['selection', 'filtered', 'missionType', 'node', 'squad']));
  $effect(() => {
    if (missionMode) return;
    if (periodOptions.includes(period)) recentPeriods[runKind] = period;
    saveView('analysis', {
      kind: runKind, ...recentPeriods, squad: profitTakerSquad, status: profitTakerStatus,
      profitDuplicates: showProfitTakerDuplicates, arbitrationDuplicates: arbitrationFilters.showDuplicates,
      source: arbitrationFilters.source, average: arbitrationAverageScope,
    });
  });
  let openRuns = $state([]);
  let entries = $state(null);
  let followReports = $state({});
  const followedFile = $derived(followReports[kind]?.filename ?? '');
  const followWarning = $derived(followReports[kind]?.warning ?? '');
  let followAction = $state(false);
  let pollPending = false;
  let followActionVersion = 0;
  let unmounted = false;
  const pageSize = 30;
  const maxSelectedRuns = 4;

  const filtered = $derived.by(() => {
    const text = search.trim().toLocaleLowerCase('fr');
    if (reversedPeriod) return [];
    const { from, to } = kind === 'profit-taker' && period === 'custom'
      ? { from: customFrom, to: customTo }
      : historyRange(period, day);
    const since = missionMode ? missionPeriodStart(period, day) : null;
    return (source?.rows ?? []).filter(row =>
      (missionMode ? since === null || row.date >= since : dayInRange(dayKey(new Date(row.date)), from, to))
      && (!missionType || row.type === missionType)
      && (kind !== 'arbitrations' || (matchesArbitrationRuns(row, arbitrationFilters) && matchesProfitTakerTag(tagsFor(row), selectedTag)))
      && (kind !== 'profit-taker' || (matchesProfitTakerFilters(row, profitTakerSquad, profitTakerStatus, showProfitTakerDuplicates)
        && matchesProfitTakerTag(tagsFor(row), selectedTag)))
      && (!text || [row.node, row.label, typeName(row.type)].some(value => value?.toLocaleLowerCase('fr').includes(text))
        || row.items?.some(item => item.name.toLocaleLowerCase('fr').includes(text) || item.key.toLocaleLowerCase('fr').includes(text))));
  });
  const rewards = $derived(missionMode ? rewardSummary(filtered) : []);
  $effect(() => {
    if (missionMode && rewardKey && !selectedReward) rewardKey = '';
  });
  const selectedReward = $derived(rewards.find(reward => reward.key === rewardKey));
  const rows = $derived(missionMode ? withReward(filtered, selectedReward?.key) : filtered);
  const periodRewards = $derived(selectedReward ? rewardSummary(rows) : rewards);
  const rewardPages = $derived(Math.max(1, Math.ceil(periodRewards.length / pageSize)));
  const currentRewardPage = $derived(Math.min(rewardPage, rewardPages - 1));
  const visibleRewards = $derived(periodRewards.slice(currentRewardPage * pageSize, (currentRewardPage + 1) * pageSize));
  const totalMissions = $derived(missionMode ? rows.reduce((sum, row) => sum + BigInt(row.count), 0n) : 0n);
  const totalCredits = $derived(missionMode ? rows.reduce((sum, row) => sum + BigInt(row.credits), 0n) : 0n);
  const totalEndo = $derived(missionMode ? rows.reduce((sum, row) => sum + BigInt(row.endo), 0n) : 0n);
  const filteredValues = $derived(missionMode ? values(periodRewards) : null);
  const eligibleRuns = $derived(kind === 'profit-taker' ? rows.filter(row => !row.duplicate && row.timings?.exclusion === null) :
    rows.filter(row => eligibleArbitrationRun(row) && row.duration > 0));
  const best = $derived(eligibleRuns.length ? eligibleRuns.reduce((time, row) =>
    kind === 'arbitrations' ? Math.max(time, row.duration) : Math.min(time, row.duration),
  kind === 'arbitrations' ? 0 : Infinity) : null);
  const average = $derived(eligibleRuns.length ? eligibleRuns.reduce((time, row) => time + row.duration, 0) / eligibleRuns.length : null);
  const duration = (seconds) => kind === 'profit-taker' ? profitTakerTime(seconds) : seconds == null ? '—' :
    `${Math.floor(Math.round(seconds) / 60)} min ${Math.round(seconds) % 60} s`;
  const pages = $derived(Math.max(1, Math.ceil(rows.length / pageSize)));
  const currentPage = $derived(Math.min(page, pages - 1));
  const visible = $derived(rows.slice(currentPage * pageSize, (currentPage + 1) * pageSize));
  const comparisons = $derived(kind === 'profit-taker' && eligibleRuns.length ? profitTakerMetrics.map(([key, title]) => {
    const times = eligibleRuns.map(row => key === 'duration' ? row.duration : row.timings[key]).sort((a, b) => a - b);
    const center = Math.floor(times.length / 2);
    return { title, best: times[0], average: times.reduce((sum, time) => sum + time, 0) / times.length,
      median: times.length % 2 ? times[center] : (times[center - 1] + times[center]) / 2 };
  }) : []);
  const arbitrationRuns = $derived(kind === 'arbitrations'
    ? selectedRuns.map(id => source?.rows.find(row => row.id === id)).filter(row => row && !row.duplicate)
    : []);
  const arbitrationPool = $derived(arbitrationRuns.length >= 2
    ? arbitrationAveragePool(arbitrationRuns, rows, source.rows, arbitrationAverageScope)
    : []);
  const arbitrationRows = $derived(arbitrationRuns.length >= 2 ? arbitrationComparison(arbitrationRuns, arbitrationPool) : []);

  function formatArbitration(value, format) {
    if (value == null) return '—';
    if (format === 'count') return number.format(Math.round(value));
    if (format === 'seconds') return decimal.format(value) + ' s';
    if (format === 'percent') return decimal.format(value) + ' %';
    return format === 'duration' ? duration(value) : decimal.format(value);
  }

  function toggleRun(id) {
    if (selectedRuns.includes(id)) selectedRuns = selectedRuns.filter(value => value !== id);
    else if (selectedRuns.length < maxSelectedRuns) selectedRuns = [...selectedRuns, id];
  }

  function chooseRunKind(value) {
    profitTakerTag = '';
    if (value !== runKind) period = recentPeriods[value];
    runKind = value;
    openRuns = [];
    search = missionType = error = '';
    page = 0;
    void pollActivity();
  }

  function rememberOpenRun(event, row) {
    if (missionMode) return;
    if (event.currentTarget.open) {
      if (!openRuns.includes(row.id)) openRuns = [...openRuns, row.id];
    } else {
      openRuns = openRuns.filter(id => id !== row.id);
    }
  }

  async function openTrendRun(id) {
    const index = rows.findIndex(row => row.id === id);
    if (index < 0) return;
    page = Math.floor(index / pageSize);
    await tick();
    const card = [...(entries?.children ?? [])].find(element => element.dataset.runId === id);
    if (!card) return;
    card.open = true;
    card.querySelector('summary')?.focus();
  }

  function tagsFor(row) {
    return tagOverrides.get(profitTakerTagStorageKey(row, kind)) ?? row.tags ?? [];
  }

  $effect(() => {
    if (missionMode) return;
    const overrides = new Map();
    let failed = false;
    for (const row of source?.rows ?? []) {
      const key = profitTakerTagStorageKey(row, kind);
      if (!key) continue;
      try {
        const tags = readProfitTakerTags(key);
        if (tags !== null) overrides.set(key, tags);
      } catch { failed = true; }
    }
    tagOverrides = overrides;
    tagStorageWarning = failed ? 'Certaines étiquettes locales sont indisponibles.' : '';
  });

  function saveTags(row, tags) {
    const key = profitTakerTagStorageKey(row, kind);
    writeProfitTakerTags(key, tags);
    const overrides = new Map(tagOverrides);
    if (tags === null) overrides.delete(key);
    else overrides.set(key, tags);
    tagOverrides = overrides;
    if (profitTakerTag && !profitTakerTags.some(([tag]) => tag === profitTakerTag)) profitTakerTag = '';
    resetResults();
  }

  function resetResults() {
    page = rewardPage = 0;
  }

  function selectReward(key) {
    rewardKey = key;
    resetResults();
    requestAnimationFrame(() => resultStatus?.focus());
  }

  function applyActivitySource(requested, result) {
    followReports[requested] = {
      filename: result?.filename ?? '',
      warning: result?.warning ? 'Dernier historique valide conservé · ' + result.warning : '',
      revision: result?.revision ?? null,
    };
    if (result?.snapshot) {
      histories = { ...histories, [requested]: { ...result.snapshot, filename: result.filename } };
    }
  }

  async function pollActivity() {
    if (busy || followAction || pollPending) return;
    pollPending = true;
    const requested = kind;
    const requestVersion = followActionVersion;
    try {
      const result = await invoke('poll_activity_source', { kind: requested, seen: followReports[requested]?.revision ?? null });
      if (!unmounted && requestVersion === followActionVersion) applyActivitySource(requested, result);
    } catch (reason) {
      if (!unmounted && requestVersion === followActionVersion) {
        followReports[requested] = { ...followReports[requested], warning: String(reason) };
      }
    } finally {
      pollPending = false;
      if (!unmounted && requested !== kind) void pollActivity();
    }
  }

  async function changeActivityFollow(stop) {
    if (busy || followAction) return;
    const requested = kind;
    followAction = true;
    followActionVersion++;
    error = '';
    try {
      if (stop) {
        await invoke('stop_activity_source', { kind: requested });
        if (!unmounted) applyActivitySource(requested, null);
      } else {
        const result = await invoke('choose_activity_source', { kind: requested });
        if (result && !unmounted) {
          applyActivitySource(requested, result);
          if (requested === 'arbitrations') selectedRuns = [];
          rewardKey = '';
          resetResults();
        }
      }
    } catch (reason) {
      if (!unmounted) error = String(reason);
    } finally { followAction = false; }
  }

  onMount(() => {
    void pollActivity();
    const timer = setInterval(() => {
      const now = new Date();
      if (dayKey(day) !== dayKey(now) || (missionMode && (period === 7 || period === 30)
        && now.getTime() - day.getTime() >= 60_000)) day = now;
      void pollActivity();
    }, 4000);
    return () => {
      unmounted = true;
      clearInterval(timer);
    };
  });

  async function importFile(event) {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = '';
    if (!file || busy || followAction) return;
    error = '';
    if (file.size > 32 * 1024 * 1024) {
      error = 'Le fichier dépasse 32 Mio.';
      return;
    }
    const requested = kind;
    busy = true;
    followActionVersion++;
    try {
      const result = await invoke('import_activity', { kind: requested, content: await file.text() });
      await invoke('stop_activity_source', { kind: requested });
      if (unmounted) return;
      applyActivitySource(requested, null);
      histories = { ...histories, [requested]: { ...result, filename: file.name } };
      if (requested === 'arbitrations') selectedRuns = [];
      rewardKey = '';
      resetResults();
    } catch (reason) {
      error = String(reason);
    } finally { busy = false; }
  }
</script>

{#snippet missionItems(items, aggregate = false)}
  <div class="reward-head" aria-hidden="true"><span>Platine</span><span>Ducats</span></div>
  <ul class="activity-rewards">{#each items as item (item.key)}
    {@const estimate = values([item])}
    {@const destination = missionRewardSource(item)}
    <li>
      {#if destination}
        <button type="button" class="mission-item" aria-haspopup="dialog" title={item.name}
          onclick={() => openReward(destination)}>
          <span class="mission-image"><RelicImage image={artwork[item.key]?.image} fallback={artwork[item.key]?.fallback_image} size={30} /></span>
          <span>{item.name}</span>
        </button>
      {:else}<span class="mission-item"><span class="mission-image"></span><span>{item.name}</span></span>{/if}
      <span class="mission-links">
        {#if aggregate}
          <button type="button" class="mission-filter" aria-pressed={selectedReward?.key === item.key}
            aria-label={'Filtrer les relevés par ' + item.name} title="Filtrer les missions qui ont rapporté cet objet"
            onclick={() => selectReward(item.key)}>{number.format(item.reports)} {item.reports === 1 ? 'relevé' : 'relevés'}</button>
        {/if}
        {#if destination && onRewardSources}
          <button type="button" class="mission-wiki" title="Voir les sources dans le Wiki"
            aria-label={'Voir les sources de ' + item.name} onclick={() => onRewardSources(destination)}>↗</button>
        {/if}
      </span>
      <span>×{number.format(BigInt(item.quantity))}</span>
      <span>{estimate.plat}</span><span>{estimate.ducats}</span>
    </li>
  {/each}</ul>
{/snippet}

{#snippet missionTotals(estimate, credits, endo, count = null)}
  <dl class="mission-totals" class:period-total={count != null} aria-label={count == null ? 'Récompenses du dernier relevé' : 'Bilan des missions filtrées'}>
    {#if count != null}<div><dt>Missions</dt><dd>{number.format(count)}</dd></div>{/if}
    <div title="Cotations locales disponibles · — si inconnue, ≥ si partielle"><dt>Valeur en platine</dt><dd>{estimate.plat}</dd></div>
    <div title="Valeur connue des pièces Prime · — si inconnue, ≥ si partielle"><dt>Valeur en ducats</dt><dd>{estimate.ducats}</dd></div>
    <div><dt>Crédits</dt><dd>{number.format(BigInt(credits))}</dd></div>
    <div><dt>Endo</dt><dd>{number.format(BigInt(endo))}</dd></div>
  </dl>
{/snippet}

<section class="activity-page" class:missions={missionMode}>
<header class="activity-heading">
  <div>
    <h1>{missionMode ? 'Missions' : 'Analyse de partie'}</h1>
    {#if !missionMode || !source}<p>{source ? source.filename : 'Historique local de WFHelper'}</p>{/if}
    {#if missionOverview}
      <p>{number.format(missionOverview.today)} {missionOverview.today > 1n ? 'missions' : 'mission'} aujourd’hui ·
        {number.format(missionOverview.records)} {missionOverview.records > 1 ? 'relevés enregistrés' : 'relevé enregistré'}</p>
    {/if}
  </div>
</header>

{#if !missionMode}
  <div class="eras activity-tabs" role="group" aria-label="Type de partie">
    <button aria-pressed={kind === 'arbitrations'} disabled={busy || followAction} onclick={() => chooseRunKind('arbitrations')}>Arbitrages</button>
    <button aria-pressed={kind === 'profit-taker'} disabled={busy || followAction} onclick={() => chooseRunKind('profit-taker')}>Profit-Taker</button>
  </div>
{/if}

<details class="activity-tools" open={!source}>
  <summary>Importer et rejouer un historique{missionMode && source ? ' · ' + source.filename : ''}</summary>
  <div class="activity-tool-body">
    <div class="activity-import">
      <label for="activity-file">Importer {fileNames[kind]}</label>
      <input id="activity-file" type="file" accept=".json,application/json" onchange={importFile} disabled={busy || followAction} />
    </div>
    {#if missionMode}
      <MissionReplay rewardReports={source?.rows ?? []} {onRewardSources} />
    {:else if kind === 'profit-taker'}
      <ProfitTakerReplay />
    {:else if kind === 'arbitrations'}
      <ArbitrationReplay />
    {/if}
    <section class="inventory-detail activity-follow" aria-labelledby="activity-follow-title">
      <div>
        <h2 id="activity-follow-title">Suivi de l’historique</h2>
        <p>{followedFile ? `Source suivie · ${followedFile}` : `Choisis le fichier ${fileNames[kind]} de WFHelper.`}</p>
      </div>
      <div class="activity-follow-actions">
        <button type="button" disabled={busy || followAction} onclick={() => changeActivityFollow(false)}>
          {followedFile ? 'Changer de fichier…' : 'Suivre un fichier…'}
        </button>
        {#if followedFile}
          <button type="button" disabled={busy || followAction} onclick={() => changeActivityFollow(true)}>Arrêter le suivi</button>
        {/if}
      </div>
    </section>
  </div>
</details>
{#if followWarning}<p class="notice" role="status">{followWarning}</p>{/if}
{#if busy}<p role="status">Lecture de l’historique…</p>{/if}
{#if error}<p class="notice" role="alert">{source ? 'Historique précédent conservé · ' : ''}{error}</p>{/if}

{#if missionOverview}
  {@const latest = missionOverview.latest}
  <section class="latest-mission" aria-labelledby="latest-mission-title">
    <div class="latest-mission-heading">
      <h2 id="latest-mission-title">Dernier relevé de mission</h2>
      {#if latest}
        <span title={date.format(latest.date)}>{missionDate.format(latest.date)}</span>
        <span>{latest.node ? latest.node + ' · ' : ''}{typeName(latest.type)}</span>
      {/if}
    </div>
    {#if latest}
      {#if BigInt(latest.count) > 1n}<p>Relevé groupé · {number.format(BigInt(latest.count))} missions</p>{/if}
      {#if latest.items.length || latest.credits !== '0' || latest.endo !== '0'}
        {@render missionTotals(values(latest.items), latest.credits, latest.endo)}
        {#if latest.items.length}
          {@render missionItems(latest.items)}
        {/if}
      {:else}
        <p>Aucune récompense enregistrée dans ce relevé.</p>
      {/if}
    {:else}
      <p>Aucun relevé dans cet historique.</p>
    {/if}
  </section>
{/if}

{#if source}
  <div class="eras activity-tabs" role="group" aria-label="Période">
    {#each missionMode ? [...periods.slice(1), periods[0]] : periods as [value, label] (value)}
      <button aria-pressed={period === value} onclick={() => { period = value; resetResults(); }}>{label}</button>
    {/each}
    {#if kind === 'profit-taker'}
      <button type="button" aria-pressed={period === 'custom'} onclick={() => { period = 'custom'; resetResults(); }}>Période personnalisée</button>
    {/if}
  </div>
  {#if kind === 'profit-taker' && period === 'custom'}
    <fieldset class="filters">
      <legend>Dates du début de partie (heure locale)</legend>
      <div class="filter-field">
        <label for="profit-taker-from">Du</label>
        <input id="profit-taker-from" type="date" bind:value={customFrom} oninput={resetResults}
          aria-invalid={reversedPeriod} aria-describedby={reversedPeriod ? 'profit-taker-date-error' : undefined} />
      </div>
      <div class="filter-field">
        <label for="profit-taker-to">Au</label>
        <input id="profit-taker-to" type="date" bind:value={customTo} oninput={resetResults}
          aria-invalid={reversedPeriod} aria-describedby={reversedPeriod ? 'profit-taker-date-error' : undefined} />
      </div>
      {#if reversedPeriod}<p id="profit-taker-date-error" class="notice" role="alert">La date de fin doit être égale ou postérieure à la date de début.</p>{/if}
    </fieldset>
  {/if}
  <search class="filters activity-filters" aria-label="Filtres de l’historique">
    <div class="filter-field">
      <label for="activity-search">Recherche</label>
      <input id="activity-search" type="search" bind:value={search} oninput={resetResults}
        placeholder={missionMode ? 'Récompense ou nœud' : 'Nœud ou type de partie'} />
    </div>
    {#if rowTypes.length}
      <div class="filter-field">
        <label for="activity-type">Type de mission</label>
        <select id="activity-type" bind:value={missionType} onchange={resetResults}>
          <option value="">Tous</option>
          {#each rowTypes as type (type)}<option value={type}>{typeName(type)}</option>{/each}
        </select>
      </div>
    {/if}
    {#if kind === 'arbitrations'}
      <div class="filter-field">
        <label for="arbi-min-vitus">Vitus minimum</label>
        <input id="arbi-min-vitus" type="number" min="0" step="1" bind:value={arbitrationFilters.vitus} oninput={resetResults} />
      </div>
      <div class="filter-field">
        <label for="arbi-min-rotations">Rotations minimum</label>
        <input id="arbi-min-rotations" type="number" min="0" step="1" bind:value={arbitrationFilters.rotations} oninput={resetResults} />
      </div>
      <div class="filter-field">
        <label for="arbi-min-time">Durée minimale (min)</label>
        <input id="arbi-min-time" type="number" min="0" step="any" bind:value={arbitrationFilters.minutes} oninput={resetResults} />
      </div>
      <div class="filter-field">
        <label for="arbi-run-source">Provenance</label>
        <select id="arbi-run-source" bind:value={arbitrationFilters.source} onchange={resetResults}>
          <option value="all">Toutes</option>
          {#each Object.entries(arbitrationSources) as [key, label] (key)}<option value={key}>{label}</option>{/each}
        </select>
      </div>
      {#if source.rows.some(row => row.duplicate)}
        <label><input type="checkbox" bind:checked={arbitrationFilters.showDuplicates} onchange={resetResults} /> Afficher les doublons</label>
      {/if}
    {/if}
    {#if kind === 'profit-taker'}
      <div class="filter-field">
        <label for="profit-taker-squad">Joueurs relevés</label>
        <select id="profit-taker-squad" bind:value={profitTakerSquad} onchange={resetResults}>
          <option value="all">Tous</option>
          <option value="1">1 joueur</option>
          <option value="2">2 joueurs</option>
          <option value="3">3 joueurs</option>
          <option value="4">4 joueurs</option>
          <option value="unknown">Nombre inconnu</option>
        </select>
      </div>
      <div class="filter-field">
        <label for="profit-taker-status">État de la partie</label>
        <select id="profit-taker-status" bind:value={profitTakerStatus} onchange={resetResults}>
          <option value="all">Tous</option>
          <option value="eligible">Chrono retenu dans les statistiques</option>
          <option value="bugged">Incident signalé</option>
          <option value="incomplete">Incomplète ou abandonnée</option>
        </select>
      </div>
      {#if source.rows.some(row => row.duplicate)}
        <label><input type="checkbox" bind:checked={showProfitTakerDuplicates} onchange={resetResults} /> Afficher les doublons</label>
      {/if}
    {/if}
    {#if !missionMode}
      {#if profitTakerTags.length}
        <div class="filter-field">
          <label for="profit-taker-tag">Étiquette</label>
          <select id="profit-taker-tag" value={selectedTag} onchange={event => { profitTakerTag = event.currentTarget.value; resetResults(); }}>
            <option value="">Toutes</option>
            {#each profitTakerTags as [key, label] (key)}<option value={key}>{label}</option>{/each}
          </select>
        </div>
      {/if}
      {#if tagStorageWarning}<p role="status">{tagStorageWarning}</p>{/if}
    {/if}
  </search>
  {#if selectedReward}
    <p class="activity-reward-filter">Récompense · {selectedReward.name}
      <button type="button" onclick={() => selectReward('')}>Retirer le filtre</button>
    </p>
  {/if}
  <p role="status" tabindex="-1" bind:this={resultStatus}>{number.format(rows.length)} / {number.format(source.rows.length)} {missionMode ? 'relevés' : 'parties'}</p>
  {#if source.skipped}<p>{number.format(source.skipped)} entrées en double ou invalides écartées.</p>{/if}

  {#if missionMode}
    <section class="mission-period">
    {@render missionTotals(filteredValues, totalCredits, totalEndo, totalMissions)}
    {#if visibleRewards.length}
      <details class="activity-comparison">
        <summary>Récompenses de la période · {number.format(periodRewards.length)} objets</summary>
        <div role="region" aria-label="Récompenses de la période">
          {@render missionItems(visibleRewards, true)}
        </div>
        {#if rewardPages > 1}
          <div class="inventory-pages" aria-label="Pages des récompenses">
            <button type="button" disabled={currentRewardPage === 0} onclick={() => { rewardPage = currentRewardPage - 1; }}>Précédente</button>
            <span>{currentRewardPage + 1} / {rewardPages}</span>
            <button type="button" disabled={currentRewardPage + 1 === rewardPages} onclick={() => { rewardPage = currentRewardPage + 1; }}>Suivante</button>
          </div>
        {/if}
      </details>
    {/if}
    </section>
  {:else}
    <dl class="activity-totals" aria-label="Durées des parties filtrées">
      <div><dt>{kind === 'arbitrations' ? 'Plus longue partie' : 'Meilleur temps'}</dt><dd>{duration(best)}</dd></div>
      <div><dt>Moyenne</dt><dd>{duration(average)}</dd></div>
      <div><dt>Parties dans les statistiques</dt><dd>{number.format(eligibleRuns.length)} / {number.format(rows.length)}</dd></div>
    </dl>
    {#if kind === 'arbitrations' && (source.rows.length >= 2 || arbitrationRuns.length)}
      <section class="activity-comparison" aria-labelledby="activity-arbitration-comparison">
        <h2 id="activity-arbitration-comparison">Comparer les arbitrages</h2>
        <p role="status">{arbitrationRuns.length} / {maxSelectedRuns} parties sélectionnées. Ouvre les parties ci-dessous pour en choisir au moins deux.</p>
        {#if arbitrationRuns.length}
          <button type="button" onclick={() => { selectedRuns = []; }}>Vider la sélection</button>
        {/if}
        {#if arbitrationRows.length}
          <div class="arbitration-average">
            <div class="filter-field">
              <label for="arbitration-average-scope">Périmètre de la moyenne</label>
              <select id="arbitration-average-scope" bind:value={arbitrationAverageScope}>
                <option value="selection">Parties sélectionnées</option>
                <option value="filtered">Historique filtré</option>
                <option value="missionType">Même type de mission</option>
                <option value="node">Même nœud</option>
                <option value="squad">Même nombre de joueurs relevés</option>
              </select>
            </div>
            <p role="status">{arbitrationPool.length
              ? `${number.format(arbitrationPool.length)} ${arbitrationPool.length === 1 ? 'partie retenue' : 'parties retenues'}`
              : 'Aucune partie exploitable dans ce périmètre.'}</p>
          </div>
          {#if arbitrationAverageScope !== 'selection' && arbitrationAverageScope !== 'filtered'}
            <p>La première partie du tableau sert de référence.</p>
          {/if}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable tables need a focus target.) -->
          <div class="activity-table" role="region" aria-labelledby="activity-arbitration-comparison" tabindex="0">
            <table>
              <thead><tr><th scope="col">Mesure</th>
                {#each arbitrationRuns as run (run.id)}
                  <th scope="col">{run.node ?? run.label ?? typeName(run.type)}
                    <small>{date.format(run.date)}{run.truncated ? ' · Journal tronqué' : ''}</small>
                  </th>
                {/each}
                <th scope="col">Moyenne</th>
              </tr></thead>
              <tbody>{#each arbitrationRows as row (row.label)}
                <tr><th scope="row">{row.label}</th>
                  {#each row.cells as cell}
                    <td>{#if cell.best}<strong class="arbitration-best">{formatArbitration(cell.value, row.format)} <span class="sr-only">(meilleure valeur)</span></strong>
                      {:else}{formatArbitration(cell.value, row.format)}{/if}{#if cell.estimated} <small>estimé</small>{/if}</td>
                  {/each}
                  <td>{formatArbitration(row.mean, row.format)}{#if row.estimatedMean}<small>avec estimation</small>{/if}</td>
                </tr>
              {/each}</tbody>
            </table>
          </div>
          <p>Les journaux tronqués sont écartés de la moyenne et des meilleures valeurs.</p>
        {/if}
      </section>
    {/if}
    {#if kind === 'profit-taker'}
      <ProfitTakerTrend runs={eligibleRuns} onSelect={openTrendRun} />
    {/if}
    {#if comparisons.length}
      <details class="activity-comparison">
        <summary>Comparer les chronos Profit-Taker</summary>
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable tables need a focus target.) -->
        <div class="activity-table" role="region" aria-label="Comparaison des chronos" tabindex="0">
          <table>
            <thead><tr><th scope="col">Mesure</th><th scope="col">Meilleur</th><th scope="col">Médiane</th><th scope="col">Moyenne</th></tr></thead>
            <tbody>{#each comparisons as row (row.title)}
              <tr><th scope="row">{row.title}</th><td>{duration(row.best)}</td><td>{duration(row.median)}</td><td>{duration(row.average)}</td></tr>
            {/each}</tbody>
          </table>
        </div>
      </details>
    {/if}
  {/if}

  {#if !missionMode}<h2 class="activity-history-title">Historique des parties</h2>{/if}
  {#if !visible.length}<p>Aucun résultat pour les filtres choisis.</p>{/if}
  {#if kind === 'arbitrations' && vitusWarning}<p role="status">{vitusWarning}</p>{/if}
  <div class="activity-entries" bind:this={entries}>
    {#each visible as row (row.id)}
      {@const noteKey = activityNoteKey(kind, row)}
      <details data-run-id={row.id} ontoggle={(event) => rememberOpenRun(event, row)}>
        <summary>
          {#if missionMode}
            {@const estimate = values(row.items)}
            <span class="mission-row">
              <span title={date.format(row.date)}>{missionDate.format(row.date)}</span>
              <span class="mission-name">{row.node ?? row.label ?? typeName(row.type)}
                {#if row.node || row.label}<small>{typeName(row.type)}</small>{/if}
                {#if BigInt(row.count) > 1n} ×{number.format(BigInt(row.count))}{/if}
              </span>
              <span>{row.items.length} {row.items.length === 1 ? 'objet' : 'objets'}</span>
              <span>{estimate.plat}<img src={platIcon} alt="platine" /></span>
              <span>{estimate.ducats}<img src={ducatsIcon} alt="ducats" /></span>
              <span>{number.format(BigInt(row.credits))}<img src={creditsIcon} alt="crédits" /></span>
              <span>{number.format(BigInt(row.endo))}<img src={endoIcon} alt="endo" /></span>
            </span>
          {:else}
          <span class="activity-row-heading">
            <strong>{row.node ?? row.label ?? typeName(row.type)}</strong>
            {#if kind === 'arbitrations'}
              <span>{row.rotations} rotations · {row.drones ?? '—'} drones · {row.vitus ?? '—'} Vitus</span>
              {#if row.truncated}<strong>Journal tronqué</strong>{/if}
            {/if}
            <span class="activity-row-type">{#if kind !== 'profit-taker' && (row.node || row.label)}{typeName(row.type)}{/if}</span>
            <span class="activity-row-date">{date.format(row.date)}</span>
            <span class="activity-row-count">
              {duration(row.duration)}
            </span>
          </span>
          {/if}
        </summary>
        <div class="activity-entry-body">
          {#if missionMode}
            {#if BigInt(row.count) > 1n}<p>Relevé groupé · {number.format(BigInt(row.count))} missions</p>{/if}
            {#if row.items.length}{@render missionItems(row.items)}{/if}
          {:else if kind === 'arbitrations'}
            {#if source.rows.length >= 2 && !row.duplicate}
              <button type="button" aria-pressed={selectedRuns.includes(row.id)}
                disabled={selectedRuns.length === maxSelectedRuns && !selectedRuns.includes(row.id)}
                aria-label={`Comparer cette partie · ${row.node ?? row.label ?? typeName(row.type)} · ${date.format(row.date)}`}
                onclick={() => toggleRun(row.id)}>Comparer cette partie</button>
            {/if}
            <dl class="arbitration-summary-grid" aria-label="Bilan de l’arbitrage">
              <div><dt>Drones</dt><dd>{row.drones == null ? '—' : number.format(row.drones)}</dd></div>
              <div><dt>Ennemis</dt><dd>{row.enemies == null ? '—' : number.format(row.enemies)}</dd></div>
              <div><dt>Durée</dt><dd>{duration(row.duration)} <small>· {number.format(row.rotations)} rotations</small></dd></div>
              <div><dt>Ennemis par drone</dt><dd>{row.enemies != null && row.drones > 0 ? decimal.format(row.enemies / row.drones) : '—'}</dd></div>
              <div><dt>Intervalle moyen</dt><dd>{formatArbitration(row.stats?.avgDroneIntervalSec, 'seconds')}</dd></div>
              <div><dt>Vitus/min</dt><dd>{row.duplicate || row.truncated ? '—' : formatArbitration(vitusRate(row), 'rate')}
                {#if !row.duplicate && !row.truncated && row.vitus == null && vitusRate(row) != null}<small>estimé</small>{/if}
              </dd></div>
            </dl>
            <p>{arbitrationSources[row.source] ?? 'Provenance inconnue'}</p>
            {#if row.duplicate}<p>Doublon · hors des statistiques</p>
            {:else if row.truncated}<p>Journal tronqué · hors des statistiques</p>{:else}
              <p>{perMinute(row.drones, row.duration)} drones/min · {perMinute(row.enemies, row.duration)} ennemis/min</p>
            {/if}
            {#if openRuns.includes(row.id)}
              {#key row.id + ':' + row.date}
                {#if row.stats}
                  <ArbitrationTimeline stats={row.stats} missionType={row.type}>
                    {#snippet vitus()}<ArbitrationVitus run={row} onSave={updateVitus} />{/snippet}
                  </ArbitrationTimeline>
                {:else}
                  <ArbitrationVitus run={row} onSave={updateVitus} />
                {/if}
              {/key}
            {/if}
          {:else}
            <p>{row.phase_count} phases · {row.timings?.exclusion ?? 'Terminée'}{row.timings?.exclusion ? ' · hors des statistiques' : ''}</p>
            <p>{row.squad_size == null ? 'Nombre de joueurs inconnu' : row.squad_size === 1 ? '1 joueur relevé' : `${row.squad_size} joueurs relevés`}</p>
            {#if openRuns.includes(row.id)}
              <ProfitTakerComparison run={row} rows={source.rows} {duration} />
            {/if}
            {#if row.timings?.flight != null}<p>Trajet · {duration(row.timings.flight)}</p>{/if}
            {#if row.timings?.phases.length}
              <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable tables need a focus target.) -->
              <div class="activity-table" role="region" aria-label="Chronos par phase" tabindex="0">
                <table>
                  <thead><tr><th scope="col">Phase</th><th scope="col">Temps écoulé</th><th scope="col">Durée de phase</th><th scope="col">Boucliers</th><th scope="col">Pattes</th><th scope="col">Corps</th><th scope="col">Pylônes</th></tr></thead>
                  <tbody>{#each profitTakerPhaseRows(row.timings) as { index, phase, elapsed } (index)}
                    <tr><th scope="row">{index}</th><td>{duration(elapsed)}</td><td>{duration(phase?.total)}</td><td>{duration(phase?.shield)}</td><td>{duration(phase?.leg)}</td><td>{duration(phase?.body)}</td><td>{duration(phase?.pylon)}</td></tr>
                  {/each}</tbody>
                </table>
              </div>
              <details class="activity-parts">
                <summary>Détail des boucliers et des pattes</summary>
                {#each row.timings.phases as phase (phase.index)}
                  <p>Phase {phase.index}</p>
                  <ul>
                    {#each [...phase.shields, ...phase.legs] as [name, seconds]}
                      <li>{name} · {duration(seconds)}</li>
                    {/each}
                  </ul>
                {/each}
              </details>
            {/if}
          {/if}
          {#if !missionMode && openRuns.includes(row.id)}
            {@const tagStorageKey = profitTakerTagStorageKey(row, kind)}
            {#if tagStorageKey}
              <ProfitTakerTags tags={tagsFor(row)} override={tagOverrides.has(tagStorageKey)} onSave={tags => saveTags(row, tags)} />
            {:else if row.tags?.length}
              <p>Étiquettes importées · {row.tags.join(', ')}</p>
            {/if}
          {/if}
          {#if noteKey}
            {#key noteKey}<ActivityNote {noteKey} />{/key}
          {:else if !missionMode}
            <p>Cette partie n’a pas d’identifiant compatible avec les notes locales.</p>
          {/if}
        </div>
      </details>
    {/each}
  </div>
  {#if pages > 1}
    <div class="inventory-pages">
      <button disabled={currentPage === 0} onclick={() => { page = currentPage - 1; }}>Précédente</button>
      <span>{currentPage + 1} / {pages}</span>
      <button disabled={currentPage + 1 >= pages} onclick={() => { page = currentPage + 1; }}>Suivante</button>
    </div>
  {/if}
{/if}
</section>

{#if missionMode && rewardDetail}
  <WorldItemDialog item={rewardDetail} onSources={onRewardSources} onClose={() => { rewardDetail = null; }} />
{/if}

<style>
  .activity-page { max-inline-size: 1280px; min-inline-size: 0; margin-inline: auto; container-type: inline-size; }
  .activity-heading p { margin-block: .2rem; }
  .activity-tools { border: 1px solid var(--border); border-radius: 8px; margin-block: .65rem; background: var(--panel); }
  .activity-tools > summary { padding: .55rem .85rem; font-weight: 650; }
  .activity-tool-body { padding: .6rem .85rem .85rem; border-block-start: 1px solid var(--border); }
  .activity-import { display: grid; grid-template-columns: minmax(0, 1fr); width: fit-content; max-width: 100%; gap: .3rem; margin-block: .25rem .75rem; }
  .activity-import input { max-width: 100%; }
  .activity-follow-actions { display: flex; flex-wrap: wrap; gap: .5rem; }
  .activity-tabs { gap: .25rem; margin-block: .75rem .65rem; border-block-end: 1px solid var(--border); }
  .activity-tabs button { border: 0; border-radius: 0; background: transparent; padding: .55rem .7rem; border-block-end: 2px solid transparent; }
  .activity-tabs button[aria-pressed="true"] { border-block-end-color: var(--accent); color: var(--accent); }
  .activity-filters { border: 1px solid var(--border); padding: .75rem; border-radius: 8px; background: var(--panel); }
  .activity-filters input[type="checkbox"] { width: auto; justify-self: start; }
  .latest-mission, .mission-period { padding: 1rem; border: 1px solid var(--border); background: var(--panel); border-radius: .6rem; }
  .latest-mission h2 { margin: 0; font-size: 1rem; }
  .latest-mission-heading { margin-bottom: .75rem; }
  .latest-mission-heading span { font-size: var(--type-small); }
  .latest-mission-heading span:last-child { text-transform: uppercase; }
  .mission-period .activity-comparison { margin: .75rem 0 0; font-size: var(--type-small); color: var(--accent); }
  .mission-totals { display: grid; grid-template-columns: repeat(4, minmax(0,1fr)); gap: .5rem; margin: 0; }
  .mission-totals.period-total { grid-template-columns: repeat(5, minmax(0,1fr)); }
  .mission-totals dt, .reward-head { color: var(--muted); font-size: var(--type-caption); text-transform: uppercase; letter-spacing: .06em; }
  .mission-totals dd { font: 1.15rem/1.45 var(--electron-display, system-ui); font-variant-numeric: tabular-nums; margin: 0; overflow-wrap: anywhere; }
  .missions .activity-tabs button { padding: .8rem 1rem; color: var(--muted); }
  .missions .activity-tabs button[aria-pressed=true] { border-color: currentColor; color: inherit; }
  .missions .activity-filters { display: flex; flex-wrap: wrap; align-items: end; padding: .5rem .75rem; font-size: var(--type-small); }
  .missions .activity-filters .filter-field:first-child { flex: 1 1 14rem; }
  .missions .activity-filters .filter-field:last-child { order: -1; }
  .missions .activity-entries { display: grid; gap: .5rem; background: none; border: 0; margin-top: 1rem; }
  .missions .activity-entries > details { border: 1px solid var(--border); border-radius: .55rem; background: var(--panel); }
  .missions .activity-entries > details > summary { padding: .5rem .75rem; color: var(--muted); font-size: max(12px, .9rem); }
  .mission-row { display: inline-grid; width: calc(100% - 1.4rem); vertical-align: middle; grid-template-columns: 7rem 1fr auto 5rem 4rem 6rem 4rem; align-items: center; gap: .75rem; font-variant-numeric: tabular-nums; }
  .mission-row > span { min-width: 0; overflow-wrap: anywhere; }
  .mission-row > span:nth-child(n+4) { text-align: end; }
  .mission-row img { width: .8rem; height: .8rem; object-fit: contain; margin-left: .3rem; vertical-align: middle; }
  .mission-name { color: var(--text); }
  .mission-name small { color: var(--muted); }
  @container (max-width: 40rem) {
    .mission-row { grid-template-columns: repeat(4, minmax(0,1fr)); gap: .25rem; }
    .mission-name { grid-column: span 2; }
    .mission-totals, .mission-totals.period-total { grid-template-columns: repeat(2, minmax(0,1fr)); }
  }
  .latest-mission-heading { display: flex; flex-wrap: wrap; align-items: baseline; gap: .2rem .8rem; }
  .latest-mission-heading span, .activity-row-type, .activity-row-date { color: var(--muted); }
  .reward-head, .activity-rewards li { display: grid; align-items: center; grid-template-columns: minmax(0,1fr) auto auto 4rem 3.5rem; gap: .5rem; text-align: end; }
  .reward-head { margin: .85rem 0 .75rem; }
  .reward-head span:first-child { grid-column: 4; }
  .activity-rewards { list-style: none; padding: 0; margin: 0; max-height: 420px; overflow-y: auto; }
  .activity-rewards li { min-height: 2.5rem; font-size: max(12px, .9rem); overflow-wrap: anywhere; }
  .activity-rewards li + li { border-top: 1px solid color-mix(in srgb, var(--border) 45%, transparent); }
  .mission-image { display: grid; place-items: center; flex: 0 0 2rem; }
  .mission-item { display: flex; align-items: center; gap: .5rem; min-width: 0; text-align: start; padding: 0; border: 0; background: transparent; color: var(--text); font: inherit; }
  .mission-item > span:last-child { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .mission-links { display: inline-flex; gap: .3rem; align-items: center; }
  .mission-links button { color: var(--muted); font-size: var(--type-small); background: transparent; padding: .1rem .25rem; }
  .mission-links .mission-wiki { border: 0; font-size: max(12px, .95rem); }
  button.mission-item:hover, .mission-links button:hover, .mission-links button[aria-pressed="true"] { color: var(--accent); }
  .mission-period .activity-rewards { color: var(--muted); }
  @container (max-width: 32rem) {
    .mission-links { grid-column: 1 / -1; grid-row: 2; justify-self: start; }
    .reward-head, .activity-rewards li { grid-template-columns: minmax(0,1fr) auto 3.4rem 3rem; gap: .25rem; }
    .reward-head span:first-child { grid-column: 3; }
  }
  .activity-totals { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: .5rem; }
  .activity-totals > div { border: 1px solid var(--border); background: var(--panel); padding: .6rem .8rem; border-radius: 6px; }
  .activity-totals dt, .arbitration-summary-grid dt { color: var(--muted); font-size: var(--type-small); }
  .activity-totals dd { margin: .2rem 0 0; font-weight: 650; }
  .activity-history-title { margin-block: 1.15rem .55rem; }
  .activity-entries { border: 1px solid var(--border); border-radius: 8px; background: var(--panel); }
  .activity-entries:empty { display: none; }
  .activity-entries > details + details { border-block-start: 1px solid var(--border); }
  summary { cursor: pointer; }
  .activity-entries > details > summary { padding: .6rem .85rem; }
  .activity-entries > details[open] > summary { border-block-end: 1px solid var(--border); }
  .activity-row-heading { display: inline-flex; vertical-align: middle; width: calc(100% - 1.4rem); gap: .25rem .8rem; flex-wrap: wrap; align-items: baseline; }
  .activity-row-heading strong { overflow-wrap: anywhere; }
  .activity-row-type:empty { display: none; }
  .activity-row-date { margin-inline-start: auto; }
  .activity-row-count { min-inline-size: 6rem; text-align: end; white-space: nowrap; }
  .activity-entry-body { padding: .6rem .85rem .85rem; min-inline-size: 0; }
  .arbitration-summary-grid {
    display: grid; grid-template-columns: repeat(6, minmax(0, 1fr));
    gap: 1px; border: 1px solid var(--border); border-radius: 8px; background: var(--border); overflow: hidden;
  }
  .arbitration-summary-grid > div { min-inline-size: 0; padding: .55rem .65rem; background: var(--panel); }
  .arbitration-summary-grid dt { overflow-wrap: anywhere; }
  .arbitration-summary-grid dd { margin: .2rem 0 0; font-weight: 700; overflow-wrap: anywhere; }
  @container (max-width: 46rem) {
    .arbitration-summary-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); }
  }
  @container (max-width: 24rem) {
    .arbitration-summary-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .activity-comparison { margin-block: .7rem; }
  .activity-comparison th small { display: block; color: var(--muted); font-weight: normal; }
  .activity-comparison td small, .arbitration-summary-grid dd small { display: block; color: var(--muted); }
  .arbitration-best { color: var(--accent); }
  .arbitration-average { display: flex; flex-wrap: wrap; align-items: end; gap: .5rem 1rem; margin-block: .55rem; }
  .arbitration-average select { max-inline-size: 100%; }
  .activity-table { overflow: auto; margin-block: .55rem; }
  .activity-table table { width: 100%; min-width: 24rem; border-collapse: separate; border-spacing: 0; }
  .activity-table th, .activity-table td { text-align: start; padding: .3rem .6rem; white-space: nowrap; border-block-end: 1px solid var(--border); }
  .activity-table thead { position: sticky; inset-block-start: 0; z-index: 1; background: var(--panel); }
  .activity-table tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  .activity-parts ul { margin-block-start: .2rem; }
  .activity-reward-filter { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
</style>
