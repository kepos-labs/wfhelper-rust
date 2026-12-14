<script>
  import FissureTier from './FissureTier.svelte';
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Arbitrations from './Arbitrations.svelte';
  import Baro from './Baro.svelte';
  import WorldTracker from './WorldTracker.svelte';
  import NightwaveShop from './NightwaveShop.svelte';
  import WorldBounties from './WorldBounties.svelte';
  import WorldVendors from './WorldVendors.svelte';
  import WorldCircuit from './WorldCircuit.svelte';
  import PrimeResurgence from './PrimeResurgence.svelte';
  import WorldWorkspaces from './WorldWorkspaces.svelte';
  import WorldInvasions from './WorldInvasions.svelte';
  import WorldAlerts from './WorldAlerts.svelte';
  import WorldItemDialog from './WorldItemDialog.svelte';
  import RelicImage from './RelicImage.svelte';
  import { worldDate as date, remaining, secondsRemaining } from './worldDisplay.js';
  import { filterFissures, FISSURE_MODES, FISSURE_MODE_KEY, normalizeFissureMode, readFissureMode } from './worldFissures.js';
  import { cycleDisplay } from './worldCycles.js';
  import { CYCLE_NAMES } from './worldAlerts.js';
  import { periodEnd } from './worldTracker.js';
  import {
    MAX_WORLD_PRESET_NAME, normalizeWorldLayouts, normalizeWorldPresets, planWorldOverview,
    saveWorldPreset, updateWorldLayout, WORLD_LAYOUT_PRESETS, WORLD_MODULES,
  } from './worldLayout.js';
  import { WORLD_DETACHED_PANELS } from './worldDetached.js';
  import earthIcon from '../../assets/world-icons/earth.webp?no-inline';
  import vallisIcon from '../../assets/world-icons/vallis.webp?no-inline';
  import cambionIcon from '../../assets/world-icons/cambion.webp?no-inline';
  import zarimanIcon from '../../assets/world-icons/zariman.webp?no-inline';
  import lithIcon from '../../assets/world-icons/relic-lith.png?no-inline';
  import mesoIcon from '../../assets/world-icons/relic-meso.png?no-inline';
  import neoIcon from '../../assets/world-icons/relic-neo.png?no-inline';
  import axiIcon from '../../assets/world-icons/relic-axi.png?no-inline';
  import requiemIcon from '../../assets/world-icons/relic-requiem.png?no-inline';

  let { data, busy, error, refresh, tab = $bindable('Vue d’ensemble'), detached = null, onEquipment, onSources, lookupLoadedRelic, detailRevision } = $props();
  const layoutKey = 'wfhelper-rust:world-overview-layout';
  const presetsKey = 'wfhelper-rust:world-overview-presets';
  const disclosuresKey = 'wfhelper-rust:world-overview-disclosures';
  const views = ['Vue d’ensemble', 'Arbitrages', 'Quotidien / Hebdo', 'Baro'];
  const secondaryViews = ['Cycles', 'Circuit', 'Fissures', 'Vendeurs', 'Résurgence Prime',
    'Activités', 'Invasions', 'Mises à prix', 'Réinitialisations', 'Ondes nocturnes'];
  let secondaryOpen = $state(false);
  let openPanels = $state.raw(readOpenPanels());
  let selectedItem = $state.raw(null);
  const showItem = (item) => { selectedItem = item; };
  let layouts = $state.raw(readLayout());
  let breakpoint = $state('narrow');
  let overviewGrid = $state(null);
  const layout = $derived(layouts[breakpoint]);
  let customPresets = $state.raw(readPresets());
  let selectedPreset = $state('');
  let presetName = $state('');
  let overwritePreset = $state(false);
  let previousLayout = $state.raw(null);
  let layoutStatus = $state('');
  let windowStatus = $state('');
  let windowBusy = $state(false);
  const currentPanel = $derived(Object.keys(WORLD_DETACHED_PANELS).find(id => WORLD_DETACHED_PANELS[id].tab === tab));
  const fullWorld = $derived(!detached || detached.full);
  const overview = $derived(tab === 'Vue d’ensemble');
  const modules = $derived(layout.order.filter(id => !layout.hidden.includes(id)));
  const count = new Intl.NumberFormat('fr-FR');
  const cycleIcons = {
    earth: earthIcon,
    cetus: earthIcon,
    vallis: vallisIcon,
    cambion: cambionIcon,
    zariman: zarimanIcon,
    duviri: zarimanIcon,
  };
  const fissureIcons = {
    lith: lithIcon,
    meso: mesoIcon,
    neo: neoIcon,
    axi: axiIcon,
    requiem: requiemIcon,
    omnia: requiemIcon,
  };
  let now = $state(Date.now());
  let mode = $state(readFissureMode());
  let era = $state('');

  const intervals = $derived(filterFissures(data?.fissures ?? [], mode, era, now));
  const eras = $derived([...new Set((data?.fissures ?? []).map((row) => row.tier))]);
  const activities = $derived(data?.activities);
  const baroVisit = $derived(data?.baro?.end > now ? data.baro : null);
  const baroActive = $derived(baroVisit != null && baroVisit.start <= now);
  const baroAvailable = $derived(baroVisit && (!baroActive || baroVisit.inventory?.length));
  const overviewModules = $derived(modules.filter(id => {
    if (id === 'baro') return baroAvailable;
    if (id === 'bounties') return activities?.bounties?.length;
    if (id === 'invasions') return activities?.invasions?.length;
    if (id === 'darvo') return activities?.vendors?.darvo?.some(deal => deal.end > now);
    if (id === 'teshin') return activities?.vendors?.teshin != null;
    return true;
  }));
  const overviewRows = $derived(planWorldOverview(layout, overviewModules, breakpoint === 'wide'));
  const sortie = $derived(activities?.resets?.find(reset => reset.id === 'sortie' && reset.end > now));
  const steelReset = $derived(activities?.vendors?.teshin?.end ?? activities?.steel?.end);
  function setFissureMode(value) {
    mode = normalizeFissureMode(value);
    try { localStorage.setItem(FISSURE_MODE_KEY, mode); } catch {}
  }

  function syncFissureMode(event) {
    if (event.storageArea === localStorage && (event.key === FISSURE_MODE_KEY || event.key === null)) mode = readFissureMode();
  }
  const trackerVisible = $derived(tab === 'Quotidien / Hebdo' || (overview && modules.includes('week')));
  let evidence = $state.raw(null);
  let evidenceWarning = $state('');
  let nightwaveProgress = $state.raw(null);
  let nightwaveWarning = $state('');
  let rotations = $state.raw(null);
  $effect(() => {
    if (tab !== 'Vendeurs' && tab !== 'Quotidien / Hebdo' && !(overview && modules.includes('vendors'))) return;
    let active = true;
    let pending = false;
    async function refreshRotations() {
      if (pending) return;
      pending = true;
      try {
        const result = await invoke('adversary_vendor_snapshot');
        if (active) rotations = result;
      } catch {
        if (active) rotations = null;
      } finally {
        pending = false;
      }
    }
    refreshRotations();
    const timer = setInterval(refreshRotations, 30_000);
    return () => { active = false; clearInterval(timer); };
  });
  $effect(() => {
    const season = activities?.nightwaveSeason;
    const acts = (activities?.nightwave ?? []).filter(act => typeof act.id === 'string'
      && Number.isSafeInteger(act.start) && Number.isSafeInteger(act.end));
    const visible = tab === 'Quotidien / Hebdo' ? season : null;
    nightwaveProgress = null;
    nightwaveWarning = '';
    if (!visible?.number) return;
    let active = true;
    let pending = false;
    async function refreshNightwaveProgress() {
      if (pending) return;
      pending = true;
      try {
        const result = await invoke('nightwave_tracker', { visible: { ...visible, acts } });
        if (active) {
          nightwaveProgress = result;
          nightwaveWarning = '';
        }
      } catch {
        if (active) nightwaveWarning = 'Progression des Ondes nocturnes momentanément indisponible.';
      } finally {
        pending = false;
      }
    }
    refreshNightwaveProgress();
    const timer = setInterval(refreshNightwaveProgress, 30_000);
    return () => { active = false; clearInterval(timer); };
  });
  $effect(() => {
    const resets = activities?.resets ?? [];
    if (!trackerVisible) return;
    let active = true;
    let pending = false;
    evidence = null;
    evidenceWarning = '';
    async function refreshEvidence() {
      if (pending) return;
      pending = true;
      try {
        const result = await invoke('world_tracker_evidence', { resets });
        if (active) {
          evidence = result.rows;
          evidenceWarning = result.warning ?? '';
        }
      } catch {
        if (active) {
          evidence = null;
          evidenceWarning = 'Progression automatique momentanément indisponible.';
        }
      } finally {
        pending = false;
      }
    }
    refreshEvidence();
    const timer = setInterval(refreshEvidence, 30_000);
    return () => { active = false; clearInterval(timer); };
  });
  let trackerTab = $state(null);
  let editor = $state(null);
  let layoutEditorOpen = $state(false);
  function readLayout(fallback = normalizeWorldLayouts(null)) {
    try {
      const saved = localStorage.getItem(layoutKey);
      return saved == null ? fallback : normalizeWorldLayouts(JSON.parse(saved));
    } catch { return fallback; }
  }

  function readOpenPanels() {
    try {
      const saved = JSON.parse(localStorage.getItem(disclosuresKey) ?? '{}');
      return Object.fromEntries(Object.keys(WORLD_MODULES)
        .filter(id => typeof saved?.[id] === 'boolean').map(id => [id, saved[id]]));
    } catch { return {}; }
  }

  function setPanelOpen(id, open) {
    if ((openPanels[id] ?? false) === open) return;
    openPanels = { ...readOpenPanels(), ...openPanels, [id]: open };
    try { localStorage.setItem(disclosuresKey, JSON.stringify(openPanels)); } catch {}
  }

  function readPresets() {
    try { return normalizeWorldPresets(JSON.parse(localStorage.getItem(presetsKey) ?? 'null')); }
    catch { return []; }
  }

  function writePresets(next, message) {
    customPresets = next;
    try {
      localStorage.setItem(presetsKey, JSON.stringify(next));
      layoutStatus = message;
    } catch { layoutStatus = 'Préréglages conservés pour cette session.'; }
  }

  function saveCustomPreset() {
    const name = presetName.trim();
    if (!name) return;
    const next = saveWorldPreset(customPresets, name, layouts, overwritePreset);
    if (!next) {
      if (customPresets.some(preset => preset.name.normalize('NFC').toLowerCase() === name.normalize('NFC').toLowerCase())) {
        overwritePreset = true;
        layoutStatus = 'Ce nom existe déjà. Confirme son remplacement.';
      } else {
        layoutStatus = 'Impossible d’ajouter ce nom. La limite est de 24 préréglages.';
      }
      return;
    }
    writePresets(next, 'Préréglage « ' + name + ' » enregistré.');
    selectedPreset = name;
    presetName = '';
    overwritePreset = false;
  }

  function applyCustomPreset() {
    const preset = customPresets.find(item => item.name === selectedPreset);
    if (preset) setLayouts(preset.layout, 'Préréglage « ' + preset.name + ' » appliqué.');
  }

  function deleteCustomPreset() {
    writePresets(customPresets.filter(preset => preset.name !== selectedPreset),
      'Préréglage « ' + selectedPreset + ' » supprimé.');
    selectedPreset = '';
  }

  function setLayouts(next, message, remember = true) {
    if (next === layouts) return;
    if (remember) previousLayout = layouts;
    layouts = next;
    try {
      localStorage.setItem(layoutKey, JSON.stringify(next));
      layoutStatus = message;
    } catch { layoutStatus = 'Disposition conservée pour cette session.'; }
  }

  async function editLayout(id, action) {
    const stored = readLayout(layouts);
    const current = stored[breakpoint];
    const next = updateWorldLayout(current, id, action);
    if (next === current) return;
    const moved = action === 'up' || action === 'down';
    // Merge the other width from persisted storage in case another open
    // World window has just edited it and its storage event is in flight.
    setLayouts({ ...stored, [breakpoint]: next }, moved
      ? WORLD_MODULES[id] + ' · position ' + (next.order.indexOf(id) + 1)
      : 'Disposition enregistrée.');
    if (moved) {
      await tick();
      const row = editor?.querySelector('[data-module="' + id + '"]');
      (row?.querySelector('[data-move="' + action + '"]:enabled') ?? row?.querySelector('[data-move]:enabled'))?.focus();
    }
  }

  function undoLayout() {
    const prior = previousLayout;
    if (!prior) return;
    setLayouts(prior, 'Dernière modification annulée.', false);
    previousLayout = null;
  }
  function chooseMainView(label) {
    secondaryOpen = false;
    tab = label;
  }
  async function openTracker(taskId = null) {
    chooseMainView('Quotidien / Hebdo');
    await tick();
    const task = taskId ? document.getElementById('tracker-task-' + taskId) : null;
    const group = task?.closest('details.tracker-section');
    if (group) group.open = true;
    (task ?? trackerTab)?.focus();
  }
  async function openWindow(id) {
    if (windowBusy) return;
    windowBusy = true;
    windowStatus = '';
    try { await invoke('open_world_window', { panel: id }); }
    catch (reason) { windowStatus = String(reason); }
    finally { windowBusy = false; }
  }
  onMount(() => {
    const timer = setInterval(() => { now = Date.now(); }, 1000);
    return () => clearInterval(timer);
  });

  $effect(() => {
    const grid = overviewGrid;
    if (!grid) return;
    const sync = () => {
      breakpoint = getComputedStyle(grid).getPropertyValue('--world-layout-mode').trim() === 'wide' ? 'wide' : 'narrow';
    };
    sync();
    const observer = new ResizeObserver(sync);
    observer.observe(grid);
    return () => observer.disconnect();
  });
