<script>
  import { onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import DashboardMasteryGoals from './DashboardMasteryGoals.svelte';
  import DashboardMarketAlerts from './DashboardMarketAlerts.svelte';
  import DashboardInventoryValue from './DashboardInventoryValue.svelte';
  import { DASHBOARD_PRESETS, DASHBOARD_WIDGETS as labels, dashboardLayoutForPreset, dashboardSpans, normalizeDashboardLayouts, planDashboardColumns, updateDashboardLayout } from './dashboardLayout.js';
  import { summarizeTradeMonth, tradePeriod } from './tradeSummary.js';
  import { worldDate, remaining } from './worldDisplay.js';
  import { arbitrationOutcome, latestHistoryRows } from './dashboardHistory.js';
  import { cycleDisplay } from './worldCycles.js';
  import { filterFissures, FISSURE_MODES, FISSURE_MODE_KEY, readFissureMode } from './worldFissures.js';
  import { NAV_ICON_URLS } from '../../src/lib/navIconUrls.js';

  let { data, busy, error, refresh, openWorld, openFoundry, tradeHistory = null,
    activityHistory = $bindable({}), openHistory, marketObservations, openMarket, openMasteryGoals } = $props();

  const preference = 'wfhelper-dashboard-layout-v1';
  const fissurePreference = 'wfhelper-dashboard-fissures-v1';
  const fissureEras = ['Lith', 'Meso', 'Neo', 'Axi', 'Requiem', 'Omnia'];
  const widgetIcons = {
    cycles: 'world', fissures: 'world', baro: 'world', foundry: 'foundry',
    goals: 'foundry', masteryGoals: 'mastery', inventoryValue: 'inventory',
    marketAlerts: 'market', trades: 'analytics', mission: 'missions', arbitration: 'arbi',
  };
  const destinations = {
    trades: ['Analyse des échanges', 'Voir les échanges'],
    mission: ['Missions', 'Voir les missions'],
    arbitration: ['Analyse de partie', 'Voir les arbitrages'],
  };
  const number = new Intl.NumberFormat('fr-FR');
  const signed = new Intl.NumberFormat('fr-FR', { signDisplay: 'exceptZero' });
  const monthFormat = new Intl.DateTimeFormat('fr-FR', { month: 'long', year: 'numeric' });

  function loadLayouts() {
    try {
      const saved = JSON.parse(localStorage.getItem(preference) ?? 'null');
      if (saved) return normalizeDashboardLayouts(saved);
      if (localStorage.getItem('wfhelper-dashboard-fissures-first') === 'true') {
        return normalizeDashboardLayouts({ order: ['fissures'], hidden: [] });
      }
    } catch {}
    return normalizeDashboardLayouts(null);
  }

  let layouts = $state.raw(loadLayouts());
  let fissureOptions = $state.raw(loadFissureOptions());
  let fissureMode = $state(readFissureMode());
  let breakpoint = $state('narrow');
  let grid = $state(null);
  const layout = $derived(layouts[breakpoint]);
  const widthLabel = { 1: 'Une colonne', 2: 'Deux colonnes', full: 'Pleine largeur' };
  let layoutError = $state('');
  let now = $state(Date.now());
  let foundry = $state.raw(null);
  let foundryError = $state('');
  let foundryBusy = $state(false);
  let arbitrationWarning = $state('');
  let arbitrationRevision = null;
  let arbitrationPending = false;
  let closed = false;
  let valueWidget = $state(null);
  let goalsWidget = $state(null);
  const sections = $derived(layout.order.filter(id => !layout.hidden.includes(id)));
  const columnGroups = $derived(breakpoint === 'wide' ? planDashboardColumns(layout) : []);
  const showFoundry = $derived(sections.includes('foundry') || sections.includes('goals'));
  const showArbitrations = $derived(sections.includes('arbitration'));
  const ready = $derived((foundry?.orders ?? []).filter(order =>
    Number.isFinite(order.deadline) && Math.abs(order.deadline) <= 8.64e15 && order.deadline <= now));
  const fissures = $derived(filterFissures(data?.fissures ?? [], fissureMode, '', now)
    .filter(row => !fissureOptions.hidden.includes(row.tier)));
  const visit = $derived(data?.baro);
  const baroPresent = $derived(visit != null && now >= visit.start && now < visit.end);
  const tradeMonth = $derived(tradePeriod(now, 'month'));
  const monthLabel = $derived(monthFormat.format(new Date(tradeMonth + '-01T12:00:00')));
  const monthlyTrades = $derived(tradeHistory && summarizeTradeMonth(tradeHistory.rows ?? [], tradeMonth));
  const latestTrades = $derived(latestHistoryRows(tradeHistory, 3));
  const lastMission = $derived(latestHistoryRows(activityHistory.missions)[0]);
  const recentRuns = $derived(latestHistoryRows(activityHistory.arbitrations, 5));
  const duration = (seconds) => Number.isFinite(seconds) && seconds >= 0
    ? `${Math.floor(seconds / 60)} min ${Math.floor(seconds % 60)} s` : null;

  function loadFissureOptions() {
    try {
      const saved = JSON.parse(localStorage.getItem(fissurePreference) ?? 'null');
      return {
        limit: Number.isInteger(saved?.limit) && saved.limit >= 1 && saved.limit <= 20 ? saved.limit : 5,
        hidden: Array.isArray(saved?.hidden) ? fissureEras.filter(era => saved.hidden.includes(era)) : [],
      };
    } catch { return { limit: 5, hidden: [] }; }
  }

  function saveFissureOptions(next) {
    fissureOptions = next;
    try { localStorage.setItem(fissurePreference, JSON.stringify(next)); }
    catch { layoutError = 'Réglages de fissures conservés pour cette session.'; }
  }

  function saveLayout(next) {
    layouts = { ...layouts, [breakpoint]: next };
    try {
      localStorage.setItem(preference, JSON.stringify(layouts));
      layoutError = '';
    } catch {
      layoutError = 'Disposition conservée pour cette session.';
    }
  }

  function editLayout(id, action) {
    saveLayout(updateDashboardLayout(layout, id, action));
  }

  $effect(() => {
    const node = grid;
    if (!node) return;
    const sync = () => {
      breakpoint = getComputedStyle(node).getPropertyValue('--dashboard-layout-mode').trim() === 'wide' ? 'wide' : 'narrow';
    };
    sync();
    const observer = new ResizeObserver(sync);
    observer.observe(node);
    return () => observer.disconnect();
  });

  async function loadFoundry() {
    if (foundryBusy) return;
    foundryBusy = true;
    try {
      foundry = await invoke('foundry_snapshot');
      foundryError = '';
    } catch (problem) {
      foundryError = String(problem);
    } finally {
      foundryBusy = false;
    }
  }

  function refreshDashboard() {
    refresh();
    if (showFoundry) loadFoundry();
    if (showArbitrations) void refreshArbitrations();
    void valueWidget?.refresh();
    void goalsWidget?.refresh();
  }

  async function refreshArbitrations() {
    if (arbitrationPending) return;
    arbitrationPending = true;
    try {
      const report = await invoke('poll_activity_source', { kind: 'arbitrations', seen: arbitrationRevision });
      if (closed) return;
      arbitrationRevision = report?.revision ?? null;
      arbitrationWarning = report?.warning ?? '';
      if (report?.snapshot) {
        activityHistory = { ...activityHistory, arbitrations: { ...report.snapshot, filename: report.filename } };
      }
    } catch (reason) {
      if (!closed) arbitrationWarning = String(reason);
    } finally { arbitrationPending = false; }
  }

  $effect(() => {
    if (showFoundry) untrack(loadFoundry);
  });

  $effect(() => {
    if (!showArbitrations) return;
    untrack(refreshArbitrations);
    const timer = setInterval(refreshArbitrations, 4000);
    return () => clearInterval(timer);
  });

  onMount(() => {
    const timer = setInterval(() => { now = Date.now(); }, 1000);
    return () => {
      closed = true;
      clearInterval(timer);
    };
  });
</script>

<svelte:window onstorage={(event) => {
  if (event.storageArea === localStorage && (event.key === FISSURE_MODE_KEY || event.key === null)) fissureMode = readFissureMode();
}} />

<div class="dashboard-width">
<header class="dashboard-heading">
  <div><h1>Tableau de bord</h1><p>{data?.source ? (data.partial ? 'Digital Extremes' : 'WFCD') + ' · PC · ' + worldDate.format(data.source) : 'État du monde · PC'}</p></div>
  <button type="button" onclick={refreshDashboard} disabled={busy || foundryBusy}>Actualiser</button>
</header>

{#if data?.warning}<p class="notice" role="status">{data.warning}</p>{/if}
{#if error}<p class="notice" role="status">{data ? 'Dernier relevé conservé · ' : ''}{error}</p>{/if}
{#if busy && !data}<p role="status">Chargement du monde…</p>{/if}
{#if showFoundry}
  {#if foundryError}<p class="notice" role="status">{foundry ? 'Dernier relevé de fonderie conservé · ' : ''}{foundryError}</p>{/if}
  {#each foundry?.warnings ?? [] as warning}
    <p class="notice">{warning}</p>
  {/each}
{/if}

<details class="layout-options">
  <summary>Disposition</summary>
  <div class="presets" role="group" aria-label="Préréglages de disposition">
    {#each DASHBOARD_PRESETS as preset (preset.id)}
      <button type="button" onclick={() => saveLayout(dashboardLayoutForPreset(preset.id))}>{preset.label}</button>
    {/each}
  </div>
  <fieldset>
    <legend>Modules du tableau de bord · {breakpoint === 'wide' ? 'Large' : 'Compacte'}</legend>
    {#each layout.order as id, index (id)}
      <div class="module-option">
        <input id={'dashboard-show-' + id} type="checkbox" checked={!layout.hidden.includes(id)}
          disabled={sections.length === 1 && sections[0] === id} onchange={() => editLayout(id, 'toggle')}>
        <label for={'dashboard-show-' + id}>{labels[id]}</label>
        {#if breakpoint === 'wide'}
          <select aria-label={'Largeur · ' + labels[id]} value={layout.spans[id]}
            onchange={event => editLayout(id, event.currentTarget.value === 'full' ? 'full' : Number(event.currentTarget.value))}>
            {#each dashboardSpans(id) as width}<option value={width}>{widthLabel[width]}</option>{/each}
          </select>
          {#if layout.spans[id] === 1}
            <select aria-label={'Colonne · ' + labels[id]} value={layout.columns[id] === 0 ? 'left' : layout.columns[id] === 1 ? 'right' : 'auto'}
              onchange={event => editLayout(id, event.currentTarget.value)}>
              <option value="auto">Automatique</option>
              <option value="left">Gauche</option>
              <option value="right">Droite</option>
            </select>
          {/if}
        {/if}
        <button type="button" aria-label={'Monter ' + labels[id]} disabled={index === 0} onclick={() => editLayout(id, 'up')}>↑</button>
        <button type="button" aria-label={'Descendre ' + labels[id]} disabled={index === layout.order.length - 1} onclick={() => editLayout(id, 'down')}>↓</button>
      </div>
    {/each}
  </fieldset>
  {#if sections.includes('fissures')}
    <fieldset class="fissure-options">
      <legend>Carte Fissures</legend>
      <label>Nombre de fissures affichées <input type="number" min="1" max="20" value={fissureOptions.limit}
        onchange={(event) => {
          const number = event.currentTarget.valueAsNumber;
          if (Number.isInteger(number) && number >= 1 && number <= 20) saveFissureOptions({ ...fissureOptions, limit: number });
          else event.currentTarget.value = fissureOptions.limit;
        }}></label>
      <div role="group" aria-label="Ères affichées">
        {#each fissureEras as era (era)}
          <label><input type="checkbox" checked={!fissureOptions.hidden.includes(era)}
            onchange={(event) => saveFissureOptions({ ...fissureOptions,
              hidden: event.currentTarget.checked ? fissureOptions.hidden.filter(item => item !== era) : [...fissureOptions.hidden, era] })}>{era}</label>
        {/each}
      </div>
    </fieldset>
  {/if}
  {#if layoutError}<p role="status">{layoutError}</p>{/if}
</details>

<div class="dashboard-grid" bind:this={grid}>
{#if breakpoint === 'wide'}
  {#each columnGroups as group (group.id)}
    {#if group.full}
      {@render dashboardWidget(group.id)}
    {:else}
      <div class="dashboard-column-group">
        {#each group.columns as column, index (index)}
          <div class="dashboard-column" data-column={index}>
            {#each column as section (section)}{@render dashboardWidget(section)}{/each}
          </div>
        {/each}
      </div>
    {/if}
  {/each}
{:else}
  {#each sections as section (section)}{@render dashboardWidget(section)}{/each}
{/if}
</div>
</div>

{#snippet widgetAction(label, action)}
  <button class="widget-open" type="button" aria-label={label} title={label} onclick={action}>
    <svg viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor"
      stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <path d="M9.5 2.5h4v4M13.5 2.5 8 8M12.5 9.5V13H3V3.5h3.5" />
    </svg>
  </button>
{/snippet}

{#snippet dashboardWidget(section)}
  <section class="dashboard-block" data-span={layout.spans[section]} aria-label={labels[section]}>
    <header>
      <img src={NAV_ICON_URLS[widgetIcons[section]]} alt="" width="17" height="17" />
      {#if section === 'fissures'}
        <div class="widget-title"><h2>{labels[section]}</h2><p>{FISSURE_MODES[fissureMode]}</p></div>
      {:else}<h2>{labels[section]}</h2>{/if}
      {#if section === 'cycles'}
        {@render widgetAction('Voir les cycles', () => openWorld('Cycles'))}
      {:else if section === 'fissures'}
        {@render widgetAction('Voir les fissures', () => openWorld('Fissures'))}
      {:else if section === 'baro'}
        {@render widgetAction('Voir les offres de Baro', () => openWorld('Baro'))}
      {:else if section === 'foundry'}
        {@render widgetAction('Voir les fabrications', () => openFoundry('En cours'))}
      {:else if section === 'goals'}
        {@render widgetAction('Voir les objectifs', () => openFoundry('Objectifs'))}
      {:else if section === 'masteryGoals' && openMasteryGoals}
        {@render widgetAction('Voir les objectifs de Maîtrise', openMasteryGoals)}
      {:else if section === 'inventoryValue' && openHistory}
        {@render widgetAction('Voir l’inventaire', () => openHistory('Inventaire'))}
      {:else if section === 'marketAlerts' && openMarket}
        {@render widgetAction('Voir le Marché', () => openMarket(null))}
      {:else if openHistory && destinations[section]}
        {@render widgetAction(destinations[section][1], () => openHistory(destinations[section][0]))}
      {/if}
    </header>
    {#if section === 'arbitration' && arbitrationWarning}
      <p class="notice" role="status">{activityHistory.arbitrations ? 'Dernier historique valide conservé · ' : ''}{arbitrationWarning}</p>
    {/if}
    <div class="dashboard-cards">
      {#if section === 'cycles'}
        {#if data?.cycles?.length}
          <ul class="widget-rows">
            {#each data.cycles as cycle (cycle.name)}
              {@const status = cycleDisplay(cycle, now)}
              <li><strong>{cycle.name}</strong><span>{status?.phase ?? 'Périmé'}{status?.next ? ' → ' + status.next : ''}</span>
                <time class:urgent={status?.urgent}>{status?.time ?? '—'}</time></li>
            {/each}
          </ul>
        {:else}
          <p>{data ? 'Aucun cycle renseigné.' : 'Relevé des cycles indisponible.'}</p>
        {/if}
      {:else if section === 'fissures'}
        {#if fissures.length}
          <ul class="widget-rows">
            {#each fissures.slice(0, fissureOptions.limit) as row}
              <li><strong class="era-badge">{row.tier}</strong><span>{row.mission} · {row.node}</span>
                <time>{remaining(row.end, now)}</time></li>
            {/each}
          </ul>
          {#if fissures.length > fissureOptions.limit}
            {@const overflow = fissures.length - fissureOptions.limit}
            <button type="button" class="widget-more" onclick={() => openWorld('Fissures')}>+ {overflow} {overflow === 1 ? 'autre fissure' : 'autres fissures'}</button>
          {/if}
        {:else}
          <p>{data ? 'Aucune fissure active dans ce relevé.' : 'Relevé des fissures indisponible.'}</p>
        {/if}
      {:else if section === 'baro'}
        {#if visit}
          <article>
            <h3>{visit.location}</h3>
            <p>{now < visit.start ? 'Arrivée dans ' + remaining(visit.start, now)
              : baroPresent ? 'Départ dans ' + remaining(visit.end, now) : 'Visite terminée'}</p>
          </article>
        {:else}<p>Visite indisponible dans ce relevé.</p>{/if}
      {:else if section === 'foundry'}
        {#if foundryBusy && !foundry}<p role="status">Chargement de la fonderie…</p>
        {:else if foundry?.source == null}<p>Instantané d’inventaire indisponible.</p>
        {:else}
          {#each ready.slice(0, 5) as order}
            <article><h3>{order.name}</h3><p>Prête depuis le {worldDate.format(order.deadline)}</p></article>
          {:else}
            <p>Aucune fabrication prête dans l’instantané du {worldDate.format(foundry.source * 1000)}.</p>
          {/each}
          {#if ready.length > 5}<p>{number.format(ready.length)} fabrications prêtes au total.</p>{/if}
        {/if}
      {:else if section === 'goals'}
        {#if foundryBusy && !foundry}<p role="status">Chargement des objectifs…</p>
        {:else if !foundry}<p>Objectifs indisponibles.</p>
        {:else}
          {#each foundry.goals.slice(0, 5) as goal (goal.id)}
            <article><h3>{goal.name}</h3><p>Quantité visée · {number.format(BigInt(goal.count))}</p></article>
          {:else}
            <p>Aucun objectif enregistré dans la fonderie.</p>
          {/each}
          {#if foundry.goals.length > 5}<p>{number.format(foundry.goals.length)} objectifs enregistrés au total.</p>{/if}
        {/if}
      {:else if section === 'masteryGoals'}
        <DashboardMasteryGoals bind:this={goalsWidget} />
      {:else if section === 'inventoryValue'}
        <DashboardInventoryValue bind:this={valueWidget} />
      {:else if section === 'marketAlerts'}
        <DashboardMarketAlerts observed={marketObservations} {now} {openMarket} />
      {:else if section === 'trades'}
        <article class="trade-summary">
          <h3>Ce mois-ci · {monthLabel}</h3>
          {#if monthlyTrades?.transactions}
            <dl aria-label="Flux mensuels en platines">
              <div><dt>Platines reçus</dt><dd>{number.format(monthlyTrades.received)}</dd></div>
              <div><dt>Platines dépensés</dt><dd>{number.format(monthlyTrades.spent)}</dd></div>
              <div><dt>Solde</dt><dd>{signed.format(monthlyTrades.balance)}</dd></div>
            </dl>
            <p>{number.format(monthlyTrades.sales)} vente(s) · {number.format(monthlyTrades.purchases)} achat(s){monthlyTrades.swaps ? ' · ' + number.format(monthlyTrades.swaps) + ' troc(s)' : ''}</p>
          {:else}
            <p>{tradeHistory ? 'Aucun échange enregistré ce mois-ci.' : 'Aucun historique d’échanges chargé.'}</p>
          {/if}
          {#if latestTrades.length}
            <details>
              <summary>Derniers échanges</summary>
              <ul>
                {#each latestTrades as row}
                  <li>
                    <strong>{row.kind}{row.platinum == null ? '' : ' · ' + number.format(BigInt(row.platinum)) + ' platines'}</strong>
                    <p>{worldDate.format(row.date)}</p>
                    {#if row.items?.length}
                      <p>{row.items.slice(0, 3).map((item) => `${item.direction} · ${item.name} ×${number.format(BigInt(item.quantity))}`).join(' / ')}
                        {row.items.length > 3 ? ` · +${row.items.length - 3} lignes` : ''}</p>
                    {/if}
                  </li>
                {/each}
              </ul>
            </details>
          {/if}
        </article>
      {:else if section === 'mission'}
        {#if lastMission}
          <article>
            <h3>{lastMission.node ?? 'Lieu non renseigné'}</h3>
            <p>{worldDate.format(lastMission.date)}{BigInt(lastMission.count) > 1n ? ' · ' + number.format(BigInt(lastMission.count)) + ' missions groupées' : ''}</p>
            <p>{number.format(BigInt(lastMission.credits))} crédits · {number.format(BigInt(lastMission.endo))} Endo</p>
          </article>
        {:else}<p>{activityHistory.missions ? 'Aucune mission dans cet historique.' : 'Aucun historique de missions chargé.'}</p>{/if}
      {:else if section === 'arbitration'}
        {#each recentRuns as run (run.id)}
          <article>
            <h3>{run.node ?? run.label}</h3>
            <p>{[worldDate.format(run.date), duration(run.duration), arbitrationOutcome(run)].filter(Boolean).join(' · ')}</p>
            <p>{number.format(run.rotations)} rotations{run.vitus == null ? '' : ' · ' + number.format(run.vitus) + ' Essence Vitus'}</p>
          </article>
        {:else}<p>{activityHistory.arbitrations ? 'Aucun arbitrage dans cet historique.' : 'Aucun historique d’arbitrages chargé.'}</p>{/each}
      {/if}
    </div>
  </section>
{/snippet}

<style>
  .layout-options { margin-block-start: 1rem; }
  .layout-options summary { width: fit-content; color: var(--accent); cursor: pointer; }
  .presets { display: flex; flex-wrap: wrap; gap: .45rem; margin-block: .6rem; }
  .layout-options fieldset { display: grid; gap: .25rem; max-inline-size: 30rem; min-inline-size: 0; border: 1px solid var(--border); }
  .fissure-options { margin-block-start: .55rem; }
  .fissure-options > div { display: flex; flex-wrap: wrap; gap: .3rem .6rem; }
  .fissure-options input[type="number"] { inline-size: 4.5rem; }
  .module-option { display: grid; grid-template-columns: auto minmax(0, 1fr) repeat(2, auto); align-items: center; gap: .45rem; }
  .module-option:has(select) { grid-template-columns: auto minmax(0, 1fr) repeat(3, auto); }
  .module-option:has(select + select) { grid-template-columns: auto minmax(0, 1fr) repeat(4, auto); }
  .module-option input { accent-color: var(--accent); margin: 0; }
  .module-option label { padding-block: .35rem; }
  .module-option button { min-inline-size: 2rem; }
  .dashboard-width { container: dashboard / inline-size; max-inline-size: 1280px; margin-inline: auto; }
  .dashboard-heading { align-items: end; }
  .dashboard-grid { --dashboard-layout-mode: narrow; display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; margin-block-start: 1rem; }
  .dashboard-block { min-inline-size: 0; min-block-size: 160px; padding: .75rem; border: 1px solid var(--border); border-radius: .55rem; background: var(--panel); }
  /* Match LAYOUT_NARROW_MAX_PX in the Electron layout registry. */
  @container dashboard (inline-size > 1100px) {
    .dashboard-grid { --dashboard-layout-mode: wide; }
    .dashboard-column-group { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1rem; }
    .dashboard-column { display: grid; align-content: start; gap: 1rem; min-inline-size: 0; }
  }
  .dashboard-block header { justify-content: start; align-items: center; gap: .45rem; }
  .dashboard-block header img { object-fit: contain; filter: var(--app-icon-filter, none); opacity: .8; }
  .dashboard-block h2 { min-inline-size: 0; margin: 0; font: 650 1.05rem var(--electron-display, system-ui); }
  .widget-open { display: grid; place-items: center; min-inline-size: 1.75rem; min-block-size: 1.75rem; margin-inline-start: auto; padding: .2rem; }
  .dashboard-cards { display: grid; gap: .35rem; margin-block-start: .5rem; }
  .dashboard-cards article { padding: .3rem 0; border-block-end: 1px solid var(--border); }
  .dashboard-cards article:last-child { border-block-end: 0; }
  .widget-rows { list-style: none; margin: 0; padding: 0; }
  .widget-title p { margin: 0; color: var(--muted); font-size: .68rem; letter-spacing: .06em; text-transform: uppercase; }
  .widget-rows li { display: flex; align-items: baseline; gap: .45rem; padding-block: .3rem; border-block-end: 1px solid var(--border); }
  .widget-rows li:last-child { border-block-end: 0; }
  .widget-rows li span { flex: 1; min-inline-size: 0; color: var(--muted); overflow-wrap: anywhere; }
  .widget-rows time { flex-shrink: 0; margin-inline-start: auto; font-variant-numeric: tabular-nums; }
  .widget-rows .urgent { color: var(--warning); }
  .widget-rows .era-badge { min-inline-size: 3.3rem; text-align: center; background: var(--control); border-radius: .25rem; color: var(--accent); }
  .widget-more { justify-self: end; padding: .15rem .3rem; border: 0; background: transparent; color: var(--accent); }
  .trade-summary dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 7.5rem), 1fr)); gap: .6rem; }
  .trade-summary dd { margin: .2rem 0 0; font-size: 1.15rem; font-weight: 650; overflow-wrap: anywhere; }
  .trade-summary summary { cursor: pointer; }
  .trade-summary ul { list-style: none; padding: 0; }
  .trade-summary li { padding: .5rem 0; border-top: 1px solid var(--border); }
  h3 { margin: 0; font-size: 1rem; }
</style>
