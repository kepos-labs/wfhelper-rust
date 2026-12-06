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

  let { data, busy, error, refresh, openWorld, openFoundry, tradeHistory = null,
    activityHistory = $bindable({}), openHistory, marketObservations, openMarket, openMasteryGoals } = $props();

  const preference = 'wfhelper-dashboard-layout-v1';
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
  const fissures = $derived((data?.fissures ?? []).filter(row => row.end > now).sort((a, b) => a.end - b.end));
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

<header>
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
  {#if layoutError}<p role="status">{layoutError}</p>{/if}
</details>

<div class="dashboard-width">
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

{#snippet dashboardWidget(section)}
  <section class="dashboard-block" data-span={layout.spans[section]} aria-label={labels[section]}>
    <header>
      <h2>{labels[section]}</h2>
      {#if section === 'cycles'}
        <button type="button" onclick={() => openWorld('Cycles')}>Voir les cycles</button>
      {:else if section === 'fissures'}
        <button type="button" onclick={() => openWorld('Fissures')}>Voir les fissures</button>
      {:else if section === 'baro'}
        <button type="button" onclick={() => openWorld('Baro')}>Voir les offres de Baro</button>
      {:else if section === 'foundry'}
        <button type="button" onclick={() => openFoundry('En cours')}>Voir les fabrications</button>
      {:else if section === 'goals'}
        <button type="button" onclick={() => openFoundry('Objectifs')}>Voir les objectifs</button>
      {:else if section === 'masteryGoals' && openMasteryGoals}
        <button type="button" onclick={openMasteryGoals}>Voir les objectifs de Maîtrise</button>
      {:else if section === 'inventoryValue' && openHistory}
        <button type="button" onclick={() => openHistory('Inventaire')}>Voir l’inventaire</button>
      {:else if section === 'marketAlerts' && openMarket}
        <button type="button" onclick={() => openMarket(null)}>Voir le Marché</button>
      {:else if openHistory && destinations[section]}
        <button type="button" onclick={() => openHistory(destinations[section][0])}>{destinations[section][1]}</button>
      {/if}
    </header>
    {#if section === 'arbitration' && arbitrationWarning}
      <p class="notice" role="status">{activityHistory.arbitrations ? 'Dernier historique valide conservé · ' : ''}{arbitrationWarning}</p>
    {/if}
    <div class="cards dashboard-cards">
      {#if section === 'cycles'}
        {#each data?.cycles ?? [] as cycle (cycle.name)}
          <article><h3>{cycle.name}</h3><p>{cycle.end > now ? cycle.phase + ' · ' : ''}{remaining(cycle.end, now)}</p></article>
        {:else}
          <p>{data ? 'Aucun cycle renseigné.' : 'Relevé des cycles indisponible.'}</p>
        {/each}
      {:else if section === 'fissures'}
        {#each fissures.slice(0, 6) as row}
          <article><h3>{row.node}</h3><p>{row.tier} · {row.mission} · {row.mode}</p><p>{remaining(row.end, now)}</p></article>
        {:else}
          <p>{data ? 'Aucune fissure active dans ce relevé.' : 'Relevé des fissures indisponible.'}</p>
        {/each}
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
  .layout-options fieldset { display: grid; gap: .25rem; max-inline-size: 30rem; border: 1px solid var(--border); }
  .module-option { display: grid; grid-template-columns: auto minmax(0, 1fr) repeat(2, auto); align-items: center; gap: .45rem; }
  .module-option:has(select) { grid-template-columns: auto minmax(0, 1fr) repeat(3, auto); }
  .module-option:has(select + select) { grid-template-columns: auto minmax(0, 1fr) repeat(4, auto); }
  .module-option input { accent-color: var(--accent); margin: 0; }
  .module-option label { padding-block: .35rem; }
  .module-option button { min-inline-size: 2rem; }
  .dashboard-width { container: dashboard / inline-size; }
  .dashboard-grid { --dashboard-layout-mode: narrow; display: grid; grid-template-columns: minmax(0, 1fr); gap: 1.4rem 1rem; margin-block-start: 1.4rem; }
  .dashboard-block { min-inline-size: 0; }
  @container dashboard (inline-size >= 49rem) {
    .dashboard-grid { --dashboard-layout-mode: wide; }
    .dashboard-column-group { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 1rem; }
    .dashboard-column { display: grid; align-content: start; gap: 1.4rem; min-inline-size: 0; }
  }
  .dashboard-block header { align-items: center; }
  .dashboard-cards { grid-template-columns: repeat(auto-fit, minmax(min(100%, 14rem), 1fr)); margin-block-start: .6rem; }
  .trade-summary dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 7.5rem), 1fr)); gap: .6rem; }
  .trade-summary dd { margin: .2rem 0 0; font-size: 1.15rem; font-weight: 650; overflow-wrap: anywhere; }
  .trade-summary summary { cursor: pointer; }
  .trade-summary ul { list-style: none; padding: 0; }
  .trade-summary li { padding: .5rem 0; border-top: 1px solid var(--border); }
  h3 { margin: 0; font-size: 1rem; }
</style>