</script>

<svelte:window onstorage={(event) => {
  syncFissureMode(event);
  if (event.storageArea === localStorage && (event.key === layoutKey || event.key === null)) {
    layouts = readLayout();
    previousLayout = null;
  }
  if (event.storageArea === localStorage && (event.key === presetsKey || event.key === null)) customPresets = readPresets();
  if (event.storageArea === localStorage && (event.key === disclosuresKey || event.key === null)) openPanels = readOpenPanels();
}} />
<header class="world-header">
  <div><h1>{detached?.name ?? 'Monde'}</h1><p>{data?.source ? (data.partial ? 'Digital Extremes' : 'WFCD') + ' · PC · ' + date.format(data.source) : 'État du monde · PC'}</p></div>
  <div class="world-actions">
    {#if detached?.id !== 'arbitrations'}<button type="button" onclick={refresh} disabled={busy}>Actualiser</button>{/if}
    {#if !detached}
      <button type="button" disabled={windowBusy} onclick={() => openWindow('overview')}>Ouvrir Monde en fenêtre</button>
      {#if currentPanel && currentPanel !== 'overview'}<button type="button" disabled={windowBusy} onclick={() => openWindow(currentPanel)}>Ouvrir en fenêtre</button>{/if}
    {/if}
    {#if fullWorld}
      <button class="world-secondary-toggle" type="button" aria-expanded={secondaryOpen}
        aria-controls="world-secondary-views" onclick={() => { secondaryOpen = !secondaryOpen; }}>Autres vues</button>
    {/if}
    {#if overview}
      <button type="button" aria-expanded={layoutEditorOpen} aria-controls="world-layout-options"
        onclick={() => { layoutEditorOpen = !layoutEditorOpen; }}>Modifier la disposition</button>
    {/if}
  </div>
</header>
{#if data?.warning}<p class="notice" role="status">{data.warning}</p>{/if}
{#if windowStatus}<p role="status">{windowStatus}</p>{/if}
{#if fullWorld}
  <div class="world-navigation">
    <div class="world-tabs" role="group" aria-label="Vues du monde">
      {#each views as label (label)}
        {#if label === 'Quotidien / Hebdo'}
          <button type="button" bind:this={trackerTab} aria-pressed={tab === label} onclick={() => chooseMainView(label)}>{label}</button>
        {:else}
          <button type="button" aria-pressed={tab === label} onclick={() => chooseMainView(label)}>{label}</button>
        {/if}
      {/each}
    </div>
    <div class="world-shortcuts">
      {#if overview && baroVisit}
        <span class="baro-shortcut">
          {baroActive ? 'Départ de Baro' : 'Arrivée de Baro'} dans {remaining(baroActive ? baroVisit.end : baroVisit.start, now)}
          {#if baroVisit.location} · {baroVisit.location}{/if}
        </span>
      {/if}
      {#if !secondaryOpen && secondaryViews.includes(tab)}<span class="world-current-view">{tab}</span>{/if}
    </div>
  </div>
  <div class="world-secondary" id="world-secondary-views" role="group" aria-label="Autres vues du monde" hidden={!secondaryOpen}>
    {#each secondaryViews as label (label)}
      <button type="button" aria-pressed={tab === label} onclick={() => { tab = label; }}>{label}</button>
    {/each}
  </div>
{/if}
{#if tab === 'Arbitrages'}
  <Arbitrations {now} />
{:else}
{#if error}<p class="notice" role="status">{data ? 'Dernier relevé conservé · ' : ''}{error}</p>{/if}
{#if busy && !data}<p class="world-empty" role="status">Chargement du monde…</p>
{:else if !data && !error}<p class="world-empty">Aucun relevé du monde disponible.</p>{/if}
{#if overview}
  <div class="layout-options" id="world-layout-options" bind:this={editor} hidden={!layoutEditorOpen}>
    {#if layoutEditorOpen && !detached}<WorldWorkspaces />{/if}
    <div class="layout-controls">
      <button type="button" disabled={!previousLayout} onclick={undoLayout}>Annuler le dernier changement</button>
      <button type="button" onclick={() => setLayouts(normalizeWorldLayouts(null), 'Disposition réinitialisée.')}>Rétablir la disposition</button>
    </div>
    <details class="layout-presets">
      <summary>Préréglages</summary>
      <div class="layout-controls" role="group" aria-label="Préréglages fournis">
        {#each WORLD_LAYOUT_PRESETS as preset (preset.id)}
          <button type="button" onclick={() => setLayouts(normalizeWorldLayouts(preset.layout), 'Préréglage « ' + preset.name + ' » appliqué.')}>{preset.name}</button>
        {/each}
      </div>
      <form class="layout-controls" onsubmit={(event) => { event.preventDefault(); saveCustomPreset(); }}>
        <label for="world-preset-name">Nom du préréglage</label>
        <input id="world-preset-name" type="text" maxlength={MAX_WORLD_PRESET_NAME} bind:value={presetName} oninput={() => { overwritePreset = false; }}>
        <button type="submit" disabled={!presetName.trim()}>{overwritePreset ? 'Confirmer le remplacement' : 'Enregistrer la disposition'}</button>
      </form>
      {#if customPresets.length}
        <div class="layout-controls">
          <label for="world-user-preset">Mes préréglages</label>
          <select id="world-user-preset" bind:value={selectedPreset}>
            <option value="">Choisir</option>
            {#each customPresets as preset (preset.name)}<option value={preset.name}>{preset.name}</option>{/each}
          </select>
          <button type="button" disabled={!selectedPreset} onclick={applyCustomPreset}>Appliquer</button>
          <button type="button" disabled={!selectedPreset} onclick={deleteCustomPreset}>Supprimer</button>
        </div>
      {/if}
    </details>
    <fieldset>
      <legend>Blocs de la vue d’ensemble · {breakpoint === 'wide' ? 'Large' : 'Compacte'}</legend>
      {#each layout.order as id, index (id)}
        <div class="layout-row" data-module={id}>
          <label><input type="checkbox" checked={!layout.hidden.includes(id)}
            disabled={modules.length === 1 && modules[0] === id}
            onchange={() => editLayout(id, 'hide')}>{WORLD_MODULES[id]}</label>
          <button type="button" data-move="up" aria-label={'Monter ' + WORLD_MODULES[id]} disabled={index === 0} onclick={() => editLayout(id, 'up')}>↑</button>
          <button type="button" data-move="down" aria-label={'Descendre ' + WORLD_MODULES[id]} disabled={index === layout.order.length - 1} onclick={() => editLayout(id, 'down')}>↓</button>
          {#if breakpoint === 'wide'}<label for={'world-placement-' + id}>Position
            <select id={'world-placement-' + id} aria-label={'Position · ' + WORLD_MODULES[id]}
              value={layout.wide.includes(id) ? 'width' : layout.columns[id] === 1 ? 'left' : layout.columns[id] === 2 ? 'right' : 'auto'}
              onchange={(event) => editLayout(id, event.currentTarget.value)}>
              <option value="auto">Automatique</option>
              <option value="left">Colonne gauche</option>
              <option value="right">Colonne droite</option>
              <option value="width">Pleine largeur</option>
            </select>
          </label>{/if}
        </div>
      {/each}
    </fieldset>
    <p role="status">{layoutStatus}</p>
  </div>
  {#if data}
    <div class="world-grid-width">
      <div class="world-overview" bind:this={overviewGrid}>
        {#each overviewRows as row (row.id)}
          {#if row.columns}
            {#each row.columns as column, index (index)}
              <div class="world-column" data-column={index + 1}>
                {#each column as id (id)}{@render overviewPanel(id)}{/each}
              </div>
            {/each}
          {:else}
            <div class="world-column wide">{@render overviewPanel(row.id)}</div>
          {/if}
        {/each}
      </div>
    </div>
  {/if}
{:else if tab === 'Cycles'}
  {@render cycleBlock()}
{:else if tab === 'Baro'}
  <Baro visit={data?.baro} {now} onItem={showItem} {onSources} />
{:else if tab === 'Quotidien / Hebdo'}
  <WorldTracker {activities} baroVisit={data?.baro} circuitSteel={data?.circuit} source={data?.source} {now} {evidence}
    {evidenceWarning} {nightwaveProgress} {nightwaveWarning} {rotations} {onEquipment} onItem={showItem} />
{:else if tab === 'Ondes nocturnes'}
  <NightwaveShop season={activities?.nightwaveSeason} {now} onItem={showItem} {onSources} />
{:else if tab === 'Vendeurs'}
  <WorldVendors vendors={activities?.vendors} {rotations} {now} onItem={showItem} {onEquipment} {onSources} />
{:else if tab === 'Résurgence Prime'}
  <PrimeResurgence rotation={activities?.vendors?.varzia} {now} onItem={showItem} {onEquipment} {onSources} />
{:else if tab === 'Circuit'}
  <WorldCircuit calendar={activities?.circuitCalendar} source={data?.source} {now} onItem={showItem} {onEquipment} {onSources} />
{:else if tab === 'Fissures'}
  {@render fissureBlock()}
  {#if !detached}<WorldAlerts controls standalone inline />{/if}
{:else if tab === 'Activités'}
  {@render activityBlock()}
{:else if tab === 'Invasions'}
  <WorldInvasions invasions={activities?.invasions} />
{:else if tab === 'Mises à prix'}
  <WorldBounties bounties={activities?.bounties} {now} onItem={showItem} {onSources} />
{:else if tab === 'Réinitialisations'}
  {@render resetBlock()}
{/if}
{/if}

{#if selectedItem}
  <WorldItemDialog item={selectedItem} {onEquipment} {onSources} {lookupLoadedRelic} {detailRevision} onClose={() => { selectedItem = null; }} />
{/if}

{#snippet overviewPanel(id)}
  <section class="world-panel" data-world-panel={id} aria-label={WORLD_MODULES[id]}>
    {#if id === 'week'}
      {@render weekBlock()}
    {:else if id === 'baro' && !baroActive}
      <div class="world-baro-summary">
        <strong>Baro Ki’Teer</strong>
        <span class="baro-inactive">Absent</span>
        <span>{remaining(baroVisit.start, now)}{baroVisit.location ? ' · ' + baroVisit.location : ''}</span>
      </div>
    {:else if id === 'fissure-alerts'}
      <WorldAlerts controls standalone inline scope="fissures" />
    {:else if id === 'fissures'}
      <div class="fissure-panel-heading">
        <button type="button" class="world-disclosure-button" aria-expanded={openPanels.fissures ?? false}
          aria-controls="world-overview-fissures" onclick={() => setPanelOpen('fissures', !openPanels.fissures)}>
          <span aria-hidden="true">{openPanels.fissures ? '▾' : '▸'}</span>
          {WORLD_MODULES.fissures}
        </button>
        {@render fissureModes(true)}
      </div>
      <div id="world-overview-fissures" class="world-panel-content" hidden={!openPanels.fissures}>
        {#if openPanels.fissures}
          {#if !detached && layoutEditorOpen}<div class="world-actions panel-heading">
            <button type="button" disabled={windowBusy} aria-label="Ouvrir en fenêtre · Fissures"
              onclick={() => openWindow('fissures')}>Ouvrir en fenêtre</button>
          </div>{/if}
          {@render fissureBlock(true)}
        {/if}
      </div>
    {:else}
      <details class="world-disclosure" open={openPanels[id] ?? false}
        ontoggle={(event) => setPanelOpen(id, event.currentTarget.open)}>
        <summary>{WORLD_MODULES[id]}</summary>
        {#if openPanels[id]}
        <div class="world-panel-content">
          {#if !detached && layoutEditorOpen && Object.hasOwn(WORLD_DETACHED_PANELS, id)}
            <div class="world-actions panel-heading">
              <button type="button" disabled={windowBusy} aria-label={'Ouvrir en fenêtre · ' + WORLD_DETACHED_PANELS[id].name}
                onclick={() => openWindow(id)}>Ouvrir en fenêtre</button>
            </div>
          {/if}
          {#if id === 'cycles'}{@render cycleBlock()}
          {:else if id === 'resets'}{@render resetBlock()}
          {:else if id === 'darvo' || id === 'teshin'}<WorldVendors panel={id} vendors={activities?.vendors} {now} onItem={showItem} {onEquipment} {onSources} />
          {:else if id === 'vendors'}<WorldVendors panel="rotations" {rotations} {now} {onEquipment} onItem={showItem} />
          {:else if id === 'resurgence'}<PrimeResurgence compact rotation={activities?.vendors?.varzia} {now} onItem={showItem} {onEquipment} {onSources} />
          {:else if id === 'circuit'}<WorldCircuit compact calendar={activities?.circuitCalendar} source={data?.source} {now} onItem={showItem} {onEquipment} {onSources} />
          {:else if id === 'invasions'}<WorldInvasions invasions={activities?.invasions} />
          {:else if id === 'nightwave'}<NightwaveShop season={activities?.nightwaveSeason} {now} onItem={showItem} {onSources} />
          {:else if id === 'baro'}{@render baroOffers()}
          {:else if id === 'bounties'}<WorldBounties compact bounties={activities?.bounties} {now} onItem={showItem} {onSources} />
          {/if}
        </div>
        {/if}
      </details>
    {/if}
  </section>
{/snippet}

{#snippet baroOffers()}
  {#if baroActive}
    <p class="baro-active">{baroVisit.location ?? 'Lieu inconnu'} <span>Départ dans {remaining(baroVisit.end, now)}</span></p>
    <ul class="baro-offers">
      {#each baroVisit.inventory as offer (offer.id)}
        <li>
          <button type="button" onclick={() => showItem(offer)}>
            <RelicImage image={offer.image} fallback={offer.fallbackImage} size={64} />
            <strong>{offer.name}</strong>
            <span>{offer.ducats == null ? '—' : count.format(offer.ducats)} Ducats</span>
            <span>{offer.credits == null ? '—' : count.format(offer.credits)} Crédits</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet weekBlock()}
  <WorldTracker {activities} circuitSteel={data?.circuit} {now} {evidence} {evidenceWarning} {openTracker} />
{/snippet}

{#snippet cycleBlock()}
  <div class="cycle-width">
    {#if data?.cycles?.length}
      <WorldAlerts controls standalone inline scope="cycles" cycleRows={cycleRows} />
    {:else if data}<p class="world-empty">Aucun cycle renseigné dans le relevé.</p>{/if}
  </div>
{/snippet}

{#snippet cycleRows(selected, toggleAlert)}
    <ul class="cycle-list">
      {#each data.cycles as cycle (cycle.name)}
        {@const display = cycleDisplay(cycle, now)}
        {@const icon = cycleIcons[cycle.kind]}
        {@const alertKey = CYCLE_NAMES[cycle.kind]}
        {@const alertOn = selected.includes(alertKey)}
        <li class="cycle-row">
          <div class="cycle-name">
            {#if icon}<img src={icon} width="33" height="33" alt="">{/if}
            <strong>{cycle.name}</strong>
            {#if display}<span class="cycle-phase" data-phase={cycle.phase?.toLowerCase()}>{display.phase ?? 'Phase inconnue'}</span>{/if}
          </div>
          <div class="cycle-status">
            {#if display}
              <p class="cycle-timing" class:cycle-urgent={display.urgent}>
                <span>{display.next ? display.next + ' dans' : 'Fin de la phase dans'}</span>
                <time role="timer">{display.time}</time>
              </p>
            {:else}
              <p>Cycle expiré · actualise le relevé.</p>
            {/if}
            {#if alertKey}
              <button type="button" class="cycle-bell" aria-label={'Rappels · ' + alertKey}
                title={'Rappels · ' + alertKey} aria-pressed={alertOn} onclick={() => toggleAlert(alertKey)}>
                {#if alertOn}
                  <svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor" aria-hidden="true">
                    <path d="M8 1a5 5 0 0 0-5 5v2.586l-.707.707A1 1 0 0 0 3 11h10a1 1 0 0 0 .707-1.707L13 8.586V6a5 5 0 0 0-5-5zM6.5 14a1.5 1.5 0 0 0 3 0H6.5z" />
                  </svg>
                {:else}
                  <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.3" aria-hidden="true">
                    <path d="M8 1.5a4.5 4.5 0 0 0-4.5 4.5v2.586l-.707.707A1 1 0 0 0 3.5 11h9a1 1 0 0 0 .707-1.707L12.5 8.586V6a4.5 4.5 0 0 0-4.5-4.5zM6.5 13.5a1.5 1.5 0 0 0 3 0" />
                  </svg>
                {/if}
              </button>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
{/snippet}

{#snippet fissureBlock(compact = false)}
  {#if data}
    {@const shown = compact ? filterFissures(data.fissures ?? [], mode, '', now) : intervals}
    {#if !compact}
    <div class="fissure-filters">
      {@render fissureModes(false)}
      <div class="fissure-era">
        <label for="world-fissure-era">Ère</label>
        <select id="world-fissure-era" bind:value={era}>
          <option value="">Toutes</option>{#each eras as label}<option value={label}>{label}</option>{/each}
        </select>
      </div>
    </div>
    {/if}
    {#if shown.length}
      <ul class="fissure-list">
        {#each shown as fissure}
          {@const icon = fissureIcons[fissure.tier?.toLowerCase()]}
          <li>
            <FissureTier tier={fissure.tier} {icon} />
            <span class="fissure-location">
              <strong>{fissure.mission || 'Mission'}</strong>
              {#if mode !== 'steel' && (fissure.mode === 'Route de l’Acier' || fissure.mode === 'Tempête · Route de l’Acier')}<span class="fissure-steel" title="Route de l’Acier">SP</span>{/if}
              <span class="fissure-node">{fissure.node || 'Inconnu'}</span>
            </span>
            <time role="timer">{secondsRemaining(fissure.end, now)}</time>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="world-empty">{compact ? 'Aucune fissure active pour ce mode.' : 'Aucune fissure active pour ce mode et cette ère.'}</p>
    {/if}
  {/if}
{/snippet}

{#snippet fissureModes(compact)}
  <fieldset class="fissure-modes" class:compact>
    <legend class:sr-only={compact}>Mode des fissures</legend>
    {#each Object.entries(FISSURE_MODES) as [value, label] (value)}
      <label title={compact ? label : undefined}>
        <input type="radio" name="world-fissure-mode" {value} checked={mode === value}
          onchange={() => setFissureMode(value)}>
        <span>{compact && value === 'all' ? 'Toutes' : label}</span>
      </label>
    {/each}
  </fieldset>
{/snippet}

{#snippet activityBlock()}
    {#if activities}
      {#if activities.events.length || activities.alerts.length || activities.nightwave.length}
        {#each [['Événements et alertes', [...activities.events, ...activities.alerts]], ['Ondes nocturnes', activities.nightwave]] as [heading, rows]}
          {#if rows.length}
            <section class="world-section" aria-label={heading}>
              <h2>{heading}</h2>
              <div class="cards">
                {#each rows as row}
                  {#if row.end == null || row.end > now}
                    <article>
                      <h3>{row.name}</h3>
                      {#if row.location}<p>{row.location}</p>{/if}
                      {#if row.detail}<p>{row.detail}</p>{/if}
                      {#if row.end != null}<p>{remaining(row.end, now)}</p>{/if}
                      {#if row.points != null}<p>{count.format(row.points)} points · {row.elite ? 'Élite' : row.daily ? 'Quotidien' : 'Hebdomadaire'}</p>{/if}
                      {#if row.rewards?.length}<p>{row.rewards.join(' · ')}</p>{/if}
                    </article>
                  {/if}
                {/each}
              </div>
            </section>
          {/if}
        {/each}
      {:else}<p>Aucune activité renseignée dans le relevé.</p>{/if}
    {/if}
{/snippet}

{#snippet resetBlock()}
  <dl class="reset-list">
    {#each [
      ['Sortie quotidienne', sortie?.end],
      ['Réinitialisation quotidienne', periodEnd('daily', now)],
      ['Réinitialisations hebdomadaires', periodEnd('weekly', now)],
      ['Offre de la Route de l’Acier', steelReset],
    ] as [label, end] (label)}
      <div><dt>{label}</dt><dd>{end > now ? secondsRemaining(end, now) : 'Indisponible'}</dd></div>
    {/each}
  </dl>
{/snippet}

<style>
  .world-header { flex-wrap: wrap; align-items: center; }
  .world-header h1 { margin-block-end: .1rem; }
  .world-header p { margin: 0; font-size: max(12px, .88rem); }
  .world-navigation { display: flex; flex-wrap: wrap; align-items: flex-end; justify-content: space-between; gap: 0 .8rem; border-block-end: 1px solid var(--border); margin-block: .55rem 1rem; }
  .world-tabs, .world-shortcuts, .world-secondary:not([hidden]) { display: flex; flex-wrap: wrap; align-items: center; gap: .25rem .65rem; }
  .world-tabs button { border: 0; border-radius: 0; border-block-end: 3px solid transparent; background: transparent; padding: .53rem 1rem; color: var(--muted); font: 500 1rem/1.5 var(--electron-display); }
  .world-tabs button[aria-pressed=true] { border-block-end-color: currentColor; color: inherit; }
  @media (max-width: 700px) {
    .world-tabs { gap: .05rem .38rem; }
    .world-tabs button { padding: .45rem .28rem; font-size: max(12px, .9rem); }
  }
  .world-shortcuts { padding-block: .25rem; }
  .world-current-view { color: var(--accent); font-size: var(--type-small); }
  .world-secondary-toggle, .world-secondary button { padding: .3rem .55rem; font-size: var(--type-small); }
  .world-secondary { margin-block: 0 .75rem; }
  .baro-shortcut { padding: .125rem .5rem; color: var(--warning); border: 1px solid color-mix(in srgb, currentColor 30%, transparent); border-radius: .25rem; background: color-mix(in srgb, currentColor 10%, transparent); font-size: var(--type-small); font-weight: 600; }
  .world-section { margin-block: 1.5rem; }
  .world-section > h2 { margin-block-end: .65rem; }
  .world-section h3 { margin: 0; font-size: 1.08rem; }
  .world-empty { padding-block: .3rem .6rem; }
  .reset-list { margin: 0; }
  .reset-list > div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: .25rem .75rem; padding-block: .4rem; border-block-end: 1px dashed var(--border); }
  .reset-list dt { color: var(--muted); }
  .reset-list dd { margin: 0; font-variant-numeric: tabular-nums; }
  .world-baro-summary { display: flex; flex-wrap: wrap; align-items: baseline; gap: .45rem .8rem; padding-block: .65rem; }
  .world-baro-summary > span { color: var(--muted); }
  .world-baro-summary > span:last-child { margin-inline-start: auto; }
  .baro-inactive { padding: .12rem .35rem; background: var(--control); border-radius: .25rem; font-size: var(--type-small); font-weight: 650; text-transform: uppercase; }
  .baro-active { display: flex; flex-wrap: wrap; justify-content: space-between; gap: .5rem; margin-block: 0 .65rem; color: var(--muted); }
  .baro-offers { display: flex; flex-wrap: wrap; gap: .65rem; padding: 0; margin: 0; list-style: none; }
  .baro-offers button { display: grid; justify-items: center; gap: .25rem; align-content: start; inline-size: 8rem; min-block-size: 100%; padding: .6rem; text-align: center; background: var(--panel); }
  .baro-offers button > span { color: var(--muted); font-size: var(--type-small); }
  .fissure-filters { display: flex; flex-wrap: wrap; align-items: flex-end; gap: .5rem 1rem; padding-block-end: .55rem; border-block-end: 1px solid var(--border); }
  .fissure-modes { display: flex; flex-wrap: wrap; gap: .3rem; border: 0; padding: 0; margin: 0; min-inline-size: 0; }
  .fissure-modes legend, .fissure-era { color: var(--muted); font-size: var(--type-small); }
  .fissure-modes legend { padding: 0; margin-block-end: .25rem; }
  .fissure-modes label { display: flex; align-items: center; gap: .3rem; padding: .28rem .5rem; border: 1px solid var(--border); border-radius: 6px; cursor: pointer; }
  .fissure-modes label:has(input:checked) { border-color: var(--accent); background: var(--selected); color: var(--selected-text); }
  .fissure-modes input { accent-color: var(--accent); margin: 0; }
  .fissure-modes.compact { gap: 0; border: 1px solid var(--border); border-radius: .4rem; overflow: hidden; background: var(--panel); }
  .fissure-modes.compact label { position: relative; border: 0; border-radius: 0; padding: .25rem .5rem; color: var(--muted); font-size: var(--type-small); line-height: 1rem; }
  .fissure-modes.compact label + label { border-inline-start: 1px solid var(--border); }
  .fissure-modes.compact label:has(input:checked) { color: light-dark(white, #0a0e17); background: var(--accent); font-weight: 600; }
  .fissure-modes.compact input { position: absolute; inset: 0; inline-size: 100%; block-size: 100%; opacity: 0; cursor: pointer; }
  .fissure-modes.compact label:has(input:focus-visible) { outline: 2px solid currentColor; outline-offset: -2px; }
  .fissure-era { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; }
  .fissure-era select { padding: .3rem .5rem; color: inherit; max-inline-size: 100%; }
  .fissure-list, .cycle-list { list-style: none; padding: 0; margin-block: 0; }
  .fissure-list li { display: flex; align-items: center; gap: .55rem; padding-block: .35rem; border-block-end: 1px dashed color-mix(in srgb, var(--border) 60%, transparent); font-size: max(12px, .875rem); line-height: 1.25rem; }
  .fissure-list li:last-child { border-block-end: 0; }
  .fissure-steel { margin-inline-start: .375rem; color: var(--warning); background: color-mix(in srgb, currentColor 20%, transparent); font-size: var(--type-caption); line-height: 1rem; font-weight: 700; border-radius: .25rem; padding: .125rem .25rem; }
  .fissure-location { flex: 1; min-inline-size: 0; overflow-wrap: anywhere; }
  .fissure-node { margin-inline-start: .375rem; color: var(--muted); font-size: var(--type-small); line-height: 1rem; opacity: .75; }
  .fissure-list time { white-space: nowrap; font-family: var(--electron-display); letter-spacing: .02em; }
  .cycle-timing time { white-space: nowrap; font-variant-numeric: tabular-nums; font-weight: 640; }
  .cycle-width { container: world-cycles / inline-size; }
  .cycle-list { display: grid; grid-template-columns: minmax(0, 1fr); gap: 0 1.25rem; }
  @container world-cycles (inline-size >= 29rem) {
    .cycle-list { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .cycle-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .2rem .55rem; padding-block: .35rem; border-block-end: 1px dashed var(--border); }
  .cycle-row p { margin: 0; }
  .cycle-name, .cycle-timing, .cycle-status { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; }
  .cycle-name img { flex: none; border-radius: 50%; object-fit: cover; }
  .cycle-name strong { font-size: max(12px, .875rem); font-weight: 600; }
  .cycle-timing { font-size: var(--type-small); }
  .cycle-timing > span { color: var(--muted); font-size: var(--type-small); }
  .cycle-timing > time { font: 500 max(12px, .875rem) var(--electron-display, sans-serif); letter-spacing: .02em; }
  .cycle-timing.cycle-urgent > time { color: light-dark(#a52121, #ef4444); }
  .cycle-bell { display: inline-grid; place-items: center; flex: none; inline-size: 1.25rem; block-size: 1.25rem; padding: 0; color: var(--muted); background: transparent; opacity: .65; }
  .cycle-bell:hover, .cycle-bell:focus-visible { opacity: 1; }
  .cycle-bell[aria-pressed='true'] { opacity: 1; color: var(--warning); border-color: color-mix(in srgb, currentColor 40%, transparent); background: color-mix(in srgb, currentColor 10%, transparent); }
  .cycle-phase {
    --phase-color: var(--muted);
    color: var(--phase-color);
    background: color-mix(in srgb, currentColor 10%, transparent);
    border-radius: .25rem;
    padding: .125rem .375rem;
    font-size: var(--type-small);
    font-weight: 700;
  }
  .cycle-phase:is([data-phase='day'], [data-phase='joy']) { --phase-color: light-dark(#805713, #fbbf24); }
  .cycle-phase:is([data-phase='night'], [data-phase='sorrow']) { --phase-color: light-dark(#255e94, #60a5fa); }
  .cycle-phase:is([data-phase='warm'], [data-phase='fass']) { --phase-color: light-dark(#98420e, #f97316); }
  .cycle-phase[data-phase='cold'] { --phase-color: light-dark(#095f7d, #38bdf8); }
  .cycle-phase:is([data-phase='vome'], [data-phase='fear']) { --phase-color: light-dark(#6146a0, #a78bfa); }
  .cycle-phase[data-phase='anger'] { --phase-color: light-dark(#a52121, #ef4444); }
  .cycle-phase[data-phase='envy'] { --phase-color: light-dark(#206b3a, #22c55e); }
  .layout-options { margin-block: .75rem; }
  .layout-options summary { cursor: pointer; color: var(--accent); }
  .layout-presets { margin-block: .65rem; }
  .layout-controls, .layout-row { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; margin-block: .5rem; }
  .layout-row > label { display: flex; align-items: center; gap: .35rem; min-inline-size: min(14rem, 100%); }
  .world-grid-width { container: world-overview / inline-size; }
  .world-overview { --world-layout-mode: narrow; display: grid; grid-template-columns: minmax(0, 1fr); gap: 0 1.5rem; align-items: start; }
  @container world-overview (inline-size > 1100px) {
    .world-overview { --world-layout-mode: wide; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr); }
    .world-column[data-column='1'] { grid-column: 1; }
    .world-column[data-column='2'] { grid-column: 2; }
  }
  .world-column, .world-panel { min-inline-size: 0; }
  .world-column.wide { grid-column: 1 / -1; }
  .world-panel { border-block-end: 1px solid var(--border); }
  .world-disclosure > summary { padding-block: .85rem; font-weight: 680; cursor: pointer; }
  .world-disclosure > summary::marker { color: var(--muted); }
  .world-panel-content:not([hidden]) { padding-block-end: .85rem; display: flow-root; }
  .fissure-panel-heading { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .3rem .6rem; padding-block: .6rem; }
  .world-disclosure-button { display: inline-flex; align-items: center; gap: .3rem; padding: .25rem 0; border: 0; background: transparent; color: inherit; font-weight: 680; }
  .world-disclosure-button span { color: var(--muted); }
  .world-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  .panel-heading { justify-content: flex-end; margin-block-end: .5rem; }
  .panel-heading > button { padding: .28rem .5rem; font-size: var(--type-small); }
  ul { padding-inline-start: 1.2rem; }
</style>
