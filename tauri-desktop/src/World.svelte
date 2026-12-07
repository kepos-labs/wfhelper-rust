<script>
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
  import WorldWeeklyDetails from './WorldWeeklyDetails.svelte';
  import WorldWorkspaces from './WorldWorkspaces.svelte';
  import WorldInvasions from './WorldInvasions.svelte';
  import { worldDate as date, remaining, secondsRemaining } from './worldDisplay.js';
  import { filterFissures, FISSURE_MODES, normalizeFissureMode } from './worldFissures.js';
  import { cycleDisplay } from './worldCycles.js';
  import {
    MAX_WORLD_PRESET_NAME, normalizeWorldLayouts, normalizeWorldPresets,
    saveWorldPreset, updateWorldLayout, WORLD_LAYOUT_PRESETS, WORLD_MODULES,
  } from './worldLayout.js';
  import { WORLD_DETACHED_PANELS } from './worldDetached.js';

  let { data, busy, error, refresh, tab = $bindable('Vue d’ensemble'), detached = null, onEquipment, onSources } = $props();
  const layoutKey = 'wfhelper-rust:world-overview-layout';
  const presetsKey = 'wfhelper-rust:world-overview-presets';
  const views = ['Vue d’ensemble', 'Cycles', 'Circuit', 'Fissures', 'Baro', 'Vendeurs',
    'Résurgence Prime', 'Activités', 'Invasions', 'Mises à prix', 'Réinitialisations',
    'Quotidien / Hebdo', 'Ondes nocturnes', 'Arbitrages'];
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
  const fissureModeKey = 'wfhelper-rust:world-fissure-mode';
  const cycleIcons = {
    earth: new URL('../../assets/world-icons/earth.webp', import.meta.url).href,
    cetus: new URL('../../assets/world-icons/cetus.webp', import.meta.url).href,
    vallis: new URL('../../assets/world-icons/vallis.webp', import.meta.url).href,
    cambion: new URL('../../assets/world-icons/cambion.webp', import.meta.url).href,
    zariman: new URL('../../assets/world-icons/zariman.webp', import.meta.url).href,
  };
  const fissureIcons = {
    lith: new URL('../../assets/world-icons/relic-lith.png', import.meta.url).href,
    meso: new URL('../../assets/world-icons/relic-meso.png', import.meta.url).href,
    neo: new URL('../../assets/world-icons/relic-neo.png', import.meta.url).href,
    axi: new URL('../../assets/world-icons/relic-axi.png', import.meta.url).href,
    requiem: new URL('../../assets/world-icons/relic-requiem.png', import.meta.url).href,
    omnia: new URL('../../assets/world-icons/relic-requiem.png', import.meta.url).href,
  };
  let now = $state(Date.now());
  let mode = $state(readFissureMode());
  let era = $state('');

  const intervals = $derived(filterFissures(data?.fissures ?? [], mode, era, now));
  const eras = $derived([...new Set((data?.fissures ?? []).map((row) => row.tier))]);
  const activities = $derived(data?.activities);
  const activeResets = $derived((activities?.resets ?? []).filter(reset => reset.end > now));
  const activeWeekly = $derived((activities?.weeklyRotations ?? []).filter(rotation => rotation.start <= now && now < rotation.end));
  function readFissureMode() {
    try { return normalizeFissureMode(localStorage.getItem(fissureModeKey)); }
    catch { return 'normal'; }
  }

  function setFissureMode(value) {
    mode = normalizeFissureMode(value);
    try { localStorage.setItem(fissureModeKey, mode); } catch {}
  }

  function syncFissureMode(event) {
    if (event.storageArea === localStorage && (event.key === fissureModeKey || event.key === null)) mode = readFissureMode();
  }
  const trackerVisible = $derived((tab === 'Cycles' && !detached) || tab === 'Quotidien / Hebdo' || (overview && modules.includes('week')));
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
  function readLayout(fallback = normalizeWorldLayouts(null)) {
    try {
      const saved = localStorage.getItem(layoutKey);
      return saved == null ? fallback : normalizeWorldLayouts(JSON.parse(saved));
    } catch { return fallback; }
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
  async function openTracker(taskId = null) {
    tab = 'Quotidien / Hebdo';
    await tick();
    const task = taskId ? document.getElementById('tracker-task-' + taskId) : null;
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
}} />
<header class="world-header">
  <div><h1>{detached?.name ?? 'Monde'}</h1><p>{data?.source ? (data.partial ? 'Digital Extremes' : 'WFCD') + ' · PC · ' + date.format(data.source) : 'État du monde · PC'}</p></div>
  <div class="world-actions">
    {#if detached?.id !== 'arbitrations'}<button type="button" onclick={refresh} disabled={busy}>Actualiser</button>{/if}
    {#if !detached}
      <button type="button" disabled={windowBusy} onclick={() => openWindow('overview')}>Ouvrir Monde en fenêtre</button>
      {#if currentPanel && currentPanel !== 'overview'}<button type="button" disabled={windowBusy} onclick={() => openWindow(currentPanel)}>Ouvrir en fenêtre</button>{/if}
    {/if}
  </div>
</header>
{#if data?.warning}<p class="notice" role="status">{data.warning}</p>{/if}
{#if windowStatus}<p role="status">{windowStatus}</p>{/if}
{#if fullWorld}
  <div class="world-tabs" role="group" aria-label="Vues du monde">
    {#each views as label (label)}
      {#if label === 'Quotidien / Hebdo'}
        <button type="button" bind:this={trackerTab} aria-pressed={tab === label} onclick={() => { tab = label; }}>{label}</button>
      {:else}
        <button type="button" aria-pressed={tab === label} onclick={() => { tab = label; }}>{label}</button>
      {/if}
    {/each}
  </div>
  {#if overview && data?.baro?.end > now}
    {@const visit = data.baro}
    {@const active = now >= visit.start}
    <button class="baro-shortcut" type="button" onclick={() => { tab = 'Baro'; }}>
      <strong>Baro Ki’Teer</strong>
      <span>{active ? 'Départ' : 'Arrivée'} dans {remaining(active ? visit.end : visit.start, now)}</span>
      {#if active && visit.location}<span class="baro-location">{visit.location}</span>{/if}
    </button>
  {/if}
  {#if !detached}<WorldWorkspaces />{/if}
{/if}
{#if tab === 'Arbitrages'}
  <Arbitrations {now} />
{:else}
{#if error}<p class="notice" role="status">{data ? 'Dernier relevé conservé · ' : ''}{error}</p>{/if}
{#if busy && !data}<p class="world-empty" role="status">Chargement du monde…</p>
{:else if !data && !error}<p class="world-empty">Aucun relevé du monde disponible.</p>{/if}
{#if overview}
  <details class="layout-options" bind:this={editor}>
    <summary>Disposition</summary>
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
  </details>
  <div class="world-grid-width"><div class="world-overview" bind:this={overviewGrid}>
    {#each modules as id (id)}
      <section class="world-panel" class:wide={layout.wide.includes(id)} data-column={layout.columns[id]} aria-label={WORLD_MODULES[id]}>
        {#if id === 'week'}
          {@render weekBlock()}
        {:else}
          <div class="world-actions panel-heading" class:actions-only={['baro', 'nightwave', 'resurgence'].includes(id)}>
            {#if !['baro', 'nightwave', 'resurgence'].includes(id)}<h2>{WORLD_MODULES[id]}</h2>{/if}
            {#if !detached && Object.hasOwn(WORLD_DETACHED_PANELS, id)}
              <button type="button" disabled={windowBusy} aria-label={'Ouvrir en fenêtre · ' + WORLD_DETACHED_PANELS[id].name}
                onclick={() => openWindow(id)}>Ouvrir en fenêtre</button>
            {/if}
          </div>
          {#if id === 'cycles'}{@render cycleBlock()}
          {:else if id === 'resets'}{@render resetBlock()}
          {:else if id === 'vendors'}<WorldVendors vendors={activities?.vendors} {rotations} {now} {onEquipment} {onSources} />
          {:else if id === 'resurgence'}<PrimeResurgence rotation={activities?.vendors?.varzia} {now} {onEquipment} {onSources} />
          {:else if id === 'circuit'}<WorldCircuit calendar={activities?.circuitCalendar} source={data?.source} {now} {onEquipment} {onSources} />
          {:else if id === 'fissures'}{@render fissureBlock()}
          {:else if id === 'activities'}{@render activityBlock()}
          {:else if id === 'invasions'}<WorldInvasions invasions={activities?.invasions} />
          {:else if id === 'nightwave'}<NightwaveShop season={activities?.nightwaveSeason} {now} {onSources} />
          {:else if id === 'baro'}<Baro visit={data?.baro} {now} {onSources} />
          {:else if id === 'bounties'}<WorldBounties bounties={activities?.bounties} {now} {onSources} />
          {/if}
        {/if}
      </section>
    {/each}
  </div></div>
{:else if tab === 'Cycles'}
  {#if fullWorld}{@render weekBlock()}{/if}
  {@render cycleBlock()}
{:else if tab === 'Baro'}
  <Baro visit={data?.baro} {now} {onSources} />
{:else if tab === 'Quotidien / Hebdo'}
  <WorldTracker {activities} baroVisit={data?.baro} circuitSteel={data?.circuit} {now} {evidence}
    {evidenceWarning} {nightwaveProgress} {nightwaveWarning} {rotations} {onEquipment} />
{:else if tab === 'Ondes nocturnes'}
  <NightwaveShop season={activities?.nightwaveSeason} {now} {onSources} />
{:else if tab === 'Vendeurs'}
  <WorldVendors vendors={activities?.vendors} {rotations} {now} {onEquipment} {onSources} />
{:else if tab === 'Résurgence Prime'}
  <PrimeResurgence rotation={activities?.vendors?.varzia} {now} {onEquipment} {onSources} />
{:else if tab === 'Circuit'}
  <WorldCircuit calendar={activities?.circuitCalendar} source={data?.source} {now} {onEquipment} {onSources} />
{:else if tab === 'Fissures'}
  {@render fissureBlock()}
{:else if tab === 'Activités'}
  {@render activityBlock()}
{:else if tab === 'Invasions'}
  <WorldInvasions invasions={activities?.invasions} />
{:else if tab === 'Mises à prix'}
  <WorldBounties bounties={activities?.bounties} {now} {onSources} />
{:else if tab === 'Réinitialisations'}
  {@render resetBlock()}
{/if}
{/if}

{#snippet weekBlock()}
  <WorldTracker {activities} circuitSteel={data?.circuit} {now} {evidence} {evidenceWarning} {openTracker} />
{/snippet}

{#snippet cycleBlock()}
  {#if data?.cycles?.length || activities?.circuitNormal?.length || data?.circuit?.length}
    <ul class="cycle-list">
      {#each (data?.cycles ?? []) as cycle (cycle.name)}
        {@const display = cycleDisplay(cycle, now)}
        {@const icon = cycleIcons[cycle.kind]}
        <li class="cycle-row">
          <div class="cycle-name">
            {#if icon}<img src={icon} width="30" height="30" alt="">{/if}
            <strong>{cycle.name}</strong>
            {#if display}<span class="cycle-phase" data-phase={cycle.phase?.toLowerCase()}>{display.phase ?? 'Phase inconnue'}</span>{/if}
          </div>
          {#if display}
            <p class="cycle-timing" class:cycle-urgent={display.urgent}>
              <span>{display.next ? display.next + ' dans' : 'Fin de la phase dans'}</span>
              <time role="timer">{display.time}</time>
            </p>
          {:else}
            <p>Cycle expiré · actualise le relevé.</p>
          {/if}
        </li>
      {/each}
      {#if activities?.circuitNormal?.length}
        <li class="cycle-row"><strong>Circuit · Normal</strong><p>{activities.circuitNormal.join(' · ')}</p></li>
      {/if}
      {#if data?.circuit?.length}
        <li class="cycle-row"><strong>Circuit · Route de l’Acier</strong><p>{data.circuit.join(' · ')}</p></li>
      {/if}
    </ul>
  {:else if data}<p class="world-empty">Aucun cycle renseigné dans le relevé.</p>{/if}
{/snippet}

{#snippet fissureBlock()}
  {#if data}
    <div class="fissure-filters">
      <fieldset class="fissure-modes">
        <legend>Mode des fissures</legend>
        {#each Object.entries(FISSURE_MODES) as [value, label] (value)}
          <label><input type="radio" name="world-fissure-mode" {value} checked={mode === value}
            onchange={() => setFissureMode(value)}><span>{label}</span></label>
        {/each}
      </fieldset>
      <div class="fissure-era">
        <label for="world-fissure-era">Ère</label>
        <select id="world-fissure-era" bind:value={era}>
          <option value="">Toutes</option>{#each eras as label}<option value={label}>{label}</option>{/each}
        </select>
      </div>
    </div>
    {#if intervals.length}
      <ul class="fissure-list">
        {#each intervals as fissure}
          {@const icon = fissureIcons[fissure.tier?.toLowerCase()]}
          <li>
            <span class="fissure-tier" data-tier={fissure.tier?.toLowerCase()}>{#if icon}<img src={icon} width="20" height="20" alt="">{/if}{fissure.tier}</span>
            <span class="fissure-location">
              <strong>{fissure.mission}</strong> <span class="fissure-node">{fissure.node}</span>
              {#if mode !== 'steel' && (fissure.mode === 'Route de l’Acier' || fissure.mode === 'Tempête · Route de l’Acier')}<span class="fissure-steel">Route de l’Acier</span>{/if}
            </span>
            <time role="timer">{secondsRemaining(fissure.end, now)}</time>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="world-empty">Aucune fissure active pour ce mode et cette ère.</p>
    {/if}
  {/if}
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
  {#if activeResets.length || activeWeekly.length || activities?.steel}
    <div class="cards reset-grid">
      {#each activeResets as reset}
        <article>
          <h2>{reset.name}</h2>
          <p>{[reset.boss, reset.reward, remaining(reset.end, now)].filter(Boolean).join(' · ')}</p>
          <ul>{#each reset.missions as mission}
            <li>{mission.node ?? mission.type}{mission.node && mission.type ? ' · ' + mission.type : ''}{mission.modifier ? ' · ' + mission.modifier : ''}</li>
          {/each}</ul>
        </article>
      {/each}
      {#each activeWeekly as rotation (rotation.id)}
        <article>
          <h2>{rotation.name}</h2>
          <p>{[rotation.season, remaining(rotation.end, now)].filter(Boolean).join(' · ')}</p>
          <WorldWeeklyDetails {rotation} />
        </article>
      {/each}
      {#if activities?.steel}
        {@const steel = activities.steel}
        <article><h2>Route de l’Acier</h2><p>{steel.name}{steel.cost != null ? ' · ' + count.format(steel.cost) + ' essences d’acier' : ''}</p>
          {#if steel.end != null}<p>{remaining(steel.end, now)}</p>{/if}
        </article>
      {/if}
    </div>
  {:else if data}<p class="world-empty">Aucune réinitialisation renseignée dans le relevé.</p>{/if}
{/snippet}

<style>
  .world-header { flex-wrap: wrap; align-items: center; }
  .world-header h1 { margin-block-end: .1rem; }
  .world-header p { margin: 0; font-size: .88rem; }
  .world-tabs { display: flex; flex-wrap: wrap; gap: .05rem .8rem; border-block-end: 1px solid var(--border); margin-block: .85rem 1rem; }
  .world-tabs button { border: 0; border-radius: 0; border-block-end: 2px solid transparent; background: transparent; padding: .6rem .4rem; color: var(--muted); }
  .world-tabs button[aria-pressed=true] { border-block-end-color: var(--accent); color: var(--accent); font-weight: 650; }
  @media (max-width: 700px) {
    .world-tabs { gap: .05rem .38rem; }
    .world-tabs button { padding: .45rem .28rem; font-size: .9rem; }
  }
  .baro-shortcut { display: inline-flex; flex-wrap: wrap; align-items: baseline; gap: .18rem .6rem; padding: .35rem .65rem; color: var(--warning); border-color: currentColor; background: var(--panel); font-size: .86rem; text-align: start; }
  .baro-location { color: var(--muted); }
  .world-section { margin-block: 1.5rem; }
  .world-section > h2 { margin-block-end: .65rem; }
  .world-section h3 { margin: 0; font-size: 1.08rem; }
  .world-empty { padding-block: .3rem .6rem; }
  .reset-grid { grid-template-columns: repeat(auto-fit, minmax(min(100%, 16rem), 1fr)); margin-block-start: .4rem; }
  .reset-grid article { background: var(--reward-card); }
  .reset-grid h2 { font-size: 1.02rem; }
  .fissure-filters { display: flex; flex-wrap: wrap; align-items: flex-end; gap: .5rem 1rem; padding-block-end: .55rem; border-block-end: 1px solid var(--border); }
  .fissure-modes { display: flex; flex-wrap: wrap; gap: .3rem; border: 0; padding: 0; margin: 0; min-inline-size: 0; }
  .fissure-modes legend, .fissure-era { color: var(--muted); font-size: .82rem; }
  .fissure-modes legend { padding: 0; margin-block-end: .25rem; }
  .fissure-modes label { display: flex; align-items: center; gap: .3rem; padding: .28rem .5rem; border: 1px solid var(--border); border-radius: 6px; cursor: pointer; }
  .fissure-modes label:has(input:checked) { border-color: var(--accent); background: var(--selected); color: var(--selected-text); }
  .fissure-modes input { accent-color: var(--accent); margin: 0; }
  .fissure-era { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; }
  .fissure-era select { padding: .3rem .5rem; color: inherit; max-inline-size: 100%; }
  .fissure-list, .cycle-list { list-style: none; padding: 0; margin-block: 0; }
  .fissure-list li { display: grid; align-items: center; grid-template-columns: minmax(0, min(6.4rem, 27%)) minmax(0, 1fr) max-content; gap: .5rem; padding-block: .48rem; border-block-end: 1px dashed var(--border); }
  .fissure-list li:last-child { border-block-end: 0; }
  .fissure-tier, .cycle-phase, .fissure-steel { color: var(--selected-text); background: var(--nav-selected); border-radius: .3rem; padding: .12rem .38rem; font-size: .8rem; font-weight: 650; }
  .fissure-tier { display: inline-flex; align-items: center; justify-self: start; gap: .28rem; max-inline-size: 100%; overflow-wrap: anywhere; }
  .fissure-tier img { flex: 0 0 .95rem; inline-size: .95rem; block-size: .95rem; object-fit: contain; }
  .fissure-tier:is([data-tier='axi'],[data-tier='requiem']), .fissure-steel { color: var(--warning); background: var(--panel); border: 1px solid var(--border); }
  .fissure-location { overflow-wrap: anywhere; }
  .fissure-node { color: var(--muted); font-size: .88rem; }
  .fissure-list time, .cycle-timing time { white-space: nowrap; font-variant-numeric: tabular-nums; font-weight: 640; }
  .cycle-list { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 20rem), 1fr)); gap: .05rem 1rem; }
  .cycle-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .2rem .65rem; padding-block: .5rem; border-block-end: 1px dashed var(--border); }
  .cycle-row p { margin: 0; }
  .cycle-name, .cycle-timing { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; }
  .cycle-name img { border-radius: 50%; object-fit: cover; background: var(--sidebar); }
  .cycle-timing { font-size: .86rem; }
  .cycle-timing.cycle-urgent { color: var(--warning); }
  .cycle-phase:is([data-phase='day'], [data-phase='warm'], [data-phase='fass']) { background: var(--panel); color: var(--warning); border: 1px solid var(--border); }
  .layout-options { margin-block: .75rem; }
  .layout-options summary { cursor: pointer; color: var(--accent); }
  .layout-presets { margin-block: .65rem; }
  .layout-controls, .layout-row { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; margin-block: .5rem; }
  .layout-row > label { display: flex; align-items: center; gap: .35rem; min-inline-size: min(14rem, 100%); }
  .world-grid-width { container: world-overview / inline-size; }
  .world-overview { --world-layout-mode: narrow; display: grid; grid-template-columns: minmax(0, 1fr); gap: .85rem; align-items: start; }
  @container world-overview (inline-size >= 49rem) {
    .world-overview { --world-layout-mode: wide; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr); }
    .world-panel[data-column='1'] { grid-column: 1; }
    .world-panel[data-column='2'] { grid-column: 2; }
  }
  .world-panel { min-inline-size: 0; padding: .85rem; border: 1px solid var(--border); border-radius: .65rem; background: var(--panel); }
  .world-actions { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  .panel-heading { justify-content: space-between; margin-block-end: .5rem; }
  .panel-heading:empty { display: none; }
  .panel-heading.actions-only { justify-content: flex-end; }
  .panel-heading > h2 { margin: 0; font-size: 1.14rem; }
  .panel-heading > button { padding: .28rem .5rem; font-size: .86rem; }
  .world-panel.wide { grid-column: 1 / -1; }
  ul { padding-inline-start: 1.2rem; }
</style>
